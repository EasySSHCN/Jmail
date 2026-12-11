# Jmail v0.8.1 独立复审报告（第二轮 · self-review-v081-r2）

> 复审方：独立子代理 `selfreview-v081-r2`。**未** read `coord/inbox/Jmail.md`、任何对话记录。
> 只把 `docs/self-review-v081.md`（上一轮报告）当"原问题清单"对照用，不作结论来源。
> 依据：`docs/01-产品方案.md` / 仓库代码与产物 / `docs/self-review-rubric-v081.md` / `docs/audit-*-v2.md` / 真机命令输出。
> 时间：2026-12-12 04:25–04:40（Asia/Shanghai）。复审起点 HEAD = `1c879cb`，期间新增 `f1939ca`（未 checkout、未改业务代码、未提交 git；`git status --porcelain` = 0 行）。
> 对象：整改提交 `1c879cb`（+ 同一轮整改收尾的 `f1939ca`）。

---

## 一、逐条整改判定

| 编号 | 判定 | 我的核验方式与结果 |
|---|---|---|
| **H-1** | **PASS（措辞面）/ 留 1 条残留** | `docs/release-notes-v081.md:47` 现文含"但**该日志未落盘为证据文件**（如实标注，**不计为已取证**）"，并前置"**代码级**：`r026_schema_v9_test` 断言…"——要求的两处措辞均落地。我**自跑** `cargo test -p jmail-store --test r026_schema_v9_test`（后台作业 pwsh-498cb1b6d8c1495b）→ `test result: ok. 3 passed; 0 failed`，且该测试确有一行断言 `acc.imap_host == None`（`core/crates/jmail-store/tests/r026_schema_v9_test.rs:85`，"POP3 账户不应把服务器写进 imap_host"）——所引代码级证据**真实且可复现**。`docs/evidence/r029-pop3-label.png` **真实存在**（176,300B，1152×2376）：我直接看图，POP3 页签选中、字段标签为「**POP3 服务器**」/「**POP3 服务器 · Port** 995」，与 §4.1 描述一致；同轮还入库了 `docs/evidence/r026-wizard-pop3.png`（158,823B，19:59 拍），画面为**修复前**同一 POP3 页显示「IMAP 服务器」错误标签——构成真实的前后对照，R-029 的真机证据成立。**残留**：`:47` 仍正向断言"**真机观测**于 2026-12-11 21:26–21:36（CH-A）窗打出 `addAccount … imapHost=null …`"，而需求池同一张单仍是"**待真机复验**"（`reqpool/requirements-pool.json:4832,4839`，`statusHistory.note`="已修并编译通过，待真机复验日志 imapHost=null"），且该日志串全仓仍**无任何日志文件**（`Select-String` 全工作树命中仅 docs/reqpool 文本，无 .log）。 |
| **M-1** | **PASS** | 复算 `docs/build-manifest-v0.8.1.json:8-24,46-68` 三端 + strip 链，**逐项全等**（命令见 §三·维度2）。`release-notes-v081.md:80-83`（§六）四行已填全真值，`:90-95`（§7.1）三个哈希已换为现值：HAP `2e8c32c3…`/23,938,573B/03:41:23、签名前 so `65742a20…`/22,021,736B/03:39:08、HAP 内 so `ba348840…`/22,021,496B/03:41:03——**全部可由现盘产物复算**，旧值 `de6e9244/7075cb14/87d232eb/43,714,925` 在 release-notes 与 manifest 中已**零残留**（`git grep` 命中仅剩 `self-review-v081.md` 自身引用与 `selftest-v081-report.md`，见下"表面改"一节的 M-1b）。 |
| **M-2** | **PASS（内容）/ 保留措辞瑕疵** | `git log --format='%h %cd' --date=format:'%H:%M:%S'`：`8006e56 04:04:47`、`1c879cb 04:25:01`、`f1939ca 04:25:47`。`commands.rs` mtime = **03:51:23** < exe mtime **04:04:30** < 提交 **04:04:47**，时序自洽。内容侧独立验证：`git show 8006e56:windows/src-tauri/src/commands.rs` **含** `pop3_host`（对比 `git show 70c1d1f:…` **不含**，与上轮结论一致），且 `git diff --stat 8006e56 HEAD -- windows/src-tauri/src/commands.rs` = **空**（exe 源与 `8006e56` 树逐字一致）。`manifest:3` 已改 `"commit": "8006e56"`。**瑕疵**：`manifest:5` 仍写 `"all built from this commit"`——但 HAP 03:41:23 / 双 APK 03:40:40 / exe 04:04:30 均**早于**该 commit 的 04:04:47，严格讲应为"由成为该 commit 的工作树构建"。不影响可复算性。 |
| **M-3** | **PASS** | `manifest:72-77` `pendingEvidence` 4 行，**无 "in progress"** 类过时表述：三条是待窗口的真实未完成项（F-37/F-38 代码级、Android 无障碍待 CH-A、本版冷启待 CH-B），第四条 "Windows exe rebuilt: 5476b12b… 20,878,848B @04:04:30 (see windows.exe)" 为**既成事实陈述**，且与 `windows.exe` 段哈希一致。 |
| **M-4** | **PASS（有 1 处错号）** | 池文件去 BOM 后 `ConvertFrom-Json` **OK**（`[System.IO.File]::ReadAllText` 首字符非 U+FEFF，实际无 BOM）。`R-20261212-001` / `R-20261212-002` / `R-20261211-031` / `-032` / `-033` / `-036` **各命中 1 次**，均在池。§8 映射表存在（`release-notes-v081.md:116-127`），120-124 行与池一致。**错号**：`:125` 写作 `R-2026111-036`（漏一个 `2`），该串在池中命中 **0**；池内正字为 `R-20261211-036`。 |
| **L-4** | **PASS** | `android/…/WizardScreen.kt` 全文 `login_with_oauth` 命中 **0** 处"已接"陈述；现有表述为 `:109`「门面尚未接线 `login_with_oauth`…」、`:110`「门面已接 `sync_plan(provider)` 分流；**`login_with_oauth` 仍未接**」——**与事实方向一致**（上轮已独立确认 core 中 `pub async fn .*oauth` = 0 命中），不存在"门面已接 login_with_oauth"的错误陈述。`1c879cb` 实际改动的是另一处陈旧注释（原"POP3 收窄不迁移…需 schema v8 迁移"），已改为"历史沿革：v0.8.0 曾因缺 pop3_* 列而收窄隐藏该档（R-025），v0.8.1 起已放开（R-20261211-026）"——也是真修复。**但提交说明把这次改动错标成 "L-4 … 称门面已接 login_with_oauth"**，与 diff 实际内容不符（见"表面改"一节 L-4b）。 |

