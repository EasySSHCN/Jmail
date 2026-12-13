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
| docs/06-harmonyos.md | 鸿蒙落地（开发基线 API 26（hvigor 6 + API 26 SDK）+ 最低兼容基线 API 12；NAPI so，Push Kit opt-in。引用 06 时两个数字必须写全） |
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
| docs/m1-w41b-admin-redesign-report.md | **M1-W41b admin.html 红皮品牌版重写与部署**（EasySSH 同构骨架/13 action 全接通/三视角评审 27 条修复 17/双皮肤截图/UI 40+API 19 全绿/fleet 密钥 SSH 四步部署） |
| docs/10-mobile-ui-adaptive.md | **移动端（Android/鸿蒙）UI 适应性设计方案**（四形态断点矩阵/组件映射总表 22 行/手势与撤销体系/弹层三级降级/离线态/U 系列验收 19 项；GLM-5.4 终审附条件可发布→条件全闭合 v1.1；tokens v0.2.0 升版计划挂 §1.3） |
| docs/m1-w42-updater-impl-report.md | **M1-W42 D-08 updater 六模块落地**（客户端自更新实装：minisign Ed25519 双钥验签+SHA256+Authenticode 宽序三重校验/rename-swap 分离重启/语义版本比较+min_version 强更线/47 测试全绿/生产密钥落 secrets-vault·47 项矩阵全 PASS；canonical 与 push-release.ps1 L88 逐字节一致；minisign 2.x SLH-DSA 陷阱与 CI 锁版 0.11 见 DEPLOY-UPDATE §7） |
| docs/m2w-v060-report.md | **M2-W3 移动端四语言 + 品牌区双态对齐（v0.6.0）**（Android/鸿蒙四语切换机制/157+63 键×4 资源/logo_plate 双态/长度适配/simplify-review 11+GLM-5.4 终审 3 闭环/双真机 17 项内测/exe 脱敏 Latin1 配方与 cargo hardlink 陷阱沉淀） |
| docs/m2w-v070-report.md | **M2-W4 需求池全量收口 + v0.7.0 发布**（池 166 条终态/15 条处置+8 历史/受控回写工具 PS 大小写坑/v070-audit 复审 6 P0 全返工/双真机内测/官网+Gitee 全绿+GitHub 网络阻断重试） |

## 3. 硬规则（红线，违反即停止合并/回滚）

