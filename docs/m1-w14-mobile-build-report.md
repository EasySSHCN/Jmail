# M1-W14 移动端双平台真实构建验证报告（m1-w14-mobile-build-report）

> 2026-12-04 · 执行档 GLM-5.3-Flash（子代理 m1w14-mobile-build）· 输入：AGENTS.md、docs/m04-mobile-skeleton-report.md、docs/m1-w13-mobile-icons-report.md、docs/m1-w11-report.md（仅红线行相关）
> 文件域：`android/`、`harmony/` 全部 + 本报告。未触碰 core/windows/website/scripts/reqpool/.github/design/docs 其他文档。禁 git commit/push（改动全部停留工作区）。

## 0. 结论先行

| 项 | Android | HarmonyOS |
|---|---|---|
| 全量构建 | ✅ cn + global 双 flavor BUILD SUCCESSFUL（M04 遗留 L1 关闭） | ✅ assembleHap 复验 BUILD SUCCESSFUL（33 任务，LOGO 更新后仍绿） |
| 产物 | ✅ app-cn-debug.apk 28.1MB / app-global-debug.apk 28.1MB | ✅ entry-default-unsigned.hap 54.5KB（更新时间 21:17，较 M04 33.9KB 增量=LOGO 真实资产） |
| 产物校验 | ✅ aapt badging 全项命中（包名/版本/权限/图标/三语 label/launchable） | ✅ unsigned hap 存在 + 大小合理（No signingConfig=预期） |
| 安装冒烟 | ✅ **真机 PQY0221128016894 安装→启动→零 crash→进程存活** | N/A（无鸿蒙真机，M04 口径维持） |
| Kotlin/ArkTS 编译 | ✅ compileCnDebugKotlin 零错误（骨架代码与 AGP 9.4 内置 Kotlin 兼容，无需改源码） | ✅ CompileArkTS 7.5s 零错误 |
| 问题修复 | 2 项实修（compileSdk 升 37） | 1 项实修（targetSdkVersion 显式补齐） |

**修好的问题 3 项 + 记录性观察 3 项，全部在文件域内闭环。Android 与 HarmonyOS 两条 M2/M3 关键路径构建链路全部跑通。**

## 1. Android 构建结果（任务 A）

### 1.1 构建命令与结果

| 轮次 | 命令 | 结果 |
|---|---|---|
| 第 1 轮 | `gradlew assembleCnDebug --no-daemon --stacktrace` | ❌ `checkCnDebugAarMetadata` FAILED（11 项 AAR 元数据，见 §3 P1） |
| 第 2 轮 | compileSdk 改 `"37.0"` 字符串重跑 | ❌ 脚本编译错：Assignment type mismatch: actual String, expected Int?（见 §3 P2） |
| 第 3 轮 | compileSdk 改整型 `37` 重跑 | ✅ **BUILD SUCCESSFUL in 1m 6s，38 tasks（23 executed, 15 up-to-date）**，exit 0 |
| 第 4 轮 | `gradlew assembleGlobalDebug --no-daemon` | ✅ **BUILD SUCCESSFUL in 39s**，exit 0 |

### 1.2 产物清单

| 产物 | 大小 | 时间戳 | 路径 |
|---|---|---|---|
| app-cn-debug.apk | 29,471,218 B（28.1MB） | 2026-12-04 21:18:17 | `android/app/build/outputs/apk/cn/debug/` |
| app-global-debug.apk | 29,471,230 B（28.1MB） | 2026-12-04 21:19:24 | `android/app/build/outputs/apk/global/debug/` |

### 1.3 aapt dump badging 校验（build-tools 36.0.0）

**cn flavor**（`app-cn-debug.apk`）：

