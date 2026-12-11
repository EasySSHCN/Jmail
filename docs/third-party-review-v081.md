# Jmail v0.8.1 第三方审核报告（发版前最后确认）

- 审核方：第三方审核（不采信实现方自述；仅以文件、代码、产物、命令输出为据）
- 审核时间：2026-12-12 04:57–05:25（Asia/Shanghai）
- 工作区：`B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail`
- 排除的证据源（按要求未读）：`coord/inbox/Jmail.md`、`docs/self-review-v081*.md`、任何对话记录
- 允许的第三方材料：`docs/audit-android-m2-v2.md`、`docs/audit-harmony-m3-v2.md`（子代理产出的只读静态核查，非实现方自述，作为计数口径的第二来源交叉核对）

## 总览

| 段 | 内容 | 结论 |
|---|---|---|
| 段1 | 产物与哈希链 | **PASS** |
| 段2 | 两数并报（含推送 D 档分母） | **PASS**（附口径备注，见"问题 P2"） |
| 段3 | 行为级代码核查 | **PASS** |
| 段4 | 未取证与 notes 诚实性 | **FAIL**（4a–4e 全部 PASS；4f 发行归档副本一致性 FAIL） |
| 段5 | 池与合规 | **PASS** |

**结论：打回**（唯一必改项：把 `docs/` 正本同步进 `releases/v0.8.1/`，见"修订清单"）。

---

## 段1：产物与哈希链 —— PASS

### 1.1 manifest 可解析（PASS）

```
PS> $raw=Get-Content docs/build-manifest-v0.8.1.json -Raw; $raw|ConvertFrom-Json
JSON OK
```

字段行号：`commit` :3、`harmony.hap.sha256` :9、`nativeSoBeforeStrip.sha256` :14、`nativeSoInsideHap.sha256` :21、`deviceColdStart` :36-39、`android.arm64.sha256` :47、`android.armv7.sha256` :53、`windows.exe.sha256` :66、`windows.buildOutputSha256` :70、`desensitizeNote` :71、`pendingEvidence` :74。

### 1.2 四项 SHA256 复算（PASS）

`Get-FileHash -Algorithm SHA256`，逐项与 manifest 比对：

| 产物 | 实际 sha256 | manifest 字段 | 实际字节 | manifest bytes | 结论 |
|---|---|---|---|---|---|
| `releases/v0.8.1/Jmail-0.8.1-cn-arm64.apk` | `4628fb526dae6b703cab9d363f7a29e22c681f75a900d44725982c568f2760ac` | `android.arm64.sha256`（:47） | 25,722,102 | 25,722,102 | 一致 |
| `releases/v0.8.1/Jmail-0.8.1-cn-armv7.apk` | `cf2f6a6e7a8e54bf3bc278569432be5153797f291b2c433fc719adf2df0c855f` | `android.armv7.sha256`（:53） | 20,367,812 | 20,367,812 | 一致 |
| `releases/v0.8.1/Jmail-0.8.1-harmony-signed.hap` | `2e8c32c399ec9153f4f010821b27beae656cc319b3380cad5e3470047db0362f` | `harmony.hap.sha256`（:9） | 23,938,573 | 23,938,573 | 一致 |
| `releases/v0.8.1/Jmail-0.8.1.exe` | `f25339b409f0a98e56293eb6e90a6fc2806f1d73ccacc5371c83cee11c746626` | `windows.exe.sha256`（:66） | 20,878,848 | 20,878,848 | 一致 |

构建目录侧同源核对（这些是发布副本的来源，须同哈希）：

```
android/app/build/outputs/apk/cn/release/app-cn-arm64-v8a-release.apk  4628fb52… 25,722,102  mtime 2026-12-12 03:40:40
android/app/build/outputs/apk/cn/release/app-cn-armeabi-v7a-release.apk cf2f6a6e… 20,367,812  mtime 2026-12-12 03:40:40
harmony/entry/build/default/outputs/default/entry-default-signed.hap    2e8c32c3… 23,938,573  mtime 2026-12-12 03:41:23
dist/windows/Jmail.exe                                                  f25339b4… 20,878,848  mtime 2026-12-12 04:04:32
```

四项均与 `releases/v0.8.1/` 内同名文件哈希完全相等 → 发行副本即构建产物，未二次加工（exe 例外，见 1.3）。

### 1.3 exe 专项（PASS）

要求：`windows.exe.sha256` 必须是**发行副本（脱敏后）**，等于 `dist/windows/Jmail.exe` 与 `releases/v0.8.1/Jmail-0.8.1.exe`；另有一 `windows.buildOutputSha256` 为脱敏前构建产物，二者同大小不同 sha。

```
dist/windows/Jmail.exe                                       f25339b409f0a98e56293eb6e90a6fc2806f1d73ccacc5371c83cee11c746626  20,878,848
releases/v0.8.1/Jmail-0.8.1.exe                              f25339b409f0a98e56293eb6e90a6fc2806f1d73ccacc5371c83cee11c746626  20,878,848
windows/src-tauri/target/release/jmail.exe (= buildOutputSha) 5476b12be63c0938b3165bd03effadda6fc516c85f80a654dc862782ed237b54  20,878,848
```

`manifest:70 buildOutputSha256 = 5476b12b…` 与 `windows/src-tauri/target/release/jmail.exe` 实测值**完全一致**，且与发行副本**同大小（20,878,848 B）、不同 sha** —— 与 `desensitizeNote`（:71）声明的"等长脱敏"吻合。

进一步做了**逐字节差分**（不采信注释，直接验"等长"）：

