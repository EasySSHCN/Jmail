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
| **R-20261211-032** | POP3 账户不再同时写 `imap_host/imap_port/imap_security`（此前 `WizardScreen.kt:232` 无条件赋值，POP3 账户带着 imap_* 参数，属埋雷） | **代码级**：`r026_schema_v9_test` 断言 `pop3_host/port/security` 落库且 `imap_host` 为 NULL。**待真机复验**（与需求池同口径）。历史观测：2026-12-11 21:26–21:36 CH-A 窗曾打出 `imapHost=null`，但该日志**未落盘为证据文件**，故**不计为已取证** |
| **R-20261211-033** | OAuth2 凭据从「值判空」升级为「来源校验」：`OAUTH2_TOKEN_PREFIX = "oauth2:"`，`add_account` 阶段即拒绝手填密码 | `r030_oauth2_error_semantics_test` 3 项通过（拒绝手填 / POP3+OAuth2 同拒 / **带前缀 token 被接受**） |
| **F-20261211-28**（池号 R-20261211-031） | 向导填表后输入法弹出把「添加并同步」顶出可视区，用户点不到保存入口 → 加 `imePadding` | **真机观测**于同一 CH-A 窗：滚动后「添加并同步」`bounds=[740,2173][935,2219]` 可点击并成功保存（account id=1 落库），**截图未落盘**（如实标注） |
| **R-20261211-029**（池号同） | POP3 档字段标签显示「IMAP 服务器」→ 改为按 provider 分支（四语言 `wizard_pop3`） | **真机截图**：`docs/evidence/r029-pop3-label.png`（POP3 档显示「POP3 服务器」/「POP3 服务器 · Port」，端口 995） |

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
- **IDLE 长连接保活 ≥4 小时**：**未实测**。该项**需长时驻留验证**（4 小时连续无干扰运行），**非单次测试窗口所能覆盖** —— 属验证方式限制，**不是功能缺陷**；IDLE 通道代码与 UniFFI 符号已就位。具体保活时长目前无证据，不计为通过。
- **鸿蒙 F-37（语言菜单连开两次）/ F-38（通知开关椭圆滑拨）真机外观**：代码级已改并通过 hvigor 构建，**真机外观未取证**（CH-B 窗口时间全用于冷启判据）。

---

## 六、产物（SHA256 待出包后填）

| 产物 | SHA256 | 字节 | 时间 |
|---|---|---|---|
| Windows exe | f25339b409f0a98e56293eb6e90a6fc2806f1d73ccacc5371c83cee11c746626（**发行副本，脱敏后**；脱敏前构建产物 5476b12b… 仅供复现） | 20,878,848 | 2026-12-12 04:04:32 |
| Android APK arm64 | 4628fb526dae6b703cab9d363f7a29e22c681f75a900d44725982c568f2760ac | 25,722,102 | 2026-12-12 03:40:40 |
| Android APK armv7 | cf2f6a6e7a8e54bf3bc278569432be5153797f291b2c433fc719adf2df0c855f | 20,367,812 | 2026-12-12 03:40:40 |
| 鸿蒙 HAP | 2e8c32c399ec9153f4f010821b27beae656cc319b3380cad5e3470047db0362f | 23,938,573 | 2026-12-12 03:41:23 |
---

## 七、鸿蒙侧 v0.8.1 交付与取证状态（不写"全部通过"）

### 7.1 产物（同一提交构建）
```
HAP        2e8c32c399ec9153f4f010821b27beae656cc319b3380cad5e3470047db0362f
           23,938,573B  2026-12-12 03:41:23
签名前 so   65742a205f8bf86e001d6e61d8607088462004d2d92ec58c9a6b60dd17ce130b
           22,021,736B  2026-12-12 03:39:08
HAP 内 so   ba3488409a6e3b4ac60acabb6cd9a1e4787c8f56fc6abfcd85f9c363164838de
           22,021,496B  2026-12-12 03:41:03（hvigor 打包前 strip，故与签名前 so 不同 sha）
```
**同源判据（strip 口径）**：签名前 so mtime `03:39:08` **晚于** `core/crates/jmail-api/src/records.rs` `2026-12-11 21:51:08`；HAP 内 so 与 `stripped_native_libs` 中那一份**逐字节相等**（sha256 均为 `ba348840…`），且 stripped 生成于 `03:41:03`（晚于签名前 so）。→ 同一构建链，非陈旧包。

