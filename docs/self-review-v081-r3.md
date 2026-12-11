# Jmail v0.8.1 独立复审报告（第三轮 · self-review-v081-r3）

> 复审方：独立子代理 `selfreview-v081-r3`（第三轮）。
> **未读** `coord/inbox/Jmail.md`、**未读**任何对话记录；`docs/self-review-v081-r2.md` 只当"待验清单"用，不作结论来源。
> 依据：`docs/01-产品方案.md` / 仓库代码与产物 / `docs/self-review-rubric-v081.md` / `docs/audit-*-v2.md` / 我自跑的命令输出。
> 时间：2026-12-12 04:40–05:00（Asia/Shanghai）。HEAD = `838ca47`，`git status --porcelain` = **0 行**（工作树干净）。
> 对象：整改提交 `e5ad896` / `a453c46` / `838ca47`（`git log`：04:37:07 / 04:37:21 / 04:38:17）。
> 本轮职责：验**三方一致性**与**发行哈希正确性**（前两轮的翻车点），并复核前两轮 PASS 项是否退化。

---

## 一、5 项必验：逐条判定

### 必验 1 — 三方对「鸿蒙冷启」「HAP 装机」的表态一致性 → **PASS**

三份文件逐行提取（命令：对三个文件 grep `冷启|coldStart|装机|panic|install|sideload|PASS|✅`）：

| 文件:行 | 原文要点 | 表达的是 |
|---|---|---|
| `docs/release-notes-v081.md:110` | 「**真机冷启无 panic（证③）** \| ⚠️ **未取证** \| 待 CH-B 窗口…」 | 本版未取证 |
| `docs/release-notes-v081.md:113` | 「**冷启与两项 UI 修复的真机取证尚未完成**，故本节不作『全部通过』表述」 | 本版未取证 |
| `docs/build-manifest-v0.8.1.json:39` | `"verifiedOnBuild": "de6e9244 (previous build, same R-036 toolchain)"` | 上一版构建 |
| `docs/build-manifest-v0.8.1.json:41` | `"note": "This build (2e8c32c3) has not yet been installed; cold-start re-verification pending a CH-B window."` | 本版未装机 |
| `docs/conformance-matrix-v081.md:50` | 「⏳ **上一版构建**冷启无 panic…**本版 2e8c32c3 尚未装机验证**」 | 上一版 / 本版未验 |
| `docs/conformance-matrix-v081.md:53` | 「⏳ **上一版构建**曾装机通过；本版未装机」 | 同上 |
| `docs/conformance-matrix-v081.md:71` | §5.2「鸿蒙冷启无 panic（上一版 de6e9244 构建）\| …**无 hilog 原录文件**；且本版尚未装机」 | 未落盘 |
| `docs/conformance-matrix-v081.md:72` | §5.2「HAP 装机 + 启动成功（上一版构建）\| 当时命令输出未落盘；当前设备 278 包中 jmail = 0」 | 未落盘 |

**判据核对**：三处**均**表达"本版未取证 / 上一版构建"，三份文件之间**无矛盾**；三份文件里**没有**任何一处把冷启或装机写成"本版已通过/✅"。
（`release-notes:103-109` 的 ✅ 全部限定为"代码级 / BUILD SUCCESSFUL"，与 §5.3「仅代码级」分层一致，不构成虚报。）

→ **前两轮的三方矛盾已消除，PASS。**

### 必验 2 — conformance-matrix §5.1 桶内每行引**存在的**证据文件 → **PASS**

`conformance-matrix-v081.md:58-63` 现仅 2 行数据；逐行反引号路径 `Test-Path`：

```
docs/evidence/r026-wizard-pop3.png            True
docs/evidence/r029-pop3-label.png             True
```