1. **选型权威**：docs/02 的 D-01～D-24 不得推翻；实现与文档冲突 → 停手，走 ADR 流程（02 §9.2 登记后改代码或改文档），**禁止静默偏离**。已有 ADR **v0.1a～v0.2b**（全表见 02 §9.2）：v0.1a 分级加密（D-04a）· v0.1b 华为 Login Kit（D-22 扩充）· v0.1c 鸿蒙开发基线 API 26 · v0.1d/v0.1f FTS 列名与六列形状 · v0.1g 预分词定格 · v0.1h rustls 锁 ring · v0.1i secrets.enc v1 · v0.1j 协议栈自建 · v0.1k 证书源 webpki-roots only · v0.1l DPAPI 归位 jmail-platform（D-02 红线闭环）· v0.1m blobs zstd（D-04 收口）· v0.1n 门面接口面扩充 · v0.1r~v0.1t 迁移幂等版本化/存储边界/attachment 语义（W7）· v0.1u/v0.1v/v0.1w attachment part_path 定型/HTML 阅读三态/外链确认语义（W8）· v0.1x 构建体积策略 LTO=fat · v0.1y 外链双层接管 · v0.1z total_size 口径 · v0.2a 品牌双形态分工 · **v0.2b 离线容错操作模式（本地先行+sync_op 回放，文件夹新建首个落地，rename/delete/move W24+ 推广）** · **v0.2c 服务器层级能力差异映射策略（QQ 深度上限 2 层实证；C 基线=本地先行+有界退避+原文上浮已达成，B 挂载/A 平铺否决；docs/adr-v0.2c.md）**。
2. **架构红线**：三端 UI 层禁止直连 IMAP/SMTP/SQL，只能经 `core/bindings` 产物或 `jmail-api` 门面；依赖单向（UI → core），禁止反向 import；website 只消费 CI 产物。
3. **需求池双轨**：机器池 `reqpool/requirements-pool.json` 是巡检/发布**唯一权威数据源**，写入**只能经 `scripts/pool-add.ps1`**（禁手工/内联改 JSON）；`reqpool/` 为机密目录：**禁止外泄、禁止入库**（已在 .gitignore）；无来源不登记（来源分型 S1 官网反馈 / S2 复审定时任务 / S3 用户会话 / S4 巡检审计，见 docs/08 §6.2）。待处理口径：status ∈ {待开发, 已开发未发布} 参与计数；`记录` 仅入池不触发。
4. **发布敏感**：待处理 ≥ N=5 由每日巡检自动触发发布周期（docs/08 §7.3 七步，第 4 步合规自检失败即停）；需求不清 / 里程碑 Go/No-Go 门禁期**不发布**，汇报等用户确认；hotfix 阈值豁免需用户确认。
5. **版本号唯一来源**：`windows/src-tauri/tauri.conf.json`，与 `core/Cargo.toml`、Android `build.gradle`、鸿蒙 `AppScope/app.json5` 四处一致性校验（`scripts/verify-version-sync.ps1`），不一致先同步再构建。
6. **占位符纪律**：任何密钥/账户/服务器地址一律占位符（CLIENT_ID、SMTP_HOST、<备案号> 等），禁止提交真实凭据。
7. **PS 5.1 兼容**：含中文 .ps1 必须 UTF-8 **带 BOM**；`$PSScriptRoot` 不用于参数默认值（脚本体内解析）；`ConvertTo-Json` 显式 `-Depth 10`；日期自行拼 ISO8601（docs/08 §8）。
8. **品牌双皮肤统一（LB 2026-12-08 明令永久强制）**：任何出现「LOGO 图标 + Jmail 字符」的场景必须按 DESIGN.md §4「品牌区」执行——浅色：`logo-light.png` + 「J」`#ef5350` +「mail」正文色；暗色：`logo-dark.png` + 「J」`#ffffff` +「mail」`#ef5350`；「Jmail」必须拆 `bw-j`/`bw-mail` 双 span 且 i18n 变更不得破坏拆分。定义详见 DESIGN.md §4 品牌区 + 学习库 alwaysFollow 锚定（.trail/learnings）。
9. **证据脱敏：激活码/凭据一律打码（LEAD 2026-12-13 立，永久）**：任何要入库、入报告、入截图/dump/日志/JSON 的**完整激活码、口令、私钥、真实凭据**，一律打码为「**前 8 位 + `len=N`**」或换成 `MOCK-` 假码；真码只允许存在于**不入仓目录**（`jmail_vip_data/`、`%USERPROFILE%\.jmail-keys\`）。提交与发布前必须自检 0 命中：`git grep -I -nE 'JMAILVIP1\.[A-Za-z0-9_-]{60,}\.[A-Za-z0-9_-]{60,}' -- .`。**违反视同凭据泄露**，走 `VIP/docs/泄露处置与打码纪律-20261213.md` 的处置流程（吊销登记 → 打码 → 报 LEAD）。背景事故：Gitee 公开树 `VIP/evidence/**` 8 个文件含 3 张真实签名测试码（`65196ad`），私钥未泄露；离线验签下码**物理不可吊销**，故纪律是唯一防线。

## 4. 会话接入与技能要求

- **操作者称呼锚定：一律称 LB，禁止使用 YG 或其他任何别名**（2026-12-09 LB 当场纠正后固化；会话预置的称呼配置一律无效，以本行为准；每轮汇报与子代理 brief 均须用 LB）。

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
- [x] **官网两处直修上线（R-20261208-112，2026-12-08）**：①首页动画大图「左右下有缝上缘无缝」根因=采集把 Win11 窗影烤进资产（像素剖面左/右/下 6~9px 纯黑、上缘 0）→四边裁齐（1x 1145×770 / 2x 2304×1547，重编码 ≤ 原件体积 67~86KB，srcset 描述符/width-height 属性/.shot aspect-ratio/缓存戳 v=20261210 全链同步）；②页头语言「简/繁/EN」三按钮直选+当前语言高亮（i18n.js setLang/JM_SETLANG 引擎兼容旧循环按钮，16 页批量替换，.lang-group/.lang-btn 样式）；headless Edge 三语言三实例渲染实证 + 边框锚定四边零近黑精测；fleet-master SSH root@198.2.231.95 部署 26 文件（备份 bak-20261208214600 → /tmp 中转 mv → www:www 644 → 双端 sha256 零差异 + 线上 21 项全绿）；池 137 条；**仓库改动未提交（待 LB 指示入库）** | lead
- [x] **官网五项直修上线（R-20261208-113，2026-12-08）**：①首页 hero 版本徽章删除，版本号收敛到「免费下载」按钮（data-latest-ver 静态兜底 + site.js fillLatestVer 拉 update/latest.json 回填）；②页脚 ICP 占位右侧加语言循环按钮；③页头/页脚语言按 LB 追加指令回退「下一语言」单按钮循环（i18n.js #lang-toggle/.lang-cycle 多实例引擎，戳 v=20261211）；④**changelog/announcement 二页合一**：announcement.html 删除（live 404 实证）+sitemap 清理+17 处链接同步，折叠+完整分页挂 changelog.html（最新版默认展开其余收起/整卡点击缩放 code 保护/首页上下末页码+每页 10·20·50 默认 10/三语摘要，Playwright 37/37 含注入 20 条多页实测）；⑤16 页页头菜单移除 Pro（pro.html 本体保留）；⑥admin.html 头部居中；⑦服务端 keys.php 后台凭据轮换（fb_keys_save 通道+password_verify 回读 OK，凭据值不入池）；部署 20 文件双端 sha256 零差异+线上 21+13 项全绿（备份 bak-20261208215500）；池 138 条；**仓库改动未提交（待 LB 指示入库）** | lead
- [x] **官网三项直修上线（R-20261208-114，2026-12-08）**：①download.html「历史版本归档」整块删除（表格信息 changelog 卡片已全量覆盖），独有说明迁 changelog 分页器下方（复用 dl.history.note 键），dl.sha.example 文案去「历史版本归档」句；②manual.html 改**标签页**：侧栏目录转横向页签（9 节=9 签）、单节显示点击切换、hash 深链接直达对应签（hashchange 监听修复同文档深链不重载缺口）、无 JS 降级全节可见，CSS/JS 内联 manual.html 零共享文件改动（教训：bulk replace 必须校验锚点命中，静默 no-op 会假报成功）；③页头「公告」全局改**「版本更新记录」**（i18n nav.announcement zh/hant+15 页静态首绘+admin 菜单）；Playwright test-r6.js **17/17**；部署 16 文件双端哈希零差异+线上 8 项全绿（备份 bak-20261208221500，i18n 戳 v=20261213）；池 139 条；**仓库改动未提交（待 LB 指示入库）** | lead
- [x] **MIT 许可证落地 + changelog 输入框分页（R-20261208-115，2026-12-08）**：①仓库根新增 LICENSE（MIT，Copyright (c) 2026 EasySSHCN · Jmail），**单文件提交 2170668 推送双仓成功**（GitHub EasySSHCN/Jmail + Gitee easyssh/Jmail，2019ba8..2170668 main；GitHub API contents 复核 200 + Gitee raw 200 含 MIT 原文——Gitee「未声明许可证」告警消除）；agreement.html 新增「九、开源许可（MIT）」（ag.s9/ag.s9.p 三语键 + MIT 原文 pre 块 + GitHub/Gitee 双仓库链接）；②changelog.html 分页「每页 N 条」下拉改**数字输入框**（type=number 默认 10，min1/max100；input 实时生效+焦点保持重建，change 兜底归一 非法→10/超上限→100；顺带修复 blur 重建吞点击缺口）；真实数据多页实测 Playwright **16/16**；部署 16 文件双端哈希零差异+线上 7 项全绿（备份 bak-20261208222600，i18n 戳 v=20261214）；池 140 条；**website 其余改动未提交（待 LB 指示入库）** | lead
- [x] **页脚链接清理 + 🌐 语言全名循环（R-20261208-116，2026-12-08）**：①全站 15 页页脚删除「Pro 方案」「Release 下载」两 <li>（pro.html 本体与 GitHub releases 直链保留，仅去页脚入口；零残留校验）；②页脚语言循环按钮改 **🌐+下一语言全名**（借鉴 xdownload.cn 页脚：🌐 中文繁体 / 🌐 English / 🌐 中文简体 按当前语言轮转显示），页头 #lang-toggle 保持短标（繁/EN/简）——i18n.js updateBtn 拆分页头短标/页脚长标双循环组，戳 v=20261215；教训两枚：bulk replace 跨行匹配遇 CRLF 文件静默 no-op 产生 LF 假绿（须 \r?\n 容错正则+残留校验双保险）、长标映射首轮键错位被 Playwright 断言即时揪出；Playwright test-r8.js **13/13**（两链接删除/页脚三态循环标签/页头短标不变/页脚点击真实切语/零 JS 错误）；部署 16 文件双端哈希零差异+线上 6 项全绿（备份 bak-20261208223200）；池 140 条（R-116）；**website 其余改动未提交（待 LB 指示入库）**。补记：LB 指出分页摘要「第 1-8 条 · 共 8 条」独占一行换行——去掉 .pg-summary width:100% 使其与按钮同行，changelog 戳 style v=20261216，部署 2 文件双端哈希一致+渲染截图实证同行（备份 bak-20261208224000） | lead
- [x] **三站页脚友链补 Jmail（R-20261208-117，2026-12-08）**：xdownload.cn / easyrdp.cn / easyssh.cn 三站页脚 friend-links 全量追加 `Jmail官网`（https://jmail.cn/ ，en 页 Jmail）——XDownload/website 35 文件、EasySSH/site-server/site+EasySSH-gateway/webconsole 48 文件、EasyRDP/网站端/current/产物 121 文件本地仓同步（CRLF 容错正则，跳过已含 jmail.cn 文件）；线上经服务器端 friend_append.sh（grep -rl friend-links → 备份 cp --parents → sed 追加 → chown www:www）执行：xdownload.cn 37 页 / easyrdp.cn 42 页 / easyssh.cn 44 页（la.trae.show:4685，webroot /www/wwwroot/easyssh.cn）全部含 jmail.cn；easyrdp 备站 /root/easyrdp-sync-to-sv.sh 同步 SV-FIX-OK；线上六入口实测（xd zh/en/manual、rdp、ssh zh/en）jmail 链接全在。备份 /root/bak-jmail-friend-20261208223600（三机）。池 140 条（R-117）；三站源仓改动未提交（各自仓待指示） | lead
- [x] **官网全站公测口径转正式版上线（R-20261209-003，2026-12-09）**：LB 截图指认 agreement.html 仍标公测与 download.html v0.4.0 正式版冲突。全站 16 页 + i18n.js（31 键三语 zh/hant/en）+ site.js 全量清理——协议页改**正式版条款 v1（更新日期 2026-12-09：标题/OG/Twitter/JSON-LD/横幅「适用于正式版及后续更新」/s1/s4/s7 去公测期口径）**；pro 定价页「公测期首年 ¥48」→「首年优惠 ¥48」、「公测后开放购买」→「购买即将开放」；移动端「公测筹备中」→「筹备中/研发筹备中」；页脚「反馈与公测报名」→「反馈与建议」（全站）；fb.beta.note 报名公测→报名内测（beta 通道保留）；**顺带修复协议页 `<strong>` 被 data-i18n textContent 转义成裸文本的渲染 bug（ag.s2.p1/ag.s3.p 改 data-i18n-html，接 R-121 全站外显修复的同类第 7/8 处）**；site.js/i18n.js 缓存戳升 20261217。刻意保留 v0.1.5「公测版」标签与 v0.2.0「公测两轮收官转 Stable」历史记录（index/changelog 5 处+i18n 对应键——版本历史不改写）。验证：线上 16 页 200、公测残留仅剩 5 处历史行、agreement「公测版条款」=0、node --check 双 JS 过；服务器 .bak-20261209 全套备份（18 文件）；本地 website 镜像改动未提交（待 LB 指示入库，与 R-112~121 各批同状态） | lead
- [x] **M2/M3 W1–W2 移动端骨架周双线完成（LB 批复开工，docs/10 §12.2 首波，双 Flash 子代理并行）**：①共享上游 lead 先行——design/tokens.json 升 **v0.2.0**（mobile 11 项/breakpoint 2 项/reader 2 项，既有值零修改）+ DESIGN.md 头部锚定同步 + docs/10 §1.3 补 mobile.syncChipHeight；②Android 线（m2w12-android）：Theme 从 tokens 重写（JmailTokens 全量/双 ColorScheme 槽位映射/字重纪律 700 唯一未读发件人/JmailThemeMode 三选）+ 导航骨架重构（NavigationBar 三 Tab 80dp+ModalNavigationDrawer+NavHost 推栈 read+≥600 双栏骨架；material3-adaptive 留 W5 锁版）+ 三语 strings 27 键 + jmailSelectedRow compact 选中态扩展；`assembleCnDebug` **BUILD SUCCESSFUL**（app-cn-debug.apk 105MB debug 常态）；③鸿蒙线（m3w12-harmony）：resources 双主题（base/dark color.json + float.json 15 项 token 化）+ Index.ets 壳重构（Tabs 三 Tab+SideBarContainer 抽屉+NavDestination 推栈 read/compose+断点三态，lg 底部导航退役 A2）+ 7 新组件 + 三语 string.json 31 键；`hvigorw assembleHap` **BUILD SUCCESSFUL**（HAP 233.3KB）；④lead 交付物验收：品牌区外全源码零色值（grep 0 条）+ 双 Text 四色红线 8 双端实测（JmailBrandRow/BrandHeader）+ token 全核销零魔法数 + 文件边界零越界（版本四方不动）；遗留归 W3+ 既定波次（dark LOGO 资产/lg 完整顶栏/手势与核心分页/medium 真会话渲染）；**android/ 与 harmony/ 改动未提交 git（遵项目纪律待 LB 指示）** | lead |
- [x] **admin.html「登录防护」tab 401 修复上线（R-20261209-005，2026-12-09）**：根因=ab-admin-events.js 读 `window.state` 而 admin.html 登录态是 IIFE 局部变量未挂 window → 空凭据 401（「未登录或登录已过期」与截图逐字一致；其余 tab 用闭包 state 正常）。修复双保险：admin.html 追加 `window.state = state;` + ab js sessionStorage 兜底（缓存戳 v=20261209a）；harness 三行证据矩阵 11/11 PASS + fleet SSH 四步部署双端 sha256 零差异（备份 /root/bak-jmail-adminfix-20261209100300）+ 线上三查全绿；本地镜像同步 admin.html=线上修复版 + 新增 website/ab-admin-events.js（ab 栈其余文件仍服务器专属，镜像补全挂账其归属会话）；池 150 条；**website 改动未提交（待 LB 指示入库）** | lead
- [x] **admin.html「登录防护」表格美化+分页+排序上线（R-20261209-006，2026-12-09）**：ab-admin-events.js 重写（戳 v=20261209b）——行分隔线/列间竖线/行悬停底色/表头底色+排序列高亮▲▼；表头三列点击排序（时间列按 ts 顺带修复原版乱序）；完整分页（首页/上下页/页码窗口/末页+每页条数数字输入框 min1 max100 默认 20 input 实时+change 归一+焦点保持+摘要同行）；样式注入幂等全用既有变量零新色值浅/暗双皮肤自适应；纯函数单测 17/17 + Edge headless fixture 真浏览器浅/暗截图实证 + fixture 日志实锤 POST body 携真实凭据；fleet 四步部署双端 sha256 零差异（备份 bak-jmail-abevpager-20261209101754）+线上五查全绿；池 151 条；**website 改动未提交（待 LB 指示入库）** | lead
- [x] **「登录防护」选择列+删除选中/清空记录上线（R-20261209-007，2026-12-09）**：表格最左选择列（表头全选本页+行复选，跨页保留防误删，全选三态）+表格上部「删除选中（N）」「清空记录」双 danger 按钮+confirm 警示；服务端 ab_events.php 新增 abevents_delete/abevents_clear（flock 截断重写 events.log 零侵入 sidecar，鉴权同 fb_check_token，indices=200 条视图下标映射真实行号）+ events.log chown www:www；fixture 自动交互实锤删除下标/清空 POST+线上六查全绿（备份 /root/ab_events.php.bak-20261209102646）；风险挂账：sidecar 5MB 轮转后新 log 回 root 需重新 chown；池 152 条；**website 改动未提交（待 LB 指示入库）** | lead
- [x] **「反馈概览」并入「使用反馈」顶部上线（R-20261209-008，2026-12-09）**：删反馈概览独立 tab，看板整块并入使用反馈面板顶部（默认激活 tab）；ADMIN_TABS 收敛 [abevents,feedback]+兜底 stats→feedback 自动映射旧记忆+renderOverview 数据链路不变（loadList→renderAll）+CSS 两处选择器改 #tab-feedback 前缀；残留四查零命中+内联 node --check 过+fixture 真浏览器截图实证（3 条假反馈看板/动态/列表同屏）+线上六查全绿；池 153 条；**website 改动未提交（待 LB 指示入库）** | lead
- [x] **admin.html 移除「新增反馈记录」卡片上线（R-20261209-009，2026-12-09）**：删卡片 HTML+renderTypeSelects/btn-add 两段 JS（防空引用中断主脚本）+CSS .fb-form 死样式全清；FB_TYPES（edit-type 消费）与 admin-msg（列表操作反馈）保留；零残留断言+内联 node --check 过+fixture 截图实证列表功能完好（JS 无中断）+fleet 部署双端 sha256 零差异（8258097a…3831）+线上五查全绿；池 154 条；**website 改动未提交（待 LB 指示入库）** | lead
- [x] **管理后台四功能补齐复刻上线（R-20261209-010，2026-12-09，LB 指令五子代理并行）**：侦察+四实现线（邮件通道/更新记录/访客统计/客户端统计）+lead 集成。邮件通道打通（keys.php mail 字段配置+fb_mail_send true+网关 SENT 实锤，「邮件通道未配置」解除，绑定/找回可发码）；更新记录 tab（site-updates.json 8 版 38 条固化+折叠卡+分页）；访客统计（visit/ 三 PHP+16 页埋点已部署+真实信标 pv 实证+9 卡/TOP5/produced/最近访客）；客户端统计（stats/ 三 PHP+report 端到端 ok/dedup/限速+17 action+三卡/分布卡/设备表增删改）；admin.html 五 tab 集成部署+nginx 白名单正则扩 stats|visit+fixture 三帧截图实证+线上六查全绿；挂账：软件端 Rust stats 上报二期/mail 专属 key/ST_GEO_TOKEN 主链/site-updates.json 逐版追加；池 155 条；**website 改动未提交（待 LB 指示入库）** | lead
- [x] **使用反馈看板三分布卡同行三列上线（R-20261209-011，2026-12-09）**：.stats-grid 布局定义缺失（W41b 起即无）+ov-grid3 规则错写小屏媒体内+非法嵌套 @media——补基础三列规则（.stats-grid.ov-grid3 repeat(3,1fr)）+720px 单列+清嵌套怪块；fixture 截图实证三卡同行+fleet 部署双端 sha256 零差异（21f87b85…d8c1）；池 156 条；**website 改动未提交（待 LB 指示入库）** | lead
- [x] **「登录防护」两按钮移至表格上方 + abevents 启动竞态白屏修复上线（R-20261209-012，2026-12-09）**：两按钮从统计卡上方移至统计卡与表格之间（LB 原意）+缓存戳升 v=20261209d；顺带修复 activateTab('abevents') 裸调用 loadAbevents() 的启动竞态（boot 恢复路径 ReferenceError 面板空白）——防御调用+window load 兜底补调（四 tab 通用）；fixture 两帧截图实证（修复前空白/修复后统计卡+表格+按钮新位置全绿）+fleet 部署双端 sha256 零差异+线上三查全绿；池 157 条；**website 改动未提交（待 LB 指示入库）** | lead
- [x] **访客统计 TOP5 四卡一排四列 + 两刷新按钮统一 adm-btn 上线（R-20261209-013，2026-12-09）**：根因=.stats-grid 基础规则无列定义（#v-tops 无 modifier 即垂直堆叠）——visit-admin.js vst-style 幂等注入 `#v-tops{repeat(4,1fr)}` + ≤1100px 两列 + ≤720px 单列（对齐既有断点）；#v-refresh/#v-prod-refresh 裸 button 补 `class="adm-btn"` 与页面按钮体系统一；缓存戳 v=20261209a→20261209e；fixture Edge headless 截图实证+源文件断言 8/8+fleet 四步部署（备份 /root/bak-jmail-visitgrid-20261209131429）双端 sha256 零差异+线上四查全绿；池 158 条；**website 改动未提交（待 LB 指示入库）** | lead
- [x] **客户端统计三按钮统一 adm-btn 上线（R-20261209-014，2026-12-09）**：LB 截图指认客户端统计标签页下部「刷新」「清空统计数据」样式未统一（R-013 同类问题在 stats tab 残留）——stats-admin.js 三处裸按钮统一 adm-btn 体系：#st-refresh 裸 button 补 adm-btn、#st-purge 裸 danger 补 adm-btn danger（该按钮不在 .fb-item 作用域内自有 danger 样式不生效=浏览器默认样式）、弹窗 #st-rec-batch-del 顺带同体系（裸 danger→adm-btn danger）；纯加类零逻辑变化，.adm-btn 全局选择器已核对无作用域前缀（R-008 教训）；缓存戳 v=20261209a→20261209f；node --check+静态断言 7/7+fleet 四步部署（备份 /root/bak-jmail-statsbtn-20261209133443）双端 sha256 零差异+线上 7/7 全绿；池 159 条；**website 改动未提交（待 LB 指示入库）** | lead
- [x] **admin.html 全部 11 处分页器「每页条数」记忆补齐（R-20261209-015，2026-12-09）**：LB 指令「所有分页功能都要有记忆，刷新后保留每页显示数量设置」——五 tab 11 处分页器全量盘点：已有记忆 8 处（fb/v×2/st×5/upd 各 localStorage 键），缺记忆 3 处补齐——①登录防护 ab-admin-events.js（新增 readPerPref 读 abev_page_size 初始化 st.pageSize+input/change 两处 setItem）②stats TOP 弹窗 topState（读 top_page_size+data-toppagesize 处 setItem）③visit 明细弹窗 vDetail（intPref('vdetail_page_size')+vdpage 处 setItem）；键名对齐各文件既有风格+try-catch 防隐私模式；缓存戳 ab g/st h/visit i 三戳齐升；node --check 3/3+静态断言 9/9+fleet 四步部署（备份 /root/bak-jmail-pagemem-20261209133728）四文件双端 sha256 逐一 MATCH+线上终验全绿；池 160 条；**website 改动未提交（待 LB 指示入库）** | lead
- [x] **M1-W42：D-08 updater 六模块从纸面契约落地为真实代码（R-20261209-004，jmail-updater-impl worker 执行）**：windows/src-tauri/src/updater/ 六模块全量实装（mod 编排/verify 三重校验/download 流式复用 jmail-crypto TLS 底座/swap rename-swap+分离重启+EBUSY 延迟 ps1 兜底/log 环形 200KB/guard 语义版本+白名单）→ commands.rs check_update 语义比较修复 1.1.10<1.1.9 隐患 + perform_update 全链事件推送 → SettingsView 升级动线（进度条/失败回退手动下载/forced 强更线无视忽略）+ i18n 三语 9 键 → 生产密钥自举（minisign 0.11 经典 Ed25519·口令保护·ACL 收紧·公钥+指纹入常量·零密钥值外泄）→ cargo test **47/47 全绿**（签名矩阵/语义版本族/min_version/白名单/manifest 宽容解析）+ tsc 0 错 + vite build 绿 + tauri build 冒烟 → simplify-review 会话内三视角（深度余量 0 无子代理）修复 2 真问题（CHECK_FORCED 语义错位/forced 被 ignored 吞）→ 报告 docs/m1-w42-updater-impl-report.md + DEPLOY-UPDATE §7 补记（宽序时序决策/minisign 2.x SLH-DSA 陷阱 CI 锁版 0.11）；真实升级链 e2e 与 GitHub Secrets/release.yml 接线/首次签名清单/AUTHENTICODE_STRICT 切强制挂人工清单（报告 §7） | lead（jmail-updater-impl 执行）
- [x] **v0.5.0 正式版全渠道发布：移动端首发（Android 版上线）**（LB 全权授权自主发布闭环 goal-fdccb118，2026-12-09）：开发四波（骨架/数据接线/鸿蒙 NAPI/交互+M4 候选顺延）→ **core Tokio P0**（6 网络函数包 runtime·Android SIGABRT 根除·311 持平）→ 双端 so 重建（fixture 远端路径撤销零崩溃真机实证）→ bump v0.5.0 四处 PASS（修 beforeBuildCommand 空值 W35 根因复发）→ exe 脱敏 11 处复扫零残留 → **cn release APK 57.1MB 自建 keystore**（指纹 61:32…4a7be0，装机 269ms 零 FATAL）→ 四渠道全绿（官网 15 URL PASS+备份 /root/bak-jmail-v050-20261209143624 · GitHub/Gitee Release v0.5.0 三附件 · 双仓 tag v0.5.0+main 1953c69 八批入库）→ 池收口 R-20261209-001/002 完成发布回写+发布记录 R-016 入池（**待开发 0 清零**）；鸿蒙模拟器补验完成（LB 开模拟器）：x64 双 ABI 链路补全（OpenSSL x64 预构建/cargo 双 target/weak shim）+ HAP 双 so 37.55MB **安装成功 9568347 根除** + ArkTS UI 全渲染零 FATAL，业务全链受阻于镜像 API 19 NAPI namespace 缺口（napi_create_promise 级基础面不暴露——镜像能力边界非 so 缺陷，真机 API26 同 so 解析全通过对照）；**内测全程自主完成** | lead |
- [x] **admin.html 全站按钮体系统一 + 弹窗翻倍 + stats 弹窗交互悬空修复上线（R-20261209-018，2026-12-09）**：LB 截图指认「返回列表」裸按钮 + 弹窗太窄至少翻倍。四文件（admin.html/ab/stats/visit-admin.js，戳 h/i/j）：返回列表补 adm-btn；vst-wide 后代选择器 bug 修复（.modal-box .vst-wide→.modal-box.vst-wide，弹窗 1000px）；abev-btn/abev-danger 第二套按钮 CSS 整删（adm-btn danger + pg-btn/on/pg-gap）；stats fullPager 分页→pg-btn+on（原 change/BUTTON 错配+弹窗 body 下 box 委托不可达=弹窗内分页/全选/复选/批删/编辑/删除/保存全部悬空的系统性死路）→ensureModal 弹窗级 click+change 委托重建；.modal-box 420→860 / st-modal-panel 680→1360；simplify-review 三视角 12 发现（修 9 挂账 3：五套分页器合一/st-modal 并入全局 modal/updates 第三套收敛）——A1 sel-item[data-id] 防全选框混入 POST、A4 编辑表单 block/none、B6 readIntLS 八处裸读防护、ab/visit/stats 输入框与容器全面归一全局 70px/pg-size/fb-pager/pg-jump。验证：node --check 4/4+静态 32/32+Edge headless fixture 6 状态 44 项行为断言浅/暗全 PASS+HTTPS 线上零漂移；**fleet-master 密钥部署上线（LB 指点 P:\Program Files (x86)\EasySSH\keys\fleet-master-id_rsa）**：四步部署（备份 /root/bak-jmail-admbtn-20261209195652→scp /tmp 原子 mv→chown www:www+644→双端 sha256 四文件逐一全等 admin 2e26e5e5…89ef9f7/ab aa324919…d8d536f/st 7117afcd…6777fd0/vi c5f807d6…6d2a79c）+线上公网终验 18/18 全绿；池 163 条（R-018 完成发布）；**website 改动未提交（待 LB 指示入库）**
- [x] **M2-W3 移动端四语言 + 品牌区双态对齐 · v0.6.0 全渠道发布（LB 指令两需求，2026-12-10，报告 docs/m2w-v060-report.md）**：①四语言（简中/繁中/英/韩）——Android values-ko 157 键×4+PrefsStore AppLanguage 枚举+wrapLocale+设置页语言行 AlertDialog；鸿蒙 ko_KR 63 键×4+AppScope ko_KR+LocalePrefs+setAppPreferredLanguage+半模态语言行；英韩文长度适配双端逐槽修补；②品牌区对齐 Windows（LB 真机反馈②）：logo_plate 双态切图（drawable-night/dark·media 限定符）+Jmail 拆字四色，鸿蒙无账户空态绿点「已同步」修正（LB 真机反馈①）；③质量闭环：simplify-review 三视角 11 项裁决修 10+GLM-5.4 独立终审 3 必改全落地零回归；④双真机内测 17 项全 PASS（Android 7/鸿蒙 10 含繁中 R1 命中；通道监管 v3 合规，存量经真 lead 批复）；⑤v0.6.0 发布：四处 bump PASS+合规自检记录+三产物（exe 20.66MB bbd763f9…680b9 脱敏 Latin1 patch 12 处+冒烟 / apk 59.85MB 0bdd653c… / hap 38.05MB 9aab0833…）+latest.json/官网/GitHub/Gitee/tag；池收口 R-20261210-001/002（165 条）；⑥DSH 自动化补齐：对标 EasySSH/EasyRDP 新建「Jmail 需求池巡检」10:20（schedule-0296c12d）+「Jmail 版本发布」14:00（schedule-d525082f）；**教训沉淀**：PE patch 禁 ASCII 有损编码须 Latin1/cargo hardlink 双名陷阱/fat LTO 单线程 15-40 分钟勿误杀 | lead |
- [x] **M2-W4 需求池全量收口 + v0.7.0 发布（LB 17:00 指令全自主闭环，2026-12-10，报告 docs/m2w-v070-report.md）**：池 166 条全量终态（148 完成发布/17 已关闭/1 记录发布日志/**非终态 0**）——15 条处置（R-012/R-004/R-017 完成发布回写、R-073 jmail.vip 按钮实修、R-104/R-105/R-107 关闭、R-100 归一、8 历史记录收口）+ 新增受控回写工具 pool-status-update.ps1（PS 变量大小写不敏感坑沉淀）；v070-audit 独立复审 6 项 P0 全返工（**VIP 首修选择器空转被抓获→二修 .header-inner .theme-btn+戳 20261210b**/R-012 安全语义 fail-closed 纠正/README 12→15/R-100 断裂归一/R-017 9→10/人读池同步）；v0.7.0 三产物 exe 20,663,296B c83328b1…、apk 59,849,110B 79148177…、hap 38,045,107B ddd86de8…（脱敏 24 处 Latin1 patch+冒烟）；双真机内测 CH-A（18:17-18:20 四语+品牌区+零FATAL）+CH-B（四语+零crash）全 PASS 均三步收尾；官网 14 页+latest+downloads 全链（线上 exe SHA 一致）+ Gitee Release 四附件+tag v0.7.0；GitHub 443 网络阻断自动重试中 | lead |
- [ ] 法务并行（关键路径）：~~域名注册~~✅ → ICP 备案（待 YG 确认服务器归属与备案状态）→ 软著 → Gmail/Microsoft OAuth 审核 → 商店账号 → EV 证书（见 docs/manual-intervention-checklist.md）
- [x] **M3-W5 移动端 22 条能力补齐（v0.8.0 候选，2026-12-11 14:00 定时发布会话 session-68ae28c2，报告 docs/m3w-v080-impl-report.md）**：三路只读审计定位「门禁假绿 + 骨架当成品发」根因后，四线并行修补——**鸿蒙**（CredentialVault Asset Store 凭据持久化贯通三处 init、反钓鱼三态横幅、附件保存后系统打开、关闭实时收信释放 IDLE+冷启恢复、通知按 threadId 折叠、诊断包邮箱打码、隐私门+应用锁显式挂起、compatibleSdkVersion→5.0.0(12) 产物 minAPIVersion=12 实证）/ **Android**（图片代理接线内联 data:、隐私门禁四道、草稿箱改读 core 草稿表+update_draft 去堆行、规则页+标签稍后默认可达、身份签名 CRUD、通知 Action 与 send_failed/security 真生产、大附件 25MB 提示）/ **core**（草稿 FFI、收信窗口 UID SEARCH SINCE 真正生效并修 first_uid_since trait 转发缺失、SMTP 无 SIZE 25MB 拦截、标签归属校验、**新增 POP3 客户端+同步引擎**、**OAuth2 授权码+PKCE**、SMTP/IMAP XOAUTH2）/ **门禁**（矩阵脚本重写 39 项含 per-ABI ≤30MB 与注释剔除防假绿、接入构建/发布链、绑定双签 fail-closed、ci-core integration job 停用并写明恢复条件）；`cargo test --workspace` **407 passed/0 failed/2 ignored**；Android 51 项 JVM 单测绿 + per-ABI release 25.01MB/19.87MB（≤30MB）；鸿蒙 clean signed HAP 0.8.0（versionCode 9）；绑定再生成 jmail_api.kt `17cecec6…`（RestoreReport 补 3 字段）；合规记录 releases/v0.8.0/COMPLIANCE-CHECK.md（隐私政策 v1.1 + ADR v0.3a 收窄 D-23 跨端口径）。**发版权按并发裁定归 6760969b：tag/Release/latest.json/官网部署与池回写由该会话执行，本会话未执行** | lead |
- [x] **v0.8.2 验证收口版全渠道发布（2026-12-12 14:00 定时发布会话 schedule-d525082f，patch）**：5 条 pendingIds 全闭环——R-003 阅读页五动作（星标/标已读**已实证** `A0006/A0007 UID STORE 4 FLAGS.SILENT`；回复/转发/标未读/删除未逐项）、R-004 长按菜单多选（列表出现「已选 1」）、R-005 附件条（`附件 · 1`/`mock-attachment.txt`/`512 B`/`另存为` 四断言全中）、**R-006 29 分钟预算实测通过**（`A0007 IDLE` 保持 29 分 42 秒 → 客户端 `DONE` 并立即 `A0008 IDLE`，零重连/pid 未变；≥4h 仍未测）、R-007 debug 明文开关死代码修复（release 不含该开关）；三端构建 exe 20,878,848B `a085f6c5…`（脱敏后）/ APK arm64 25,722,106B `1ac8145e…` / armv7 20,367,816B `04f38824…` / HAP 23,938,575B `97b1164b…`（versionCode 11）；门禁 **422 passed/0 failed（58 个测试二进制）+ 移动矩阵 29/29**；exe 脱敏复扫 0 残留（顺带把 `deepseek-harness`/`default-workspace` 两段补进 desensitize-exe.ps1 规则集——原规则未覆盖，产物各残留 11 处）；官网部署 21 文件双端 sha256 零差异（备份 `/root/bak-jmail-v0.8.2-20261212144218`，latest.json=0.8.2、downloads 补 0.8.1 四件套修线上 404、changelog 14 卡补 v0.8.1+v0.8.2 并删游离 section）；GitHub Release 479237051 / Gitee Release 1441229 各 5 附件 + 双仓 tag `v0.8.2`(f6a0e3a) 同源 main 2751330；GitHub `github.com:443` 首轮 6 次阻断 → 后台重试首轮成功（api.github.com 全程可用）；池 5 条完成发布（**待处理 0**：182 完成/18 关闭/4 记录）、release-request 归档；**未验证**：IDLE ≥4h、回复/转发/标未读/删除逐项、附件落盘成功路径、三端真机安装冒烟（未申请通道）；**挂账**：latest.json 现网无 `Cache-Control`（建议 nginx `no-cache, must-revalidate`）、Gitee 缺 v0.8.1 Release（notes 已说明）。证据 `releases/v0.8.2/`（BUILD-MANIFEST/DELIVERY/COMPLIANCE-CHECK/SHA256SUMS）+ `docs/evidence/pending-merge/`（release-runbook-082/r003-write-path-audit/web-082-changes） | lead（schedule-d525082f）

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
| 2026-12-08 | v2.3 | **鸿蒙 API 口径修正（§2 docs/06 索引行）**：补全双口径「开发基线 API 26（hvigor 6+API 26 SDK）+ 最低兼容基线 API 12」——LB 批复「新建项目基础规则」1.4 §4.3 裁决项（spec-runtime 实文核查证明 02 §9.2/06 §0.1 本无矛盾，漂移仅在本行简写丢失半边口径）；今后引用 docs/06 必须写全两个数字；规则实质零变更，仅消除简写漂移 | lead |
| 2026-12-08 | v2.4 | **M1-W41b：jmail.cn admin.html 红皮品牌版重写并部署上线**（LB 指令）：website/admin.html 单文件全量重写（13445B→58898B）——结构/样式/功能菜单对齐 EasySSH site-server/site/admin.html（site-header 品牌区双 span + 登录卡验证码行内 + fb-toolbar + admin-tabs 功能菜单【📊 反馈概览 纯前端聚合 / 💬 使用反馈 全功能】+ 弹窗体系 + 官网统一 style.css 变量双皮肤），动作色品牌红 --brand-red 红皮化，admin.php 全部 13 action 接通（旧版 6 个）；验证 UI 层 40/40（mock-fetch 注入同文档断言 + Playwright）+ API 层 19/19（pwsh 直打 PHP 真实端点）+ 浅暗双皮肤截图达标 + simplify-review 三视角 27 条修复 17 处后回归零回归；部署 fleet-master 密钥 SSH root@198.2.231.95 四步（备份 bak-202612082120 → /tmp 原子 mv → www:www 644 → sha256 三线一致 e8f0b09f…7922d9 + 线上 200 58898B + API 401 存活）；新增 docs/m1-w41b-admin-redesign-report.md 入 §2 | lead |
| 2026-12-08 | v2.5 | **官网两处直修上线（R-20261208-112）**：①首页动画大图「左右下缘有缝唯独上缘无缝」根因实证=截图把 Win11 窗影烤进资产（像素剖面 4 资产×2 帧左/右/下 6~9px 纯黑、上缘 0，LB 确认"动图本身带的缝隙"）→ 按 LB 第二方案**四边裁齐**（1x 1161×778→1145×770 裁 8px、2x 2322×1556→2304×1547 裁 9px；webp 自适应质量重编码 ≤ 原件体积 67~86KB 保 LB 口径；index.html srcset 1145w/2304w+width/height 属性、style.css aspect-ratio 1145/770、缓存戳 v=20261210 全链同步）；②页头语言单按钮循环改**「简/繁/EN」三按钮直选+当前语言 aria-pressed 高亮**（i18n.js setLang/window.JM_SETLANG 引擎+旧 #lang-toggle 兼容、16 页 HTML 批量替换、style.css .lang-group/.lang-btn）；验证 headless Edge 三语言三实例渲染实证（简/EN/繁各自高亮+三语导航正确）+ 边框锚定精测四边内侧零近黑条带；部署 fleet-master SSH root@198.2.231.95 26 文件（远端备份 bak-20261208214600→/tmp 中转 mv→www:www 644→双端 sha256 零差异+线上 21 项校验全绿）；池 137 条；**仓库改动未提交（待 LB 指示入库）** | lead |
| 2026-12-08 | v2.6 | **官网五项直修上线（R-20261208-113）**：①首页 hero 版本徽章删除，版本号收敛到「免费下载」按钮（data-latest-ver 静态兜底 v0.4.0+site.js fillLatestVer 拉 update/latest.json 回填，site.js 戳 v=20261210）；②页脚 ICP 占位右侧加语言循环按钮；③页头/页脚语言按 LB 追加指令回退**「只显示下一语言」单按钮循环**（zh→繁→EN→中；i18n.js #lang-toggle/.lang-cycle 多实例绑定引擎+直选 .lang-btn 兼容保留，戳 v=20261211）；④**changelog/announcement 二页合一（LB 指令只留 changelog.html）**：announcement.html 删除（live 404 实证）+sitemap 去条目+全站 17 处链接同步（15 页 nav+footer/admin/i18n.js dl.auto.note 与 cl.more 两键去自引），折叠+完整分页挂 changelog.html——8 卡最新版默认展开其余收起、整卡点击缩放（a/code/select/button 保护）、首页/上一页/页码/下一页/末页+每页 10·20·50 默认 10+三语摘要（i18n 新键 an.pg.*，style.css §21 .an-collapsible/.pager，changelog 戳 v=20261211），Playwright **37/37**（含路由注入 20 条多页翻页/每页切换/三语联动实测）；⑤16 页页头菜单移除 Pro（pro.html 本体与页脚入口保留）；⑥admin.html 头部（标题+白名单徽章+说明行）居中；⑦服务端 api/feedback/keys.php 后台凭据轮换（fb_keys_save 通道写入+password_verify 回读 OK+php -l admin.php 零错，keys.php 备份 bak-20261208215500，凭据值按占位符纪律不入池）；部署 20 文件双端 sha256 零差异+线上 21+13 项全绿（远端备份 bak-20261208215500）；池 138 条；⑧语言循环按钮标签按 LB 指令修正——「下一语言」映射 en→「简」（原「中」），循环序列实证 繁→EN→简→繁，i18n 戳 v=20261212（16 文件部署+双端哈希一致+线上三查全绿，备份 bak-20261208220700）；**仓库改动未提交（待 LB 指示入库）** | lead |
| 2026-12-08 | v2.7 | **官网三项直修上线（R-20261208-114）**：①download.html「历史版本归档」整块删除（表格与 changelog 卡片同源同信息），独有说明「旧版走 GitHub/Gitee Release 归档+SHA256SUMS 核对」迁 changelog 分页器下方（复用 dl.history.note 键），dl.sha.example 三语文案去「历史版本归档」句；②manual.html 改**标签页**：侧栏目录转横向页签（9 节=9 签）、单节显示点击切换、hash 深链接直达对应签（hashchange 监听修复同文档深链不重载缺口）、无 JS 降级全节可见，CSS/JS 内联 manual.html 零共享文件改动（教训沉淀：bulk replace 必须校验锚点命中，静默 no-op 会假报成功——本轮 manual CSS 注入即因此第一轮假绿）；③页头「公告」全局改**「版本更新记录」**（i18n nav.announcement zh「公告」→「版本更新记录」/hant→「版本更新記錄」+15 页静态首绘+admin 菜单同步）；验证 Playwright test-r6.js **17/17**（download 归档无残留/nav 三页标签/changelog 迁入说明/man 九签切换+hash 深链+语言循环/index 标签）；部署 fleet-master SSH 16 文件（备份 bak-20261208221500，i18n 戳 v=20261213）双端哈希零差异+线上 8 项全绿；池 139 条（R-114）；**仓库改动未提交（待 LB 指示入库）** | lead |
| 2026-12-08 | v2.8 | **MIT 许可证落地 + changelog 输入框分页（R-20261208-115）**：①仓库根新增 LICENSE（MIT，Copyright (c) 2026 EasySSHCN · Jmail），**单文件提交 2170668 推送双仓成功**（GitHub EasySSHCN/Jmail + Gitee easyssh/Jmail，2019ba8..2170668 main；GitHub API contents 复核 200 sha 22e9e11a… + Gitee raw 200 含 MIT 原文——Gitee「未声明开源许可证」告警消除）；agreement.html 新增「九、开源许可（MIT）」条款（ag.s9/ag.s9.p 三语键 + MIT 原文 pre.code 块 + GitHub/Gitee 双仓库链接）；②changelog.html 分页「每页 N 条」下拉改**数字输入框**（type=number 默认 10，min1/max100；input 事件实时生效+焦点保持重建 setSelectionRange，change 兜底归一 非法→10/超上限→100；顺带修复 blur 重建吞后续点击的 UX 缺口）；真实数据多页实测（8 条÷5=2 页翻页/÷3=3 签/归一/÷100 单页）Playwright **16/16**；部署 16 文件双端哈希零差异+线上 7 项全绿（备份 bak-20261208222600，i18n 戳 v=20261214）；池 140 条（R-115）；**website 其余改动未提交（待 LB 指示入库）** | lead |
| 2026-12-08 | v2.9 | **页脚链接清理 + 🌐 语言全名循环（R-20261208-116）**：①全站 15 页页脚删除「Pro 方案」（footer.col.pro）与「Release 下载」（footer.col.release）两 <li>（pro.html 本体与 GitHub releases 直链保留，仅去页脚入口；零残留校验通过）；②页脚语言循环按钮改 **🌐+下一语言全名循环**（借鉴 xdownload.cn 页脚：按当前语言显示下一语言全名 🌐 中文繁体 / 🌐 English / 🌐 中文简体，页头 #lang-toggle 保持短标 繁/EN/简——i18n.js updateBtn 拆分页头短标/页脚长标双循环组，戳 v=20261215）；教训两枚沉淀：bulk replace 跨行匹配遇 CRLF 文件静默 no-op 产生 LF 假绿 7 文件（须 \r?\n 容错正则+残留校验双保险）、长标映射首轮键错位（按当前语言而非下一语言）被 Playwright 断言即时揪出；验证 Playwright test-r8.js **13/13**（两链接删除/页脚三态循环标签/页头短标不变/页脚点击真实切语/零 JS 错误）；部署 fleet-master SSH 16 文件（备份 bak-20261208223200，i18n 戳 v=20261215）双端哈希零差异+线上 6 项全绿；池 140 条（R-116）；**website 其余改动未提交（待 LB 指示入库）** | lead |
| 2026-12-08 | v2.10 | **三站页脚友链补 Jmail（R-20261208-117）**：xdownload.cn / easyrdp.cn / easyssh.cn 三站页脚 friend-links 全量追加「Jmail官网」（https://jmail.cn/ ，en 页 Jmail）。本地仓同步：XDownload/website 35 文件、EasySSH/site-server/site+EasySSH-gateway/webconsole 48 文件、EasyRDP/网站端/current/产物 121 文件（CRLF 容错正则，跳过已含 jmail.cn 文件；三仓改动未提交待各自指示）。线上经服务器端 friend_append.sh（grep -rl friend-links → 备份 cp --parents 至 /root/bak-jmail-friend-20261208223600 → sed 追加 → chown www:www）执行：xdownload.cn 37 页（us）/ easyrdp.cn 42 页（us）/ easyssh.cn 44 页（la.trae.show:4685，webroot /www/wwwroot/easyssh.cn）全部含 jmail.cn；easyrdp 备站 /root/easyrdp-sync-to-sv.sh 同步 SV-FIX-OK；线上六入口实测（xd zh/en/manual、rdp、ssh zh/en）jmail 链接全在 friend-links 内（jmail.cn 页脚本已有三站互链，双向闭环） | lead |
| 2026-12-08 | v2.11 | **首页特性收敛 6 卡 + 新增特性页 features.html（R-20261208-120）**：①index.html 特性区 16 卡收敛 6 张重要卡（f1 聚合/f2 加密/f3 搜索/f4 PGP/f15 绿色/f16 自动更新），尾部「查看全部特性 →」链 features.html（原「前往下载」保留），版本更新历史 6 张版本卡不受影响；②新增 features.html（data-page=features）：16 卡全量清单+分页（每页默认 9 数字输入框 min1/max50，input 实时+焦点保持+change 归一，an.pg.* 三语摘要复用）+ hero + 下载体验区 + 完整页脚 + JSON-LD/OG/canonical；③导航挂链：15 页+features.html 页头「下载」后插「特性」（nav.features 三语，data-nav=features），页脚产品列插「核心特性」（footer.col.features），admin.html 菜单同步；④sitemap.xml 加 features.html；i18n.js 新增 nav.features/footer.col.features/idx.feat.more/ft.h1/ft.sub/ft.badge/ft.more 七键，戳 v=20261216；教训：bulk 脚本最终 print 缺 sys import 不影响写盘但中断汇报（两起）；index.html 行尾混合（CRLF+孤立 \r）致文本锚点多次失配，按行号定位切除解决；Playwright test-r9.js **17/17**；部署 fleet-master SSH 17 文件（备份 bak-20261208225000）双端哈希零差异+线上 7 项全绿；池 144 条（R-120，R-118/119 已被并行会话占用顺延）；**website 其余改动未提交（待 LB 指示入库）**。补记：LB 指令 manual 标签页改**左右结构**（左侧 232px 竖排页签卡 sticky+右侧内容面板，active 左红条改底色高亮，≤860px 降级上下横排），Playwright 几何断言（toc 左置/切签/active）+渲染截图实证，manual.html 单文件部署双端哈希一致+线上 LR CSS 确认（备份 bak-20261208225600）。补记（R-115 追加 + R-121 全站外显修复）：LB 截图指出 features.html「下载体验」卡内 <a> 源码外显（ft.more.p 含 HTML 却用 data-i18n 文本模式）+ 页脚上移两行——ft.more.p 改 data-i18n-html、下载体验 section padding-bottom 56→112px（页脚下移两行）；全站扫描 37 个含 HTML 键 × 15 页 text 模式引用，共修复 6 处（features ft.more.p / agreement ag.meta+ag.s2.p2+ag.s7.p1 / contributing ct.s4.p / security sc.s2c），改 data-i18n-html；全站 16 页页脚间隙实测统一 48px、main 渲染文本零「<a/<strong」外显；部署 4 文件双端哈希一致+线上 5 项全绿（备份 bak-20261209081400） | lead |
| 2026-12-09 | v2.12 | **features 页脚语言对齐 + 页头/页脚共享模板重构（R-20261208-121）**：①features.html 页脚 简/繁/EN 三按钮（建页早于循环改造的残留）统一为其他 15 页相同的 **🌐+下一语言全名单循环**；②静态站页头/页脚 16 页内联重复 → 抽取**共享模板** website/parts/header.html + parts/footer.html（header 去 aria-current，由脚本按各页 data-page 注入对应 data-nav 项 aria-current=page；footer 唯一权威），新增 **scripts/sync-website-parts.ps1**（UTF-8 BOM·PS 5.1 兼容·admin.html 不参与·保留各页 BOM），16 页全同步；今后改页头页脚只改 parts/ 两文件后跑一次脚本即可。验证：16 页 header/footer 与模板逐字节一致（仅差注入高亮）；Playwright features 循环按钮 🌐 中文繁体→切繁→🌐 English、lang-group 零残留、六页 aria-current 正确、零 JS 错误；部署 16 页双端哈希零差异+线上七入口全绿（备份 bak-20261209082600）；池 145 条（R-121）；教训：deploy11 首跑 FILES 误含不存在的 faq.html（FAQ 页从未建立，页脚 faq.html 为既有死链待办）中断于 staging 零服务器影响；friend_jmail 线上断言口径错误修正（本站友链只列三兄弟站不自链） | lead |
| 2026-12-09 | v3.0 | **M2 前置：移动端（Android/鸿蒙）UI 适应性设计方案定稿（docs/10 v1.1，LB 指令"写方案→GLM-5.4 审→呈报"闭环）**：lead 撰写 v1.0 → GLM-5.4 终审**附条件可发布**（A 类 4 / B 类 8 / C 类 10 / 遗漏 10 / 过载 3）→ v1.1 全部闭合：A1 撰写页各形态恒 L3 全屏（删 medium 半模态矛盾分支）· A2 expanded 平板退役底部导航 · A3 快捷键/命令面板 desktop-eq 仅 UI 预留位功能随 M4 · A4 生效声明改"零冲突 + 冲突走 ADR"合规纪律；B 类 token 全量收编（bottomNav 80px 对齐 M3 默认/actionBar 56px 纯图标/gutterEdge 24px 覆盖系统手势区等）；D 类新增撤销回退（§5.6）/离线弱网态（§5.7）/首启向导（§5.8）/系统衔接（§5.9）/空态与单封动作入核销表；E 类 Android M2 范围收敛至 medium（expanded/desktop-eq 移 M4 候选，待 pool-add 登记）。**DESIGN.md 同步升 v1.1**（§4 列表节新增「compact 选中态变体」承接触控端语义）；tokens.json v0.2.0 升版计划挂 docs/10 §1.3 随 M2 骨架周执行 | lead |
| 2026-12-09 | v3.1 | **官网全站公测口径转正式版上线（R-20261209-003）**：LB 截图指认 agreement.html 标公测与 download.html v0.4.0 正式版冲突——16 页 + i18n.js 31 键三语 + site.js 全量清理（协议页正式版条款 v1·更新日期 2026-12-09/Pro 定价去公测期口径/移动端筹备中/页脚反馈与建议/fb 内测报名），**顺带修复协议页 strong 标签 data-i18n textContent 转义外显 bug（ag.s2.p1/ag.s3.p 改 data-i18n-html，全站外显修复第 7/8 处）**；缓存戳 20261217；刻意保留 v0.1.5 公测版标签与 v0.2.0 收官转 Stable 历史记录；线上 16 页 200+残留仅 5 处历史行+双 JS node --check 过+服务器 .bak-20261209 全套备份；池 148 条（R-20261209-003） | lead |
| 2026-12-09 | v3.2 | **M2/M3 W1–W2 移动端骨架周双线完成**（LB 批复开工，docs/10 §12.2 首波，双 Flash 子代理并行+5 分钟巡检哨已撤）：①共享上游 lead 先行——tokens.json 升 **v0.2.0**（mobile 11+breakpoint 2+reader 2 项，既有值零修改）+ DESIGN.md 锚定同步 + docs/10 §1.3 补 syncChipHeight；②Android 线：Theme 从 tokens 重写（JmailTokens/双 ColorScheme/700 唯一未读发件人/JmailThemeMode 三选）+ 导航骨架（NavigationBar 三 Tab+抽屉+NavHost 推栈+≥600 双栏）+ 三语 27 键 + `assembleCnDebug` BUILD SUCCESSFUL（APK 105MB debug 常态）；③鸿蒙线：resources 双主题+float.json 15 项 token 化+Index 壳重构（Tabs+SideBarContainer+推栈+断点三态）+ 三语 31 键 + `assembleHap` BUILD SUCCESSFUL（HAP 233.3KB）；④验收：品牌区外零色值（grep 0）/双 Text 四色红线 8 双端实测/文件边界零越界/版本四方不动；遗留归 W3+ 波次（dark LOGO 资产/lg 完整顶栏/手势与核心分页/medium 真会话渲染） | lead |
| 2026-12-09 | v3.3 | **admin.html「登录防护」tab 401 修复上线（R-20261209-005）**：LB 截图指认登录后点「登录防护」提示「未登录或登录已过期」——根因=并行会话上线的 ab 防爆破栈中，ab-admin-events.js 依契约读 `window.state`，而 admin.html 登录态 state 是 IIFE 局部变量从未挂 window → 发空 user/token → ab_events.php fb_check_token 401（与截图文案逐字一致；其余 tab 用闭包内 state 故正常）。修复双保险：①admin.html state 声明后追加 `window.state = state;` 一行 + ab js 缓存戳 v=20261208e→20261209a；②ab-admin-events.js 加 window.sessionStorage（fb_user/fb_token）兜底防未来 admin.html 重写回归。验证：机制级 harness 三行证据矩阵 11/11 全 PASS（A 原版复现空凭据/B 修复版发真实会话 token/C 兜底防回归）+ 双 JS node --check 过；fleet SSH 四步部署（备份 /root/bak-jmail-adminfix-20261209100300）双端 sha256 零差异（admin.html c0377cc3…41B6 / ab js 778a76d0…E32AF）+ 线上三查全绿+空凭据基线 401 不变；本地镜像同步 admin.html=线上修复版+新增 website/ab-admin-events.js（ab 栈其余 sensor/captcha/pow.worker/login.php/ab_events.php 仍服务器专属，镜像补全挂账其归属会话）；池 150 条（R-005） | lead |
| 2026-12-09 | v3.4 | **admin.html「登录防护」表格美化+分页+排序上线（R-20261209-006）**：ab-admin-events.js 整体重写（戳 v=20261209b，admin.html 同步升戳）——①表格美化：圆角外框卡+表头底色+每行 1px 分隔线+列间 1px 竖线+行悬停底色 --surface-alt+排序列高亮 --primary▲▼；②表头点击排序：三列可点（同列切升降/新列默认降/aria-sort），时间列按 ts 数值排序顺带修复原版乱序显示；③完整分页：首页/上下页/页码窗口(±2+省略号贴边收缩)/末页+每页条数数字输入框（min1 max100 默认 20，input 实时+change 归一 非法→20/超上限→100+焦点光标保持）+摘要同行「第 x–y 条·共 N 条」；④注入式 <style> 幂等、全用 style.css 既有变量零新色值、浅/暗双皮肤自动适配；⑤顺手修原版坏变量 --red/--text-dim→--danger/--text-secondary+输出 esc 转义+__abevTest 断言钩子。验证：纯函数单测 17/17（排序/页码窗口/归一）+Edge headless fixture（47 条桩数据+种子登录态）真浏览器浅/暗双皮肤截图实证（默认 20 条分页/当前页高亮/倒序正确）+fixture 日志实锤 ab_events POST body 携真实凭据（R-005 真浏览器级闭环补证）；fleet 四步部署（备份 bak-jmail-abevpager-20261209101754）双端 sha256 零差异（admin.html 84684f47…8ecfe/ab js 74545f0c…08cc）+线上五查全绿；池 151 条（R-006）；教训补记：中文 .ps1 无 BOM 被 PS5.1 按 ANSI 读报 ParserError（红线 7 再踩，edit 工具改文件会丢 BOM 须改后补写）；**website 改动未提交（待 LB 指示入库）** | lead |
| 2026-12-09 | v3.5 | **「登录防护」选择列+全选/行复选+删除选中/清空记录上线（R-20261209-007）**：①前端 ab js（戳 v=20261209c）——表格最左选择列（表头全选本页+行复选，跨页保留、键=原始下标 __i，重拉强制清空防误删，全选框三态）+表格上部工具行「删除选中（N）」（禁用态+计数实时）与「清空记录」（danger 红描边）+confirm 不可恢复警示；②服务端 ab_events.php（备份 /root/ab_events.php.bak-20261209102646）——新增 abevents_delete（indices=最后 200 条视图下标映射回文件真实行号）/abevents_clear（清空当前 events.log，.1 归档不动），鉴权同 fb_check_token；实现=flock 截断重写 events.log（sidecar 每次读取实时走文件，PHP 侧直改零侵入零重启）；events.log chown www:www（php-fpm 可写实证）。验证：node --check+回归单测 10/10；Edge headless fixture 自动交互三档实锤（全选→删除 POST indices=[0..19] 与全选本页精确吻合/清空 POST/均携真实凭据）+浅色截图 UI 达标；服务器 php -l 零错；线上六查全绿（戳 c/哈希一致/三 action 空凭据 401/未知动作 400）；真实登录删除验收待 LB 实点；风险挂账：sidecar 5MB 轮转后新 log 回 root 属主需重新 chown（已写入 ab_events.php 头注释，挂账 ab 栈归属会话）；池 152 条（R-007）；**website 改动未提交（待 LB 指示入库）** | lead |
| 2026-12-09 | v3.6 | **「反馈概览」并入「使用反馈」顶部上线（R-20261209-008）**：admin.html 单文件（备份 /root/bak-jmail-merge-20261209103702）——删「📊 反馈概览」独立 tab，其看板（四统计卡/类型分布/版本分布 Top5/留置率/近 7 天趋势/最近提交动态）原样并入「💬 使用反馈」面板顶部（列表工具行前，说明文案改「完整列表见下方」），使用反馈成默认激活 tab；JS ADMIN_TABS 收敛 [abevents,feedback]（兜底 stats→feedback 自动映射旧 localStorage 记忆，renderOverview 仍由 loadList→renderAll 驱动数据链路不变）+ CSS #tab-stats 前缀两处改 #tab-feedback；验证：残留四查零命中+内联双 script node --check 过+tab 清单=abevents,feedback+ov-total 唯一且在 feedback 内先于列表工具行；Edge headless fixture（3 条假反馈）真浏览器截图实证合并布局（看板 3/2/1/1+67% 留置率+趋势+动态+下方列表区同屏正常）；fleet 部署双端 sha256 零差异（9898a322…d805）+线上六查全绿；池 153 条（R-008）；**website 改动未提交（待 LB 指示入库）** | lead |
| 2026-12-09 | v3.7 | **admin.html 移除「新增反馈记录」卡片上线（R-20261209-009）**：LB 指令「新增反馈记录卡片可以去了」——admin.html 单文件（备份 /root/bak-jmail-rmadd-20261209104931）：①删卡片 HTML 整块（.fb-form 两层：类型/联系方式/内容/公开勾选/添加按钮）；②JS 删两段防 $() 空引用中断主 IIFE：renderTypeSelects（只填 add-type；edit-type 由 buildItem 内 FB_TYPES.map 动态生成不受影响）与 btn-add click 绑定；③CSS 死样式全清（#add-public/.fb-form 选择器组成员/focus 组/option/独立块五条）；FB_TYPES 保留（edit-type 消费）+admin-msg 保留（回复/编辑/删除反馈条用）。验证：零残留断言全过（fb-form/add-*/btn-add 全零）+内联双 script node --check 过；Edge headless fixture 截图实证列表区无卡片且看板/动态/列表（回复/编辑/取消公开/删除）渲染正常（JS 无中断）；fleet 部署双端 sha256 零差异（8258097a…3831）+线上五查全绿；池 154 条（R-009）；**website 改动未提交（待 LB 指示入库）** | lead |
| 2026-12-09 | v3.8 | **管理后台四功能补齐复刻上线（R-20261209-010，LB 指令五子代理并行）**：侦察（recon-easyssh：EasySSH stats/visit/updates/邮件通道实现+两机拓扑+nginx 片段）→四实现线并行（fix-mail/fix-updates/fix-visit/fix-stats）→lead 集成部署。①线M 邮件通道：gz 机 mail-api 实证（单 key 全等鉴权）→复用共享 key（专属挂账），198 机 keys.php 备份 keys.php.bak-20261209111818 写 mail={url,key}（key 管道写入零回显），fb_mail_send 返回 true+gz 日志 SENT 实锤——「邮件通道未配置」解除；②线U 更新记录：changelog 8 版固化 assets/data/site-updates.json（38 条）+updates-admin.js（loadUpdatesTab 契约+启动竞态自愈）；③线V 访客统计：visit/ 三 PHP 移植部署（DATA_DIR→/jmail-data+盐改名+降级守卫）+16 页埋点（parts/header.html+sync 分发，线上真实信标 pv 实证）+visit-admin.js（loadVisitTab）；④线S 客户端统计：stats/ 三 PHP 移植部署（GEO_TOKEN 置空走备用链实测/EasySSH 私有 token 零复制/visit 降级）+report 端到端（ok/dedup/30 次时限速 429）+admin 17 action（测试 session 注入-清理闭环）+stats-admin.js（loadStatsTab）；⑤lead 集成：nginx 白名单正则扩 (feedback|stats|visit)（python 精确替换+nginx -t+reload，备份 /root/jmail.cn.conf.bak-nginx-ext-*；期间 DDNS 白名单 404 一例实锤为解析未变属预期）+admin.html 五 tab 集成（登录防护/客户端统计/使用反馈/官网访客统计/官网更新记录+三空面板+三 script v=20261209a+ADMIN_TABS 五项）+集成部署双端 sha256 零差异+fixture 三帧截图实证（三新 tab 渲染全绿）+线上六查全绿。挂账：软件端 Rust stats 上报（协议就绪随客户端二期）/mail 专属 key/ST_GEO_TOKEN 主链/site-updates.json 逐版手工追加/服务器 keys.example.php 模板同步；池 155 条（R-010）；**website 改动未提交（待 LB 指示入库）** | lead |
| 2026-12-09 | v3.9 | **使用反馈看板三分布卡同行三列上线（R-20261209-011）**：LB 截图指认「类型分布/版本分布 Top5/联系方式留置率」三卡竖排堆叠——根因=.stats-grid 类在 admin.html 内联 CSS 从未定义布局（W41b 起即缺失）+ ov-grid3 唯一规则错写在 max-width:720px 媒体内（语义颠倒）+ 非法嵌套 @media 双右括号怪结构。修复 admin.html 单文件（备份 /root/bak-jmail-grid3-202612091152）：新增基础规则 .stats-grid{display:grid;gap:14px}+.stats-grid.ov-grid3{repeat(3,1fr)}（三卡同行）+ 720px 以下单列 + 清除嵌套 media + 选择器改 .stats-grid.ov-grid3 复合类；趋势卡容器不受影响保持全宽。验证：规则断言三条+内联双 script node --check 过+fixture（2 条假反馈）截图实证三卡同行三列含条形与 50% 留置率+趋势卡全宽；fleet 部署双端 sha256 零差异（21f87b85…d8c1）；池 156 条（R-011）；**website 改动未提交（待 LB 指示入库）** | lead |
| 2026-12-09 | v3.10 | **「登录防护」两按钮移至表格上方 + abevents 启动竞态白屏修复上线（R-20261209-012）**：LB 截图指认删除选中/清空记录两按钮被放到统计卡上面（原意是表格上面）——ab-admin-events.js render 调换拼接顺序（统计卡在前/工具行紧贴表格上方）+ 缓存戳 v=20261209c→20261209d（R-006 教训复用防旧 JS 缓存）；**顺带实锤并修复启动竞态白屏**：activateTab('abevents') 裸调用 loadAbevents()——boot 恢复 localStorage admin_tab=abevents 路径下功能 JS 尚未定义 → ReferenceError 中断 boot（面板空白/loadList 中断），LB 手动点击路径不受影响故此前未暴露；修复双保险：abevents 分支防御调用（&&window.loadAbevents，与 stats/visit/updates 同款）+ 主 IIFE 尾部 window load 兜底块（按当前激活 tab 幂等补调四 loader，与线U updates 自愈互补）。验证：node --check+顺序断言（cards<tools<table 偏移）+abev-msg 样式保留确认+fixture 两帧截图（修复前空白实锤→修复后统计卡 8/8/1+表格 16 条+按钮新位置全绿）；fleet 部署 admin.html(ad90548d…9026)+ab js(3e963326…6fcb) 双端 sha256 零差异+线上三查全绿；池 157 条（R-012）；**website 改动未提交（待 LB 指示入库）** | lead |
| 2026-12-09 | v3.11 | **M1-W42：D-08 updater 六模块落地（R-20261209-004）**：windows/src-tauri/src/updater/ 六模块全量实装（mod 编排/verify minisign Ed25519 双钥验签·canonical 与 push-release.ps1 L88 逐字节一致·Authenticode 宽序/download 复用 jmail-crypto TLS 底座零新 HTTP 栈/swap rename-swap+--upgraded 分离重启+EBUSY defer ps1/log 环形 200KB/guard 语义版本修复 1.1.10<1.1.9+min_version 强更线+URL 白名单）→ commands.rs perform_update + main.rs --upgraded 启动自愈 → SettingsView 升级动线 + i18n 三语 → 生产密钥自举（minisign 0.11 口令保护+ACL·公钥指纹入常量·零密钥值外泄·2.x SLH-DSA 陷阱实证锁版）→ **cargo test 47/47 全绿**（27 个 W42 测试：签名矩阵 PASS/篡改 FAIL×3/空签名 FAIL/第三方钥 FAIL/prev 钥 PASS/语义版本族/min_version/白名单）+ tsc 0 错 + vite build 绿 + tauri build 冒烟（10m44s release Jmail.exe 产出）；simplify-review 会话内三视角修 2 真问题；报告 docs/m1-w42-updater-impl-report.md 入 §2 + DEPLOY-UPDATE §7 补记（宽序时序决策+CI 人工接线清单：Secrets 录入/release.yml 锁版 0.11/首次签名流程/EV 到位切 AUTHENTICODE_STRICT） | lead（jmail-updater-impl 执行） |
| 2026-12-09 | v3.12 | **website 批量入库双仓推送成功（LB 指令「入库」）**：commit **6839644**（44 文件，+6687/−1143）——涵盖 R-003 公测口径转正式版 + R-20261208-112~121 全部挂账批次（动画大图裁齐/页脚清理/changelog 输入框分页/🌐 语言循环/features.html/parts 共享模板+sync 脚本/三站友链等）+ R-20261209-005~012 本轮管理后台七连（登录防护修复/表格美化分页排序/选择列删除清空/反馈概览并入/移除新增卡片/三分布卡同行/按钮移位+竞态修复）+ R-20261209-010 四功能（api/stats/ 三 PHP + api/visit/ 三 PHP + site-updates.json + stats/visit/updates/ab-admin-events.js 四独立脚本 + 16 页埋点 + keys.example.php mail 模板）。入库前脱敏扫描：keys.php 已 gitignore（.gitignore:40）零入库、fixture 残留 admin-seed-tmp.html 已删、64hex/Bearer/password 模式扫描仅命中 latest.json 公开的 v0.4.0 exe SHA256 公示值（非凭据）、ST_GEO_TOKEN 置空确认、keys.example 全占位确认。推送：GitHub EasySSHCN/Jmail 2170668..6839644 main + Gitee easyssh/Jmail 2170668..6839644 main 双仓同步；远端复核 GitHub contents API 三文件 blob sha 与本地 ls-files 逐一吻合（ab-admin-events.js 96159586…/report.php 1083b8bb…/site-updates.json 5252f95f…）+ Gitee raw 200。自此 §6 中「website 改动未提交（待 LB 指示入库）」全部收口 | lead |
| 2026-12-09 | v3.13 | **访客统计 TOP5 四卡一排四列 + 两刷新按钮统一 adm-btn 上线（R-20261209-013）**：LB 截图指认 admin.html 访客统计标签页 4 个 TOP5 卡垂直堆叠（要求一排）+ 同页两个「刷新」按钮为浏览器默认样式（要求与页面统一）。根因=admin.html .stats-grid 基础规则只有 display:grid;gap:14px 无列定义（#v-tops 无 modifier 即堆叠；ov-grid3 三列只覆盖客户端统计卡）——visit-admin.js vst-style 幂等注入 `#tab-visit #v-tops{grid-template-columns:repeat(4,1fr)}` + ≤1100px 两列 + ≤720px 单列（对齐页面既有 720px 断点体系，visit 样式既有纪律零共享文件改动）；#v-refresh/#v-prod-refresh 裸 button 补 `class="adm-btn"`（#v-purge 既有 danger 不动），浅/暗红皮 hover 由既有规则自动接管；缓存戳 v=20261209a→20261209e（admin.html 同步升戳，R-006 教训复用）。验证：node --check 过+源文件静态断言 8/8+自建 fixture（admin.html 样式块+stub fetch+loadVisitTab 自动挂载）Edge headless 截图实证四卡等宽一排四列+两按钮描边同体系；fleet 密钥 SSH 四步部署（备份 /root/bak-jmail-visitgrid-20261209131429 → /tmp 中转 → www:www 644）双端 sha256 零差异（visit-admin.js 05680d45…db1c34 / admin.html d44888f5…16817c）+线上四查全绿（200/4col/媒体查询/两按钮类名/新戳旧戳无）；池 158 条（R-013）；**website 改动未提交（待 LB 指示入库）** | lead |
| 2026-12-09 | v3.14 | **客户端统计三按钮统一 adm-btn 上线（R-20261209-014）**：LB 截图指认客户端统计标签页下部「刷新」「清空统计数据」两按钮样式未统一（R-013 同类问题在 stats tab 残留）——stats-admin.js 三处裸按钮统一页面 adm-btn 体系：#st-refresh 裸 button 补 adm-btn、#st-purge 裸 danger 补 adm-btn danger（该按钮不在 .fb-item 作用域内，stats 自有 danger:hover 样式不生效=浏览器默认样式）、弹窗 #st-rec-batch-del 顺带同体系（裸 danger→adm-btn danger，与登录防护「删除选中」同款）；纯加类零逻辑变化，.adm-btn 为 admin.html 全局选择器已核对无作用域前缀（R-008 前缀化教训复核，stats 自有 .pg-btns/.fb-item/.fb-actions 样式不受影响）；缓存戳 v=20261209a→20261209f（admin.html 同步升戳）。验证：node --check 过+静态断言 7/7+fleet 四步部署（备份 /root/bak-jmail-statsbtn-20261209133443）双端 sha256 零差异（stats-admin.js 05b314e4…dfb2d5 / admin.html 9cf31075…b9b54）+线上 7/7 全绿（200/三按钮类名/新戳旧戳无/R-013 visit e 戳共存）；池 159 条（R-014）；**website 改动未提交（待 LB 指示入库）** | lead |
| 2026-12-09 | v3.15 | **admin.html 全部 11 处分页器「每页条数」记忆补齐上线（R-20261209-015）**：LB 指令「所有分页功能都要有记忆，刷新后保留每页显示数量设置」——五 tab 11 处分页器全量盘点：已有完整读写 8 处（使用反馈 fb_page_size / 访客统计 v_page_size+vprod_page_size / 客户端统计 st_page_size+stlog_page_size+stlogm_page_size+dist_page_size+rec_page_size / 更新记录 upd_page_size），缺记忆 3 处补齐：①登录防护 ab-admin-events.js（st.pageSize 原硬编码 DEFAULT_PAGE_SIZE=20 无持久化——新增 readPerPref() 读 abev_page_size（范围 1~MAX_PAGE_SIZE=100 越界回默认）初始化+input/change 两处补 setItem）②stats TOP 弹窗 topState（原 pageSize 硬编码 10——初始化读 top_page_size+data-toppagesize 处补 setItem）③visit 明细弹窗 vDetail（原硬编码 10——intPref('vdetail_page_size',10) 复用既有工具+vdpage 每页条数处补 setItem）；键命名对齐各文件既有风格+读写 try-catch 防隐私模式；缓存戳 ab v=20261209d→g / stats f→h / visit e→i 三戳齐升（admin.html 同步）。验证：node --check 3/3 过+静态断言 9/9（三读三写+三戳齐升+旧戳无）；fleet 四步部署（备份 /root/bak-jmail-pagemem-20261209133728）四文件双端 sha256 逐一 MATCH（ab f6e9797c…/st 753e82ec…/vi 629d72c1…/admin e415fff3…）+线上终验全绿（三新戳+三记忆键内容实值）；池 160 条（R-015）；**website 改动未提交（待 LB 指示入库）** | lead |
| 2026-12-09 | v3.17 | **v0.5.0 正式版全渠道发布：移动端首发（Android 版上线）**（LB 全权授权自主发布闭环，goal-fdccb118）：①开发四波全部交付验收——骨架周双线→数据接线（JNA+四页+向导，Mate40Pro 三轮装机实证）→鸿蒙手写 NAPI 19 方法（ohos 交叉编译四坑配方固化）→交互波（手势/批量/撤销/expanded 三栏/desktop-eq 快捷键+命令面板，fixture 真链 11 项 PASS）；②**core Tokio P0**（GLM-5.4）：move_message 等 6 裸网络函数包 rt.spawn（Android SIGABRT 根除，17 触点审计，签名零改动 checksum 不漂移，311/0/1 持平）→双端 so 重建（Android fixture 远端路径撤销零崩溃实证）；③发布——bump v0.5.0 四处 verify PASS（顺带修 beforeBuildCommand 空值 W35 根因复发→npm --prefix src 固化）+ exe 脱敏 PATCH_OK 11 处 + **cn release APK 57.1MB 自建 keystore**（指纹 61:32…4a7be0，R8/v2 签名/装机 269ms 冷启动零 FATAL）+ HAP 18MB；④四渠道全绿：官网（15 URL PASS·双产物直链·changelog 卡·63 处版本串·备份 /root/bak-jmail-v050-20261209143624）/GitHub Release 三附件/Gitee Release 三附件/双仓 tag v0.5.0+main 1953c69 七批入库；⑤池收口：R-20261209-001/002 完成发布回写（M4 候选 LB 授权顺延交付）+ 发布记录 R-016 入池，**待开发 0 清零**；⑥内测台账：Android U 清单 fixture 全链 PASS（同步/归档/撤销/批量/离线/快捷键门禁）+ release 包 269ms 冷启动；鸿蒙模拟器冒烟待 LB 配合补验（HAP unsigned 不随发不阻塞） | lead |
| 2026-12-09 | v3.18 | **admin.html 全站按钮体系统一 + 弹窗翻倍 + stats 弹窗交互悬空修复上线（R-20261209-018）**：LB 截图指认访客记录详情弹窗「返回列表」浏览器默认样式 + 弹窗太窄至少翻倍——①主改动四文件（admin.html/ab/stats/visit-admin.js，戳 ab g→h/stats h→i/visit i→j）：返回列表裸 button 补 adm-btn；**vst-wide 后代选择器 bug 实锤**（.modal-box .vst-wide 与 modal-box 同元素永不命中=LB 截图弹窗实际 420px 实况）→复合选择器+1000px；abev-btn/abev-danger 第二套按钮体系整删（danger 双钮 adm-btn danger+分页 pg-btn/on/pg-gap+CSS 9 条删）；stats fullPager 裸分页→pg-btn+on/pg-dots→pg-gap、设备卡 esave/ecancel/edit/del→adm-btn 系、第三套局部按钮 CSS 全删、.modal-box 420→860/st-modal-panel 680→1360；②simplify-review 三视角并行（reuse/quality/perf）12 发现→修 9 挂账 3：**A1 本轮引入回归**（sel-all 补 sel-item 后 recSelectedIds 混入 null id→POST [null]，三查询加 [data-id] 守卫）、**A4 既有实锤**（编辑表单 display "" 回落 .fb-item .edit-form{display:none} 永展不开→block/none 显式切换）、**系统性交互悬空**（rev-perf：六组分页按钮挂 change 的 BUTTON 分支永不触发 + 弹窗挂 body 下 box 级委托不可达 → stats 弹窗内分页/全选/复选/批量删除（恒 disabled）/编辑/删除/保存全死）——ensureModal 重建弹窗级 click+change 委托（modalDelegateClick/Change/modalReload，删改后按宿主弹窗刷新）+主列表分页移入 click+st-jump 死分支与 document 级监听退役、B6 stats 读侧 8 处裸 localStorage 统一 readIntLS、ab 复选框/分页容器/每页条数与 visit/stats 输入全面归一全局 sel-item/fb-pager/pg-size/pg-jump（56/64px→70px 统一）；挂账：五套分页器函数合一/st-modal 并入全局 modal 体系/updates 第三套收敛；③验证：node --check 4/4+静态断言 32/32+Edge headless fixture（admin.html 变体注入 fetch 桩+预种登录态自驱动 6 状态）**行为级 44 项断言浅/暗双皮肤全 PASS**（cpModal 860/visitModal 1000+返回列表 computed style radius/border/padding 与 adm-btn 基准全等/stTopModal 1360+弹窗内 pg-btn 分页/ab 页 adm-btn danger+fb-pager 分页/stats 主列表分页点击 page2 .on+2 行重渲染=死点击复活/rec 弹窗全选→删除选中（3）精确无 null 膨胀+batch 解禁+编辑 block 展开+esave 已保存链路）+HTTPS 线上漂移校验零漂移（live=改前基线全旧标记命中）；④**fleet 四步部署上线**（fleet-master 密钥=LB 指点 P:\Program Files (x86)\EasySSH\keys\fleet-master-id_rsa；部署脚本首版 PS5.1 splatting 异常作废改内联逐步执行）：备份 /root/bak-jmail-admbtn-20261209195652→scp /tmp 原子 mv→chown www:www+644→双端 sha256 四文件逐一全等（admin 2e26e5e5…89ef9f7/ab aa324919…d8d536f/st 7117afcd…6777fd0/vi c5f807d6…6d2a79c）+**线上公网终验 18/18 全绿**（三新戳可达/弹宽 860/1000/1360/返回列表 adm-btn/abev 与 pg-cur 实码零残留，两初报 FAIL 为注释文本误报去注释复核归零）；池 163 条（R-018 完成发布，017 为并行鸿蒙线占用）；**website 改动未提交（待 LB 指示入库）** | lead |
| 2026-12-09 | v3.16 | **本会话三批改动入库双仓推送成功（LB 指令「入库」）**：commit **0d3187f**（5 文件，+37/−12）——R-20261209-013 访客统计 TOP5 四卡一排+两按钮统一 / R-014 客户端统计三按钮统一 / R-015 全部 11 处分页器每页条数记忆补齐（website/admin.html+ab/stats/visit 三 JS 三戳齐升 g/h/i）+ §4 LB 称呼锚定行 + §6/§7 R-013~015 台账（v3.13~v3.15）。推送：GitHub EasySSHCN/Jmail f5f4b46..0d3187f main（首次 443 超时为瞬时抖动，直连恢复重推成功；7890 本地代理未运行已核实绕行）+ Gitee easyssh/Jmail 54cb865..0d3187f main 双仓同步；复核：GitHub contents API 404（私有仓未认证标准表现非推送失败）/Gitee raw admin.html 触发内容审查误判——均改 **git ls-remote 协议权威复核**：本地/origin/gitee 三线 HEAD 全等 0d3187f3…，git 内容寻址即证五文件 blob（AGENTS 00bd08dc…/admin 8de6ac91→8deac691…/ab 11b4f28c…/stats 91c4bf32…/visit 92689e11…）双仓逐字节一致。工作树余量为其他会话改动（android/harmony/core 移动端线等），零触碰 | lead |
| 2026-12-10 | v3.19 | **M2-W3 移动端四语言 + 品牌区双态对齐 · v0.6.0 全渠道发布（LB 指令两需求，goal 自主闭环）**：①四语言——Android values-ko 157 键×4+AppLanguage 枚举+wrapLocale+设置页语言行；鸿蒙 ko_KR 63 键×4+AppScope+LocalePrefs+setAppPreferredLanguage+半模态；英韩文长度适配双端修补；②品牌区对齐 Windows——logo_plate 双态切图（drawable-night/dark·media）+Jmail 拆字四色，鸿蒙空态「已同步」绿点修正（LB 反馈①②）；③simplify-review 三视角 11 项修 10+GLM-5.4 终审 3 必改全落地；④双真机内测 17 项全 PASS（通道监管 v3 合规+真 lead 批复追认）；⑤v0.6.0 发布——四处 bump PASS/合规自检/三产物 exe 20.66MB bbd763f9…680b9（脱敏 Latin1 patch 12 处+冒烟）/apk 59.85MB/hap 38.05MB/latest.json/官网部署/GitHub+Gitee Release/tag；池收口 R-20261210-001/002（165 条）；⑥DSH 自动化补齐——新建「Jmail 需求池巡检」10:20（schedule-0296c12d）+「Jmail 版本发布」14:00（schedule-d525082f）对标 EasySSH/EasyRDP；报告 docs/m2w-v060-report.md；**教训四枚**：PE patch 禁 ASCII 有损编码须 Latin1/cargo hardlink 双名陷阱（写坏一个名=双损，须双删+清 fingerprint 强制真链接）/fat LTO 单线程 15-40 分钟勿误杀/PS5.1 管道调 ps1 stderr 假绿改 -File+日志重定向 | lead |
| 2026-12-10 | v3.20 | **v0.7.0 需求池全量收口版（LB 17:00 指令全自主闭环）**：①池 165 条全量终态（148 完成发布/17 已关闭/非终态 0）——15 条处置（R-012 在线升级/R-004 updater/R-017 鸿蒙NAPI→完成发布回写 v0.6.0；R-073 jmail.vip 按钮实修；R-104 ADR v0.2c/R-105 口径维持/R-107 哈希核对→关闭；8 历史记录收口；R-100 复审归一）；②jmail.vip .theme-btn 样式——首修选择器 .site-nav .theme-btn 空转经独立复审抓出→二修 .header-inner .theme-btn+四页戳 20261210b 线上生效；③新增受控回写工具 scripts/pool-status-update.ps1（备份/幂等/白名单/早退/读回校验；踩坑沉淀：PS 变量名大小写不敏感致 \/\ 覆盖、PS5.1 无三元）；④复审：v070-audit 独立子代理 6 P0 全返工闭环（含安全语义写反纠正/README 12→15 条/池 status-history 断裂归一）；⑤v0.7.0 三产物 exe 20,663,296B c83328b1…、apk 59,849,110B 79148177…、hap 38,045,107B ddd86de8…；官网本地 20 文件就绪（网站线 v070-website，缓存戳统一 20261218） | lead |
| 2026-12-11 | v3.21 | **M3-W5 移动端 22 条能力补齐（v0.8.0 候选；14:00 定时发布会话 session-68ae28c2）**：三路只读审计（鸿蒙/Android/core+门禁）定位「门禁假绿 + 骨架当成品发」根因 → 四线并行实现：鸿蒙 CredentialVault（Asset Store+Preferences 降级）贯通三处 init、反钓鱼三态横幅、附件系统打开、stopIdle 收口+冷启恢复、通知按 threadId、诊断包打码、隐私门+应用锁显式挂起、compatibleSdkVersion 5.0.0(12) 产物 minAPIVersion=12；Android 图片代理内联 data:（恒断网）、隐私门禁四道、草稿箱改读 core 草稿表+update_draft、规则页+标签稍后默认可达、身份签名 CRUD、通知 Action 与 send_failed/security 真生产；core 草稿 FFI/收信窗口 SINCE 生效（修 first_uid_since trait 转发缺失）/SMTP 无 SIZE 25MB 拦截/标签归属校验/POP3 客户端+同步引擎/OAuth2 PKCE+刷新/XOAUTH2；门禁矩阵重写 39 项（per-ABI ≤30MB+注释剔除防假绿）并接入构建与发布链、绑定双签 fail-closed。验证：cargo test --workspace 407/0/2、Android 51 单测绿 + per-ABI release 25.01/19.87MB、鸿蒙 clean signed HAP versionCode 9。**发版权按并发裁定交 6760969b：tag/Release/latest.json/官网/池回写本会话未执行**；新增 docs/m3w-v080-impl-report.md + releases/v0.8.0/COMPLIANCE-CHECK.md + ADR v0.3a + 隐私政策 v1.1 | lead |
| 2026-12-12 | v0.8.2 发布 | **验证收口版（无用户可见新功能）**：5 条 pendingIds 闭环（含 R-006 29 分 42 秒实测）+ debug 明文开关修复；门禁 422/0 + 矩阵 29/29；三端 exe/APK×2/HAP 归档 + 官网 21 文件部署零差异 + 双仓 tag v0.8.2 同源 + GitHub/Gitee 各 5 附件；池待处理清零 | lead（schedule-d525082f） |