```
build bytes=20878848  dist bytes=20878848  same size=True
differing byte count = 3155
first diff offset = 0xDFBE98  last = 0x12E93CE
diff clusters = 524        （全部为 8 字节等长替换，例：0xDFBE98..0xDFBE9F (len 8)）
--- 首个簇原文 ---
build: B:\dev\.
dist : C:\buil\
```

3,155 个差异字节分布在 524 个 8 字节簇内，且样本簇把构建机绝对路径 `B:\dev\…` 替换成等长 `C:\buil\…` → 确证"抹平构建机绝对路径 + 文件总长不变 + sha 因此变化"。归档内不含 `Jmail-0.8.1-build.exe`（见段5.5）。

### 1.4 SHA256SUMS.txt（PASS）

```
PS> 逐字节检查 releases/v0.8.1/SHA256SUMS.txt
bytes=361
LF-only=4  CRLF=0  CR-count=0
--- raw（`\r` 若存在会显示为 <CR>，实际无）---
f25339b4…  Jmail-0.8.1.exe
4628fb52…  Jmail-0.8.1-cn-arm64.apk
cf2f6a6e…  Jmail-0.8.1-cn-armv7.apk
2e8c32c3…  Jmail-0.8.1-harmony-signed.hap
```

- 4 行 4 项，与 1.2 表逐项一致（哈希串逐字符比对通过）
- 文件内 CR 字节计数 = **0**，4 个换行全部为 **LF**（无 CRLF）

### 1.5 HAP 内 so 与 stripped 逐字节相等 + mtime 链（PASS）

用 `System.IO.Compression` 取出 HAP 内 `libs/arm64-v8a/libjmail_core_ohos.so`，与构建中间产物逐字节比较：

```
stripped bytes=22021496
hapSo   bytes=22021496
BYTE-IDENTICAL = True                      （逐字节 for 循环比较，非仅比哈希）
stripped sha256 = ba3488409a6e3b4ac60acabb6cd9a1e4787c8f56fc6abfcd85f9c363164838de
hapSo    sha256 = ba3488409a6e3b4ac60acabb6cd9a1e4787c8f56fc6abfcd85f9c363164838de
```

比对对象：`harmony/entry/build/default/intermediates/stripped_native_libs/default/arm64-v8a/libjmail_core_ohos.so`（22,021,496 B）。
注：manifest 与 release-notes 把该路径写成 `…/stripped_native_libs/<arm64-v8a>`，实际多一级 `default/`——**路径文字与磁盘不符**，但文件本身找到并验证通过（属笔误，见"问题 P4"）。

mtime 链（严格递增，要求 stripped > 源 so > records.rs）：

```
records.rs      : 2026-12-11 21:51:08   （core/crates/jmail-api/src/records.rs）
pre-strip .so   : 2026-12-12 03:39:08   （harmony/entry/libs/arm64-v8a/libjmail_core_ohos.so，22,021,736 B，sha 65742a20…）
stripped .so    : 2026-12-12 03:41:03
HAP             : 2026-12-12 03:41:23
```

`21:51:08 < 03:39:08 < 03:41:03 < 03:41:23` ✅；体积 `22,021,736 → 22,021,496`（-240 B）与 strip 去符号表相符。

---

## 段2：两数并报（含推送 D 档分母）—— PASS（附口径备注）

### 2.1 自己数 §2.1（不采信对照表）

用脚本按 `|` 切列解析 `docs/01-产品方案.md:63-90`（表头 `:61`）：

```
TOTAL ROWS = 28
M2 '—'（应排除）count = 2     :75 快捷键 + 命令面板    :84 E2E 加密
M3 '—'（应排除）count = 2     :75 快捷键 + 命令面板    :84 E2E 加密
M2 适用行 = 26      M3 适用行 = 26
```

我的计数规则与结果：

| 平台 | §2.1 适用行 | "商店"格处理 | 复合格（:70 后台收信＝周期＋推送）处理 | 应得分母 |
|---|---|---|---|---|
| M2 | 26 | :87 自更新=`商店` → 按 N/A 剔除 | 拆 1 行 → 厂商推送单列 | 25 + 1 = **26** |
| M3 | 26 | :87 自更新=`商店` → **保留**、判 D | 拆 1 行 → Push Kit 单列 | 26 + 1 = **27** |

**分母结论**：申报的 M2=26、M3=27 **都不是"缩小"**——两行推送（S-01 厂商推送、S-02 Push Kit）都在分母内且各判 D 档（`conformance:25`、`:36`；`audit-android-m2-v2.md:21,55,64`、`audit-harmony-m3-v2.md:23,57,66`）。M3 的 27 反而比"同规则"多算 1 行 → 方向保守，非夸大。
但两平台对同一个 `商店` 格处理不一致，**口径不对称**，详见"问题 P2"（已由 M3 审计文档自身披露，故不判 FAIL）。

### 2.2 四个百分比算数核对（PASS）

```
23/26 = 0.884615… → 88.5%   ✅ 与 conformance:10 一致
25/26 = 0.961538… → 96.2%   ✅ 与 conformance:11 一致
21/27 = 0.777777… → 77.8%   ✅ 与 conformance:10 一致
22/27 = 0.814814… → 81.5%   ✅ 与 conformance:11 一致
```

分档合计自洽（`conformance:14-17`）：

```
M2  23 + 2 + 0 + 1 = 26  ✅ 等于分母
M3  21 + 1 + 2 + 3 = 27  ✅ 等于分母
```

