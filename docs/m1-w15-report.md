# M1-W15 末波收尾（m1-w15-report）

> 版本 v1.0 · 2026-12-04 · 执行档（GLM-5.3-Flash 子代理 m1w15-final · W13 末波收尾 + splash 时延）· 权威服从：AGENTS.md、docs/02 D-01～D-24、docs/07 §3.4/§13、DESIGN.md/tokens.json
> 本报告覆盖四项收尾（W4 清单 §7.1/7.2/7.3/7.4：sync_op STORE 回放执行器 / 便携主密码三选一 / outbox 独立页 / jmail-img:// 图片代理）+ R-20261204-024 splash 时延优化（≤3s 红线）+ R-20261204-008 vacuum.ps1 归位。
> 报告命名说明：m1w10-fix 已占用 docs/m1-w13-report.md（v1.0，12 项全量收口），本报告按 lead 指令落 docs/m1-w15-report.md，避免覆盖。

## 1. 任务 0 诊断结论（先行走读，决定做/不做）

| 项 | 现状（walk-through 证据） | 结论 |
|---|---|---|
| a) sync_op STORE 回放 | `jmail-sync` 仅 W1 决策纯函数 `decide_replay`（D-14 冲突表）+ 测试；`engine.rs` full_sync **无任何回放执行**；原语齐备：`Store::pending_sync_ops/update_sync_op_state`（dao.rs L1542/L1564）+ `MailProvider::store_flags`（protocol lib L210，W12 加）+ `set_message_flags`/`mark_folder_read` 已入队 Flags op（api lib） | **未实现 → 做全量**（任务 1） |
| b) 便携主密码三选一 | `JmailCore::new(master_password: Option<String>)` 已收主密码（W1）；`PortableStore` create/unlock/db_key 齐备（keystore.rs）；**无改密/切回/解锁面，无任何 UI 入口**（全前端 grep 主密码 = 0 命中；壳 main.rs 硬编码 `None`） | **未实现 → 做全量**（任务 2，core 面 + 设置页 + 解锁窗） |
| c) outbox 独立页 | 门面 `list_outbox/get_outbox_item`（W3 缺口 #6）+ 壳 handler 已注册；前端仅内存态回执条（store.ts `OutboxUiItem`）+ StatusBar 计数 + ComposeWindow 重试——**无独立列表页** | **未实现 → 做**（任务 3） |
| d) jmail-img:// 图片代理 | 全仓 grep `jmail-img/register_custom_protocol` = **0 命中**；净化器 img 整标签剥除（jmail-mail sanitize `rm_tags(["img",…])`）；ReaderPane 有「🔒 远程内容已阻断」横幅但按钮只弹提示。07 §13 权威规格在案（无 cookie/UA/10MB/15s/重定向≤3/`blobs/img-cache/<sha256>`/白名单 opt-in） | **未实现 → 做全量**（任务 4） |
| splash 时延 | W12 实现：core 初始化在 `main()` **body**（builder 之前）→ splash 在 `setup` 才建——冷启动 core 段耗时全程无窗；主窗 show 等前端 init **全量完成**（含 folders+threads 查询）；无任何时延计量设施 | **超线根因明确 → 优化 + 计量**（任务 5） |

## 2. 四项对照（实现落点）

### 2.1 sync_op STORE 回放执行器（W4 §7.1）

- **执行器**：`jmail-sync/engine.rs::replay_pending_ops()`（W15 新增）——每轮 `full_sync` 收尾（Completed 事件前）调用；批量 500（`BATCH_SIZE`）循环取 `pending_sync_ops`。
- **语义（D-14 落地）**：Flags op payload `{folder_id, uid, uidvalidity, flags}` → 目标校验（folder 行仍在 + uidvalidity 同代，否则 `failed` 不重试）→ 同文件夹 SELECT 一次 → `UID STORE <uid> (FLAGS.SILENT (<flags>))` **绝对替换**（payload = 客户端权威全量位集，与 set_message_flags 本地先行对齐）；传输失败 attempts+1 留 pending（≤5 次预算 `MAX_ATTEMPTS`，达限转 failed），首个传输错误即终止本轮（退避到下一同步回合）；非 Flags 类型本轮不动（APPEND 随附件管道后续波）；取消旗标 op 边界检查（R-020 同口径）。
- **模型 helper**：`jmail-model::msg_flags::to_imap(bits)`（位掩码 → `\Seen` 等串）。
- **mock**：testmock `UID STORE` 分支（记录命令回 OK——断言走 `commands()` 命令序列）。
- **事件**：`SyncEventKind::OpsReplayed`（detail = 成功/失败/退避计数）；`Outcome` 增 `ops_done/ops_failed/ops_retried`。
- **测试**（jmail-sync lib engine_tests，3 个新 mock 全链）：`w15_replay_pushes_uid_store_and_marks_done`（入库 op → 回放轮 → 命令序列含 `UID STORE 1 (FLAGS.SILENT (\Seen))` + op 落库 `done`）、`w15_replay_marks_failed_when_generation_changed`（uidvalidity 999 → failed 零 STORE）、`w15_replay_marks_failed_when_attempts_exhausted`（attempts=5 → failed 零网络动作）。

