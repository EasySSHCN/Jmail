# Jmail（捷妹儿）— 产品方案与开发手册

> 产出方式：多子代理编排（GLM-5.4 方案定夺/终审 × GLM-5.3-Flash 执行），Foxmail 7.2.25.592 经 REA 受限静态逆向作为对标证据。
> 日期：2026-12-03 · 总索引与验收：项目协调

## 阅读顺序

| # | 文档 | 内容 | 产出档位 |
|---|---|---|---|
| 0 | [brief.md](<brief.md>) | 产品需求 Brief（统一输入） | 项目协调 |
| 1 | [01-产品方案.md](<01-产品方案.md>) | 定位/差异化/四期路线图（M0→M4）/商业化/风险 | GLM-5.4 |
| 2 | [02-技术架构.md](<02-技术架构.md>) | **全项目选型权威**：Rust 共享核心 + Tauri2/Compose/ArkTS 三端、数据模型 DDL、安全与合规架构、ADR 表 | GLM-5.4 |
| 3 | [03-foxmail-rea-analysis.md](<03-foxmail-rea-analysis.md>) | Foxmail 逆向：32 位 C++Builder + Qt 5.14 + CEF 126、libcurl+OpenSSL 3.0、协议矩阵（IMAP IDLE/XOAUTH2/MAPI-RPC/EWS/EAS/CalDAV）、自研 .box 存储、全量包+MD5 更新、腾讯生态 | GLM-5.3-Flash（REA） |
| 4 | [04-windows.md](<04-windows.md>) | Windows 单文件绿色版：Tauri2 ≤25MB、便携五级判定、WebView2 三级引导、自更新三重校验、EV 云签名 CI | GLM-5.3-Flash |
| 5 | [05-android.md](<05-android.md>) | Android：Compose 多模块、UniFFI 绑定、Room 仅可丢弃缓存、三级后台收信、双 flavor 双轨打包 | GLM-5.3-Flash |
| 6 | [06-harmonyos.md](<06-harmonyos.md>) | 鸿蒙：ArkTS+Stage、Rust NAPI so、三栏自适应折叠屏、Push Kit opt-in、AGC 上架、OpenHarmony 差异表 | GLM-5.3-Flash |
| 7 | [07-protocol-security.md](<07-protocol-security.md>) | 协议与安全：CONDSTORE/QRESYNC 增量同步、OAuth2 三通道、TLS 强校验、凭据三端 KeyStore、SQLCipher+FTS5、SPF/DKIM/DMARC 横幅 | GLM-5.3-Flash |
| 8 | [08-engineering-release.md](<08-engineering-release.md>) | 工程与发布：monorepo、CI 矩阵与三重签名、容器化邮件测试、**需求池双轨登记+每日巡检+满 5 条自动触发发布**（req-pool 流水线落地） | GLM-5.3-Flash |
| 9 | [09-website-ops.md](<09-website-ops.md>) | jmail.cn 官网：六页结构、ICP/App 备案、下载分发+校验和、更新 API 契约、四个服务端落点、SEO/ASO/公测 | GLM-5.3-Flash |
| 10 | [REVIEW.md](<REVIEW.md>) | 终审报告：31 处已修小问题 + R1~R11 返工决策与处置记录 | GLM-5.4 |

## 波次与专项报告（执行档产出，GLM-5.3-Flash）