四份文档（`conformance-matrix-v081.md:10-11`、`release-notes-v081.md:11-12`、`audit-android-m2-v2.md:69-70`、`audit-harmony-m3-v2.md:71-72`）四处数字**完全一致**，无一处只报 A+B。

### 2.3 分母是否含推送（PASS）

- M2：`conformance:25` 明确「**D** 厂商推送（华为/小米/OPPO/vivo）… 零代码（grep 0 命中）」，且 `:16` M2 D=1 → 该行在 26 内。
- M3：`conformance:36` 明确「**D** Push Kit … 零代码 + AGC 推送服务未开通」，`:17` M3 D=3（自更新、Pro、Push Kit）→ 该行在 27 内。

若把推送移出分母会得到 M2 25/25=100%、M3 21/26=80.8%，与实报值不同 → 可反证分母**确实**含推送。

---

## 段3：行为级代码核查 —— PASS

### 3.1 `OAUTH2_TOKEN_PREFIX` —— add_account 阶段拒绝手填密码（PASS）

```
PS> Select-String core/crates/jmail-api/src/lib.rs -Pattern OAUTH2_TOKEN_PREFIX
lib.rs:1289: if cfg.auth_type == AuthType::OAuth2 && !secret.starts_with(OAUTH2_TOKEN_PREFIX) {
lib.rs:5315: const OAUTH2_TOKEN_PREFIX: &str = "oauth2:";
```

`lib.rs:1284` 起即 `pub async fn add_account(&self, cfg: AccountConfig, secret: String)`，`:1289` 的判定位于该函数体内、且在 `:1295` 计账户数、`:1301` 落库**之前**：

```
1284: pub async fn add_account(&self, cfg: AccountConfig, secret: String) -> Result<i64, JmailError> {
1285-1288: 注释（R-20261211-033：OAuth2 凭据必须为授权流写入的访问令牌，不接受手填密码）
1289:     if cfg.auth_type == AuthType::OAuth2 && !secret.starts_with(OAUTH2_TOKEN_PREFIX) {
1290-1293:  return Err(JmailError::Config("OAuth2 账户必须通过「授权登录」完成浏览器授权…若本应用未配置 CLIENT_ID，该通道暂不可用"))
1294:     }
1295:     let enabled = self.db_call(|s| s.count_enabled_accounts()).await?;
```

即：OAuth2 账户的 secret 不是 `oauth2:` 前缀即**入库前**报错，而非等到同步才失败。判定位置正确，属"阶段拒绝"而非"值判空"。

### 3.2 `plaintext_allowed` 覆盖 IMAP/SMTP/POP3（PASS）

策略函数（`core/crates/jmail-protocol/src/lib.rs:690-695`）：

```rust
pub fn plaintext_allowed(security: Security, is_oauth: bool) -> bool {
    match security {
        Security::Tls | Security::Starttls => true,
        Security::None => !is_oauth,
    }
}
```

全部调用点（`grep` 全 core 树，共 6 处调用 + 3 处单测）：

| 位置 | 覆盖协议 | 证据上下文 |
|---|---|---|
| `jmail-api/src/lib.rs:1044` | **IMAP** | 在 `imap_params()`（:1030）内，读 `acc.imap_security`（:1041）后拦截，错误串「OAuth 账户禁止明文 IMAP（D-16/07 §8.3）」 |
| `jmail-api/src/lib.rs:1080` | **SMTP** | 在 `smtp_params()`（:1066）内，读 `acc.smtp_security`（:1077）后拦截，「…禁止明文 SMTP」 |
| `jmail-api/src/lib.rs:5716` | **POP3** | 在 `pop3_params()`（:5699，`pop3_host/pop3_port/pop3_security`）内拦截，「…禁止明文 POP3」 |
| `jmail-api/src/lib.rs:2911` | IMAP（测试连接路径） | `test_connection()`（:2893）IMAP 分探 |
| `jmail-api/src/lib.rs:2944` | SMTP（测试连接路径） | 同函数 SMTP 分探 |
| `jmail-sync/src/engine.rs:2326` | 同步引擎侧 | 引擎兜底 |

单测 `jmail-protocol/src/lib.rs:733-737` 断言三态（Tls+oauth 允许 / None+非 oauth 允许 / None+oauth 拒绝）。三协议 + 两条测试连接路径 + 引擎兜底，**覆盖完整**。

### 3.3 `cipher_memory_security = OFF` 有权衡注释（PASS）

`core/crates/jmail-store/src/lib.rs:67-72`（紧接着 `:78` 的 PRAGMA）：

```
 67:     // R-20261211-028（M2 硬指标「搜索 ≤200ms」性能收口）：
 68:     //   · `cipher_memory_security = OFF`：SQLCipher 4.x 默认 ON，每次分配/释放都
 69:     //     mlock + 清零，代价随查询量线性放大（实测 debug 下搜索 p50≈190ms）。
 70:     //     权衡：关闭后密钥材料可能被换出到 swap/转储。移动端已有 OS 级保护
 71:     //     （Android Keystore 包裹 + 应用沙箱 + 无 swap 分区为主），且本机库文件本身
 72:     //     是加密的——按「可用性优先」取舍，并在 docs/07 §10.2 记录该配置。
```

注释明确写出①性能动机与实测数②**风险本身**（密钥材料可能进 swap/转储）③补偿控制④取舍原则⑤文档落点。不是"只写结论"，合格。

### 3.4 抽查 3 项"已修复"是否真在代码里（PASS）

