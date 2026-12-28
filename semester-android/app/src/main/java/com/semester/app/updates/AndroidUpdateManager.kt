package com.semester.app.updates

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.FileProvider
import com.semester.app.BuildConfig
import net.i2p.crypto.eddsa.EdDSAEngine
import net.i2p.crypto.eddsa.EdDSAPublicKey
import net.i2p.crypto.eddsa.spec.EdDSANamedCurveTable
import net.i2p.crypto.eddsa.spec.EdDSAPublicKeySpec
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.ResponseBody
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileOutputStream
import java.net.URI
import java.nio.ByteBuffer
import java.nio.charset.CodingErrorAction
import java.security.MessageDigest
import java.util.Base64
import java.util.concurrent.TimeUnit

data class AndroidRelease(
    val version: String,
    val versionCode: Int,
    val assetName: String,
    val downloadUrl: String,
    val assetSize: Long,
    val sha256: String?,
    val checksumsUrl: String? = null,
    val checksumsSigUrl: String? = null,
    val releaseUrl: String,
    val notes: String,
)

class UpdateFeedNotPublishedException : Exception("No Android update release has been published yet")

/** Fetches latest release from GitHub Releases API, verifies SHA-256, and installs via PackageInstaller session. */
class AndroidUpdateManager(context: Context) {
    private val appContext = context.applicationContext
    private val client = OkHttpClient.Builder()
        .connectTimeout(15, TimeUnit.SECONDS)
        .readTimeout(45, TimeUnit.SECONDS)
        .callTimeout(180, TimeUnit.SECONDS)
        .followRedirects(true)
        .build()