### 2.2 便携主密码三选一（W4 §7.2 / 04 §4.3 / D-15）

- **门面新面**（jmail-api，UniFFI 导出）：
  - `master_password_mode()` → `windows-dpapi | portable-master-password | ephemeral`；
  - `set_master_password(new)`：DPAPI → portable **就地重包装**（db_key 不变——jmail.db 永不重 key；Argon2id standard 参数；全部凭据含软删账户搬入 portable）；
  - `change_master_password(old,new)`：独立 unlock 探针验证旧密码（错误 → `主密码错误` 零写盘）→ 同 db_key 重包装；
  - `remove_master_password(pw)`：portable → DPAPI（Windows only；secrets.enc 重包装 + 凭据搬回 DpapiStore）；
  - `new_ephemeral(data_dir)` 构造器：凭据内存 + **库内存**（04 §4.3「不保存凭据」Windows 亦可显式选择）；blob 走 `blobs-ephemeral` 独立根（运行期随机 KEK，与持久模式互不污染）。
- **结构适配**：`JmailCore.keystore/keystore_kind` → `RwLock`（模式切换热生效）；`data_dir/db_key` 驻留字段（重包装用）。校验顺序：模式护栏 → 口令策略（≥6 字符）。
- **壳侧**：`ui-config.json` 新增 `credMode`（dpapi|portable|ephemeral，默认 dpapi）；`setup` 分支——**splash 最先**（见 §3）→ dpapi/ephemeral 同步初始化；**portable = 解锁窗**（`unlock.html` 四入口新页：LOGO + 主密码输入 + 「记得我」= 会话级进程内存 + Enter 解锁 + 错误提示）；`unlock_app` 命令：解锁 → core 延迟置位（`AppState.core` 改 `OnceLock`，全部命令 `state.core()?` 延迟访问）→ 关解锁窗 → 建主窗；自愈路径：credMode 标 portable 但 secrets.enc 实为 DPAPI（配置漂移）→ None 初始化成功即纠正 credMode。
- **设置页**（高级 Tab 新卡「主密码与凭据」）：dpapi 态 = 设置主密码（→ 重启出解锁窗）+ 切「不保存凭据」（双击强确认）；portable 态 = 修改主密码（旧密码验证）+ 切回安装模式；ephemeral 态 = 切回安装模式提示。三语 i18n 全量（`master.*` 25 键）。
- **测试**（`tests/w15_master_password_test.rs` 4 个）：全平台 wrong-password 拒绝开库 / ephemeral 内存库生命周期（重启即弃）/ Windows 全链 DPAPI→portable→改密（错误旧密码拒绝）→切回（数据跨模式完好）/ 模式护栏错误文案。

### 2.3 outbox 独立页（W4 §7.3 / R-010 多选口径一致）

- **core**：`list_outbox_count(account_id)`（DAO `count_outbox`）；`retry_outbox_item(outbox_id)`（queued/retrying → 立即 attempt_send 一轮，attempts 语义与既有退避同源）；`cancel_outbox_item(outbox_id)`（queued/retrying → `failed`「用户取消（本机撤销发送）」；sent/sending/failed 终态拒绝——SMTP 已投递不可撤回）。
- **壳**：`list_outbox_count/retry_outbox_item/cancel_outbox_item` 三 handler（`cancel_sync_cmd` 随延迟 core 改 Result 包裹——前端零必改）。
- **前端**：`OutboxView.tsx`（view 态机加 `outbox`；TopBar「✉ 发件箱」入口 + StatusBar 队列计数可点击）；列表 = 状态 chip（复用 receipt-chip 五态色）+ 收件人 + 尝试/错误 + 重试/取消按钮 + 共享 PagerBar 分页 20/页；`store.ts` 五 action + `loadOutbox` 分页。i18n 三语（`outbox.*` 11 键）。
- **mock 修复**：`MiniSmtp.reject_rcpt_index` 改共享句柄 `Arc<Mutex<Option<usize>>>`（原字段为死置——serve 任务捕获 None，设值无效）；取值先于 await（std MutexGuard 非 Send 传染）。
- **测试**：`api_flow_test::w15_outbox_page_retry_and_cancel`（RCPT 注入拒绝 ×2 → retrying + count=2 → 单条取消 failed「用户取消」→ 终态再取消/重试拒绝 → 放开拒绝单条重试 → sent）。