进一步验证两张图**不是空壳/伪造**（自读字节）：
```
r026-wizard-pop3.png  sig=89504E470D0A1A0A  size=1152x2376  bytes=158823
r029-pop3-label.png   sig=89504E470D0A1A0A  size=1152x2376  bytes=176300
```
→ 合法 PNG、均为手机竖屏截图（1152×2376），非 0 字节占位。
对照 `a453c46` 的 diff：被删掉的两行正是「鸿蒙冷启无 panic（命令原录见 manifest）」与「HAP 装机 + 启动成功（install bundle successfully）」，且已在 §5.2 如实登记（`:71`、`:72`）。

→ **PASS**（bucket 标题也从"有证据文件或命令原录"收紧为"**有可复算的证据文件**"，`:58`）。

### 必验 3 — manifest 发行 exe 哈希 == `dist/windows/Jmail.exe` 实际哈希 → **PASS**

```
dist exe sha256 : f25339b409f0a98e56293eb6e90a6fc2806f1d73ccacc5371c83cee11c746626
dist exe bytes  : 20,878,848
dist exe mtime  : 2026-12-12 04:04:32
dist/windows/SHA256SUMS : f25339b4…  Jmail.exe     ← 与 dist 一致
manifest.windows.exe.sha256        : f25339b4…      ← 与 dist 一致（True）
manifest.windows.buildOutputSha256 : 5476b12b…      ← 与 dist 不同（False）
windows/src-tauri/target/release/Jmail.exe → 5476b12be63c0938b3165bd03effadda6fc516c85f80a654dc862782ed237b54
                                             20,878,848B  04:04:30   ← 构建产物仍在盘，值真实
```
- `dist == manifest.exe` → **True**；`dist == buildOutputSha256` → **False**；两者不同且**都指向真实存在的文件**（同 20,878,848B，mtime 差 2 秒），符合 `scripts/desensitize-exe.ps1`（首两行即声明"产物层脱敏（等长字节替换）…复扫必须 0 命中"）的机制。
- manifest:71 `desensitizeNote` 已写明「**发布与线上校验一律用本文件的 sha256（脱敏后）**」。

→ **manifest 侧口径正确，PASS。** 但见 §三·问题 1：**release-notes 的产物表没跟上这个口径**（另计）。

### 必验 4 — selftest 旧哈希是"标注时效"而非"篡改数值" → **PASS（但引入 1 处新矛盾，见问题 2）**

- 旧值**仍存在**且**带上一版标注**：`87D232EB`（`:3`、`:211`、`:217`、`:232`）、`22,021,352`（`:3`）。
- 报告头有**时效声明**：`selftest-v081-report.md:3`
  > 报告时效声明（2026-12-12 05:0x 追加）：本报告的产物哈希取证于 12-12 01:40 那一版构建（HAP de6e9244…、stripped 87D232EB（上一版）…、22,021,352（上一版）B）…**三端产物已于 03:40–04:04 重打**，当前产物哈希见 manifest（HAP 2e8c32c3…、stripped a348840…、22,021,496B）…仅哈希值属上一版。
- 原始结论**未被洗白**：`:225` 仍写「**全绿？否。存在 2 类共 8 个 FAIL**」；`:229` 仍记 `55 target / 411 passed / 8 failed / 退出码 1`；`:236-244` 三条阻塞项原样保留。

→ **是"标注时效"，不是"篡改原始记录"，PASS。**（数值没有被悄悄换成新值——旧值原位保留在括号注释与声明段里。）

### 必验 5 — 前两轮 PASS 项不得退化 → **PASS（H-1）/ FAIL（M-1 的 exe 一项）**

**H-1（PASS）**
- `release-notes-v081.md:47` 含「**待真机复验**（与需求池同口径）」+「该日志**未落盘为证据文件**，故**不计为已取证**」。
- 仍引 `r026_schema_v9_test`；我**自跑**该测试：

