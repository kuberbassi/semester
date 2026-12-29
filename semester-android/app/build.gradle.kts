import java.io.File
import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

// Read bundled Google Drive OAuth credentials at build time (same Google Cloud project as Windows Desktop
// so Android and Desktop share the exact same private Drive appDataFolder with 1-click sign-in).
fun readDotEnvValue(key: String): String {
    System.getenv(key)?.trim()?.takeIf { it.isNotEmpty() }?.let { return it }
    val candidates = listOf(
        File(rootDir.parentFile, ".env"),
        File(rootDir.parentFile, "src-tauri/.env"),
        File(rootDir, "local.properties"),
    )
    for (file in candidates) {
        if (!file.exists()) continue
        file.readLines().forEach { line ->
            val trimmed = line.trim()
            if (trimmed.isEmpty() || trimmed.startsWith("#")) return@forEach
            val idx = trimmed.indexOf('=')
            if (idx > 0 && trimmed.substring(0, idx).trim() == key) {
                return trimmed.substring(idx + 1).trim().trim('"', '\'')
            }
        }
    }
    return ""
}

fun escapeBuildConfig(raw: String): String =
    raw.replace("\\", "\\\\").replace("\"", "\\\"")

val googleOAuthClientId = readDotEnvValue("GOOGLE_DESKTOP_CLIENT_ID")
val googleOAuthClientSecret = readDotEnvValue("GOOGLE_DESKTOP_CLIENT_SECRET")

// Dedicated production release keystore (credentials loaded from gitignored keystore.properties or CI env vars)
val keystoreProps = Properties().apply {
    val propsFile = File(rootDir, "keystore.properties")
    if (propsFile.exists()) {
        propsFile.inputStream().use { load(it) }
    }
}
val releaseKeystorePath = System.getenv("ANDROID_KEYSTORE_PATH")?.trim()?.takeIf { it.isNotEmpty() }
    ?: keystoreProps.getProperty("storeFile")?.trim().orEmpty()
val releaseKeystoreFile = if (releaseKeystorePath.isNotEmpty()) {
    val candidate = File(releaseKeystorePath)
    if (candidate.isAbsolute) candidate else File(rootDir, releaseKeystorePath)
} else null
val releaseStorePassword = System.getenv("ANDROID_KEYSTORE_PASSWORD")?.trim()?.takeIf { it.isNotEmpty() }
    ?: keystoreProps.getProperty("storePassword")?.trim().orEmpty()
val releaseKeyAlias = System.getenv("ANDROID_KEY_ALIAS")?.trim()?.takeIf { it.isNotEmpty() }
    ?: keystoreProps.getProperty("keyAlias")?.trim().orEmpty()
val releaseKeyPassword = System.getenv("ANDROID_KEY_PASSWORD")?.trim()?.takeIf { it.isNotEmpty() }
    ?: keystoreProps.getProperty("keyPassword")?.trim().orEmpty()
val hasReleaseSigning = releaseKeystoreFile != null &&
    releaseKeystoreFile.exists() &&
    releaseStorePassword.isNotEmpty() &&
    releaseKeyAlias.isNotEmpty() &&
    releaseKeyPassword.isNotEmpty()

if (providers.gradleProperty("requireReleaseSigning").orNull == "true" && !hasReleaseSigning) {
    error("Release signing credentials are missing or the keystore cannot be found. Set ANDROID_KEYSTORE_BASE64/ANDROID_KEYSTORE_PATH, ANDROID_KEYSTORE_PASSWORD, ANDROID_KEY_ALIAS, and ANDROID_KEY_PASSWORD.")
}

gradle.taskGraph.whenReady {
    val buildingRelease = allTasks.any { it.project == project && it.name.contains("Release") }
    if (buildingRelease && !hasReleaseSigning) {
        error(
            "Release APK signing credentials are missing. Provide ANDROID_KEYSTORE_PATH (or ANDROID_KEYSTORE_BASE64 decoded in CI), " +
                "ANDROID_KEYSTORE_PASSWORD, ANDROID_KEY_ALIAS, and ANDROID_KEY_PASSWORD (or semester-android/keystore.properties).",
        )
    }
}

