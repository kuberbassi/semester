# Keep JNA & UniFFI native Rust bridge classes
-keep class com.sun.jna.** { *; }
-keep class * implements com.sun.jna.** { *; }
-keep class uniffi.semester_core.** { *; }
-dontwarn java.awt.**
-dontwarn java.lang.ref.Cleaner

# Keep background update workers, receivers, and alarm receivers
-keep class com.semester.app.updates.UpdateCheckWorker { *; }
-keep class com.semester.app.updates.UpdateInstallReceiver { *; }
-keep class com.semester.app.notifications.** { *; }
-keepclassmembers class * extends androidx.work.ListenableWorker {
    public <init>(android.content.Context, androidx.work.WorkerParameters);
}
-dontwarn org.slf4j.**
