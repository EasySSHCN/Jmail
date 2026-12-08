// Jmail Android — app/build.gradle.kts（M4 工程骨架）
// 对齐 docs/05-android.md：D-09（Kotlin+Compose+UniFFI）、D-10（后台收信权限）、
// §7.1 双 flavor 构建矩阵、§2 minSdk 29 / targetSdk 35。
plugins {
    alias(libs.plugins.android.application)   // AGP 9.4：内置 Kotlin 支持，无需 org.jetbrains.kotlin.android
    alias(libs.plugins.kotlin.compose)        // Compose 编译器插件（Kotlin 2.x 随发行提供）
}

android {
    namespace = "com.jmail.app"
    // W14：compileSdk 36 → 37（Compose BOM 2026.09.00 → Compose 1.12.x AAR 元数据要求
    // compileSdk ≥ 37，checkCnDebugAarMetadata 11 项 fail）。API 37 起平台目录带 minor 版本
    // 命名（本机 platforms/android-37.0），AGP 按 apiLevel=37 解析匹配，DSL 仅收 Int。
    // targetSdk 保持 35（05 §2 口径：targetSdk 独立于 compileSdk，随 Play 要求）。
    compileSdk = 37

    defaultConfig {
        // 基座 applicationId（占位，实际由 flavor 覆盖；对齐 05 §7.1 双包名）
        applicationId = "com.jmail.app"
        minSdk = 29        // Android 10（05 §2：与 08 §5.2 兼容矩阵 10/12/14/15 对齐）
        targetSdk = 35     // 05 §2：随当期 Play 要求（API 35）
        versionCode = 1    // AGENTS.md 红线 5：与 tauri.conf.json/Cargo.toml/app.json5 四处一致
        versionName = "0.4.0"
        // 05 §7.1：versionCode = (major*1_000_000 + minor*1_000 + patch)*10 + channelIdx（M2 打包时启用）
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }

    // ===== 签名（D-20）：占位走环境变量，未配置时不注入，不阻塞 debug 构建 =====
    signingConfigs {
        // TODO(M1.5)：正式 keystore 离线保管（05 §7.2）；CI 用托管机密注入以下变量
        // create("release") {
        //     storeFile = file(System.getenv("JMAIL_SIGN_STORE") ?: "keystore.jmail")
        //     storePassword = System.getenv("JMAIL_SIGN_STORE_PASS")
        //     keyAlias = System.getenv("JMAIL_SIGN_KEY_ALIAS")
        //     keyPassword = System.getenv("JMAIL_SIGN_KEY_PASS")
        // }
    }

    buildTypes {
        release {
            isMinifyEnabled = true         // R8 fullMode（05 §7.1）
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            // TODO(M1.5)：正式签名就绪后启用 signingConfig = signingConfigs.getByName("release")
        }
        debug {
            applicationIdSuffix = ".debug" // 避免与正式包共存冲突
        }
    }

    // ===== 双 flavor 单核心（D-09；05 §7.1 构建矩阵） =====
    flavorDimensions += "channel"
    productFlavors {
        create("cn") {
            dimension = "channel"
            applicationId = "cn.jmail.app"      // 05 §7.1 国内轨包名
            versionNameSuffix = "-cn"
            // TODO(M2)：挂 push-huawei/xiaomi/oppo/vivo/honor 模块依赖（Hilt multi-bindings，05 §5.3）。
            // 厂商推送 SDK 国内仓库坐标占位（启用 settings.gradle.kts 内 aliyun 镜像后按各家 SDK 坐标补）：
            // implementation("com.huawei.hms:push:PLACEHOLDER")
            // implementation("com.xiaomi.mipush:sdk:PLACEHOLDER")
        }
        create("global") {
            dimension = "channel"
            applicationId = "app.jmail.global"  // 05 §7.1 海外轨包名
            versionNameSuffix = "-global"
            // TODO(M2)：挂 push-fcm 依赖（Play App Signing + AAB，05 §7.1/§7.2）
            // implementation(platform("com.google.firebase:firebase-bom:PLACEHOLDER"))
        }
    }

    // ===== ABI 拆分（05 §7.1：cn 出 per-ABI APK，global 走 AAB）——M2 打包阶段启用 =====
    // splits {
    //     abi {
    //         isEnable = true
    //         reset()
    //         include("arm64-v8a", "armeabi-v7a", "x86_64")
    //         isUniversalApk = false
    //     }
    // }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures {
        compose = true
        buildConfig = true
    }
    packaging {
        resources {
            excludes += "/META-INF/{AL2.0,LGPL2.1}"
        }
    }
}

// JVM 目标 17 与 compileOptions 对齐；AGP 9 内置 Kotlin 后 kotlinOptions DSL 移除，
// 05 §3.2 约定（核心调用固定 Dispatchers.IO）在 data 层接入时以协程规范落实。

dependencies {
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.lifecycle.runtime.ktx)
    implementation(libs.androidx.activity.compose)
    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.compose.ui)
    implementation(libs.androidx.compose.ui.graphics)
    implementation(libs.androidx.compose.ui.tooling.preview)
    implementation(libs.androidx.compose.material3)
    implementation(libs.androidx.compose.material.window)   // 三栏断点 WindowSizeClass（05 §3 折叠屏/平板）
    debugImplementation(libs.androidx.compose.ui.tooling)

    // ===== UniFFI 生成物接入（D-09；未生成前禁引用，防编译报错） =====
    // TODO(M0-2/M2 W1-2)：core/bindings 产物生成后启用以下配置（05 §3.1 绑定流水线）：
    // 1) cargo-ndk 出 libjmail_core.so（aarch64/armv7/x86_64 三 ABI，release strip+lto=fat+panic=abort）
    //    放 core/src/main/jniLibs/<abi>/；
    // 2) uniffi-bindgen 生成 Kotlin 提交仓库，目录 Jmail/core/bindings/android/：
    // android {
    //     sourceSets {
    //         getByName("main") {
    //             java.srcDirs("../../core/bindings/android")
    //             jniLibs.srcDirs("../../core/bindings/android/jniLibs")
    //         }
    //     }
    // }
    // 3) so 内嵌 core_version + schema_version 启动校验 fail-fast（05 §3.1 版本防错配）。
}