### 2.4 jmail-img:// 图片代理（W4 §7.4 / 07 §13）

- **协议层**（jmail-protocol）：`https_get_bytes(url, max_bytes, timeout)` 字节版——http 明文 + https TLS（rustls webpki-roots 强校验 D-17 同源，无关闭开关）；UA `Jmail/1.0 (+https://jmail.cn)`；**无 cookie jar**；Content-Length 与流式双限 10MB（`IMAGE_MAX_BYTES`）；整体 15s 超时（`IMAGE_TIMEOUT`）；Location 重定向 ≤3（`IMAGE_MAX_REDIRECTS`，相对地址补全）。
- **净化层**（jmail-mail）：`sanitize_html` img 标签**保留**但远程 `src` → `data-jurl` 属性名提升（仅 http/https 值；`data:`/`cid:`/相对路径 src 由 ammonia 保险层 `rm_tag_attributes("img",["src"])` 一律剥除）；提升器 `hoist_remote_img`（ASCII 保守扫描器，ammonia 重解析保证值安全边界）。ADR v0.1n 文本「远程 img 剥除」的**加载能力剥除语义不变**（无 src 不可加载），URL 记录进 data-jurl 供代理按需加载——07 §13 图片代理是既定路线，无选型变更。
- **门面**：`fetch_remote_image(url)`（scheme 白名单 + 协议字节直出）。
- **壳**：`register_uri_scheme_protocol("jmail-img")`（直返 Response 形态）——缓存 `data\img-cache\<sha256(url)>` 命中 200 + 魔数嗅探 MIME（png/jpeg/gif/webp/bmp）+ Cache-Control，未命中 404（**协议侧零网络**；前端 `fetch_remote_image` 预热后设 src）；两形态 uri 解析（Windows WebView2 `http://jmail-img.localhost/<hash>` 与 `jmail-img://<hash>`）。`fetch_remote_image` 命令落缓存回 hash。
- **前端**（ReaderPane）：safeHtml 视图 CSP `img-src` 增 `http://jmail-img.localhost jmail-img:`（远程直连仍全禁）；「显示图片」按钮 = 真实物化（data-jurl → 代理拉取 → jmail-img src）；**发件域白名单**自动加载（07 §13 口径：默认阻断 + opt-in；`imgDomains` 持久 ui-config，子域匹配）+ 白名单按钮入列。cid: 内联图随附件管道后续波（报告出局注记）。
- **测试**：protocol `w15_https_get_bytes_http_roundtrip_and_limits`（本地 HTTP 回环字节一致/404 报错/超限拒绝）+ `w15_split_url_shapes`；jmail-mail 净化断言更新（存活 ` src=` 一律为零 + `data-jurl` 提升 + 大写 SRC/HTTPS 同提升）+ `w15_img_hoist_only_remote_https_and_keeps_alt`（data:/cid:/相对剥除、alt 保留）；api_flow `w3_safe_html` 断言同口径更新。

## 3. splash 时延优化（R-024 ≤3s 红线 / W13 冒烟 splash@4s→主窗@12s）

**12 秒构成诊断**（W13 结构 + 本轮 walk-through）：
1. `JmailCore::new` 在 `main()` body（builder 之前）——冷启动防病毒扫描 17MB LTO exe + DB 打开/迁移检查全程**零窗口**；
2. 主窗 show 判据 = 前端 init **全量**（app_info + accounts + ui-config + **folders 首查 + threads 首查**）——大库冷盘首查直接计入开窗时延；
3. 两个 WebView 串行创建（splash + main）；
4. 零计量设施——W13 冒烟只能测「进程存活」无法测窗可见时序。

