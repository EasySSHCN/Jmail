# Jmail v0.8.1 Release Notes（草稿 · 待重跑审计后填两数）

> 状态：草稿。两个百分比必须由「重跑审计」产出后填入，**不得沿用 v0.8.0 基线**。
> 分母口径已按 LEAD 裁定固定：**含厂商推送/Push Kit 行**（M2 26 行、M3 27 行）。

---

## 一、本版完成率（两数并报，禁止只报好看的那个）

```
A 完成率        M2  23/26 = 88.5%       M3  21/27 = 77.8%
A+B 可用率      M2  25/26 = 96.2%       M3  22/27 = 81.5%
```

> 填数规则：
> - 分母固定为 **M2 26 / M3 27**（含厂商推送/Push Kit 这一行，按 LEAD 裁定①计入，不豁免、不移出）
> - 分子来自**重跑审计**（`docs/audit-android-m2.md` / `docs/audit-harmony-m3.md` 重算版）
> - 审计前基线（仅供对照）：M2 A=21/25=84.0%、A+B=25/25=100%；M3 A=20/26=76.9%、A+B=21/26=80.8%

---

## 二、范围内未完成项（**计入分母，按 D 档**；不是"移出本版"）

| 编号 | 项 | 方案出处 | 本版未完成的原因 | 影响面 | 何时可解除 |
|---|---|---|---|---|---|
| **S-01** | Android 厂商推送（华为 HMS / 小米 MiPush / OPPO / vivo） | `docs/01:70` M2 列标 ✅；`:109` M2 硬指标「国内通道新信 ≤5 分钟」 | 代码侧尚未开工（`grep firebase\|FCM\|hms\|mipush\|HmsInstanceId\|PushService\|pushToken` 于 `android/app/src/main/kotlin` = **0 命中**）；且需四家开发者账号 + 推送证书 + 签名指纹登记 | 进程被系统回收后只能靠周期同步（最短 15 分钟），达不到 ≤5 分钟 | 拿到四家推送凭据后单独立项（2–3 天/厂商） |
| **S-02** | 鸿蒙 Push Kit | `docs/01:70` M3 列标 ✅ | 同上（`grep PushKit\|pushService\|pushAgent` 于 `harmony/entry/src` = **0 命中**） | 同上 | AGC 项目开通推送服务（可与 Android 华为 HMS 共用） |

**这两个不是"暂不支持"，是"本版未完成"** —— 方案原文(`:70`)明确把它们标在 M2/M3 列且要求 ✅。

---

## 三、B 档缺件（可用但需外部条件才能启用）

| 编号 | 项 | 已就位证据（路径:行号） | 缺的具体外部件 | 本版行为 |
|---|---|---|---|---|
| **E-01** | OAuth2 授权登录（Gmail / Outlook） | `core/crates/jmail-protocol/src/oauth2.rs`：`authorize_url()` L156、`exchange_code()` L373、`refresh_token()` L395、`new_code_verifier()` L111、`code_challenge_s256()` L119（PKCE）、`parse_token_response()` L286、`OAuthTokens` L186 —— **协议层实现完整** | ① 门面导出（我方代码，约 1–2 天）② Google / Microsoft 的 **CLIENT_ID + CLIENT_SECRET** | 向导中 OAuth2 档可见；保存时明确拒绝并提示「需完成授权登录；若未配置 CLIENT_ID 该通道暂不可用」（`add_account` 阶段校验 `oauth2:` 前缀，R-033） |

---

## 四、本版实际修复与增强（不依赖外部条件）

### 4.1 缺陷修复

| 编号 | 内容 | 验证方式 |
|---|---|---|
| **R-20261211-032** | POP3 账户不再同时写 `imap_host/imap_port/imap_security`（此前 `WizardScreen.kt:232` 无条件赋值，POP3 账户带着 imap_* 参数，属埋雷） | 真机日志：`provider=POP3 authType=PASSWORD imapHost=null pop3Host=pop3.example.invalid pop3Port=995 pop3Security=TLS` |
| **R-20261211-033** | OAuth2 凭据从「值判空」升级为「来源校验」：`OAUTH2_TOKEN_PREFIX = "oauth2:"`，`add_account` 阶段即拒绝手填密码 | `r030_oauth2_error_semantics_test` 3 项通过（拒绝手填 / POP3+OAuth2 同拒 / **带前缀 token 被接受**） |
| **F-20261211-28** | 向导填表后输入法弹出把「添加并同步」顶出可视区，用户点不到保存入口 → 加 `imePadding` | 真机：滚动后按钮 `bounds=[740,2173][935,2219]` 可点击，保存成功（account id=1 落库） |
| **R-20261211-029** | POP3 档字段标签显示「IMAP 服务器」→ 改为按 provider 分支（四语言 `wizard_pop3`） | 真机截图：POP3 档显示「POP3 服务器」/「POP3 服务器 · Port」，端口 995 |