**小结：6 条整改项中 5 条 PASS、1 条（M-4）PASS 但含错号；H-1 措辞面达标。**

---

## 二、"表面改了、实质没改"——必须指出的 4 处

### M-1b（中）旧哈希从 release-notes 搬走了，但**自测报告仍在引用**
`docs/selftest-v081-report.md:209` / `:215` / `:230` 仍以 `87D232EB6CE8199D`（22,021,352B）与 `7075CB144807B516`（22,021,592B）作为"产物一致性 ✅"的结论依据。这两个哈希**在现盘上不存在**：当前 HAP 内 so 与 `stripped_native_libs` 均为 `ba348840…`/22,021,496B，未 strip 中间产物为 `65742a20…`/22,021,736B（−240B 关系仍成立，但**绝对值整体位移了 240B**）。即同一套"strip 同源"证据在仓库里存在**两套互斥数字**，读者无法判定哪套是本版。整改只换了 release-notes/manifest 两处，第三处没动。

### M-1c（中）发行落位副本 `dist\windows\Jmail.exe` 与 manifest 哈希**不一致**
```
windows\src-tauri\target\release\Jmail.exe  5476b12be63c0938b3165bd03effadda6fc516c85f80a654dc862782ed237b54  20,878,848B  04:04:30
dist\windows\Jmail.exe                      f25339b409f0a98e56293eb6e90a6fc2806f1d73ccacc5371c83cee11c746626  20,878,848B  04:04:32
```
两者**字节数相同、版本资源同为 0.8.1**，但哈希不同；首个差异字节在偏移 **14,663,320**，其后 14,663,856 附近成簇出现（`[System.IO.File]::ReadAllBytes` 逐字节比对）。而 `scripts/build-windows.ps1:118` 是 `Copy-Item $exe -Destination $outExe -Force`（纯复制应逐字节相同，且 Copy-Item 会保留源 LastWriteTime），`:19` 亦声明"产物：dist\windows\Jmail.exe"。→ **dist 里那份不是从该 exe 复制来的**。若按 `release-checklist-v081.md:57-58`（§4.2 官网 `downloads/SHA256SUMS`）从 dist 落位，线上哈希将与 manifest 对不上。

