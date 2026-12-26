package com.semester.app.ui.components

import android.content.Intent
import android.net.Uri
import android.os.Build
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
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

    suspend fun checkForUpdates() {
        if (checking) return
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

        release?.notes?.takeIf { it.isNotBlank() }?.let { notes ->
            Text(notes.take(400), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurface)
        }

        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            Button(
                onClick = { scope.launch { checkForUpdates() } },
                enabled = !checking && !downloading,
                shape = RoundedCornerShape(14.dp),
                colors = ButtonDefaults.buttonColors(containerColor = MaterialTheme.colorScheme.surfaceVariant),
            ) {
                Text(if (checking) "Checking…" else "Check now", color = MaterialTheme.colorScheme.onSurface)
            }

            OutlinedButton(
                onClick = {
                    runCatching {
                        context.startActivity(
                            Intent(Intent.ACTION_VIEW, Uri.parse("https://github.com/kuberbassi/semester"))
                        )
                    }.onFailure {
                        checkFailed = true
                        message = "Couldn’t open GitHub repository."
                    }
                },
                shape = RoundedCornerShape(14.dp),
            ) {
                Text("GitHub", color = MaterialTheme.colorScheme.onSurface)
            }

            if (release != null && downloadedApk == null) {
                Button(
                    onClick = {
                        val candidate = release ?: return@Button
                        scope.launch {
                            downloading = true
                            checkFailed = false
                            message = "Downloading and verifying the signed APK…"
                            try {
                                val apk = withContext(Dispatchers.IO) { manager.downloadAndVerify(candidate) }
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
                    colors = ButtonDefaults.buttonColors(containerColor = MaterialTheme.colorScheme.primary),
                ) {
                    Text("Download & install", color = MaterialTheme.colorScheme.onPrimary)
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
                    colors = ButtonDefaults.buttonColors(containerColor = SemesterColors.SafeEmerald),
                ) {
                    Text("Install update", color = if (isDark) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.onPrimary)
                }
            }
        }

        Row(
            modifier = Modifier.fillMaxWidth().padding(top = 6.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                "Built by Kuber Bassi",
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                androidx.compose.material3.TextButton(
                    onClick = {
                        runCatching {
                            context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("https://kuberbassi.com")))
                        }
                    },
                    contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 4.dp, vertical = 0.dp),
                ) {
                    Text("kuberbassi.com", style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.primary)
                }
                androidx.compose.material3.TextButton(
                    onClick = {
                        runCatching {
                            context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("mailto:me@kuberbassi.com")))
                        }
                    },
                    contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 4.dp, vertical = 0.dp),
                ) {
                    Text("me@kuberbassi.com", style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.primary)
                }
            }
        }
    }
}
