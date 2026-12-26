# Keep JNA & UniFFI native Rust bridge classes
-keepattributes *Annotation*,Signature,InnerClasses,EnclosingMethod,Exceptions
-keep class com.sun.jna.** { *; }
-keep class * implements com.sun.jna.** { *; }
-keep class * extends com.sun.jna.Structure { *; }
-keep class * extends com.sun.jna.PointerType { *; }
-keep class * extends com.sun.jna.Union { *; }
-keep class * extends com.sun.jna.Callback { *; }
-keepclassmembers class * extends com.sun.jna.Structure {
    public <fields>;
    public java.util.List getFieldOrder();
}
-keep class uniffi.** { *; }
-keep class com.semester.app.SemesterApplication { *; }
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
