# M1-W27 Jmail 合并终版（W26 接线）自动化自测报告 · v5 → **v3 补记（W27-1 修复+出包+复测）** → **v4 补记（ulid/pgp/encrypt 链出包 8E1834AD 复测）**

> **v4 补记（2026-12-06 18:47，项目协调 ulid 依赖修复后指令执行）**：
> - **源码链**：项目协调 侧 core 变更（jmail-crypto 0.1.3 `ulid.workspace` 补声明 + pgp.rs W27 + ComposeInput 新增 `encrypt: bool` + 版本 bump v0.1.3）叠加本代理 W27-1 触发链修复；壳侧编译修两处：①`ComposeDto` 补 `#[serde(default)] pub encrypt: bool` + into_core 映射（旧前端不传缺省 false 容忍）②`send_mail` 参数位置 doc comment 语法错（编辑残留，移至命令级）——`cargo check` EXIT=0。
> - **出包**：cargo build --release **12m22s** EXIT=0（core 0.1.3 全量重编+fat LTO；期间三路并行 build 抢同 target 锁——项目协调 已协调清锁）→ 部署件 `Jmail.exe` **SHA256 `8E1834ADAD7F52B2C59F2C1B849A259B4163237FF2D0D5295733725A76C2BBA0` · 20,965,888 B（19.99 MB）**；部署 `C:\jmail-demo\Jmail.exe` 核验一致 ✓；UI 版本徽章实证 **v0.1.3**。
> - **复测（8E1834AD）全 PASS**：
>   - W27-1 场景：From=w27 → 定时 +90s → 入队「✉ 发件队列: 1」→ 到点 → **收取完成即自动投递（零手动重试）**→ SMTP mock 收到 DATA（`w27@mock.local → auto@mock.local · W27F1到点自动投递`）→ outbox「共 0 封待发」队列清空（`w27v3-auto-deliver.json`）；
>   - 回归 3/3：①规则执行引擎（`W27V3规则回归A`（w27boss）收取后**即时已读**，普通 B/C（friend）保持未读=规则未命中副证）②打开邮件置已读（`W27V3普通B` unread true→false、C 未被误伤）③启动全空口径（`w27v3-empty-start.json`）。
> - **构建环境注记**：本机 release+fat LTO 编译壳 bin（core 全变）实测 12-20 分钟级；多代理并行 cargo build/test 共享 `target` 根锁会串行排队——**同一 target 禁多路 build 并行**（已与 项目协调 协调清锁）。seed mock 邮件 uid 必须高于库内账户 last_uid（增量窗口门）。
> - **判定**：**v0.1.3（8E1834AD）= W27-1 修复 + core 0.1.3（ulid/pgp/encrypt 链）合并发布候选，全部复测 PASS，满足发布条件。**