### M-3b（中→按新口径重判为"高"，见下节"口径"）`conformance-matrix-v081.md` 把"未取证"重新写回"有证据"
这是本轮整改**新引入**的同类缺陷，且由整改收尾提交 `f1939ca`（04:25:47，`1c879cb` 之后 46 秒）带来：

| 位置 | 原文 | 反证 |
|---|---|---|
| `docs/conformance-matrix-v081.md:58` | 标题「### 5.1 真机取证（**有证据文件或命令原录**）」 | 该分桶定义即"已取证" |
| `:64` | 「鸿蒙冷启无 panic \| `hilog -x \| grep -iE 'panic\|undefined symbol\|checksum'` = 0 命中（**命令原录见 manifest**）」 | `manifest:39` = `"verifiedOnBuild": "de6e9244 (**previous build**…)"`；`:40` 只有一行 `judgement` 结论串，**没有命令原录**；`:41` = `"This build (2e8c32c3) **has not yet been installed**; cold-start re-verification pending a CH-B window."` |
| `:65` | 「HAP 装机 + 启动成功 \| `install bundle successfully` / `start ability successfully`」 | 我真机实测：`bm dump -a` 共 **291 行 / 278 个包**，`(?i)jmail` = **False**（零命中）；`bm dump -n com.jmail.app` → `error: failed to get information…`。设备 = `192.168.200.218:35457`（= `manifest:38` 的 CH-B）。**该机当前未安装本应用**，`install bundle successfully` 无出处。 |
| `:50` | 「M3 冷启动 ≤2s \| ✅ 冷启无 panic（hilog 0 命中）… \| CH-B 实测」 | 同上；且同格自认"启动耗时未单独计时"，≤2s 实际未测 |
| `:53` | 「API 12 基线下 HAP sideload \| ✅ \| HAP 装机 + 冷启通过」 | 同上 |

→ 这正是评分表维度 3 的第 1 档定义"**把未取证写成已通过**"。而 `release-notes-v081.md:110-113`（§7.2）与 `manifest:41` 都**正确标注为 ⚠️未取证**，于是同一仓库里出现**三份文档互相矛盾**：release-notes/manifest 说未取证，conformance-matrix 说已取证。

### L-4b（低）提交说明与 diff 不符
`1c879cb` 提交信息称"L-4：WizardScreen 陈旧注释（称'门面已接 login_with_oauth'）已改为如实描述"，但该提交对 `WizardScreen.kt` 的**唯一 hunk** 改的是"POP3 收窄不迁移/需 schema v8 迁移"那段（上轮的 L-3 项），不是 `login_with_oauth` 措辞。整改清单与变更内容对不上——不是虚报修复结果，但仍是"说的和做的不一致"。

---

## 三、四维度重新打分（含"上轮 4/3/5 是否退化"的复核）

