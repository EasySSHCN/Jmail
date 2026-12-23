# Jmail Android（捷妹儿）

Kotlin 2.x + Jetpack Compose（Material 3）工程骨架，对齐 `docs/05-android.md`（D-09/D-10/D-15/D-18）。

## 当前状态（M4 骨架）

- [x] settings.gradle.kts + 根 build.gradle.kts（AGP 9.4.0，版本目录 `gradle/libs.versions.toml`）
- [x] `app/`：cn/global 双 flavor（`cn.jmail.app` / `app.jmail.global`，05 §7.1）+ Compose BOM 2026.09.00
- [x] minSdk 29 / targetSdk 35 / compileSdk 36；Manifest 权限（INTERNET / POST_NOTIFICATIONS / FOREGROUND_SERVICE(_DATA_SYNC)）
- [x] Compose 三栏自适应占位页（sm/md/lg，断点口径与鸿蒙端 06 §3.1 一致）；三语 strings（values / values-zh-rTW / values-en）
- [x] 网络安全配置禁明文 + dataExtractionRules 全排除（02 §3 / 05 §2）
- [x] gradle wrapper 9.9.2（jar 已就位，`gradlew.bat --version` 自举通过）
- [ ] UniFFI 绑定接入（`app/build.gradle.kts` 内注释块 + TODO；产物落 `Jmail/core/bindings/android/`）
- [ ] assembleDebug 全量构建（M1：需 AGP 全依赖解析 + 模拟器/真机验证）

## 常用命令

```
gradlew.bat help                    # 配置解析（已验证 ✅）
gradlew.bat :app:assembleCnDebug    # 国内轨 debug 包（M1）
gradlew.bat :app:assembleGlobalDebug
```

环境：JAVA_HOME 指向 JDK 21（AGP 9.4 要求 17+；本机 PATH 上的 java 1.8 不影响 wrapper）；ANDROID_HOME 见任务书。