| 判据 | 期望（任务书） | 实测 | 结果 |
|---|---|---|---|
| 包名 | cn.jmail.app | `cn.jmail.app.debug`（cn flavor applicationId 生效 + debug 后缀 `.debug`，buildTypes 骨架设计防正式包共存冲突） | ✅ |
| versionName | 0.1.0 | `0.1.0-cn`（flavor versionNameSuffix 生效）/ versionCode 1 | ✅ |
| SDK | minSdk 29 / targetSdk 35 | sdkVersion:'29' / targetSdkVersion:'35' / compileSdkVersion:'37' | ✅ |
| 权限 | INTERNET / POST_NOTIFICATIONS / FOREGROUND_SERVICE_DATA_SYNC | 四项全在（+FOREGROUND_SERVICE 基础项；第 5 项 `*.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION` 为 AGP 自动生成内部权限，正常） | ✅ |
| icon 资源 | LOGO 落位 | `res/mipmap-{mdpi~xxxhdpi}-v4/ic_launcher.png` 五密度 + round 变体全部打入 APK；xxxhdpi 15,042 B 与源文件字节数一致（真实 LOGO 资产，非占位） | ✅ |
| label | Jmail 捷妹儿 | 默认/zh-CN「Jmail 捷妹儿」、zh-HK/zh-TW「Jmail 捷妹兒」、en「Jmail」三语全对 | ✅ |
| launchable | MainActivity | `com.jmail.app.MainActivity` | ✅ |

**global flavor**（`app-global-debug.apk`）：`app.jmail.global.debug` / `0.1.0-global` / 同四权限 / 同 launchable / 同 icon 映射 ✅（双 flavor 通路验证）。

### 1.4 真机安装冒烟（设备 PQY0221128016894）

| 步骤 | 命令 | 结果 |
|---|---|---|
| 安装 | `adb install -r app-cn-debug.apk` | Success（Streamed Install） |
| 启动 | `adb shell am start -W -n cn.jmail.app.debug/com.jmail.app.MainActivity` | Status: ok，WaitTime 3038ms |
| crash 检查 | `adb logcat -d -t 200` 过滤 FATAL/AndroidRuntime | 零命中 |
| 存活检查 | `adb shell pidof cn.jmail.app.debug` | 16299（启动 4 秒后进程存活） |

global flavor 仅构建验证未安装冒烟（包名切换逻辑同一 manifest 链路，cn 冒烟已覆盖运行时行为；如需可后补，产物已就绪）。

## 2. HarmonyOS 构建复验结果（任务 B）

| 轮次 | 命令 | 结果 |
|---|---|---|
| 第 1 轮（LOGO 更新后复验） | `ohpm install` + `hvigorw.bat assembleHap --mode module -p product=default --no-daemon` | ✅ BUILD SUCCESSFUL in 25.4s，33 tasks（19 executed, 14 up-to-date）；CompileArkTS 8.8s 零错误；WARN targetSdkVersion 未显式配置（→ §3 P3） |
| 第 2 轮（P3 修复后复验） | 同上 | ✅ **BUILD SUCCESSFUL in 23.0s，33 tasks（25 executed, 8 up-to-date）**，exit 0；**targetSdkVersion WARN 消除**；CompileArkTS 7.5s 零错误；仅剩 No signingConfig WARN（D-20 预期） |

### 2.1 HAP 产物校验

| 判据 | 实测 | 结果 |
|---|---|---|
| unsigned hap 存在 | `harmony/entry/build/default/outputs/default/entry-default-unsigned.hap` | ✅ |
| 大小合理 | 55,835 B（54.5KB）@ 21:17:01 | ✅（较 M04 33,913 B 增 21.9KB——LOGO 真实资产替换占位 PNG 所致，方向合理；hvigor 33 任务链完整跑通） |
| 签名 | unsigned（No signingConfig WARN） | ✅ 预期（D-20：AGC 签名 M3 接入） |
| ArkTS 编译 | CompileArkTS 7.5s 通过（EntryAbility + Index.ets V2 语法） | ✅ 零错误 |

