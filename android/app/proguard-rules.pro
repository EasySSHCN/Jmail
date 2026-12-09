# Jmail Android — R8 规则（05 §7.1 R8 fullMode）
# UniFFI 生成的 Kotlin 绑定 + JNI 反射入口（v0.5.0 cn release 接入）：
# R8 移除/改名 uniffi 或 JNA 类会导致 JNI 调用崩溃，全量 keep。
-keep class uniffi.** { *; }
-keep class com.sun.jna.** { *; }
-keepclassmembers class * extends com.sun.jna.** { *; }
-dontwarn com.sun.jna.**
-dontwarn uniffi.**
# JDK 21 前瞻引用（uniffi/JNA 依赖 Foreign Memory API 符号，Android 无此 API）
-dontwarn java.lang.foreign.**

# AndroidX 基线（模板默认）
-keepattributes *Annotation*
