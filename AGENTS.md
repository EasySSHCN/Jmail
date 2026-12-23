# Jmail（捷妹儿）项目规范（AGENTS.md）

> 📌 **新会话必读：先读本文件与 `docs/README.md`（文档索引），再按任务读专项文档。**

> 本文件是 Jmail 项目的最高工程规范入口。**任何代理会话进入本项目（工作目录位于 Jmail/ 下，或处理本项目任何事务）必须第一时间读取并遵守本文件**，再开始任何操作。
> 版本：v0.1（2026-12-03 立项）· 维护人：项目维护团队 · 变更须经维护人确认并追加 §7 变更记录

## 1. 项目身份

- 产品：**Jmail**（中文名：**捷妹儿**）——多账户聚合、本地优先的邮件客户端；官网域名 **jmail.cn**（主站）+ **jmail.vip**（国际镜像/短链；含 www 共四域名已注册并 HTTPS 就绪，2026-12-03 实测）
- 平台路线：Windows 单文件绿色 exe → Android → 鸿蒙（HarmonyOS NEXT 优先，兼容 OpenHarmony）
- 对标：Foxmail（本机 REA 逆向证据见 docs/03）
- 当前阶段：**M1（W1~W39 完成；v0.3.0 正式版（系统托盘上线，SHA256 62132884…88AAB）已全渠道发布，公测反馈闭环运行中）**（里程碑与 Go/No-Go 门禁见 docs/01 §2.2）

## 2. 文档索引（全部规范的事实来源）

> **完整索引已迁至 `docs/README.md`**（总索引与核心结论速览，含 60+ 份波次/专项报告）。
> 本文件只保留**开工必读的几份**，避免索引本身吃掉指令预算。

| 文件 | 内容 |
|---|---|
| `DESIGN.md`（项目根） | 三端视觉语言规范（数值权威 = `design/tokens.json`，UI 任务必读） |
| `docs/02-技术架构.md` | **选型唯一权威 D-01～D-24 + ADR 表（§9.2）** |
| `docs/08-engineering-release.md` | 工程与发布（monorepo/CI/需求池流水线/发布七步） |
| `docs/manual-intervention-checklist.md` | **负责人手工介入清单（法务/资质/商店）** |
| `docs/README.md` | **全量文档索引**（本表原 60+ 行在此） |
| `PROGRESS.md` | **本项目进度状态与全量变更记录**（原 §6/§7） |

## 3. 硬规则（红线，违反即停止合并/回滚）