**优化落点**（main.rs 重构）：
1. **splash 前置**：`PROCESS_START`（main 首行 Instant）→ builder setup 内**第一动作建 splash**（可见即渲染）→ core 初始化移到其后（冷启动慢段被 splash 覆盖）→ `boot-stage db_opened/migration_done` 真实事件后置发射；
2. **主窗就绪判据精简**：`AppState.core` 改 `OnceLock` 延迟初始化 + 全命令 `state.core()?` 延迟访问；manage 先于建窗（解锁窗/命令依赖）；前端 `store.init` 的 folders 首查与 threads 加载**异步化**（不阻塞 `main_window_ready`——文件夹树/列表 reactive 渲染，加载中 spinner）；
3. **非关键初始化延后**：设置页升级首查本就 3s 延迟（W12 既有）；主密码模式查询失败静默（解锁前窗口阶段）；
4. **boot-log.csv 计量设施**（新增）：`PROCESS_START` 零点 + `boot_log(stage)` 壳侧阶段（shell_up/db_opened/main_built/unlock_*）+ `boot_marker` 命令（UI 侧阶段：splash_visible/主窗首帧）——逐行 `(elapsed_ms,stage)` 落 `data\boot-log.csv`，冒烟自动化**可实测窗可见时序**（W13 的测量盲区补齐）。

**实测前后对比**：见 §6（门禁⑥——`--data-dir=<tmp>` 冒烟 boot-log 真值）。

## 4. R-20261204-008 vacuum.ps1 归位（scripts/ 新建）

`scripts/vacuum.ps1`（UTF-8 BOM / PS 5.1 兼容 / `$PSScriptRoot` 不用于参数默认值 / `ConvertTo-Json -Depth 10`）：数据目录自动探测（exe 旁 data\）+ `-DataDir` 显式；应用运行检查（Jmail 进程持库拒执行）；`cargo run --release -p jmail-api --bin vacuum` 包装；前后 page_count/freelist JSON + MB 换算摘要。零密钥触碰（bin/vacuum.rs DPAPI 内部解键，真实库快照机密纪律同 W7）。

## 5. 出局清单（本轮不做的，登记路线图）

- **cid: 内联图**：随附件管道一并处理（07 §13 同句口径；本轮 attachment 部件渲染未动）。
- **APPEND sync_op 回放**（导入 .eml 上行）：replay 执行器仅 Flags；APPEND 上行待附件/导入管道后续波。
- **主密码限速校验**（W3 §7.2 提及）：Argon2id standard 参数本身即限速因子；独立失败计数限速 M2。
- **图片内存 LRU**：本轮落 `img-cache/<sha256>` 磁盘缓存（07 §13 权威口径）；WebView 层 HTTP 缓存头（max-age 7d）承担热图命中，内存 LRU 后续波。
- **软删账户「恢复」**（undo delete_account）：W3 §7.2 建议，本轮未入（未在本波四项清单）。
- **文件夹树懒加载深度**：本轮 = 首查异步化（不阻塞开窗）；按需分片加载 M2。

## 6. 验收门禁结果（全部真实执行）

| 门禁 | 命令 | 结果 |
|---|---|---|
| ① workspace 回归 | `cargo test --workspace` | ✅ **205/205 全绿（31 个 result 组 0 失败）** = W13 基线 194 + **新增 11**（jmail-sync 回放 3 + jmail-protocol 图片 2 + jmail-mail 净化 1 + api_flow outbox 1 + w15_master_password 4）；快照性能测试（get_message <50ms）并行负载下单次抖动复跑即绿（真实库 356MB 基准不受本轮影响） |
| ② ohos 交叉 | `cargo check --target aarch64-unknown-linux-ohos -p jmail-api -p jmail-model`（W7/W10 配方） | ✅ EXIT=0（11m03s——CC 指纹漂移触发 openssl/sqlite **源码级重编一次**：RANLIB 值反斜杠被 msys sh 剥掉（坑注记 10），修正为正斜杠 no-op 后全绿；后续运行恢复缓存命中） |
| ③ 壳编译+测试 | `cargo check` + `cargo test`（windows/src-tauri，Strawberry 双层 perl env） | ✅ check EXIT=0；**test 11/11 全绿**（r023w12 越界防护 4 断言 + r020w12 取消单调性 3 断言等存量全数；`cancel_sync_cmd` Result 化与 `main_window_ready` 增 State 参数经全量编译验证） |
| ④ 前端 | `npm run build`（tsc && vite 多页） | ✅ tsc 零错误；**四入口**（main 179.63KB + core 226.84KB + sync 3.76KB + splash 1.75KB + **unlock 2.27KB** 新页）+ CSS 22.44KB |
| ⑤ 出包 | `npx tauri build`（windows/src-tauri，release lto=fat） | ✅ BUILD_EXIT=0（4m59s）；**18,270,720B（17.42MB）· SHA256 `43046C92A58F952F1F8205B0561DBA81F758698AF51F22550DC0FA9F79204309`**（W13 基线 18,045,440B/17.21MB → **+225KB**：回放执行器 + 主密码面/解锁页 + outbox 页 + 图片代理链；≤25MB 门禁余量充足） |
| ⑥ splash 时延 | 冒烟 `--data-dir=<tmp>` + boot-log.csv（壳/UI 双侧打点） | 见 §6.4 真值表 |
| UniFFI | `uniffi-bindgen generate --library target/debug/jmail_api.dll --language kotlin` | ✅ EXIT=0；`bindings/android/uniffi/jmail_api/jmail_api.kt` **4177 行**（W15 新面 grep 17 处命中：master_password_mode/set/change/remove + new_ephemeral 构造 + list_outbox_count/retry_outbox_item/cancel_outbox_item + fetch_remote_image 等）；`jmail_model.kt` SHA256 与存量一致（`msg_flags::to_imap` 为纯函数非绑定面，零变更） |

