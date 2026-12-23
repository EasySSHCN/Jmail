// Jmail Android — app/build.gradle.kts（M4 工程骨架）
// 对齐 docs/05-android.md：D-09（Kotlin+Compose+UniFFI）、D-10（后台收信权限）、
// §7.1 双 flavor 构建矩阵、§2 minSdk 29 / targetSdk 35。
import java.io.File
import java.io.FileInputStream
import java.security.KeyStore
import java.util.Properties

plugins {
    alias(libs.plugins.android.application)   // AGP 9.4：内置 Kotlin 支持，无需 org.jetbrains.kotlin.android
    alias(libs.plugins.kotlin.compose)        // Compose 编译器插件（Kotlin 2.x 随发行提供）
}

// ===== D-20 签名（android/keystore/ 离线保管，不入 git）=====
// 0.8.20 起 release 签名硬失败（OTA 评审结论①）：
//   - keystore.properties 键：storeFile（可选，默认 jmail-release.jks）/ storePassword / keyAlias / keyPassword；
//   - keyAlias 必须为 jmail_release；
//   - 任何缺失 / 口令或别名不符 → GradleException，禁止回退 debug 签名；Debug 任务不受影响。
//   - 期望 release 证书 SHA-256（构建后用 apksigner verify --print-certs 断言）：
//     613272222baff00b5d555240d8fd9a2fe8ba71bb1d32052e961497c9024a7be0
val keystoreDirOverride = providers.gradleProperty("jmailKeystoreDir").orNull
val keystoreDir: File =
    if (keystoreDirOverride != null) rootProject.file(keystoreDirOverride) else rootProject.file("keystore")
val keystorePropsFile = File(keystoreDir, "keystore.properties")
val keystoreProps = Properties().apply {
    if (keystorePropsFile.exists()) keystorePropsFile.inputStream().use { load(it) }
}
val releaseStoreFile: File = keystoreProps.getProperty("storeFile")?.trim()?.takeIf { it.isNotEmpty() }?.let {
    val f = File(it)
    if (f.isAbsolute) f else rootProject.file(it)
} ?: File(keystoreDir, "jmail-release.jks")
val releaseStorePassword: String = keystoreProps.getProperty("storePassword").orEmpty()
val releaseKeyAlias: String = keystoreProps.getProperty("keyAlias").orEmpty()
val releaseKeyPassword: String = keystoreProps.getProperty("keyPassword").orEmpty()

fun loadReleaseKeyStore(file: File, password: String, type: String): KeyStore {
    val ks = KeyStore.getInstance(type)
    FileInputStream(file).use { ins -> ks.load(ins, password.toCharArray()) }
    return ks
}

fun validateReleaseSigning() {
    if (!keystorePropsFile.exists()) {
        throw GradleException(
            "release 签名硬失败：缺少 ${keystorePropsFile.absolutePath}（0.8.20 起禁止回退 debug 签名）",
        )
    }
    val missing = listOf("storePassword", "keyAlias", "keyPassword")
        .filter { keystoreProps.getProperty(it).isNullOrBlank() }
    if (missing.isNotEmpty()) {
        throw GradleException(
            "release 签名硬失败：keystore.properties 缺少属性 ${missing.joinToString("/")}（不得回退 debug 签名）",
        )
    }
    if (releaseKeyAlias != "jmail_release") {
        throw GradleException("release 签名硬失败：keyAlias 必须为 jmail_release（当前=${releaseKeyAlias}）")
    }
    if (!releaseStoreFile.exists()) {
        throw GradleException(
            "release 签名硬失败：缺少 keystore 文件 ${releaseStoreFile.absolutePath}（不得回退 debug 签名）",
        )
    }
    // 配置期提前校验 store 口令 / 别名 / key 口令；错误信息不回显任何口令
    val loaded: KeyStore = try {
        try {
            loadReleaseKeyStore(releaseStoreFile, releaseStorePassword, "JKS")
        } catch (e: Exception) {
            loadReleaseKeyStore(releaseStoreFile, releaseStorePassword, "PKCS12")
        }
    } catch (e: Exception) {
        throw GradleException(
            "release 签名硬失败：keystore 无法打开（storePassword 错误或文件损坏；alias=jmail_release）",
        )
    }
    if (!loaded.containsAlias(releaseKeyAlias)) {
        throw GradleException("release 签名硬失败：keystore 中不存在别名 jmail_release")
    }
    try {
        if (loaded.getKey(releaseKeyAlias, releaseKeyPassword.toCharArray()) == null) {
            throw GradleException("release 签名硬失败：keyPassword 错误（alias=jmail_release）")
        }
    } catch (g: GradleException) {
        throw g
    } catch (e: Exception) {
        throw GradleException("release 签名硬失败：keyPassword 错误或私钥不可用（alias=jmail_release）")
    }
}

