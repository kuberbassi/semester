package com.semester.app.sync

import androidx.work.ListenableWorker
import com.semester.app.sync.GoogleDriveBackupWorker.Companion.classifyWorkerResult
import com.semester.app.sync.GoogleDriveSyncEngine.Companion.classifyHttpError
import com.semester.app.sync.GoogleDriveSyncEngine.Companion.isWorkspaceEmpty
import com.semester.app.sync.GoogleDriveSyncEngine.Companion.validateFileId
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.IOException

class GoogleDriveSyncReliabilityTest {

    @Test
    fun workerRetriesTransientAndRateLimitErrorsButFailsOnAuth() {
        assertEquals(
            ListenableWorker.Result.retry(),
            classifyWorkerResult(SyncRetryableException("Network timeout"), attempt = 0),
        )
        assertEquals(
            ListenableWorker.Result.retry(),
            classifyWorkerResult(SyncRateLimitException("Rate limited", retryAfterSec = 45), attempt = 1),
        )
        assertEquals(
            ListenableWorker.Result.retry(),
            classifyWorkerResult(IOException("Connection reset"), attempt = 2),
        )
        // Bounded retries stop at MAX_RETRY_ATTEMPTS
        assertEquals(
            ListenableWorker.Result.failure(),
            classifyWorkerResult(SyncRetryableException("Still down"), attempt = 3),
        )
        // Auth errors fail immediately instead of retrying indefinitely
        assertEquals(
            ListenableWorker.Result.failure(),
            classifyWorkerResult(SyncAuthException("Session expired"), attempt = 0),
        )
    }

    @Test
    fun httpErrorClassificationSeparatesAuthRateLimitAndRetryable() {
        assertTrue(classifyHttpError(401, null, "unauth") is SyncAuthException)

        val limited = classifyHttpError(429, "120", "too many")
        assertTrue(limited is SyncRateLimitException)
        assertEquals(120L, (limited as SyncRateLimitException).retryAfterSec)

        val forbidden = classifyHttpError(403, "99999", "quota")
        assertTrue(forbidden is SyncRateLimitException)
        assertEquals(1800L, (forbidden as SyncRateLimitException).retryAfterSec)

        assertTrue(classifyHttpError(503, null, "down") is SyncRetryableException)
    }

    @Test
    fun fileIdValidationBlocksTraversalAndQueryInjection() {
        assertTrue(validateFileId("1AbCdEfGhIjKlMnOpQrStUvWxYz_09-"))
        assertFalse(validateFileId("../etc/passwd"))
        assertFalse(validateFileId("abc12345?alt=media"))
        assertFalse(validateFileId("short"))
    }

    @Test
    fun emptyWorkspaceGuardDetectsEmptyAndNonEmptySnapshots() {
        val empty = """{"subjects":[],"attendance_logs":[],"notes":[],"manual_courses":[],"semester_results":[],"timetables":[]}"""
        val nonEmpty = """{"subjects":[{"id":"s1","name":"DSA"}],"attendance_logs":[]}"""
        assertTrue(isWorkspaceEmpty(empty))
        assertFalse(isWorkspaceEmpty(nonEmpty))
    }
}