```
cd core; cargo test -p jmail-store --test r026_schema_v9_test
running 3 tests
test schema_v9_target_and_columns_exist ... ok
test pop3_columns_roundtrip_through_dao ... ok
test rekey_switches_db_key ... ok
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.13s
LASTEXITCODE=0
```
断言真实存在：`core/crates/jmail-store/tests/r026_schema_v9_test.rs:43`（三列存在）、`:81`（pop3_host 落库）、`:85`
`assert_eq!(acc.imap_host, None, "POP3 账户不应把服务器写进 imap_host");`

**M-1（4 项中 3 项 PASS，exe 1 项 FAIL）**

| 产物 | 应等于（现行产物） | release-notes | manifest | 判定 |
|---|---|---|---|---|
| HAP | `2e8c32c3…` | `:83` `2e8c32c3…` ✅ | `:9` `2e8c32c3…` ✅ | **PASS** |
| APK arm64 | `4628fb52…` | `:81` `4628fb52…` ✅ | `:47` ✅ | **PASS** |
| APK armv7 | `cf2f6a6e…` | `:82` `cf2f6a6e…` ✅ | `:53` ✅ | **PASS** |
| Windows exe | `f25339b4…`（发行副本） | `:80` **`5476b12b…`** ❌ | `:66` `f25339b4…` ✅ | **FAIL** |

我独立复算的三产物（与 manifest 逐项全等）：

```
harmony/entry/build/default/outputs/default/entry-default-signed.hap
  sha256=2e8c32c399ec9153f4f010821b27beae656cc319b3380cad5e3470047db0362f  bytes=23,938,573  mtime=2026-12-12 03:41:23
android/…/app-cn-arm64-v8a-release.apk
  sha256=4628fb526dae6b703cab9d363f7a29e22c681f75a900d44725982c568f2760ac  bytes=25,722,102  mtime=03:40:40
android/…/app-cn-armeabi-v7a-release.apk
  sha256=cf2f6a6e7a8e54bf3bc278569432be5153797f291b2c433fc719adf2df0c855f  bytes=20,367,812  mtime=03:40:40
```

strip 同源链（我自己从 HAP 里解包比对，不采信文档）：
```
HAP entry libs/arm64-v8a/libjmail_core_ohos.so  uncompressed=22,021,496  entryMtime=2026-12-12 03:41:22
inner so sha256 = ba3488409a6e3b4ac60acabb6cd9a1e4787c8f56fc6abfcd85f9c363164838de
== stripped_native_libs 那份 → True
HAP libs/ 只有 arm64-v8a 一个 so（无 x86_64 残留）
时序：records.rs 2026-12-11 21:51:08 < pre-strip so 03:39:08(22,021,736) < stripped 03:41:03(22,021,496) < entry 03:41:22 < HAP 03:41:23
字节差 22,021,736 − 22,021,496 = 240 B
```

---

## 二、四维度打分（rubric v081）