### 4.2 能力补齐

| 内容 | 说明 |
|---|---|
| **POP3 账户真实可用** | schema v9 新增 `account.pop3_host/pop3_port/pop3_security`；门面 `sync_account` 按 `sync_plan(provider)` 分流到 `Pop3SyncEngine`；向导 POP3 档放开（v0.8.0 时为收窄隐藏） |
| **备份包跨端互导** | `backup(dir, master_password)` 用 Argon2id KEK 包裹 db_key 写入清单；对端 `restore(zip, master_password)` 解出源 db_key 后 `PRAGMA rekey` 成本机密钥再换库。落地方案 §2.2 M3 硬指标「同一 schema 版本，Android/鸿蒙备份包可互导」（原 ADR v0.3a 降级项） |
| **搜索性能达标** | 账户过滤下推 SQL 消除 N+1、附件名 `LIKE` 补扫条件化、SQLCipher `cipher_memory_security=OFF` + `temp_store=MEMORY` + `cache_size=-8192` → 1 万封库 **p50 190ms→19ms、p95 362ms→23ms**（M2 硬指标 ≤200ms） |
| **正文按需补拉** | 阅读页在 `fetchState==HEADER_ONLY` 或正文为空时调用 `getMessageBody` 补拉并覆盖展示（此前门面已导出但 UI 零调用 → 仅头同步邮件正文空白）。**验证口径：代码级验证，未真机取证** —— 真机验需本地 mock IMAP（`MiniImap` server 端硬编码 `bind(("127.0.0.1",0))` 且随机端口，需改 core + `adb reverse` + 改库把邮件降为 `header_only` 才能触发补拉，成本超 30 分钟），故按 LEAD 裁定退为代码级 |
| **免费额度可见** | 设置→账户管理 摘要改为「已用/上限」，达限时提示「已达免费版账户上限（N 个），升级 Pro 可添加更多」（四语） |
| **HTML 撰写** | `ComposeInput.body_html` + 发送走 `multipart/alternative`（text/plain 兜底 / text/html 正文），撰写页可切「HTML / 纯文本」。**验证口径：代码级 + 单测**（`r034_html_compose_test` 断言发出的是 multipart/alternative 且含 `Content-Type: text/html`），未真机取证 |
| **无障碍：底部三 Tab** | 三个 tab 的 icon 原 `contentDescription = null` 且无语义标签 → 无障碍树里 `bounds=[0,0][0,0]`，读屏器与 UI 自动化均定位不到（真机实测，只能靠猜坐标点击）。已补 `contentDescription` + `testTag`；真机复验待下窗 |

---

## 五、已知限制（措辞规范：因缺少外部凭据/证书，本版未启用）

- **厂商推送（华为/小米/OPPO/vivo）**：因缺少各厂商推送凭据与签名指纹登记，本版未启用厂商推送通道。当前通过前台服务与周期同步收信。
- **鸿蒙 Push Kit**：因缺少 AGC 项目推送服务开通，本版未启用。
- **OAuth2 登录（Gmail / Outlook）**：因缺少 Google / Microsoft 的 CLIENT_ID，本版未启用 OAuth2 授权登录；请使用 IMAP/POP3 + 应用专用密码。
- **五大商店 + Google Play + HarmonyOS NEXT 应用市场上架**：因缺少各商店开发者账号与主体资质，本版未上架，仅官网分发。
- **鸿蒙 `bundleName`**：仍为 `com.jmail.app`（AGC profile 未重签为 `cn.jmail.app`），与 Android 的 `cn.jmail.app` 不同名。

---

## 六、产物（SHA256 待出包后填）

| 产物 | SHA256 | 字节 | 时间 |
|---|---|---|---|
| Windows exe | | | |
| Android APK arm64 | | | |
| Android APK armv7 | | | |
| 鸿蒙 HAP | | | |