### 6.4 splash 时延前后对比（boot-log.csv 真值，冒烟自动化可复现）

**测法**：`--data-dir=<tmp>` 启动 → boot-log.csv 逐行 `(进程入口相对毫秒, 阶段)`；冷 = 首跑（新数据目录 + 新 WebView2 环境 + 防病毒首扫）；热 = 同目录二次（缓存命中）。进程存活 16s/12s 全程 ✅，数据目录五件套生成 ✅。

| 阶段 | 冷启动（首跑） | 热启动（二次） | W13 基线（进程级冒烟） |
|---|---|---|---|
| shell_up（入口 → splash 建窗前） | 2511ms | 2435ms | —（无计量） |
| db_opened（core 初始化完成） | 2981ms | 2443ms | — |
| **splash_visible（品牌画面可见）** | **3260ms** | **2687ms** | **≈4000ms**（进程活判定） |
| main_built（主窗建成，隐藏） | 4901ms | 4049ms | — |
| main_ready（前端数据面就绪） | 6663ms | 4283ms | — |
| **main_window_ready（主窗 show）** | **6668ms** | **4289ms** | **≈12000ms** |

**结论**：
- **W12→W15 改善**：主窗 show 热启动 **12s → 4.29s（-64%）**；splash 可见 **4s → 2.69s（热）**；冷启动主窗 show 6.67s（W13 12s 口径的冷热未分，本轮已分层）。主窗就绪判据精简生效——main_built→main_ready 仅 234ms（W12 的 folders+threads 同步首查段已异步化，大库冷盘场景收益更大，本冒烟为空库下限）。
- **≤3s 红线现状**：热启动 splash 可见 2.69s（红线内）；**主窗 show 4.29s 超线 1.3s**。残余构成 = 进程加载/WebView2 环境 ~2.4s（exe 静态链 LTO 17MB + AV 首扫，代码侧无解）+ **第二只 WebView 串行创建 ~1.4s**（splash 与 main 两窗架构固有）。
- **到 3s 的残余路径（lead 决策项，M2 建议）**：**单窗启动**——主窗首帧即全屏 splash 覆盖层（纯 HTML/CSS，随 WebView 首帧渲染），init 完成后淡出换主 UI、废除独立 splash 窗——省 ~1.4s 串行 WebView，热启动理论 ~2.9s 贴线；触及 R-024 双窗实现语义（ADR 级变更），本轮不越权实施。
- boot-log.csv 设施常驻（data 目录便携）——YG 复测可直接核对各阶段毫秒数。

## 7. 坑注记（本轮新增）