| 文档 | 内容 |
|---|---|
| [m0-1-pipeline-report.md](<m0-1-pipeline-report.md>) | 需求池流水线搭建与演练 |
| [m0-tech-proof.md](<m0-tech-proof.md>) | 四项技术验证（全 ✅，exe 8.8MB） |
| [m0-3-ci-report.md](<m0-3-ci-report.md>) | CI 流水线与发布脚本 |
| [m04-mobile-skeleton-report.md](<m04-mobile-skeleton-report.md>) | Android/鸿蒙工程骨架（HAP 真构建过） |
| [m05-website-report.md](<m05-website-report.md>) | 官网静态站建设（12 文件，file:// 直开可用） |
| [m1-core-report.md](<m1-core-report.md>) | M1-W1 core 实现（105/105 绿） |
| [m1-w1-review.md](<m1-w1-review.md>) | M1-W1 终审（GLM-5.4） |
| [m1-w2-ui-report.md](<m1-w2-ui-report.md>) | M1-W2 Windows UI（exe 22.98MB） |
| [m1-w3-fix-report.md](<m1-w3-fix-report.md>) | M1-W3 红线修正与接口补齐（122/122 绿） |
| [m1-w5-fix-report.md](<m1-w5-fix-report.md>) | M1-W5 测试反馈修复 |
| [m1-w6-fix-report.md](<m1-w6-fix-report.md>) | M1-W6 缺陷修复 |
| [m1-w7-fix-report.md](<m1-w7-fix-report.md>) | M1-W7 真实库实证修复 |
| [m1-w8-fix-report.md](<m1-w8-fix-report.md>) | M1-W8 测试反馈修复 |
| [updater-research.md](<updater-research.md>) | 同仓三项目升级机制调研（D-08 自更新参考） |
| [m1-w9-report.md](<m1-w9-report.md>) | M1-W9 复测修复 + LOGO Z12 双形态四处应用（189 绿，exe 16.89MB） |
| [m1-w10-report.md](<m1-w10-report.md>) | M1-W10 图标源/附件完整分页/CSS 实证修复/vacuum（193 绿） |
| [m1-w11-report.md](<m1-w11-report.md>) | M1-W11 界面五任务·列表分页·布局三模式（194 绿） |
| [m1-w12-updater-web-report.md](<m1-w12-updater-web-report.md>) | M1-W12 在线升级 website 侧交付（latest.json/部署手册/升级区块） |
| [m1-w13-mobile-icons-report.md](<m1-w13-mobile-icons-report.md>) | M1-W13 移动端图标工程化（16 文件真实 LOGO1 资产） |
| [m1-w13-report.md](<m1-w13-report.md>) | M1-W12/W13 修复合集 12 项（右键菜单/文件夹体系/设置中心 Tab/升级三件套/中文化）；v1.1 补记 R-033/R-034 |
| [m1-w14-mobile-build-report.md](<m1-w14-mobile-build-report.md>) | M1-W14 双平台真实构建（APK 28.1MB×2 + HAP）+ 真机冒烟零 crash |
| [m1-w14b-android-jni-report.md](<m1-w14b-android-jni-report.md>) | M1-W14b Android UniFFI so 构建预热（MainActivity 接线 + jniLibs 落位） |
| [m1-w14-report.md](<m1-w14-report.md>) | M1-W14 复测 10 项修复 + Foxmail 对标 + R-057 列式表格（208 绿） |
| [m1-w15-report.md](<m1-w15-report.md>) | M1-W15 末波收尾（sync_op 回放/便携主密码/outbox 页/jmail-img:///splash ≤3s） |
| [m1-w16-recovery-report.md](<m1-w16-recovery-report.md>) | M1-W16 Cargo.toml 损毁恢复工程 + v0.1.1 终版出包 |
| [m1-w18-updater-deploy-report.md](<m1-w18-updater-deploy-report.md>) | M1-W18 在线升级部署推进（latest.json 实值 + 部署双脚本） |
| [m1-w19-vip-report.md](<m1-w19-vip-report.md>) | M1-W19 VIP 会员体系 + 官网重构多波次（jmail.vip 已上线） |
| [m1-w20-screenshot-report.md](<m1-w20-screenshot-report.md>) | M1-W20 官网大图重制（隔离实例+虚构数据，隐私红线） |
| [m1-w21-core-report.md](<m1-w21-core-report.md>) | M1-W21 core 域修复六项（220 测试绿） |
| [m1-w22-selftest-report.md](<m1-w22-selftest-report.md>) | M1-W22 Windows CLI 自动化自测（v0.1.2 发布门禁 v4 全 PASS） |
| [m1-w23-fix-report.md](<m1-w23-fix-report.md>) | M1-W23 自测 FAIL 修复（P0×3+P1×3+附带×3，splash 真根因） |
| [m1-w24-report.md](<m1-w24-report.md>) | M1-W24 复测八任务修复（224 绿，v0.1.2 终版） |
| [adr-draft-v0.1o.md](<adr-draft-v0.1o.md>) | ADR v0.1o 草案：create_folder 离线容错（已并入 02 §9.2） |
| [pool-governance-report.md](<pool-governance-report.md>) | **池状态治理报告**（待开发 52→2，50 条回写，根因与防复发） |
| [m1-w35-report.md](<m1-w35-report.md>) | **M1-W35 项目负责人 12 项台账闭环 + v0.1.5 发布**（dist 门禁根因/QQ 两层能力定性/毒 op 模式，池清零） |
| [ota-mobile-manifest.md](<ota-mobile-manifest.md>) | **0.8.20 移动端 OTA 清单规范（M1）**：`/ota/mobile/manifest.json`+64B raw Ed25519 `.sig` schema、脚本 build/verify-artifacts/verify-online、core 验签 FFI（Android UniFFI/Harmony NAPI）、发布硬序 |
| [chd-selfservice.md](<chd-selfservice.md>) | **Windows 测试机 自助预检与 RDP 自动拉起（2026-12-20）**：统一预检入口、RDP 会话自动拉起、360 只告警基线、主 data 基线核对、无连接单测（18/18 PASS） |

## 核心结论速览

- **选型**：Rust 邮件核心（`jmail-api` 门面，JMAP 预留 feature gate）+ Windows Tauri2（单文件绿色 exe，评分 4.35 胜出）+ Android Compose+UniFFI + 鸿蒙 ArkTS+NAPI；否决 KMP/C++/Go。
- **差异化**（踩着 Foxmail 的证据打）：单文件便携、FTS5 毫秒级本地搜索、三端同核心、永不广告；Foxmail 为 32 位/三套 UI 栈/双 OpenSSL/181MB 全量更新/无移动端。
- **数据安全**：本地分级加密（ADR D-04a：SQLCipher + blobs 逐文件 AEAD，默认开）。
- **发布机制**：需求池双轨（机器池唯一权威、只经 pool-add.ps1 写入）+ 每日巡检 + 满 5 条自动触发「升版本→README→构建→发布→通知→回写」。
- **合规**：软著/ICP/App 备案/EV 代码签名/PIPL 隐私清单全链闭环（01 §5、02 §7.3、04 §9、08 合规门禁、09 ②）。

## 里程碑

M0 3 周（预研/Rust 核心骨架）→ M1 12 周（Windows MVP，中段启动备案）→ M1.5 官网上线 → M2 10 周（Android，后 6 周与 M3 并行）→ M3 10 周（鸿蒙）→ M4 8 周（公测+Pro）。总工期 ≈37~40 周，3~5 人。
