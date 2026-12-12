# Keep Jetpack CameraX & ZXing Core classes for R8 release builds (pure FOSS)
-keep class androidx.camera.** { *; }
-keep class com.google.zxing.** { *; }
# Keep JNI bridge methods called directly by Rust libpeerbolt_ffi.so
-keep class in.premansh.peerbolt.AndroidStorageBridge { *; }
