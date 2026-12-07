# M0-1 需求池流水线搭建与端到端演练报告

> 版本 v1.0 · 2026-12-03 · 执行档 GLM-5.3-Flash（子代理 m01-pipeline）· 上游：docs/08 §6/§7/§8、技能 req-pool-release-pipeline、Jmail/AGENTS.md 红线
> 结论：三脚本 + 人读池 + 双条目登记 + 干跑 + 状态流转演练全部通过；每日巡检定时任务待 lead 创建（参数见 §4）；用户验收待进行（技能 Rule 人工确认点）。

## 1. 交付脚本清单（scripts/，UTF-8 BOM 已前 3 字节校验 EF BB BF）

| 脚本 | 参数 | 职责 | 退出码语义 |
|---|---|---|---|
| `pool-add.ps1` | `-ItemFile <json>` | 机器池唯一写入口：id 格式/唯一、必填字段、source∈S1~S4、status 字典、记录禁带 releaseVersion、已开发未发布 detail 含【开发状态】【剩余工作】、statusHistory 首条一致 → 追加 → ConvertFrom-Json 读回复核 → pool-add.log → 源文件归档 `pending-items/done/`；池不存在自建 `{"version":1,"createdAt":...,"items":[]}` | 0 成功；1 校验失败不入池 |
| `release-check.ps1` | `-Threshold 5 -RepoRoot` | 读池 → 防过期护栏（待开发/已开发未发布却带 releaseVersion → 排除+告警）→ 待处理计数（status∈{待开发,已开发未发布}）→ <阈值输出"未达阈值不触发" exit 0 → 达阈值且无未处理标志 → 调 next-version → 写 `release-request.json` → 尝试 notify-email.ps1（不存在则日志跳过） | 0 正常；1 池/参数错误；2 版本源缺失（只写日志，不写标志文件） |
| `next-version.ps1` | `[-RepoRoot]` | 读 `windows/src-tauri/tauri.conf.json` version，patch+1（patch 满 10 进 minor，minor 满 10 进 major），stdout 输出，不落盘 | 0 成功；2 版本源缺失/字段非法（stderr） |

PS5.1 兼容硬规则落实（docs/08 §8）：① 三脚本 UTF-8 BOM（写后前 3 字节校验，两次修补后复校均过）；② `$PSScriptRoot` 不入参数默认值，脚本体内 `$ScriptRoot = if ($PSScriptRoot) {...} else {Split-Path...}`；③ `ConvertTo-Json -Depth 10` + `[System.IO.File]::WriteAllText + UTF8Encoding($true)`；④ 日期 `Get-Date -Format 'yyyy-MM-ddTHH:mm:ssK'` 自拼，条目时间戳统一 UTC（Z）；⑤ next-version 版本源缺失路径用 `[Console]::Error.WriteLine + exit 2`（修正：初版 `Write-Error` 被 `$ErrorActionPreference='Stop'` 覆盖为 exit 1，已修）。

## 2. 端到端演练（2026-12-03 全部真实执行）

| # | 步骤 | 判据 | 结果 |
|---|---|---|---|
| a | 写条目 JSON ×2（001 立项基线 S3/记录；901 测试条目 S3/待开发） | 字段齐全、statusHistory 首条一致、UTC 时间戳 | ✅ BOM 校验 True |
| b | `pool-add.ps1` 逐一登记 | ✅输出两条；池中 2 条且字段/中文无乱码；pool-add.log INIT+OK×2；源文件归档 done/、pending-items 根空；池文件 BOM | ✅ 全过（exit 0×2） |
| c | `release-check.ps1 -Threshold 5` 干跑 → `next-version.ps1` | 干跑输出 `[SKIP] 未达阈值不触发（待处理 1 < 5）` exit 0 且日志落盘；版本源缺失 → next-version exit 2 降级、release-check 不写标志文件 | ✅ 全过（release-check.log 留有 FAIL"版本源缺失"与 SKIP 各一次，均落盘） |
| d | 状态流转演练：901 → 已关闭（发布会话第 7 步回写动作演练，非登记入口） | status=已关闭、statusHistory 2 条留痕、001 不受影响、读回 BOM True | ✅ 全过 |
| 负例 | 重复 id `R-20261203-001` 再次登记 | FAIL 日志"未入池：id 已存在于池中"、exit 1、池条目数不变（2）、失败文件不归档（已清理） | ✅ 全过 |

