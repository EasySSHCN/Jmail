# M04 移动端工程骨架报告（Android + HarmonyOS）

> 2026-12-03 · 执行档 GLM-5.3-Flash（子代理 m04-mobile-skeleton）· 输入：docs/05-android.md、docs/06-harmonyos.md、docs/02-技术架构.md（D-09~D-12）
> 文件域：`android/`、`harmony/` 全部 + 本报告。未触碰 core/windows/scripts/reqpool/.github/design/docs 其他文档。未 git commit/push。

## 0. 结论先行

| 项 | Android | HarmonyOS |
|---|---|---|
| 工程骨架 | ✅ 完整（21 文件） | ✅ 完整（24 文件） |
| 工具链自举 | ✅ `gradlew.bat --version`（Gradle 9.9.2 + JDK 21） | ✅ hvigor 6.26.22（DevEco 6 内置） |
| 配置解析冒烟 | ✅ `gradlew help` BUILD SUCCESSFUL（AGP 9.4.0 远端解析通过） | ✅ `hvigor assembleHap` BUILD SUCCESSFUL（33 任务） |
| 构建产物 | ⚠ assembleDebug 未跑（M1 项） | ✅ `entry-default-unsigned.hap` 33.9KB（未签名=预期） |

## 1. Android 工程结构清单（android/）

```
android/
├─ settings.gradle.kts          # 仅 :app；目标模块拓扑（05 §2：core/data/feature/push/service/design）以注释列出，逐步启用
├─ build.gradle.kts             # AGP 9.4.0（apply false）；AGP 9 起内置 Kotlin，无 kotlin-android 插件
├─ gradle.properties            # 4G JVM / parallel / configuration-cache；版本四处一致提示（红线 5）
├─ gradle/libs.versions.toml    # 版本单一来源：AGP 9.4.0 / Kotlin 2.2.21 / Compose BOM 2026.09.00 / activity-compose 1.11.0
├─ gradle/wrapper/              # gradle-wrapper.properties（gradle-9.9.2-bin.zip）+ wrapper jar（49,154 B）
├─ gradlew / gradlew.bat        # 官方 9.9.2 脚本（本机缓存 Gradle 生成，非手写）
├─ .gitignore / README.md
└─ app/
   ├─ build.gradle.kts          # 见 §1.1
   ├─ proguard-rules.pro        # R8 占位（UniFFI keep 规则 TODO）
   └─ src/main/
      ├─ AndroidManifest.xml    # 权限见 §1.2；allowBackup=false；networkSecurityConfig；dataExtractionRules 全排除
      ├─ kotlin/com/jmail/app/
      │  ├─ MainActivity.kt     # Compose 三栏自适应（BoxWithConstraints，<600 sm / 600–840 md / ≥840 lg，与 06 §3.1 同口径）
      │  └─ ui/theme/Theme.kt   # Material3 占位（TODO：design/tokens.json 生成替换）
      └─ res/
         ├─ values|values-zh-rTW|values-en/strings.xml   # 三语（05 §2 i18n），app_name=Jmail 捷妹儿/捷妹兒/Jmail
         ├─ values/themes.xml    # Theme.Jmail（Material.NoActionBar）
         └─ xml/{network_security_config,data_extraction_rules}.xml  # 禁明文 + 备份全排除（凭据/jmail.db 不进任何通道）
```

### 1.1 app/build.gradle.kts 关键配置

- `namespace=com.jmail.app`；`defaultConfig.applicationId=com.jmail.app`（基座占位）。
- **双 flavor（flavorDimensions "channel"）**：`cn → applicationId=cn.jmail.app`（versionNameSuffix -cn）、`global → app.jmail.global`（-global）——对齐 05 §7.1 双包名；厂商推送/FCM 依赖以注释占位（M2 挂模块）。
- `minSdk 29 / targetSdk 35 / compileSdk 36`（本机 platforms/android-36 已装）。
- `versionName 0.1.0 / versionCode 1`（红线 5：与 tauri.conf.json/Cargo.toml/app.json5 一致，M1 接 verify-version-sync.ps1）。
- Compose BOM + material3 + material3-window-size-class（三栏断点）；`buildTypes.release` R8 fullMode（minify+shrink，05 §7.1）。
- **UniFFI 预留**（注释块 + TODO，未生成前零引用不报错）：`java.srcDirs("../../core/bindings/android")` + `jniLibs.srcDirs(...)`，含 cargo-ndk 三 ABI、strip+lto=fat+panic=abort、core_version/schema_version fail-fast 校验说明（05 §3.1）。
- **签名占位**：signingConfigs 注释块走 `JMAIL_SIGN_STORE/..._PASS/..._KEY_ALIAS/..._KEY_PASS` 环境变量（D-20 密钥离线保管），未配置不注入、不阻塞 debug。
- ABI splits（arm64-v8a/armeabi-v7a/x86_64，isUniversalApk=false）按 05 §7.1 注释预留，M2 打包启用。

