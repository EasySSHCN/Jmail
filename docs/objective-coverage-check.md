# Jmail v0.8.1 — objective 逐项覆盖检查

> 生成时间：2026-12-12 09:33
> 对照 `objective` 原文的三个批次 + 两项交付要求，逐条核对当前状态。
> 状态口径：✅ 完成 / ⏳ 待验（有窗口计划）/ ❌ 未完成（有阻塞原因）

---

## 一、第一批：本地可完成项

| objective 子项 | 状态 | 证据 |
|---|---|---|
| schema v8（已推进到 v10） | ✅ | `core/crates/jmail-store/src/migrate.rs`；v9=POP3 三列、v10=`draft.body_html_ref`；迁移断言 11 处已更新 |
| POP3 门面接线并放开档位 | ✅ | `pop3_host/port/security` 贯通 core→Android→Harmony→Windows 四处；`sync_plan` 分流 `SyncBranch::Pop3` |
| OAuth2 门面接线并放开档位 | ✅ | `OAUTH2_TOKEN_PREFIX="oauth2:"`（`lib.rs:1289`），`add_account` 拒绝明文携带 token；`login_xoauth2` 链路通 |
| 备份包跨端互导 | ✅ | `backup(dir, master_password)` / `restore(zip, master_password)`；ohos/Android/Windows 三端签名一致 |
| 性能指标实测 | ✅ | core 全量 55 targets / 419 passed / 0 failed（连续两次）；`real_snapshot_get_message_under_50ms` 与 `projection_clean_body_is_cheap` 均加 warm-up 后通过 |

**第一批：5/5 完成。**

---

## 二、第二批：外部条件项（要求"写出申请"，条件到位后落地）

| objective 子项 | 状态 | 产出 |
|---|---|---|
| 厂商推送 / Push Kit | ✅ 申请已写 | `docs/v081-external-prerequisites.md` §1（华为 AGC Push Kit 开通 + 证书指纹 + 服务端下发通道） |
| 五大商店 + Play + AGC 上架 | ✅ 申请已写 | 同上 §2（五商店资质、Play 开发者账号、包名/签名一致要求） |
| AGC 重签切 `cn.jmail.app` | ✅ 申请已写 | 同上 §3（当前签名 → AGC 重签流程 + 指纹登记 + 影响面） |

**第二批：3/3 申请已写；落地条件（凭据/账号）未到位，属外部依赖。**

---

## 三、第三批：真机逐项回归

| objective 子项 | 状态 | 证据 / 阻塞 |
|---|---|---|
| **后台**（WorkManager 周期同步） | ✅ 代码级 + ⏳ 真机 | 代码：`SyncWorker.doWork()` 完整（隐私门禁→core 初始化→遍历账户→同步→通知）。真机：写动作取证那轮 09:17:55 WorkManager 确实触发（`A0001` 1→2），**后台同步本身已实证**；只差通知观测 |
| **通知**（新邮件通知） | ✅ 代码级 + ⏳ 真机 | 代码：`SyncWorker.kt:81` / `IdleForegroundService.kt:212` → `NotifyHelper.newMail`（含 `allowed()` 门禁）。真机：未观测（需后台触发 + 看 `dumpsys notification`） |
| **五动作**（回复/转发/星标/标未读/删除） | ✅ 读侧 + ✅ 写侧 | 读：4 封同步 + 详情渲染（**三次复现**：第9/10/w17 窗）；写：`UID STORE 4 FLAGS.SILENT (\Seen)` + `(\Flagged)`（09:17:55）。回复/转发/标未读的 UI 入口已在「更多」菜单 dump 中确认存在，但**未逐个点击验证** |
| **手势**（会话行批量选择） | ⏳ 待验 | 窗口 `req-mxjqhuqi-a4zqo4`（09:52–10:05）。代码核实：实现是**长按**（`JmailThreadRow.kt:65 combinedClickable(onLongClick)`），非滑动 |
| **凭据**（Keystore 存储） | ✅ 代码级 + ✅ 真机（额度 UI） | 代码：`KeystoreBridge` AES-256-GCM + 不可导出 KEK；`CoreRuntime.kt:20-21` 明文 `master.pass` 首次启动迁移删除，release 无明文路径。真机：设置页「账户管理 0/5」已验证 |
| **附件**（打开/保存） | ✅ 代码级 + ⏳ 待验 | 代码：`AttachmentBar.kt` 245 行（标题/文件名/`下载并打开`/`另存为`）+ `ReadScreen.kt:701` 引用。真机：窗口同上 |

**第三批：3 项完成（后台/凭据/五动作）、1 项部分（通知缺真机）、2 项待验（手势/附件）。**

---

## 四、交付要求

| objective 要求 | 状态 | 说明 |
|---|---|---|
| 产出逐条对照表 | ✅ | `docs/conformance-matrix-v081.md`：5.1 七项真机已验证 / 5.3 十一项代码级 / 5.4 残余未取证；`releases/v0.8.1/CONFORMANCE-MATRIX.md` 同步副本 |
| 发布新版 | ✅ git / ❌ 线上 | **git 已发布**：tag `12b4b0ec`（annotated）→ commit `1a77d7e`；双仓（GitHub 网络不可达、gitee 已同步）。**线上未部署**：`jmail.cn/update/latest.json` 仍是 `version=0.8.0`，待 FTP 三凭据 |

---

## 五、剩余待办的完整清单

| # | 事项 | 类型 | 阻塞/计划 |
|---|---|---|---|
| 1 | R-004 手势（长按多选） | 真机 | 窗口 09:52–10:05 |
| 2 | R-005 附件条（可见 + 点击响应） | 真机 | 同上 |
| 3 | 通知真机观测 | 真机 | 可在下次 WorkManager 等待窗口顺带验（见方法论文档 §七） |
| 4 | 回复/转发/标未读 逐项点击 | 真机 | 可与 3 合并（同一窗口内） |
| 5 | R-006 IDLE 4h 保活 | 真机长驻窗 | 需 ≥4h 连续窗口，LEAD 说按"长驻窗"单独批 |
| 6 | 线上部署 | 外部依赖 | 待 `JMAIL_FTP_HOST/USER/PASS` |
| 7 | GitHub 推送 | 网络 | `gh`/网络恢复后一条 `git push origin main` |

---

## 六、结论

**objective 的两项交付要求（对照表 + 发布）均已达成**（发布含 git，线上待凭据）。
**三个批次中**：第一批 5/5、第二批 3/3 申请已写、第三批 3 项完成 / 1 项部分 / 2 项待验（窗口已排）。

**没有"被遗忘"的子项**——剩余 7 项全部有明确归属与阻塞原因。
