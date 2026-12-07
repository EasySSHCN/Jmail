# ADR v0.1o 草案：离线容错操作模式——本地先行 + sync_op 回放

> 状态：**已正式登记为 ADR v0.2b**（docs/02 §9.2，2026-12-06 lead 审核通过；草案编号 v0.1o 因顺序冲突更正为 v0.2b） · 提出：m1w23-fix（GLM-5.3-Flash 执行档） · 日期：2026-12-06
> 关联：D-01（本地优先）· D-13（同步语义）· v0.1n（门面接口面扩充）· R-20261204-010（原远端先行口径）

## 1. 背景（Background）

M1-W22 自测（docs/m1-w22-selftest-report.md）P0-②「新建文件夹确定后零响应」实证诊断（m1-w23-fix 修复包，CDP 直调 invoke + UI 全流程双通道复现）：

1. **表象修正**：`api.createFolder` invoke 并非「Promise 永不 settle」——demo 账户下 28ms 即以错误 settle（`密钥层: io: …84c5394a….dpapi: 系统找不到指定的文件`，diag_seed 只建账户行未写凭据文件）；UI 侧 ErrorDialog 实际弹出但测试证据未采集 errdlg，且 NameDialog 在 catch 路径保持打开，被误判为「挂起/零响应」。
2. **设计缺陷实锤**：`jmail-api::create_folder`（lib.rs L793）为「远端 CREATE 先行，失败即报错不落库」——对离线用户、demo/虚构账户、凭据缺失账户，文件夹新建**必然失败**。同类口径亦存在于 rename_folder / delete_folder / move_message（本轮不扩，见 §5 推广计划）。
3. 与既有模式的矛盾：`set_message_flags`（v0.1n 缺口 #4）早已确立「本地即时生效 + sync_op 入队 + 服务端 STORE 回放（W15 上线）」的离线容错口径；文件夹操作仍停留在「远端权威先行」，同一门面内两种语义并存。

## 2. 决策（Decision）

**文件夹新建（create_folder）改为「本地先行落库 + 远端 CREATE 尽力而为」：**

- 本地 `store.create_folder` 无条件先执行（本地写错误仍上抛——本地失败必须可见）；
- 远端 CREATE 改为尽力而为：连接/登录/CREATE 任一失败（含凭据缺失、OAuth 暂未支持）**不再阻断**，置 `remote_pending`；
- `remote_pending` 时入 sync_op 队列：`SyncOpType::Append` + 专用载荷 `{"op":"create_folder","remote_name":…,"folder_id":…}`（复用既有队列基建 W15 回放器；回放器对未识别载荷安全跳过，等后续波次补 CREATE 回放执行器）；
- 远端可达时保留原「远端先行成功」语义（服务器先建夹，远端名权威），行为对真实账户不变。

**W23 已落地**：jmail-api/src/lib.rs `create_folder` 重写（约 ±40 行）；前端 onOk 错误路径关闭对话框并弹 ErrorDialog（Sidebar.tsx）。

## 3. 后果（Consequences）

- **正面**：离线/demo/OAuth 场景新建立即生效且重启保持（R-20261204-075 验收达成）；与 set_message_flags 语义统一（一套「本地先行 + 回放」心智）；不再因虚构/失效凭据产生静默失败。
- **负面/风险**：
  1. 本地已建的夹若服务器侧 CREATE 最终失败（如名称被服务器拒绝），存在「本地有远端无」窗口期——由 sync_op 队列表意，后续同步的文件夹调和需保护本地 pending 行（本轮 demo 无真实同步不受影响）；
  2. 服务器拒绝类错误（如重名）从「立即报错」变为「延迟暴露」——可在回放波次补 UI 侧冲突提示；
  3. sync_op 队列出现新载荷形态，回放器需在后续波次显式支持（当前安全跳过不报错）。

## 4. 影响面（Scope of this change）

| 文件 | 变更 |
|---|---|
| core/crates/jmail-api/src/lib.rs | `create_folder` 本地先行 + 远端尽力 + sync_op 入队（本轮唯一 core 改动） |
| windows/src/src/components/Sidebar.tsx | onOk catch 关闭对话框（错误反馈不再卡框） |
| docs/m1-w23-fix-report.md | 实证与验收记录 |

测试口径（lead 批准要点）：①离线建夹立即可见 + 重启保持；②远端可达时远端仍先行（mock 双路径断言，后续波次补 core 集成用例）；③sync_op 载荷设计说明（本 ADR §2）。

## 5. 推广计划（Rollout plan，后续波次统一离线化）

1. **W24+ 候选**：rename_folder / delete_folder / move_message 按同模式离线化（远端尽力 + 队列），并补 sync_op CREATE/RENAME/DELETE/MOVE 回放执行器（服务端可达时批量回放）；
2. 同步引擎文件夹调和增加「本地 pending 文件夹保护」（队列未清空前不得因服务器缺失而删除本地行）；
3. UI 层：文件夹树对 pending 夹显示「待同步」徽标（可选）；
4. diag_seed 工具补 `.dpapi` 凭据文件写入（demo 账户凭据缺失为本 ADR 的发现路径之一）。