// 仅在请求 release 构建（含裸 assemble/build/bundle）时校验；Debug 任务不触碰 keystore
val requestedTaskNamesForSigning = gradle.startParameter.taskNames
val releaseRequested = requestedTaskNamesForSigning.any { t ->
    val short = t.substringAfterLast(':')
    t.contains("Release", ignoreCase = true) ||
        short.equals("assemble", ignoreCase = true) ||
        short.equals("build", ignoreCase = true) ||
        short.equals("bundle", ignoreCase = true)
}
if (releaseRequested) validateReleaseSigning()

// OTA 移动清单基址（§2.1：https://<域名>/ota/mobile/manifest.json；debug 可用 -PjmailOtaBaseUrl 覆盖联调）
val otaBaseUrl: String =
    (providers.gradleProperty("jmailOtaBaseUrl").orNull ?: "https://jmail.cn/ota/mobile/").trimEnd('/') + "/"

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
        versionCode = 80203    // AGENTS.md 红线 5：与 tauri.conf.json/Cargo.toml/app.json5 四处一致
        versionName = "0.8.23"
        // 0.8.20 OTA：移动清单基址（release 固定 https://jmail.cn/ota/mobile/；debug 可 -PjmailOtaBaseUrl 覆盖）
        buildConfigField("String", "JMAIL_OTA_BASE_URL", "\"$otaBaseUrl\"")
        // 05 §7.1：versionCode = (major*1_000_000 + minor*1_000 + patch)*10 + channelIdx（M2 打包时启用）
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }

    // ===== 签名（D-20）：正式 keystore 离线保管于 android/keystore/（目录整体不入 git）=====
    // keystore.properties（storeFile 可选 / storePassword / keyAlias / keyPassword）+ jmail-release.jks；
    // 0.8.20 起 release 配置无条件指向 release（不再回退 debug）；release 任务在配置期先 validateReleaseSigning()。
    signingConfigs {
        create("release") {
            storeFile = releaseStoreFile
            storePassword = releaseStorePassword
            keyAlias = releaseKeyAlias.ifBlank { "jmail_release" }
            keyPassword = releaseKeyPassword
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true         // R8 fullMode（05 §7.1）
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            // 0.8.20 硬失败改造：release 只使用 release 签名配置（缺密钥/口令不对已在配置期抛 GradleException）
            signingConfig = signingConfigs.getByName("release")
            // 0.8.11 发布修复（release-0811 2026-12-15）：release buildType 也须生成这两个字段，
            // 否则 compileCnReleaseKotlin 对 BuildConfig.JMAIL_*_DEBUG 的引用无法解析。
            // release 运行语义不变：BuildConfig.DEBUG 恒 false ⇒ if 分支被 R8 静态折叠删除，
            // 实际取值路径恒为 Kotlin 侧硬编码 https://jmail.cn 常量（与历史版本逐字节等价）。
            buildConfigField("String", "JMAIL_UPDATE_URL_DEBUG", "\"http://dbg-update.jmail.test:8080/update/latest.json\"")
            buildConfigField("String", "JMAIL_REVOKE_URL_DEBUG", "\"http://dbg-update.jmail.test:8080/update/revoke.json\"")
        }
        debug {
            applicationIdSuffix = ".debug" // 避免与正式包共存冲突
            // ── 联测端点覆盖开关（项目协调 2026-12-15 10:29 评审结论 + 11:4x 选 A；仅 debug buildType 生成）──
            // release buildType 不生成这两个字段，release 取值路径为 Kotlin 侧硬编码常量
            // （AboutScreen.kt / MailRepository.kt），行为与历史版本逐字节等价。
            // 默认占位 .test 域（非真实地址，公开仓零内网 IP）——实际测试端点由 VIP 执行单定，
            // 构建时覆盖机制：
            //   ./gradlew -PjmailDebugUpdateHost=http://<LAN-HOST>:<PORT> \
            //             -PjmailDebugRevokeHost=http://<LAN-HOST>:<PORT> assembleCnDebug
            // （-P 值可为内网 IP，属构建时注入，不进源码不进公开仓）
            val debugUpdateHost = providers.gradleProperty("jmailDebugUpdateHost").orNull
                ?: "http://dbg-update.jmail.test:8080" // 占位：.test 保留域，非真实地址
            val debugRevokeHost = providers.gradleProperty("jmailDebugRevokeHost").orNull
                ?: debugUpdateHost
            buildConfigField("String", "JMAIL_UPDATE_URL_DEBUG", "\"$debugUpdateHost/update/latest.json\"")
            buildConfigField("String", "JMAIL_REVOKE_URL_DEBUG", "\"$debugRevokeHost/update/revoke.json\"")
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

    // ===== ABI 拆分（05 §7.1：cn 出 per-ABI APK，global 走 AAB）=====
    // 门禁真实化（本波）：release 出 arm64-v8a / armeabi-v7a 两个 per-ABI APK，x86_64 仅 debug；
    // isUniversalApk=false 保证不再产出整包（CI per-ABI 体积断言 ≤30MB 才有意义，见 ci-android.yml）。
    //
    // ⚠ AGP 9 硬约束：`splits.abi` 与 `ndk.abiFilters` **互斥**（同时设置直接 fail：
    // "Conflicting configuration … cannot be present when splits abi filters are set"）。
    // 因此 release 的 ABI 裁剪只能落在 splits 的 include 上——按本次构建请求的任务集合决定：
    //   · 全 release 构建（assembleCnRelease / assembleGlobalRelease / assembleRelease）→ 2 ABI（不含 x86_64）
    //   · 其他（含 debug、混跑）→ 3 ABI（debug 需 x86_64 供模拟器）
    // 这样 `assembleCnDebug` 出 3 个 debug per-ABI 包、`assembleCnRelease` 出 2 个 release per-ABI 包，
    // 且不违反 AGP 互斥约束；CI 以 release-only 任务调用（见 ci-android.yml）。
    val requestedTasks = gradle.startParameter.taskNames
    val releaseOnlyBuild = requestedTasks.isNotEmpty() &&
        requestedTasks.all { it.contains("Release", ignoreCase = true) } &&
        requestedTasks.none { it.contains("Debug", ignoreCase = true) }
    splits {
        abi {
            isEnable = true
            reset()
            if (releaseOnlyBuild) {
                include("arm64-v8a", "armeabi-v7a")
            } else {
                include("arm64-v8a", "armeabi-v7a", "x86_64")
            }
            isUniversalApk = false
        }
    }

    // ===== UniFFI 绑定源集挂载（05 §3.1：生成代码提交仓库，勿改绑定文件本身）=====
    // srcDir 指向 core/bindings/android 后 uniffi.jmail_api / uniffi.jmail_model 两包随工程编译；
    // so 已在 app/src/main/jniLibs/<abi>/（默认 jniLibs 目录，无需额外配置）。
    // AGP 9 内置 Kotlin：Kotlin 编译任务只消费 kotlin 源集（java.srcDirs 不再传递），双挂载保险。
    //
    // `-PjmailBindingsPath=<相对 android/ 的路径>`：供「绑定物临时不可用」时做壳侧编译验证
    // （例如 core 线正在重新生成绑定、工作树里是半写状态）；缺省 = 仓库内 core/bindings/android，
    // CI 与正式出包一律走缺省值。
    val bindingsPath = (providers.gradleProperty("jmailBindingsPath").orNull
        ?: "../../core/bindings/android")
    sourceSets {
        // 注意：srcDirs(...) 是「赋值」不是「追加」——必须把默认源集写全，
        // 否则应用自身源码（src/main/kotlin）不参与编译，表现为满屏 Unresolved reference。
        getByName("main") {
            java.srcDirs("src/main/java", "src/main/kotlin", bindingsPath)
            kotlin.srcDirs("src/main/java", "src/main/kotlin", bindingsPath)
        }
        // 单元测试源集（MasterSecretPolicyTest 等纯 JVM 用例）
        getByName("test") {
            java.srcDirs("src/test/java", "src/test/kotlin")
            kotlin.srcDirs("src/test/java", "src/test/kotlin")
        }
    }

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
    // M2 W1-2 导航骨架（docs/10 §10）：NavHost 推栈 + material3 原生组件同语义骨架
    // （material3-adaptive 库 W5 medium 波再锁版引入，本波用 NavigationBar+ModalNavigationDrawer+NavHost）
    implementation(libs.androidx.navigation.compose)
    implementation(libs.androidx.compose.material.icons.extended)   // 随 Compose BOM 管理版本
    debugImplementation(libs.androidx.compose.ui.tooling)

    // ===== 后台收信 / 通知 / 应用锁（05 §5/§6；本波新增依赖）=====
    // WorkManager 周期同步底座（第 1 级，15/30/60 min）
    implementation(libs.androidx.work.runtime.ktx)
    // 应用锁 BiometricPrompt（弱生物识别 + 设备凭据；依赖 FragmentActivity）
    implementation(libs.androidx.biometric)
    implementation(libs.androidx.fragment.ktx)

    // ===== 单元测试（P0 主密码决策表回归护栏；纯 JVM，无 Robolectric）=====
    testImplementation("junit:junit:4.13.2")

    // ===== M2 W3-W4 数据接线（05 §3.1/§3.2）=====
    // UniFFI Kotlin 绑定走 JNA（com.sun.jna）；Android 端必须取 @aar 变体
    // （jar 变体不含 android-<abi>/libjnidispatch.so，真机报 "Native library
    // com/sun/jna/android-aarch64/libjnidispatch.so not found"，首装实证）。
    implementation("net.java.dev.jna:jna:5.14.0@aar")
    // uniffi 生成代码 async 导出 suspend（内部 GlobalScope.launch/suspendCancellableCoroutine）。
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.9.0")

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