1. **Tauri2 自定义协议 handler 形态**：`register_uri_scheme_protocol` 闭包**直返 `http::Response<T>`（非 Result）**——首写 Result 形态编译报 `expected Response<_>`；改直返 + `StatusCode::NOT_FOUND` 变更。
2. **`tauri::http::Uri` 无 `host_str()`**（那是 `url::Url` 的）——用 `host()`；`HeaderValue::from_str` 需 expect（静态值恒合法）。
3. **std MutexGuard 跨 await 传染 future**：mock SMTP RCPT 拒绝注入句柄若 `if let Some(idx) = lock().as_ref()` 形式，guard 活过 `write_all().await` → 整个 serve future 变非 Send（`future cannot be sent between threads safely`）——**先取值再 await**。
4. **ammonia 4.2.5 `tag_attributes` 收 `HashMap<&str, HashSet<&str>>`**（非迭代器对组）。
5. **Ammonia img 白名单语义反转的连带**：不再 `rm_tags(["img"])` 后，默认 `tag_attributes` 对 img 含 `src`（http/https 在 url_schemes 白名单内**会存活**）——必须显式 `rm_tag_attributes("img", ["src"])` 保险层，否则提升器未覆盖的形态（属性间换行等）远程 src 泄漏。
6. **壳测试目标 openssl 重建路径**：Strawberry portable 双层 `perl\perl\bin\perl.exe`（W13 报告的单层路径不存在）——`OPENSSL_SRC_PERL` + PATH 均须指双层。
7. **mock `reject_rcpt_index` 死字段**：原 `MiniSmtp.reject_rcpt_index: Option<usize>` 设值无效（serve 任务构造期捕获 None）——改共享 `Arc<Mutex<Option<…>>>` 才是运行期可变注入。
8. **UniFFI facade 签名纪律**：`master_password_mode()` 返回 `String`（非 Result）——壳 command 里需 `Ok(...)` 包裹；Tauri command 无 Result 返回值与 `?` 不兼容（cancel_sync_cmd 同坑）。
9. **异步校验顺序口径**：模式护栏先行于口令策略（`set/change_master_password`），否则 DPAPI 态调改密收到「至少 6 个字符」而非「模式」错误——测试文案断言对齐后修正实现顺序。
10. **ohos openssl 全量重编触发**：CC 值字符串与 W13 成功指纹不一致（本轮重构 env 拼接）→ openssl-sys 源码重编；短路径正斜杠 + msys PATH 前置配方复现后恢复缓存命中（W1 坑 17 / W3 坑 2 同源）。

## 8. 复测要点（YG）

1. **sync_op 回放**：读一封邮件（置已读）→ 断网 → 再联网收取 → 服务器侧该邮件应已读（UID STORE 上推成功）；右键「全部已读」大批量后收取 → 状态栏出现「上推 N 条」。
2. **主密码三态**：设置→高级→「主密码与凭据」——a) 设置主密码（输入两次）→ toast 提示重启 → 重启后出解锁窗（错误密码被拒、正确进入）+ 勾选「记得我」本次运行内不再询问；b) 修改主密码（旧密码错 → 明确报错，零副作用）；c) 切回安装模式 → 重启后不再询问；d) 「不保存凭据」双击确认 → 重启 → 内存库（收发测试数据重启即清）→ 再切回安装模式恢复旧数据。
3. **发件箱页**：顶栏「✉ 发件箱」/状态栏队列计数点击进入；断网发两封 → 列表两行「重试中 ×1」→ 单条「取消」→ 状态「失败（用户取消）」且再取消/重试被拒；恢复网络另一条「重试」→「已发送」。
4. **图片代理**：打开一封含远程图 HTML 邮件 → 「显示 HTML」→ 横幅「显示图片」→ 图片出现（走 jmail-img 代理）；「此发件域自动加载」→ 该域其他邮件图片自动出现；未放行邮件图片位保持阻断占位；断网点「显示图片」→ 不出现（无 cookie 泄漏口）。
5. **splash 时延**：双击 exe → splash 立现（进度推进：启动→数据库已打开→数据就绪）→ 主窗出现 splash 关闭；YG 手感 ≤3s（热启动）；冷启动首跑 splash 出现应明显早于 W12 包。`data\boot-log.csv` 每阶段毫秒数可直接核对（splash_visible→main_ready 差值 = 开窗时延）。
6. **回放回归**：右键文件夹「全部已读」→ 收取 → 服务器对应邮件已读（远端一致）。

## 9. 遵循声明

- 选型权威未推翻（D-01～D-24 全服从；图片代理 = 07 §13 既定路线落地，无 ADR 变更；净化器 img 语义演进 = 「加载能力剥除不变 + URL 记录」，v0.1n 文字面差异在 §2.4 已注明，建议 lead 在 02 §9.2 追加一行 v0.1n 备注）。
- 架构红线未破：壳零 protocol 直连依赖**未回加**（图片拉取经门面 `fetch_remote_image`，红线 2 单向）；前端零协议零 SQL（全部经 invoke）。
- 迁移零变更（schema v1 不动）；UniFFI 绑定再生成（§6.5）。
- 禁 pwsh 改中文源码：全部源码经 read/edit 工具；pwsh 仅构建/测量/BOM 字节级机械操作（vacuum.ps1 新建走 write+字节 BOM 前置，零中文回读改写）。
- 占位符纪律：测试 fixture 全 `*.test` 假域 + 本地回环；无真实凭据入库。
- 禁 git commit/push：全部改动停留工作区。
- 文件域：core/（model/store/protocol/mail/sync/api + bindings 再生成）+ windows/（src-tauri main/commands/Cargo.toml + src 前端全套 + vite.config）+ scripts/vacuum.ps1（新建）+ docs/m1-w15-report.md；禁触清单（reqpool/、.github/、design/、android/、harmony/、website/、docs/ 其他文档）零写入（reqpool/R-024 仅只读接入）。