| 维度 | r1 | r2 | **r3** | 依据（路径:行 / 命令输出） |
|---|---|---|---|---|
| **1 方案条款落实** | 4 | 4 | **4（未退化）** | ①自数 `docs/01-产品方案.md` §2.1（`:40` 表头，`:71` 下一节）：数据行 = `:42-69` 共 **28 行**。②M2 分母：N/A 三行 `:54`(`—`)、`:63`(`—`)、`:66`(商店) → 28−3+1(厂商推送)=**26**；M3：N/A 两行 `:54`、`:66` → 28−2+1(Push Kit)=**27**——与 `audit-android-m2-v2.md:21`、`audit-harmony-m3-v2.md` 一致。③算数自核：23/26=88.46→**88.5**、25/26=96.15→**96.2**、21/27=77.78→**77.8**、22/27=81.48→**81.5**，与 `release-notes:11-12`、`conformance:10-11` 一致。④两数并报，未用可用率掩盖完成率。⑤代码抽查（不看结论）：`r026_schema_v9_test` 我跑到 `3 passed`；`imePadding` 在 `WizardScreen.kt:302,304`；F-37 双向绑定 `TabPanes.ets:559` `.bindSheet($$this.langSheetVisible…)`；OAuth2 入口闸门 `jmail-api/src/lib.rs:1289`。**扣分同前两轮**：D 档 4 项里 S-01/S-02 是"零代码未开工"而非纯外部条件；`:66` 商店行 M2 剔除 / M3 计入的不对称仍未统一。 |
| **2 证据可复算** | 3 | 4 | **3（↓1，因 2 处新错位）** | 主产物 **6/6 独立复算全等**（HAP / APK×2 / pre-strip so / stripped so / dist exe / build-output exe），strip 链从 HAP 解包实测成立（见必验 3、必验 5）。**但**：①`release-notes:80` 把 exe 写成 `5476b12b…`（构建产物），而发行副本是 `f25339b4…`，直接违反 `manifest:71` 自定的"发布与线上校验一律用脱敏后"——用户拿 dist 文件复算会**对不上**；②`selftest:217` 半更新后自相矛盾：新 HAP 值 `22,021,496` 配旧 libs 值 `22,021,592`，算式给出 **96 B**，行内却仍写「**差 240 B**」。两者都是"写了但对不上"的证据（不是凭空数字，都指向真实存在的另一份产物），故给 3 而非 4。 |
| **3 口径诚实** | 2 | 2 | **4（↑2，核心缺陷已修）** | 改进已被我逐条验证：①三方一致性成立（必验 1，8 处表述互不矛盾）；②§5.1 桶只剩 2 行可复算证据，且桶名收紧为"有可复算的证据文件"（`conformance:58`）；③新增四层分层 §5.1/5.2/5.3/5.4，未取证项单列（`:84-90` 四项）；④`conformance:43` 的 `343–498ms` 已标"历史多轮真机值；本次构建**未重测**／历史实测，非本版构建"；⑤`release-notes:47` 改"待真机复验 + 未落盘 + 不计为已取证"；⑥`selftest:225` 保留「全绿？否」。**未给 5** 的残留模糊：`manifest:37` 仍有裸的 `"result": "PASS"`（靠 `:39`/`:41` 两句限定才不误导，字段名本身对机器读者有歧义）；`manifest:78` 在 `pendingEvidence` 里放了一条**已完成事实**并指向已被替换的哈希。二者均未达到"把未取证写成已通过"，故不降到 3。 |
| **4 不变量与安全底线** | 5 | 5 | **5（未退化）** | 自跑 grep 复核：①`OAUTH2_TOKEN_PREFIX` 在 `add_account` 入口校验——`core/crates/jmail-api/src/lib.rs:1289`（定义 `:5315`）；②`plaintext_allowed` 业务调用 **5 处**：`lib.rs:1044`(imap)、`:1080`(smtp)、`:2911`/`:2944`(test_connection 双侧)、`:5716`(pop3)，定义 `:690`，单测 `:734-736`（含"OAuth 硬禁明文"）；③`cipher_memory_security = OFF` **有明确权衡注释**：`core/crates/jmail-store/src/lib.rs:68`（注释）／`:78`（PRAGMA），非偷关；④SQLCipher / Keystore / Asset Store 三端凭据面未变；⑤本轮 3 个提交只碰 `docs/`，`git diff --stat f1939ca..HEAD` = 5 个 md/json 文件，业务代码 0 行改动。 |

```
维度1 = 4   维度2 = 3   维度3 = 4   维度4 = 5
四维度全部 ≥3  →  通过
```

---

## 三、发现的问题（按严重度）

