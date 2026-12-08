# Jmail（捷妹儿）项目规范（AGENTS.md）

> 本文件是 Jmail 项目的最高工程规范入口。**任何代理会话进入本项目（工作目录位于 Jmail/ 下，或处理本项目任何事务）必须第一时间读取并遵守本文件**，再开始任何操作。
> 版本：v0.1（2026-12-03 立项）· 维护人：lead · 变更须经 lead 确认并追加 §7 变更记录

## 1. 项目身份

- 产品：**Jmail**（中文名：**捷妹儿**）——多账户聚合、本地优先的邮件客户端；官网域名 **jmail.cn**（主站）+ **jmail.vip**（国际镜像/短链；含 www 共四域名已注册并 HTTPS 就绪，2026-12-03 实测）
- 平台路线：Windows 单文件绿色 exe → Android → 鸿蒙（HarmonyOS NEXT 优先，兼容 OpenHarmony）
- 对标：Foxmail（本机 REA 逆向证据见 docs/03）
- 当前阶段：**M1（W1~W39 完成；v0.3.0 正式版（系统托盘上线，SHA256 62132884…88AAB）已全渠道发布，公测反馈闭环运行中）**（里程碑与 Go/No-Go 门禁见 docs/01 §2.2）

## 2. 文档索引（docs/，全部规范的事实来源）