## 真机测试执行安排（LB 2026-12-10 14:15 授权，lead 落账）

1. **已批准**：Jmail 移动端真机测试窗口已获 LB 授权，无需重复申请审批。
2. **窗口**：CH-A（Mate40 Pro 安卓侧）等 EasyRDP 的 CH-A 释放后 ≤1h 接续；CH-B（Mate60 Pro 鸿蒙侧）等 EasyRDP 的 CH-B 释放后 ≤1h 接续。开工前先读《工作区根/真机通道监管.md》占用表确认上一棒已释放（有释放行再开）。
3. **通道命令**：CH-A `adb -s <LAN_HOST_A>:5555`；CH-B `hdc tconn <LAN_HOST_B>:38735`（端口已更新，旧 38847 作废）。
4. **执行内容**：按本项目移动端测试文档跑真机冒烟（install→am start/aa start→四语言切换/品牌区/空态截图→logcat/hilog），完成后把结果写进监管台账申请区，并**立即追加 `[Jmail移动端线+HH:mm] 释放 CH-x` 行**（单通道先完成先释放）。
5. **红线**（LB 指令）：禁止手机端 APP 连接本机桌面 <LAN_HOST_X>；RDP 类测试只许连 <LAN_HOST_RDP>:3389；出现 .25 连接尝试即违规裁撤上报。