双兼容说明：本机仅 Windows PowerShell 5.1.19041 实测（三脚本语法解析 + 全部真实执行均过）；pwsh 7 未安装，代码层面已规避双坑（显式 Encoding/-Depth/日期拼接/$PSScriptRoot 回退），CI 按 docs/08 §8.5 增加 `pwsh -File` 冒烟。

## 3. 日志摘录（reqpool/，机密目录）

```
[pool-add.log]
[2026-12-03T12:59:49+08:00] [INIT] 机器池不存在，已自建: ...\reqpool\requirements-pool.json
[2026-12-03T12:59:49+08:00] [OK] 已登记 R-20261203-001（status=记录, source=S3）→ 池共 1 条 → 源文件归档 done/
[2026-12-03T13:00:02+08:00] [OK] 已登记 R-20261203-901（status=待开发, source=S3）→ 池共 2 条 → 源文件归档 done/
[2026-12-03T13:02:13+08:00] [FAIL] 登记 ...R-20261203-999-dup-test.json 未入池：id 已存在于池中: R-20261203-001

[release-check.log]
[2026-12-03T13:00:29+08:00] [FAIL] 版本源缺失: ...\windows\src-tauri\tauri.conf.json（无法计算 nextVersion，未写标志文件）
[2026-12-03T13:01:13+08:00] [SKIP] 未达阈值不触发（待处理 1 < 5）
```

机器池当前状态：`version=1`，条目 2 条——`R-20261203-001`（记录，永久保留）、`R-20261203-901`（已关闭，statusHistory 2 条）。人读池 `docs/需求变更记录池.md` 双轨一致。

## 4. 建议的每日巡检定时任务参数（由 lead 创建，schedule_create）

| 项 | 值 |
|---|---|
| title | Jmail 需求池每日巡检与发布触发 |
| rrule | `DTSTART;TZID=Asia/Shanghai:20261204T093000` + `RRULE:FREQ=DAILY` |
| target | `this_session`（lead 会话） |
| prompt 要点 | ① 读 `reqpool/release-request.json`——存在且 status=requested → 按 pendingIds 逐条执行 docs/08 §7.3 七步（开发/核对 → 升版本 → README → 合规自检失败即停 → 构建 → 发布推送+邮件 → 池状态回写+删标志+双轨同步）；不存在 → 跑一次 `powershell -File scripts/release-check.ps1` 并汇报结果（exit 2=版本源缺失需汇报）；② `reqpool/` 为机密目录：内容禁止外泄、禁止入 git；③ 发布属敏感操作：条目需求不清、需产品决策、或处于里程碑 Go/No-Go 门禁期 → 不强行发布，汇报等用户确认；④ 机器池写入只能经 pool-add.ps1，回写用发布会话第 7 步动作。 |

## 5. 遗留事项

1. **每日巡检定时任务未创建**——按分工由 lead 创建（参数见 §4），创建后须向用户汇报验收（脚本清单/任务时间/阈值 N/来源分型）。
2. **触发路径未真跑**：达阈值→写 release-request.json→邮件通知的完整路径依赖版本源与 notify-email.ps1（后者尚不存在，属 M0-3/发布期件）；当前 windows/ 目录归并行 agent，本代理未触碰，触发路径以代码审查 + 干跑/降级路径实测代替，待版本源就位后建议补一次 `-Threshold 1` 实触发演练并 voided 归档。
3. **pwsh 7 双跑冒烟**：本机无 pwsh，CI 侧按 §8.5 补。
4. **notify-email.ps1 缺位**：release-check 已做"不存在则日志跳过"降级，正式件待发布脚本批次。
5. reqpool/ 已有机密隔离要求（.gitignore），本代理未改动 .gitignore；lead 可复核其已含 `reqpool/` 条目。