### 7.2 逐项交付状态

| 项 | 状态 | 证据 |
|---|---|---|
| NAPI so 构建链（R-036） | ✅ 已闭环 | 本轮 `cargo build` 3m17s 成功（lto=thin + 8.3 短路径 + 预编译 OpenSSL）；根因链 5 条见提交 b2aa8dc |
| `backup/restore` 签名适配 | ✅ 代码级 | `harmony/rust/jmail-core-ohos/src/api.rs`（补 `master_password` 参数） |
| `AccountConfigJson` schema v9 三字段 | ✅ 代码级 | `harmony/rust/jmail-core-ohos/src/dto.rs`（`pop3_host/pop3_port/pop3_security`） |
| OAuth2 向导接线（认证方式 Radio） | ✅ 代码级 | `AccountWizardPane.ets`（`authType` 由硬编码改 `@Local`，16 处引用） |
| 大附件按服务商配额 | ✅ 代码级 | `SendQuota.ets`（126 行）+ `Index.ets` 8 处接入 |
| 通知开关改椭圆滑拨（F-38） | ✅ 代码级（hvigor BUILD SUCCESSFUL） | `NotifyPane.ets:283` / `RulesPane.ets:463,572` / `SettingsSubPanes.ets:467` → `.width(40).height(22)` |
| 语言菜单第二次可打开（F-37） | ✅ 代码级（hvigor BUILD SUCCESSFUL） | `TabPanes.ets:555` `bindSheet($$this.langSheetVisible)`（原单向绑定致状态位不复位） |
| **真机冷启无 panic（证③）** | ✅ **已取证（本版 2e8c32c3）** | CH-B 04:43–04:49：装当前发布 HAP → `start ability successfully` → 进程存活 → `hilog -x \| grep -iE 'panic\|undefined symbol\|checksum'` **0 命中**；证据 `docs/evidence/v081-harmony-coldstart-hilog.txt`（**0 字节：grep 无命中即空输出，无法区分“跑了且 0 命中”与“没跑”**）+ `.jpeg`（首屏截图）；结论同时以**进程存活**（ps 计数 1）为据 |
| **F-37/F-38 真机行为** | ⚠️ **未取证** | 同上窗口：语言菜单连续打开两次、通知页 4 个开关呈椭圆滑拨 |
| **阅读页五动作（回复/转发/星标/标未读/删除）** | ❌ **未做** | 连续 3 窗（04:46/04:52/05:05 CH-A）因干净测试设备无账户邮件，无法驱动列表项；代码级已验（`ReadScreen.kt` + `MailRepository` + 单测）。池号 `R-20261212-003` |
| **会话行手势滑动批量选择** | ❌ **未做** | 同上（池号 `R-20261212-004`） |
| **附件打开/保存** | ❌ **未做** | 同上（池号 `R-20261212-005`） |
| **IDLE 长连接保活 ≥4h** | ❌ **未测** | 需 4 小时连续驻留，非单次窗口可覆盖（池号 `R-20261212-006`） |

> 结论：鸿蒙侧**代码与产物已就绪且同源可证**；**本版冷启已在 CH-B 04:43–04:49 取证通过**（证据见 §7.2 表）；**F-37/F-38 两项 UI 修复的真机外观仍未取证**，故本节不作"全部通过"表述。
---

## 八、编号映射（内部编号 ↔ 需求池单号）

| 内部编号 | 池单号 | 内容 |
|---|---|---|
| F-28 / F-20261211-28 | **R-20261211-031** | 向导「添加并同步」被输入法顶出可视区不可达（`imePadding`） |
| F-37 / F-20261212-37 | **R-20261212-001** | 鸿蒙语言菜单第二次点击无效（`bindSheet` 单向绑定） |
| F-38 / F-20261212-38 | **R-20261212-002** | 鸿蒙通知开关呈圆点（`Toggle` 被 `height(44)` 拉伸） |
| R-20261211-032 | 同 | POP3 账户不再写 `imap_*` |
| R-20261211-033 | 同 | OAuth2 凭据须为授权流令牌 |
| R-20261211-036 | 同 | 鸿蒙 NAPI so 在 Windows 重建（lto=thin + 8.3 短路径） |