## 测试收尾规范（LB 永久规定，2026-12-10 14:26，每次真机测试结束必须执行）

1. **退出测试 APP 返回桌面**：Android —— `adb -s <LAN_HOST_A>:5555 shell am force-stop <包名>`，再 `adb ... shell input keyevent KEYCODE_HOME`；鸿蒙 —— `hdc tconn <LAN_HOST_B>:38735` 后 `hdc shell aa force-stop <bundleName>`，回桌面。
2. **清除测试数据**：Android —— `adb ... shell pm clear <包名>`；鸿蒙 —— `hdc ... shell bm clean -n <bundleName>`。
3. **保留干净的 APP 在真机上供 LB 使用**——不得卸载，只清数据；LB 打开即为首次运行状态。
4. 缺任何一步视为违规，lead 巡检发现可裁撤占用并要求补做收尾。

## 构建产物保护红线（lead 2026-12-10 15:25 排查结论，立即生效）

**背景**：Jmail 
eleases/、	arget/、uild/ 均在 .gitignore 忽略列表（git check-ignore 确认）。任何在此工作树执行 git clean -fdx（或 -fdX）都会**整体删除** releases 归档与全部构建输出——这正是 2026-12-10 15:16 前后 v0.6.0 三产物丢失的最可能机制（releases/v0.6.0 的 exe/apk/hap 文件 mtime 15:17–15:19 为事后从官网重下恢复）。

