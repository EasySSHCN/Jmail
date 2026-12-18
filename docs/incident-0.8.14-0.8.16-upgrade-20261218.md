# 事故复盘：Windows 应用内升级连续失败（0.8.14 假成功 → 0.8.15 校验误判 → 0.8.16 仍不可自动升级）

> 日期：2026-12-18（Asia/Shanghai）· 来源：LB 实测 + LEAD 2026-12-18 19:41 裁定
> 范围：Windows 客户端应用内更新（updater）；不涉及 Android / HarmonyOS。
> 状态：0.8.17 hotfix 修复中；发布闸门加项已落（`AGENTS.md` / `docs/08 §7.3.1` / `scripts/verify-upgrade-regression.ps1`）；结构加固排 0.8.18。
> 关联证据：`evidence/swap-verify-rc-20261218.md`、`verification/swap-verify-rc-20261218/`、`docs/0.8.14-发布日志.md`、`docs/0.8.15-发布日志.md`、`docs/0.8.16-发布日志.md`、`evidence/chd-0816-verify3-20261218/SUMMARY.md`、`coord/inbox/Jmail.md` 2026-12-17 17:46 / 2026-12-18 19:37 / 19:41 条目。

## 一、时间线

| 时间（+08） | 事件 | 证据 |
|---|---|---|
| 2026-12-17 14:41 | 0.8.14 三端发布完成（Windows exe 21,154,816 B）。 | `docs/0.8.14-发布日志.md` |
| 2026-12-17 17:46 | **LB 实测 0.8.13→0.8.14 升级"假成功"**：`jmail.new.exe` 已是 0.8.14 且完整未移动；`Jmail.exe` 仍是 0.8.13；`jmail.old.exe` 为 0.8.11 残留；`defer-upgrade.log` 三次记录 `succeeded`（每轮 1–2 秒）。 | inbox 17:46 条目；`evidence/update-apply-fix-20261217.md` |
| 2026-12-17 18:00 | 根因（R-20261217-008）：延迟替换脚本 `build_defer_ps1` 全量 `-ErrorAction SilentlyContinue`，且仅用 `Test-Path Jmail.exe` 判 `replaced`；改名/移动任一步静默失败仍被判成功并拉起旧 exe。修复：去吞错、每步 try/catch + 失败回滚、落位后 FileVersion+SHA256 校验才记 `replaced`、写失败提权提示、残留清理；单测 51 passed、模拟 7/7 PASS。 | `evidence/update-apply-fix-20261217.md`；commit `7ece509`（0.8.15 批 T2） |
| 2026-12-17 23:37 | 0.8.15 三端发布（含假成功修复；exe 22,476,800 B，SHA256 `4b08804c…ca7e`）。 | `docs/0.8.15-发布日志.md` |
| 2026-12-18 08:21–08:44 | CH-D 对 0.8.16 验证件跑关闭三态/托盘/单实例等；**updater 自动检查按 LEAD 裁定跳过**，未做跨版本应用内升级。 | `evidence/chd-0816-verify3-20261218/SUMMARY.md` §5 |
| 2026-12-18 16:07 | 0.8.16 三端发布（exe 21,218,304 B，SHA256 `c13e25d3…63a5`；latest.json `e80f2600…cb38`）。 | `docs/0.8.16-发布日志.md` |
| 2026-12-18 19:12:53 / 19:14:20 | **LB 实测 0.8.15→0.8.16 失败**：`update.log` 两次出现 `DOWNLOAD_OK` / `SHA_OK c13e25d3…` → `SWAP_STEP step=rename status=ok` → `SWAP_STEP step=move status=ok` → `SWAP_VERIFY_FAILED … 期望 0.8.16 实际 0.8.15.0` → `SWAP_ROLLED_BACK step=rollback status=ok` → `SWAP_FAILED … 回滚成功，已恢复旧版；未拉起任何进程`。现场回滚后 `Jmail.exe` 为 0.8.15（22,476,800 B，SHA256 `4B08804C…CA7E`，FileVersion 0.8.15），无 `jmail.old.exe` / `jmail.new.exe`。 | `evidence/swap-verify-rc-20261218.md` §现场证据 |
| 2026-12-18 19:3x | 根因定位（代码缺陷）：直替后仍在旧进程内对**自身原路径**调 `GetFileVersionInfoW`，返回已加载旧映像 0.8.15.0；同路径 SHA 已是新版、独立路径副本 / 外部 PowerShell 进程 / 独立 reader 脚本读原路径均为 0.8.16.0。修复 `swap.rs`：`verify_target_exe` SHA256 优先；版本直读不符时复制到独立临时路径复读（`read_version_from_snapshot`）；新增 4 单测，`cargo test --bin jmail-win-bin` 66 passed / 1 ignored。 | `evidence/swap-verify-rc-20261218.md` §结论/修复/测试 |
| 2026-12-18 19:37 | LEAD：0.8.17 hotfix（R-20261218-005 修复 + 四处 bump）；CH-D 升级回归必须（0.8.16 安装态 → 应用内检查 0.8.17）。 | inbox 19:37 条目 |
| 2026-12-18 19:41 | **LEAD 裁定**：0.8.17 立即 hotfix；发布闸门永久加项（AGENTS + 检查单 + 脚本化，CH-D 用 N-1/N-2 已发布 exe 安装态跑应用内升级回归，缺项不批）；结构加固（独立进程 deferred updater）排 0.8.18；官网一次性救生包；回执+复盘。 | inbox 19:41 条目 |