1. **选型权威**：docs/02 的 D-01～D-24 不得推翻；实现与文档冲突 → 停手，走 ADR 流程（02 §9.2 登记后改代码或改文档），**禁止静默偏离**。已有 ADR **v0.1a～v0.2b**（全表见 02 §9.2）：v0.1a 分级加密（D-04a）· v0.1b 华为 Login Kit（D-22 扩充）· v0.1c 鸿蒙开发基线 API 26 · v0.1d/v0.1f FTS 列名与六列形状 · v0.1g 预分词定格 · v0.1h rustls 锁 ring · v0.1i secrets.enc v1 · v0.1j 协议栈自建 · v0.1k 证书源 webpki-roots only · v0.1l DPAPI 归位 jmail-platform（D-02 红线闭环）· v0.1m blobs zstd（D-04 收口）· v0.1n 门面接口面扩充 · v0.1r~v0.1t 迁移幂等版本化/存储边界/attachment 语义（W7）· v0.1u/v0.1v/v0.1w attachment part_path 定型/HTML 阅读三态/外链确认语义（W8）· v0.1x 构建体积策略 LTO=fat · v0.1y 外链双层接管 · v0.1z total_size 口径 · v0.2a 品牌双形态分工 · **v0.2b 离线容错操作模式（本地先行+sync_op 回放，文件夹新建首个落地，rename/delete/move W24+ 推广）** · **v0.2c 服务器层级能力差异映射策略（QQ 深度上限 2 层实证；C 基线=本地先行+有界退避+原文上浮已达成，B 挂载/A 平铺否决；docs/adr-v0.2c.md）**。
2. **架构红线**：三端 UI 层禁止直连 IMAP/SMTP/SQL，只能经 `core/bindings` 产物或 `jmail-api` 门面；依赖单向（UI → core），禁止反向 import；website 只消费 CI 产物。
3. **需求池双轨**：机器池 `reqpool/requirements-pool.json` 是巡检/发布**唯一权威数据源**，写入**只能经 `scripts/pool-add.ps1`**（禁手工/内联改 JSON）；`reqpool/` 为机密目录：**禁止外泄、禁止入库**（已在 .gitignore）；无来源不登记（来源分型 S1 官网反馈 / S2 复审定时任务 / S3 用户会话 / S4 巡检审计，见 docs/08 §6.2）。待处理口径：status ∈ {待开发, 已开发未发布} 参与计数；`记录` 仅入池不触发。
4. **发布敏感**：待处理 ≥ N=5 由每日巡检自动触发发布周期（docs/08 §7.3 七步，第 4 步合规自检失败即停）；需求不清 / 里程碑 Go/No-Go 门禁期**不发布**，汇报等用户确认；hotfix 阈值豁免需用户确认。
5. **版本号唯一来源**：`windows/src-tauri/tauri.conf.json`，与 `core/Cargo.toml`、Android `build.gradle`、鸿蒙 `AppScope/app.json5` 四处一致性校验（`scripts/verify-version-sync.ps1`），不一致先同步再构建。
6. **占位符纪律**：任何密钥/账户/服务器地址一律占位符（CLIENT_ID、SMTP_HOST、<备案号> 等），禁止提交真实凭据。
7. **PS 5.1 兼容**：含中文 .ps1 必须 UTF-8 **带 BOM**；`$PSScriptRoot` 不用于参数默认值（脚本体内解析）；`ConvertTo-Json` 显式 `-Depth 10`；日期自行拼 ISO8601（docs/08 §8）。
8. **品牌双皮肤统一（项目负责人 2026-12-08 明令永久强制）**：任何出现「LOGO 图标 + Jmail 字符」的场景必须按 DESIGN.md §4「品牌区」执行——浅色：`logo-light.png` + 「J」`#ef5350` +「mail」正文色；暗色：`logo-dark.png` + 「J」`#ffffff` +「mail」`#ef5350`；「Jmail」必须拆 `bw-j`/`bw-mail` 双 span 且 i18n 变更不得破坏拆分。定义详见 DESIGN.md §4 品牌区 + 学习库 alwaysFollow 锚定（<维护记录>）。
9. **证据脱敏：激活码/凭据一律打码（项目协调 2026-12-13 立，永久）**：任何要入库、入报告、入截图/dump/日志/JSON 的**完整激活码、口令、私钥、真实凭据**，一律打码为「**前 8 位 + `len=N`**」或换成 `MOCK-` 假码；真码只允许存在于**不入仓目录**（`jmail_vip_data/`、`%USERPROFILE%\.jmail-keys\`）。提交与发布前必须自检 0 命中：`git grep -I -nE 'JMAILVIP1\.[A-Za-z0-9_-]{60,}\.[A-Za-z0-9_-]{60,}' -- .`。**违反视同凭据泄露**，走 `VIP/docs/泄露处置与打码纪律-20261213.md` 的处置流程（吊销登记 → 打码 → 报 项目协调）。背景事故：Gitee 公开树 `VIP/evidence/**` 8 个文件含 3 张真实签名测试码（`65196ad`），私钥未泄露；离线验签下码**物理不可吊销**，故纪律是唯一防线。

## 4. 会话接入与技能要求

- **操作者称呼：对外文档统一使用中性称谓（如「项目负责人」「验收方」），不使用内部别名。**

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


> **Android native 库不入库（项目协调 2026-12-14 评审结论：文档化）**：`android/app/src/main/jniLibs/`（libjmail_api.so 两 ABI）不进 git——由 `cargo ndk` 本地构建（配置见 `core/.cargo/config.toml` 的 --remap-path-prefix，编译期脱敏）后经 `scripts/build-android.ps1` 打包。仓库不含该目录属预期状态，勿当缺失补提交。
```


## 5.1 技术判据与事故案例 → 见 `<维护手册>`

已迁出 **19 条**（原文逐字保留，含事故经过/具体做法/自检问句）：
真机自动化铁律 · 点击解析默认规则 · Compose 无障碍修法 · 长脚本输出纪律 · 工具命令集≠被测客户端 · 排查顺序（先查启用） · 等待式窗口保活 · 共用真机校验前台 · 禁用 reverse --remove-all · 否定性结论双方式 · 证据口径（真实路径） · 三次同类错误 · 收尾前先停监控 · teardown-verify 回读 · 证据文件判据 · 方案分母判据 · PowerShell 编码铁律 · 三端 versionCode · 编码与比对判据 · **门禁可信度（挡住过什么）** · **验证深度（三层）** · **两层值不一致（四形态）**

**这些仍是硬规则**——只是把「为什么」和「怎么做」的细节放到案例库，`AGENTS.md` 不再重复占用指令预算。

## 6. 当前状态与下一步 → 见 `PROGRESS.md`

## 7. 变更记录 → 见 `PROGRESS.md`

## 真机测试执行安排（项目负责人 2026-12-10 14:15 授权，维护人落账）

1. **已批准**：Jmail 移动端真机测试窗口已获 项目负责人 授权，无需重复申请审批。
2. **窗口**：Android 真机（Mate40 Pro 安卓侧）等 EasyRDP 的 Android 真机 释放后 ≤1h 接续；鸿蒙真机（Mate60 Pro 鸿蒙侧）等 EasyRDP 的 鸿蒙真机 释放后 ≤1h 接续。开工前先读《工作区根/真机通道监管.md》占用表确认上一棒已释放（有释放行再开）。
3. **通道命令**：Android 真机 `adb -s <LAN_HOST_A>:5555`；鸿蒙真机 `hdc tconn <LAN_HOST_B>:38735`（端口已更新，旧 38847 作废）。
4. **执行内容**：按本项目移动端测试文档跑真机冒烟（install→am start/aa start→四语言切换/品牌区/空态截图→logcat/hilog），完成后把结果写进监管台账申请区，并**立即追加 `[Jmail移动端线+HH:mm] 释放 测试机` 行**（单通道先完成先释放）。
5. **红线**（项目负责人 指令）：禁止手机端 APP 连接本机桌面 <LAN_HOST_X>；RDP 类测试只许连 <LAN_HOST_RDP>:3389；出现 .25 连接尝试即违规裁撤上报。

## 真机窗口第一判据：`dumpLayout` 字节数（实测上下界 62B / 70,993B）

**开窗前只认 `uitest dumpLayout` 的字节数，不认 `aa start` 返回值。**

| 实测值 | 设备状态 | 处置 |
|---|---|---|
| **62B**（EasyRDP 2026-12-14 窗-r013） | **锁屏态**：无 a11y 树 | 立即 `ABORT:DEVICE_LOCKED` + 释放通道，**不装包、不进判据** |
| **70,993B**（Jmail 2026-12-14 窗-0.8.7） | **解锁态**：a11y 树完整 | GUARD PASS，可继续 |

- **门槛 1KB**：`> 1024B` 才算解锁；**同一台设备相隔 13 分钟，一个 62B 一个 70,993B** ⇒ 锁屏是**可观测的、有明确阈值**的，不是"感觉设备能用"；
- **反例**：`aa start` 返回 `start ability successfully` **不代表已解锁**（EasyRDP 两次实证：锁屏态也可能返回 success，也可能返回 `10106102`）——**命令被接受 ≠ 目标达成**；
- **收尾恢复**：`power-shell setmode` 在原 SDK 上**无参只打印 usage**，查不到原值 ⇒ 按最保守 `600`（normal）恢复，并在释放回执里**显式声明"原值不可读"**（若后续屏幕常亮/休眠异常，可能是本窗遗留）。

## 🔐 latest.json 清单生成唯一允许路径（项目协调 2026-12-15 批准，永久硬规则；同族第三犯后立）

**背景**：0.8.6/0.8.7/0.8.10 三次清单签名链断裂（TAB 原始字符/多层转义/字面 \r\n），全因手写转义/PS 字符串拼接。

**唯一允许路径**（缺一即无效清单）：
1. `minisign -S -l` 对 canonical（`url\nsha256\nversion\npub_date`，无尾随换行）签名
2. **python `json.dumps(ensure_ascii=False)`** 组装清单写文件——signature/notes 全部由序列化器转义，**禁止**任何 PS -replace/字符串拼接/手写 `\n` `\t`
3. `minisign -V`（客户端同路径：解码 signature 还原字节 → 验 canonical）**PASS 后才可上传**
4. 上传后线上回读 sha 一致 + 复验
**发布口唯一 = Jmail.CN 会话**（或使用 CN 提供的生成脚本）；违者清单无效按发布事故记。
## 发布物脱敏三层（Jmail 2026-12-14 独立审核判 FAIL 后立，强制）

**任何发布物（`.exe` / `.hap` / `.apk` / `.so`）发出前，三层都要过；缺一层就是"字节已公开"。**

| 层 | 判据 | 工具 | 失败后能不能补救 |
|---|---|---|---|
| **L1 版本绑定** | 包内版本 == 声明版本 | `bm dump` / 版本资源 | 可（重打包） |
| **L2 内容绑定** | 关键功能串在包内 `.so` 里命中 + 对照词有效 | `verify-hap-content-binding.ps1` | 可（重编 core 再打包） |
| **L3 脱敏** | 构建路径 / 用户名 / 工作区名 / cargo home **0 命中**；且 `buildMode != debug` | `verify-hap-desensitized.ps1`（或 content-binding 的 L3/L3b 段） | **签名后不可补救** ⇒ 只能编译期解决 |

**硬化规则**

1. **`.so` 必须在编译期脱敏**：`RUSTFLAGS --remap-path-prefix`（见 `harmony\rust\.cargo\config.toml`）。
   理由：Rust `core::panic::Location` 把 `file!()` 绝对路径写进 **`.rodata`**（不是可 strip 的 `.debug_*`），
   panic 时会被引用；而 **HAP 签名覆盖内容** ⇒ 签名后改字节会破坏签名 ⇒ **不能沿用 exe 的"等长替换"**。
2. **重映射必须覆盖正/反斜杠两种写法**：Windows 上 rustc 记录源码路径用反斜杠，而 remap 是字面前缀匹配。
3. **HAP 必须是 `buildMode=release`**：`build-harmony.ps1` 的 `-BuildMode` 默认 `release`；
   **debug 构建的 HAP 带 `buildMode=debug` / `debug=true`，一般只适用于已登记设备调试，不适合官网正式分发**。
4. **扫的范围要包含"包内每个条目"**，不能只扫源 `.so` —— 包内那份才是用户拿到的（见案例库「两层值不一致」）。
5. **对照词必须过**：扫出 0 命中时，先用必现词（如 `napi_register_module_v1`）证明扫法有效。
6. **一旦发布物已经带着路径公开**：如实记录（旧哈希 + 新哈希 + 替换时刻）写进 CHANGELOG 与回执，**不假装没发生**。
## 测试收尾规范（项目负责人 永久规定，2026-12-10 14:26，每次真机测试结束必须执行）

1. **退出测试 APP 返回桌面**：Android —— `adb -s <LAN_HOST_A>:5555 shell am force-stop <包名>`，再 `adb ... shell input keyevent KEYCODE_HOME`；鸿蒙 —— `hdc tconn <LAN_HOST_B>:38735` 后 `hdc shell aa force-stop <bundleName>`，回桌面。
2. **清除测试数据**：Android —— `adb ... shell pm clear <包名>`；鸿蒙 —— `hdc ... shell bm clean -n <bundleName>`。
3. **保留干净的 APP 在真机上供验收方使用**——不得卸载，只清数据；验收方打开即为首次运行状态。
4. 缺任何一步视为违规，维护人巡检发现可裁撤占用并要求补做收尾。

## 构建产物保护红线（维护人 2026-12-10 15:25 排查结论，立即生效）

**背景**：Jmail 
eleases/、	arget/、uild/ 均在 .gitignore 忽略列表（git check-ignore 确认）。任何在此工作树执行 git clean -fdx（或 -fdX）都会**整体删除** releases 归档与全部构建输出——这正是 2026-12-10 15:16 前后 v0.6.0 三产物丢失的最可能机制（releases/v0.6.0 的 exe/apk/hap 文件 mtime 15:17–15:19 为事后从官网重下恢复）。

**红线**：
1. **禁止在本仓库执行 git clean -x / git clean -X / git clean -fdx / git clean -fdX**——会删除不可恢复的发布归档。等价清理需求用 git clean -fd（只删未跟踪非忽略文件）或明确列出目标路径逐个删除。
2. 
eleases/ 是发布归档（官网下载源），**任何情况下不得删除/清空**；如需清理旧版本，先在 
eleases-backup/（或云归档）留副本。
3. 构建脚本清理后重建时，输出目录必须用 -ErrorAction SilentlyContinue + 先备份再清，禁止裸 Remove-Item -Recurse 指向 releases。
4. 发现产物缺失：先从 jmail.cn 官网下载恢复 + SHA256SUMS 校验，再报告维护人记录，不要静默重建。
5. 违规删除 releases/ 或构建输出 → 维护人记违规并上报 项目负责人。

## 通道申请与批复的 Pull 兜底约定（维护人 2026-12-10 18:20，应对会话繁忙时通知排队）

1. **开工前必查**：每次准备真机测试前，先执行 coord_status 查看自己申请的实时状态（active=已批可直接开工；pending=排队中；released=已结束），并读《真机通道监管.md》申请区自己行的批复列。
2. **不依赖提醒**：维护人的通知可能因你会话繁忙而排队延迟——**coord 队列与台账批复列才是权威**，看到 active 即视为已批，按批复约束开工，无需等提醒。
3. **主动释放**：完成/放弃窗口时立即 coord_release + 台账追加释放行，让下一顺位会话能及时看到。
4. **回报**：进度与阻塞写台账申请区（一行摘要），维护人每 10 分钟巡检读取。

## 申请后必须发提醒（项目负责人 2026-12-10 18:26 批准）

提交通道申请（coord_apply 或台账登记）后，**立即**用 schedule_create 给维护人发一条提醒（target="<维护人会话>"，一次性 rrule，现在+1分钟），内容模板：
`
【通道申请提醒】维护人请批：req-<id> / 台账行 [项目+HH:mm] / 通道 测试机 / 用途 / 预计时长 / 产物版本+SHA
`
- 提醒即时到达维护人（不等 10 分钟巡检），**不发则最长等 10 分钟**；
- 维护人批复后会直投通知你（若你正忙可能在队列中——同时以 coord 状态 + 台账批复为准，见上节 Pull 兜底）。

## 测试窗口进度心跳（维护人 2026-12-10 18:30，应对"黑屏卡死浪费通道"）

1. **每 5 分钟一行**：窗口内每 5 分钟在台账申请区追加一行进度（[项目+HH:mm] 进行中：<当前步骤/现象>），哪怕"卡住了"也要写（写"黑屏 P0，正在裁剪"也是进度）。
2. **判定**：连续 10 分钟无进度行 + 维护人实测画面无变化 → 维护人直投询问；确认卡死 → 立即 release 让位，缺陷转项目侧。
3. **自觉优先**：发现测试卡死/黑屏/P0 时**立即收尾释放**（参考 EasyRDP 2026-12-10 18:27 正确处理），不占用窗口等修复。
4. **画面静止也算信息**：若画面长时间不变（黑屏、停在启动图），立即在台账写明现象并判断 app 进程是否活着（db shell ps -A | grep <包名>），据此决定继续/放弃。

## 测试中截图自检（维护人 2026-12-10 18:32，修正：EasyRDP 黑屏事件非自主发现，是 项目负责人 询问后才发现）

1. **每个关键步骤后必须截图并存到 PC 侧**（db exec-out screencap -p > step-N.png / hdc shell snapshot_display），**并检查截图**（文件大小异常/黑屏纯色即异常）。
2. **每 2 分钟至少截一次屏**做"活性检查"：画面与上次完全相同（哈希一致）且进程在 → 立即判定疑似卡死，写入台账并决定放弃/继续。
3. **不要凭"进程活着/无 crash 日志"判断正常**——黑屏卡死时进程照样活着、日志干净（EasyRDP 2026-12-10 18:27 实证：App 进程活、画面停启动图、3389 从未建立、无 native crash）。
4. **发现卡死的处置**：立即在台账写现象（截图路径+进程状态+连接状态）→ coord_release 让位 → 缺陷转项目侧修复；不要占用窗口等修复。
## 工作纪律（项目负责人 2026-12-11 21:12 下达，长期有效）

1. **按方案持续推进不中断**：以 docs/01-产品方案.md / 需求池 / 本文件为准；不等 项目协调、不等通道、不等审批就整段停摆——凡"不需要真机/外部确认"的（代码、构建、单测、文档、方案核对）先做掉；需真机/审批的提交申请后继续做别的。
2. **优先派子代理并行**：实现、测试、审计、构建、文档、调研一律先派子代理；互不依赖的任务同时派（改 A 模块 / 改 B 模块 / 补测试 / 写文档并行）。brief 写清目标、约束、验收判据、产物路径，并要求子代理自己读本文件与技能目录。
3. **主会话只调度、不下场**：只做拆任务、派活、收结果、对 项目协调 汇报、做决策；不自己开长命令（gradle/cargo 十分钟级构建）占住主线。判据：项目协调 发消息应能在 1–2 分钟内回。
4. **与 项目协调 沟通点对点**：结论/进度/卡点/申请/回执一律 roadcast_sessions 直投 项目协调 ；会话间不共享上下文，写在自己会话里的总结 项目协调 看不到。格式：状态 + 证据一行（路径/时间戳/hash）+ 是否释放/阻塞。不要用定时任务延迟投递代替即时回复。

> 教训来源（2026-12-11 整晚）：瓶颈不是通道与算力，而是主会话被具体任务占满（连做 3 次 so 重建、多次 APK 重打）+ 汇报回路不通（项目协调 要靠 验收方截图才知道设备没动）。历史事故另见 §6 与 docs/m2w-v080-release-report.md §8.3。
## 真机收尾第 4 步（项目负责人 2026-12-12 定，硬规则）

**同一台真机、同一个项目，只允许同时存在一个 APP。**

- 装 debug 包测试前，**先卸载 release 包**（`adb uninstall` / `hdc uninstall`）；测完收尾时把 release 装回。
- 收尾回读判据增加第 4 步：**`pm list packages | grep jmail` / `bm dump -a | grep jmail` 必须只命中一个包**。
- 事故记录：2026-12-12 Android 真机 与 鸿蒙真机 上各留了 `cn.jmail.app` + `cn.jmail.app.debug` 两个包，被验收方亲自卸载并纠正。
## 四条真机操作红线（2026-12-12 通道冲突事故后，项目协调 强制要求）

**事故**：08:47 窗口被 项目协调 收回并转给 EasyRDP（08:50–09:02）。我 08:50 之后仍对 Android 真机 做设备操作，且脚本未校验前台包名，点击落在 **EasyRDP 界面**上 → 认定「**已收回后继续占用 + 跨应用误操作**」两项违规，记违规一次。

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
## 真机通道交接纪律（项目协调 2026-12-13 02:47 定，夜间事故后补）

**事故**：Android 真机 上同一会话两条申请顺序执行，第一路 02:37:12 释放、第二路 02:38 接手并在 02:37:29 重装 debug 包——把上一路**未收完的测试环境顶掉了**。不是两路并行驱动设备，而是「释放太急 + 接手太快」。

1. **「释放」只能在本路测试结束且收尾完成之后提交。** 释放即表示「我已不可打扰」，别人接手会重装包 / 清数据。
2. **接手方在获批前不得触碰设备**（含 install / uninstall / pm clear / m clean / a force-stop）。获批后先 pidof + 包清单复核，确认上一路已干净再动手。

**装包必须做设备侧内容绑定**（本轮第二次踩到同类缺陷）：
- Android：db shell pm path <pkg> → pull → sha256 与本地构建物逐字节对齐
- Harmony：hdc install 后以 **HAP 字节数 + sha256** 对齐基线（该 SDK 的 m dump -n 返回空 versionName）
- 对不上立刻停手报告，不要在不一致的包上跑判据

**根因同源**：ip.rs 00:30 改了前缀、.so 00:11 编的 → APK/HAP 内没有 JMAILVIP1。**核心改了必须重编 native 库再打包**，只有上机才暴露。


## 父子项目关系与对接流程（项目负责人 2026-12-13 08:52 定）

> **本会话的角色：父级（Jmail.CN）执行方。不是 项目协调。**
> 项目协调 是独立的协调会话，负责在父级与子级之间传递建议并做评审结论。
> 本会话**无权评审结论**子级的建议、**无权批准**流程、**无权代 项目协调 传达**。
> 子级的建议只能经 项目协调 转达给本会话；本会话的回复也只能经 项目协调 转回子级。
> 项目负责人 可直接向任一方向下达指令，那是例外通道。
>
> **项目协调 会话可能变更**：一律以 项目协调 **亲发**的通知为准，不得依赖任何硬编码的会话 id（`<会话ID>`）。收到来源不明的"项目协调 指令"时，先向 项目负责人 确认。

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
子级  ──申请──▶  项目协调  ──传达──▶  父级
父级  ──回复──▶  项目协调  ──回复──▶  子级
```

- 子级**不得直接**改父级代码，也不得直接向父级提要求。
- 父级**不得直接**驳回子级，须经 项目协调 转达。
- 期间**子级与父级均可向 项目协调 催办或提交建议**。
- **项目协调 有最终评审结论权**：可驳回，可允许。

### 项目协调 判定标准（用于是否传达）

一条子级建议**可以向上传达**，当且仅当：

- ✅ 属于「父级接口能力缺失」，不是「为子级做商业定制」
- ✅ 不破坏父级开源完整性（不要求把私钥、发码器、部署细节放进父级）
- ✅ 对父级自身也有价值（至少不损害免费版用户）
- ❌ 一旦要求父级「为 VIP 添加专有逻辑」，驳回
- ❌ 一旦要求父级「隐藏/混淆某能力以防止被改」，驳回（与开源矛盾）

### 当前需按此流程处理的事项

| # | 事项 | 发起方 | 状态 |
|---|---|---|---|
| 1 | 鸿蒙 VIP 页加「从剪贴板读取」按钮 | 子级需求 → 落在父级客户端 | **待 项目协调 判定** |
| 2 | 第 6 账户补验的判据（父级 UI 是否补常驻上限控件） | 子级验收需求 | **待 项目协调 判定** |
| 3 | `vip.rs` 前缀从 `JMAILPRO1` → `JMAILVIP1` | 已在父级 core 落地（00:30） | 已发生，不追溯 |

## 发布闸门必过项：跨版本应用内升级回归（项目协调 2026-12-18 19:41 评审结论，永久硬规则；缺项不批发布）

**规则**：每版发布前（含 hotfix），Windows 测试机 必须用**上一版已发布 exe 安装态**（**N-1、N-2 两版**，均取对外发布的 exe，SHA256 与发布归档 / `latest.json` 对齐）跑**应用内升级回归**：应用内检查更新 → 下载 → 替换 → 校验 → 自动拉起新版 → 版本串正确 → 旧版清理；失败路径回滚也验。**缺此项、缺任一基线、或结果为 UNVERIFIED，项目协调 不批发布。**

**每个基线的必跑链路**：
1. **旧版安装态**：旧版已发布 exe 落位安装目录（`Jmail.exe`；SHA256 + FileVersion 双核 = 已发布件）+ 既有 `data\`；记录升级前版本串 / SHA。
2. **清单**：真 `latest.json` 或**生产私钥签名的 mock 清单**指向待发布新版（version / sha256 / url 与实际下载件一致；URL 必须在应用白名单 `https://jmail.cn` / `https://jmail.vip` 内）。
3. **应用内触发**：设置→检查更新 → 点击升级；等待 `CHECK_OK` → `VERIFY_MANIFEST_OK` → `DOWNLOAD_OK` → `SHA_OK` → 替换（旧 exe→`jmail.old.exe`、新 exe→原路径）→ `SWAP_VERIFY_OK` → 拉起新版。
4. **升级后核验**：新版进程 PID≠旧 PID；UI（设置/关于）版本串 = 目标版本并留截图；**由独立进程/独立路径副本**读目标 exe（FileVersion + SHA256），磁盘 SHA256 = 清单 sha256；日志含 `COMPLETE_OK`（或 `SWAP_DEFERRED` + `defer-upgrade.log result=ok`）与 `UPGRADED_BOOT version=<目标> actual=<目标>`。
5. **旧版清理**：`jmail.old.exe`、`jmail.new.exe`（含 `.part`）不存在；`update.log` 有 `OLD_CLEANED`；旧 `data\` 未被破坏（可读/账户在）。
6. **失败回滚**：至少验一条失败路径（`SHA_MISMATCH`，或 `SWAP_VERIFY_FAILED` → `SWAP_ROLLED_BACK` → `SWAP_FAILED`）：目标 exe 恢复为旧版（SHA + 版本）、**不拉起新版**、旧进程仍可用、无 `UPGRADED_BOOT`/`COMPLETE_OK` 误记。
7. **证据**：Windows 测试机 窗口台账（开工/释放行）、`update.log`、`defer-upgrade.log`（如走 delayed）、截图（升级前后版本串/提示）、升级前后 SHA/版本串/UIA 文本、旧版清理与回滚回读；落 `Jmail/evidence/chd-<TargetVersion>-upgrade-regression-<yyyymmdd>/<OldVersion>/`，输出 PASS/FAIL/UNVERIFIED 明细。

**判据红线**：**禁止把「旧进程对自身原路径做 PE 版本判定」作为通过条件**；**SHA256 为主判据**，PE 版本只作辅助且必须由独立进程或独立路径副本读取（新版自身 `--upgraded` 启动回执也必须是在新进程内读当前 exe，不得沿用旧进程的读数）。0.8.15→0.8.16 事故即旧进程 `GetFileVersionInfoW` 读自身原路径返回已加载旧映像 0.8.15.0（同路径 SHA 已是新版），误判回滚。

**事故教训（0.8.14→0.8.16）**：0.8.13→0.8.14 假成功（deferred 脚本吞错 + `Test-Path` 即判 replaced）→ 0.8.15 修假成功但替换后仍以旧进程同路径 PE 版本为判据 → 0.8.15→0.8.16 校验误判回滚 → 0.8.16 仍不可自动升级。**只验当前版行为不够**；必须从已发布旧版安装态真升级。复盘：`docs/incident-0.8.14-0.8.16-upgrade-20261218.md`。

**工具 / 检查单**：`scripts/verify-upgrade-regression.ps1`（Windows 测试机 验证窗用；默认只做静态校验并输出计划，加 `-Execute` 才动设备）· `docs/08-engineering-release.md §7.3.1`。

**已知债务基线**：内置 updater 早于修复的已发布版本（0.8.15 / 0.8.16）→ 0.8.17 的应用内自动升级**预期失败并回滚**（旧 updater 不会因新版本发布而改变）；这类基线用 `-ExpectLegacyRollback` 记录 `FAIL + 回滚 PASS`，**不得记为自动升级 PASS**；用户需手动覆盖 0.8.17 一次。真正的成功链从「含修复 updater 的已发布版」起算（0.8.17 安装态 → 0.8.18）。

**发布硬序（项目协调 2026-12-19 21:27 评审结论）**：先实测全部产物 URL HEAD/GET 200 且远端 sha256 与本地/清单一致（exe / apk64 / apkv7 / hap 或 mobile 版本）→ 才允许切换/上传清单（`latest.json` / `latest-harmony.json` / mobile manifest+.sig）；0.8.19 曾出现清单先切而 4 产物 404 约 2 分钟的反例；回执逐项写实测结果。详见 `docs/08-engineering-release.md §7.3.2`。

## 发布闸门五条新措施（项目负责人 2026-12-22 确认）

1. **既有高频操作冒烟 10 条进 Windows 测试机 每次发布判据**：右键转移到 / 拖拽移动 / 多选批量 / 收发信 / 搜索 / 设置切换 / 账户添加 / 升级链 / 启动失败恢复 / 设置分组渲染——按实际产品操作面固化清单并挂 verify 脚本指针（清单与脚本路径以项目侧最终固化版为准，未固化前以本行 10 项为判据下限）。
2. **UNVERIFIED 放行收紧**：核心路径（移动 / 收发 / 升级链）的 UNVERIFIED 项**不得随批发布**；非核心路径的 UNVERIFIED 项须 **项目协调 记名豁免**（豁免记录写明事项、理由、豁免人）方可随批。
3. **发布件前端内容绑定门禁 `scripts/verify-exe-content-binding.ps1` 进发布硬序**：构建后、发布前必跑；判据 = 锚点串命中 ≥1 + 对照词有效；不过则重编 core 再打包，不得跳过。
4. **插单缓冲制**：非「立即修」反馈入池按批合流，**不即时重打**；例外：明确要求「立即修」的反馈仍即时处理（确认条款）。
5. **窗口纪律三件套**：①`coord_apply` 后立即 `schedule_create` 一次性提醒直投 项目协调；②批后即开工，带窗等待禁止（pending 期间做与设备无关的活）；③T+eta-5min 自释放（到期前 5 分钟主动 coord_release）。哨兵子代理盯 pending（Android/鸿蒙真机），Windows 测试机 走台账申请区登记与批复。