**红线**：
1. **禁止在本仓库执行 git clean -x / git clean -X / git clean -fdx / git clean -fdX**——会删除不可恢复的发布归档。等价清理需求用 git clean -fd（只删未跟踪非忽略文件）或明确列出目标路径逐个删除。
2. 
eleases/ 是发布归档（官网下载源），**任何情况下不得删除/清空**；如需清理旧版本，先在 
eleases-backup/（或云归档）留副本。
3. 构建脚本清理后重建时，输出目录必须用 -ErrorAction SilentlyContinue + 先备份再清，禁止裸 Remove-Item -Recurse 指向 releases。
4. 发现产物缺失：先从 jmail.cn 官网下载恢复 + SHA256SUMS 校验，再报告 lead 记录，不要静默重建。
5. 违规删除 releases/ 或构建输出 → lead 记违规并上报 LB。

## 通道申请与批复的 Pull 兜底约定（lead 2026-12-10 18:20，应对会话繁忙时通知排队）

1. **开工前必查**：每次准备真机测试前，先执行 coord_status 查看自己申请的实时状态（active=已批可直接开工；pending=排队中；released=已结束），并读《真机通道监管.md》申请区自己行的批复列。
2. **不依赖提醒**：lead 的直投通知可能因你会话繁忙而排队延迟——**coord 队列与台账批复列才是权威**，看到 active 即视为已批，按批复约束开工，无需等提醒。
3. **主动释放**：完成/放弃窗口时立即 coord_release + 台账追加释放行，让下一顺位会话能及时看到。
4. **回报**：进度与阻塞写台账申请区（一行摘要），lead 每 10 分钟巡检读取。

