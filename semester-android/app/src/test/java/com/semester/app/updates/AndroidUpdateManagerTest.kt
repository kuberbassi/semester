package com.semester.app.updates

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.security.KeyPairGenerator
import java.security.Signature
import java.util.Base64

class AndroidUpdateManagerTest {

    @Test
    fun embeddedEd25519PublicKeyHasValidSpkiHeader() {
        val spki = Base64.getDecoder().decode(AndroidUpdateManager.UPDATE_SIGNING_PUBLIC_KEY_B64.trim())
        assertEquals(44, spki.size)
        assertTrue(
            spki.copyOfRange(0, AndroidUpdateManager.ED25519_SPKI_PREFIX.size)
                .contentEquals(AndroidUpdateManager.ED25519_SPKI_PREFIX),
        )
    }

    @Test
    fun ed25519ManifestVerificationAcceptsValidAndRejectsTampered() {
        val kpg = KeyPairGenerator.getInstance("Ed25519")
        val kp = kpg.generateKeyPair()
        val pubB64 = Base64.getEncoder().encodeToString(kp.public.encoded)
        val manifest = (
            "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  " +
                "Semester-3.2.8-android-universal.apk\n"
            ).toByteArray(Charsets.UTF_8)

        val signer = Signature.getInstance("Ed25519")
        signer.initSign(kp.private)
        signer.update(manifest)
        val sigB64 = Base64.getEncoder().encodeToString(signer.sign())

        AndroidUpdateManager.verifyEd25519Signature(manifest, sigB64, pubB64)

        assertThrowsIllegalState {
            AndroidUpdateManager.verifyEd25519Signature("tampered".toByteArray(Charsets.UTF_8), sigB64, pubB64)
        }
        assertThrowsIllegalState {
            AndroidUpdateManager.verifyEd25519Signature(manifest, "not-base64!!!", pubB64)
        }
        assertThrowsIllegalState {
            AndroidUpdateManager.verifyEd25519Signature(manifest, sigB64, AndroidUpdateManager.UPDATE_SIGNING_PUBLIC_KEY_B64)
        }
    }

    @Test
    fun parseChecksumForAssetMatchesStandardAndBinaryMode() {
        val hash = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
        assertEquals(
            hash,
            AndroidUpdateManager.parseChecksumForAsset(
                "$hash *Semester-3.2.8-android-universal.apk\n",
                "Semester-3.2.8-android-universal.apk",
            ),
        )
        assertEquals(
            hash,
            AndroidUpdateManager.parseChecksumForAsset(
                "${hash.uppercase()}  Semester-3.2.8-android-universal.apk\n",
                "semester-3.2.8-android-universal.apk",
            ),
        )
        assertNull(AndroidUpdateManager.parseChecksumForAsset("$hash  Other.apk\n", "Semester.apk"))
    }

    @Test
    fun trustedReleaseUrlAllowlistChecksOriginAndPath() {
        assertTrue(
            AndroidUpdateManager.isTrustedReleaseUrl(
                "https://github.com/kuberbassi/semester/releases/download/v3.2.8/Semester-3.2.8-android-universal.apk",
            ),
        )
        assertTrue(
            AndroidUpdateManager.isTrustedReleaseUrl(
                "https://objects.githubusercontent.com/github-production-release-asset/123",
            ),
        )
        assertTrue(
            AndroidUpdateManager.isTrustedReleaseUrl(
                "https://release-assets.githubusercontent.com/github-production-release-asset/456",
            ),
        )
        assertFalse(AndroidUpdateManager.isTrustedReleaseUrl("https://evil.example.com/app.apk"))
        assertFalse(AndroidUpdateManager.isTrustedReleaseUrl("http://github.com/kuberbassi/semester/releases/download/v3.2.8/app.apk"))
        assertFalse(AndroidUpdateManager.isTrustedReleaseUrl("https://github.com/other/repo/releases/download/v3.2.8/app.apk"))
        assertFalse(AndroidUpdateManager.isTrustedReleaseUrl("https://github.com/kuberbassi/semester/releases/download/../../../other/repo/app.apk"))
        assertFalse(AndroidUpdateManager.isTrustedReleaseUrl("https://user@github.com/kuberbassi/semester/releases/download/v3.2.8/app.apk"))
    }

    private fun assertThrowsIllegalState(block: () -> Unit) {
        var threw = false
        try {
            block()
        } catch (_: IllegalStateException) {
            threw = true
        }
        assertTrue("Expected IllegalStateException", threw)
    }
}
