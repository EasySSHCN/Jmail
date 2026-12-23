package com.jmail.app.ota

import org.json.JSONObject

/**
 * 移动 OTA 清单解析（`docs/ota-mobile-manifest.md`，与 `scripts/ota-mobile-manifest.py` 同口径）：
 *   schema = "jmail.ota.mobile/1"，purpose = "ota-mobile-manifest"，
 *   mobile = { schema, channel }，顶层 channel ∈ {stable, beta}，
 *   platforms.android = { appId, variants[] }。
 * 防 Windows latest.json 混用：显式拒绝 signature/pub_date/min_version/$comment。
 * 仅在 Android 运行时使用（org.json）；选择/校验逻辑在 [OtaLogic] 便于 JVM 单测。
 */
object OtaManifestParser {

    const val SCHEMA = "jmail.ota.mobile/1"
    const val PURPOSE = "ota-mobile-manifest"

    private val WINDOWS_KEYS = listOf("signature", "pub_date", "min_version", "\$comment")
    private val VERSION_REGEX = Regex("^[0-9]+\\.[0-9]+\\.[0-9]+(?:[-+][0-9A-Za-z.-]+)?$")

    fun parse(bytes: ByteArray, expectedChannel: String? = null): OtaManifest {
        val root = try {
            JSONObject(bytes.toString(Charsets.UTF_8))
        } catch (t: Throwable) {
            throw OtaException(OtaError.MANIFEST, "invalid JSON")
        }
        // 防与 Windows latest.json 混用（m1 规范 §3.1）
        for (k in WINDOWS_KEYS) {
            if (root.has(k)) throw OtaException(OtaError.DOMAIN, "Windows manifest key present: $k")
        }
        val schema = root.optString("schema", "")
        val purpose = root.optString("purpose", "")
        val mobile = root.optJSONObject("mobile")
        val channel = root.optString("channel", "")
        val android = root.optJSONObject("platforms")?.optJSONObject("android")
        if (!OtaLogic.manifestDomainOk(schema, purpose, mobile != null, android != null)) {
            throw OtaException(OtaError.DOMAIN, "mobile/purpose domain mismatch")
        }
        val strictOk = schema == SCHEMA &&
            purpose == PURPOSE &&
            mobile != null &&
            mobile.optString("schema") == SCHEMA &&
            (channel == "stable" || channel == "beta") &&
            mobile.optString("channel") == channel &&
            (expectedChannel == null || channel == expectedChannel)
        if (!strictOk) {
            throw OtaException(
                OtaError.DOMAIN,
                "schema/purpose/mobile/channel mismatch (expectedChannel=${expectedChannel ?: "-"}, channel=$channel)",
            )
        }
        val appId = android!!.optString("appId", "").trim()
        val arr = android.optJSONArray("variants")
            ?: throw OtaException(OtaError.MANIFEST, "variants missing")
        val variants = ArrayList<OtaVariant>(arr.length())
        for (i in 0 until arr.length()) {
            val o = arr.optJSONObject(i) ?: throw OtaException(OtaError.MANIFEST, "variant[$i] invalid")
            variants.add(parseVariant(o, channel))
        }
        if (variants.isEmpty()) throw OtaException(OtaError.MANIFEST, "variants empty")
        return OtaManifest(
            schema = schema,
            purpose = purpose,
            generatedAt = root.optString("generatedAt", "").takeIf { it.isNotBlank() },
            androidAppId = appId,
            channel = channel,
            variants = variants,
        )
    }