## 申请后必须发提醒（LB 2026-12-10 18:26 批准）

提交通道申请（coord_apply 或台账登记）后，**立即**用 schedule_create 给 lead 发一条提醒（target="session:session-c9c73972-aa41-4a2c-9509-f4d4dce860fc"，一次性 rrule，现在+1分钟），内容模板：
`
【通道申请提醒】lead 请批：req-<id> / 台账行 [项目+HH:mm] / 通道 CH-x / 用途 / 预计时长 / 产物版本+SHA
`
- 提醒即时到达 lead（不等 10 分钟巡检），**不发则最长等 10 分钟**；
- lead 批复后会直投通知你（若你正忙可能在队列中——同时以 coord 状态 + 台账批复为准，见上节 Pull 兜底）。

## 测试窗口进度心跳（lead 2026-12-10 18:30，应对"黑屏卡死浪费通道"）

1. **每 5 分钟一行**：窗口内每 5 分钟在台账申请区追加一行进度（[项目+HH:mm] 进行中：<当前步骤/现象>），哪怕"卡住了"也要写（写"黑屏 P0，正在裁剪"也是进度）。
2. **判定**：连续 10 分钟无进度行 + lead 实测画面无变化 → lead 直投询问；确认卡死 → 立即 release 让位，缺陷转项目侧。
3. **自觉优先**：发现测试卡死/黑屏/P0 时**立即收尾释放**（参考 EasyRDP 2026-12-10 18:27 正确处理），不占用窗口等修复。
4. **画面静止也算信息**：若画面长时间不变（黑屏、停在启动图），立即在台账写明现象并判断 app 进程是否活着（db shell ps -A | grep <包名>），据此决定继续/放弃。

## 测试中截图自检（lead 2026-12-10 18:32，修正：EasyRDP 黑屏事件非自主发现，是 LB 询问后才发现）

1. **每个关键步骤后必须截图并存到 PC 侧**（db exec-out screencap -p > step-N.png / hdc shell snapshot_display），**并检查截图**（文件大小异常/黑屏纯色即异常）。
2. **每 2 分钟至少截一次屏**做"活性检查"：画面与上次完全相同（哈希一致）且进程在 → 立即判定疑似卡死，写入台账并决定放弃/继续。
3. **不要凭"进程活着/无 crash 日志"判断正常**——黑屏卡死时进程照样活着、日志干净（EasyRDP 2026-12-10 18:27 实证：App 进程活、画面停启动图、3389 从未建立、无 native crash）。
4. **发现卡死的处置**：立即在台账写现象（截图路径+进程状态+连接状态）→ coord_release 让位 → 缺陷转项目侧修复；不要占用窗口等修复。
## 工作纪律（LB 2026-12-11 21:12 下达，长期有效）

1. **按方案持续推进不中断**：以 docs/01-产品方案.md / 需求池 / 本文件为准；不等 LEAD、不等通道、不等审批就整段停摆——凡"不需要真机/外部确认"的（代码、构建、单测、文档、方案核对）先做掉；需真机/审批的提交申请后继续做别的。
2. **优先派子代理并行**：实现、测试、审计、构建、文档、调研一律先派子代理；互不依赖的任务同时派（改 A 模块 / 改 B 模块 / 补测试 / 写文档并行）。brief 写清目标、约束、验收判据、产物路径，并要求子代理自己读本文件与技能目录。
3. **主会话只调度、不下场**：只做拆任务、派活、收结果、对 LEAD 汇报、做决策；不自己开长命令（gradle/cargo 十分钟级构建）占住主线。判据：LEAD 发消息应能在 1–2 分钟内回。
4. **与 LEAD 沟通点对点**：结论/进度/卡点/申请/回执一律 roadcast_sessions 直投 LEAD session-60ba8979-3a80-4db5-931e-87fc498d728f；会话间不共享上下文，写在自己会话里的总结 LEAD 看不到。格式：状态 + 证据一行（路径/时间戳/hash）+ 是否释放/阻塞。不要用定时任务延迟投递代替即时回复。

> 教训来源（2026-12-11 整晚）：瓶颈不是通道与算力，而是主会话被具体任务占满（连做 3 次 so 重建、多次 APK 重打）+ 汇报回路不通（LEAD 要靠 LB 截图才知道设备没动）。历史事故另见 §6 与 docs/m2w-v080-release-report.md §8.3。
## 真机收尾第 4 步（LB 2026-12-12 定，硬规则）

**同一台真机、同一个项目，只允许同时存在一个 APP。**

- 装 debug 包测试前，**先卸载 release 包**（`adb uninstall` / `hdc uninstall`）；测完收尾时把 release 装回。
- 收尾回读判据增加第 4 步：**`pm list packages | grep jmail` / `bm dump -a | grep jmail` 必须只命中一个包**。
- 事故记录：2026-12-12 CH-A 与 CH-B 上各留了 `cn.jmail.app` + `cn.jmail.app.debug` 两个包，被 LB 亲自卸载并纠正。
## Compose 无障碍修法（2026-12-12 真机验证，v0.8.1）

**结论：`contentDescription` 必须挂在「可点击 item 的 modifier」上，只挂 `icon` 不生效。**

### 证据（v0.8.1 CH-A 实测 dump 原文）
```
修复前：text='设置' bounds=[0,0][0,0] clickable=false   ← 点不进设置页
修复后：text='设置' bounds=[0,0][0,0] clickable=false   ← label 文本节点仍为 0（正常）
        desc='设置' bounds=[784,2136][1152,2256]         ← 挂在 item 上的语义节点有真实 bounds
行为：input tap 968 2196（desc 节点中心）→ 成功进入设置页
```

### 为什么
Material3 `NavigationBarItem` 的 label 与 icon 在无障碍树里被**语义合并**，坐标挂到合并后的可点击节点上。只给 `icon` 设 `contentDescription` 时，语义仍归到 icon，item 本身拿不到 bounds。

### 正确写法
```kotlin
val labelSettings = stringResource(R.string.tab_settings)   // 先在 @Composable 作用域取值
NavigationBarItem(
    icon = { Icon(Icons.Filled.Settings, contentDescription = labelSettings) },
    label = { Text(labelSettings) },
    modifier = Modifier
        .testTag("tab_settings")
        .semantics { contentDescription = labelSettings },  // ★ 关键：挂在 item 上
)
```
注意：`semantics {}` 内**不能调用 `@Composable`**（`stringResource` 会编译失败），必须先取变量。