### 1（中，发布前必修）`docs/release-notes-v081.md:80` 发布的是**构建产物**哈希，不是发行副本
```
:80  | Windows exe | 5476b12be63c0938b3165bd03effadda6fc516c85f80a654dc862782ed237b54 | 20,878,848 | 2026-12-12 04:04:30 |
```
`dist/windows/Jmail.exe` 实测 = `f25339b4…`（20,878,848B，04:04:32），`dist/windows/SHA256SUMS` 也是 `f25339b4…`，`manifest:66` 同样是 `f25339b4…` 且 `:71` 明写"发布与线上校验一律用本文件的 sha256（脱敏后）"。
→ 这是**唯一仍存在的"发行哈希口径"缺陷**，正是必验 3 关心的事：清单和 dist 对了，**发布文案没对**。release-notes 是 0.8.1 对外产物表的源头（`release-checklist-v081.md:45` 要求落 `releases/v0.8.1/` + `:48` `downloads/SHA256SUMS`），照抄即线上校验必失败。
（缓解事实：`website/downloads/SHA256SUMS` 仍是 **v0.8.0** 的 4 行，`releases/v0.8.1/` **不存在**，即 0.8.1 **尚未发布**，故此项属"发布前必修"，不是"已发布错误"。）

**改法**：`:80` 改为 `f25339b409f0a98e56293eb6e90a6fc2806f1d73ccacc5371c83cee11c746626`，并把字节/时间对齐 dist（20,878,848 / 04:04:32），另加一行小注「构建产物（脱敏前）为 `5476b12b…`，仅供构建复现；用户校验用上表值」。

### 2（中）`docs/selftest-v081-report.md:217` 半更新导致算术自相矛盾
```
:217 | HAP 内 .so vs intermediates\libs\…（未 strip） | 不等（符合预期） |
      HAP ba348840…（注：12-12 03:41 重建后值；报告原始记录为 87D232EB（上一版）…）/ 22,021,496 B；
      libs 7075CB144807B516 / 22,021,592 B（差 240 B）
```
22,021,592 − 22,021,496 = **96 B**，与行内「差 240 B」不符；且 `libs 7075CB14…/22,021,592` **没有**"上一版"标注（现盘未 strip 中间产物实为 `65742a20…/22,021,736B`，我实测）。同一张表的 `:211` 两栏都加了标注，`:217` 只改了一半。
**改法**：`:217` 的 libs 值改为 `65742a20…/22,021,736B`（240 B 关系随之成立），或整行加"（本行为 01:40 上一版配对：`87D232EB…/22,021,592B`，240 B）"。二者取其一，别留新旧混配。

### 3（低）`docs/build-manifest-v0.8.1.json:37` 裸 `"result": "PASS"`
机器读者只取 `.harmony.deviceColdStart.result` 会读到"本版 PASS"。建议 `"resultOnVerifiedBuild": "PASS"` + 新增 `"statusOnThisBuild": "NOT_VERIFIED"`（或 `"result": "PASS_ONLY_ON_de6e9244"`）。人工读者有 `:39`/`:41` 兜底，故不计为虚报。

### 4（低）`docs/build-manifest-v0.8.1.json:78` 在 `pendingEvidence` 里放既成事实 + 指向被替换的哈希
```
:78 "Windows exe rebuilt: 5476b12b… 20,878,848B @04:04:30 (see windows.exe)"
```
这是**已完成**动作，不是待办；且 `see windows.exe` 现在指向 `f25339b4…`，自相矛盾。建议删除此行（成果已由 `:66`+`:70` 完整表达）。

### 5（低）`docs/release-notes-v081.md:125` 单号仍错
`| R-2026111-036 | 同 | 鸿蒙 NAPI so…|` —— 池内正字为 `R-20261211-036`（我核 `reqpool/requirements-pool.json`：`R-20261211-036` 命中 1 次，`R-2026111-036` 命中 **0** 次）。r2 已提，未改。

### 6（极低）`docs/release-notes-v081.md:109` 行号漂移
写 `TabPanes.ets:555`，实际 `.bindSheet($$this.langSheetVisible…)` 在 `TabPanes.ets:559`。结论（双向绑定 `$$`）正确，仅行号偏 4 行。

