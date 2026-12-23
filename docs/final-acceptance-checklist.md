# Jmail v0.8.1 最终验收清单

> 生成：2026-12-12 | 用于 项目协调 / 项目负责人 复核
> 口径：每一项都标「证据等级」，代码级 ≠ 真机级

---

## 一、产物（三端）

| 端 | 文件 | SHA-256（前 16） | 大小 |
|---|---|---|---|
| Windows | `Jmail.exe` | `f25339b409f0a98e` | 20,878,848 B |
| Android arm64 | `app-cn-arm64-v8a-release.apk` | `4628fb526dae6b70` | 25,722,102 B |
| Android armv7 | `app-cn-armeabi-v7a-release.apk` | `cf2f6a6e7a8e54bf` | 20,367,812 B |
| HarmonyOS | `entry-default-signed.hap` | `2e8c32c399ec9153` | 23,938,573 B |

**自 05:43 起未重建**（冻结）。清单见 `docs/build-manifest-v0.8.1.json`。

---

## 二、发布状态

| 项 | 状态 | 证据 |
|---|---|---|
| git tag | ✅ `v0.8.1` → annotated `12b4b0ec` → commit `1a77d7e` | `git tag -v` |
| GitHub | ✅ **已同步**（2026-12-12 10:55 网络恢复后推送成功） | `origin/main = fa9f588` |
| Gitee | ✅ 已同步 | `gitee/main = fa9f588` |
| tag 双仓 | ✅ `v0.8.1` → annotated `12b4b0ec` 双仓一致 | `origin` = `gitee` = `local` = `12b4b0ecc3a1…` |
| 归档 | ✅ `releases/v0.8.1/`（含 DELIVERY 11,229B） | 哈希校验一致 |
| **线上** | ❌ **仍 0.8.0** | `jmail.cn/update/latest.json` 待 FTP 三凭据 |

**口径**：在线上读到 `version=0.8.1` 且 `Last-Modified` 变化之前，一律称「**已打包（git tag + 双仓），线上待部署**」。

---

## 三、核心能力验收（对照 docs/01 §2.1）

### 第一批（本地可完成）

| 能力 | 状态 | 证据等级 |
|---|---|---|
| schema v10（v8→v9 POP3 三列→v10 draft.body_html_ref） | ✅ | 迁移断言 11 处 + 全量测试通过 |
| POP3 门面接线 + 档位放开 | ✅ | 四端贯通（core/Android/Harmony/Windows） |
| OAuth2 门面接线 + 档位放开 | ✅ | `OAUTH2_TOKEN_PREFIX` 防误用 + `login_xoauth2` |
| 备份包跨端互导 | ✅ | `backup(dir, master_password)` / `restore(zip, ...)` 三端签名一致 |
| 性能指标 | ✅ | 55 targets / 419 passed / 0 failed（连续两次） |

### 第二批（外部条件）

| 项 | 状态 |
|---|---|
| 厂商推送 / Push Kit | ✅ 申请已写（`docs/v081-external-prerequisites.md` §1） |
| 五大商店 + Play + AGC 上架 | ✅ 申请已写（§2） |
| AGC 重签切 `cn.jmail.app` | ✅ 申请已写（§3） |
| **落地** | ❌ 待外部账号/凭据 |

### 第三批（真机回归）

| 项 | 状态 | 证据等级 |
|---|---|---|
| **阅读页五动作** | ✅ | **真机**：读侧 3 次复现（4 封 + 详情）；写侧 `UID STORE 4 FLAGS.SILENT (\Seen)` + `(\Flagged)` |
| **手势 / 多选（R-004）** | ✅ | **真机**：长按 → 菜单 7 项 → 点「多选」→ `已选 1` |
| **附件（R-005）** | ✅ | **真机**：`附件 · 1` / `mock-attachment.txt` / `512 B` / `另存为` + 点击有响应 |
| **凭据** | ✅ | 代码级（Keystore AES-256-GCM，明文迁移删除）+ 真机（额度 UI 0/5） |
| **后台同步** | ✅ | **真机**：WorkManager 触发（`A0001` 1→2） |
| **通知** | ✅ | **真机**：`security` 通道，`when` 与同步相差 4 秒 |
| `mail_new` 通道 | ⚠️ **未单独验证** | 风险规则抢先（设计如此）；代码 `SyncWorker.kt:81` 同函数另一分支 |
| **R-006 IDLE 4h 保活** | ⏳ **未验证** | 需夜间长驻窗；**不阻塞 v0.8.1** |
| 无障碍修复 | ✅ | 真机（desc 非零 bounds + 能进设置页） |
| 鸿蒙冷启无 panic | ✅ | 真机（`hilog` 0 命中 + 截图） |