| 文件 | 内容 |
|---|---|
| DESIGN.md（项目根） | **三端视觉语言规范**（Stitch DESIGN.md 九节格式；数值权威 = `design/tokens.json`，UI 任务必读） |
| docs/brief.md | 需求 Brief（统一输入） |
| docs/01-产品方案.md | 定位/差异化/四期路线图/商业化/风险 |
| docs/02-技术架构.md | **选型唯一权威 D-01～D-24 + ADR 表（§9.2）** |
| docs/03-foxmail-rea-analysis.md | Foxmail 7.2.25 逆向分析（[O]/[I]/[U] 证据标注体系） |
| docs/04-windows.md | Windows 单文件绿色版落地 |
| docs/05-android.md | Android 落地（minSdk 29，cn/global 双 flavor） |
| docs/06-harmonyos.md | 鸿蒙落地（API 12，NAPI so，Push Kit opt-in） |
| docs/07-protocol-security.md | 协议与安全（增量同步/OAuth/TLS/SQLCipher D-04a） |
| docs/08-engineering-release.md | 工程与发布（monorepo/CI/需求池流水线/发布七步） |
| docs/09-website-ops.md | jmail.cn 官网/备案/下载/更新 API/服务端落点 |
| docs/README.md | 总索引与核心结论速览 |
| docs/REVIEW.md | 终审报告（31 处修复 + R1~R11 处置，评级可发布） |
| docs/需求变更记录池.md | 需求池·人读池（机器池在 reqpool/，机密） |
| docs/m0-1-pipeline-report.md | M0-1 需求池流水线搭建与演练报告 |
| docs/m0-tech-proof.md | M0-2 四项技术验证报告（全 ✅，exe 8.8MB） |
| docs/m0-3-ci-report.md | M0-3 CI 流水线与发布脚本报告 |
| docs/m04-mobile-skeleton-report.md | Android/鸿蒙工程骨架报告（HAP 真构建过） |
| docs/m1-core-report.md | M1-W1 core 实现报告（105/105 测试绿） |
| docs/m1-w1-review.md | M1-W1 终审（GLM-5.4，可继续附条件） |
| docs/m1-w2-ui-report.md | M1-W2 Windows UI 报告（W2 交付后） |
| docs/updater-research.md | 同仓三项目（EasyRDP/EasySSH/XDownload）升级机制调研，D-08 自更新落地参考 |
| docs/m05-website-report.md | M5 官网 website/ 静态站建设报告（12 文件，7 页 HTML + latest.json 契约，file:// 直开可用） |
| docs/m1-w3-fix-report.md | M1-W3 红线修正与接口补齐（DPAPI 归位/blobs zstd/v0.1l~n，122/122 绿） |
| docs/m1-w5-fix-report.md | M1-W5 测试反馈修复 |
| docs/m1-w6-fix-report.md | M1-W6 缺陷修复 |
| docs/m1-w7-fix-report.md | M1-W7 真实库实证修复（R-015/016 五层防线等） |
| docs/m1-w8-fix-report.md | M1-W8 测试反馈修复（链接确认框默认焦点/HTML 默认纯文本） |
| docs/m1-w9-report.md | M1-W9 复测反馈修复 + LOGO Z12 双形态四处应用 + W10 三返工闭环（189 绿，exe 16.89MB） |
| docs/m1-w10-report.md | M1-W10 修正与实证修复（图标源/附件完整分页/CSS 泄漏与链接接管/vacuum.ps1，193 绿） |
| docs/m1-w11-report.md | M1-W11 界面五任务（附件批选/列表多选/左栏改造/布局三模式/列表本体分页，194 绿） |
| docs/m1-w12-updater-web-report.md | M1-W12 在线升级 website 侧交付（latest.json 契约/DEPLOY-UPDATE 部署四步/下载页升级区块） |
| docs/m1-w13-mobile-icons-report.md | M1-W13 移动端图标工程化（Android 五密度/鸿蒙双图标/官网 favicon 族共 16 文件真实 LOGO1 资产） |
| docs/m1-w13-report.md | M1-W12/W13 修复合集 12 项（手风琴回归/右键菜单/文件夹体系 v3/阅读窗头部/设置中心 Tab/升级三件套/中文化/splash）；**v1.1 补记** R-033（底部预览列表空白实证诊断）/R-034（顶栏版本号徽章） |
| docs/m1-w14-mobile-build-report.md | M1-W14 移动端双平台真实构建验证（APK cn/global 双 flavor 28.1MB + HAP；真机安装冒烟零 crash） |
| docs/m1-w14b-android-jni-report.md | M1-W14b Android UniFFI so 构建预热（MainActivity 接线 + jniLibs 落位，core crates 零改动只读编译） |
| docs/m1-w14-report.md | M1-W14 复测 10 项修复 + Foxmail 对标 + m1w19 双缺陷 + R-057 列式表格（208 绿，exe 17.51MB） |
| docs/m1-w15-report.md | M1-W15 末波收尾（sync_op STORE 回放/便携主密码三选一/outbox 独立页/jmail-img:// 图片代理/splash ≤3s） |
| docs/m1-w16-recovery-report.md | M1-W16 core/Cargo.toml 损毁恢复工程（lock 真值 + 编译器裁判迭代，连带 BOM 修复，v0.1.1 终版出包） |
| docs/m1-w18-updater-deploy-report.md | M1-W18 在线升级部署推进（latest.json v0.1.1 实值 + push/test 双脚本实跑验证，部署就绪态） |
| docs/m1-w19-vip-report.md | M1-W19 VIP 会员体系 + 官网重构多波次（jmail.vip 独立站+PHP API+nginx 分流已上线；双语双皮肤） |
| docs/m1-w20-screenshot-report.md | M1-W20 官网大图重制（隔离实例+虚构数据直灌，隐私红线，已部署上线） |
| docs/m1-w21-core-report.md | M1-W21 core 域修复（R-061/062/063/066/068/069 六项，220 测试绿） |
| docs/m1-w22-selftest-report.md | M1-W22 Windows CLI 自动化自测（v0.1.2 发布门禁，v4 全 PASS） |
| docs/m1-w23-fix-report.md | M1-W23 自测 FAIL 修复（R-075：P0×3+P1×3+附带×3+demo 补造；splash 二轮深挖真根因） |
| docs/m1-w24-report.md | M1-W24 W16 复测八任务修复（R-077~084 全交付，224 绿，v0.1.2 终版 D9D14E68） |
| docs/adr-draft-v0.1o.md | ADR v0.1o 草案：create_folder 离线容错（本地先行+sync_op 回放，W23 提出，已并入 02 §9.2） |
| docs/adr-v0.2c.md | **ADR v0.2c（已采纳）：服务器层级能力差异下的文件夹映射策略**（QQ 深度上限 2 层实证；C 基线采纳、B/A 否决；已入 02 §9.2） |
| docs/pool-governance-report.md | **池状态治理报告**（2026-12-06：待开发 52→2，50 条核对回写，失真根因与防复发建议） |
| docs/manual-intervention-checklist.md | **YG 手工介入清单（法务/测试）** |
| docs/m1-w35-report.md | **M1-W35 LB 实测 12 项台账闭环 + v0.1.5 发布**（dist 门禁/QQ 两层能力定性/毒 op 模式，池清零） |
| docs/m1-w36-report.md | **M1-W36 公测收口**：反馈链 P0 闭环（API+后台+白名单门禁）/mock 回归补全（315 绿）/绑定零漂移/ADR v0.2c 草案 |
| docs/m1-w37-report.md | **M1-W37 官网全站梳理改版**：参照三站骨架（JSON-LD/徽章/changelog/定价页）/8 项文案失实修正/品牌红线全程遵守（2a10f3d） |
| docs/m1-w38-report.md | **M1-W38 动画大图 v0.1.5 重制 + 8 缺失页面 + hotfix**（原生分辨率直出/脱敏自检表/暗色撞色 CDP 实证澄清） |

## 3. 硬规则（红线，违反即停止合并/回滚）

