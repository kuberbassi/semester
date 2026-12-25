package com.semester.app.updates

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.os.Build
import android.util.Log

/** Receives PackageInstaller session status callbacks and falls back to the system prompt when required. */
class UpdateInstallReceiver : BroadcastReceiver() {

    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != ACTION_INSTALL_STATUS) return
        val status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)
        val message = intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE).orEmpty()

        when (status) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                val confirmIntent = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    intent.getParcelableExtra(Intent.EXTRA_INTENT, Intent::class.java)
                } else {
                    @Suppress("DEPRECATION")
                    intent.getParcelableExtra(Intent.EXTRA_INTENT)
                }
                if (confirmIntent != null) {
                    confirmIntent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    runCatching { context.startActivity(confirmIntent) }
                        .onFailure { Log.w(TAG, "Failed to launch install confirmation: ${it.message}") }
                }
            }
            PackageInstaller.STATUS_SUCCESS -> {
                Log.i(TAG, "Semester update installed successfully")
                AndroidUpdateManager(context).cleanupStaleUpdates()
            }
            else -> {
                Log.w(TAG, "Update installation failed (status=$status): $message")
            }
        }
    }

    companion object {
        const val ACTION_INSTALL_STATUS = "com.semester.app.UPDATE_INSTALL_STATUS"
        private const val TAG = "SemesterUpdater"
    }
}
