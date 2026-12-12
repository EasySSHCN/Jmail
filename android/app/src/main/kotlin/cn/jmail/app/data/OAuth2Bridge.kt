package cn.jmail.app.data

import android.content.Context
import android.net.Uri
import uniffi.jmail_api.JmailCore
import uniffi.jmail_api.OAuth2Provider
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.ConcurrentHashMap

/**
 * OAuth2 授权流桥接（2026-12-12）。
 *
 * 分工：
 *   - **core 做纯逻辑**：PKCE 生成、授权 URL 拼接、token 请求体拼接、响应解析
 *     （`core/crates/jmail-api/src/oauth2.rs`，15 个单测）
 *   - **本类做平台侧**：打开浏览器、接回调、发 HTTP、把结果交回调用方
 *
 * 为什么 HTTP 不放 core：`jmail-api` 没有 HTTP 客户端，引入 reqwest 会把
 * TLS 栈带进三端产物。平台侧各有可靠的网络栈，交给它们更合适。
 *
 * 流程：
 *   1. `begin()` → 返回授权 URL，同时保存 state 与 code_verifier（进程内）
 *   2. 用 Custom Tabs 打开该 URL，用户在浏览器里登录授权
 *   3. 浏览器重定向到 `jmail://oauth2/callback?code=...&state=...`
 *   4. Deep Link 进来 → `handleCallback()` → 校验 state → 交换 token → 返回结果
 *
 * 安全要点：
 *   - **state 必须比对**（防 CSRF / 回调串号）
 *   - code_verifier 只在本进程内存里，不落盘
 *   - 只接受一次性使用：成功后立即清除待处理状态
 */
object OAuth2Bridge {

    /** 回调 scheme（需与 AndroidManifest 的 intent-filter 和提供方控制台登记一致） */
    const val REDIRECT_URI = "jmail://oauth2/callback"

    /** 待处理的授权会话（state → verifier）。进程内单例，进程被杀则授权作废。 */
    private val pending = ConcurrentHashMap<String, Pending>()

    private data class Pending(
        val provider: OAuth2Provider,
        val clientId: String,
        val clientSecret: String,
        val codeVerifier: String,
        val createdAtMs: Long,
    )

    /** 授权会话有效期（10 分钟；超时需重新发起） */
    private const val SESSION_TTL_MS = 10 * 60 * 1000L

    /** 发起授权的结果。 */
    data class BeginResult(
        val authUrl: String,
        val state: String,
        /** 非空的错误 = 未能发起（如未配置 CLIENT_ID） */
        val error: String? = null,
    )

    /** 完成授权的结果。 */
    sealed class Result {
        data class Success(
            /** **已带 `oauth2:` 前缀**，可直接作为账户凭据 */
            val accessTokenForKeystore: String,
            val refreshToken: String?,
            val expiresIn: Long?,
            val scope: String?,
        ) : Result()

        data class Failure(val message: String) : Result()

        /** 回调的 state 与发起时不匹配（可能是伪造或串号） */
        data class StateMismatch(val expectedPrefix: String) : Result()
    }

    // ------------------------------------------------------------ 发起

    /**
     * 构建授权 URL 并登记待处理会话。
     *
     * @param clientId 从提供方控制台拿到的客户端 ID；为空时返回明确错误（不抛异常）
     */
    fun begin(
        core: JmailCore,
        provider: OAuth2Provider,
        clientId: String,
        clientSecret: String = "",
        scope: String? = null,
    ): BeginResult {
        return try {
            val req = core.oauth2BuildAuthUrlFfi(provider, clientId, REDIRECT_URI, scope)
            pending[req.state] = Pending(
                provider = provider,
                clientId = clientId,
                clientSecret = clientSecret,
                codeVerifier = req.codeVerifier,
                createdAtMs = System.currentTimeMillis(),
            )
            pruneExpired()
            BeginResult(authUrl = req.url, state = req.state, error = null)
        } catch (t: Throwable) {
            // core 对"未配置 CLIENT_ID"给的是 Config 错误，文案已可直接给用户看
            BeginResult(authUrl = "", state = "", error = t.message ?: "无法发起授权")
        }
    }