**(a) 无障碍：底部三 Tab 语义（发布口径 F-20261211-39 / F-39）** — `android/.../ui/nav/JmailApp.kt:1037-1073`：

```
1037:     // F-39 无障碍：字符串在 @Composable 作用域先取值，semantics{} 内不能调 stringResource
1041-1045:  // F-20261211-39（无障碍缺陷，真机实测发现）：三个 Tab 的 icon 原本 contentDescription = null
             // 且 NavigationBarItem 无语义标签 → 无障碍树里三个节点 bounds 全是 [0,0][0,0]…
1050:             icon = { Icon(Icons.Filled.MailOutline, contentDescription = stringResource(R.string.tab_mailbox)) },
1052-1054:      modifier = Modifier.testTag("tab_mailbox").semantics { contentDescription = labelMailbox }
1059/1061-1063: 搜索 tab：icon contentDescription + testTag("tab_search") + semantics
1068/1070-1072: 设置 tab：icon contentDescription + testTag("tab_settings") + semantics
```

三个 Tab **各**同时具备 icon `contentDescription`、`testTag`、`Modifier.semantics{contentDescription}`（不是只改了一个）。配套真机证据见段4.3。

**(b) F-37 语言菜单连开两次** — `bindSheet` 全部命中（harmony/entry/src 全量 ets）：

```
harmony\entry\src\main\ets\components\TabPanes.ets:559:  .bindSheet($$this.langSheetVisible, this.langSheet(), {
harmony\entry\src\main\ets\pages\Index.ets:3012:         .bindSheet($$this.moveSheetVisible, this.moveSheet(), {
harmony\entry\src\main\ets\pages\Index.ets:3018:         .bindSheet($$this.extraSheetVisible, this.extraSheet(), {
```

语言菜单确为双向绑定 `$$`（原单向绑定致状态位不复位），且另外两处 sheet 也已统一为 `$$`。

**(c) F-38 通知开关椭圆滑拨 `.width(40).height(22)`** — 命中 4 组（与 release-notes:110 声称的"四处"一致）：

```
components\NotifyPane.ets:286-287        .width(40) / .height(22)
components\RulesPane.ets:466-467         .width(40) / .height(22)
components\RulesPane.ets:575-576         .width(40) / .height(22)
components\SettingsSubPanes.ets:470-471  .width(40) / .height(22)
```

---

## 段4：未取证与 notes 诚实性 —— **FAIL**

> 分解：4a–4e（题目点名三份正本的五项要求）**全部 PASS**；4f（发行归档副本一致性，本审核新增的必查项）**FAIL**。故本段判 FAIL。

### 4a release-notes §五 七项逐条在（PASS，针对 `docs/release-notes-v081.md`）

| 要求 | 行 | 原文要点 | 判定 |
|---|---|---|---|
| 厂商推送 | `:68` | 缺各厂商推送凭据与签名指纹登记，本版未启用 | ✅ |
| Push Kit | `:69` | 缺 AGC 项目推送服务开通 | ✅ |
| OAuth2 CLIENT_ID | `:70` | 缺 Google/Microsoft CLIENT_ID | ✅ |
| 商店上架 | `:71` | 五大商店+Google Play+HarmonyOS NEXT 均未上架 | ✅ |
| bundleName | `:72` | 仍 `com.jmail.app`，与 Android `cn.jmail.app` 不同名 | ✅ |
| IDLE ≥4h | `:73` | "**未实测**…**需长时驻留验证**（4 小时连续无干扰运行），**非单次测试窗口所能覆盖**" | ✅ 语义等价"需长时驻留，非窗口可验" |
| F-37/F-38 真机外观 | `:74` | "代码级已改并通过 hvigor 构建，**真机外观未取证**" | ✅ |

### 4b §九 五动作/手势/附件＝代码级、真机未取证（PASS）

`release-notes-v081.md:136-144` 表三行，逐行写「**代码级验证**」+「**真机未取证**」+ 原因（连续 3 窗 CH-A 因干净设备无邮件无法驱动列表项）。`:144`「本节不作"已通过"表述」。口径与 `conformance:91-93`、`manifest` 一致。

### 4c conformance 分层与证据文件存在性（PASS）

分层齐备：`5.1 已真机验证`（:58）、`5.1b 观测但未落盘`（:68）、`5.2b 疑似缺陷已定性`（:76）、`5.3 仅代码级`（:83）、`5.4 未取证残余`（:95）。

用 `Test-Path` 逐条验 5.1 / 5.2b 引用的证据文件（"文件里写了"不算证据，故实测存在性 + 大小 + 尺寸）：

| 5.1 行 | 引用文件 | Test-Path | 实际大小 / 尺寸 |
|---|---|---|---|
| 向导三档可见 | `docs/evidence/r026-wizard-pop3.png` | **True** | 158,823 B / 1152×2376 |
| POP3 档文案 | `docs/evidence/r029-pop3-label.png` | **True** | 176,300 B / 1152×2376 |
| 鸿蒙本版 2e8c32c3 冷启 | `docs/evidence/v081-harmony-coldstart-hilog.txt` + `.jpeg` | **True** | txt **0 B**；jpeg 155,822 B / **1260×2720**（与 manifest:41 声称"152KB, 1260x2720"一致） |
| 无障碍 Tab desc 非零 bounds | `docs/evidence/pending-merge/v081-android-regression.log` | **True** | 1,208 B，正文含 dump 原文 |
| 免费额度 0/5 | `docs/evidence/pending-merge/v081-android-settings.png` | **True** | 169,665 B / 1152×2376 |
| 5.2b 隐私门定性 | `docs/evidence/pending-merge/v081-android-gate-diagnosis.log` | **True** | 1,329 B，含 `clickable=false`/父 `clickable=true` 原文 |