    private fun parseVariant(o: JSONObject, manifestChannel: String): OtaVariant {
        val abi = o.optString("abi", "").trim()
        val version = o.optString("version", "").trim()
        val versionCode = longField(o, "versionCode")
        val url = o.optString("url", "").trim()
        val sha256 = o.optString("sha256", "").trim()
        val size = longField(o, "size")
        val minSdk = if (o.has("minSdk")) o.optInt("minSdk", 0) else 0
        val channel = o.optString("channel", "").trim()
        val label = "variant[$version/$abi]"

        if (abi !in OtaLogic.OTA_ABIS) throw OtaException(OtaError.MANIFEST, "$label abi invalid")
        if (!VERSION_REGEX.matches(version)) throw OtaException(OtaError.MANIFEST, "$label version invalid")
        if (versionCode <= 0L) throw OtaException(OtaError.MANIFEST, "$label versionCode invalid")
        if (size <= 0L) throw OtaException(OtaError.MANIFEST, "$label size invalid")
        if (minSdk <= 0) throw OtaException(OtaError.MANIFEST, "$label minSdk invalid")
        if (channel != manifestChannel) throw OtaException(OtaError.MANIFEST, "$label channel mismatch")
        if (!OtaLogic.isAllowedDownloadUrl(url, debug = false) || !url.substringBefore('?').endsWith(".apk")) {
            throw OtaException(OtaError.URL, "$label url not allowed")
        }
        if (!OtaLogic.isSha256Hex(sha256) || sha256 != sha256.lowercase()) {
            throw OtaException(OtaError.MANIFEST, "$label sha256 invalid")
        }
        val rollout = if (o.has("rolloutPercent")) o.optInt("rolloutPercent", -1) else 100
        if (rollout !in 0..100) throw OtaException(OtaError.MANIFEST, "$label rolloutPercent invalid")
        val minVersion = o.optString("minVersion", "").trim().takeIf { it.isNotEmpty() }
        if (minVersion != null && !VERSION_REGEX.matches(minVersion)) {
            throw OtaException(OtaError.MANIFEST, "$label minVersion invalid")
        }
        return OtaVariant(
            version = version,
            versionCode = versionCode,
            url = url,
            sha256 = sha256,
            size = size,
            abi = abi,
            minSdk = minSdk,
            channel = channel,
            minVersion = minVersion,
            minVersionCode = longField(o, "minVersionCode").takeIf { it > 0L },
            notes = o.optString("notes", ""),
            publishedAt = o.optString("publishedAt", "").takeIf { it.isNotBlank() },
            rolloutPercent = rollout,
            forced = o.optBoolean("forced", false),
        )
    }

    private fun longField(o: JSONObject, key: String): Long {
        if (!o.has(key) || o.isNull(key)) return -1L
        val raw = o.opt(key)
        return when (raw) {
            is Number -> raw.toLong()
            is String -> raw.trim().toLongOrNull() ?: -1L
            else -> -1L
        }
    }

    // ===== 待更新候选持久化（后台 Worker 检查结果 → 下次进前台仍可弹窗） =====

    fun encodeCandidate(candidate: OtaCandidate): String {
        val v = candidate.variant
        val o = JSONObject()
            .put("version", v.version)
            .put("versionCode", v.versionCode)
            .put("url", v.url)
            .put("sha256", v.sha256)
            .put("size", v.size)
            .put("abi", v.abi)
            .put("minSdk", v.minSdk)
            .put("channel", v.channel)
            .put("minVersion", v.minVersion ?: JSONObject.NULL)
            .put("minVersionCode", v.minVersionCode ?: JSONObject.NULL)
            .put("notes", v.notes)
            .put("publishedAt", v.publishedAt ?: JSONObject.NULL)
            .put("rolloutPercent", v.rolloutPercent)
            .put("forced", v.forced)
        return o.toString()
    }

    fun decodeCandidate(json: String): OtaCandidate? = runCatching {
        val o = JSONObject(json)
        val v = OtaVariant(
            version = o.getString("version"),
            versionCode = o.getLong("versionCode"),
            url = o.getString("url"),
            sha256 = o.getString("sha256"),
            size = o.getLong("size"),
            abi = o.getString("abi"),
            minSdk = o.optInt("minSdk", 0),
            channel = o.optString("channel", "stable"),
            minVersion = if (o.isNull("minVersion")) null else o.optString("minVersion"),
            minVersionCode = if (o.isNull("minVersionCode")) null else o.optLong("minVersionCode"),
            notes = o.optString("notes", ""),
            publishedAt = if (o.isNull("publishedAt")) null else o.optString("publishedAt"),
            rolloutPercent = o.optInt("rolloutPercent", 100),
            forced = o.optBoolean("forced", false),
        )
        OtaCandidate(v, v.forced)
    }.getOrNull()
}
