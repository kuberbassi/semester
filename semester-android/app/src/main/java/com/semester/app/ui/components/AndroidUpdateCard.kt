package com.semester.app.ui.components

import android.content.Intent
import android.net.Uri
import android.os.Build
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.semester.app.BuildConfig
import com.semester.app.ui.theme.LocalIsDarkTheme
import com.semester.app.ui.theme.SemesterColors
import com.semester.app.updates.AndroidRelease
import com.semester.app.updates.AndroidUpdateManager
import com.semester.app.updates.UpdateFeedNotPublishedException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File

@Composable
fun AndroidUpdateCard() {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val isDark = LocalIsDarkTheme.current
    val manager = remember(context) { AndroidUpdateManager(context) }

    var release by remember { mutableStateOf<AndroidRelease?>(null) }
    var downloadedApk by remember { mutableStateOf<File?>(null) }
    var checking by remember { mutableStateOf(false) }
    var downloading by remember { mutableStateOf(false) }
    var lastCheckAtMs by remember { mutableStateOf(0L) }
    var message by remember { mutableStateOf("Checks GitHub Releases automatically on launch and every 6 hours.") }
    var checkFailed by remember { mutableStateOf(false) }

    suspend fun installApk(apk: File) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && !manager.canInstallPackages()) {
            context.startActivity(manager.installPermissionIntent())
            message = "Allow Semester to install updates in Android settings, then tap Install update again."
            return
        }
        val sessionOk = runCatching {
            manager.installViaPackageInstaller(apk)
        }.getOrDefault(false)
        if (!sessionOk) {
            context.startActivity(manager.installerIntent(apk))
        } else {
            message = "Update handed off to Android installer."
        }
    }

    suspend fun checkForUpdates(manual: Boolean = false) {
        if (checking || downloading) return
        val now = android.os.SystemClock.elapsedRealtime()
        if (manual && now - lastCheckAtMs < 2_500L) return
        lastCheckAtMs = now
        checking = true
        checkFailed = false
        message = "Checking the official Semester release…"
        try {
            val available = withContext(Dispatchers.IO) { manager.checkForUpdate() }
            release = available
            downloadedApk = null
            manager.recordSuccessfulCheck(available != null)
            message = if (available == null) {
                "You’re up to date · v${BuildConfig.VERSION_NAME}"
            } else {
                "Version ${available.version} is ready to install."
            }
        } catch (error: Exception) {
            if (error is UpdateFeedNotPublishedException) {
                release = null
                downloadedApk = null
                manager.recordSuccessfulCheck(false)
                message = "No Android release has been published yet. Check again after the next release."
            } else {
                checkFailed = true
                message = error.message?.take(180)?.let { "Couldn’t check for updates: $it" }
                    ?: "Couldn’t check for updates. Try again when online."
            }
        } finally {
            checking = false
        }
    }

    LaunchedEffect(manager) {
        if (manager.isAutomaticCheckDue()) checkForUpdates()
    }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .liquidGlass(shape = RoundedCornerShape(24.dp), accentTint = SemesterColors.BrandCobalt)
            .padding(18.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Rounded.Download, contentDescription = null, tint = MaterialTheme.colorScheme.primary, modifier = Modifier.size(26.dp))
            Spacer(Modifier.width(10.dp))
            Column(modifier = Modifier.weight(1f)) {
                Text("App updates", style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.onSurface, fontWeight = FontWeight.Bold)
                Text("Installed version · v${BuildConfig.VERSION_NAME}", style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            if (checking || downloading) CircularProgressIndicator(modifier = Modifier.size(20.dp), strokeWidth = 2.dp)
        }

        Text(message, style = MaterialTheme.typography.bodySmall, color = if (checkFailed) SemesterColors.CriticalCrimson else MaterialTheme.colorScheme.onSurfaceVariant)

        val cleanedNotes = remember(release?.notes) {
            release?.notes?.let(::cleanReleaseNotes).orEmpty()
        }
        if (cleanedNotes.isNotBlank()) {
            Text(
                cleanedNotes.take(400),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurface,
                maxLines = 5,
                overflow = TextOverflow.Ellipsis,
            )
        }

        val currentRelease = release
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (currentRelease != null && downloadedApk == null) {
                Button(
                    onClick = {
                        scope.launch {
                            downloading = true
                            checkFailed = false
                            message = "Downloading and verifying the signed APK…"
                            try {
                                val apk = withContext(Dispatchers.IO) { manager.downloadAndVerify(currentRelease) }
                                downloadedApk = apk
                                installApk(apk)
                            } catch (error: Exception) {
                                checkFailed = true
                                message = error.message?.take(180)?.let { "Download failed: $it" }
                                    ?: "Download failed. Check your connection and retry."
                            } finally {
                                downloading = false
                            }
                        }
                    },
                    enabled = !checking && !downloading,
                    shape = RoundedCornerShape(14.dp),
                    modifier = Modifier.fillMaxWidth().height(44.dp),
                    colors = ButtonDefaults.buttonColors(containerColor = MaterialTheme.colorScheme.primary),
                ) {
                    Text(
                        if (downloading) "Downloading…" else "Download & install",
                        color = MaterialTheme.colorScheme.onPrimary,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                        softWrap = false,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }

            if (downloadedApk != null) {
                Button(
                    onClick = {
                        val apk = downloadedApk ?: return@Button
                        scope.launch {
                            try {
                                installApk(apk)
                            } catch (error: Exception) {
                                checkFailed = true
                                message = error.message?.take(180)?.let { "Couldn’t start installer: $it" }
                                    ?: "Couldn’t start installer."
                            }
                        }
                    },
                    shape = RoundedCornerShape(14.dp),
                    modifier = Modifier.fillMaxWidth().height(44.dp),
                    colors = ButtonDefaults.buttonColors(containerColor = SemesterColors.SafeEmerald),
                ) {
                    Text(
                        "Install update",
                        color = if (isDark) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.onPrimary,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                        softWrap = false,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Button(
                    onClick = { scope.launch { checkForUpdates(manual = true) } },
                    enabled = !checking && !downloading,
                    shape = RoundedCornerShape(14.dp),
                    modifier = Modifier.weight(1f).height(44.dp),
                    colors = ButtonDefaults.buttonColors(containerColor = MaterialTheme.colorScheme.surfaceVariant),
                ) {
                    Text(
                        if (checking) "Checking…" else "Check now",
                        color = MaterialTheme.colorScheme.onSurface,
                        maxLines = 1,
                        softWrap = false,
                        overflow = TextOverflow.Ellipsis,
                    )
                }

                OutlinedButton(
                    onClick = {
                        val targetUrl = currentRelease?.releaseUrl?.takeIf { it.isNotBlank() }
                            ?: "https://github.com/kuberbassi/semester"
                        runCatching {
                            context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(targetUrl)))
                        }.onFailure {
                            checkFailed = true
                            message = "Couldn’t open GitHub release page."
                        }
                    },
                    shape = RoundedCornerShape(14.dp),
                    modifier = Modifier.weight(1f).height(44.dp),
                ) {
                    Text(
                        if (currentRelease != null) "Release notes" else "GitHub",
                        color = MaterialTheme.colorScheme.onSurface,
                        maxLines = 1,
                        softWrap = false,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }

        androidx.compose.material3.HorizontalDivider(color = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.08f))
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Row(
                modifier = Modifier.clickable {
                    runCatching {
                        context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("https://kuberbassi.com")))
                    }
                },
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                androidx.compose.foundation.Image(
                    imageVector = androidx.compose.ui.graphics.vector.ImageVector.Builder(
                        name = "Copyright",
                        defaultWidth = 14.dp,
                        defaultHeight = 14.dp,
                        viewportWidth = 256f,
                        viewportHeight = 256f,
                    ).addPath(
                        pathData = androidx.compose.ui.graphics.vector.PathParser().parsePathString(
                            "M128,24A104,104,0,1,0,232,128,104.11,104.11,0,0,0,128,24Zm0,192a88,88,0,1,1,88-88A88.1,88.1,0,0,1,128,216ZM96,128a32,32,0,0,0,57.6,19.2,8,8,0,0,1,12.8,9.61,48,48,0,1,1,0-57.62,8,8,0,0,1-12.8,9.61A32,32,0,0,0,96,128Z"
                        ).toNodes(),
                        fill = androidx.compose.ui.graphics.SolidColor(MaterialTheme.colorScheme.onSurfaceVariant),
                    ).build(),
                    contentDescription = null,
                    modifier = Modifier.size(14.dp),
                )
                Text(
                    "Kuber Bassi",
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    fontWeight = FontWeight.Medium,
                )
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                listOf(
                    Triple("Website", "https://semester.kuberbassi.com/", "M128,24h0A104,104,0,1,0,232,128,104.12,104.12,0,0,0,128,24Zm88,104a87.61,87.61,0,0,1-3.33,24H174.16a157.44,157.44,0,0,0,0-48h38.51A87.61,87.61,0,0,1,216,128ZM102,168H154a115.11,115.11,0,0,1-26,45A115.27,115.27,0,0,1,102,168Zm-3.9-16a140.84,140.84,0,0,1,0-48h59.88a140.84,140.84,0,0,1,0,48ZM40,128a87.61,87.61,0,0,1,3.33-24H81.84a157.44,157.44,0,0,0,0,48H43.33A87.61,87.61,0,0,1,40,128ZM154,88H102a115.11,115.11,0,0,1,26-45A115.27,115.27,0,0,1,154,88Zm52.33,0H170.71a135.28,135.28,0,0,0-22.3-45.6A88.29,88.29,0,0,1,206.37,88ZM107.59,42.4A135.28,135.28,0,0,0,85.29,88H49.63A88.29,88.29,0,0,1,107.59,42.4ZM49.63,168H85.29a135.28,135.28,0,0,0,22.3,45.6A88.29,88.29,0,0,1,49.63,168Zm98.78,45.6a135.28,135.28,0,0,0,22.3-45.6h35.66A88.29,88.29,0,0,1,148.41,213.6Z"),
                    Triple("GitHub", "https://github.com/kuberbassi/semester", "M208.31,75.68A59.78,59.78,0,0,0,202.93,28,8,8,0,0,0,196,24a59.75,59.75,0,0,0-48,24H124A59.75,59.75,0,0,0,76,24a8,8,0,0,0-6.93,4,59.78,59.78,0,0,0-5.38,47.68A58.14,58.14,0,0,0,56,104v8a56.06,56.06,0,0,0,48.44,55.47A39.8,39.8,0,0,0,96,192v8H72a24,24,0,0,1-24-24A40,40,0,0,0,8,136a8,8,0,0,0,0,16,24,24,0,0,1,24,24,40,40,0,0,0,40,40H96v16a8,8,0,0,0,16,0V192a24,24,0,0,1,48,0v40a8,8,0,0,0,16,0V192a39.8,39.8,0,0,0-8.44-24.53A56.06,56.06,0,0,0,216,112v-8A58.14,58.14,0,0,0,208.31,75.68ZM200,112a40,40,0,0,1-40,40H112a40,40,0,0,1-40-40v-8a41.74,41.74,0,0,1,6.9-22.48A8,8,0,0,0,80,73.83a43.81,43.81,0,0,1,.79-33.58,43.88,43.88,0,0,1,32.32,20.06A8,8,0,0,0,119.82,64h32.35a8,8,0,0,0,6.74-3.69,43.87,43.87,0,0,1,32.32-20.06A43.81,43.81,0,0,1,192,73.83a8.09,8.09,0,0,0,1,7.65A41.72,41.72,0,0,1,200,104Z"),
                    Triple("Email", "mailto:me@kuberbassi.com", "M224,48H32a8,8,0,0,0-8,8V192a16,16,0,0,0,16,16H216a16,16,0,0,0,16-16V56A8,8,0,0,0,224,48ZM203.43,64,128,133.15,52.57,64ZM216,192H40V74.19l82.59,75.71a8,8,0,0,0,10.82,0L216,74.19V192Z"),
                ).forEach { (desc, url, pathData) ->
                    androidx.compose.material3.IconButton(
                        onClick = {
                            runCatching {
                                context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
                            }
                        },
                        modifier = Modifier.size(34.dp),
                    ) {
                        androidx.compose.foundation.Image(
                            imageVector = androidx.compose.ui.graphics.vector.ImageVector.Builder(
                                name = desc,
                                defaultWidth = 17.dp,
                                defaultHeight = 17.dp,
                                viewportWidth = 256f,
                                viewportHeight = 256f,
                            ).addPath(
                                pathData = androidx.compose.ui.graphics.vector.PathParser().parsePathString(pathData).toNodes(),
                                fill = androidx.compose.ui.graphics.SolidColor(MaterialTheme.colorScheme.onSurface),
                            ).build(),
                            contentDescription = desc,
                            modifier = Modifier.size(17.dp),
                        )
                    }
                }
            }
        }
    }
}

private fun cleanReleaseNotes(raw: String): String {
    return raw
        .lineSequence()
        .map { it.trim() }
        .filterNot { line ->
            line.startsWith("**Full Changelog**:", ignoreCase = true) ||
                line.startsWith("Full Changelog:", ignoreCase = true) ||
                line.matches(Regex("""^https://github\.com/\S+/compare/\S+$"""))
        }
        .map { line ->
            line
                .replace(Regex("""^#{1,6}\s*"""), "")
                .replace("**", "")
                .replace(Regex("""^[-*]\s+"""), "• ")
                .trim()
        }
        .filter { it.isNotBlank() }
        .joinToString("\n")
}