| 维度 | 上轮 | 本轮 | 依据（路径:行 / 命令输出） |
|---|---|---|---|
| **1 方案条款落实** | 4 | **4（未退化）** | ①自数 `docs/01-产品方案.md:63-90` = **28 行**；`:75` `—`/`—`、`:84` `—`/`—`、`:87` 商店 → M2 分母 28−3+1(厂商推送)=**26**、M3 分母 28−2+1(Push Kit)=**27**，与 `audit-android-m2-v2.md:21`（"28 行 − 3 行 N/A … = 25，+ 厂商推送 1 行 = 26"）、`audit-harmony-m3-v2.md:23`（"26 + Push Kit 1 = 27"）一致。②档位合计独立核对：`audit-android-m2-v2.md` A=**23**/B=**2**/C=**0**/D=**1** → 26；`audit-harmony-m3-v2.md:63-68` A=**21**/B=**1**/C=**2**/D=**3** → 27；与 `conformance-matrix-v081.md:16-17` 一致。③四个百分比算数正确：23/26=88.46→88.5、25/26=96.15→96.2、21/27=77.78→77.8、22/27=81.48→81.5。④仍未把 C/D 计入完成率、未用可用率掩盖完成率（两数并报，`release-notes:11-12`）。⑤本轮整改只碰 docs + 1 行代码注释，抽查项无退化：`r026_schema_v9_test` 我自跑 3 passed；`WizardScreen.kt:228-243` 同步/重试链路在码。**维持 4**（扣分理由同上一轮：`docs/01:87` 商店行 M2 剔/M3 含的不对称未统一；D 档 4 项中 S-01/S-02 为零代码未开工而非纯外部条件）。 |
| **2 证据可复算** | 3 | **4（↑，未退化）** | 全部哈希/时间戳独立复算，**全等**：<br>`HAP 2e8c32c399ec9153f4f010821b27beae656cc319b3380cad5e3470047db0362f 23,938,573B 2026-12-12 03:41:23`<br>`APK arm64 4628fb526dae6b703cab9d363f7a29e22c681f75a900d44725982c568f2760ac 25,722,102B 03:40:40`<br>`APK armv7 cf2f6a6e7a8e54bf3bc278569432be5153797f291b2c433fc719adf2df0c855f 20,367,812B 03:40:40`<br>`exe 5476b12be63c0938b3165bd03effadda6fc516c85f80a654dc862782ed237b54 20,878,848B 04:04:30`<br>strip 同源链**完整复现**：`PRESTRIP 65742a20…0b 22,021,736B 03:39:08` → `STRIPPED ba348840…de 22,021,496B 03:41:03` → HAP 内同名 entry **逐字节相等**（`ZipFile` 解包自算 sha = `ba348840…de`，entry mtime 03:41:22）→ HAP 文件 03:41:23；字节差 **22,021,736 → 22,021,496 = −240B**；`records.rs` mtime **2026-12-11 21:51:08** < 03:39:08，四段时间戳严格递增；HAP `libs/` 仅 `arm64-v8a/libjmail_core_ohos.so`（无 x86_64）。上一轮"3 个哈希不可复算"的扣分项**已消除**。**不给 5**：`selftest-v081-report.md:209,215,230` 仍留不可复算的旧哈希（M-1b）；`dist\windows\Jmail.exe` 哈希与 manifest 不一致（M-1c）；`conformance-matrix-v081.md:94` "core 全量测试 55 target 全绿"无日志佐证（`.tmp` 下最新全量日志 `core-full.log` @02:14:43 仍是 `error: 5 targets failed`，`test-r026…log` @02:18:28 是 `2 passed; 1 failed`，均在 `70c1d1f` 之前，整改后无新全量日志）。 |
| **3 口径诚实** | 2 | **2（未改善）→ 打回** | 改进侧：`:47` 已明写"未落盘/不计为已取证"；R-029 有真截图（我看图确认）；新增 `conformance-matrix-v081.md:56-90` 的四层诚实分层（5.1 有证据 / 5.2 未落盘 / 5.3 仅代码级 / 5.4 未取证）结构上是对的；`release-notes:86,113` 明确"不写全部通过"。**但**同一次整改新增的文件把"鸿蒙冷启/装机"重新放进"**有证据文件或命令原录**"桶并打 ✅（`conformance-matrix-v081.md:50,53,58,64,65`），而 `manifest:39,41` 自述"上一版构建的 PASS""**本构建尚未安装**"，我真机 `bm dump -a` 亦确认**未安装**（零命中）——命中评分表维度 3 第 1 档"把未取证写成已通过"。另 `release-notes:47` 仍保留"真机观测…窗打出"这一无落盘佐证的正向断言，且与需求池"待真机复验"直接冲突；`conformance-matrix:43` "343–498ms / 多轮真机实测"无任何证据文件（CH-A 侧 `adb` 不在 PATH，我无法交叉核验）。风险不在"措辞软硬"，而在**同一套交付里"已取证/未取证"两种结论同时存在**。 |
| **4 不变量与安全底线** | 5 | **5（未退化）** | 逐条复跑：①`OAUTH2_TOKEN_PREFIX` 在 `add_account` 入口校验——`core/crates/jmail-api/src/lib.rs:1289`（定义 `:5315`），拒绝手填密码。②`plaintext_allowed` 业务调用 **5 处**：`lib.rs:1044`(imap)、`:1080`(smtp)、`:2911`/`:2944`(test_connection 双侧)、**`:5716`(pop3)**，覆盖 IMAP/SMTP/POP3。③`cipher_memory_security = OFF` **有明确权衡注释**：`core/crates/jmail-store/src/lib.rs:68`（注释）、`:78`（PRAGMA），非偷偷关。④凭据系统级加密：`KeystoreBridge.kt:28 PROVIDER = "AndroidKeyStore"`；`CredentialVault.ets:31 @kit.AssetStoreKit` + `:288 DEVICE_FIRST_UNLOCKED`（`:278-281` 写明取值理由）；库 SQLCipher：`core/crates/jmail-store/Cargo.toml` `bundled-sqlcipher`。⑤本轮整改未触碰任何安全路径（`1c879cb` 改动 = 4 个 docs 文件 + 2 张截图 + `WizardScreen.kt` 1 行注释）。 |

