# VIP 构建版本兼容口径（0.8.11 · 2026-12-15）

> 目的：明确 VIP 构建版本号与父级 update 通道的关系，避免「父级升版把 VIP 构建判为旧版本」。
> 上游依据：`windows/src-tauri/src/updater/guard.rs:9`（更新域名白名单已含 jmail.vip / www.jmail.vip）；
> `scripts/verify-version-sync.ps1`；`website/update/*.json`。口径与版本线解耦评审结论（项目协调 2026-12-15）。

## 1. update 通道分工（三端各走各的清单，不做合并）

| 端 | 清单 / 取数入口 | 说明 |
|---|---|---|
| Windows 客户端自更新 | `https://jmail.cn/update/latest.json`（beta 走 `/update/beta/latest.json`） | 唯一 Windows OTA 清单；Ed25519 签名 + SHA-256 + Authenticode 三重校验（`guard.rs` 版本比较 + min_version 强更线） |
| 鸿蒙（HarmonyOS NEXT） | `https://jmail.cn/update/latest-harmony.json` | 鸿蒙专用清单，与 Windows 清单版本号同源同步 |
| Android | 双仓 Release 附件（GitHub / Gitee Release） | 无 OTA 清单，升级走应用内「检查更新」跳 Release 下载 |

- **VIP 构建与父级同版本号、同通道**：VIP 构建复用同一 `latest.json` / `latest-harmony.json` 通道与同一版本号序列；不另立 VIP 专用通道。
- 更新下载域名白名单：`jmail.cn / www.jmail.cn / jmail.vip / www.jmail.vip` 四域均可作更新下载面（guard.rs:9）；清单 URL 固定走 `jmail.cn`。

## 2. verify-version-sync 四处覆盖与 bump 联动

唯一版本来源：`windows/src-tauri/tauri.conf.json`（`version`）。脚本比对四处：

1. `windows/src-tauri/tauri.conf.json` → `version`（唯一来源）
2. `core/Cargo.toml` → `[workspace.package] version`（缺失回退 `[package] version`）
3. `android/app/build.gradle.kts` → 第一个 `versionName`
4. `harmony/AppScope/app.json5` → `versionName`

**bump 联动规则**：

- 父级发版 bump 唯一来源后，其余三处必须同步改齐（脚本 PASS 才允许构建/发布）；VIP 分支**同样跟随 bump**——VIP 构建的四处版本与父级保持一致，不允许出现「VIP 0.8.11 vs 父级 0.8.12」的分叉。
- **父级升版时，VIP 构建若未跟进新版本号，会被 `latest.json` 的语义化版本比较判为旧版本触发升级提示**——这就是本口径要消除的误判：VIP 构建并入父级版本序列（同版本号同清单），父级每次 bump 后 VIP 分支同步 rebase bump。
- 版本号与兼容线解耦：`min_version` 强更线、功能兼容性由清单 notes 与发布说明承载，不由 VIP/免费 构建差异表达。
- VIP 构建产品侧差异（许可校验、会员权益）在**功能层**，不进入版本号语义。

## 3. revoke.json 通道（客户端可吊销许可清单）

- 入口：`https://jmail.cn/update/revoke.json`（HTTPS，`Cache-Control: no-cache, must-revalidate` + ETag）。
- 触发时机：挂在「更新检查」钩子——客户端 GET `latest.json` 后紧接 `GET /update/revoke.json`（≤5s，失败不阻塞，不新增后台轮询）；Windows / 鸿蒙已接线，Android 对齐中（见 VIP 建议 2026-12-15 条 2）。
- **generation 语义**：单调递增的清单代数。客户端只接受 `generation` **大于**本地已合并代数的清单（同代/更旧直接忽略），防止回滚重放旧撤销表；`schema` 当前为 1。
- **清单内容**：`revoked[]` 为被吊销许可的 16 hex 前缀指纹（非完整码）；`signature` 为 minisign Ed25519 签名，验签失败整份丢弃。
- **404 / 网络失败 / 验签失败的降级**：一律**保留本地旧表**继续使用，清空/回退到「无撤销表」均不允许；进程内存表（core `vip.rs` OnceLock）重启后为 NO_TABLE=无撤销能力，属设计内最终一致降级，下次成功合并即重建。
- **离线兜底**：离线验签架构下已发激活码物理不可吊销——撤销能力只在「下一次联网合并清单 + 下一次许可校验」时生效；空签占位版（generation=0, signature=""）验签必败即无害降级，生产签发版替换后闭环（VIP 建议 2026-12-15 条 3）。

## 4. 责任面

- 清单生成/上传/线上回读：父级发布口（`latest.json` 生成唯一允许路径见 Jmail/AGENTS.md 硬规则）。
- 生产 revoke.json 产签：子级（Jmail.VIP）持有 JMAIL_KEY_PASSPHRASE 产签交件，父级替换上传。
- 本口径由父级维护；通道语义变更须更新本文并在发布说明披露。
