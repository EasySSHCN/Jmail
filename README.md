# Jmail（捷妹儿）

Jmail 是一个多账户聚合、本地优先的跨平台邮件客户端，支持 Windows、Android 与 HarmonyOS NEXT。官网：[jmail.cn](https://jmail.cn) · 镜像：[jmail.vip](https://jmail.vip)。

## 功能概览

- 三栏界面（账户 / 文件夹 / 列表与阅读窗）与多账户聚合收发
- 本地优先：SQLCipher 加密数据库、FTS5 全文检索、增量同步与离线先行操作
- 自建 IMAP/SMTP/POP3 协议栈（rustls），代理链支持 SOCKS5/HTTP
- PGP 端到端加密、规则引擎、定时发送、通知与追踪像素防护
- 在线自更新（清单签名与校验）、多端备份与导出

## 目录结构

| 目录 | 说明 |
|---|---|
| `core/` | Rust 共享核心（数据模型、存储、同步、协议、邮件解析、搜索、规则、加密、平台与 UniFFI 绑定） |
| `windows/` | Tauri 2 桌面壳与 React/TypeScript 界面 |
| `android/` | Kotlin + Jetpack Compose 客户端 |
| `harmony/` | ArkTS + Stage 模型的鸿蒙客户端 |
| `website/` | 官网静态页面与公开资源 |
| `design/` | 设计 token 与品牌源文件 |
| `docs/` | 公开技术文档（见 [docs/README.md](docs/README.md)） |
| `scripts/` | 少量可公开的构建辅助与校验脚本 |

## 构建

依赖：Rust 工具链、Node.js（Windows 前端）、JDK 17+ 与 Android SDK（Android）、DevEco Studio / hvigor（HarmonyOS）。

```powershell
# Rust 核心测试
cd core
cargo test --workspace

# Windows 前端
cd windows/src
npm install
npm run build
# 随后在 windows/src-tauri 目录执行 tauri build（需本机 Tauri 2 CLI）

# HarmonyOS 打包
pwsh -File scripts/build-harmony.ps1 -BuildMode release

# 版本与设计 token 一致性
pwsh -File scripts/verify-version-sync.ps1
pwsh -File scripts/verify-tokens-sync.ps1
```

Android 工程可直接使用 Gradle wrapper：`cd android && ./gradlew assembleCnRelease`（Windows 使用 `gradlew.bat`）。

> **Android 原生库前置**：本源码包不包含 `android/app/src/main/jniLibs/` 下的 `libjmail_api.so`。运行 Gradle 前需先安装 `cargo-ndk` 与 Android NDK，并在 `core/` 执行：
>
> ```powershell
> cargo ndk -t arm64-v8a -t armeabi-v7a -o ../android/app/src/main/jniLibs build --release -p jmail-api
> ```
>
> 原生库不入包是有意排除构建产物；请按本机环境设置 `ANDROID_NDK_HOME`。

## 源码包说明

- 本包是 0.8.25 候选源码的干净根导出，**不包含任何版本控制历史**。
- 不包含发布二进制、安装包、更新清单、签名证书/密钥、构建输出、测试环境配置、内部验收/治理记录，以及**私有诊断程序、CI 配置和部署/上传脚本**。
- `core/crates/jmail-api/Cargo.toml` 仅保留 `uniffi-bindgen` 与 `vacuum` 两个可公开工具，私有诊断 [[bin]] 条目未纳入。
- 发布构建请在独立环境中配置签名凭据与构建路径重映射；不要复用个人密钥。
- 第三方依赖由 Cargo、npm/pnpm、Gradle、hvigor 按锁定文件获取。

## 许可

MIT License，见 [LICENSE](LICENSE)。