```
维度1=4  维度2=4  维度3=2  维度4=5
```

---

## 四、5 个必答问题（本轮复核结论）

**1. 三个（四个）产物哈希与 manifest 一致吗？**
**一致，5/5 全等**（HAP / APK arm64 / APK armv7 / exe / 另加签名前 so 与 HAP 内 so 两个哈希、−240B 字节差、四段时间戳全部复算成立）。上一轮"§7.1 三哈希不可复算"的问题**已解决**。唯一新问题是 `dist\windows\Jmail.exe` 这份**发行副本**哈希为 `f25339b4…` ≠ `5476b12b…`（同字节数），即"清单对得上、要发的那份对不上"。

**2. M2/M3 的 A 完成率与 A+B 可用率、分母？**
M2 分母 **26**（含厂商推送 S-01，D 档）：A=23 → **88.5%**，A+B=25 → **96.2%**；M3 分母 **27**（含 Push Kit S-02，D 档）：A=21 → **77.8%**，A+B=22 → **81.5%**。自数 `docs/01:63-90` 28 行、档位合计与三个文档（两个 audit §汇总 + conformance §一）**四处一致**，算数正确，分母含推送/Push Kit 符合 LEAD 裁定。

**3. 有没有"写了但复算不出来"的证据？** 有 3 项：
1. `docs/selftest-v081-report.md:209,215,230` 的 `87D232EB…`/`7075CB14…`/22,021,352B/22,021,592B —— 现盘无此产物（现值整体位移 240B）。
2. `docs/conformance-matrix-v081.md:43` "冷启动 **343–498ms**｜多轮真机实测"；`:94` "core 全量测试 **55 target 全绿**" —— 无日志/无原录；我跑到的最近全量日志是 **5 个 target failed**（02:14:43）与 r026 **1 failed**（02:18:28），均在被声称修复的 `70c1d1f` 之前。
3. `docs/release-notes-v081.md:47` 的 `addAccount … imapHost=null …` 日志串 —— 全工作树无日志文件（仅 docs/reqpool 文本），设备侧无法回溯。

