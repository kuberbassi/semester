package com.semester.app.updates

import android.content.Context
import android.util.Log
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.util.concurrent.TimeUnit

object UpdateScheduler {
    private const val PERIODIC_WORK_NAME = "SemesterAndroidUpdateCheck"
    private const val STARTUP_WORK_NAME = "SemesterAndroidStartupUpdateCheck"

    fun ensurePeriodicCheck(context: Context) {
        val constraints = Constraints.Builder()
            .setRequiredNetworkType(NetworkType.CONNECTED)
            .build()

        val periodic = PeriodicWorkRequestBuilder<UpdateCheckWorker>(6, TimeUnit.HOURS)
            .setConstraints(constraints)
            .build()

        WorkManager.getInstance(context.applicationContext).enqueueUniquePeriodicWork(
            PERIODIC_WORK_NAME,
            ExistingPeriodicWorkPolicy.KEEP,
            periodic,
        )
    }

    fun checkNowAsync(context: Context) {
        val constraints = Constraints.Builder()
            .setRequiredNetworkType(NetworkType.CONNECTED)
            .build()

        val once = OneTimeWorkRequestBuilder<UpdateCheckWorker>()
            .setConstraints(constraints)
            .build()

        WorkManager.getInstance(context.applicationContext).enqueueUniqueWork(
            STARTUP_WORK_NAME,
            ExistingWorkPolicy.KEEP,
            once,
        )
    }
}

class UpdateCheckWorker(
    appContext: Context,
    workerParams: WorkerParameters,
) : CoroutineWorker(appContext, workerParams) {

    override suspend fun doWork(): Result = withContext(Dispatchers.IO) {
        val manager = AndroidUpdateManager(applicationContext)
        try {
            val release = manager.checkForUpdate()
            manager.recordSuccessfulCheck(release != null)
            if (release == null) {
                manager.cleanupStaleUpdates()
                return@withContext Result.success()
            }

            if (!manager.canInstallPackages()) {
                Log.i(TAG, "Update v${release.version} found; waiting for REQUEST_INSTALL_PACKAGES permission")
                return@withContext Result.success()
            }

            val apk = manager.downloadAndVerify(release)
            runCatching { manager.installViaPackageInstaller(apk) }
                .onFailure { err ->
                    Log.w(TAG, "PackageInstaller session failed, will retry or prompt in Settings: ${err.message}")
                }
            Result.success()
        } catch (e: UpdateFeedNotPublishedException) {
            manager.recordSuccessfulCheck(false)
            Result.success()
        } catch (e: Exception) {
            Log.w(TAG, "Background update check failed: ${e.message}")
            Result.success()
        }
    }

    companion object {
        private const val TAG = "SemesterUpdater"
    }
}
