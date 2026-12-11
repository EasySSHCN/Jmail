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

# ======================================================================
# P0 发布阻断（2026-12-11 真机 Mate 40 Pro / Android 12 实测崩溃）：
#   RuntimeException: Unable to get provider androidx.startup.InitializationProvider
#   ct: java.lang.NoSuchMethodException: androidx.work.impl.WorkDatabase_Impl.<init> []
# 根因：R8 fullMode 把 Room 生成的 WorkDatabase_Impl 构造器裁掉了；WorkManager 在
# androidx.startup.InitializationProvider 里用反射 newInstance 创建数据库实现，
# 构造器被裁即启动期崩（debug 不混淆 → 此前从未暴露）。
# 规则策略：Room/WorkManager/Startup 三个包的类与成员全量保留（体积可忽略，
# 换启动稳定性）；Room 生成的 *Impl 还要单独保 <init>，因为反射点就在构造器。
# ======================================================================

# --- Room：生成实现类（*RoomDatabase 子类）的构造器必须保留 ---
-keep class androidx.room.** { *; }
-keep class * extends androidx.room.RoomDatabase { *; }
-keepclassmembers class * extends androidx.room.RoomDatabase { <init>(); }
-keepclassmembers class androidx.room.** { <init>(); }

# --- WorkManager：WorkDatabase_Impl / InitializationProvider 反射链全量保留 ---
-keep class androidx.work.** { *; }
-keep class androidx.work.impl.** { *; }
-keepclassmembers class androidx.work.** { <init>(); }
-keepnames class androidx.work.impl.WorkDatabase_Impl
# 反射按类名字符串查找（WorkManagerInitializer 内部用 Class.forName / 泛型实参）
-keepnames class androidx.work.** { *; }

# --- App Startup（InitializationProvider 的宿主库）---
-keep class androidx.startup.** { *; }
-keepclassmembers class androidx.startup.** { <init>(); }

# --- 兜底：任何 Room 风格生成类 `*_Impl` 的构造器（防新增 DAO/DB 复发）---
-keepclassmembers class **_Impl { <init>(); }

# --- 本应用侧「按类名反射实例化」的入口（同类隐患预防）---
# SyncWorker 由 WorkManager 通过类名字符串反射创建：类与 (Context, WorkerParameters) 构造器
# 都必须保留，否则周期同步在 release 下同样会 NoSuchMethodException（只是触发点延后到首个跑次）。
-keep class com.jmail.app.work.** { *; }
-keep class com.jmail.app.service.** { *; }
-keepclassmembers class * extends androidx.work.ListenableWorker { <init>(...); }
-keepnames class * extends androidx.work.ListenableWorker

# ======================================================================
# 反序列化/反射元信息：Room 生成代码与 WorkManager 依赖泛型签名与注解
# （缺 Signature → 泛型实参擦除；缺 InnerClasses → 内部类查找失败）
# ======================================================================
-keepattributes Signature,*Annotation*,EnclosingMethod,InnerClasses,MethodParameters,SourceFile,LineNumberTable
