# Jmail Android — R8 规则（05 §7.1 R8 fullMode）
# UniFFI 生成的 Kotlin 绑定 + JNI 反射入口：生成物接入后启用（防止 R8 移除/改名导致 JNI 崩溃）
# TODO(M2 W1-2)：UniFFI 接入后按官方建议补充：
# -keep class uniffi.** { *; }
# -keep class com.sun.jna.** { *; }
# -dontwarn com.sun.jna.**

# AndroidX 基线（模板默认）
-keepattributes *Annotation*