### 判据设计建议（供 rubric 用）
无障碍判据应验「**可点击节点的 bounds 非零 + 行为可达**」，**不要验"文本节点 bounds 非零"**——后者在当前 Compose 实现下做不到，且不是缺陷。
## 真机自动化铁律（2026-12-12 定，与 EasyRDP 同一条规则）

**任何真机脚本：每击前先判屏，每击后验证屏已切换。**

### 为什么（v0.8.1 事故）
我在 CH-A 上连续三窗"点不进"某些控件，一度怀疑是 App 缺陷（阻断级 UX）。实际根因两处：
1. **按固定顺序点、不校验页面状态**：首启是"通知权限弹窗"，我的脚本第一击就去找"同意并继续"（此时屏上根本没有）→ 没点中；点完"允许"进入隐私门后，脚本已走完，**漏掉第二击** → 一直停在隐私门。
2. **点错节点**：文本节点 `clickable=false`，可点击的是**父级 View**。

### 正确做法（三步法）
```
1) dump → 判断当前屏（有哪些关键文案）
2) 按屏选目标 → 若目标是文本节点，向上找第一个 clickable=true 的祖先 → 点其 bounds 中心
3) 点后立即 dump → 比对首屏文案是否变化；未变则重试一次；两次都未变 → 记录"点击无效"并截图
```

### 节点选取规则
- 优先点 `clickable=true` 的节点
- 若目标只有文本：`$n.ParentNode` 向上遍历到 `clickable='true'`，用它的 bounds
- Compose `NavigationBarItem` 的坐标在**带 contentDescription 的语义节点**上，不在 label 文本节点上（见上节"Compose 无障碍修法"）

### 事故记录
2026-12-12 04:52–05:05 窗：因上述原因，我误报"隐私门点不动"为可能的阻断级缺陷，实际 `JmailApp.kt:820` 的 `onClick` 实现完整、点父级容器 (842,1476) 一次过门。
## 证据文件判据（2026-12-12 LEAD 采纳，通用）

**「有证据文件」的判定必须同时满足三条：存在 + 非空 + 正文含判据关键字。**

### 为什么（v0.8.1 事故）
`docs/evidence/v081-harmony-coldstart-hilog.txt` 是 **0 字节**（`grep` 无命中即空输出）。它无法区分"跑了且 0 命中"与"根本没跑"——**空文件不能当证据**。审核以此判 P5（低），我据此把 notes 改为"结论以截图 + 进程存活为据"。

### 落地规则
| 证据类型 | 必须包含 |
|---|---|
| 命令输出类（log/txt） | 命令原文 + 退出码 + 命中计数（哪怕为 0，也要有 `grep -c` 的输出数字） |
| 截图类（png/jpeg） | 实际像素尺寸 > 0，且能从图中辨认判据对象（不能是同 sha 的全黑图） |
| 哈希类 | 完整 sha256 + 字节数 + mtime 三件套 |
| JSON 类 | `ConvertFrom-Json` / `jq` 可解析 + 关键字段回读值 |

**反例**：`hilog > file.txt` 且 0 命中 → 空文件 → 不合格。正确做法：`hilog | grep -icE 'panic|...' > file.txt`（写出计数 0）或附 `echo "exit=$?" >> file.txt`。

## 方案条款分母判据（2026-12-12 LEAD 采纳）

**§2.1 功能矩阵中"复合格"（一格含多项子要求）的计数规则，必须写进方案表注，由表注决定分母（M2=26 / M3=27）。**

### 为什么
`docs/01-产品方案.md` §2.1 `:70`「后台收信」一格含"前台服务 + 周期同步 + **厂商推送**"三项子要求。
- 若按 1 格计 → 分母 26（M2）
- 若把厂商推送单列 → 分母 27

两种算法都能自圆其说，**口径悬空会让每次核对得出不同结果**。v0.8.1 采用：**推送/Push Kit 显式计入分母并判 D 档**（分母 26/27），因为方案原文该格明标 ✅，且无 0.8.x 映射可"范围移出"。

### 落地规则
- 任何"完成率"引用必须同时给出**分母 + 计数规则出处**
- 复合格若拆计，拆分依据须写进 §2.1 表注
- **不允许只报百分比不报分母**
## PowerShell 脚本编码铁律（2026-12-12，代价惨重）

**含中文的 `.ps1` 必须存为 UTF-8 with BOM。PowerShell 5.1 靠 BOM 识别编码，无 BOM 会按系统 ANSI（简中环境=GBK）解码，中文字符串在脚本加载时就已损坏。**

### 今晚的代价
`scripts/deploy-v081.ps1` 因无 BOM，中文三行判据输出成 `绾夸笂 version=...`（"线上"的 GBK 误解码）。我先后用字符串替换改脚本 3 次，每次都因为同样的原因把文件写坏，浪费数轮。
更早还有多次「改完脚本跑起来解析报错」其实都是这个根因。

### 正确做法
```powershell
# 写含中文的 .ps1（$true = 带 BOM）
[System.IO.File]::WriteAllText($path, $content, (New-Object System.Text.UTF8Encoding($true)))

# 校验
$b = [System.IO.File]::ReadAllBytes($path)
($b[0] -eq 0xEF -and $b[1] -eq 0xBB -and $b[2] -eq 0xBF)   # 应为 True
```

### 附带两条
1. **不要在 PowerShell 命令行里内联中文字符串做替换** —— 参数传递链路也会损坏中文；改用 write 工具整文件写入
2. **脚本若必须跨 shell 可读，判据输出可考虑英文**（如 `online version=` 而非 `线上 version=`），降低对终端编码的依赖
## 真机点击解析默认规则（2026-12-12 定，与 EasyRDP cha-connect.ps1 同类问题共用）

**默认规则：目标节点自身 `clickable='true'` 时，点它自己的 bounds 中心；只有自身不可点，才向上找最近的 clickable 祖先。**

### 为什么（v0.8.1 CH-A 事故，2026-12-12 05:59 窗）
系统通知权限弹窗，「允许」点 6 次全无效。dump 原文：
```
ALLOW   class=android.widget.Button         clickable=true   bounds=[589,2184][1068,2256]   <= 自身可点
parent3 class=android.widget.RelativeLayout clickable=true   bounds=[0,667][1152,2256]      <= 我的脚本爬到了这个
```
原实现从"向上找第一个 clickable 祖先"起跳，命中弹窗容器 `RelativeLayout`，点其中心 `(576,1461)`，落在弹窗空白区 —— 6 次全打空。

**同一个坑 EasyRDP 的 `cha-connect.ps1` 也踩过**，属通用缺陷，不是某个项目特有。

### 实现（`scripts/adb-ui.ps1` 的 `ResolveTappable`）
```
1. target.clickable=='true' && enabled!='false'  -> 用 target
2. 否则向上找最近 clickable 祖先（上限 8 层）
3. 都不满足 -> 打印 "not tappable"，不猜坐标
```
并且每次点击打印 `via self` / `via ancestor+N`，便于下次一眼看出走了哪条分支。

### 附带一条：首启流程要"按屏推进"，不要固定顺序
`PassOnboarding()` 的写法：每轮先 dump 看当前屏有哪些按钮（允许/禁止/同意并继续/稍后），有就点，没有再判定到达目标页。固定顺序点会在"系统弹窗插队"时错位——这也是 2026-12-12 另一处事故（隐私门漏点第二击）的根因。
## 长脚本执行的输出纪律（2026-12-12，心跳误判教训）

**跑真机/长时脚本时，不要把输出接进 `| Select-String ... | Select-Object` 再丢后台。**

### 为什么
2026-12-12 第 8 窗跑到一半，LEAD 发来心跳询问「日志停在 onboarding head 已 90 秒无新行，卡在哪一步？」——实际脚本一直在正常推进（装包、过三屏、填表），只是我把命令写成了：
```powershell
& $exe -File run-five-actions-test.ps1 2>&1 | Select-String -Pattern 'verify OK|...' | Select-Object -First 40
```
**管道会缓冲**：上游还在跑，下游 `Select-Object -First N` 已满足即断开，中间输出既没实时显示、也没写进日志文件。

### 正确做法
```powershell
# 1) 脚本内部自己写日志文件（本次脚本已实现：$script:lines + SaveLog）
# 2) 外部运行时不加过滤，让它自然输出
& $exe -File run-five-actions-test.ps1 -KeepInstalled

# 3) 要事后筛选，读日志文件，不要筛管道
Get-Content .\docs\evidence\pending-merge\<the-log>.log | Select-String 'verify (OK|FAIL)'
```
**判据**：跑长脚本前先问自己「如果 LEAD 90 秒后问我卡在哪，我能立刻回答吗？答不上就说明输出通道是坏的。」
## 工具默认命令集 ≠ 被测客户端命令面（2026-12-12，mock IMAP 教训）

**用第三方库验证自建服务时，库的默认调用路径可能不等于真实客户端的调用路径。**

### 事故
我用 Python `imaplib` 验证 mock IMAP「协议完整」并据此宣布"mock 无罪"。但：
- `imaplib.fetch()` → 发 `FETCH ...`（无前缀）
- `imaplib.uid('fetch')` → 才发 `UID FETCH ...`

**而 Jmail 全程使用 UID 语义**（`core/crates/jmail-protocol/src/imap.rs` L423/456/792/661）。所以我用 imaplib 测到的"全通过"，**根本没碰过 UID 路径**。mock 把 `UID FETCH 1:3` 的 UID 集合当 seq 集合用，客户端拿不到可用数据 → 界面显示"此文件夹暂无邮件"。

**这个误判让排查方向偏了两轮**（先怀疑 App 早退，后怀疑脚本）。

### 规则
- 验证自建服务时，**先读被测客户端的源码，列出它真实发送的命令面**
- 用**原始 socket 逐条构造**那些命令，而不是用库的便捷 API
- 库的"全通过"只能证明"库覆盖的那部分"通过

### 自检问句
「我这个测试，走的是被测客户端真实使用的 API/命令路径，还是测试库的默认路径？」
## 排查顺序：先查「功能是否启用」，再查「事件怎么没到」（2026-12-12，Jmail F5 教训）

### 事故
Jmail 真机测试中 `adb shell input keyevent 131`（F5）无法触发同步。我列了三种可能：Compose 未捕获合成键盘事件 / 路由判断不符 / 焦点未落在根节点——**全错**。

真实原因（第 6 次查代码才找到）：`JmailApp.kt:346`
```kotlin
if (!desktopEq) return@handler false
```
而 `desktopEq`（`DesktopEq.kt:19-23`）检测的是"物理键盘/2in1 接入"，**手机没有物理键盘 → 一律 false → 所有快捷键被主动拒绝**。

### 规则
排查"操作没反应"时，顺序应是：
1. **该功能在当前环境下是否启用**（守卫条件、feature flag、设备能力判定）
2. 是否有前置状态要求（路由、权限、登录、同意）
3. 事件/输入是否到达
4. 到达后是否被拒

**我直接跳到第 3 步，跳过了 1 和 2，浪费两个窗口。**

### 自检问句
「这个按钮/快捷键/手势，在当前设备与状态下，代码里有哪几道门要过？我怎么证明这几道门都开了？」
## 等待式真机窗口：必须保活 adb reverse（2026-12-12，Jmail 白等一轮）

### 事故
Jmail 用 20 分钟等待式窗口验证 WorkManager 周期同步（15 分钟一轮）。流程：建 `adb reverse tcp:1143` → 建账户出 4 封 → 点星标 → 切后台 HOME → 静置等待。
**等待中途 `reverse --list` 变空**（掉线），导致 WorkManager 若运行则连接失败，`UID STORE` 永远上不来。整轮白等。

### 规则
1. **建 reverse 后必须定期复查**（本窗只在开始建了一次，50 分钟后才发现掉了）
2. 等待型窗口的循环里应包含：`reverse --list` 校验 + 掉线立即重建 + **重置等待计时**（掉线期间的同步必然失败，不能算数）
3. 掉线原因未定性（切后台清理 / 设备休眠 / 其他会话 adb 操作），**不要假设一次建立就永久有效**
4. 更可靠的做法：让被测 App 直连本机可达地址，而不是依赖 adb reverse（需要 App 支持配置，或改 hosts/网络）

### 自检问句
「我这个窗口里，被测端到测试服务端的通路，会不会在我等待的时候自己断掉？我多久检查一次？」
## 共用真机：脚本必须先校验前台包名（2026-12-12 事故）

### 事故
Jmail 的五动作脚本 `run-five-actions-test.ps1` 假设"设备前台就是 Jmail"，从未校验包名。
真机测试时前台实际是 **EasyRDP**，脚本照样按坐标点击，把 EasyRDP 当成 Jmail 操作了一通：

```
after submit: EasyRDP / EasyRDP / v0.7.0+b12130 / 暂无连接 / ＋ / 🔗 连接
fields: email=False imap=False port=False pass=False
```

### 规则（任何自动化脚本，共用设备时必须遵守）
1. **操作前断言前台包名** —— `dumpsys activity activities | grep mResumedActivity` 必须含目标包名
2. **不符则先 `am start` 拉起，再断言一次**
3. **仍不符就抛错中止**，绝不带着错误前台继续点坐标
4. 日志里记录断言结果（前后各一次），便于事后追责

### 已实现
`scripts/run-five-actions-test.ps1` 现含两处断言（`$Pkg = "cn.jmail.app.debug"`）：
- L71 `=== 2b. assert foreground package ===`（启动前，记录 + 必要时 force-stop）
- L87 `foreground after launch:`（启动后，不符则 `throw "foreground-mismatch: refusing to operate on another app"`）

### 自检问句
「我这个脚本，怎么知道眼前的界面是我要测的那个 App？别的会话刚把别的 App 拉到前台，我怎么办？」
## 共用真机：禁用 `adb reverse --remove-all`（2026-12-12，Jmail 白等一轮的真因）

### 事故
Jmail 用 20 分钟等待式窗口验证 WorkManager 周期同步。等待到第 10 分钟时，`reverse --list` 变空 —— 我最初归因为"系统清理 / 设备休眠"。

**真因（LEAD 查证）：另一个会话在同一台设备上执行了 `adb reverse --remove-all`**，把所有人的反向隧道一起清掉了（包括我的 `tcp:1143`）。

后果：WorkManager 若在掉线期间跑过，会因连不上 mock 而失败；整轮窗口作废，无法判定任何一边。

### 规则（共用设备时必须遵守）
1. **绝不使用 `adb reverse --remove-all`** —— 它清的是**整台设备所有会话**的隧道
2. 只删自己建立的端口：`adb reverse --remove tcp:<自己的端口>`
3. 建隧道后**定期校验** `reverse --list`，掉线立即重建并**重置等待计时**
4. 收尾时也只删自己的端口，不碰别人的

### 已实现
`scripts/run-five-actions-test.ps1` 收尾段已改为：
```powershell
& $Adb -s $Serial reverse --remove ("tcp:{0}" -f $ImapPort)
```

### 自检问句
「我这个清理命令，只会动我自己的东西吗？会不会把别人的现场一起清掉？」
## 四条真机操作红线（2026-12-12 通道冲突事故后，LEAD 强制要求）

**事故**：08:47 窗口被 LEAD 收回并转给 EasyRDP（08:50–09:02）。我 08:50 之后仍对 CH-A 做设备操作，且脚本未校验前台包名，点击落在 **EasyRDP 界面**上 → 认定「**已收回后继续占用 + 跨应用误操作**」两项违规，记违规一次。

### 红线（缺一不许上设备）
1. **每条 adb 命令前**先 `dumpsys window | grep mCurrentFocus` 断言前台包名 == 目标包；不符**立即中止并退出**，不得继续点击
2. `input tap/swipe/keyevent` **统一走封装函数**，函数内部做上述断言；**禁止裸调 input**
3. 脚本启动时校验：`pm list packages` 中目标包唯一 + `dumpsys package` 的 versionName 与待测版本一致
4. 窗口被收回/到期后，脚本必须有**看门狗**：超过批准窗口时间即自行终止

### 实现
`scripts/adb-guard.ps1` 提供 `AdbGuard` 类与 `New-AdbGuard` 工厂：
```powershell
. ./scripts/adb-guard.ps1
$g = New-AdbGuard -Serial $S -Adb $Adb -Pkg 'cn.jmail.app.debug' `
                  -ExpectedVersion '0.8.1-cn' -WindowEnd (Get-Date '09:25:00')