### 1.2 Manifest 权限（05 §5）

| 权限 | 用途 |
|---|---|
| INTERNET | 收发邮件 |
| POST_NOTIFICATIONS | Android 13+ 运行时通知（05 §6：隐私同意后弹一次） |
| FOREGROUND_SERVICE | 前台服务基础权限 |
| FOREGROUND_SERVICE_DATA_SYNC | Android 14+ 实时模式 IDLE（05 §5.2） |

`REQUEST_IGNORE_BATTERY_OPTIMIZATIONS` 未声明（05 §5.2：仅用户开启实时收信时定向弹，M2 声明）。IdleForegroundService 以 TODO 注释占位。

## 2. HarmonyOS 工程结构清单（harmony/）

```
harmony/
├─ AppScope/
│  ├─ app.json5                # bundleName com.jmail.app / versionName 0.1.0 / versionCode 1（红线 5）
│  └─ resources/{base,zh_TW,en_US}/element/string.json + base/media/app_icon.png  # 三语 + 图标
├─ build-profile.json5         # products.default：compatibleSdkVersion "26.0.0" / runtimeOS HarmonyOS；modules: entry
├─ hvigorfile.ts               # appTasks（@ohos/hvigor-ohos-plugin）
├─ hvigor/hvigor-config.json5  # modelVersion "5.0.0"（项目结构版本）；构建链 hvigor 6.26.22 由 DevEco tools 提供
├─ oh-package.json5            # modelVersion 5.0.0（hvigor 6 必需字段）
├─ entry/
│  ├─ oh-package.json5 / hvigorfile.ts (hapTasks) / build-profile.json5 / obfuscation-rules.txt
│  └─ src/main/
│     ├─ module.json5          # 权限 INTERNET + KEEP_BACKGROUND_RUNNING（06 §2.2 红线：仅此两项）；deviceTypes phone/tablet/2in1
│     ├─ ets/entryability/EntryAbility.ets   # Stage UIAbility（onWindowStageCreate → pages/Index）
│     ├─ ets/pages/Index.ets   # 三栏自适应（06 §3.1 断点 sm<600/md 600–840/lg≥840，GridRow breakpoints WindowSize 驱动）
│     │                        # @ComponentV2 + @Local + @Param（状态管理 V2）；Navigation(NavigationMode.Auto)；文案 $string 含「Jmail 捷妹儿」
│     └─ resources/
│        ├─ base/{element/string.json,element/color.json,media/icon.png,profile/main_pages.json}
│        ├─ zh_TW/element/string.json
│        └─ en_US/element/string.json        # 三语（06 §2.2 i18n）
├─ hms/README.md               # 动态模块占位：push/account/iap 目录说明 + HSP 动态加载红线（§2.4）
└─ .gitignore                  # build/.hvigor/oh_modules/签名材料
```

### 2.4 hms/ 动态加载隔离边界（D-11/D-12/D-18）

1. hms 计划为 **HSP**，运行时 `import(...)` 动态加载；**缺失 HMS 环境整层跳过，核心邮件功能必须可用**（02 §4 / 06 §8 验收红线）。
2. entry/commons **禁止静态 import** hms 任何模块；只能 feature gate + 动态 import。
3. 推送唤醒 opt-in 默认关（D-18）；仅「用户同意中继 + 提供方支持 watch」启用，QQ/163/126 永不产生推送流量（06 §12-4 口径）。

## 3. 冒烟结果（判据明细）

| # | 判据 | 结果 | 证据 |
|---|---|---|---|
| A1 | `gradlew.bat --version` wrapper 自举 | ✅ | Gradle 9.9.2（2026-11-19）/ Launcher JVM 21.0.9（JAVA_HOME=jdk-21 正确接管，PATH java 1.8 无影响）/ wrapper jar 49,154 B |
| A2 | 配置解析（settings+root+app+toml+AGP 远端解析） | ✅ | `gradlew help` BUILD SUCCESSFUL in 25s；configuration cache stored |
| A3 | assembleDebug 全量构建 | ⚠ 未跑（M1 项） | 需解析全依赖（compose/ui 等 ~百 MB）；配置已验证可解析，风险低；记入 §5 遗留 |
| B1 | ohpm install | ✅ | install completed in 0s 207ms（零依赖工程） |
| B2 | hvigor assembleHap | ✅ | BUILD SUCCESSFUL in 25.9s，33/33 tasks；`CompileArkTS 10.3s` 通过（V2 语法+EntryAbility） |
| B3 | HAP 产物 | ✅ | `harmony/entry/build/default/outputs/default/entry-default-unsigned.hap`（33,913 B）；WARN No signingConfig=预期（D-20 AGC 签名 M3 接入） |
| B4 | JSON5/结构完整性自检 | ✅ | 文件树核对（§1/§2 清单）+ hvigor schema 校验即隐式 JSON5 解析校验（3 轮报错→修复→通过） |