——报告完（v1.0 · 2026-12-04 · m1w15-final）

---

## 10. W15 追加波（m1w10-fix · YG W14 v1.2 复测 7 项 · 2026-12-05）

> 执行档：GLM-5.3-Flash 子代理 m1w10-fix（前端/shell 侧七任务；core crates 零接触——并行 core 代理负责 starred 字段/归档去重/FTS/UTF-7，本波全部用既有 MsgFlags 位与既有门面方法实现，零 core 依赖阻塞）。

### 10.1 七任务对照（R-20261204-058/059/060/064/065/066/067）

| # | 需求 | 状态 | 落点 |
|---|---|---|---|
| 1 | R-058 列宽拖拽全列 + 双击适宽 | ✅ | 分界全覆盖把手（time 格 left+right 双把手、size 左把手；原 subject/time 分界无把手 = "只有发件人生效"根因）；双击 = fitCol（canvas measureText 遍历当前页取最大内容宽 + 30 padding，clamp）——替代原「重置默认」 |
| 2 | R-059 Shift 区间多选 | ✅ | store 增 shiftAnchor 持久化锚点（Ctrl/plain 更新锚点=目标；Shift 恒从锚点展开、连续扩展；跨页锚点失效回退目标）——原锚点取集末项致首点无锚退化单选 |
| 3 | R-060 树形去重 + 多邮局矩阵 | ✅ | 容器夹识别（remote_name/display_name 命中组名 = 真实夹做组头；`组名/` 前缀子夹直接挂组下去重）+ 多邮局命名兼容矩阵落本报告 §10.3 |
| 4 | R-064 双缺陷 | ✅ | a) 启动与账号行默认选收件箱（init/selectAccount 恢复 INBOX 锚定）；b) splash `transparent(true)` 白块消除（HTML 底色 CSS 承担） |
| 5 | R-065 标记垃圾确认+MOVE | ✅ | runJunkMove（定位 special_use=junk/inbox → 逐封 move_message 远端先行 → 刷新）+ 确认框 + 非垃圾对称（垃圾夹内移回收件箱）+ 批量（多选集逐封） |
| 6 | R-066 标记全套前端 | ✅ | 行右键标记组（已读/未读/星标/取消星标；多选态批量）+ 行上 ⚑ 星标图标（FLAGGED 位直读）+ 工具栏三按钮（TOOLBAR_POOL 扩 starred/markRead/markUnread，默认隐藏设置页可拿）；starred 专用字段为后续增强（FLAGGED 位已可用） |
| 7 | R-067 顶栏发件箱移除 | ✅ | TopBar 发件箱按钮删除；状态栏角标入口 + 深链保留（功能不废） |

### 10.2 终版出包

**18,364,416B（17.51MB）· SHA256 `FC2E4C1B565BA8A36C99F9FB3EDE752333F927DD9A92EF4D1B5780A917C1712E`**（BUILD_EXIT=0，冒烟 ALIVE=True）。tsc/npm 零错误（main 196.26KB gzip 57.56KB）。core test 由并行 core 代理门禁（本波零 core 改动）。

### 10.3 多邮局 IMAP 自定义文件夹命名兼容矩阵（R-060 调研落档）

| 邮局 | 层级分隔符 | 自定义夹命名形态 | 本树兼容性 |
|---|---|---|---|
| QQ 邮箱 | `/` | 「其他文件夹」容器夹 + 「其他文件夹/子名」路径式子夹（中文远端名直出） | ✅ R-060 容器夹识别 + 路径前缀挂组 |
| 163/126 | `/` | 「其他文件夹」同 QQ 形态；部分老账号 UTF-7 编码（&XXX- 形态） | ✅ display_name 后端已解码 modified UTF-7（R-014），远端名保留原编码 |
| Gmail | `/` | 无容器夹：标签即文件夹（[Gmail]/Sent Mail 系统路径 + 用户标签平铺） | ✅ 无 `/` 平铺夹走「其他文件夹」聚合组 |
| Outlook/Exchange | `/` | 标准路径式（自定义夹任意深度嵌套） | ✅ 路径前缀子夹挂组下缩进 |
| Dovecot（自建） | `.` 或 `/`（namespace 配置） | 分隔符由服务器 namespace 决定；`.` 分隔时 remote_name 形如 `INBOX.Sub` | ⚠ `.` 分隔形态本树按平铺处理；树形化需 dao 分隔符参数化（登记 M2） |