环境：hvigor 6.26.22 / ohpm（DevEco 6 tools 目录直调，`C:\Program Files\Huawei\DevEco Studio\tools\{hvigor,ohpm,node}\bin`）；ohpm install 0.16s（零依赖工程）。

## 3. 问题清单与修复对照（任务 C）

### 3.1 实修 3 项

| # | 现象 | 根因 | 修复 | 预防 |
|---|---|---|---|---|
| P1 | `checkCnDebugAarMetadata` FAILED，11 项：Compose animation/ foundation/material-ripple/ui/ui-text/ui-graphics/runtime-saveable 等 1.12.1 系库要求 compileSdk ≥ 37，工程 compileSdk=36 | **Compose BOM 2026.09.00 解析出的 Compose 1.12.x 系库 AAR 元数据 minCompileSdk=37**，骨架定版时 compileSdk=36（M04 记录"本机已装 android-36"）已落后于依赖链要求 | `android/app/build.gradle.kts` compileSdk 36 → **37**（本机 platforms/android-37.0 已装，M04 环境探测在案；targetSdk 保持 35 不动，05 §2 口径 compileSdk/targetSdk 分离） | BOM/依赖升级时先核对目标库 AAR 元数据 minCompileSdk（`checkDebugAarMetadata` 前置）；升级 BOM 与 compileSdk 作为同一次变更评估 |
| P2 | 第 2 轮重跑：`app/build.gradle.kts:15:16 Assignment type mismatch: actual type is 'String', but 'Int?' was expected` | **AGP 9.4 的 `compileSdk` DSL 属性仅收 Int**；API 37 起平台目录带 minor 命名（android-37.0）引发了"用字符串 '37.0' 精确映射"的错误尝试 | compileSdk 恢复整型 **37**——AGP 从 `platforms/android-37.0` 目录名解析 apiLevel=37 正确匹配，badging 实证 compileSdkVersion:'37' | AGP 的 compileSdk 历来 Int 语义；minor 版本平台（36.1/37.0…）由 AGP 目录名解析自动匹配，DSL 无需（也无法）表达 minor |
| P3 | hvigor WARN：The project has not explicitly set the 'targetSdkVersion' version at build-profile.json5 | 骨架 build-profile.json5 products.default 只配了 compatibleSdkVersion，未显式配 targetSdkVersion（hvigor 6 推荐显式配置） | `harmony/build-profile.json5` 显式补 `"targetSdkVersion": "26.0.0"`（与 compatibleSdkVersion 同基线，本机 SDK platformVersion=26.0.1 向下兼容；注释注明 CI 按 06 口径降目标 API 时两处同改）；复验构建 WARN 消除 | hvigor 升级后首跑盯全量 WARN 清单；WARN 逐条显式处置（配置补齐或记录预期），不留哑炮 |

### 3.2 记录性观察 3 项（非阻塞，处置口径在案）

| # | 现象 | 判定 | 处置口径 |
|---|---|---|---|
| P4 | `stripCnDebugDebugSymbols`：Unable to strip libandroidx.graphics.path.so | 依赖库（androidx.graphics）无 debug symbols 可剥，原样打包；非错误，产物正常 | 无需处理；R8/release 阶段体积收口时再核查（M2 门禁） |
| P5 | PowerShell 5.1 下 hvigor/gradlew 的 stderr WARN 行被壳误报为 NativeCommandError，造成「假 exit 1」（首轮 hvigor BUILD SUCCESSFUL 却 exit 1） | 壳层 stderr 直通道为 ErrorRecord 所致，构建引擎本身成功 | 判据以 `BUILD SUCCESSFUL/FAILED` 文本 + `$LASTEXITCODE`（hvigor 经 EXIT_MARKER 显式回读）双确认；CI 用文件日志重定向避免 |
| P6 | hvigor WARN No signingConfig found for product default | **预期**（D-20：AGC 发布证书+Profile M3 接入；M04 已在案） | 维持；M3 签名任务清单已有 L5 |