环境探测事实：ANDROID_HOME ndk=r27c、build-tools 30.0.3~36.0.0、platforms 33~37、platform-tools ✅；DevEco 6（hvigor 6.26.22、ohpm 26.0.1.220、SDK apiVersion=26/platformVersion=26.0.1）；gradle 不在 PATH（wrapper 方案成立）；node v24.22.2。

## 4. 对 05/06 文档的实现级澄清与差异（均非推翻性；其中 #2/#3 已按 02 §9.2 登记为澄清型 ADR v0.1e、#5 登记为 v0.1c，#1/#4/#6/#7 不触发 ADR）

1. **包名基座（05 §7.1 vs 任务书）**：defaultConfig 基座 `com.jmail.app`（任务书口径）+ flavor 覆盖 `cn.jmail.app` / `app.jmail.global`（05 §7.1 权威口径）两者并存，构建生效包名以 flavor 为准。
2. **AGP 9 移除 kotlin-android 插件**：AGP 9.0 起内置 Kotlin 支持，`org.jetbrains.kotlin.android` 应用即报错（issuetracker 438678642）。骨架 = AGP 9.4.0 + `org.jetbrains.kotlin.plugin.compose`，无 kotlin-android。05 §1"Kotlin 2.x"语义不变（编译能力由 AGP 内置 Kotlin 提供）。
3. **Kotlin 版本取 2.2.21**（确定存在的稳定 bugfix 线）：2026-12 时点语言版 2.3.x/2.4.x 迭代中，Gradle 9.9.2 内嵌 Kotlin 2.4.21 佐证 2.4 线活跃；M1 CI 锁定后可升级。Compose 编译器插件与 Kotlin 同版本。
4. **hvigor modelVersion=5.0.0（hvigor 6.26.22 实测）**：`modelVersion` 是**项目结构版本**（DevEco 6 内嵌模板同为 5.0.0），非 hvigor 自身版本号；构建链版本由 DevEco 安装目录 tools/hvigor 6.26.22 提供。任务书"版本对齐"以此方式满足。另：**oh-package.json5 必须含 modelVersion**（仅 hvigor-config 有会报 00303024）。
5. **compatibleSdkVersion 格式（hvigor 6 实测）**：API ≥26 用三段式 `"26.0.0"`；API 10–25 用 `"x.y.z(n)"` 括号式（如 06 文档时代 API 12 → `"5.0.0(12)"`）。本机仅装 API 26 SDK，骨架以 26.0.0 构建验证；06 的 API 12 基线为兼容性决策，代码只用公共 API（06 §8），CI 出包时按 06 口径评估降目标 API（需装 API 12 SDK）。**与 06 的差异属环境约束，记录在案。**
6. **deviceTypes 无 "foldable"**：API 26 schema 合法值 default/phone/tablet/tv/wearable/car/2in1；06 §2.2 示例中的 foldable 不被接受——折叠屏布局由窗口断点 sm/md/lg 覆盖（06 §3.1 本就如此设计），无功能损失。
7. **鸿蒙权限 = INTERNET + KEEP_BACKGROUND_RUNNING**（06 §2.2 红线两项，骨架均已声明并带 reason 文案）；任务书仅要求 INTERNET 占位，按 06 文档补齐第二项（后台收信 D-12 预置）。

## 5. 遗留项（M1 及后续）

| # | 项 | 阶段 | 说明 |
|---|---|---|---|
| L1 | Android assembleDebug 全量构建 | M1 | 配置解析已验证；全量构建需拉全依赖（建议国内网络环境挂 aliyun 镜像，settings.gradle.kts 已留注释） |
| L2 | 版本一致性接线 | M1 | `scripts/verify-version-sync.ps1` 落地后校验四处（tauri.conf.json/Cargo.toml/build.gradle.kts/app.json5 均已 0.1.0/1） |
| L3 | UniFFI 绑定接入 | M0-2/M2 W1-2 | `app/build.gradle.kts` 注释块待 `core/bindings/android/` 产物生成后启用 |
| L4 | 鸿蒙 API 12 基线出包验证 | M3/CI | 需安装 API 12 SDK（或 DevEco 切旧 SDK）；当前仅 API 26 本地验证，代码公共 API 无版本外依赖 |
| L5 | HAP 签名 | M3 | AGC 发布证书 + Profile（D-20）；debug 阶段可配自动签名 |
| L6 | hms/ HSP 实体化 | M3 | 占位 README → HSP 模块 + build-profile modules 注册 |
| L7 | 图标资产 | M1.5 | 两端 icon 为程序生成的占位 PNG；design/tokens.json 后由设计流程替换 |

## 6. 变更文件清单

仅写入文件域：`android/**`（21 文件）、`harmony/**`（24 文件）、本报告。零 git 操作，未触碰任何禁改目录。