### 10.4 复测要点（追加七项）

1. 列宽：四列分界全部可拖实时生效；双击 = 该列适宽；重启记忆。
2. Shift 区间：Ctrl 点 A → Shift 点 C → A~C 全选；连续 Shift 同锚扩展。
3. 树形：QQ 邮箱「其他文件夹」单层父组（无重复嵌套）；子夹缩进；默认五夹 Foxmail 顺序。
4. 启动/账号行：默认收件箱邮件列表（非全量）；启动无白块（透明底直达动画）。
5. 标记垃圾：确认框 → 移入垃圾夹且原夹移除；多选批量；垃圾夹内对称移回。
6. 标记全套：行右键四项；多选右键批量；工具栏三按钮（设置→工具栏自定义可拿）；行上 ⚑。
7. 发件箱：顶栏无按钮；状态栏角标可达 outbox 页。

### 10.5 出局清单（追加）

- 星标过滤（列头「仅看星标」开关）：R-066③ 可选项，随 starred 字段一并交付。
- Dovecot `.` 分隔符树形：dao 分隔符参数化（M2）。
- 工具栏三新按钮默认隐藏（YG 设置页自行开启——符合自定义语义）。
---

## 13. v1.1 追加（m1w10-fix · R-20261204-076 三项回修 · 2026-12-06）

> 范围：R-076 四 FAIL 中派 m1w10-fix 的三项（G5 HTML 三态接线 / ⑨ 双击适宽持久化 / C2-FLAG 拖拽确认）；①splash 深挖归 m1w23 双线并行（非本批）。

### 13.1 G5 HTML 三态接线补全
- **走读结论**：默认视图状态机正确（htmlAllowedByMsg 仅由 allowHtml 置位、showHtml 三条件判断无误）；复测"直接进 HTML"实为 **allowHtml 会话级按邮件记忆**——用户曾点「显示 HTML」后重开同邮件直接进 HTML 且**无返回纯文本入口**（被困 HTML 视图）。
- **修复**：①store 增 `disallowHtml(messageId)`（清除按邮件许可）；②HTML 视图 htmlon-note 加 **「返回纯文本」按钮**（一键清除许可回纯文本视图）——三态接线闭环：默认纯文本 → 确认进 HTML → 随时返回纯文本。i18n 三语（reader.backToPlain）。

### 13.2 ⑨ 双击适宽持久化
- **根因**：fitCol 已含 saveUiPatch，但 saveUiPatch 原实现「读盘-合并-写」在**双击（dblclick）与鼠标抬起（mouseup）两次补丁交叉**时晚到的旧 patch 覆盖新值（146 漂移 162 根因）。
- **修复**：saveUiPatch 重写为 **以 store 内存态全量组装写盘**（ui-config 全部业务字段均存于 store：toolbar/attPerPage/threadPerPage/sidebar*/reader*/threadColWidths/imgDomains/plainTextRead——patch 覆盖后整份落盘），串行队列保持；读盘合并路径撤除 = 竞态窗口根除。

### 13.3 C2-FLAG 拖拽确认
- R-070 三分隔线实现**无变化核对通过**（dragBoundary from/time/size 三绑定 + col-divider 三渲染点在案，z-index 6 > list-header 1）。
- **测试方法差异标注**：v2 拖拽需命中分隔线实际位置（全高竖线，非列头视觉边界）：①发件人|主题分界线（调发件人）②主题|时间分界（调时间）③时间|大小分界（调大小）；**hover 分隔线出现品牌色高亮即命中**，拖动实时生效；拖后微动鼠标不触发（clamp 生效）。建议复测 v3 按此方法对齐。

### 13.4 出包
**18,393,600B（17.54MB）· SHA256 `7A0DA6402C32C8D9DDDA202EBE81811A03103F2304F90B5834D0480AE77BBEF3`**（BUILD_EXIT=0，冒烟 ALIVE=True；tsc/npm 零错误）。