我另行打开 5.1 第4、5 行的两份 log 核对正文与结论是否对得上（不是只看文件名）：

```
v081-android-regression.log:
  desc='邮箱'  bounds=[0,2136][368,2256]      ← 非零 bounds，"文本节点仍为 0"
  desc='搜索'  bounds=[392,2136][760,2256]
  desc='设置'  bounds=[784,2136][1152,2256]
  input tap 968 2196（desc='设置' 中心）→ 成功进入设置页
  设置页 dump 原文：'账户管理' → '0/5'
  version=0.8.1-cn  APK=4628fb52…（与本版 arm64 APK 哈希一致 —— 确系本版产物）
v081-android-gate-diagnosis.log:
  class=android.widget.TextView, clickable=false, bounds=[735,1446][948,1506]
  父级链：[父0] class=android.view.View clickable=true …
  点父级容器中心 (842,1476) → 成功切屏
```

→ 5.1 每行引用的文件**真实存在且内容支持结论**；两份 log 还带本版 APK 哈希，可与段1.2 对上（可复算）。

### 4d "全部通过/暂不支持"措辞（PASS，均为否定式）

全量搜索 7 份文档（`docs/` 三份 + `releases/v0.8.1/` 三份 + `release-checklist-v081.md`），命中 5 处，**全部是否定式/自我约束式**：

```
docs/release-notes-v081.md:29:  **这两个不是"暂不支持"，是"本版未完成"**
docs/release-notes-v081.md:88:  ## 七、…（不写"全部通过"）
docs/release-notes-v081.md:119: …故本节不作"全部通过"表述。
conformance:108:                 …均不计入"已通过"
release-notes :144:              本节不作"已通过"表述。
```

无一处把"全部通过"用作结论性断言。措辞合格。

### 4e 三份正本交叉一致性（PASS）

| 事实 | manifest（docs/） | release-notes（docs/） | conformance（docs/） | 一致？ |
|---|---|---|---|---|
| 鸿蒙冷启 | `:36-44` `result:"PASS"`、`verifiedBuild:"2e8c32c3 (this release HAP)"`、证据 hilog+jpeg | `:112` "✅ **已取证（本版 2e8c32c3）**"，CH-B 04:43–04:49 | `:50` "✅ **本版 2e8c32c3 冷启无 panic**" | **一致（均为已取证 2e8c32c3）** |
| 五动作/手势/附件 | `:74+` pendingEvidence 未列这三项为"未做"（由 conformance/notes 承接） | `:114-116`、`:140-142` ❌未做 / 代码级 | `:91-93` 仅代码级、真机未取证 | **一致（均为代码级未取证）** |

正本三份对这两项表态无矛盾 → 题目要求的交叉检查在**正本范围内 PASS**。

### 4f 发行归档副本一致性 —— **FAIL（本审核新增必查项）**

理由：三个文件名在仓库里存**两份**——`docs/` 正本与 `releases/v0.8.1/` 归档副本。归档副本才是随包分发、用户实际打开的那一份；"发版最后确认"必须确认随包文档不自相矛盾。实测两者已分叉：

```
docs/build-manifest-v0.8.1.json     4,987B  2026-12-12 04:44:35
releases/v0.8.1/BUILD-MANIFEST.json 4,730B  2026-12-12 04:42:36   ← 早 2 分钟，未同步
docs/conformance-matrix-v081.md     6,848B  2026-12-12 04:53:37
releases/v0.8.1/CONFORMANCE-MATRIX.md 5,834B 2026-12-12 04:37:15  ← 早 16 分钟
docs/release-notes-v081.md         13,007B  2026-12-12 04:56:00
releases/v0.8.1/RELEASE-NOTES.md   11,458B  2026-12-12 04:42:36   ← 早 13 分钟
```

`Compare-Object` 逐行差分，归档副本（`=>` 表示仅归档侧有、`<=` 表示仅正本侧有）：

**BUILD-MANIFEST.json**

```
=> "resultOnPreviousBuild": "PASS",
=> "verifiedOnBuild": "de6e9244 (previous build, same R-036 toolchain)",
=> "note": "This build (2e8c32c3) has not yet been installed; cold-start re-verification pending a CH-B window."
=> "Harmony cold start on THIS build (2e8c32c3): needs CH-B window",
<= "result": "PASS",
<= "verifiedBuild": "2e8c32c3 (this release HAP)",
<= "verifiedAt": "2026-12-12 04:43-04:49 (CH-B 192.168.200.218:35457)", evidence: [hilog.txt, jpeg]
<= "Harmony cold start on THIS build (2e8c32c3): VERIFIED 04:43-04:49 CH-B (see harmony.deviceColdStart.evidence)",
```

→ 归档 manifest 写的是"**本版尚未装机**、冷启仍待 CH-B 窗口、只有上一版 de6e9244 验过"，与正本（已取证 2e8c32c3）**结论相反**。

**CONFORMANCE-MATRIX.md**