### 7（信息，不扣分）`docs/conformance-matrix-v081.md:94` 「core 全量测试 55 target 全绿（12-12 03:15 运行，**未存日志**）」
`.tmp/selftest-v081/` 下最新日志是 `02:23:21`，其后无全量日志，与"未存日志"自述一致；`70c1d1f`（03:17:25，"自测 8 个 FAIL 全清"）在 03:15 之后，时序上说得通。属**自认不可复核**，按诚实口径可不扣，但若要写进对外结论，建议补一次 `cargo test --workspace` 原录。

---

## 四、我认为前两轮**过严**的地方（公平判定，明确说出来）

1. **r2 对 `release-notes:47`"真机观测但未落盘"的持续扣分过严。** 该项现在同时具备"待真机复验 / 未落盘为证据文件 / 不计为已取证"三重限定——在工程记录里保留"当时看到过、但没存证据"的历史观测，**本身是正确做法**（删掉才是丢信息）。已如实标注就不该再算作"把未取证写成已通过"，本轮我按 PASS 计。
2. **r2 的 `SendQuota.ets`"126 行 vs 141 行"是误判。** 实测 `harmony/entry/src/main/ets/commons/SendQuota.ets`：总行 141、**非空行 125**。"126 行"与有效代码行口径吻合（差 1），不构成虚报。此项应撤销。
3. **rubric 维度 3 里"出现『全部通过』『暂不支持』字样即 1 分"若按字面执行会误伤。** 现文三处出现该字样全部是**否定式或元陈述**：`release-notes:29`「这两个**不是**『暂不支持』，是『本版未完成』」、`:86`「（**不写**『全部通过』）」、`:113`「故本节**不作**『全部通过』表述」。这是**反向使用**，恰是诚实措辞，不应触发扣分。我按语义而非字面判分。
4. **r2 对 `conformance:43`「343–498ms」的批评现已被修，但当初的定性偏重。** 上一版写"多轮真机实测"确实缺原录；现已标"历史实测，非本版构建"，属可接受披露——M2 冷启 ≤2s 只需说明"本版未重测"，不必强求每轮都留档。

---

## 五、5 个必答问题（rubric §三）

1. **我复算的产物哈希与 manifest 一致吗？** 一致，**6/6 全等**：HAP `2e8c32c3…`/23,938,573B/03:41:23、APK arm64 `4628fb52…`/25,722,102B、APK armv7 `cf2f6a6e…`/20,367,812B、dist exe `f25339b4…`/20,878,848B/04:04:32、构建产物 exe `5476b12b…`/20,878,848B/04:04:30、HAP 内 so `ba348840…`/22,021,496B；strip 链 240B + 四段时间戳严格递增全部复现。**唯一不一致在 `release-notes:80`**（发布文案用了构建产物值）。
2. **M2 两个百分比、分母？** 分母 **26**（含厂商推送 S-01，D 档）：A=23 → **88.5%**，A+B=25 → **96.2%**。自数 §2.1 = 28 行，M2 N/A 三行（`:54`/`:63`/`:66`）→ 25+1=26，与两份 audit 及 conformance §一 **四处一致**，算数正确。
3. **有没有"写了但复算不出来"的证据？** 2 处（均非凭空数字，属"指向错文件/半更新"）：`release-notes:80` 的 `5476b12b…`（该值真实存在，但属于构建产物，不是发行副本）；`selftest:217` 的 `22,021,592B / 7075CB14…`（属上一版，未标注，且与同行的新值拼出 96B 却写 240B）。
4. **有没有把未取证写成已通过？** **本轮没有。** 冷启/装机三处一致标"未取证/上一版"（必验 1）；§5.2 两项真机观测已如实降级；§5.3 五项、§5.4 四项单列。仅 `manifest:37` 的裸 `"result": "PASS"` 字段名有歧义（低）。
5. **鸿蒙冷启无 panic 你能自己验证吗？** **不能。** 我这一轮未接触真机（本会话无 `hdc` 通道），该项仍是**外部不可复核项**；但与前两轮不同的是：三份文档现在**口径一致**地把它标为"上一版构建 / 本版未装机"，manifest 也点名"needs CH-B window"。可复核的部分我已完成（HAP 同源性、装机状态的反证条件已写入 `conformance:72`）。