## 二、三次表现与根因

| 版本跨度 | 表现 | 根因层次 | 直接缺陷 |
|---|---|---|---|
| 0.8.13 → 0.8.14 | **假成功**：1–2 秒报成功，实际旧 exe 未换、新版载荷未移动、残留 `jmail.old.exe` | 验证缺失 + 错误吞掉 | deferred 脚本全量 `SilentlyContinue`，`Test-Path` 即判 `replaced`（R-20261217-008） |
| 0.8.14/0.8.15 → 0.8.16 | **校验误判**：替换/落位已成功（SHA 已是 0.8.16），却报"期望 0.8.16 实际 0.8.15.0"并回滚 | 判据来源错误（自指） | 旧进程对自身原路径读 PE 版本，得到已加载旧映像的版本（R-20261218-005） |
| 0.8.16 发布后 | **仍不可自动升级**：0.8.15/0.8.16 内置 updater 仍是旧代码，用户无法靠下载新版自愈 | 修复版无法改变旧版内置逻辑 | 0.8.17 修复只在 0.8.17 进程内生效；0.8.15/0.8.16 需手动覆盖一次 |

### 根因 1：发布闸门从未把"已发布旧版→新版应用内升级"当必过项

0.8.15 修完"假成功"后，发布前验证主要覆盖单元测试、模拟夹具、当版功能与静态链路，没有在 CH-D 上用**0.8.14 / 0.8.15 已发布 exe 的安装态**真实点一次应用内升级。0.8.16 的 CH-D 验证中 updater 自动检查又被裁定跳过。于是：
- "deferred 脚本重写后是否从旧版真能升上来"未被端到端验证；
- "旧进程自校验"这一只在真实自替换时出现的路径未被发现；
- 假成功修复（0.8.15）与版本校验误判（0.8.15→0.8.16）前后衔接，说明单点修复不能替代整链回归。

**教训**：只验当前版行为不够；验证对象必须是**已发布旧版安装态 + 真实升级链**，否则测的是"新代码自己"而不是"用户手里的升级路径"。

### 根因 2：验证判据来源错误——用旧进程读自身路径的 PE 版本

`swap.rs` 在旧进程内把 `Jmail.exe` 改名为 `jmail.old.exe`、把 `jmail.new.exe` 移到原路径，随后在同一进程内调用 `exe_version(target)`。Windows 下该进程对自身原路径的版本 API 返回的是**已加载旧映像**的版本（0.8.15.0），而文件内容（SHA256）已经是新版（c13e25d3…）。因此：
- `rename ok` / `move ok` 是真的；
- `SHA_OK` 证明载荷正确；
- 失败只发生在**校验输入**：PE 版本读数陈旧；
- 回滚逻辑本身正确执行（恢复旧版、不拉起）。

**排除项**（代码级/模拟级，详见 `evidence/swap-verify-rc-20261218.md`）：路径括号/空格、rename/move 假成功、Defender/文件保护、读错 `old` 文件、版本比较逻辑、deferred PowerShell 路径。

**教训**：SHA256 内容绑定是主判据；PE 版本只作辅助，且必须由**独立进程或独立路径副本**读取。旧进程对自身原路径做 PE 判定不得作为通过条件。

### 根因 3：0.8.15/0.8.16 用户无法通过"下载新版"自愈

自动升级由**旧版 exe 内置的 updater 代码**执行。0.8.17 携带修复，但 0.8.15/0.8.16 内置的旧 updater 不会因此改变，所以 0.8.15/0.8.16→0.8.17 的应用内升级仍会失败（并回滚）。用户需手动覆盖 0.8.17 一次（或先手动到 0.8.16 再等后续修复版）；0.8.18 起以 0.8.17 安装态验证自动升级成功链。