### 3.3 预期内无问题项（M04 已知坑复验）

- AGP 9.4 无 kotlin-android 插件写法：骨架配置正确，Kotlin 编译一次通过，零复现。
- hvigor 6 modelVersion 5.0.0 / compatibleSdkVersion 三段式 / 本机仅 API 26 SDK：复验全过，零复现。
- 骨架 Kotlin 源码（MainActivity/Theme）与 AGP 9.4 内置 Kotlin 2.x 编译兼容：**无需修改任何源码**，预期中的"占位代码兼容性"问题未发生。
- LOGO 图标资源引用（W13 落位）：双端构建零资源编译错误，APK 内资产字节核对一致。

## 4. 遗留项

| # | 项 | 阶段 | 说明 |
|---|---|---|---|
| L1 | global flavor 真机安装冒烟 | 随手项 | 产物已就绪（app.jmail.global.debug）；cn 冒烟已覆盖运行时链路，global 可在下次设备连接时补装验证 |
| L2 | HAP 真机安装验证 | M3 | 需鸿蒙真机/模拟器 + 签名（当前 unsigned 不能安装；L5 同源） |
| L3 | UniFFI 绑定接入构建验证 | M2 W1-2 | `app/build.gradle.kts` 注释块待 core/bindings 产物启用（M04 L3 维持） |
| L4 | ABI splits / release R8 通路 | M2 | 骨架注释块按 05 §7.1 启用（本轮仅 debug 通路验证） |
| L5 | HAP 签名（AGC） | M3 | M04 L5 维持 |
| L6 | Compose BOM 升级联动 compileSdk 的 CI 检查 | M2 | P1 预防措施落 CI（版本目录变更时跑 checkAarMetadata 前置校验） |

## 5. M2/M3 就绪度评估

- **Android → M2 就绪**：双 flavor 全通路（cn/global）真实构建 + 产物校验 + 真机冒烟全绿；全量依赖链（Compose BOM 2026.09.00 → Compose 1.12.1 / core-ktx / lifecycle / activity-compose）解析与编译零缺口；AGP 9.4 + Kotlin 内置编译链验证成立。M2 挂厂商推送模块 / ABI splits / 正式签名 / UniFFI 接入的前置构建环境全部就绪；唯一依赖注意点 = compileSdk 已升至 37（P1），后续 BOM 升级须联动评估。
- **HarmonyOS → M3 就绪**：LOGO 真实资产更新后 assembleHap 复验绿，ArkTS 零错误，targetSdkVersion 显式配置补齐（WARN 清零，仅剩签名预期项）；33 任务链稳定可复现（两轮 25.4s / 23.0s）。M3 签名（L5）、hms HSP 实体化（M04 L6）、NAPI so 接入（M1-W1 配方已通）前置构建链无阻塞。
- **关键路径预热价值**：本轮把 M04 的 ⚠ assembleDebug 未跑关闭为 ✅，并暴露修复了「BOM↔compileSdk 联动」这一 M2 打包阶段必踩的依赖元数据坑（P1）+ hvigor 显式配置纪律（P3），M2/M3 的构建侧未知数清零。

## 6. 变更文件清单

| 文件 | 变更 |
|---|---|
| android/app/build.gradle.kts | compileSdk 36 → 37 + 注释（P1/P2） |
| harmony/build-profile.json5 | products.default 显式补 targetSdkVersion "26.0.0" + 注释（P3） |
| docs/m1-w14-mobile-build-report.md | 本报告（新增） |

构建产物（build/ 目录，gitignore 域内，非源码变更）：app-cn-debug.apk、app-global-debug.apk、entry-default-unsigned.hap。零 git 操作，未触碰任何禁改目录。

——报告完（v1.0 · 2026-12-04 · m1w14-mobile-build）