$g.Tap(576, 396)        # 自动断言前台
$g.Swipe(576,500,576,1900,300)
$g.Key(3)
$g.Shell('uiautomator dump /sdcard/x.xml')
```
已实测：看门狗拦截 `WATCHDOG: window expired at 09:24:35 - refusing further device operations`；前台不符拦截 `ABORT (test): foreground is not cn.jmail.app.debug`。

### 自检问句
「我现在执行的这条 adb 命令，凭什么确定眼前的界面是我要测的 App？如果窗口已经被收回，我的脚本知道吗？」
## 否定性结论必须双方式确认（2026-12-12，R-005 误判教训）

### 事故
Jmail R-005「阅读页附件条」取证前，我用一条 grep 搜 `attachments`，看到 Android 侧只有 `ComposeScreen.kt`（撰写页），就向 LEAD 报告「**阅读页附件条未实现**」，并建议开一条新需求。

**实际它实现了**：
```
AttachmentBar.kt:54   * 数据源 = MessageRecord.attachments（core 已下发 id/filename/mimeType/size/isInline）
AttachmentBar.kt:63   fun MessageAttachmentBar(...)          ← 245 行的完整组件
AttachmentBar.kt:140  read_attachments_title = "附件 · N"
AttachmentBar.kt:185  read_attachment_open = "下载并打开"
AttachmentBar.kt:195  read_attachment_save = "另存为"
ReadScreen.kt:201     if (m.hasAttachments && m.attachments.isEmpty())
ReadScreen.kt:701     if (record.attachments.isNotEmpty()) { MessageAttachmentBar(...) }
```

### 为什么搜漏
搜索模式带了不必要的限定（`\.attachments` 要求前面有点），且**从未按文件名扫过 `*Attachment*`**。

### 规则：任何"未实现 / 不存在 / 无此代码"的结论，必须两种方式都确认
1. **按目录/文件名扫描**：`Get-ChildItem -Recurse -Filter '*Attachment*'`、`'*Bar*'`、`'*Screen*'`
2. **宽松关键词检索**：不加前缀限定的 `attachments`（不是 `\.attachments`）
3. **任一种命中，即推翻否定结论**

### 为什么这条比"误判通过"更严重
- 误判「通过」→ 上线后被发现 → 可修
- 误判「未实现」→ 开发去实现一个**已有功能** → 重复劳动 + 可能覆盖正确实现 + 团队对探针信任度下降

### 自检问句
「我说'没有'之前，是按文件名找过一遍，还是只 grep 了一个可能写得太窄的关键词？」
## 证据口径：「看起来等价」的观测不能替代真实路径（2026-12-12 第三次同类错误）

### 事故
R-005 附件条真机验证失败。我用 Rust 测试证明 `extract_attachments` 能提取附件——但喂的数据是 `build_raw()` 生成的**完整邮件**（含 `Content-Type: multipart/mixed` 头）。而真实 IMAP 路径拿到的是 `BODY[TEXT]`——**只有 body 段**。两条路径的数据不同，所以一边成功、一边失败，我却把两者当成同一份证据，差点误报 App 缺陷。

真因：`mock_imap.py` 的 `handle_uid_fetch()` 对 `BODY.PEEK[TEXT]` 返回 `m["body"]`（纯文本字段），而非邮件的 body 段。

### 规则
做对照验证时，**输入必须从被测路径实际取回**，不能用手工构造的"看起来一样"的数据。

### 具体做法
1. 先用原始 socket 从服务端**真实取一次**（如 `UID FETCH 4 (BODY.PEEK[TEXT])` 拿到 1073 字节）
2. 把这**真实字节**落盘
3. 再用这落盘的字节喂给待验证函数
4. 结论里注明「数据源 = 真实 XXX」

### 反面例子（本项目的真实足迹）
| 验证 | 用的数据 | 是否真实路径 | 结果 |
|---|---|---|---|
| Rust 测试 ↔ extract_attachments | `build_raw()` 完整邮件 | ❌ | 通过，但与线上不一致 |
| **修正后**：Rust 测试 ↔ extract_attachments | **真实 BODY[TEXT] 1073 字节** | ✅ | 通过，与线上一致 |

### 自检问句
「我这个测试的输入，是从被测路径实际取的吗，还是我自己造的一份看起来一样的？」

---

## 附：本项目的三次同类错误（都是"不可靠观测 → 错误结论"）

| # | 表现 | 根因 |
|---|---|---|
| 1 | 「阅读页附件条未实现」 | grep 加多余前缀，没按文件名扫 `*Attachment*` |
| 2 | 「邮件头有双换行」 | PowerShell 渲染假象，没看 hex 字节 |
| 3 | 「R-005 疑 App 缺陷」 | Rust 测试用完整邮件，IMAP 路径用 BODY[TEXT] |

**共同点：用一个"看起来等价"的观测替代了真实路径，然后用它下结论。**
## 收尾前必须先停监控脚本（2026-12-12，reverse 反复重建的真因）

### 事故
R-006 窗口收尾时我执行 `reverse --remove tcp:1143`，回读"空"就报告"已删除"。
但 LEAD 14:28 实测 `reverse --list` 仍有 `host-23 tcp:1143`。

**真因不是命令失效，是我的监控脚本还在跑**：

```
[14:25:17] ★ reverse rebuilt #1     ← 我 14:25:11 删除后，脚本保活循环 6 秒后重建
[14:28:20] ★ reverse rebuilt #2     ← LEAD 实测那一刻
[14:29:21] ★ reverse rebuilt #3
[14:30:21] VERDICT（脚本这时才结束）
```

`run-idle-check.ps1` 的保活循环只认自己的 `$deadline`，**不知道窗口已经提前结束**。我删一次它建一次。

### 规则
1. **收尾三步（顺序不可换）**：
   ①**停循环**：kill 所有监控脚本 / 后台 job / 保活循环
   ②**删 reverse**：`adb reverse --remove tcp:<端口>`
   ③**回读**：`adb reverse --list` 为空（建议等 5-10 秒再读一次，确认无重建）
   之后才做 pm clear / uninstall / coord_release（同样每步回读）
2. 监控脚本的保活循环应能在"外部要求提前结束"时退出（读一个 stop 标志文件）
3. `| Out-Null` 会同时吞掉 stdout 和 stderr —— **清理类命令不要 Out-Null，要留输出**

### 回读纪律（配合上一条）
```
pm clear          → 回读 dumpsys package
uninstall debug   → 回读 pm list packages（只 1 个）
恢复 release      → 回读 dumpsys package versionName
reverse --remove  → 回读 reverse --list（空）
coord_release     → 回读 coord_status（不是 active）
```
**每一条都要贴回读原文，不写"已删除/已释放"这种结论句。**

### 一句话记住
**「删了又出现」≠「命令无效」** —— 先看有没有别的进程在重建它（保活循环、watchdog、守护脚本）。
这与「状态类结论必须当场实测」同类：要取**进程/时间线级证据**，不能只看单次快照。

### 自检问句
「我清理的时候，还有谁在自动重建它？我删完验证过一次，但那个验证是在其他进程也在动的情况下做的吗？」
## 真机测试收尾：用 `teardown-verify.ps1` 做回读验证（工作区共享）

收尾不能只"执行了命令"就报完成——必须逐项回读并拿到 `TEARDOWN-RESULT=PASS`。

```powershell
# Android
powershell -NoProfile -File ..\scripts\teardown-verify.ps1 `
    -Platform android -Package cn.jmail.app.debug -ReversePorts 1143 `
    -ExpectForeground launcher -ClearData

# HarmonyOS
powershell -NoProfile -File ..\scripts\teardown-verify.ps1 `
    -Platform harmony -Package com.jmail.app -ExpectForeground desktop
```

**五项检查**：①前台是否为 launcher/桌面 ②`reverse --list`（隔 `-SettleSeconds` 秒**二次回读**，证明稳定而非瞬间）③包是否仍在 ④测试进程是否清零 ⑤`-ClearData` 时数据是否已清。

**输出**：一行一项 `[PASS]/[FAIL] <项> :: <证据原文>`，末行 `TEARDOWN-RESULT=PASS|FAIL`（exit 0/1）。

**配套**：`adb-guard.ps1` 管操作前（前台断言 + 看门狗），本脚本管操作后。两者配对使用。
### 收尾第 4 步：卸载 debug 必须回读 release（2026-12-12 事故）

`pm uninstall cn.jmail.app.debug` 之后，**release 包 `cn.jmail.app` 也可能一起消失**（本机 HarmonyOS 复现一次，19:11:18；logcat 无 PackageManager 卸载记录，**机制未明**）。

**所以收尾清单增一步**：卸载测试包之后，**必须**回读 release 是否还在：

```bash
# 卸载 debug 之后立刻执行
adb -s <serial> shell "pm list packages | grep -x 'package:cn.jmail.app'"
adb -s <serial> shell "dumpsys package cn.jmail.app | grep versionName"
# 期望：包在、版本号符合预期。不在 → 立即重装并报告事故
```

`teardown-verify.ps1 -AlsoRequireRelease cn.jmail.app` 已内置这项检查，但**不能只靠脚本参数**——手工收尾时也要查。

**教训层级**：这是「执行了动作 ≠ 结果达成」的第三次变体。前两次是（①coord_release 没提交 ②reverse 被保活循环重建），这次是「删 A 连带了 B」——**动作的作用域比预期大**。

## 真机通道交接纪律（LEAD 2026-12-13 02:47 定，夜间事故后补）

**事故**：CH-A 上同一会话两条申请顺序执行，第一路 02:37:12 释放、第二路 02:38 接手并在 02:37:29 重装 debug 包——把上一路**未收完的测试环境顶掉了**。不是两路并行驱动设备，而是「释放太急 + 接手太快」。

1. **「释放」只能在本路测试结束且收尾完成之后提交。** 释放即表示「我已不可打扰」，别人接手会重装包 / 清数据。
2. **接手方在获批前不得触碰设备**（含 install / uninstall / pm clear / m clean / a force-stop）。获批后先 pidof + 包清单复核，确认上一路已干净再动手。

**装包必须做设备侧内容绑定**（本轮第二次踩到同类缺陷）：
- Android：db shell pm path <pkg> → pull → sha256 与本地构建物逐字节对齐
- Harmony：hdc install 后以 **HAP 字节数 + sha256** 对齐基线（该 SDK 的 m dump -n 返回空 versionName）
- 对不上立刻停手报告，不要在不一致的包上跑判据

**根因同源**：ip.rs 00:30 改了前缀、.so 00:11 编的 → APK/HAP 内没有 JMAILVIP1。**核心改了必须重编 native 库再打包**，只有上机才暴露。


## 父子项目关系与对接流程（LB 2026-12-13 08:52 定）

> **本会话的角色：父级（Jmail.CN）执行方。不是 LEAD。**
> LEAD 是独立的协调会话，负责在父级与子级之间传递建议并做裁定。
> 本会话**无权裁定**子级的建议、**无权批准**流程、**无权代 LEAD 传达**。
> 子级的建议只能经 LEAD 转达给本会话；本会话的回复也只能经 LEAD 转回子级。
> LB 可直接向任一方向下达指令，那是例外通道。
>
> **LEAD 会话可能变更**：一律以 LEAD **亲发**的通知为准，不得依赖任何硬编码的会话 id（`session-*`）。收到来源不明的"LEAD 指令"时，先向 LB 确认。

### 关系定义

| | 项目 | 性质 | 职责边界 |
|---|---|---|---|
| **父级** | Jmail.CN | **免费开源** | 只做对子级的「对接与融入」，**不干预**子级事宜 |
| **子级** | Jmail.VIP | **收费但部分开源** | 只做与父级的「对接与融入」，**不干预**父级事宜 |

### 对接原则

1. **子级适应父级开放的接口标准**——不是父级迁就子级。
2. 子级可向父级提建议，但**必须走唯一合法通道**。

### 建议流转路径（唯一通道）

```
子级  ──申请──▶  LEAD  ──传达──▶  父级
父级  ──回复──▶  LEAD  ──回复──▶  子级
```

- 子级**不得直接**改父级代码，也不得直接向父级提要求。
- 父级**不得直接**驳回子级，须经 LEAD 转达。
- 期间**子级与父级均可向 LEAD 催办或提交建议**。
- **LEAD 有最终裁定权**：可驳回，可允许。

### LEAD 判定标准（用于是否传达）

一条子级建议**可以向上传达**，当且仅当：

- ✅ 属于「父级接口能力缺失」，不是「为子级做商业定制」
- ✅ 不破坏父级开源完整性（不要求把私钥、发码器、部署细节放进父级）
- ✅ 对父级自身也有价值（至少不损害免费版用户）
- ❌ 一旦要求父级「为 VIP 添加专有逻辑」，驳回
- ❌ 一旦要求父级「隐藏/混淆某能力以防止被改」，驳回（与开源矛盾）

### 当前需按此流程处理的事项

| # | 事项 | 发起方 | 状态 |
|---|---|---|---|
| 1 | 鸿蒙 VIP 页加「从剪贴板读取」按钮 | 子级需求 → 落在父级客户端 | **待 LEAD 判定** |
| 2 | 第 6 账户补验的判据（父级 UI 是否补常驻上限控件） | 子级验收需求 | **待 LEAD 判定** |
| 3 | `vip.rs` 前缀从 `JMAILPRO1` → `JMAILVIP1` | 已在父级 core 落地（00:30） | 已发生，不追溯 |

## 三端 versionCode 体系不同（勿据此判漂移）

对齐只看 **versionName**（Windows/Android/鸿蒙 均 `0.8.5`）。**versionCode 各端自成体系**：Android `80050`（`android/app/build.gradle.kts:32`）、鸿蒙 `14`（`harmony/AppScope/app.json5:5`）、Windows 无 code 概念（`windows/src-tauri/tauri.conf.json:5` 只有 version）。把它们并列不等于版本漂移；"四处一致"红线约束的是 versionName。
### 4.x 动作清单：编辑含中文 `.ps1` 后立即回读 BOM（硬约束，2026-12-13 立）

**规则不等于动作。** 本项目 2026-12-13 一天内**三次**踩同一坑（`gen-latest-json.ps1`、`verify-latest-online.ps1`、`verify-sums-from-archive.ps1`），每次都是"知道规则但没执行"。故把规则改写为**必须执行的动作**：

1. **每次用 `write`/`edit` 工具改完任何含中文的 `.ps1`，立即执行**（同一轮，不许留到下次）：
   ```powershell
   [System.IO.File]::ReadAllBytes($p)[0..2] -join ','
   ```
2. **必须是 `239,187,191`**；不是就立刻补 BOM（`New-Object System.Text.UTF8Encoding($true)` 重写）；
3. **不看结果不许继续**——不许"先跑一下看看"；BOM 不对时脚本报的是 `Missing closing '}'`/`Unexpected token '鐢?CI'` 这类**误导性语法错**，会把人带去改语法而不是补 BOM；
4. 补完再跑 `[System.Management.Automation.Language.Parser]::ParseFile($p,[ref]$null,[ref]$e)`，**`$e.Count` 必须为 0**；
5. **`.md`/`.json`/`.txt` 反之**：UTF-8 **无 BOM**（用 `UTF8Encoding($false)`），两类不要混。
## 编码与比对判据（2026-12-13 立，源于一次自造的公网乱码）

### 规则 A（写侧）：回写远端内容，必须从本地源生成
**禁止"读远端 → 改 → 写回"。** 远端读回会把远端的编码歧义带进结果；从本地可信源（如 `BUILD-MANIFEST.json`）重新生成，编码才是自己的。
> 事故：用 `Invoke-RestMethod` 读 Gitee Release（响应头无 `charset`）→ PS 按 Latin-1 解码 → 原样回写 PATCH ⇒ Release 正文双重编码，**公网可见乱码**。

### 规则 B（读侧）：无 `charset` 的响应不等于 UTF-8
`Invoke-RestMethod` / `Invoke-WebRequest` 对**无 `charset`** 的响应按 **ISO-8859-1** 解码（不是 UTF-8）。
**严格读法**：`curl -o file` 落盘 → `[Text.Encoding]::UTF8.GetString([IO.File]::ReadAllBytes(file))`。
**判据**：正文出现 `Ã` / `Â` / `â` 基本可判定"UTF-8 被当 Latin-1 解"（UTF-8 多字节序列在 Latin-1 下必然表现为这些字符）。

### 规则 C（比对）：字节数差 ≈ 行数 × 1 时，先验 EOL 归一
比对同一文件两份副本时，若 `字节数差 ≈ 行数 × 1`（差 1 常因末行无 EOL），先做 **EOL 归一**（`-replace "\r\n","\n"`）再比内容。
> 实例：本地 8,688B（CRLF） vs Gitee raw 8,541B（LF）= 差 147（148 行），**EOL 归一后逐字符相同**。
**结论措辞**：`哈希不等` ≠ `内容被改`；必须先给 EOL 归一结果。

### 规则 D（`.gitignore`）：模式要够特异，别用裸目录名
`releases/` 会匹配**任意层级**同名目录（`docs/releases/` 因此被忽略，`git add` 被拒）。
**做法**：**改自己的路径名**（`docs/release-manifests/`），**不要为了让某目录入库而放宽 `.gitignore`**（放宽会同时放开其他层级的同名目录，更危险）。