1. **选型权威**：docs/02 的 D-01～D-24 不得推翻；实现与文档冲突 → 停手，走 ADR 流程（02 §9.2 登记后改代码或改文档），**禁止静默偏离**。已有 ADR **v0.1a～v0.2b**（全表见 02 §9.2）：v0.1a 分级加密（D-04a）· v0.1b 华为 Login Kit（D-22 扩充）· v0.1c 鸿蒙开发基线 API 26 · v0.1d/v0.1f FTS 列名与六列形状 · v0.1g 预分词定格 · v0.1h rustls 锁 ring · v0.1i secrets.enc v1 · v0.1j 协议栈自建 · v0.1k 证书源 webpki-roots only · v0.1l DPAPI 归位 jmail-platform（D-02 红线闭环）· v0.1m blobs zstd（D-04 收口）· v0.1n 门面接口面扩充 · v0.1r~v0.1t 迁移幂等版本化/存储边界/attachment 语义（W7）· v0.1u/v0.1v/v0.1w attachment part_path 定型/HTML 阅读三态/外链确认语义（W8）· v0.1x 构建体积策略 LTO=fat · v0.1y 外链双层接管 · v0.1z total_size 口径 · v0.2a 品牌双形态分工 · **v0.2b 离线容错操作模式（本地先行+sync_op 回放，文件夹新建首个落地，rename/delete/move W24+ 推广）** · **v0.2c 服务器层级能力差异映射策略（QQ 深度上限 2 层实证；C 基线=本地先行+有界退避+原文上浮已达成，B 挂载/A 平铺否决；docs/adr-v0.2c.md）**。
2. **架构红线**：三端 UI 层禁止直连 IMAP/SMTP/SQL，只能经 `core/bindings` 产物或 `jmail-api` 门面；依赖单向（UI → core），禁止反向 import；website 只消费 CI 产物。
3. **需求池双轨**：机器池 `reqpool/requirements-pool.json` 是巡检/发布**唯一权威数据源**，写入**只能经 `scripts/pool-add.ps1`**（禁手工/内联改 JSON）；`reqpool/` 为机密目录：**禁止外泄、禁止入库**（已在 .gitignore）；无来源不登记（来源分型 S1 官网反馈 / S2 复审定时任务 / S3 用户会话 / S4 巡检审计，见 docs/08 §6.2）。待处理口径：status ∈ {待开发, 已开发未发布} 参与计数；`记录` 仅入池不触发。
4. **发布敏感**：待处理 ≥ N=5 由每日巡检自动触发发布周期（docs/08 §7.3 七步，第 4 步合规自检失败即停）；需求不清 / 里程碑 Go/No-Go 门禁期**不发布**，汇报等用户确认；hotfix 阈值豁免需用户确认。
5. **版本号唯一来源**：`windows/src-tauri/tauri.conf.json`，与 `core/Cargo.toml`、Android `build.gradle`、鸿蒙 `AppScope/app.json5` 四处一致性校验（`scripts/verify-version-sync.ps1`），不一致先同步再构建。
6. **占位符纪律**：任何密钥/账户/服务器地址一律占位符（CLIENT_ID、SMTP_HOST、<备案号> 等），禁止提交真实凭据。
7. **PS 5.1 兼容**：含中文 .ps1 必须 UTF-8 **带 BOM**；`$PSScriptRoot` 不用于参数默认值（脚本体内解析）；`ConvertTo-Json` 显式 `-Depth 10`；日期自行拼 ISO8601（docs/08 §8）。
8. **品牌双皮肤统一（LB 2026-12-08 明令永久强制）**：任何出现「LOGO 图标 + Jmail 字符」的场景必须按 DESIGN.md §4「品牌区」执行——浅色：`logo-light.png` + 「J」`#ef5350` +「mail」正文色；暗色：`logo-dark.png` + 「J」`#ffffff` +「mail」`#ef5350`；「Jmail」必须拆 `bw-j`/`bw-mail` 双 span 且 i18n 变更不得破坏拆分。定义详见 DESIGN.md §4 品牌区 + 学习库 alwaysFollow 锚定（.trail/learnings）。

## 4. 会话接入与技能要求

- 进入项目：先读本文件 → docs/README.md → 按任务读对应专项文档；多步任务先 todo_write 列计划。
- **涉及 UI / 界面 / 页面生成 → 先加载技能 `design-md`，并遵守项目根 `DESIGN.md`（数值一律引用 `design/tokens.json`，禁止新色值绕过 tokens）**。
- 涉及二进制/安装包逆向分析 → 先加载技能 `reverse-engineer-anything`（用 REA，证据须区分观察/推断/未知）。
- 涉及需求登记 / 版本发布 / 每日巡检 → 先加载技能 `req-pool-release-pipeline`。
- 代码改动完成后 → `simplify-review` 评审；交付前 → `verify-change` 端到端验证。
- **模型路由（GLM V2 额度规则）**：方案取舍/跨模块设计/提交前审查 → GLM-5.4 子代理；调查/实现/测试 worker → glm-5.3-flash（provider `zai-coding-cn`）；重型任务避开工作日 14:00-18:00 高峰。
- 子代理派发时在 brief 中写明"先读 Jmail/AGENTS.md"。

## 5. 目录结构（权威定义见 docs/08 §2）

```
Jmail/
├─ core/           # Rust 共享核心（唯一数据真源）
│  ├─ crates/      # jmail-model / api / store / sync / protocol / mail / search / rules / crypto / platform
│  ├─ bindings/    # UniFFI 生成物（提交仓库，CI 校验同步）
│  └─ tests/       # 集成测试 + fixtures/maildir（EML 样本库）+ docker-compose（Dovecot/Postfix）
├─ windows/        # Tauri2 壳（src-tauri/ 版本号唯一来源；src/ TS+React+Vite）
├─ android/        # Kotlin+Compose（cn / global 双 flavor）
├─ harmony/        # ArkTS+Stage（hms/ 动态隔离）
├─ website/        # jmail.cn（update/latest.json 由 CI 生成+签名）
├─ design/         # tokens.json 三端视觉单一来源（DESIGN.md 是其语言化规范）
├─ reqpool/        # 需求池【机密：禁外泄、禁入库】
├─ scripts/        # 全部 PowerShell 脚本（UTF-8 BOM）
├─ docs/           # 本项目全部规范文档
└─ .github/workflows/  # ci-core / ci-windows / ci-android / ci-harmony / release
```