```
=> | M3 | 冷启动 | ≤2s | ⏳ 上一版构建冷启无 panic；**本版 2e8c32c3 尚未装机验证** | manifest:39-41 |
=> ### 5.1 真机取证（…）            ← 缺"鸿蒙本版冷启""无障碍""免费额度"三行
=> ### 5.2 真机观测但未落盘（…）    ← 无 5.1b/5.2b 编号，仍列"鸿蒙冷启无 panic（上一版 de6e9244）"
=> ### 5.3 仅代码级                 ← 缺五动作/手势/附件三行
=> ### 5.4 未取证                   ← 缺 F-37/F-38 行
=> - …core 全量测试 55 target 全绿（12-12 03:15 运行，**未存日志**）
<= | M3 | 冷启动 | ≤2s | ✅ 本版 2e8c32c3 冷启无 panic（hilog 0 命中，进程存活） | hilog.txt + .jpeg
<= ### 5.1b / ### 5.2b（分层齐备）
<= | 阅读页五动作 … | 真机未取证
<= | 会话行手势滑动批量选择 … | 真机未取证
<= | 附件打开/保存 … | 真机未取证
```

→ 归档 conformance 缺 5.1b/5.2b 两层、5.1 少三行证据、5.3 少三行（五动作/手势/附件），冷启结论与正本相反；核心测试口径也不同（"55 target 全绿、未存日志" vs 正本"418 passed / 1 failed + 日志路径"）。

**RELEASE-NOTES.md（最严重）**

```
=> | **真机冷启无 panic（证③）** | ⚠️ **未取证** | 待 CH-B 窗口…      ← 与正本"已取证"相反
=> > 结论：…但**冷启与两项 UI 修复的真机取证尚未完成**…

<= - **IDLE 长连接保活 ≥4 小时**：未实测…需长时驻留验证…            ← §五 缺这条
<= - **鸿蒙 F-37/F-38 真机外观**：…真机外观未取证                    ← §五 缺这条
<= | **阅读页五动作** | ❌ 未做 | …（池号 R-20261212-003）           ← §7.2 四行全缺
<= | **会话行手势滑动** | ❌ 未做 | …（R-20261212-004）
<= | **附件打开/保存** | ❌ 未做 | …（R-20261212-005）
<= | **IDLE ≥4h** | ❌ 未测 | …（R-20261212-006）
<= ## 九、阅读主链路的验证口径（LEAD 2026-12-12 裁定）                ← §九 整节缺失
```

→ 归档 notes 的 §五 只有 5 条，**缺 IDLE ≥4h 与 F-37/F-38 两条已知限制**；**整节缺 §九**；§7.2 缺五动作/手势/附件/IDLE 四行。也就是说：按现状发出去，用户拿到的说明**既不提 IDLE 未验、也不提 F-37/F-38 外观未取证、更不提五动作仅代码级** —— 这是"漏披露已知限制"，恰好是本段要守的东西；同时它还把冷启写成"未取证"，与 manifest/conformance 的正本相反。

**该 FAIL 不影响段1 哈希链**：三份文档不在 `SHA256SUMS.txt` 覆盖范围内（仅 4 个产物），修正文档不需要重建产物，四项哈希不变。

---

## 段5：池与合规 —— PASS

### 5.1 pool 可解析（UTF-8 BOM 去除后）

```
BOM check: first3 = EF BB BF          ← 有 BOM，已按 UTF-8 读并剥离
JSON parse OK
version=1  createdAt=2026-12-03T12:59:49+08:00  items=203
```

### 5.2 各状态条数

```
 177  [完成发布]
  18  [已关闭]
   4  [已开发未发布]
   4  [记录]
------ 合计 203
```

### 5.3 恰好 4 条 `已开发未发布`，且就是 003~006（PASS）

`分组计数 = 4`，四条 id 全命中 `R-20261212-003/004/005/006`，无第 5 条、无重复 id（`Group-Object id` 重复数 = 0）：

| id | title | status | 【开发状态】 | 【剩余工作】 |
|---|---|---|---|---|
| `R-20261212-003` | 阅读页五动作真机取证（回复/转发/星标/标未读/删除） | 已开发未发布 | ✅ | ✅ |
| `R-20261212-004` | 会话行手势滑动批量选择真机取证 | 已开发未发布 | ✅ | ✅ |
| `R-20261212-005` | 附件打开/保存真机取证 | 已开发未发布 | ✅ | ✅ |
| `R-20261212-006` | IDLE 长连接保活 ≥4h 实测 | 已开发未发布 | ✅ | ✅ |

detail 原文抽样（含两段标记，非空壳）：

```
R-20261212-003: 【开发状态】代码已就位：ReadScreen.kt 五动作按钮 + MailRepository 调用链；单测覆盖状态变更。
                验证结论：代码级通过、真机未取证。【剩余工作】需在带真实邮件的环境补真机回归（或 mock IMAP +
                debug 包夹具）；未取证原因：连续 3 窗（04:46/04:52/05:05 CH-A）因干净设备无邮件无法驱动列表，
                属测试环境限制非产品缺陷。
R-20261212-006: 【开发状态】IDLE 通道代码已就位（jmail-sync 引擎 + 门面 start_idle/stop_idle，UniFFI 符号已验）。
                验证结论：代码级通过、4h 保活未测。【剩余工作】申请一个 ≥4h 无干扰的 CH-A 窗口实测保活时长。
```

`statusHistory` 四条均为单条 `已开发未发布@2026-12-11T20:54:58Z` —— **从未被置为 `完成发布`**。反向检索"标题含五动作/手势/附件/IDLE 且状态=完成发布"仅命中一条历史项 `R-20261211-002`（鸿蒙端五动作无 onClick 的**另一**缺陷，已修复发布），与本四条不冲突、不构成"改写成完成发布"。

### 5.4 这 4 条未被写成 `完成发布`（PASS）

见 5.3 末段：状态字段与 statusHistory 双向核对，均为 `已开发未发布`。