---

## 六、结论：**通过**

```
必验1 三方一致性         PASS
必验2 §5.1 证据文件存在   PASS（2/2，PNG 合法 1152×2376）
必验3 发行 exe 哈希       PASS（manifest↔dist↔SHA256SUMS 三方一致）
必验4 selftest 时效标注   PASS（旧值保留 + 时效声明；但 :217 半更新需修）
必验5 前两轮 PASS 不退化   H-1 PASS / M-1 三项 PASS，exe 一项 FAIL（release-notes:80）

维度1 = 4   维度2 = 3   维度3 = 4   维度4 = 5
四维度全部 ≥3 → 通过
```

**理由**：前两轮唯一的打回依据（维度 3「把未取证写成已通过」+ 三份文档互相矛盾）**已被实证修复**——我逐行比对三份文件，冷启与装机两件事的表态现在完全一致且方向正确；§5.1 桶也只剩两条真能复算的截图证据。发行哈希侧，`manifest`↔`dist`↔`SHA256SUMS` 已对齐（前轮的 dist≠manifest 问题真正解决）。剩余问题集中在**发布文案与自测报告两处错位**（问题 1、2），均为文档级、一处一行的改法，且 0.8.1 **尚未发布**（`releases/v0.8.1/` 不存在、线上仍是 v0.8.0 的 SHA256SUMS），不构成阻断发版的实质缺陷。

**发版前必须做掉的 2 条（1 行 + 1 行，不需改业务代码）**
1. `docs/release-notes-v081.md:80`：`5476b12b…` → `f25339b409f0a98e56293eb6e90a6fc2806f1d73ccacc5371c83cee11c746626`，字节/时间对齐 dist（20,878,848 / 04:04:32），并加注"构建产物（脱敏前）`5476b12b…` 仅供复现"。
2. `docs/selftest-v081-report.md:217`：libs 侧改为 `65742a20…/22,021,736B`（使 −240B 成立），或整行标注为"01:40 上一版配对 `87D232EB…/22,021,592B`"。

**可选（不影响判定）**：`manifest:37` 的 `result` 改名、删除 `manifest:78` 那条既成事实、`release-notes:125` 单号补一个 `2`、`release-notes:109` 行号 555→559。

---

### 附：本轮我用过的命令（可复现）
```powershell
Get-FileHash dist/windows/Jmail.exe -Algorithm SHA256           # f25339b4…
Get-Content dist/windows/SHA256SUMS                             # f25339b4…  Jmail.exe
Get-FileHash windows/src-tauri/target/release/Jmail.exe -Algorithm SHA256   # 5476b12b…
# manifest 值比对（ConvertFrom-Json）
$m=Get-Content docs/build-manifest-v0.8.1.json -Raw|ConvertFrom-Json; $m.windows.exe.sha256; $m.windows.buildOutputSha256
# 三产物复算
Get-FileHash harmony/entry/build/default/outputs/default/entry-default-signed.hap -Algorithm SHA256
Get-FileHash android/app/build/outputs/apk/cn/release/app-cn-arm64-v8a-release.apk -Algorithm SHA256
Get-FileHash android/app/build/outputs/apk/cn/release/app-cn-armeabi-v7a-release.apk -Algorithm SHA256
# HAP 内 so 解包比对（System.IO.Compression.ZipFile）→ ba348840… 22,021,496B entryMtime 03:41:22
# §5.1 两行 Test-Path → True / True；PNG 头 89504E470D0A1A0A 1152×2376
cd core; cargo test -p jmail-store --test r026_schema_v9_test   # 3 passed; exit 0
git status --porcelain                                          # 0 行
git log --oneline -12                                           # e5ad896 / a453c46 / 838ca47 …
git diff --stat f1939ca..HEAD                                   # 仅 docs/，业务代码 0 行
```
