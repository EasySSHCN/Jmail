# `website/update/latest.json` —— OTA 升级清单（单一生成点）

> **⚠ 当前为未签名清单**：`"signature": ""`（空串）。
> 依据纪律「密钥不存在时置空 + 警告，**绝不伪造**」；父级正式发布前若能接入 minisign 签名链则签名，否则**必须在交付清单与对外说明中明确标注"未签名清单"**，不得暗示已签。
> 客户端行为：`windows/src-tauri/src/updater/verify.rs` 对空签名按"未签名"处理并记录；`sha256` 校验仍然生效（篡改可被哈希比对发现，但不具备签名级不可否认性）。

## 不许手改

本文件由 **`scripts/gen-latest-json.ps1`** 一次生成，**禁止手工编辑**（手改即失去"清单随版本源派生"的保证，重演 0.8.2 vs 0.8.5 的脱节事故）。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\gen-latest-json.ps1
# 可选：-Signature "<minisig 文本>" 或环境变量 JMAIL_OTA_SIGNATURE
```

生成器的硬保证（任一不满足即 `LATEST-JSON-RESULT=FAIL` 非零退出）：

1. 版本源唯一 = `windows/src-tauri/tauri.conf.json`，并与 `core/Cargo.toml`、`android/app/build.gradle.kts`、`harmony/AppScope/app.json5` **四处一致**；
2. `sha256` 取自**产物实测**；
3. 写完**回读**：`version == VERSION`、`sha256 == 产物`、`url` 过客户端白名单（`jmail.cn/www.jmail.cn/jmail.vip/www.jmail.vip`）且以 `.exe` 结尾；
4. 未提供签名时只 `[WARN]`，清单里 `signature` 保持空串，绝不写入占位值。

## 当前值（2026-12-13 生成）

| 字段 | 值 |
|---|---|
| version | `0.8.5` |
| pub_date | `2026-12-13` |
| url | `https://jmail.cn/downloads/Jmail-0.8.5.exe` |
| sha256 | `ab1ef6329d8b50fcf8dc4152aa9024fcc4b5adec6f95cf94cedbb6344ed0c452` |
| signature | `""`（**未签名**） |
| 本地产物 | `dist\windows\Jmail.exe` 20,957,184 B（`releases\v0.8.5\` 归档待补） |

## 部署后必须回读（没有回读不得记"已发布"）

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-latest-online.ps1
# 判据：200/JSON、线上 version==本地==版本源、线上字节 sha256==本地文件、
#       Cache-Control 含 no-cache 且 must-revalidate、产物 URL HEAD 的 Content-Length>0
# 机读标记：ONLINE-LATEST-RESULT=PASS
```

> 2026-12-13 11:15 实测线上为 **0.8.4**（795 B / `12a4cd6456fe…`）且 **`Cache-Control` 头缺失**——即"本地已 0.8.5、线上待部署"，属未推送/未部署的必然状态，**不是** 0.8.5 已上线的证据。

## 相关

- 契约：`docs/09-website-ops.md` §4.1、`docs/04-windows.md` §6.1
- 客户端校验：`windows/src-tauri/src/updater/verify.rs`（minisign Ed25519 + SHA256）、`guard.rs`（语义版本 + `min_version` 强更线 + URL 白名单）
- 服务端要求：`/update/` 必须 `Cache-Control: no-cache, must-revalidate`（缺头会让客户端读到旧清单）