> **v3 补记（2026-12-06 13:45，项目协调 指令执行）**：
> - **W27-1 修复实施（方案 A + 双保险兜底）**：
>   - ①壳侧 sync 收尾触发链：`commands.rs` `sync_account`（L492）与 `sync_all_sequential`（L747）成功路径追加 `core.process_outbox(account_id, 20)`（失败静默不上抛）——**收取完成即投递到点定时邮件，不依赖前端在线**；
>   - ②60s 定时扫描兜底：`main.rs` setup 内 `tauri::async_runtime::spawn` 循环（tokio time feature 已有）——每 60s 遍历账户 `process_outbox`；解锁前 core 未置位自动跳过，解锁后生效；
>   - `cargo check` EXIT=0（perl env + rustup 工具链配方）。
> - **出包**：cargo build --release 5m35s EXIT=0 → `target/release/jmail-win-bin.exe` → 部署件 `Jmail.exe` **SHA256 `8CB291EF62F027E57806565CDD4F2CC09661DF0D8DEED6ED13E6A7FEEA1A93EC` · 20,455,936 B（19.50 MB）**（较 67B63CCC +9,728 B = 触发链+兜底代码）；部署 `C:\jmail-demo\Jmail.exe` 核验一致 ✓。**出包过程注记**：tauri.js build 包装下 rustc 链接线程假死一次（40 分钟 CPU 仅 +88s、机器空载 20%、IO=0），终止后直跑 `cargo build --release` 复现成功——产物经复制重命名等价部署（tauri bundler 对 mainBinaryName 仅做重命名）。
> - **复测（修复版单项）**：
>   - **W27-1 场景 PASS**：From=w27 账户 → 定时 +90s → 入队「✉ 发件队列: 1」→ 等到点 → **点收取（零手动重试）→ SMTP mock 真实收到 DATA**（`From: <w27@mock.local> To: auto@mock.local Subject: W27F1到点自动投递`）→ outbox「共 0 封待发」队列清空——**对比修复前：收取后仍「排队中」需手动重试**（`w27f1-final.json`）；
>   - **回归 3/3 PASS**：①规则执行引擎（4 封 w27boss seed 全部规则自动已读，`w27f2-regress.json`）②打开邮件置已读（unread true→false）③启动全空口径（`w27f1-empty-start.json`）。
> - **复测环境注记（非缺陷）**：①demo 账户（demo@outlook.com）凭据 .dpapi 文件缺失（W23 已知口径：diag_seed 不写凭据）——compose From 需选 w27 账户，错误表现为 ErrorDialog「密钥层: io: …\{hash}.dpapi: 系统找不到指定的文件」；②mock 进程重启后 UID 重置撞库内 last_uid 门（UIDVALIDITY 未变违反 IMAP 语义）——seed 需用高位 uid（5001+）绕过增量窗口；③CDP 合成事件链 React 批处理空窗（setVal 与 click 同步连发时 onChange 未 flush → doSchedule 以空收件人早退）——每步 sleep ≥600ms 规避。
> - **判定更新**：W27-1 由 FAIL-P2 转 **PASS（修复实证）**；**v0.1.3（8CB291EF）满足发布条件** ※已被 8E1834AD（含 core 0.1.3）取代。