val appVersionName = providers.gradleProperty("appVersion").orElse("3.2.11").get()
val appVersionCode = providers.gradleProperty("versionCode").orElse("3002011").get().toInt()

android {
    namespace = "com.semester.app"
    compileSdk = 36

    defaultConfig {
        applicationId = "com.semester.app"
        minSdk = 26
        targetSdk = 35
        versionCode = appVersionCode
        versionName = appVersionName

        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        ndk {
            abiFilters += listOf("arm64-v8a")
        }

        buildConfigField("String", "GOOGLE_OAUTH_CLIENT_ID", "\"${escapeBuildConfig(googleOAuthClientId)}\"")
        buildConfigField("String", "GOOGLE_OAUTH_CLIENT_SECRET", "\"${escapeBuildConfig(googleOAuthClientSecret)}\"")
    }

    signingConfigs {
        if (hasReleaseSigning) {
            create("release") {
                storeFile = releaseKeystoreFile
                storePassword = releaseStorePassword
                keyAlias = releaseKeyAlias
                keyPassword = releaseKeyPassword
                enableV1Signing = true
                enableV2Signing = true
                enableV3Signing = true
            }
        }
    }

    buildTypes {
        debug {
            // Keep phone smoke tests isolated from the production app and its local database.
            applicationIdSuffix = ".debug"
        }
        release {
            if (hasReleaseSigning) {
                signingConfig = signingConfigs.getByName("release")
            }
            isDebuggable = false
            isMinifyEnabled = false
            isShrinkResources = false
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro",
            )
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_21
        targetCompatibility = JavaVersion.VERSION_21
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    sourceSets {
        getByName("main") {
            jniLibs.directories.add("src/main/jniLibs")
        }
    }
}

dependencies {
    // Native core JNA bridge
    implementation("net.java.dev.jna:jna:5.14.0@aar")

    // Android Core, Lifecycle & Chrome Custom Tabs (1-Click Google OAuth2 PKCE)
    implementation("androidx.core:core-ktx:1.15.0")
    implementation("androidx.lifecycle:lifecycle-runtime-ktx:2.8.7")
    implementation("androidx.activity:activity-compose:1.9.3")
    implementation("androidx.browser:browser:1.8.0")

    // Jetpack Compose
    implementation(platform("androidx.compose:compose-bom:2024.11.00"))
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.ui:ui-graphics")
    implementation("androidx.compose.ui:ui-tooling-preview")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.material:material-icons-extended")
    implementation("androidx.compose.animation:animation")

    // WorkManager (Background 2-Way Google Drive Sync)
    implementation("androidx.work:work-runtime-ktx:2.10.0")

    // OkHttp (Live IPU Portal + Google Drive REST + BYOK AI)
    implementation("com.squareup.okhttp3:okhttp:4.12.0")

    // Pure-Java Ed25519 signature verifier for signed release manifests (supports minSdk 26+)
    implementation("net.i2p.crypto:eddsa:0.3.0")

    // Google Play Services provides the familiar permissionless QR scanner UI; keep the local scanner as fallback.
    implementation("com.google.android.gms:play-services-code-scanner:16.1.0")

    // Native Offline CameraX + ZXing QR Code Scanner (zero Google Play Services module download dependency)
    val cameraXVersion = "1.4.0"
    implementation("androidx.camera:camera-core:$cameraXVersion")
    implementation("androidx.camera:camera-camera2:$cameraXVersion")
    implementation("androidx.camera:camera-lifecycle:$cameraXVersion")
    implementation("androidx.camera:camera-view:$cameraXVersion")
    implementation("com.google.zxing:core:3.5.3")

    testImplementation("junit:junit:4.13.2")

    debugImplementation("androidx.compose.ui:ui-tooling")
    debugImplementation("androidx.compose.ui:ui-test-manifest")
}