### 5.5 `releases/v0.8.1/` 不含构建产物 exe（PASS）

```
Test-Path releases/v0.8.1/Jmail-0.8.1-build.exe   →  False
Get-ChildItem releases/v0.8.1 -File | ? Name -match 'build'  →  仅 BUILD-MANIFEST.json
```

归档目录实际内容（8 项，全部为发行件 + 4 份文档）：

```
  4,730  BUILD-MANIFEST.json
  5,834  CONFORMANCE-MATRIX.md
 25,722,102  Jmail-0.8.1-cn-arm64.apk
 20,367,812  Jmail-0.8.1-cn-armv7.apk
 23,938,573  Jmail-0.8.1-harmony-signed.hap
 20,878,848  Jmail-0.8.1.exe
 11,458  RELEASE-NOTES.md
 23,023  SELF-REVIEW-R3.md
    361  SHA256SUMS.txt
```

无 `*-build.exe`。（`SELF-REVIEW-R3.md` 随包分发是自复审报告，不在禁读清单，也不影响判据，仅记录。）

---

## 发现的问题（按严重度）

### P1【严重 · 阻断】发行归档三份文档为过期副本，与正本结论相反且漏披露

- 文件：`releases/v0.8.1/BUILD-MANIFEST.json`（04:42）、`releases/v0.8.1/CONFORMANCE-MATRIX.md`（04:37）、`releases/v0.8.1/RELEASE-NOTES.md`（04:42）
- 事实：三份均为 04:37–04:42 的中间态，`docs/` 正本在 04:44–04:56 已更新（冷启取证完成）但未回写归档。
- 后果（按危害排序）：
  1. `RELEASE-NOTES.md` §五 缺 **IDLE ≥4h 未实测** 与 **F-37/F-38 真机外观未取证** 两条已知限制；§7.2 缺五动作/手势/附件/IDLE 四行；**整节缺 §九**（五动作验证口径）。→ 用户侧漏披露。
  2. 冷启结论与 manifest/conformance 正本**相反**（归档：本版未装机；正本：已取证 2e8c32c3）。
  3. `CONFORMANCE-MATRIX.md` 缺 5.1b/5.2b 分层、5.1 少 3 行证据、5.3 少 3 行。
- 修订：把 `docs/build-manifest-v0.8.1.json`、`docs/conformance-matrix-v081.md`、`docs/release-notes-v081.md` 覆盖到归档同名文件（`BUILD-MANIFEST.json` / `CONFORMANCE-MATRIX.md` / `RELEASE-NOTES.md`）。**不需重建产物**：四项哈希不在这些文档的变更范围内，`SHA256SUMS.txt` 4 行仍然有效（对比两份 manifest 的 4 组 sha256 完全相同，仅为冷启段/待办段差异）。

### P2【中 · 口径】M2/M3 分母对同一个"商店"格处理不一致

- `:87 自更新（签名校验+回滚）` 的 M2 列 = `商店` → `audit-android-m2-v2.md:19,21,51` 判 N/A 剔除；M3 列同为 `商店` → `audit-harmony-m3-v2.md:53` 判 **D 并保留在分母**。
- 结果：M2 分母 26（25 适用行 + 推送 1），M3 分母 27（26 适用行 + Push Kit 1）。同一规则下 M3 应为 26 → 21/26 = **80.8%**、22/26 = **84.6%**。
- 性质：方向**保守**（报出的 77.8% 低于同口径 80.8%），且 `audit-harmony-m3-v2.md:79` **主动披露了两个数**并请 LEAD 定夺 → 不是隐瞒，不判 FAIL。
- 影响：`M2 88.5%` 与 `M3 77.8%` 不同口径，**不可直接横向比较**；对外叙事若拿这两个数比"鸿蒙落后 Android 10.7 个百分点"，其中约 3 个百分点来自口径差异。
- 建议（非阻断）：M3 一并按"商店=N/A"处理，主口径改为 80.8%/84.6%；或 M2 也保留自更新为 D（分母 27）。二者选一，避免双标。

### P3【中 · 自证】正本 `release-notes` 与 `conformance` 对"HAP sideload"行的表述自相矛盾

- `conformance-matrix-v081.md:53`：「API 12 基线下 HAP sideload | ⏳ 上一版构建曾装机通过；**本版未装机** | 同上一行」
- 但同表 `:50` 与本版冷启取证的前提就是"**装当前发布 HAP 2e8c32c3** 并启动成功"（`release-notes:112`、`manifest:36-44`）。"本版未装机"字面为假；且证据列写"同上一行"（指向冷启行），与"sideload 到 OpenHarmony 发行版"这一不同判据错配。
- 修订：改为「本版 HAP 已在 CH-B（HarmonyOS NEXT）装机冷启通过；**OpenHarmony 发行版 sideload 未做**（上一版曾过）」，证据列不要复用冷启行。

### P4【中低 · 自证】正本 `manifest.pendingEvidence` 保留已过期的待办项

- `docs/build-manifest-v0.8.1.json:74+` 仍有 `"Android accessibility fix (bottom tabs non-zero bounds): needs CH-A window"`，但 `conformance:65` 已把同一项列为 **5.1 已真机验证**，证据 `v081-android-regression.log`（04:48）+ `v081-android-gate-diagnosis.log`（04:52）实测存在且含非零 bounds 原文。
- 即：manifest 与 conformance 对"无障碍是否已取证"给出相反答案（一个说还需窗口，一个说已取证）。属过期未清，非夸大。
- 另：`nativeSoInsideHap` 路径与实际磁盘差一级 `default/`（`stripped_native_libs/default/arm64-v8a/…`）。

