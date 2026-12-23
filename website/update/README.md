# `website/update/` —— OTA 升级清单（单一生成点）

> **禁止手改**：`latest.json` 由 `scripts/sign-latest-0820.py`（唯一签名路径）生成；`latest-harmony.json` 由 `scripts/write-latest-harmony-0820.py` 生成。手改即失去清单与签名/产物的一致性保证。

## 当前 0.8.20（2026-12-20 本地生成，待 GO 上传）

| 文件 | 大小（B） | 文件 SHA-256 | 说明 |
|---|---:|---|---|
| `latest.json` | 3,014 | `223a4aca3a7e51518f94bf49b7d254e4fb433257b5f639de7a65515751c0a3cb` | version 0.8.20 / pub_date 2026-12-20；`sha256` 字段=exe `62c7df21…8015`；含 minisign legacy 签名 |
| `latest-harmony.json` | 1,741 | `1003c5f54a763a20dcfd2681ab9956fe7f3c57f07f3c65f3462843f81626e2a7` | version 0.8.20 / versionCode 33；`sha256` 字段=HAP `55cd882f…6c0c`；无签名字段（沿用 0.8.19 格式） |

- `latest.json` 唯一签名路径：`minisign -S -l` 对 canonical（`url\nsha256\nversion\npub_date`，无尾随换行）签名 → Python `json.dumps(ensure_ascii=False, indent=4)` 组装 → `minisign -V` 双验（含从清单 `signature` 还原 + 四字段重建 canonical 的客户端同路径）。
- `latest.json` 生成命令：`python scripts/sign-latest-0820.py`；只读复验：`python scripts/sign-latest-0820.py --verify-only`（不重签、不改 sha）。
- `latest-harmony.json` 生成命令：`python scripts/write-latest-harmony-0820.py`；只读复验：`python scripts/write-latest-harmony-0820.py --verify-only`。
- 两份文件的验证证据在 `evidence/release-0820/latest/verify/`；旧 0.8.19 件备份在 `evidence/release-0820/latest/backup-0819/`。
- **上传源固定为本目录同名文件；上传的即验证过的同一文件**。

## 客户端/服务端约束

- 客户端校验：`windows/src-tauri/src/updater/verify.rs`（minisign Ed25519 + SHA256）、`guard.rs`（语义版本 + `min_version` 强更线 + URL 白名单）。
- 服务端 `/update/` 必须 `Cache-Control: no-cache, must-revalidate`（缺头会让客户端读到旧清单）。
- 发布硬序：先四产物 `HEAD 200` + Range GET 远端 sha256 与本地/清单一致，才允许切 `latest*.json` / mobile manifest；切换后立即回读。脚本：`scripts/deploy-0820.py manifests`（内置硬序）与 `scripts/s7-online-readback-0820-fast.py`。

## 相关

- 契约：`docs/09-website-ops.md` §4.1、`docs/04-windows.md` §6.1
- 发布硬序：`docs/08-engineering-release.md` §7.3.2
- 发布执行单：`docs/0.8.20-GO执行单与回滚预案.md`