## 6. 当前状态与下一步

- [x] 立项文档 v1.0（12 份，REVIEW 评级可发布）
- [x] 项目骨架建树 + 规范载入机制（2026-12-03）
- [x] M0-1：需求池流水线三脚本 + 每日 09:30 巡检定时任务（schedule-ebc33b62）+ 完整生命周期实测（登记/计数/正向触发/降级/清理）——**无待验收遗留**
- [x] M0-2：四项技术验证全 ✅（SQLCipher+FTS5 8/8 / Tauri2 exe 8.8MB / UniFFI Kotlin 入库 / ohos 真链 .so）
- [x] M0-3：CI 五条流水线 + 六个发布脚本 + 双解析器冒烟全绿
- [x] M0 收口：ADR v0.1c~v0.1e 登记，02/05/06 同步（R-002 已关闭）
- [x] Android/鸿蒙工程骨架（gradle 自举 + hvigor assembleHap 真构建过）
- [x] M1-W1：core 真实实现（12 表迁移/预分词 FTS/自建 IMAP+SMTP/同步引擎/DPAPI 凭据/secrets.enc v1），105/105 测试绿，ohos 全栈交叉编译配方打通；ADR v0.1f~v0.1i 登记完毕
- [x] 域名与官网空间就绪（jmail.cn/.vip 四域名 HTTPS 全通，R-003 入池）；官网真实页面建设中（m05-website）→ 部署待 YG 提供 FTP/面板方式；ICP 备案状态待 YG 确认
- [x] M1-W2：Windows UI 三栏真实化 + 账户向导 + 撰写发送 + 净化渲染（tauri build ✅ 22.98MB，tsc 零错误，报告 docs/m1-w2-ui-report.md）
- [x] M1-W3：DPAPI 归位 jmail-platform（D-02 红线闭环 v0.1l）+ blobs zstd（v0.1m）+ W2 十项接口缺口全落地（v0.1n）+ 壳侧桥接正规化 + 绑定再生成（jmail_api.kt 3073 行）；cargo test 122/122 全绿（docs/m1-w3-fix-report.md）
- [x] 终版构建：**Jmail.exe v0.1.0 · 24.34MB（≤25MB 门禁内）· SHA256 `76CFDBDA982E6B713E6BAD5217CC92F2A7E9A747A42B40E3F3804D070C7B0C58`**，含 W1~W3 全部修正与 22 个门面用例；未签名（EV 证书待手工清单 B5）；产物 `windows/src-tauri/target/release/Jmail.exe`——**当前状态：等 YG 手工测试确认（D 组冒烟）**
- [x] LOGO：F 形态（透明红渐变 J）定稿并四处应用；**设计线已移交专项会话**（接续入口：`design/logo/HANDOFF.md`，含挂起的第十二轮三腿 M 任务与十五轮全史）；本会话不再处理 LOGO 事务
- [x] **M1-W9~W16 波次全部完成**（各波报告见 §2 索引）：LOGO Z12 双形态应用 + 复测反馈修复（W9）→ 图标源/附件完整分页/CSS 泄漏实证修复/vacuum（W10）→ 界面五任务·列表分页·布局三模式（W11）→ 在线升级 website 侧（W12）→ 右键菜单/文件夹体系/设置中心 Tab/升级三件套/中文化 + 移动端图标工程化 16 文件（W13）→ **Android+鸿蒙双平台真实构建通（APK 28.1MB×2 / HAP）+ 真机安装冒烟零 crash**（W14）→ sync_op STORE 回放/便携主密码三选一/outbox 独立页/jmail-img:// 图片代理/splash ≤3s（W15）→ core/Cargo.toml 损毁恢复工程 + **v0.1.1 发布归档（releases/v0.1.1/）**（W16）；W3 时期列出的 W4 清单遗留项至此全部落地
- [x] **M1-W13 报告 v1.1 补记**（R-033 底部预览列表空白实证诊断 / R-034 顶栏版本号徽章）+ **M1-W14b Android UniFFI so 构建预热**完成（MainActivity 接线 + jniLibs 落位）；R-20261204-035 docs 索引同步与人读池全量补录（机器池 72 条六态分节对齐）收尾；m1-w14-report.md 尚未落盘，待产出后下一轮入索引
- [x] **M1-W14~W24 各波完成**（报告已入 §2 索引）：复测 10 项+列式表格（W14）→ 升级部署推进（W18）→ VIP 独立站+官网重构（W19）→ 官网大图重制（W20）→ core 六项修复（W21）→ 自动化自测发布门禁 v4 全 PASS（W22）→ 自测 FAIL 修复（W23）→ 复测八任务（W24）→ **v0.1.2 发布归档（releases/v0.1.2/，D9D14E68）**
- [x] **池状态全面治理**（R-20261204-035 续·YG 质询触发）：52 条待开发逐条对照波次报告/releases 归档核对实际交付，**50 条批量回写**（完成发布 v0.1.1×40 / v0.1.2×6 / web×2；已开发未发布×2：R-008 vacuum 待正库窗口、R-080 P:\ 旧版待 YG 终验）；真 backlog 52→**2**（R-031 verify 脚本 [workspace.package] 适配未完成——脚本 L32 仍读 [package] 段实证保留；R-052 Pro roadmap）；治理后待处理计数 52→4（报告 docs/pool-governance-report.md，机器池备份 reqpool/backup/）
- [x] **M1-W25~W34 各波完成**（报告见 §2 索引：m1-w25~w34 系列五份汇总报告）：core 六域修复（W25）→ 接线收口（W26）→ 自测门禁 v4（W22/W27）→ PGP 端到端/规则引擎/设备绑定/定时发送/自定义主题/智能通知/追踪像素/生物识别预留（W26/W28）→ W28 MIME/双夹自测（W28）→ 复测修复（W29，v0.1.3）→ W30 20 项台账（R-058~098，v0.1.4·7A439867 双部署）→ W31/W32 复测台账（R-099~101）→ W34 代理全量（R-102，m1w34-proxy，GLM-5.3-Flash）→ W35 接续（见下行）
- [x] **M1-W35：LB 实测 12 项台账闭环（R-20261204-103）+ v0.1.5 发布三处部署**（报告 docs/m1-w35-report.md）：m1w35-fix 归档打断接续 → GLM-5.4 走查定级 → **出包链路缺陷根因修复（beforeBuildCommand 空=前端从不进包，⑧⑨⑩⑫「已修但看不到」的共同根因）** → dist 断言门禁固化（tsc→vite build→IndexOf 七项→tauri build）→ 五修复线+三追加线+F9 收口（12 线并行/串行，热点文件单写者）→ 复测→修复→重打→终版 **v0.1.5 · 20.30MB · SHA256 3B961885…07075**（target/releases/jmail-demo/P:\ 四处一致 + jmail.cn latest.json 0.1.5 实值）→ **QQ IMAP 两层能力天花板定性**（R-20261207-104 入池，ADR v0.2c 候选）→ 回放器毒 op 饿死模式修复（tried 集+前缀门+原文上浮）→ core 306/0/1 → **池 130 条待处理清零**（101/102/103 完成发布回写）
- [x] **M1-W36：公测收口四线完成**（报告 docs/m1-w36-report.md）：**反馈链 P0 闭环**（feedback.html 有表单无 api 的公测缺口——移植同机 EasyRDP 机制全链部署，端到端 4 用例 PASS，admin geo 白名单 404 隐身，keys.php 服务器生成零入库，commit 72d66a8）；mock 回归补全（SEARCH HEADER/COPYUID 三形态/stale 注入，core **315/0/1**，commit 364ab50）；Android 绑定零漂移复核 ✅；ADR v0.2c 草案落盘（C 基线+B 挂载候选，docs/adr-v0.2c.md，两决策点待 LB）。公测发布记录 R-20261207-106 已入池（131 条）。
- [x] **M1-W37：官网全站梳理改版 + LB 首批实测反馈处置**（报告 docs/m1-w37-report.md，commit 2a10f3d 双仓）：P0 直修三项（toast 居中/升级文案三处纠错/品牌撞色 7 页页头对齐+og 品牌分享卡+tab 色不可改结论）；全站 12 文件 +1410/−488（JSON-LD@graph/版本徽章/五版 changelog/Pro 真定价页/占位全灭/i18n 三语 357 键/缓存戳/sitemap）；**8 项文案失实修正**；线上 15 URL 全 200 + lead 抽验全绿；品牌红线 §3-8 全程遵守。挂账 R-20261208-107（波次报告哈希 vs 归档不一致核对）。
- [x] **M1-W38：动画大图 v0.1.5 重制 + 8 缺失页面**（w38-shot/w38-pages 双线）：动画大图浅/暗双态按 hotfix 界面重截——**原生分辨率直出策略**（1x=1161×778 纯原生、2x=2149×1440 屏内最大原生截+Lanczos 放大 2322 档，超屏 PrintWindow 截不全实证沿用回退路径）+ **2 帧动画 webp 70-88KB 全达标**（LB 几十 KB 口径）+ 脱敏自检表 8 帧全过（demo 数据/未读徽章入图/虚构标注）+ commit 8ed9acd 双仓线上 200；8 缺失页面见 W38-pages 行（89416db）；**暗色撞色「疑反」CDP 实证澄清**：J=rgb(255,255,255)/mail=rgb(239,83,80) 与红线 8 完全一致（观察误读=红色 LogoMark 图形与文字 J 视觉混淆），无需 hotfix。
- [x] **M1-W39：v0.2.0 正式版（Stable·公测转正）全渠道发布**（LB 授权全量推进+DSH 拍板）：前置四项（公测反馈零积压/ADR v0.2c 正式采纳入 02 §9.2/R-107 哈希口径回写注记/反馈采集定时任务 schedule-df6aea8d 每日 09:15）→ Windows CLI 内测 **PASS**（T1 启动/T2 浅色三栏底色/T3 未读徽章/T4 点开减一+阅读打开/T5 版本徽章/T6 暗色撞色/T8 错误浮出链路/T9 橙态按代码路径+https-only 设计判定/T10 设置入口；分支 A 产物 SHA+分支 C UIA+CDP）→ 版本 bump **v0.2.0** 四处+README 新建 → 单点构建（dist 断言+tauri 599s）→ 归档 releases/v0.2.0 → 全渠道：jmail.cn（downloads 0.2.0 包+latest.json 0.2.0+全站版本串 ~70 处语义分类替换 w39-webver）/GitHub Stable Release（digest 核验一致）/Gitee Stable Release/双仓 tag v0.2.0+main 同步。池 134 条（R-109 发布记录）。
- [x] **M1-W39 续：v0.3.0 托盘版 + v0.4.0 三增强连发全渠道**（R-110/R-111）：**v0.3.0 系统托盘上线**（LOGO1 正源托盘图标/右键七项菜单/左键 toggle/✕=隐藏到托盘 Foxmail 模式公示，SHA256 62132884…88AAB 20.45MB）→ **v0.4.0 三增强**（托盘菜单 i18n 三语跟随软件语言/托盘失败气泡通知含原文摘要·壳侧 isVisible 真值修正 WebView2 假 visible 坑/**exe 构建脱敏双保险**——remap 双规则+产物层等长替换+复扫自校验零本机路径；19.52MB openssl 重编净收益，SHA256 ebaf04aa…9d15e）→ 四渠道部署一致（releases/v0.4.0/jmail-demo/P:\ + jmail.cn downloads/latest/全站版本串 34defde）→ GitHub/Gitee Stable Release 附件全齐。反馈采集定时任务运行中（首跑 12-09 09:15）。
- [ ] M1-W42（候选）：公测反馈处置（定时任务自动）；托盘菜单文案 i18n 键全量接入（Rust 层三语表→前端 i18n 键统一）；托盘失败气泡三语；官网内容巡检（新 8 页校对）；ADR v0.2c C 方案建夹前置提示
- [ ] 法务并行（关键路径）：~~域名注册~~✅ → ICP 备案（待 YG 确认服务器归属与备案状态）→ 软著 → Gmail/Microsoft OAuth 审核 → 商店账号 → EV 证书（见 docs/manual-intervention-checklist.md）

## 7. 变更记录

| 日期 | 版本 | 变更 | 操作者 |
|---|---|---|---|
| 2026-12-03 | v0.1 | 立项：项目建树、规范载入、12 份文档迁入 docs/ | lead |
| 2026-12-03 | v0.2 | M0 全部收官（流水线/四项验证/CI/移动端骨架）+ M1-W1 core 落地 + ADR v0.1c~v0.1k + 索引与状态刷新 | lead |
| 2026-12-03 | v0.3 | 域名就绪（jmail.cn/.vip ×4 HTTPS 通，R-003 入池）+ 09 域名现状回写 + 官网真实页面开工（m05-website） | lead |
| 2026-12-03 | v0.4 | M1-W2 UI 交付（exe 22.98MB）+ M1-W3 红线修正与接口补齐（122/122 绿）+ ADR v0.1l~v0.1n + §1.1 依赖底座行 v0.1j 口径修正 + 终版构建启动 | lead |
| 2026-12-03 | v0.5 | 终版构建完成：Jmail.exe 24.34MB 全修正版（SHA256 76CFDBDA…）。**自动化推进终点：等 YG 手工测试**。M1 后续波次（W4+）按 m1-w3-fix-report §7 待测试反馈后继续 | lead |
| 2026-12-03 | v0.6 | 新增项目根 `DESIGN.md`（三端视觉语言规范，锚定 tokens.json v0.1.0 与 M1-W2 现有实现，零选型变更）；AGENTS.md §2/§4/§5 挂钩 design-md 技能与规范入口 | lead |
| 2026-12-04 | v0.7 | **LOGO 设计线移交专项会话**（接续入口 design/logo/HANDOFF.md）；本会话此后只保留 Jmail 软件端沟通（W8 修复包复测/后续开发） | lead |
| 2026-12-05 | v0.8 | **M1-W9~W16 八波全部完成**：复测修复与 LOGO Z12 双形态应用（W9）· 图标源/附件分页/CSS 实证修复/vacuum（W10）· 界面五任务与列表分页（W11）· 在线升级 website 侧（W12）· 右键菜单/文件夹体系/设置中心/升级三件套/中文化（W13）· Android+鸿蒙双平台真实构建通与真机安装冒烟零 crash（W14）· sync_op 回放/便携主密码/outbox 页/jmail-img:///splash ≤3s（W15）· core/Cargo.toml 损毁恢复工程（W16）+ **v0.1.1 发布归档（releases/v0.1.1/，完成发布 14 条回写）** | lead（m1w17-docs-sync 执行） |
| 2026-12-05 | v0.9 | **docs 索引同步完成**：§2 补 16 份缺失报告行（W3/W5~W16 全波次 + 官网 + 升级调研），docs/README.md 新增「波次与专项报告」索引小节；人读池↔机器池双轨一致性抽查通过（完成发布 14 条全部 releaseVersion=v0.1.1，人读登记簿 3 条状态吻合；人读池条目登记滞后，本专项按约束只读未补录） | lead（m1w17-docs-sync 执行） |
| 2026-12-05 | v1.0 | R-20261204-035 收尾：m1-w13-report **v1.1 补记**与 **m1-w14b-android-jni-report** 入 §2/§6/README 索引（m1-w14-report.md 尚未落盘，待产出后补）；**人读池全量补录**（只读机器池 72 条核对后分六节写入：完成发布 14 v0.1.1 / 已开发未发布 2 / 待开发 47 / 暂缓 1 / 记录 3 / 已关闭 5，机器池零改动） | lead（m1w17-docs-sync 执行） |
| 2026-12-06 | v1.1 | **池状态全面治理**（YG 质询触发）：50 条待开发逐条核对实际交付后回写（完成发布 v0.1.1×40 / v0.1.2×6 / web×2 + 已开发未发布×2，statusHistory 留痕，机器池先备份 reqpool/backup/），真 backlog 52→2（R-031 脚本适配实证未完成保留 / R-052 Pro roadmap）；**人读池 §6 重写为治理后六节 109 条**（v1.2）；新增 docs/pool-governance-report.md（前后对比/lead 预核对差异裁决/失真根因/防复发：发布第 7 步全量回扫+波次报告强制池回写清单）；§2 补 W14/W18~W24 八份报告 + ADR v0.1o 草案 + 治理报告索引 | lead（m1w17-docs-sync 执行） |
| 2026-12-07 | v1.2 | **M1-W35 完成 + v0.1.5 发布三处部署**（归档会话接续·12 线并行/串行）：LB 12 项台账（R-103）全闭环（9 项实测 PASS+①投影深修+⑪QQ 两层能力裁决+⑫错误浮出+②OS 定位裁决）；**出包链路根因修复**（beforeBuildCommand 空→前端从不进包）+ dist 断言门禁固化；R-101/102/103 完成发布回写 + R-104/105 记录入池（池 130 条待处理清零）；R-031 [workspace.package] 适配补遗完成（三用例锁定）；终版 SHA256 3B961885…07075（target/releases/jmail-demo/P:\ + jmail.cn 四处一致）；§1/§2/§6 同步，新增 docs/m1-w35-report.md | lead |
| 2026-12-07 | v1.3 | **v0.1.5 全渠道公测发布**（LB 指令，R-20261207-106 入池）：GitHub EasySSHCN/Jmail + Gitee easyssh/Jmail 建仓首推（720 文件 10.1MB，脱敏门禁过——reqpool/真实库快照 db/perl 树/DEPLOY-UPDATE 排除；.gitignore 补 releases/ 等五条）+ 双平台 Release v0.1.5 公测版（exe+SHA256SUMS 附件，GitHub digest 自动核验一致）+ 官网 download.html v0.1.5 卡片（自营直链 downloads/Jmail-0.1.5.exe + 双仓备选）+ site.js 真实下载逻辑；APK/HAP 保持公测筹备占位；线上终验三渠道全绿 | lead |
| 2026-12-07 | v1.4 | **M1-W36 公测收口四线完成**：反馈链 P0 闭环（表单无 api 的公测缺口——移植 EasyRDP 机制，API 五件+admin.html+数据目录+geo 白名单+DDNS cron，端到端 4 用例 PASS，keys.php 服务器生成零入库）；mock 回归补全（SEARCH HEADER/COPYUID 三形态/stale 注入，core 315/0/1）；Android 绑定零漂移复核；ADR v0.2c 草案（C 基线+B 挂载候选，两决策点待 LB）；新增 docs/m1-w36-report.md + docs/adr-v0.2c.md 入 §2 索引；§6 更新 | lead |
| 2026-12-08 | v1.5 | **LB 公测首批实测反馈处置**（download 页 toast 居中/自动检查文案纠错三处（默认 24h+可自定义+「设置→常用」）/官网全站梳理改版启动）+ **品牌双皮肤统一方案升格永久强制**（红线 8 新增：LOGO 切图+Jmail 字符撞色双皮肤搭配，DESIGN.md §4 品牌区固化，学习库 alwaysFollow 锚定；官网 7 页页头已对齐 commit 557c80b） | lead |
| 2026-12-08 | v1.6 | **M1-W37 官网全站梳理改版完成**（LB 指令，w37-revamp 执行，commit 2a10f3d 双仓，线上 15 URL 全 200）：参照 EasySSH/EasyRDP/XDownload 骨架——JSON-LD@graph 三实体/OG+twitter 全套/hero 版本徽章/v0.1.1~v0.1.5 五版 changelog 逐版 SHA 公示/Pro 真定价页（¥0/¥60/¥12/¥198，孤儿页复活）/四列页脚+三站互链/缓存戳/sitemap robots 更新/i18n 三语 357 键零缺失；**8 项文案失实修正**（构建中徽章/verval 覆盖 bug/截图注记版本/占位 changelog/假链接/设置→关于/SHA 假文件名等）；新增 docs/m1-w37-report.md 入 §2；挂账 R-20261208-107（波次报告哈希 vs 归档不一致） | lead |
| 2026-12-08 | v1.7 | **v0.1.5 hotfix 替换发布**（LB 公测实测浅色皮肤邮件列表暗黑块截图实锤，R-20261208-108）：tokens.ts --c-bg-deep 恒注 dark.bg 改按主题注入（CDP 实证浅色 rgb(245,247,250)）；全链替换——四处部署+downloads 包体+latest.json+download/announcement/changelog 哈希公示+双平台 Release 删旧重建（新 SHA256 6f5b8d2e…59d05，GitHub digest 自动核验一致）+ commit 84269ef；W37 改版 h1.5/v1.6 与官网全站 h1.6 changelog 行的 v0.1.5 SHA 公示已随替换更新 | lead |
| 2026-12-08 | v1.8 | **M1-W38 动画大图重制 + 8 缺失页面上线**（w38-shot/w38-pages 双线，commit 8ed9acd/89416db 双仓）：动画大图浅/暗按 hotfix 界面重截——**原生分辨率直出**（1x 1161×778 纯原生/2x 屏内最大原生截+Lanczos 2322 档）+ 2 帧动画 webp **70-88KB 全达标**（LB 几十 KB 口径，5 帧减 2 帧）+ 脱敏自检表 8 帧全过（未读徽章入图）+ v0.1.5 三个截图新坑配方沉淀（R-083 空态守卫/ui-config 重写/小窗虚拟化改 CDP 路线）；8 缺失页面上线（changelog/manual/migration/compare/contributing/agreement/coc/security，页脚互链闭环+i18n+247 键+sitemap 15 URL）；**暗色撞色「疑反」CDP 实证澄清**（与红线 8 完全一致，LogoMark 图形误读）；§2/§6 更新 | lead |
| 2026-12-08 | v1.9 | **v0.2.0 正式版（Stable·公测转正）全渠道发布**（LB 授权全量推进，goal-fae844e3）：前置四项（反馈零积压/ADR v0.2c 正式采纳入 02 §9.2/R-107 回写注记/反馈采集定时任务 schedule-df6aea8d）→ Windows CLI 内测 PASS（T1-T10，浅色底色/撞色/徽章/浮出链路/橙态按代码路径判定）→ bump v0.2.0 四处+README 新建（f9baa4d）→ 单点构建 → 全渠道发布（jmail.cn downloads+latest.json+全站版本串 ~70 处 w39-webver 45b5015/GitHub+Gitee Stable Release digest 核验一致/tag v0.2.0）；池 134 条（R-109 发布记录）；notify-email SMTP env 缺失按占位纪律跳过记录 | lead |
| 2026-12-08 | v2.0 | **官网动画大图按 v0.2.0 Stable 界面重截上线**（w38-shot 自主续做，commit e01b59d 双仓，线上 7 URL 200）：版本徽章 v0.2.0 入图（正式版一致性补齐）/体积 70-88KB 达标保持/缓存戳 v=20261209/配方沉淀 3 条（CDP 端口串扰随机端口+就绪自检/synthetic click 误触改坐标点击/首启默认结构写入） | lead（w38-shot 执行） |
| 2026-12-08 | v2.1 | **v0.3.0 正式版全渠道发布：系统托盘上线（对标 Foxmail）**（LB 指令截图参照，R-20261208-110）：w40-tray 实现托盘图标（LOGO1 正源缩放）+右键七项菜单+左键 toggle+✕ 关闭语义变更=隐藏到托盘+托盘退出真退出（收取菜单 emit 复用 F8 错误浮出链，净版自测绿 evidence-w40）→ bump v0.3.0 四处+README 真实菜单项修正（b60a2c7/925c7c0）→ 构建（tray-icon feature 首编 662s，20.45MB +152KB 精确吻合）→ 四渠道发布（jmail.cn downloads+latest.json+全站版本串 ~60 处 w39-webver ba336d7/GitHub+Gitee Stable Release 附件 digest 一致/双仓 tag v0.3.0+main 9dccf21）；池 135 条（R-110 托盘发布记录） | lead |
| 2026-12-08 | v2.2 | **v0.4.0 正式版全渠道发布：托盘三语+失败气泡通知+构建脱敏三合一**（R-20261208-111）：w41-tray 托盘菜单 i18n 三语（zh/繁/EN 跟随软件语言双路径实拍）+托盘失败气泡通知（tauri-plugin-notification+壳侧 isVisible 真值修正 WebView2 假 visible 坑——顺带解释 W25 智能通知托盘盲区）+w41-remap **exe 构建脱敏双保险**（remap 双规则+产物层等长替换 postbuild-desensitize+复扫自校验零本机路径——openssl C 产物 11 处死角唯产物层 patch 可解配方沉淀）→ bump v0.4.0 四处（19.52MB openssl 重编净收益，SHA256 ebaf04aa…9d15e）→ 四渠道发布（jmail.cn downloads 0.4.0 包线上 sha256sum 一致+latest.json 0.4.0+全站版本串 34defde/GitHub+Gitee Stable Release 附件全齐/双仓 main 同步）；W41 候选清单同步 §6 | lead |