### P5【低 · 证据强度】冷启 hilog 证据为 0 字节，不可自证"命令跑过"

- `docs/evidence/v081-harmony-coldstart-hilog.txt` = **0 B**。0 字节与"grep 无命中"一致，但与"命令没执行"也一致，二者不可区分。
- `release-notes:112` **自己就把这个局限写明了**（"无法区分'跑了且 0 命中'与'没跑'"），并以"进程存活"为主证 + `.jpeg`（1260×2720，实测可读）为辅证 → 属**诚实但偏弱**，不判 FAIL。
- `conformance:58` 的栏目名是"已真机验证（**有可复算的证据文件**）"，0 字节文件严格说不可复算。建议下一版留存 `hilog -x > file`（含原始行数）与 `ps -A | grep jmail` 输出，让 5.1 的"可复算"名副其实。

### P6【低 · 记录】conformance §六 的 core 测试数无法独立复算

- 声称"**418 passed / 1 failed**（2026-12-12 05:08 运行…修复后三次连跑 3 passed）"，日志 `.tmp/testlogs/cargo-test-workspace.log`。
- 我读取时该日志正被**一次进行中的 `cargo test`** 覆盖写入（独占锁，需 `FileShare.ReadWrite` 才能读）：当时 41 个 `test result:` 行、累计 **371 passed / 0 failed**、且末尾停在 `running 3 tests`（未跑完）。→ 418/1 这一历史数字已被覆盖，无法复算。
- 不属于五段判据（段1–5 未要求 core 测试），仅记录；若要作为发版证据，应写到独立文件（如 `.tmp/testlogs/cargo-test-0508.log`）不再复用同一路径。

---

## 判据合理性异议（按题目要求明确指出）

1. **"§2.1 有多少条要求"本身不是唯一确定数**。`:70 后台收信` 单元格同时含"周期同步"与"推送"两个可独立验收的能力；把它算 1 条还是 2 条，直接决定分母 26/27。本报告采用"拆分"规则（与两份审计一致），并同时给出不拆分的结果，避免用计数规则操纵比率。建议把计数规则写进 `01-产品方案.md` 表注，否则每次发版都要重新吵一次分母。
2. **"每行须引真实存在的证据文件"应用 Test-Path 之外再加"内容支持结论"**。0 字节 log 能过 `Test-Path` 却什么也证明不了；本报告对 5.1 的两份 log **读了正文**并与结论对齐，才判它合格。建议把该条判据固化为"存在 + 非空 + 正文含判据关键字"。
3. **不要求本环境补真机证据**。F-37/F-38 外观、IDLE ≥4h、五动作/手势/附件这类项在无真机窗口/无邮件数据的环境下不可能产出证据。我的判定标准是"**是否如实声明未取证并把口径写清**"，而不是"是否已有真机截图"；三份正本在这一点上合格，故 4a–4e 判 PASS。相应地，这四项的**验收闭环由需求池 `R-20261212-003~006` 承接**（已核对状态与 detail），发版可以带缺口，但缺口必须有单、有归属、有剩余工作。
4. **"三份文档"应理解为"随包分发的那三份"**。这是我把 4f 列为必查并判 FAIL 的唯一理由：仓库里同一文件名存在两份，正本一致、归档分叉，而用户拿到的是归档。若认为归档副本不属审核对象，则段4 可改判 PASS——但"发版最后确认"不该放过一个自己跟自己打架的发行目录。

---

## 结论：**打回**

五段中 段1/段2/段3/段5 **PASS**，段4 **FAIL**（4a–4e PASS，4f 归档副本一致性 FAIL）。

**必改清单（改完即可复验通过，无需重建任何产物）**

1. 覆盖归档文档三份（P1）：
   - `docs/build-manifest-v0.8.1.json` → `releases/v0.8.1/BUILD-MANIFEST.json`
   - `docs/conformance-matrix-v081.md` → `releases/v0.8.1/CONFORMANCE-MATRIX.md`
   - `docs/release-notes-v081.md` → `releases/v0.8.1/RELEASE-NOTES.md`
   - 复验命令：三对文件 `Compare-Object` 应无差异；`SHA256SUMS.txt` 4 行哈希保持不变（不需要重算）。
2. 修 `conformance-matrix-v081.md:53` 的"HAP sideload 本版未装机"表述（P3）。
3. 清 `build-manifest-v0.8.1.json:74+` 中已过期的无障碍待办项；顺手修 `stripped_native_libs` 路径笔误（P4）。
4. 口径二选一并写进表注（P2）：M3 分母 26（80.8%/84.6%）或 M2 分母 27；选定后同步 `release-notes:11-12`、`conformance:10-17`、两份审计文档。

**可选改进（不阻断）**：P5 冷启证据留存原始 hilog 全文与 `ps` 输出；P6 core 测试日志另存独立文件。

**PASS 项不需再证**：四项产物哈希与 `SHA256SUMS.txt`（LF）、HAP 内 so 与 stripped 逐字节相等及 mtime 链、exe 等长脱敏的双哈希关系、`OAUTH2_TOKEN_PREFIX` 阶段拒绝、`plaintext_allowed` 三协议覆盖、`cipher_memory_security=OFF` 权衡注释、无障碍/F-37/F-38 代码落地、`§五`七条限制与 `§九`口径、5.1 证据文件真实存在且内容对得上、否定式措辞、池 4 条 `已开发未发布` 及其 detail 双段、归档无 `build.exe`。
