// Jmail Android 鈥?app/build.gradle.kts锛圡4 宸ョ▼楠ㄦ灦锛?
// 瀵归綈 docs/05-android.md锛欴-09锛圞otlin+Compose+UniFFI锛夈€丏-10锛堝悗鍙版敹淇℃潈闄愶級銆?
// 搂7.1 鍙?flavor 鏋勫缓鐭╅樀銆伮? minSdk 29 / targetSdk 35銆?
import java.io.File
import java.io.FileInputStream
import java.security.KeyStore
import java.util.Properties

plugins {
    alias(libs.plugins.android.application)   // AGP 9.4锛氬唴缃?Kotlin 鏀寔锛屾棤闇€ org.jetbrains.kotlin.android
    alias(libs.plugins.kotlin.compose)        // Compose 缂栬瘧鍣ㄦ彃浠讹紙Kotlin 2.x 闅忓彂琛屾彁渚涳級
}

// ===== 设计决策 绛惧悕锛坅ndroid/keystore/ 绂荤嚎淇濈锛屼笉鍏?git锛?====
// 0.8.20 璧?release 绛惧悕纭け璐ワ紙OTA 瑁佸畾鈶狅級锛?
//   - keystore.properties 閿細storeFile锛堝彲閫夛紝榛樿 jmail-release.jks锛? storePassword / keyAlias / keyPassword锛?
//   - keyAlias 蹇呴』涓?jmail_release锛?
//   - 浠讳綍缂哄け / 鍙ｄ护鎴栧埆鍚嶄笉绗?鈫?GradleException锛岀姝㈠洖閫€ debug 绛惧悕锛汥ebug 浠诲姟涓嶅彈褰卞搷銆?
//   - 鏈熸湜 release 璇佷功 SHA-256锛堟瀯寤哄悗鐢?apksigner verify --print-certs 鏂█锛夛細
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
            "release 绛惧悕纭け璐ワ細缂哄皯 ${keystorePropsFile.absolutePath}锛?.8.20 璧风姝㈠洖閫€ debug 绛惧悕锛?,
        )
    }
    val missing = listOf("storePassword", "keyAlias", "keyPassword")
        .filter { keystoreProps.getProperty(it).isNullOrBlank() }
    if (missing.isNotEmpty()) {
        throw GradleException(
            "release 绛惧悕纭け璐ワ細keystore.properties 缂哄皯灞炴€?${missing.joinToString("/")}锛堜笉寰楀洖閫€ debug 绛惧悕锛?,
        )
    }
    if (releaseKeyAlias != "jmail_release") {
        throw GradleException("release 绛惧悕纭け璐ワ細keyAlias 蹇呴』涓?jmail_release锛堝綋鍓?${releaseKeyAlias}锛?)
    }
    if (!releaseStoreFile.exists()) {
        throw GradleException(
            "release 绛惧悕纭け璐ワ細缂哄皯 keystore 鏂囦欢 ${releaseStoreFile.absolutePath}锛堜笉寰楀洖閫€ debug 绛惧悕锛?,
        )
    }
    // 閰嶇疆鏈熸彁鍓嶆牎楠?store 鍙ｄ护 / 鍒悕 / key 鍙ｄ护锛涢敊璇俊鎭笉鍥炴樉浠讳綍鍙ｄ护
    val loaded: KeyStore = try {
        try {
            loadReleaseKeyStore(releaseStoreFile, releaseStorePassword, "JKS")
        } catch (e: Exception) {
            loadReleaseKeyStore(releaseStoreFile, releaseStorePassword, "PKCS12")
        }
    } catch (e: Exception) {
        throw GradleException(
            "release 绛惧悕纭け璐ワ細keystore 鏃犳硶鎵撳紑锛坰torePassword 閿欒鎴栨枃浠舵崯鍧忥紱alias=jmail_release锛?,
        )
    }
    if (!loaded.containsAlias(releaseKeyAlias)) {
        throw GradleException("release 绛惧悕纭け璐ワ細keystore 涓笉瀛樺湪鍒悕 jmail_release")
    }
    try {
        if (loaded.getKey(releaseKeyAlias, releaseKeyPassword.toCharArray()) == null) {
            throw GradleException("release 绛惧悕纭け璐ワ細keyPassword 閿欒锛坅lias=jmail_release锛?)
        }
    } catch (g: GradleException) {
        throw g
    } catch (e: Exception) {
        throw GradleException("release 绛惧悕纭け璐ワ細keyPassword 閿欒鎴栫閽ヤ笉鍙敤锛坅lias=jmail_release锛?)
    }
}

// 浠呭湪璇锋眰 release 鏋勫缓锛堝惈瑁?assemble/build/bundle锛夋椂鏍￠獙锛汥ebug 浠诲姟涓嶈Е纰?keystore
val requestedTaskNamesForSigning = gradle.startParameter.taskNames
val releaseRequested = requestedTaskNamesForSigning.any { t ->
    val short = t.substringAfterLast(':')
    t.contains("Release", ignoreCase = true) ||
        short.equals("assemble", ignoreCase = true) ||
        short.equals("build", ignoreCase = true) ||
        short.equals("bundle", ignoreCase = true)
}
if (releaseRequested) validateReleaseSigning()

// OTA 绉诲姩娓呭崟鍩哄潃锛埪?.1锛歨ttps://<鍩熷悕>/ota/mobile/manifest.json锛沝ebug 鍙敤 -PjmailOtaBaseUrl 瑕嗙洊鑱旇皟锛?
val otaBaseUrl: String =
    (providers.gradleProperty("jmailOtaBaseUrl").orNull ?: "https://jmail.cn/ota/mobile/").trimEnd('/') + "/"

android {
    namespace = "com.jmail.app"
    // 开发阶段锛歝ompileSdk 36 鈫?37锛圕ompose BOM 2026.09.00 鈫?Compose 1.12.x AAR 鍏冩暟鎹姹?
    // compileSdk 鈮?37锛宑heckCnDebugAarMetadata 11 椤?fail锛夈€侫PI 37 璧峰钩鍙扮洰褰曞甫 minor 鐗堟湰
    // 鍛藉悕锛堟湰鏈?platforms/android-37.0锛夛紝AGP 鎸?apiLevel=37 瑙ｆ瀽鍖归厤锛孌SL 浠呮敹 Int銆?
    // targetSdk 淇濇寔 35锛?5 搂2 鍙ｅ緞锛歵argetSdk 鐙珛浜?compileSdk锛岄殢 Play 瑕佹眰锛夈€?
    compileSdk = 37

    defaultConfig {
        // 鍩哄骇 applicationId锛堝崰浣嶏紝瀹為檯鐢?flavor 瑕嗙洊锛涘榻?05 搂7.1 鍙屽寘鍚嶏級
        applicationId = "com.jmail.app"
        minSdk = 29        // Android 10锛?5 搂2锛氫笌 08 搂5.2 鍏煎鐭╅樀 10/12/14/15 瀵归綈锛?
        targetSdk = 35     // 05 搂2锛氶殢褰撴湡 Play 瑕佹眰锛圓PI 35锛?
        versionCode = 80205    // 项目负责人 17:5x 钦定表（协调方 2026-12-29 20:5x 裁定：90000/9000 作废；钦定表为唯一权威，改动须先报 协调方）
        versionName = "0.8.25"
        // 0.8.20 OTA锛氱Щ鍔ㄦ竻鍗曞熀鍧€锛坮elease 鍥哄畾 https://jmail.cn/ota/mobile/锛沝ebug 鍙?-PjmailOtaBaseUrl 瑕嗙洊锛?
        buildConfigField("String", "JMAIL_OTA_BASE_URL", "\"$otaBaseUrl\"")
        // 05 搂7.1锛歷ersionCode = (major*1_000_000 + minor*1_000 + patch)*10 + channelIdx锛圡2 鎵撳寘鏃跺惎鐢級
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }

    // ===== 绛惧悕锛圖-20锛夛細姝ｅ紡 keystore 绂荤嚎淇濈浜?android/keystore/锛堢洰褰曟暣浣撲笉鍏?git锛?====
    // keystore.properties锛坰toreFile 鍙€?/ storePassword / keyAlias / keyPassword锛? jmail-release.jks锛?
    // 0.8.20 璧?release 閰嶇疆鏃犳潯浠舵寚鍚?release锛堜笉鍐嶅洖閫€ debug锛夛紱release 浠诲姟鍦ㄩ厤缃湡鍏?validateReleaseSigning()銆?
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
            isMinifyEnabled = true         // R8 fullMode锛?5 搂7.1锛?
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            // 0.8.20 纭け璐ユ敼閫狅細release 鍙娇鐢?release 绛惧悕閰嶇疆锛堢己瀵嗛挜/鍙ｄ护涓嶅宸插湪閰嶇疆鏈熸姏 GradleException锛?
            signingConfig = signingConfigs.getByName("release")
            // 0.8.11 鍙戝竷淇锛坮elease-0811 2026-12-15锛夛細release buildType 涔熼』鐢熸垚杩欎袱涓瓧娈碉紝
            // 鍚﹀垯 compileCnReleaseKotlin 瀵?BuildConfig.JMAIL_*_DEBUG 鐨勫紩鐢ㄦ棤娉曡В鏋愩€?
            // release 杩愯璇箟涓嶅彉锛欱uildConfig.DEBUG 鎭?false 鈬?if 鍒嗘敮琚?R8 闈欐€佹姌鍙犲垹闄わ紝
            // 瀹為檯鍙栧€艰矾寰勬亽涓?Kotlin 渚х‖缂栫爜 https://jmail.cn 甯搁噺锛堜笌鍘嗗彶鐗堟湰閫愬瓧鑺傜瓑浠凤級銆?
            buildConfigField("String", "JMAIL_UPDATE_URL_DEBUG", "\"http://dbg-update.jmail.test:8080/update/latest.json\"")
            buildConfigField("String", "JMAIL_REVOKE_URL_DEBUG", "\"http://dbg-update.jmail.test:8080/update/revoke.json\"")
        }
        debug {
            applicationIdSuffix = ".debug" // 閬垮厤涓庢寮忓寘鍏卞瓨鍐茬獊
            // 鈹€鈹€ 鑱旀祴绔偣瑕嗙洊寮€鍏筹紙鍗忚皟鏂?2026-12-15 10:29 瑁佸畾 + 11:4x 閫?A锛涗粎 debug buildType 鐢熸垚锛夆攢鈹€
            // release buildType 涓嶇敓鎴愯繖涓や釜瀛楁锛宺elease 鍙栧€艰矾寰勪负 Kotlin 渚х‖缂栫爜甯搁噺
            // 锛圓boutScreen.kt / MailRepository.kt锛夛紝琛屼负涓庡巻鍙茬増鏈€愬瓧鑺傜瓑浠枫€?
            // 榛樿鍗犱綅 .test 鍩燂紙闈炵湡瀹炲湴鍧€锛屽叕寮€浠撻浂鍐呯綉 IP锛夆€斺€斿疄闄呮祴璇曠鐐圭敱 VIP 鎵ц鍗曞畾锛?
            // 鏋勫缓鏃惰鐩栨満鍒讹細
            //   ./gradlew -PjmailDebugUpdateHost=http://<LAN-HOST>:<PORT> \
            //             -PjmailDebugRevokeHost=http://<LAN-HOST>:<PORT> assembleCnDebug
            // 锛?P 鍊煎彲涓哄唴缃?IP锛屽睘鏋勫缓鏃舵敞鍏ワ紝涓嶈繘婧愮爜涓嶈繘鍏紑浠擄級
            val debugUpdateHost = providers.gradleProperty("jmailDebugUpdateHost").orNull
                ?: "http://dbg-update.jmail.test:8080" // 鍗犱綅锛?test 淇濈暀鍩燂紝闈炵湡瀹炲湴鍧€
            val debugRevokeHost = providers.gradleProperty("jmailDebugRevokeHost").orNull
                ?: debugUpdateHost
            buildConfigField("String", "JMAIL_UPDATE_URL_DEBUG", "\"$debugUpdateHost/update/latest.json\"")
            buildConfigField("String", "JMAIL_REVOKE_URL_DEBUG", "\"$debugRevokeHost/update/revoke.json\"")
        }
    }

    // ===== 鍙?flavor 鍗曟牳蹇冿紙设计决策锛?5 搂7.1 鏋勫缓鐭╅樀锛?=====
    flavorDimensions += "channel"
    productFlavors {
        create("cn") {
            dimension = "channel"
            applicationId = "cn.jmail.app"      // 05 搂7.1 鍥藉唴杞ㄥ寘鍚?
            versionNameSuffix = "-cn"
            // TODO(开发阶段)锛氭寕 push-huawei/xiaomi/oppo/vivo/honor 妯″潡渚濊禆锛圚ilt multi-bindings锛?5 搂5.3锛夈€?
            // 鍘傚晢鎺ㄩ€?SDK 鍥藉唴浠撳簱鍧愭爣鍗犱綅锛堝惎鐢?settings.gradle.kts 鍐?aliyun 闀滃儚鍚庢寜鍚勫 SDK 鍧愭爣琛ワ級锛?
            // implementation("com.huawei.hms:push:PLACEHOLDER")
            // implementation("com.xiaomi.mipush:sdk:PLACEHOLDER")
        }
        create("global") {
            dimension = "channel"
            applicationId = "app.jmail.global"  // 05 搂7.1 娴峰杞ㄥ寘鍚?
            versionNameSuffix = "-global"
            // TODO(开发阶段)锛氭寕 push-fcm 渚濊禆锛圥lay App Signing + AAB锛?5 搂7.1/搂7.2锛?
            // implementation(platform("com.google.firebase:firebase-bom:PLACEHOLDER"))
        }
    }

    // ===== ABI 鎷嗗垎锛?5 搂7.1锛歝n 鍑?per-ABI APK锛実lobal 璧?AAB锛?====
    // 闂ㄧ鐪熷疄鍖栵紙鏈尝锛夛細release 鍑?arm64-v8a / armeabi-v7a 涓や釜 per-ABI APK锛寈86_64 浠?debug锛?
    // isUniversalApk=false 淇濊瘉涓嶅啀浜у嚭鏁村寘锛圕I per-ABI 浣撶Н鏂█ 鈮?0MB 鎵嶆湁鎰忎箟锛岃 ci-android.yml锛夈€?
    //
    // 鈿?AGP 9 纭害鏉燂細`splits.abi` 涓?`ndk.abiFilters` **浜掓枼**锛堝悓鏃惰缃洿鎺?fail锛?
    // "Conflicting configuration 鈥?cannot be present when splits abi filters are set"锛夈€?
    // 鍥犳 release 鐨?ABI 瑁佸壀鍙兘钀藉湪 splits 鐨?include 涓娾€斺€旀寜鏈鏋勫缓璇锋眰鐨勪换鍔￠泦鍚堝喅瀹氾細
    //   路 鍏?release 鏋勫缓锛坅ssembleCnRelease / assembleGlobalRelease / assembleRelease锛夆啋 2 ABI锛堜笉鍚?x86_64锛?
    //   路 鍏朵粬锛堝惈 debug銆佹贩璺戯級鈫?3 ABI锛坉ebug 闇€ x86_64 渚涙ā鎷熷櫒锛?
    // 杩欐牱 `assembleCnDebug` 鍑?3 涓?debug per-ABI 鍖呫€乣assembleCnRelease` 鍑?2 涓?release per-ABI 鍖咃紝
    // 涓斾笉杩濆弽 AGP 浜掓枼绾︽潫锛汣I 浠?release-only 浠诲姟璋冪敤锛堣 ci-android.yml锛夈€?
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

    // ===== UniFFI 缁戝畾婧愰泦鎸傝浇锛?5 搂3.1锛氱敓鎴愪唬鐮佹彁浜や粨搴擄紝鍕挎敼缁戝畾鏂囦欢鏈韩锛?====
    // srcDir 鎸囧悜 core/bindings/android 鍚?uniffi.jmail_api / uniffi.jmail_model 涓ゅ寘闅忓伐绋嬬紪璇戯紱
    // so 宸插湪 app/src/main/jniLibs/<abi>/锛堥粯璁?jniLibs 鐩綍锛屾棤闇€棰濆閰嶇疆锛夈€?
    // AGP 9 鍐呯疆 Kotlin锛欿otlin 缂栬瘧浠诲姟鍙秷璐?kotlin 婧愰泦锛坖ava.srcDirs 涓嶅啀浼犻€掞級锛屽弻鎸傝浇淇濋櫓銆?
    //
    // `-PjmailBindingsPath=<鐩稿 android/ 鐨勮矾寰?`锛氫緵銆岀粦瀹氱墿涓存椂涓嶅彲鐢ㄣ€嶆椂鍋氬３渚х紪璇戦獙璇?
    // 锛堜緥濡?core 绾挎鍦ㄩ噸鏂扮敓鎴愮粦瀹氥€佸伐浣滄爲閲屾槸鍗婂啓鐘舵€侊級锛涚己鐪?= 浠撳簱鍐?core/bindings/android锛?
    // CI 涓庢寮忓嚭鍖呬竴寰嬭蛋缂虹渷鍊笺€?
    val bindingsPath = (providers.gradleProperty("jmailBindingsPath").orNull
        ?: "../../core/bindings/android")
    sourceSets {
        // 娉ㄦ剰锛歴rcDirs(...) 鏄€岃祴鍊笺€嶄笉鏄€岃拷鍔犮€嶁€斺€斿繀椤绘妸榛樿婧愰泦鍐欏叏锛?
        // 鍚﹀垯搴旂敤鑷韩婧愮爜锛坰rc/main/kotlin锛変笉鍙備笌缂栬瘧锛岃〃鐜颁负婊″睆 Unresolved reference銆?
        getByName("main") {
            java.srcDirs("src/main/java", "src/main/kotlin", bindingsPath)
            kotlin.srcDirs("src/main/java", "src/main/kotlin", bindingsPath)
        }
        // 鍗曞厓娴嬭瘯婧愰泦锛圡asterSecretPolicyTest 绛夌函 JVM 鐢ㄤ緥锛?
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

// JVM 鐩爣 17 涓?compileOptions 瀵归綈锛汚GP 9 鍐呯疆 Kotlin 鍚?kotlinOptions DSL 绉婚櫎锛?
// 05 搂3.2 绾﹀畾锛堟牳蹇冭皟鐢ㄥ浐瀹?Dispatchers.IO锛夊湪 data 灞傛帴鍏ユ椂浠ュ崗绋嬭鑼冭惤瀹炪€?

dependencies {
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.lifecycle.runtime.ktx)
    implementation(libs.androidx.activity.compose)
    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.compose.ui)
    implementation(libs.androidx.compose.ui.graphics)
    implementation(libs.androidx.compose.ui.tooling.preview)
    implementation(libs.androidx.compose.material3)
    implementation(libs.androidx.compose.material.window)   // 涓夋爮鏂偣 WindowSizeClass锛?5 搂3 鎶樺彔灞?骞虫澘锛?
    // 开发阶段 开发阶段-2 瀵艰埅楠ㄦ灦锛坉ocs/10 搂10锛夛細NavHost 鎺ㄦ爤 + material3 鍘熺敓缁勪欢鍚岃涔夐鏋?
    // 锛坢aterial3-adaptive 搴?开发阶段 medium 娉㈠啀閿佺増寮曞叆锛屾湰娉㈢敤 NavigationBar+ModalNavigationDrawer+NavHost锛?
    implementation(libs.androidx.navigation.compose)
    implementation(libs.androidx.compose.material.icons.extended)   // 闅?Compose BOM 绠＄悊鐗堟湰
    debugImplementation(libs.androidx.compose.ui.tooling)

    // ===== 鍚庡彴鏀朵俊 / 閫氱煡 / 搴旂敤閿侊紙05 搂5/搂6锛涙湰娉㈡柊澧炰緷璧栵級=====
    // WorkManager 鍛ㄦ湡鍚屾搴曞骇锛堢 1 绾э紝15/30/60 min锛?
    implementation(libs.androidx.work.runtime.ktx)
    // 搴旂敤閿?BiometricPrompt锛堝急鐢熺墿璇嗗埆 + 璁惧鍑嵁锛涗緷璧?FragmentActivity锛?
    implementation(libs.androidx.biometric)
    implementation(libs.androidx.fragment.ktx)

    // ===== 鍗曞厓娴嬭瘯锛圥0 涓诲瘑鐮佸喅绛栬〃鍥炲綊鎶ゆ爮锛涚函 JVM锛屾棤 Robolectric锛?====
    testImplementation("junit:junit:4.13.2")

    // ===== 开发阶段 开发阶段 鏁版嵁鎺ョ嚎锛?5 搂3.1/搂3.2锛?====
    // UniFFI Kotlin 缁戝畾璧?JNA锛坈om.sun.jna锛夛紱Android 绔繀椤诲彇 @aar 鍙樹綋
    // 锛坖ar 鍙樹綋涓嶅惈 android-<abi>/libjnidispatch.so锛岀湡鏈烘姤 "Native library
    // com/sun/jna/android-aarch64/libjnidispatch.so not found"锛岄瑁呭疄璇侊級銆?
    implementation("net.java.dev.jna:jna:5.14.0@aar")
    // uniffi 鐢熸垚浠ｇ爜 async 瀵煎嚭 suspend锛堝唴閮?GlobalScope.launch/suspendCancellableCoroutine锛夈€?
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.9.0")

    // ===== UniFFI 鐢熸垚鐗╂帴鍏ワ紙设计决策锛涙湭鐢熸垚鍓嶇寮曠敤锛岄槻缂栬瘧鎶ラ敊锛?=====
    // TODO(M0-2/开发阶段 开发阶段-2)锛歝ore/bindings 浜х墿鐢熸垚鍚庡惎鐢ㄤ互涓嬮厤缃紙05 搂3.1 缁戝畾娴佹按绾匡級锛?
    // 1) cargo-ndk 鍑?libjmail_core.so锛坅arch64/armv7/x86_64 涓?ABI锛宺elease strip+lto=fat+panic=abort锛?
    //    鏀?core/src/main/jniLibs/<abi>/锛?
    // 2) uniffi-bindgen 鐢熸垚 Kotlin 鎻愪氦浠撳簱锛岀洰褰?Jmail/core/bindings/android/锛?
    // android {
    //     sourceSets {
    //         getByName("main") {
    //             java.srcDirs("../../core/bindings/android")
    //             jniLibs.srcDirs("../../core/bindings/android/jniLibs")
    //         }
    //     }
    // }
    // 3) so 鍐呭祵 core_version + schema_version 鍚姩鏍￠獙 fail-fast锛?5 搂3.1 鐗堟湰闃查敊閰嶏級銆?
}