    fun isAutomaticCheckDue(): Boolean {
        val prefs = appContext.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE)
        if (prefs.getBoolean(UPDATE_PENDING, false)) return true
        val lastCheck = prefs.getLong(LAST_SUCCESSFUL_CHECK, 0L)
        val now = System.currentTimeMillis()
        return lastCheck <= 0L || now < lastCheck || now - lastCheck >= CHECK_INTERVAL_MS
    }

    fun recordSuccessfulCheck(updateAvailable: Boolean) {
        appContext.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE)
            .edit()
            .putLong(LAST_SUCCESSFUL_CHECK, System.currentTimeMillis())
            .putBoolean(UPDATE_PENDING, updateAvailable)
            .apply()
    }

    fun cleanupStaleUpdates() {
        runCatching {
            val dir = File(appContext.cacheDir, "updates")
            if (dir.exists()) dir.deleteRecursively()
        }
    }

    /** Queries GitHub latest release and returns it only when newer than the installed app version. */
    fun checkForUpdate(): AndroidRelease? {
        val request = Request.Builder()
            .url(LATEST_RELEASE_API)
            .header("Cache-Control", "no-cache")
            .header("Accept", "application/vnd.github+json")
            .header("User-Agent", "Semester-Android/${BuildConfig.VERSION_NAME}")
            .build()

        client.newCall(request).execute().use { response ->
            if (response.code == 404) throw UpdateFeedNotPublishedException()
            if (response.code == 403 || response.code == 429) {
                error("GitHub API rate limit reached; try again shortly")
            }
            if (!response.isSuccessful) error("GitHub returned HTTP ${response.code}")
            val body = response.body?.string() ?: error("GitHub returned an empty response")
            val json = JSONObject(body)

            val rawTag = json.optString("tag_name").trim()
            val latestVersion = rawTag.removePrefix("v").removePrefix("V")
            val latestCode = semverToVersionCode(latestVersion)
                ?: error("Latest release tag is not valid semver: $rawTag")

            if (!isNewerVersion(BuildConfig.VERSION_NAME, latestVersion)) {
                return null
            }

            val rawReleaseUrl = json.optString("html_url").trim()
            val releaseUrl = if (rawReleaseUrl.startsWith("https://", ignoreCase = true)) {
                rawReleaseUrl
            } else {
                "$REPO_URL/releases/latest"
            }
            val notes = json.optString("body").trim()
            val assets = json.optJSONArray("assets") ?: JSONArray()
            val picked = selectApkAsset(assets)
                ?: return null

            val (assetName, downloadUrl, assetSize, sha256) = picked
            require(isTrustedReleaseUrl(downloadUrl)) { "Release APK URL points outside the official Semester repository" }
            if (sha256 != null) {
                require(SHA256_PATTERN.matches(sha256)) { "Release APK contains an invalid SHA-256 digest" }
            }

            fun findAssetUrl(targetName: String): String? {
                for (i in 0 until assets.length()) {
                    val obj = assets.optJSONObject(i) ?: continue
                    val name = obj.optString("name").trim()
                    if (name.equals(targetName, ignoreCase = true)) {
                        val url = obj.optString("browser_download_url").trim()
                        return url.takeIf { isTrustedReleaseUrl(it) }
                    }
                }
                return null
            }

            return AndroidRelease(
                version = latestVersion,
                versionCode = latestCode,
                assetName = assetName,
                downloadUrl = downloadUrl,
                assetSize = assetSize,
                sha256 = sha256,
                checksumsUrl = findAssetUrl("checksums-sha256.txt"),
                checksumsSigUrl = findAssetUrl("checksums-sha256.txt.sig"),
                releaseUrl = releaseUrl,
                notes = notes,
            )
        }
    }

    private fun selectApkAsset(assets: JSONArray): Quad? {
        fun find(predicate: (String) -> Boolean): Quad? {
            for (i in 0 until assets.length()) {
                val obj = assets.optJSONObject(i) ?: continue
                val name = obj.optString("name").trim()
                val lower = name.lowercase()
                if (predicate(lower)) {
                    val url = obj.optString("browser_download_url").trim()
                    if (url.isEmpty()) continue
                    val size = obj.optLong("size", 0L)
                    val digest = obj.optString("digest").trim()
                        .takeIf { it.startsWith("sha256:", ignoreCase = true) }
                        ?.substringAfter(':')
                        ?.lowercase()
                    return Quad(name, url, size, digest)
                }
            }
            return null
        }

        // Standard name: Semester-<version>-android-universal.apk; fallback to legacy names.
        return find { it.endsWith("-android-universal.apk") }
            ?: find { it == "semester-android.apk" }
            ?: find { it.endsWith(".apk") }
    }

    /** Downloads to cache, verifies Ed25519 manifest + SHA-256 (failing closed), then atomically exposes the APK. */
    fun downloadAndVerify(release: AndroidRelease): File {
        require(isTrustedReleaseUrl(release.downloadUrl)) { "Refusing an untrusted APK URL" }
        val expectedSha256 = when {
            release.checksumsUrl != null && release.checksumsSigUrl != null -> {
                fetchVerifiedManifestHash(release.checksumsUrl, release.checksumsSigUrl, release.assetName)
            }
            release.sha256 != null -> {
                require(SHA256_PATTERN.matches(release.sha256)) { "Release APK contains an invalid SHA-256 digest" }
                release.sha256.lowercase()
            }
            else -> error("Release is missing both a signed checksum manifest and SHA-256 digest; refusing unverified install")
        }

        val directory = File(appContext.cacheDir, "updates").apply {
            if (!exists() && !mkdirs()) error("Could not create the update cache")
        }
        val safeName = release.assetName.replace(Regex("[^A-Za-z0-9._-]"), "_")
        val apkFile = File(directory, safeName)
        if (apkFile.isFile && apkFile.length() in 1..MAX_APK_BYTES) {
            if (sha256(apkFile).equals(expectedSha256, ignoreCase = true)) {
                return apkFile
            }
        }

        val partialFile = File(directory, ".$safeName.part")
        partialFile.delete()
        val request = Request.Builder()
            .url(release.downloadUrl)
            .header("User-Agent", "Semester-Android/${BuildConfig.VERSION_NAME}")
            .build()
        try {
            client.newCall(request).execute().use { response ->
                require(isTrustedReleaseUrl(response.request.url.toString())) {
                    "APK download redirected to an untrusted host"
                }
                if (!response.isSuccessful) error("APK download returned HTTP ${response.code}")
                val body = response.body ?: error("APK download was empty")
                require(body.contentLength() <= MAX_APK_BYTES) { "APK is larger than the allowed download limit" }

                val digest = MessageDigest.getInstance("SHA-256")
                var total = 0L
                val firstTwo = ByteArray(2)
                var headerSeen = 0
                body.byteStream().use { input ->
                    FileOutputStream(partialFile).use { output ->
                        val buffer = ByteArray(DEFAULT_BUFFER_SIZE)
                        while (true) {
                            val count = input.read(buffer)
                            if (count < 0) break
                            var i = 0
                            while (headerSeen < 2 && i < count) {
                                firstTwo[headerSeen] = buffer[i]
                                headerSeen++
                                i++
                            }
                            total += count
                            require(total <= MAX_APK_BYTES) { "APK is larger than the allowed download limit" }
                            digest.update(buffer, 0, count)
                            output.write(buffer, 0, count)
                        }
                        output.fd.sync()
                    }
                }
                require(total > 0 && headerSeen == 2 && firstTwo[0] == 0x50.toByte() && firstTwo[1] == 0x4b.toByte()) {
                    "Downloaded file is not a valid Android APK"
                }
                val actualDigest = digest.digest().joinToString("") { "%02x".format(it) }
                require(actualDigest.equals(expectedSha256, ignoreCase = true)) {
                    "APK SHA-256 verification failed; the file was discarded"
                }
            }

            if (apkFile.exists() && !apkFile.delete()) error("Could not replace the previous update file")
            if (!partialFile.renameTo(apkFile)) error("Could not finalize the verified update file")
            return apkFile
        } catch (error: Throwable) {
            partialFile.delete()
            throw error
        }
    }

    private fun readBytesBounded(body: ResponseBody, maxBytes: Int, label: String): ByteArray {
        val len = body.contentLength()
        require(len <= maxBytes.toLong()) { "$label exceeds the allowed size limit" }
        val out = ByteArrayOutputStream()
        body.byteStream().use { input ->
            val buf = ByteArray(4096)
            var total = 0
            while (true) {
                val n = input.read(buf)
                if (n < 0) break
                total += n
                require(total <= maxBytes) { "$label exceeds the allowed size limit" }
                out.write(buf, 0, n)
            }
        }
        return out.toByteArray()
    }

    private fun fetchVerifiedManifestHash(
        checksumsUrl: String,
        sigUrl: String,
        assetName: String,
    ): String {
        require(isTrustedReleaseUrl(checksumsUrl) && isTrustedReleaseUrl(sigUrl)) {
            "Checksums URL points outside the official Semester repository"
        }

        val sumsReq = Request.Builder()
            .url(checksumsUrl)
            .header("User-Agent", "Semester-Android/${BuildConfig.VERSION_NAME}")
            .build()
        val manifestBytes = client.newCall(sumsReq).execute().use { res ->
            require(isTrustedReleaseUrl(res.request.url.toString())) {
                "Checksums download redirected to an untrusted host"
            }
            if (!res.isSuccessful) error("Checksums fetch returned HTTP ${res.code}")
            val body = res.body ?: error("Release checksums response was empty")
            readBytesBounded(body, MAX_MANIFEST_BYTES, "Release checksums")
        }

        val sigReq = Request.Builder()
            .url(sigUrl)
            .header("User-Agent", "Semester-Android/${BuildConfig.VERSION_NAME}")
            .build()
        val sigText = client.newCall(sigReq).execute().use { res ->
            require(isTrustedReleaseUrl(res.request.url.toString())) {
                "Signature download redirected to an untrusted host"
            }
            if (!res.isSuccessful) error("Signature fetch returned HTTP ${res.code}")
            val body = res.body ?: error("Checksum signature response was empty")
            String(readBytesBounded(body, MAX_SIGNATURE_BYTES, "Checksum signature"), Charsets.UTF_8)
        }

        verifyEd25519Signature(manifestBytes, sigText, UPDATE_SIGNING_PUBLIC_KEY_B64)

        val manifestText = runCatching {
            Charsets.UTF_8.newDecoder()
                .onMalformedInput(CodingErrorAction.REPORT)
                .onUnmappableCharacter(CodingErrorAction.REPORT)
                .decode(ByteBuffer.wrap(manifestBytes))
                .toString()
        }.getOrElse { error("Release checksums manifest is not valid UTF-8") }

        return parseChecksumForAsset(manifestText, assetName)
            ?: error("Signed manifest does not contain a checksum for $assetName")
    }

    fun canInstallPackages(): Boolean = Build.VERSION.SDK_INT < Build.VERSION_CODES.O ||
        appContext.packageManager.canRequestPackageInstalls()

    fun installPermissionIntent(): Intent = Intent(
        Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
        Uri.parse("package:${appContext.packageName}"),
    ).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)

    /**
     * Installs via PackageInstaller session with USER_ACTION_NOT_REQUIRED on Android 12+
     * (truly unattended once Semester is the installer of record). On older Android or
     * if the system still requests confirmation, UpdateInstallReceiver launches the prompt.
     */
    fun installViaPackageInstaller(apkFile: File): Boolean {
        val updatesDir = File(appContext.cacheDir, "updates").canonicalPath + File.separator
        require(apkFile.canonicalPath.startsWith(updatesDir)) {
            "Refusing to install a file outside the update cache"
        }

        val packageInstaller = appContext.packageManager.packageInstaller
        val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply {
            setAppPackageName(appContext.packageName)
            setSize(apkFile.length())
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
            }
        }

        val sessionId = packageInstaller.createSession(params)
        packageInstaller.openSession(sessionId).use { session ->
            session.openWrite("semester_update", 0, apkFile.length()).use { out ->
                apkFile.inputStream().use { input ->
                    input.copyTo(out)
                }
                session.fsync(out)
            }

            val callbackIntent = Intent(appContext, UpdateInstallReceiver::class.java).apply {
                action = UpdateInstallReceiver.ACTION_INSTALL_STATUS
            }
            val flags = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_MUTABLE
            } else {
                PendingIntent.FLAG_UPDATE_CURRENT
            }
            val pendingIntent = PendingIntent.getBroadcast(appContext, sessionId, callbackIntent, flags)
            session.commit(pendingIntent.intentSender)
        }
        return true
    }

    /** Fallback system installer intent for older Android versions or if session creation fails. */
    fun installerIntent(apkFile: File): Intent {
        require(apkFile.canonicalPath.startsWith(File(appContext.cacheDir, "updates").canonicalPath + File.separator)) {
            "Refusing to install a file outside the update cache"
        }
        val uri = FileProvider.getUriForFile(
            appContext,
            "${BuildConfig.APPLICATION_ID}.fileprovider",
            apkFile,
        )
        return Intent(Intent.ACTION_VIEW)
            .setDataAndType(uri, APK_MIME_TYPE)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
    }

    private fun sha256(file: File): String {
        val digest = MessageDigest.getInstance("SHA-256")
        file.inputStream().buffered().use { input ->
            val buffer = ByteArray(DEFAULT_BUFFER_SIZE)
            while (true) {
                val count = input.read(buffer)
                if (count < 0) break
                digest.update(buffer, 0, count)
            }
        }
        return digest.digest().joinToString("") { "%02x".format(it) }
    }

    private data class Quad(
        val name: String,
        val url: String,
        val size: Long,
        val sha256: String?,
    )

    companion object {
        const val REPO_URL = "https://github.com/kuberbassi/semester"
        private const val LATEST_RELEASE_API = "https://api.github.com/repos/kuberbassi/semester/releases/latest"
        private const val RELEASE_DOWNLOAD_PATH = "/kuberbassi/semester/releases/download/"
        private const val PREFERENCES = "semester_updates"
        private const val LAST_SUCCESSFUL_CHECK = "last_successful_check_ms"
        private const val UPDATE_PENDING = "update_pending"
        private const val CHECK_INTERVAL_MS = 6L * 60L * 60L * 1000L
        private const val APK_MIME_TYPE = "application/vnd.android.package-archive"
        private const val MAX_APK_BYTES = 250L * 1024L * 1024L
        private const val MAX_MANIFEST_BYTES = 1024 * 1024
        private const val MAX_SIGNATURE_BYTES = 16 * 1024
        internal const val UPDATE_SIGNING_PUBLIC_KEY_B64 =
            "MCowBQYDK2VwAyEAimAJ8pMqOmExuQNUjeF1AIj7NJBqrvf3vjRpcJ795E4="
        // RFC 8410 DER SPKI prefix for a 32-byte raw Ed25519 public key.
        internal val ED25519_SPKI_PREFIX = byteArrayOf(
            0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00,
        )
        private val SHA256_PATTERN = Regex("[a-f0-9]{64}")

        internal fun isTrustedReleaseUrl(rawUrl: String): Boolean = runCatching {
            val uri = URI(rawUrl.trim())
            val schemeOk = uri.scheme?.equals("https", ignoreCase = true) == true
            val portOk = uri.port == -1 || uri.port == 443
            val noCreds = uri.rawUserInfo == null
            val host = uri.host?.lowercase().orEmpty()
            val normPath = uri.normalize().rawPath.orEmpty()
            schemeOk && portOk && noCreds && (
                (host == "github.com" && normPath.startsWith(RELEASE_DOWNLOAD_PATH)) ||
                    host == "objects.githubusercontent.com" ||
                    host == "release-assets.githubusercontent.com"
                )
        }.getOrDefault(false)

        internal fun verifyEd25519Signature(
            manifest: ByteArray,
            sigB64: String,
            spkiPubB64: String = UPDATE_SIGNING_PUBLIC_KEY_B64,
        ) {
            val spki = runCatching { Base64.getDecoder().decode(spkiPubB64.trim()) }
                .getOrElse { error("Embedded Ed25519 public key is invalid base64") }
            check(spki.size == 44 && spki.copyOfRange(0, ED25519_SPKI_PREFIX.size).contentEquals(ED25519_SPKI_PREFIX)) {
                "Embedded Ed25519 public key has unexpected DER SPKI header"
            }
            val sig = runCatching { Base64.getDecoder().decode(sigB64.trim()) }
                .getOrElse { error("Update manifest signature is invalid base64") }
            check(sig.size == 64) {
                "Update manifest signature has unexpected length"
            }
            val rawKey = spki.copyOfRange(ED25519_SPKI_PREFIX.size, spki.size)
            val spec = EdDSANamedCurveTable.ED_25519_CURVE_SPEC
            val publicKey = EdDSAPublicKey(EdDSAPublicKeySpec(rawKey, spec))
            val engine = EdDSAEngine(MessageDigest.getInstance(spec.hashAlgorithm))
            engine.initVerify(publicKey)
            val valid = runCatching { engine.verifyOneShot(manifest, sig) }.getOrDefault(false)
            check(valid) { "Ed25519 signature verification failed for release checksums" }
        }

        internal fun parseChecksumForAsset(manifest: String, assetName: String): String? {
            for (line in manifest.lineSequence()) {
                val parts = line.trim().split(Regex("""\s+"""))
                if (parts.size < 2) continue
                val hash = parts[0].lowercase()
                val name = parts[1].removePrefix("*")
                if (name.equals(assetName, ignoreCase = true) && SHA256_PATTERN.matches(hash)) {
                    return hash
                }
            }
            return null
        }

        internal fun parseSemverTuple(raw: String): Triple<Int, Int, Int>? {
            val cleaned = raw.trim().removePrefix("v").removePrefix("V")
            val core = cleaned.substringBefore('-').substringBefore('+')
            val parts = core.split('.')
            val major = parts.getOrNull(0)?.toIntOrNull() ?: return null
            val minor = parts.getOrNull(1)?.toIntOrNull() ?: 0
            val patch = parts.getOrNull(2)?.toIntOrNull() ?: 0
            return Triple(major, minor, patch)
        }

        internal fun semverToVersionCode(raw: String): Int? {
            val (maj, min, pat) = parseSemverTuple(raw) ?: return null
            return maj * 1_000_000 + min * 1_000 + pat
        }

        internal fun isNewerVersion(current: String, latest: String): Boolean {
            val cur = parseSemverTuple(current) ?: return false
            val lat = parseSemverTuple(latest) ?: return false
            if (lat.first != cur.first) return lat.first > cur.first
            if (lat.second != cur.second) return lat.second > cur.second
            return lat.third > cur.third
        }
    }
}