> 说明：F-xx 是开发过程中使用的内部跟踪号，池以 R-日期-序号 为准。本节消除两套编号的歧义。
---

## 九、阅读主链路的验证口径（LEAD 2026-12-12 裁定）

| 项 | 验证方式 | 说明 |
|---|---|---|
| 阅读页五动作（回复/转发/星标/标未读/删除） | **代码级验证** | `ReadScreen.kt` 按钮 → `MailRepository` 调用链完整；单测覆盖状态变更。**真机未取证**：连续 3 窗（04:46 / 04:52 / 05:05）均因**干净测试设备无账户邮件**无法驱动列表项，属测试环境限制，非产品缺陷 |
| 会话行手势滑动批量选择 | **代码级验证** | 同上；`JmailBatchBar` 与手势回调已接线。**真机未取证**（同上原因） |
| 附件打开/保存 | **代码级验证** | 附件条与系统打开意图已接线。**真机未取证**（同上原因） |

> 本节不作"已通过"表述。若后续有带真实邮件的测试环境，建议补做这三项真机回归。
### 附：阅读页五动作的真机取证进展（截至 2026-12-12 07:10）

**结论：仍在「未取证」，但阻塞点已全部定位，无需再靠试错。**

| 环节 | 状态 | 依据 |
|---|---|---|
| 点击系统权限弹窗 | ✅ 已解 | 目标自身 `clickable=true` 时须点自身（原脚本向上找祖先，命中弹窗容器） |
| 首启三屏 | ✅ 已解 | `PassOnboarding()` 按屏推进；实测 `tap '允许' via self` 一次通过 |
| 手机连 mock IMAP | ✅ 已验证 | `adb reverse tcp:1143` → 服务端日志 `connection from 127.0.0.1:59914` |
| 表单字段定位 | ✅ 已解 | EditText 无 `resource-id`/`content-desc`，Compose label 与字段空间重叠（甚至 label 在字段**下方**）→ 改用 y 升序位置映射，离线单测 8 项断言通过 |
| 含点号字段（`127.0.0.1`） | ✅ 已解 | `input text` 会吃掉 `.`（实测变 `127001`）→ 改按 `.` 分段 + `KEYCODE_PERIOD(56)`，实测回读整串正确 |
| **密码框为何在提交前不可见** | ✅ 已查清 | **提交前 6 个 EditText、0 个 `password=true`**；补填 SMTP 服务器并提交后，布局展开出现 `password=true` 节点（`bounds=[72,1718][1080,1968]`，helper 文本「应用专用密码 / 授权码」）。fixture：`docs/evidence/fixtures/wizard-imap-after-submit.xml` |
| 账户建成 → 同步 → 星标/删除 | ❌ **未完成** | 差最后一步：填 SMTP + 密码 + 提交（v5 脚本已就绪 `ec961ec`），尚未在设备上跑通 |

**给后续接手者的最短路径**：
1. `python scripts/mock_imap.py --port 1143` 起服务
2. `adb reverse tcp:1143 tcp:1143`
3. `powershell -File scripts/run-five-actions-test.ps1`（已含全部修正）
4. 改定位逻辑前先跑 `python scripts/test_wizard_locate.py`（离线，8 断言）

> 若日后有真实邮件环境（真实 IMAP 账户），上述 mock 环节可整体跳过，直接验五动作。
### 附：release 包的加密选项清单（回应 R-20261212-007 影响面）

**release 包不包含任何"明文连接"选项**，这是设计而非缺失：

| 选项 | 端口 | 加密行为 |
|---|---|---|
| SSL 加密（默认开） | IMAP 993 / SMTP 465 | 隐式 TLS |
| SSL 加密关闭 | IMAP 143 / SMTP 25 | **STARTTLS**（仍要求 TLS 升级，不是明文） |

- 「明文测试（本地 fixture）」开关**只存在于 debug 包**（源码 `if (com.jmail.app.BuildConfig.DEBUG)` 守卫），release 编译时整段被裁剪
- 因此 R-20261212-007（`plainFixture` 分支不可达）**只影响 debug 冒烟测试路径**，不改变 release 用户的任何加密行为
- **release 用户无法选择"无加密"** —— 这是有意的安全约束（方案要求凭据与正文传输不得明文）