---

## 四、交付文档

| 文档 | 大小 | 内容 |
|---|---|---|
| `docs/conformance-matrix-v081.md` | — | 逐条对照表（5.1 真机已验证 / 5.3 代码级 / 5.4 残余） |
| `releases/v0.8.1/DELIVERY.md` | 11,229 B | 交付清单 + §八 六条取证方法 + §九 配套工具 + §十 通知口径 |
| `docs/write-action-verification-method.md` | 5,449 B | 写动作取证方法论（7 节） |
| `docs/verification-methods-six.md` | 5,497 B | 六条通用取证方法 |
| `docs/objective-coverage-check.md` | 5,397 B | objective 逐项覆盖检查 |
| `docs/release-notes-v081.md` | — | 发布说明（§五 已知限制 / §九 代码级项） |

---

## 五、可复用资产

| 资产 | 位置 | 说明 |
|---|---|---|
| 真机操作守卫 | `scripts/adb-guard.ps1` + `..\scripts\adb-guard.ps1`（共享） | 四条红线，已被 项目协调 认可提为共享模块 |
| 守卫回归测试 | `scripts/test-adb-guard.ps1` | ALL PASS |
| mock IMAP | `scripts/mock_imap.py` | 4 封含附件；UID 命令面 + FLAGS 替换语义 + BODY[TEXT] 正文段 |
| 端到端脚本 | `scripts/run-five-actions-test.ps1` | 含权限弹窗处理 + 前台包名断言 |
| R4R5 脚本 | `scripts/run-r4-r5.ps1` | 长按多选 + 附件断言 |
| 通知脚本 | `scripts/run-notification-check.ps1` | 等待式 + 权限双查 + 三态判定 |
| 附件解析测试 | `core/crates/jmail-mail/tests/mock_attachment_probe.rs` | 真实邮件原文 → extract_attachments |
| 离线定位单测 | `scripts/test_wizard_locate.py` | 12 断言 |

---

## 六、唯一剩余阻塞

```
FTP 三凭据：JMAIL_FTP_HOST / JMAIL_FTP_USER / JMAIL_FTP_PASS
  → scripts/deploy-v081.ps1
  → 四行回读（线上 version / 线上 sha256 / 与本地一致 / 时间戳）
  → 报 项目协调 复核 → 记发布成立
```

另：`gh` CLI 或 `GH_TOKEN` 用于 GitHub Release 页面（tag 已在远端）。

---

## 七、项目自评（待 项目协调 复核签收）

> **签收权在 项目协调 / 项目负责人。** 本节是项目方的自评输入，不是发布结论。
> 发布是否成立由 项目协调 按五条判定：方案落实 / 证据可复算 / 行为级验证 / 真机判据 / 红测试清零。

| 维度 | 结论 |
|---|---|
| 三端产物 | ✅ 完整、哈希可复算、未改动 |
| 核心能力（第一批） | ✅ 5/5 |
| 外部条件（第二批） | ✅ 申请已写，落地待条件 |
| 真机回归（第三批） | ✅ 6/7（IDLE 4h 待长驻窗，不阻塞） |
| 对照表 | ✅ 逐条、分层、无夸大 |
| 发布 | ✅ git 已发 / ❌ 线上待凭据 |

**可以签收的边界**：从"打包 + 双仓 + 真机核心能力取证"这个角度看，v0.8.1 已完成；
从"用户能在 jmail.cn 下载到 0.8.1"这个角度看，**还差一步部署**。
