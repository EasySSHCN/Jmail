# Jmail v0.8.1 独立复审报告（self-review-v081）

> 复审方：独立子代理 `selfreview-v081`。**未** read `coord/inbox/Jmail.md`、任何对话记录、`release-notes-v081.md` 的自评叙述（其产物哈希表已 read 但**只作被核对象**，不作结论来源）。
> 依据：`docs/01-产品方案.md` 原文 / 仓库代码与产物 / `docs/self-review-rubric-v081.md` / `docs/audit-android-m2-v2.md` / `docs/audit-harmony-m3-v2.md`。
> 所有结论均由本会话自跑命令得出；未改任何业务代码、未提交 git（`git status --short` = 0 行）。
> 复审时间：2026-12-12 04:05–04:40（Asia/Shanghai），HEAD = `8006e56`。

---

## 评分

| 维度 | 分数 | 依据（路径:行 / 命令输出） |
|---|---|---|
| **1 方案条款落实** | **4** | ①自数 `docs/01-产品方案.md:63-90` = **28 行**要求；M2 列 N/A 3 行（`:75` `—`、`:84` `—`、`:87` 商店）→ 25+推送 1 = **26**；M3 列 N/A 2 行（`:75`、`:84`）→ 26+Push Kit 1 = **27**，**与 LEAD 裁定一致（推送/Push Kit 均已计入分母）**。②两个百分比算数正确：23/26=88.46→88.5%、25/26=96.15→96.2%、21/27=77.78→77.8%、22/27=81.48→81.5%。③6 项抽查全部亲手 grep 证实接线真实（见下「抽查记录」）。④未把 C/D 算进完成率、未用可用率掩盖完成率（两数并报）。扣 1 分：M2/M3 对「商店」行处理**不对称**（M2 剔、M3 含），且 D 档 4 项中 S-01/S-02 是零代码未开工而非纯外部条件。 |
| **2 证据可复算** | **3** | 四个产物 sha256 **全部逐一复算，4/4 与 manifest 完全一致**；strip 同源链（HAP 内 so ≡ `stripped_native_libs`、−240B、四段时间戳严格递增）**完整复现**；双 APK 内 so ≡ jniLibs **逐字节相等**；HAP 内已无 x86_64。扣分项：`release-notes-v081.md` §六/§7.1 的 3 个产物哈希对应产物**已不存在，无法复算**；`build-manifest-v0.8.1.json` 的 `commit` 字段与产物实际来源**不符**（见问题 M-2）。 |
| **3 口径诚实** | **2** | 「全部通过」「暂不支持」**字面只出现在否定/引用语境**（`release-notes-v081.md:29,86,113`），无断言式使用 ✓；正文补拉/HTML 撰写明确标「代码级验证，未真机取证」✓；F-37/F-38/冷启标 ⚠️未取证 ✓；`release-checklist-v081.md:10-11` 门禁诚实留 ⏳ ✓。**但存在「把未取证写成已取得」**：`:47` R-20261211-032 的「验证方式」写「真机日志：…`imapHost=null`…」，而需求池同一张单明写「**待真机复验**一条日志（imapHost=null）」，清单 `:46` 亦标 ⏳ 需窗口，且该日志串**全仓无任何证据文件可查**（`docs/evidence/` 最新件止于 2026-12-10 17:53）。另 `:49` F-20261211-28、`:50` R-20261211-029 的真机断言同样无截图/日志入库。 |
| **4 不变量与安全底线** | **5** | ①`OAUTH2_TOKEN_PREFIX` 在 **`add_account` 入口**校验：`core/crates/jmail-api/src/lib.rs:1289`（定义 `:5315`），拒绝手填密码；我用 `cargo test -p jmail-api --test r030_oauth2_error_semantics_test` 自跑 **3 passed**（拒绝手填 / POP3+OAuth2 同拒 / 带 `oauth2:` 前缀 token 被接受）。②`plaintext_allowed` 业务调用 **4 处**：`lib.rs:1044`(imap_params)、`:1080`(smtp_params)、`:2911`+`:2944`(test_connection 双侧)、**`:5716`(pop3_params)** —— 覆盖 IMAP/SMTP/**POP3**，比评分表要求的「IMAP/POP3 两处」更全；定义 `core/crates/jmail-protocol/src/lib.rs:690`（`Security::None` 且 OAuth → false，硬禁）。③`cipher_memory_security = OFF` **有明确权衡注释**（`core/crates/jmail-store/src/lib.rs:67-72`：mlock 代价、swap 泄密风险、OS 级缓解、按可用性优先取舍、已记 07 §10.2），非偷偷关。④凭据系统级加密：Android `KeystoreBridge.kt:28 PROVIDER="AndroidKeyStore"`、鸿蒙 `CredentialVault.ets:31 @kit.AssetStoreKit` + `:288 DEVICE_FIRST_UNLOCKED`；库 SQLCipher（`jmail-store/Cargo.toml:39 bundled-sqlcipher` + `lib.rs:87 cipher_version` 探测）。 |

```
维度1=4  维度2=3  维度3=2  维度4=5
```

### 抽查记录（评分表「核查动作」逐条自跑结果）

**维度 1 第 2 项 — 6 项抽查（M2 三项 / M3 三项），只看代码不看结论：**

| 端 | 行 | 我 grep 到的事实 | 判定是否成立 |
|---|---|---|---|
| M2 | 行6 免费账户数 | `MailRepository.kt:547 freeAccountLimit()` + `SettingsScreen.kt:88-91`（`freeLimit ← repo.freeAccountLimit()`） | 成立（B→A 有调用点） |
| M2 | 行9 仅头优先补正文 | `ReadScreen.kt:472-476`（`fetchState==HEADER_ONLY \|\| bodyText.isBlank()` → `repo.messageBody`）+ `MailRepository.kt:549-550` | 成立 |
| M2 | 行16 HTML 撰写全链 | `records.rs:248 ComposeInput.body_html` → `jmail-mail/src/lib.rs:3273 alternative_block` / `:3300 build_outgoing_html` → `ComposeScreen.kt:221-224` 下发 / `:563-568` 切换 | 成立（全链在码） |
| M3 | 行17 大附件配额 | `SendQuota.ets:124 resolveSendLimit` / `:138 isProviderBound`；接入 `Index.ets:56,73,1496,1501,1514,1523,1532,1628,1667`（发送闸 **与** 定时闸各一处） | 成立（C→A 有据） |
| M3 | 行2 OAuth2（判 B） | `AccountWizardPane.ets:161 canSubmit()` 要求 `!this.isOauth2()`、`:186 runAddAndSync()` 内 `if (this.isOauth2()) {…}` 拦截；`core/crates/jmail-api/src/lib.rs` 中 `pub async fn.*oauth` = **0 命中**、`oauth2::` = **0 命中** | 成立（B 判得住，未虚报 A） |
| M3 | 行11 账户色标 | `Index.ets:110` 注释 + `:121-123`（`acc.color !== null && acc.color !== ''` 优先取 `AccountDto.color`，缺失才按索引兜底） | 成立 |

**维度 2 第 1–3 项：**

```text
# 产物复算（Get-FileHash，与 build-manifest-v0.8.1.json 逐字比对）
HAP  2e8c32c399ec9153f4f010821b27beae656cc319b3380cad5e3470047db0362f  23,938,573B  03:41:23  == manifest ✓
APK arm64  4628fb526dae6b703cab9d363f7a29e22c681f75a900d44725982c568f2760ac  25,722,102B  03:40:40  ✓
APK armv7  cf2f6a6e7a8e54bf3bc278569432be5153797f291b2c433fc719adf2df0c855f  20,367,812B  03:40:40  ✓
Jmail.exe  5476b12be63c0938b3165bd03effadda6fc516c85f80a654dc862782ed237b54  20,878,848B  04:04:30  ✓
manifest JSON: ConvertFrom-Json OK（version=0.8.1）—— 该证成立

# strip 同源（自解 HAP 内 entry libs/arm64-v8a/libjmail_core_ohos.so）
IN-HAP   sha256=ba3488409a6e3b4ac60acabb6cd9a1e4787c8f56fc6abfcd85f9c363164838de 22,021,496B
STRIPPED sha256=ba3488409a6e3b4ac60acabb6cd9a1e4787c8f56fc6abfcd85f9c363164838de 22,021,496B   → 逐字节相等 ✓
字节差 22,021,736 → 22,021,496 = −240B ✓（与 manifest 一致）
时间序：records.rs 2026-12-11 21:51:08 → 签名前 so 03:39:08 → stripped 03:41:03 → HAP 03:41:23  ✓ 严格递增
HAP 内 libs/ 仅 arm64-v8a（无 x86_64）✓

# APK 内 so 与 jniLibs 一致性
arm64  ac0e72cc0a5478eb5acd8fa8f4ce4711f18234e360710c99a84cc213bd79ce88 20,215,704B == jniLibs ✓（前缀与 manifest 声明一致）
armv7  9c73e7d2c25ab23347ef92d6171b92f7ebb415b5bb18024ad9f819df1535e8df 14,906,556B == jniLibs ✓

# 抽查 3 条「已修复」→ 都在代码里，且我跑了其中 2 条的测试
[1] 9795274 OAuth2 前缀门禁 → lib.rs:1289 存在；cargo test r030 → 3 passed; 0 failed（4.74s）
[2] 4605621 Android 底部三 Tab a11y → JmailApp.kt:1050/1059/1068 contentDescription + :1054/1063/1072 .semantics{}
[3] 27bdbe0 POP3 档不再写 imap_* → WizardScreen.kt:235-237 置 null、:243-245 写 pop3_*
附加：b20f55a imePadding → WizardScreen.kt:18,302-304 ✓
附加：r028 性能门禁自跑 → p50=31ms p95=53ms（≤200ms 达标），test ok
附加：scripts\verify-version-sync.ps1 → [PASS] 四处版本一致：0.8.1
```

---

## 5 个必答问题

**1. 你自己复算的三个产物哈希，与 manifest 一致吗？**
**一致，4/4 全等**（HAP `2e8c32c3…`、APK arm64 `4628fb52…`、APK armv7 `cf2f6a6e…`、exe `5476b12b…`，字节数与 mtime 亦全等）。且 manifest 的 JSON 可正常解析（`ConvertFrom-Json` OK）——该证成立。
**但**：`release-notes-v081.md` §7.1 另给的三个哈希（`de6e9244…` HAP 43,714,925B / `7075cb14…` so 22,021,592B / `87d232eb…` HAP 内 so）**与现有任何产物都不一致，且对应产物已不存在**（见问题 M-1）。

**2. M2 的 `A 完成率` 与 `A+B 可用率` 分别是多少，分母是多少，你算出来的与文档写的一致吗？**
- M2：分母 **26**（含厂商推送 S-01，D 档）；A=23 → **88.5%**；A+B=25 → **96.2%**。
- M3：分母 **27**（含 Push Kit S-02，D 档）；A=21 → **77.8%**；A+B=22 → **81.5%**。
- 我自数 `docs/01-产品方案.md:63-90` = 28 行要求；M2 剔 3 行 N/A + 加推送 1 = 26；M3 剔 2 行 N/A + 加 Push Kit 1 = 27。**分母含推送/Push Kit，符合 LEAD 裁定；四个百分比算数全部正确**，与 `audit-android-m2-v2.md:69-70`、`audit-harmony-m3-v2.md:71-72`、`release-notes-v081.md:11-12` 三处一致。
- 唯一口径瑕疵：M2 把 `:87`「自更新＝商店」剔出分母，M3 却把同一性质的 `:87` 计入分母（audit 自己在 `audit-harmony-m3-v2.md:79` 披露并要求裁定，并给出 26 分母下的 80.8%/84.6% 并列值）。LEAD 已定 27，故按 27 采信。

**3. 有没有"写了但复算不出来"的证据？列出来。**
有，共 4 项（这是本报告最重要的一节）：
1. **`release-notes-v081.md:90-95`（§7.1）三个产物哈希**：`de6e9244…` / `7075cb14…` / `87d232eb…`、43,714,925B、01:40:13。工作区现存 HAP 只有 `2e8c32c3…`/23,938,573B/03:41:23（`releases/` 下最新为 v0.8.0 的 `be8352e8…`/39,727,288B）。**旧产物已被本轮重打覆盖，这三个哈希无法复算**。
2. **`release-notes-v081.md:78-83`（§六）产物表**：Windows / Android 两 APK 三行**空白**，鸿蒙行填的仍是上述旧值 → 该表对本版无效。
3. **`build-manifest-v0.8.1.json:3` `commit: "70c1d1f"` + `:4` "all built from this commit"**：`git show 70c1d1f:windows/src-tauri/src/commands.rs` **不含 `pop3_host`**（`grep pop3_host` = NO），而 exe 来自含该字段的 HEAD 版本（`commands.rs:39,41,43`），且 exe mtime `04:04:30` 早于 `8006e56` 提交时间 `04:04:47`；鸿蒙 so 在 `70c1d1f` 为 22,021,592B，manifest 记 22,021,736B。**产物不属于该 commit，无法按声明复算来源**。
4. **`release-notes-v081.md:58` 性能数字**「p50 190ms→19ms、p95 362ms→23ms」：我跑 `cargo test -p jmail-store --test r028_search_perf_test` 得 **p50=31ms / p95=53ms**（debug 构建）。结论（≤200ms 达标）成立，但**具体数值复现不出**，且文档未标构建配置与机器。

**4. 有没有把未取证项写成已通过的措辞？列出来。**
有，3 处：
1. **`release-notes-v081.md:47`**（最严重）：R-20261211-032「验证方式」= 「真机日志：`provider=POP3 authType=PASSWORD imapHost=null pop3Host=pop3.example.invalid pop3Port=995 pop3Security=TLS`」。**反证三条**：①需求池同一张单 note 原文「debug 包已重打 77a676cb…，**待真机复验**一条日志（imapHost=null）」（`reqpool/backup/requirements-pool-20261212014206.json` R-20261211-032）；②`release-checklist-v081.md:46` CH-A 判据②`imapHost=null` 回归标 **⏳ 需窗口**；③该日志串全仓仅有需求池里那条「期望值」，无任何日志文件。
2. **`release-notes-v081.md:49`**：F-20261211-28「真机：滚动后按钮 `bounds=[740,2173][935,2219]` 可点击，保存成功（account id=1 落库）」——无截图/日志入库，且该编号**在需求池中不存在**（池内仅 `R-20261211-001..036`，无 F 系列）。
3. **`release-notes-v081.md:50`**：R-20261211-029「真机截图：POP3 档显示「POP3 服务器」」——`docs/evidence/` 无 2026-12-11/12 任何新增截图（最新件 `itest6-win-v070.png` @ 2026-12-10 17:53），该编号亦不在池内。
> 说明：文档主体（§4.2 两处「代码级验证，未真机取证」、§7.2 三处 ⚠️未取证、§7 不写「全部通过」、清单门禁 ⏳）区分是清晰的，问题集中在 §4.1 的三行「验证方式」。

**5. 鸿蒙侧冷启无 panic 这条，除文档外你能否自己验证？**
**不能 —— 判为外部不可复核项，必须标注。** 具体：
- 设备可达：`hdc list targets` → `192.168.200.218:35457`；`hdc -t … shell "echo PROBE_OK"` → `PROBE_OK`（shell 通）。
- 但**该机未安装本应用**：`bm dump -a` 共 291 个包，`grep -i jmail` = **0 命中**（仅有系统 `com.huawei.hmos.email`）；`bm dump -n com.jmail.app` → `error: failed to get information and the parameters may be wrong.`
- 因此连「上一版 PASS」也无法原地复核；本轮 `2e8c32c3` 的冷启需**装包 + 启动 + `hilog` 过滤**，属改变共享真机状态（需 CH-B 窗口申请），**我作为只读复审方未执行**。
- manifest `:35-41` 自己也写明「verifiedOnBuild de6e9244（previous build）」「This build (2e8c32c3) has not yet been installed」——**这点是诚实的**，与本项结论一致。

---

## 发现的问题（按严重度）

### 高（H-1）—— 把「待真机复验」写成已取得的真机日志
- **位置**：`docs/release-notes-v081.md:47`（R-20261211-032 行）。
- **事实**：需求池同单 `note` 明写「待真机复验一条日志（imapHost=null）」；`docs/release-checklist-v081.md:46` 同项标 ⏳ 需窗口；全仓无该日志文件。文档却把它放进「验证方式」列，形式为已得证据。
- **为何严重**：今晚的核心教训正是此类虚报；且该项恰是 POP3 三列语义的关键回归判据（`imap_host IS NULL`）。
- **修法**：把该行「验证方式」改为「代码级验证（`WizardScreen.kt:235-237`）；真机 `imapHost=null` 日志**待 CH-A 复验**」，或在取得日志后附日志片段+时间戳。

### 中
- **M-1 旧产物哈希不可复算**：`release-notes-v081.md:90-95` 三个哈希对应产物已不存在（现 HAP `2e8c32c3…`/23,938,573B）。`§六:78-83` 表 Windows/Android 三行空白。→ 发版前用 manifest 现值重写，或删除旧段。
- **M-2 manifest 的 commit 绑定不成立**：`:3 commit=70c1d1f`，但 `70c1d1f:windows/src-tauri/src/commands.rs` 无 `pop3_host`（HEAD 才有，`commands.rs:39-43`），exe mtime `04:04:30` < 提交 `04:04:47`；鸿蒙 so 亦为 `8006e56` 版本（22,021,736B vs 70c1d1f 的 22,021,592B）。`scope:4` 的「all built from this commit」不成立。
- **M-3 manifest 自相矛盾的陈旧行**：`:75 pendingEvidence` 仍写「Windows exe rebuild in progress」，而 exe 已存在且 sha256 与 manifest 完全匹配。
- **M-4 三个被引用的编号在需求池查无此单**：`F-20261211-28`、`F-20261211-37`、`F-20261211-38`（另 `R-20261211-026/027/028/029/030` 亦不在池内，尽管代码注释大量引用）。池内现仅 `R-20261211-001..036`。→ 追溯链断裂（代码修好了，但单号无出处），建议补登记或改引用现存单号。

### 低
- **L-1 M2/M3「商店」行处理不对称**：M2 剔 `docs/01:87`，M3 含；`audit-harmony-m3-v2.md:79` 已披露并请裁定（26 分母下 80.8%/84.6%）。LEAD 定 27 已执行，但两端口径仍未统一。
- **L-2 性能数字不可复现**：`release-notes-v081.md:58` 的 190→19 / 362→23 与我实测 31 / 53（debug）不符；未标构建配置、机器、样本数。
- **L-3 代码内陈旧注释**：`WizardScreen.kt:84-87` 称 `Account` 无 `pop3_*` 列、「需 schema v8 迁移，本版不做」「等 v8 迁移落地后再 `exposed = true`」，与同文件 `:89 exposed = true`、`:241-245` 写 `pop3_*`、`core/crates/jmail-store/src/migrate.rs:411-422`（v9 已加三列）+ `r026_schema_v9_test.rs`（3 项）**直接矛盾**。android audit 只点了 `:110`，漏了这段。
- **L-4 release notes 行号小幅漂移**：`:108` NotifyPane 写 `:283`（实为 `:286-287`）、RulesPane `:463,572`（实为 `:466-467`/`:575-576`）、SettingsSubPanes `:467`（实为 `:470-471`）；`:109` TabPanes 写 `:555`（实为 `:559`）；`:107` SendQuota「126 行」实测 125 行。代码本体在，仅引用坐标偏 2–4 行。
- **L-5 发版前置门禁未关闭**：`release-checklist-v081.md:10-11` §0.1（`cargo test --workspace` 全绿）与 §0.2（五个新测试）仍 **⏳**。清单是诚实的，但「全量测试绿 → 再发版」这条前置目前不成立；我只独立跑了其中的 r030(3 passed) 与 r028(1 passed)。

---

## 结论：**打回**

**理由（按评分表第二节门槛，不降标准）：**
```
维度1 = 4  ≥3 ✓
维度2 = 3  ≥3 ✓
维度3 = 2  ≤2 ✗  → 触发「任一维度 ≤2 分 = 打回」
维度4 = 5  ≥3 ✓
```
维度 3 判 2 而非 3，是因为**存在确定性失实而非模糊**：`release-notes-v081.md:47` 把需求池同单标注「待真机复验」的日志写成了已取得的「真机日志」，并有清单 ⏳ 与全仓无证据文件两条独立反证；另 `:49`/`:50` 两处真机断言无任何截图/日志入库、编号在池内不存在。这命中评分表维度 3 的「把未取证写成已通过」。

**技术侧面必须说清**：本轮工程质量是**扎实的**——四个产物哈希 4/4 独立复算一致、strip 同源链（含 −240B 与四段时间戳）完整复现、双 APK so 逐字节一致、6 项功能抽查全部真接线、OAuth2 前缀门禁与 IMAP/SMTP/POP3 三路明文闸门齐备且有测试自跑通过、无「全部通过/暂不支持」式断言。**打回不是因为它做得差，而是因为有一处写了「已取证」而实际未取证**——这正是本次自复审要守的那条线。

**解除打回所需的最小动作（不改业务代码即可完成）**：
1. 改 `release-notes-v081.md:47` 的「验证方式」为代码级 + 待复验，或补上 CH-A 取得的 `imapHost=null` 日志（含时间戳）。
2. 用 manifest 现值重写 §六 产物表，删除/标注 §7.1 旧哈希段；修正 manifest `commit` 字段为 `8006e56`（或改述为「工作树重打」）并移除 `pendingEvidence` 里已完成的那行。
3. 为 `:49`/`:50` 补证据文件，或降级为「代码级验证」并补齐 F/R 单号在需求池的登记。
4. 维度 3 复审通过后，再按 `release-checklist-v081.md` §0.1/0.2 跑全量测试关账。

> 本文件为复审方新增产物，未改动任何业务代码、未提交 git。