    /**
     * 用系统浏览器打开授权页。
     *
     * 2026-12-12：原本想用 Custom Tabs（`androidx.browser`）体验更好，但引入这个依赖
     * 只为了一处调用，取舍后用 ACTION_VIEW——零新依赖，且所有 ROM 都有浏览器。
     * 若日后要 Custom Tabs，只需把这里换掉，调用方不用动。
     */
    fun launch(context: Context, authUrl: String) {
        val intent = android.content.Intent(
            android.content.Intent.ACTION_VIEW,
            Uri.parse(authUrl),
        ).addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK)
        context.startActivity(intent)
    }

    // ------------------------------------------------------------ 回调

    /** 回调 URL 是否属于本流程。 */
    fun isOAuthCallback(url: String?): Boolean {
        if (url.isNullOrBlank()) return false
        return url.startsWith(REDIRECT_URI)
    }

    /**
     * 处理回调：
     *   ① 解析 code/state（core）
     *   ② 比对 state（防串号）
     *   ③ 构建 token 请求（core）→ 发 HTTP → 解析响应（core）
     *
     * **注意**：本函数会做阻塞网络请求，必须在后台线程调用。
     */
    fun handleCallback(core: JmailCore, callbackUrl: String): Result {
        return try {
            val parsed = core.oauth2ParseCallbackFfi(callbackUrl)
            val state = parsed.state
                ?: return Result.Failure("回调缺少 state 参数，无法确认是本机发起的授权")

            val p = pending.remove(state)
                ?: return Result.StateMismatch(
                    "未找到与该 state 匹配的授权会话（可能已过期、已使用，或不是本机发起）",
                )

            if (System.currentTimeMillis() - p.createdAtMs > SESSION_TTL_MS) {
                return Result.Failure("授权会话已超过 10 分钟，请重新发起")
            }

            val tokenReq = core.oauth2BuildTokenRequestFfi(
                p.provider,
                p.clientId,
                p.clientSecret,
                parsed.code,
                REDIRECT_URI,
                p.codeVerifier,
            )

            val body = postForm(tokenReq.url, tokenReq.contentType, tokenReq.body)
            val bundle = core.oauth2ParseTokenResponseFfi(body)

            Result.Success(
                accessTokenForKeystore = bundle.accessTokenPrefixed,
                refreshToken = bundle.refreshToken,
                expiresIn = bundle.expiresIn?.toLong(),
                scope = bundle.scope,
            )
        } catch (t: Throwable) {
            Result.Failure(t.message ?: t.javaClass.simpleName)
        }
    }

    // ------------------------------------------------------------ HTTP

    /** 发一个 `application/x-www-form-urlencoded` POST，返回响应体（含错误体，交给 core 解析）。 */
    private fun postForm(url: String, contentType: String, body: String): String {
        val conn = (URL(url).openConnection() as HttpURLConnection).apply {
            requestMethod = "POST"
            doOutput = true
            connectTimeout = 20_000
            readTimeout = 20_000
            setRequestProperty("Content-Type", contentType)
            setRequestProperty("Accept", "application/json")
        }
        return try {
            conn.outputStream.use { it.write(body.toByteArray(Charsets.UTF_8)) }
            val code = conn.responseCode
            // 4xx 时 token 端点也会返回 JSON 错误体（error/error_description），
            // 必须读 errorStream 交给 core 生成可读文案
            val stream = if (code in 200..299) conn.inputStream else conn.errorStream
            stream?.bufferedReader(Charsets.UTF_8)?.use { it.readText() }
                ?: throw IOException("token 端点返回 $code 且无响应体")
        } finally {
            conn.disconnect()
        }
    }

    // ------------------------------------------------------------ 清理

    private fun pruneExpired() {
        val now = System.currentTimeMillis()
        pending.entries.removeIf { now - it.value.createdAtMs > SESSION_TTL_MS }
    }

    /** 测试/诊断用：当前待处理会话数。 */
    fun pendingCount(): Int = pending.size
}