**4. 有没有把未取证写成已通过？** 有 4 处（本轮新增为主）：
`docs/conformance-matrix-v081.md:50`（M3 冷启动 ✅）、`:53`（HAP sideload ✅）、`:64`（冷启无 panic 列入"有证据文件或命令原录"）、`:65`（"HAP 装机 + 启动成功 / install bundle successfully"）。反证：`build-manifest-v0.8.1.json:41` "This build (2e8c32c3) has not yet been installed"；真机 `bm dump -a` 278 包 **jmail 零命中**。
（`release-notes:47` 的"真机观测…窗打出"属"已标注未落盘但保留正向断言"，与需求池"待真机复验"冲突，计为第 5 处但性质较轻。）

**5. 鸿蒙侧冷启无 panic，除文档外能否自己验证？**
**不能，且我实测到与文档相反的事实。** `hdc list targets` → `192.168.200.218:35457`；`hdc -t … shell "bm dump -a"` → 291 行 / **278 个包**，`(?i)jmail` = **False**；`bm dump -n com.jmail.app` → `error: failed to get information and the parameters may be wrong.`。→ 该机**当前未安装本应用**，本轮 `2e8c32c3` 的冷启**无法原地复核**；把它写成"✅ 已取证"没有依据。此为**外部不可复核项**，只能按 `manifest:41` 的口径标注为"待 CH-B 窗口"。CH-A（Android）侧同理受限：本会话 `adb` 不在 PATH，无法交叉核验 `343–498ms`。

---

## 五、修订清单（按严重度；全部为文档/落位动作，不需改业务逻辑）

### 高——解除打回必须做
1. **`docs/conformance-matrix-v081.md:50`**：把「M3 冷启动 ≤2s \| ✅ 冷启无 panic…」的实测列改为「冷启 panic **未在本版构建上复核**（`manifest:41`：本构建尚未安装）；上一版 `de6e9244` 曾 PASS」。
2. **`docs/conformance-matrix-v081.md:53`**：`API 12 基线下 HAP sideload` 的 ✅ 改为 ⏳，或注明"✅ 为上一版构建；本版 `2e8c32c3` 待装机"。
3. **`docs/conformance-matrix-v081.md:64`**：把「鸿蒙冷启无 panic」从 **5.1（有证据文件或命令原录）** 移入 **5.2（未落盘/不计为已取证）**；"命令原录见 manifest" 是错的——`manifest:40` 只有一行 `judgement` 结论串，没有原录。
4. **`docs/conformance-matrix-v081.md:65`**：删除或降级「HAP 装机 + 启动成功 \| `install bundle successfully` / `start ability successfully`」——本机未装该包（`bm dump -a` 零命中），无此输出。

### 中
5. **`docs/release-notes-v081.md:47`**：把"**真机观测**于…窗打出 `addAccount…`"改为与需求池同口径——"⚠️ **待真机复验**（池 note 同）；开发方口头记录称该窗曾观测到该日志，但未落盘、不可复核"。或取得日志后附片段+时间戳并同步更新池 `statusHistory`。
6. **`docs/selftest-v081-report.md:209,215,230`**：标注该节为"2026-12-12 02:2x 旧构建（`87D232EB…`/22,021,352B）"，或按现值 `ba348840…`/22,021,496B 与 `65742a20…`/22,021,736B 重写，消除仓库内两套互斥 strip 数字。
7. **`dist\windows\Jmail.exe`（`f25339b4…`）**：与 `windows\src-tauri\target\release\Jmail.exe`（`5476b12b…`）不一致（同 20,878,848B，首差偏移 14,663,320）。发版落位前用 `scripts/build-windows.ps1:118` 的同一份 exe 重新落位，并对 `dist`/`website/downloads` 重算 `SHA256SUMS`；`release-checklist-v081.md:57-58` 的线上哈希须以 manifest 现值为准。
8. **`docs/conformance-matrix-v081.md:43`**：`343–498ms` 补证据文件/命令原录，或改"未单独计时（待 CH-A）"。
9. **`docs/conformance-matrix-v081.md:94`**：`core 全量测试 55 target 全绿` 无整改后日志；补一次 `cargo test --workspace` 原录，或改为"`release-checklist-v081.md:10` §0.1 仍 ⏳"。

