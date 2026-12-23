package com.jmail.app.ota

import com.jmail.app.BuildConfig
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL

/**
 * OTA 网络层（JDK HttpURLConnection，无新增第三方依赖）：
 * - 清单/签名字节拉取（禁缓存、限大小）；
 * - APK 流式下载到 cacheDir/ota 下的 .part 文件，支持 Range 断点续传 + 最多 3 次重试 + 进度回调；
 * - URL 白名单由 [OtaLogic.isAllowedDownloadUrl] 统一裁决（release 仅 https + jmail 域名）。
 */
object OtaNetwork {

    private const val CONNECT_TIMEOUT_MS = 15_000
    private const val READ_TIMEOUT_MS = 30_000
    private const val MAX_DOWNLOAD_ATTEMPTS = 3

    fun getBytes(url: String, maxBytes: Int, debug: Boolean = BuildConfig.DEBUG): ByteArray {
        if (!OtaLogic.isAllowedDownloadUrl(url, debug)) throw OtaException(OtaError.URL, "url not allowed")
        var conn: HttpURLConnection? = null
        try {
            conn = open(url)
            val code = conn.responseCode
            if (code != 200) throw OtaHttpException(code)
            val out = ByteArrayOutputStream()
            val buf = ByteArray(8192)
            var total = 0
            conn.inputStream.use { ins ->
                while (true) {
                    val n = ins.read(buf)
                    if (n < 0) break
                    total += n
                    if (total > maxBytes) throw OtaException(OtaError.MANIFEST, "response exceeds $maxBytes bytes")
                    out.write(buf, 0, n)
                }
            }
            return out.toByteArray()
        } catch (e: OtaException) {
            throw e
        } catch (e: IOException) {
            throw OtaException(OtaError.NETWORK, e.message ?: e.javaClass.simpleName, e)
        } finally {
            conn?.disconnect()
        }
    }

    /**
     * 下载到 [partFile]（不存在/不完整时从已有字节处 Range 续传；服务器不支持 Range 则重下）。
     * 返回时文件长度可能仍小于 expectedSize（调用方按 size/SHA 校验判定失败）。
     */
    fun downloadResumable(
        url: String,
        partFile: File,
        expectedSize: Long,
        debug: Boolean = BuildConfig.DEBUG,
        onProgress: (Long, Long) -> Unit,
    ): File {
        if (!OtaLogic.isAllowedDownloadUrl(url, debug)) throw OtaException(OtaError.URL, "url not allowed")
        if (expectedSize <= 0L) throw OtaException(OtaError.SIZE, "invalid expected size")
        partFile.parentFile?.mkdirs()
        var existing = if (partFile.exists()) partFile.length() else 0L
        if (existing > expectedSize) {
            partFile.delete()
            existing = 0L
        }
        onProgress(existing, expectedSize)
        var lastError: OtaException? = null
        for (attempt in 1..MAX_DOWNLOAD_ATTEMPTS) {
            try {
                existing = downloadAttempt(url, partFile, expectedSize, existing, onProgress)
                if (existing == expectedSize) return partFile
                lastError = OtaException(OtaError.DOWNLOAD, "incomplete download ($existing/$expectedSize)")
            } catch (e: OtaException) {
                lastError = e
                if (e.code == OtaError.SIZE || e.code == OtaError.URL) {
                    if (e.code == OtaError.SIZE) partFile.delete()
                    throw e
                }
                if (e is OtaHttpException && e.status !in 500..599 && e.status != 408 && e.status != 429) throw e
                if (partFile.exists() && partFile.length() > expectedSize) partFile.delete()
            }
            if (attempt < MAX_DOWNLOAD_ATTEMPTS) {
                existing = if (partFile.exists()) partFile.length() else 0L
                try {
                    Thread.sleep(500L * attempt)
                } catch (ie: InterruptedException) {
                    Thread.currentThread().interrupt()
                    throw OtaException(OtaError.DOWNLOAD, "interrupted", ie)
                }
            }
        }
        throw lastError ?: OtaException(OtaError.DOWNLOAD, "download failed")
    }

    private fun downloadAttempt(
        url: String,
        partFile: File,
        expectedSize: Long,
        startExisting: Long,
        onProgress: (Long, Long) -> Unit,
        allowReset: Boolean = true,
    ): Long {
        val conn = try {
            open(url, startExisting)
        } catch (e: IOException) {
            throw OtaException(OtaError.NETWORK, e.message ?: e.javaClass.simpleName, e)
        }
        try {
            val code = conn.responseCode
            var existing = startExisting
            var append = false
            when (code) {
                206 -> {
                    val range = conn.getHeaderField("Content-Range")
                    if (existing == 0L || range == null || !range.startsWith("bytes $existing-")) {
                        conn.disconnect()
                        if (!allowReset) throw OtaException(OtaError.DOWNLOAD, "bad Content-Range")
                        partFile.delete()
                        return downloadAttempt(url, partFile, expectedSize, 0L, onProgress, allowReset = false)
                    }
                    append = true
                }
                200 -> {
                    existing = 0L
                    append = false
                }
                416 -> {
                    conn.disconnect()
                    if (existing == expectedSize) return existing
                    if (!allowReset) throw OtaException(OtaError.DOWNLOAD, "HTTP 416")
                    partFile.delete()
                    return downloadAttempt(url, partFile, expectedSize, 0L, onProgress, allowReset = false)
                }
                else -> throw OtaHttpException(code)
            }
            conn.inputStream.use { ins ->
                FileOutputStream(partFile, append).use { fos ->
                    val buf = ByteArray(64 * 1024)
                    var downloaded = existing
                    var lastNotify = 0L
                    onProgress(downloaded, expectedSize)
                    while (true) {
                        val n = ins.read(buf)
                        if (n < 0) break
                        fos.write(buf, 0, n)
                        downloaded += n
                        if (downloaded > expectedSize) {
                            throw OtaException(OtaError.SIZE, "downloaded exceeds expected size")
                        }
                        if (downloaded - lastNotify >= 256 * 1024) {
                            lastNotify = downloaded
                            onProgress(downloaded, expectedSize)
                        }
                    }
                    onProgress(downloaded, expectedSize)
                    return downloaded
                }
            }
        } catch (e: IOException) {
            throw OtaException(OtaError.NETWORK, e.message ?: e.javaClass.simpleName, e)
        } finally {
            conn.disconnect()
        }
    }

    private fun open(url: String, rangeFrom: Long = 0L): HttpURLConnection {
        val conn = URL(url).openConnection() as HttpURLConnection
        conn.requestMethod = "GET"
        conn.connectTimeout = CONNECT_TIMEOUT_MS
        conn.readTimeout = READ_TIMEOUT_MS
        conn.instanceFollowRedirects = true
        conn.useCaches = false
        conn.setRequestProperty("Cache-Control", "no-cache")
        conn.setRequestProperty("Accept", "*/*")
        conn.setRequestProperty("User-Agent", "Jmail-Android-OTA/1")
        if (rangeFrom > 0L) conn.setRequestProperty("Range", "bytes=$rangeFrom-")
        return conn
    }
}