## 三、改进项（永久）

1. **发布闸门加项（本批落地）**
   - `Jmail/AGENTS.md`：新增"发布闸门必过项：跨版本应用内升级回归"硬规则（N-1、N-2 已发布 exe 安装态；成功链 + 失败回滚；缺项/UNVERIFIED 不批；SHA256 主判据；禁止旧进程同路径 PE 判定作为通过条件；已知债务基线口径）。
   - `Jmail/docs/08-engineering-release.md §7.3.1`：检查单 B1–B10、判定表（PASS / KNOWN-DEBT / FAIL / UNVERIFIED）、证据路径要求；§7.3 流程新增 5b 步。
   - `Jmail/scripts/verify-upgrade-regression.ps1`：CH-D 步骤骨架（默认 plan 模式；`-Execute` 才动设备）；参数化 `TargetVersion/OldVersion/OldExePath/NewExePath/PayloadExePath/MockManifestPath/UpdateUrl/InstallDir/DataDir/FailureCase/ExpectLegacyRollback/TriggerMode/TriggerScript/UiVersionTextFile`；逐项输出 PASS/FAIL/UNVERIFIED 与 `UPGRADE-REGRESSION RESULT=`。
2. **验证方法固化**
   - 每个基线必须留：升级前版本串/SHA、清单（真/签名 mock）、`update.log` 关键事件、截图、升级后 UI 版本串、外部进程 PE 读数、磁盘 SHA256、旧版清理回读、回滚回读。
   - `SHA256 为主判据；PE 版本仅辅助`；任何"旧进程读自身路径 PE"的通过结论作废。
   - 只认已发布件（`releases/` / 官网同 SHA），不认验证件/未脱敏件。
3. **结构加固（排 0.8.18，另行实现）**
   - 独立进程 deferred updater：主进程下载 + 写状态 + 拉起后退出；独立进程做 SHA + 磁盘版本校验 → 替换 → 回滚 → 启动新版 → boot-ok 健康确认；新版启动失败自动回滚。
   - 禁止旧进程对自身路径做 PE 版本判定作为通过条件。
4. **用户侧救生**
   - 官网一次性救生包"Jmail 升级修复助手"：一键关→备份→下载/离线 0.8.17→校验→替换→启动→失败回滚。
   - 0.8.15/0.8.16 用户说明：需手动覆盖一次 0.8.17 才能恢复自动升级链；0.8.17 发布后由发布回执明确告知 LB。
5. **口子收紧**
   - 已知债务基线（0.8.15/0.8.16）在闸门中只能记 `KNOWN-DEBT = 自动升级失败 + 回滚 PASS`，禁止写成自动升级 PASS。
   - 真正的成功链从"含修复 updater 的已发布版"起算（0.8.17 安装态 → 0.8.18）。

## 四、0.8.17 闸门执行口径（给 CH-D 验证窗）

- **N-1 = 0.8.16、N-2 = 0.8.15**（均为已发布 exe）。两者内置 updater 早于修复：`0.8.16→0.8.17` / `0.8.15→0.8.17` 的**预期结果是自动升级失败并回滚**，脚本用 `-ExpectLegacyRollback` 记录 KNOWN-DEBT；必须验证回滚干净（旧 exe SHA/版本不变、未拉起新版、旧进程可用）。
- **健康链**：`0.8.17` 修复版自身的自动升级成功链，需在 0.8.18 发布前以 **0.8.17 已发布 exe 安装态 → 0.8.18** 真机验证；0.8.17 闸门不得用"0.8.17→0.8.17"或验证件冒充。
- 若 LEAD 要求 0.8.17 闸门必须出现成功链，需另给带修复 updater 的验证件/演练清单方案（本脚本已支持 `-NewExePath` / `-MockManifestPath` 演练，但证据须标明"演练件，非发布成功链"）。

## 五、未做 / 边界

- 本次仅文档 + 脚本，未运行被测 exe、未改产品代码、未 commit/push、未派子代理。
- 0.8.17 代码修复由 prep-0817 / 发布窗口执行；结构加固独立进程 updater 排 0.8.18。
- 事故根因的现场证据以 LB 机器 `P:\Program Files (x86)\Jmail\data\updater\update.log` 与 `Jmail/verification/swap-verify-rc-20261218/` 为准；本复盘未重新采集现场。
