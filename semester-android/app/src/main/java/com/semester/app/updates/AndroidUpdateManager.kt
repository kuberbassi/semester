package com.semester.app.updates

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.FileProvider
import com.semester.app.BuildConfig
import okhttp3.OkHttpClient
import okhttp3.Request
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.security.MessageDigest
import java.util.concurrent.TimeUnit

data class AndroidRelease(
    val version: String,
    val versionCode: Int,
    val downloadUrl: String,
    val sha256: String,
    val notes: String,
)

class UpdateFeedNotPublishedException : Exception("No Android update release has been published yet")

/** Fetches release metadata from this project's public GitHub Releases and verifies APK bytes. */
class AndroidUpdateManager(context: Context) {
    private val appContext = context.applicationContext
    private val client = OkHttpClient.Builder()
        .connectTimeout(10, TimeUnit.SECONDS)
        .readTimeout(30, TimeUnit.SECONDS)
        .callTimeout(60, TimeUnit.SECONDS)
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

    /** Returns the release only when its monotonically increasing versionCode is newer. */
    fun checkForUpdate(): AndroidRelease? {
        val request = Request.Builder()
            .url(MANIFEST_URL)
            .header("Cache-Control", "no-cache")
            .header("Accept", "application/json")
            .build()

        client.newCall(request).execute().use { response ->
            if (response.code == 404) throw UpdateFeedNotPublishedException()
            if (!response.isSuccessful) error("Update service returned HTTP ${response.code}")
            val body = response.body?.string() ?: error("Update service returned an empty response")
            val json = JSONObject(body)
            val version = json.optString("version").trim()
            val versionCode = json.optInt("version_code", -1)
            val url = json.optString("url").trim()
            val sha256 = json.optString("sha256").trim().lowercase()
            val notes = json.optString("notes").trim()

            require(VERSION_PATTERN.matches(version)) { "Update manifest contains an invalid version" }
            require(versionCode > 0) { "Update manifest contains an invalid version code" }
            require(isTrustedReleaseUrl(url)) { "Update manifest contains an untrusted APK URL" }
            require(SHA256_PATTERN.matches(sha256)) { "Update manifest contains an invalid SHA-256 digest" }

            if (versionCode <= BuildConfig.VERSION_CODE) return null
            return AndroidRelease(version, versionCode, url, sha256, notes)
        }
    }

    /** Downloads to cache, bounds the size, checks SHA-256, then atomically exposes the APK. */
    fun downloadAndVerify(release: AndroidRelease): File {
        require(isTrustedReleaseUrl(release.downloadUrl)) { "Refusing an untrusted APK URL" }
        val directory = File(appContext.cacheDir, "updates").apply {
            if (!exists() && !mkdirs()) error("Could not create the update cache")
        }
        val safeVersion = release.version.replace(Regex("[^A-Za-z0-9._+-]"), "_")
        val apkFile = File(directory, "Semester-$safeVersion.apk")
        if (apkFile.isFile && apkFile.length() in 1..MAX_APK_BYTES && sha256(apkFile) == release.sha256) {
            return apkFile
        }

        val partialFile = File(directory, ".$safeVersion.apk.part")
        partialFile.delete()
        val request = Request.Builder().url(release.downloadUrl).build()
        try {
            client.newCall(request).execute().use { response ->
                if (!response.isSuccessful) error("APK download returned HTTP ${response.code}")
                val responseHost = response.request.url.host
                require(response.request.url.isHttps && responseHost in RELEASE_ASSET_HOSTS) {
                    "APK download redirected to an untrusted host"
                }
                val body = response.body ?: error("APK download was empty")
                require(body.contentLength() <= MAX_APK_BYTES) { "APK is larger than the allowed download limit" }

                val digest = MessageDigest.getInstance("SHA-256")
                var total = 0L
                body.byteStream().use { input ->
                    FileOutputStream(partialFile).use { output ->
                        val buffer = ByteArray(DEFAULT_BUFFER_SIZE)
                        while (true) {
                            val count = input.read(buffer)
                            if (count < 0) break
                            total += count
                            require(total <= MAX_APK_BYTES) { "APK is larger than the allowed download limit" }
                            digest.update(buffer, 0, count)
                            output.write(buffer, 0, count)
                        }
                        output.fd.sync()
                    }
                }
                require(total > 0) { "APK download was empty" }
                val actualDigest = digest.digest().joinToString("") { "%02x".format(it) }
                require(actualDigest == release.sha256) { "APK verification failed; the file was discarded" }
            }

            if (apkFile.exists() && !apkFile.delete()) error("Could not replace the previous update file")
            if (!partialFile.renameTo(apkFile)) error("Could not finalize the verified update file")
            return apkFile
        } catch (error: Throwable) {
            partialFile.delete()
            throw error
        }
    }

    fun canInstallPackages(): Boolean = Build.VERSION.SDK_INT < Build.VERSION_CODES.O ||
        appContext.packageManager.canRequestPackageInstalls()

    fun installPermissionIntent(): Intent = Intent(
        Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
        Uri.parse("package:${appContext.packageName}"),
    )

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

    private fun isTrustedReleaseUrl(rawUrl: String): Boolean = runCatching {
        val uri = Uri.parse(rawUrl)
        uri.scheme == "https" && uri.host == "github.com" &&
            (uri.path?.startsWith(RELEASE_DOWNLOAD_PATH) == true || uri.path == LATEST_APK_PATH)
    }.getOrDefault(false)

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

    companion object {
        private const val PREFERENCES = "semester_updates"
        private const val LAST_SUCCESSFUL_CHECK = "last_successful_check_ms"
        private const val UPDATE_PENDING = "update_pending"
        private const val CHECK_INTERVAL_MS = 24L * 60L * 60L * 1000L
        private const val MANIFEST_URL = "https://github.com/kuberbassi/semester/releases/latest/download/android-latest.json"
        private const val RELEASE_DOWNLOAD_PATH = "/kuberbassi/semester/releases/download/"
        private const val LATEST_APK_PATH = "/kuberbassi/semester/releases/latest/download/Semester-android.apk"
        private const val APK_MIME_TYPE = "application/vnd.android.package-archive"
        private const val MAX_APK_BYTES = 250L * 1024L * 1024L
        private val VERSION_PATTERN = Regex("\\d+\\.\\d+\\.\\d+(?:[-+][A-Za-z0-9.-]+)?")
        private val SHA256_PATTERN = Regex("[a-f0-9]{64}")
        private val RELEASE_ASSET_HOSTS = setOf(
            "github.com",
            "release-assets.githubusercontent.com",
            "objects.githubusercontent.com",
        )
    }
}