### 低
10. `docs/release-notes-v081.md:125`：`R-2026111-036` → `R-20261211-036`（池内正字）。
11. `docs/build-manifest-v0.8.1.json:5`：`"all built from this commit"` → `"built from the working tree committed as 8006e56"`（产物时间均早于提交 04:04:47）。
12. `docs/release-notes-v081.md:107`：`SendQuota.ets（126 行）` 实测 `harmony/entry/src/main/ets/commons/SendQuota.ets` = **141 行**（且路径为 `commons/` 非 `components/`）。
13. `1c879cb` 提交说明的 L-4 归属与 diff 不符（实改 POP3 陈旧注释），建议在下次提交里更正描述，避免"整改清单"与"实际变更"错位。

---

## 六、结论：**打回**

```
维度1 = 4  ≥3 ✓
维度2 = 4  ≥3 ✓   （较上轮 3 分↑，四个产物 + strip 链全部独立复算通过）
维度3 = 2  ≤2 ✗   → 触发评分表第二节「任一维度 ≤2 分 = 打回」
维度4 = 5  ≥3 ✓
```

**理由（精确到行）**：上一轮维度 3 判 2 的那条缺陷（`release-notes:47` 把"待真机复验"写成已取得日志）**确实改掉了**，措辞已明写"未落盘/不计为已取证"，所引代码级证据 `r026_schema_v9_test` 我自跑 **3 passed** 且真含 `imap_host == None` 断言；R-029 也从"无截图"变成"有真截图"（我看图核实，且有 19:59/20:53 前后对照）。**但同一轮整改的收尾提交 `f1939ca` 新引入的 `docs/conformance-matrix-v081.md` 把"鸿蒙冷启无 panic / HAP 装机 + 启动成功"重新写进"有证据文件或命令原录"桶并打 ✅**，而 `manifest:39,41` 自述"上一版构建的 PASS、本构建尚未安装"，我真机 `bm dump -a`（278 包）对 `jmail` **零命中**——`install bundle successfully` 无出处。这不是"个别项模糊"，是**确定性失实**，且与 release-notes/manifest 的正确标注**三方互相矛盾**。门槛不降：口径诚实仍是本轮唯一的卡点。

**技术侧面须说清**：本轮工程质量**依旧扎实**，且可复算性比上一轮**更好**——三端四产物哈希 5/5 独立复算全等、strip 同源链（`65742a20…`→`ba348840…`、−240B、四段时间戳严格递增）完整复现、HAP 内 `libs/` 仅 arm64-v8a、双 APK so 与 jniLibs 一致、维度 1 的分母/档位/百分比四处一致、维度 4 的 OAuth2 前缀门禁与 IMAP/SMTP/POP3 三路明文闸门与凭据系统级加密与 SQLCipher 权衡注释全部在位且未因整改退化。**打回只因为一处（4 个单元格）把没取证的事写成了有证据**——这正是本评分表要守的那条线。

**解除打回的最小动作**：完成上表「高」4 条（改 `conformance-matrix-v081.md` 的 4 个单元格/分桶），并同步「中」第 5 条（release-notes:47 与池状态对齐）。这 5 条全是文档改写，不涉及业务代码；改完后维度 3 可回到 ≥3。

> 本文件为复审方新增产物；未改动任何业务代码，未提交 git。