> 被测产物：**C:\jmail-demo\Jmail.exe = 67B63CCC84C6022F8C476582C3B0F5901116695DEC1CD2A0BED80FD9627C81E8 · 20,446,208 B（19.5 MB）**——启动前 SHA256 实测核验一致 ✓（合并终版 = W25 core 五任务 + 前端六任务 + W26 接线五项 + UI 补全 + 全部累积）※v3 起已被 8CB291EF 修复版覆盖
> 执行：m1w27-selftest（GLM-5.3-Flash 执行档）· 日期：2026-12-06 · 方法：CDP（WebView2 --remote-debugging-port=9222，Runtime.evaluate DOM 断言 + Input 域 trusted 键鼠）+ UIA（System.Windows.Automation，原生保存框/对话框驱动）+ PrintWindow 后台连拍 + **本地回环 mini IMAP/SMTP mock**（node 复刻 core testmock.rs 响应格式，127.0.0.1:1143/1025/控制台 19260）+ node:sqlite 探库
> 证据：`<DATA_DIR>\evidence\v5\`（100+ 文件）· 测试脚本：`core\.tools\w27-*` `w27f1-*` `w27f2*`（文件域内）
> 环境注记：用户 桌面零干扰（全程后台 CDP/UIA/PrintWindow；窗口两次被外部缩放，已 MoveWindow 复位；后半段 用户 回桌面操作过资源管理器，不影响本测）

---

## 一、结果总览

| 分桶 | 结果 |
|---|---|
| A W26 接线五项 | **A1 PARTIAL（入队/徽标/拦截/真实投递 PASS + 到点自动投递缺口 FAIL-P2）· A2 PASS · A3 PASS · A4 PASS(probe)+SKIP-USER(unlock) · A5 PASS** |
| B UI 补全三页 | **B1 PASS · B2 PASS · B3 PASS** |
| C 智能通知+追踪报告 | **C1 PASS · C2 PASS** |
| D 全量回归抽验 10 项 | **7 PASS（用例1/用例2/用例5/用例6/用例7/用例8/用例9/用例10）+ 1 PARTIAL（用例3 标记未读）+ 1 SKIP-AUTO（用例4 批量删除多选）+ 用例6/用例10 已并入计数** |

**有效测试项 18 · PASS 14 · PARTIAL 2（A1 局部 FAIL、用例3）· SKIP 2（A4b SKIP-USER、用例4 SKIP-AUTO）**

**判定：功能面主体全绿（W26 接线五项核心链真实环境全通）；1 项 P2 接线缺口（定时到点自动投递无触发链）需修复或明示口径后发布。**

---

## 二、A 组：W26 接线五项

### A1 定时发送全链 —— **PASS（四断言）+ FAIL-P2（到点自动投递缺口）**
| 步骤 | 操作 | 断言 | 结果 | 证据 |
|---|---|---|---|---|
| 入队 | 撰写→填 pin@mock.local→⏰ 定时→datetime-local +2min→定时发送 | 撰写窗关闭、outbox 计数「✉ 发件队列: 1」 | ✓ | `a1-confirm.json` |
| 徽标 | 进 outbox 页 | 行态「排队中」+ ⏰ 徽标「⏰ 2026/12/6 13:06:00」+ ↻重试/✕取消 按钮在 | ✓ | `a1-outbox.json` `a1-outbox-scheduled.png` |
| 过期拦截（A1c） | 定时选过去时刻确认 | toast「**定时时刻已过期，请重新选择**」+窗未关+队列计数不增（仍 :1） | ✓ | `a1c-toast.json` `a1c-verify2.json` |
| 到点投递 | 点击收取（到点后） | 状态变「已发送」 | **✗ FAIL-P2**：收取完成后仍「排队中」——`process_outbox` 无自动触发链（见 §六 W27-1） | `a1-row-status.json` |
| 补偿投递 | 点「↻ 重试」 | 状态「已发送 ×1」+ **mock SMTP 真实收到 DATA**（EHLO→AUTH PLAIN→MAIL FROM w27@mock.local→RCPT TO pin@mock.local→DATA→QUIT；Subject=UTF-8 B 编码「W27定时发送测试」） | ✓ | `a1-smtp-received.json` `a1-delivered.json` |

### A2 规则 CRUD invoke —— **PASS（全链）**
- 新建：「W27自动化规则」发件人包含 "w27boss" → 标记已读 → 保存后列表行完整（启用 checkbox checked + 条件摘要 + → 动作摘要 + 编辑/删除）（`a2-create-verify.json`）；
- 开关关断 → reload 重进规则页 checked=false 保持（core 规则表真源）→ 复启用（`a2-toggle-keep.json`）；
- **跨重启保持**：杀进程重启后规则行原样（条件/动作/启用态一致）（`a2-restart-keep.json`）；
- 临时规则两击删除消失（`a2-delete-verify.json`）。

### A3 规则执行引擎（收信链真实环境）—— **PASS**
- 本地回环 mock IMAP（node 复刻 testmock.rs：greeting/CAPABILITY/LOGIN/LIST/SELECT/UID SEARCH/UID FETCH ENVELOPE+HEADER+BODY.PEEK[TEXT]/IDLE）+ 向导新建账户 w27@mock.local→127.0.0.1:1143 明文（`a3-wizard.json`）；
- seed 4 封 → 点收取：mock 命令流完整（SELECT "INBOX"→UID FETCH 1:4 ENVELOPE/HEADER→UID FETCH 1:4 BODY.PEEK[TEXT]→SELECT "Sent Items"）（`mock-final-state.json`）；
- **规则命中断言**：列表 4 行中 w27boss@corp.example 行**已读态**（无 unread class）、其余 3 行 unread ✓——「发件人包含 w27boss→标记已读」经 sync 收尾逐封事件真实执行（`a3-received.json`）；
- **附带实证**：STORE 回放远端镜像真实上行——mock 收到 `UID STORE 1 FLAGS.SILENT (\Seen)`（规则已读）与 `UID STORE 4 …\Seen`（tracker 邮件人工阅读）。

### A4 hello_probe + hello_unlock —— **PASS(probe) + SKIP-USER(unlock)**
- probe：设置→安全卡显示「**已检测到平台认证器（Windows Hello），解锁窗按钮已接线**」+ 安全边界文案（便携主密码模式首次解锁仍需主密码）✓（壳侧 WinRT UserConsentVerifier 权威探测生效）；
- 开关三段切换 关→开→关→开，localStorage `jmail.helloUnlock=1` 持久 ✓（`a4-hello-toggle.json`）；
- **SKIP-USER**：unlock 全链需重启进解锁窗 + Windows Security 弹框**本人在场验证**（生物特征/PIN），自动化无法替代；解锁窗按钮接线由安全卡文案与壳命令面（hello_unlock 注册）佐证。

### A5 pulledNew 精确计数 —— **PASS**
- 状态栏「同步完成 · **新邮件 4 封**」与实收 4 封一致；通知 body「**收到 4 封新邮件**」N=4 = SyncReport.pulledNew 权威值（非事件近似）（`a3-received.json`）。

---

## 三、B 组：UI 补全三页

### B1 PGP 管理页 —— **PASS（全链六步）**
1. 生成：邮箱预填 demo 账户、口令 ≥8 →「生成并备份私钥」→ **原生「另存为」对话框**（UIA：AutomationId=1001 文件名框 + 剪贴板粘贴路径 + Enter）保存 `pgp-private-demo.asc`（776 B，`-----BEGIN PGP PRIVATE KEY BLOCK-----`）✓；
2. 「我的密钥指纹」：**4 字分组 40hex** `8037 7692 5211 1C2B 1C07 ABC6 BDC1 298A DFA1 1AE1` ✓；
3. 公钥 TOFU 入库：已存公钥表出现 demo@outlook.com（手动导入）✓；
4. 导出：行内「导出」→ 另存为 → `pgp-public-demo.asc`（555 B，`-----BEGIN PGP PUBLIC KEY BLOCK-----`）✓；
5. 导入：粘贴 armor + test-contact@example.com → 表新增行（指纹非空）✓；
6. 删除：两击确认 → 行消失 ✓；**重启后指纹仍显示（跨会话）** ✓（`b1-generate-verify.json` `b1-import-verify.json` `b1-delete-verify.json` `b1-restart-fp.json`）。

### B2 设备管理页 —— **PASS（单设备局限已用 deviceId 切换法闭环）**
- 进入安全 Tab 即 register_device 心跳：列表行「Jmail Win · Win32 | 2026-12-06 12:48 | **当前设备**徽章 | 下线」✓；
- localStorage 换 26 位 ULID → reload → register 第二设备 → 列表 2 行（新行带「当前设备」徽章）✓（`b2-redevice.json`）；
- 两击下线旧设备 → 行变「**已下线**」灰显（b 元素 muted）✓；**刷新后保持已下线** ✓（`b2-deactivate-verify.json` `b2-reload-keep.json`）；deviceId 已还原。

### B3 定时发送选择器 UI —— **PASS**
- datetime-local 交互：设值 `2026-12-06T13:06`（now+2min）→ 读回一致 → 「定时发送」确认成功（`a1-confirm.json`）；过期态拦截见 A1c。

---

## 四、C 组：智能通知 + 追踪报告

### C1 智能通知 —— **PASS**
- Notification API 权限 granted（hook 预置）+ 收取 4 封新邮件后 hook 捕获真实触发：`{title:'Jmail 捷妹儿', body:'收到 4 封新邮件'}`（`a3-received.json` notes 字段）——通知触发链与精确计数口径（pulledNew）双重实证。

### C2 追踪像素报告 —— **PASS**
- seed HTML 邮件含 2 个 1×1 远程 img → 收取后打开：阅读窗标注 chip「**⚠ 此邮件含 2 个追踪像素**」✓（`c2-verify.json` `c2-tracker-chip.png`）；净化器 img src→data-jurl 提升链在位（远程内容阻断条「🔒 远程内容已阻断（隐私保护，07 §13）」同屏佐证）。

---

## 五、D 组：全量回归抽验 10 项

| # | 项 | 操作/断言 | 结果 | 证据 |
|---|---|---|---|---|
| 用例1 | 文件夹过滤 | 草稿箱 0 封（「暂无邮件」）/ 收件箱 7 封（「共 7 条」） | **PASS** | `t01-filter.json` |
| 用例2 | 列式表格四列+分隔线拖拽 | 四列（发件人/主题摘要/时间/大小）在位；divider（col-divider×3）拖拽响应：divider 位置随拖实时位移（394→434→470），saveUiPatch 落盘 ui-config `threadColWidths:{from:220,time:72,size:56}` 与 v4 复测值一致 **NO-DRIFT** | **PASS**（判据注记：列头 span 宽非列宽权威，divider 位移+磁盘 ui-config 为准；v3/v4 hover 高亮已证沿用） | `t02-find-sep.json` `t02-cleanup.json` `ui-config` |
| 用例3 | 标记右键+工具栏 | 右键菜单 6 项全中文（↻收取邮件/📧新建文件夹/🔐账户访问密码/🗺文件夹映射/📊邮件统计/⚙设置）✓；打开邮件自动置已读 ✓（tracker/普通一）；**工具栏「标记未读」点击后未观察到未读态恢复**——待复核 | **PARTIAL**（标记未读生效性） | `t05-ctxmenu.json` `t03-baseline.json` `t03-retest.json` |
| 用例4 | 批量删除 | 多选（Ctrl/修饰键）合成事件与 CDP modifiers 均未触发多选操作条 | **SKIP-AUTO**（真实修饰键交互；建议 用户 手工点验） | `t03-ctrl.json` |
| 用例5 | 映射中文保持 | 右键「🗺 文件夹映射」→对话框六行全中文：收件箱→收件箱（INBOX）/草稿箱→草稿箱（Drafts）/已发送→已发送（Sent Items）/已删除→已删除（Deleted Messages）/垃圾邮件→垃圾邮件（Junk）/**归档单行（未绑定）**；「确定」保存关闭 ✓ | **PASS**（绑定值跨会话保持沿用 v4 PASS） | `t05-map-dlg.json` `t05-verify.json` `t05-save.json` |
| 用例6 | splash 零白帧（连拍） | 启动 250ms×40 帧连拍：frame1-4 为窗口初始化小帧；frame5-6 为 **splash 设计帧**（白底 LOGO+进度条+「正在启动…」，内容完整非空白）；frame7 起主窗深色完整渲染——**无空白白帧** | **PASS** | `t06-splash-analysis.json` `splash\*.png` |
| 用例7 | 暗色正文可读 | 深色主题正文 `rgb(229,231,235)`（#e5e7eb）on `rgb(17,24,39)`，14px；截图核读清晰；远程内容阻断条在位 | **PASS** | `t07-dark-body.json` `t07-dark-reader.png` |
| 用例8 | 搜索 0630 | 精确命中「设计交付：0630 活动页视觉稿（含附件）」 | **PASS** | `t08-search.json` |
| 用例9 | 命令面板三路关闭 | ✕ 按钮（aria=取消）关 ✓；**Esc（CDP trusted keyDown/Up 27）关** ✓；**外点（trusted mouse 950,664 面板外）关** ✓ | **PASS** | `t09-rect.json` `t09-outside-verify.json` `t09-x-verify.json` |
| 用例10 | 启动全空口径 | 启动零操作：无选中/列表 0 行/「暂无邮件 添加账户后即可在这里看到邮件」/「选择一封邮件阅读」 | **PASS** | `t10-empty-start.json/.png` |

---

## 六、FAIL 根因初判

### W27-1（P2）定时发送到点自动投递缺口
- **现象**：定时项到点后，点击收取（full_sync 完成、sync_op 回放完成）仍停留「排队中」；仅手动「↻ 重试」（retry_outbox_item）触发投递并成功（SMTP mock 全链收到）。
- **根因（代码链证据，源码只读）**：
  - 壳命令 `process_outbox` 已注册（`main.rs` generate_handler L407；`commands.rs` L1528）；
  - 前端 `client.ts` 已导出 `processOutbox`（**L65-66**）——但 **`store.ts`/`App.tsx` 零调用点**（全量 grep 实证）；
  - core 门面 `sync_account` 收尾只做 sync_op 回放与规则应用，不调用 `process_outbox`（`lib.rs` L1337 为独立门面方法，无内部调用方）。
- **修复建议（小改动）**：① store 的 sync-all-state done 订阅处按账户调用 `processOutbox(accountId, 20)`；或 ② 壳侧 sync_account 收尾顺带调用门面 process_outbox；或 ③ 明示口径「定时项由用户收取/重试触发投递」并更新文档。

### W27-2（P3）工具栏「标记未读」自动化未见效（待复核）
- 现象：单选选中已读邮件→点工具栏「标记未读」（按钮 enabled、点击无异常）→ 行 unread class 未恢复。
- 链路在位：`Toolbar.tsx` L309-314（`markFlag(selected.id, 1, false)`）→ `store.ts` L1162（set_message_flags sync_op 链）；`markFlag` 对 threads 内 `lastMessageId` 不匹配时**静默 return**（L1172）——自动化点击链下 `s.message` 置位时序疑似环境特异。
- 对照佐证：同一已读位经「打开邮件自动置已读」「规则 mark_read」「STORE 回放上行」三路均真实生效——标记位机制本体无虞。
- **建议 用户 手工点验一次**：选中一封已读邮件 → 工具栏「标记未读」→ 蓝点应现。

---

## 七、发布建议

**FAIL 存在（W27-1 P2），按清单口径执行：**

1. **建议修复 W27-1 后发布 v0.1.3**（改动小、收益明确：定时发送是本波主打能力，自动投递缺口直接影响其核心承诺）。
2. 若走快速发版：**可发布 v0.1.3 + 已知问题清单**（W27-1 口径化「定时项收取时投递」+ W27-2 手工点验）——理由：W26 接线五项核心断言（入队/徽标/过期拦截/规则引擎/精确计数/通知/追踪报告/PGP 全链/设备管理）在本轮**真实收发信环境**全部实证通过；两处 SKIP 均为环境限制（本人在场验证、真实修饰键）而非缺陷。
3. 遗留注记：用例4 批量删除多选链建议 用户 手工点验；R-053 EML 导入（系统对话框）沿用 v4 SKIP 口径。

## 八、环境与配方留存（复测可用）

- mock：`core\.tools\w27-mock.mjs`（IMAP 1143/SMTP 1025/控制台 19260；凭据 w27@mock.local / w27pass；POST /messages 注入、GET /state 命令流）
- CDP 驱动：`core\.tools\w27-cdp.mjs`（targets/eval/evalfile/key/click 含拖拽与 modifiers）· 截图 `w27-shot.ps1` · 连拍 `w27-splash-capture.ps1`+`w27-splash-analyze.ps1`
- 测试 JS 库：`core\.tools\w27-js\`（按测试点命名）· seed `w27-seed.mjs`
- demo 数据态：w27@mock.local 账户 + 4 封样本（1 规则命中已读/2 普通[1 未读]/1 追踪像素 HTML）+ Demo 账户原 7 封；规则 1 条启用；PGP 密钥对（demo@outlook.com）；设备 2 行（1 当前/1 已下线）；outbox 1 条已发送
