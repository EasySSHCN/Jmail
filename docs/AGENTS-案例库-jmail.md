# Jmail 案例库（技术判据与事故案例）

> 从 `AGENTS.md` 迁出（LEAD 2026-12-14 要求 AGENTS.md < 40KB）。
> **制度类红线仍在 `AGENTS.md`；本文件是这些规则的「事故经过 + 具体做法 + 自检问句」。**
> 原文逐字保留，未改写。完整拆分前版本：`docs/AGENTS-full-20261214.md`。


---

## Compose 无障碍修法（2026-12-12 真机验证，v0.8.1）

**结论：`contentDescription` 必须挂在「可点击 item 的 modifier」上，只挂 `icon` 不生效。**

### 证据（v0.8.1 CH-A 实测 dump 原文）
```
修复前：text='设置' bounds=[0,0][0,0] clickable=false   ← 点不进设置页
修复后：text='设置' bounds=[0,0][0,0] clickable=false   ← label 文本节点仍为 0（正常）
        desc='设置' bounds=[784,2136][1152,2256]         ← 挂在 item 上的语义节点有真实 bounds
行为：input tap 968 2196（desc 节点中心）→ 成功进入设置页
```

### 为什么
Material3 `NavigationBarItem` 的 label 与 icon 在无障碍树里被**语义合并**，坐标挂到合并后的可点击节点上。只给 `icon` 设 `contentDescription` 时，语义仍归到 icon，item 本身拿不到 bounds。

### 正确写法
```kotlin
val labelSettings = stringResource(R.string.tab_settings)   // 先在 @Composable 作用域取值
NavigationBarItem(
    icon = { Icon(Icons.Filled.Settings, contentDescription = labelSettings) },
    label = { Text(labelSettings) },
    modifier = Modifier
        .testTag("tab_settings")
        .semantics { contentDescription = labelSettings },  // ★ 关键：挂在 item 上
)
```
注意：`semantics {}` 内**不能调用 `@Composable`**（`stringResource` 会编译失败），必须先取变量。

### 判据设计建议（供 rubric 用）
无障碍判据应验「**可点击节点的 bounds 非零 + 行为可达**」，**不要验"文本节点 bounds 非零"**——后者在当前 Compose 实现下做不到，且不是缺陷。


---

## 真机自动化铁律（2026-12-12 定，与 EasyRDP 同一条规则）

**任何真机脚本：每击前先判屏，每击后验证屏已切换。**

### 为什么（v0.8.1 事故）
我在 CH-A 上连续三窗"点不进"某些控件，一度怀疑是 App 缺陷（阻断级 UX）。实际根因两处：
1. **按固定顺序点、不校验页面状态**：首启是"通知权限弹窗"，我的脚本第一击就去找"同意并继续"（此时屏上根本没有）→ 没点中；点完"允许"进入隐私门后，脚本已走完，**漏掉第二击** → 一直停在隐私门。
2. **点错节点**：文本节点 `clickable=false`，可点击的是**父级 View**。

### 正确做法（三步法）
```
1) dump → 判断当前屏（有哪些关键文案）
2) 按屏选目标 → 若目标是文本节点，向上找第一个 clickable=true 的祖先 → 点其 bounds 中心
3) 点后立即 dump → 比对首屏文案是否变化；未变则重试一次；两次都未变 → 记录"点击无效"并截图
```

### 节点选取规则
- 优先点 `clickable=true` 的节点
- 若目标只有文本：`$n.ParentNode` 向上遍历到 `clickable='true'`，用它的 bounds
- Compose `NavigationBarItem` 的坐标在**带 contentDescription 的语义节点**上，不在 label 文本节点上（见上节"Compose 无障碍修法"）

### 事故记录
2026-12-12 04:52–05:05 窗：因上述原因，我误报"隐私门点不动"为可能的阻断级缺陷，实际 `JmailApp.kt:820` 的 `onClick` 实现完整、点父级容器 (842,1476) 一次过门。


---

## 证据文件判据（2026-12-12 LEAD 采纳，通用）

**「有证据文件」的判定必须同时满足三条：存在 + 非空 + 正文含判据关键字。**

### 为什么（v0.8.1 事故）
`docs/evidence/v081-harmony-coldstart-hilog.txt` 是 **0 字节**（`grep` 无命中即空输出）。它无法区分"跑了且 0 命中"与"根本没跑"——**空文件不能当证据**。审核以此判 P5（低），我据此把 notes 改为"结论以截图 + 进程存活为据"。

### 落地规则
| 证据类型 | 必须包含 |
|---|---|
| 命令输出类（log/txt） | 命令原文 + 退出码 + 命中计数（哪怕为 0，也要有 `grep -c` 的输出数字） |
| 截图类（png/jpeg） | 实际像素尺寸 > 0，且能从图中辨认判据对象（不能是同 sha 的全黑图） |
| 哈希类 | 完整 sha256 + 字节数 + mtime 三件套 |
| JSON 类 | `ConvertFrom-Json` / `jq` 可解析 + 关键字段回读值 |

**反例**：`hilog > file.txt` 且 0 命中 → 空文件 → 不合格。正确做法：`hilog | grep -icE 'panic|...' > file.txt`（写出计数 0）或附 `echo "exit=$?" >> file.txt`。


---

## 方案条款分母判据（2026-12-12 LEAD 采纳）

**§2.1 功能矩阵中"复合格"（一格含多项子要求）的计数规则，必须写进方案表注，由表注决定分母（M2=26 / M3=27）。**

### 为什么
`docs/01-产品方案.md` §2.1 `:70`「后台收信」一格含"前台服务 + 周期同步 + **厂商推送**"三项子要求。
- 若按 1 格计 → 分母 26（M2）
- 若把厂商推送单列 → 分母 27

两种算法都能自圆其说，**口径悬空会让每次核对得出不同结果**。v0.8.1 采用：**推送/Push Kit 显式计入分母并判 D 档**（分母 26/27），因为方案原文该格明标 ✅，且无 0.8.x 映射可"范围移出"。

### 落地规则
- 任何"完成率"引用必须同时给出**分母 + 计数规则出处**
- 复合格若拆计，拆分依据须写进 §2.1 表注
- **不允许只报百分比不报分母**


---

## PowerShell 脚本编码铁律（2026-12-12，代价惨重）

**含中文的 `.ps1` 必须存为 UTF-8 with BOM。PowerShell 5.1 靠 BOM 识别编码，无 BOM 会按系统 ANSI（简中环境=GBK）解码，中文字符串在脚本加载时就已损坏。**

### 今晚的代价
`scripts/deploy-v081.ps1` 因无 BOM，中文三行判据输出成 `绾夸笂 version=...`（"线上"的 GBK 误解码）。我先后用字符串替换改脚本 3 次，每次都因为同样的原因把文件写坏，浪费数轮。
更早还有多次「改完脚本跑起来解析报错」其实都是这个根因。

### 正确做法
```powershell
# 写含中文的 .ps1（$true = 带 BOM）
[System.IO.File]::WriteAllText($path, $content, (New-Object System.Text.UTF8Encoding($true)))

# 校验
$b = [System.IO.File]::ReadAllBytes($path)
($b[0] -eq 0xEF -and $b[1] -eq 0xBB -and $b[2] -eq 0xBF)   # 应为 True
```

### 附带两条
1. **不要在 PowerShell 命令行里内联中文字符串做替换** —— 参数传递链路也会损坏中文；改用 write 工具整文件写入
2. **脚本若必须跨 shell 可读，判据输出可考虑英文**（如 `online version=` 而非 `线上 version=`），降低对终端编码的依赖


---

## 真机点击解析默认规则（2026-12-12 定，与 EasyRDP cha-connect.ps1 同类问题共用）

**默认规则：目标节点自身 `clickable='true'` 时，点它自己的 bounds 中心；只有自身不可点，才向上找最近的 clickable 祖先。**

### 为什么（v0.8.1 CH-A 事故，2026-12-12 05:59 窗）
系统通知权限弹窗，「允许」点 6 次全无效。dump 原文：
```
ALLOW   class=android.widget.Button         clickable=true   bounds=[589,2184][1068,2256]   <= 自身可点
parent3 class=android.widget.RelativeLayout clickable=true   bounds=[0,667][1152,2256]      <= 我的脚本爬到了这个
```
原实现从"向上找第一个 clickable 祖先"起跳，命中弹窗容器 `RelativeLayout`，点其中心 `(576,1461)`，落在弹窗空白区 —— 6 次全打空。

**同一个坑 EasyRDP 的 `cha-connect.ps1` 也踩过**，属通用缺陷，不是某个项目特有。

### 实现（`scripts/adb-ui.ps1` 的 `ResolveTappable`）
```
1. target.clickable=='true' && enabled!='false'  -> 用 target
2. 否则向上找最近 clickable 祖先（上限 8 层）
3. 都不满足 -> 打印 "not tappable"，不猜坐标
```
并且每次点击打印 `via self` / `via ancestor+N`，便于下次一眼看出走了哪条分支。

### 附带一条：首启流程要"按屏推进"，不要固定顺序
`PassOnboarding()` 的写法：每轮先 dump 看当前屏有哪些按钮（允许/禁止/同意并继续/稍后），有就点，没有再判定到达目标页。固定顺序点会在"系统弹窗插队"时错位——这也是 2026-12-12 另一处事故（隐私门漏点第二击）的根因。


---

## 长脚本执行的输出纪律（2026-12-12，心跳误判教训）

**跑真机/长时脚本时，不要把输出接进 `| Select-String ... | Select-Object` 再丢后台。**

### 为什么
2026-12-12 第 8 窗跑到一半，LEAD 发来心跳询问「日志停在 onboarding head 已 90 秒无新行，卡在哪一步？」——实际脚本一直在正常推进（装包、过三屏、填表），只是我把命令写成了：
```powershell
& $exe -File run-five-actions-test.ps1 2>&1 | Select-String -Pattern 'verify OK|...' | Select-Object -First 40
```
**管道会缓冲**：上游还在跑，下游 `Select-Object -First N` 已满足即断开，中间输出既没实时显示、也没写进日志文件。

### 正确做法
```powershell
# 1) 脚本内部自己写日志文件（本次脚本已实现：$script:lines + SaveLog）
# 2) 外部运行时不加过滤，让它自然输出
& $exe -File run-five-actions-test.ps1 -KeepInstalled

# 3) 要事后筛选，读日志文件，不要筛管道
Get-Content .\docs\evidence\pending-merge\<the-log>.log | Select-String 'verify (OK|FAIL)'
```
**判据**：跑长脚本前先问自己「如果 LEAD 90 秒后问我卡在哪，我能立刻回答吗？答不上就说明输出通道是坏的。」


---

## 工具默认命令集 ≠ 被测客户端命令面（2026-12-12，mock IMAP 教训）

**用第三方库验证自建服务时，库的默认调用路径可能不等于真实客户端的调用路径。**

### 事故
我用 Python `imaplib` 验证 mock IMAP「协议完整」并据此宣布"mock 无罪"。但：
- `imaplib.fetch()` → 发 `FETCH ...`（无前缀）
- `imaplib.uid('fetch')` → 才发 `UID FETCH ...`

**而 Jmail 全程使用 UID 语义**（`core/crates/jmail-protocol/src/imap.rs` L423/456/792/661）。所以我用 imaplib 测到的"全通过"，**根本没碰过 UID 路径**。mock 把 `UID FETCH 1:3` 的 UID 集合当 seq 集合用，客户端拿不到可用数据 → 界面显示"此文件夹暂无邮件"。

**这个误判让排查方向偏了两轮**（先怀疑 App 早退，后怀疑脚本）。

### 规则
- 验证自建服务时，**先读被测客户端的源码，列出它真实发送的命令面**
- 用**原始 socket 逐条构造**那些命令，而不是用库的便捷 API
- 库的"全通过"只能证明"库覆盖的那部分"通过

### 自检问句
「我这个测试，走的是被测客户端真实使用的 API/命令路径，还是测试库的默认路径？」


---

## 排查顺序：先查「功能是否启用」，再查「事件怎么没到」（2026-12-12，Jmail F5 教训）

### 事故
Jmail 真机测试中 `adb shell input keyevent 131`（F5）无法触发同步。我列了三种可能：Compose 未捕获合成键盘事件 / 路由判断不符 / 焦点未落在根节点——**全错**。

真实原因（第 6 次查代码才找到）：`JmailApp.kt:346`
```kotlin
if (!desktopEq) return@handler false
```
而 `desktopEq`（`DesktopEq.kt:19-23`）检测的是"物理键盘/2in1 接入"，**手机没有物理键盘 → 一律 false → 所有快捷键被主动拒绝**。

### 规则
排查"操作没反应"时，顺序应是：
1. **该功能在当前环境下是否启用**（守卫条件、feature flag、设备能力判定）
2. 是否有前置状态要求（路由、权限、登录、同意）
3. 事件/输入是否到达
4. 到达后是否被拒

**我直接跳到第 3 步，跳过了 1 和 2，浪费两个窗口。**

### 自检问句
「这个按钮/快捷键/手势，在当前设备与状态下，代码里有哪几道门要过？我怎么证明这几道门都开了？」


---

## 等待式真机窗口：必须保活 adb reverse（2026-12-12，Jmail 白等一轮）

### 事故
Jmail 用 20 分钟等待式窗口验证 WorkManager 周期同步（15 分钟一轮）。流程：建 `adb reverse tcp:1143` → 建账户出 4 封 → 点星标 → 切后台 HOME → 静置等待。
**等待中途 `reverse --list` 变空**（掉线），导致 WorkManager 若运行则连接失败，`UID STORE` 永远上不来。整轮白等。

### 规则
1. **建 reverse 后必须定期复查**（本窗只在开始建了一次，50 分钟后才发现掉了）
2. 等待型窗口的循环里应包含：`reverse --list` 校验 + 掉线立即重建 + **重置等待计时**（掉线期间的同步必然失败，不能算数）
3. 掉线原因未定性（切后台清理 / 设备休眠 / 其他会话 adb 操作），**不要假设一次建立就永久有效**
4. 更可靠的做法：让被测 App 直连本机可达地址，而不是依赖 adb reverse（需要 App 支持配置，或改 hosts/网络）

### 自检问句
「我这个窗口里，被测端到测试服务端的通路，会不会在我等待的时候自己断掉？我多久检查一次？」


---

## 共用真机：脚本必须先校验前台包名（2026-12-12 事故）

### 事故
Jmail 的五动作脚本 `run-five-actions-test.ps1` 假设"设备前台就是 Jmail"，从未校验包名。
真机测试时前台实际是 **EasyRDP**，脚本照样按坐标点击，把 EasyRDP 当成 Jmail 操作了一通：

```
after submit: EasyRDP / EasyRDP / v0.7.0+b12130 / 暂无连接 / ＋ / 🔗 连接
fields: email=False imap=False port=False pass=False
```

### 规则（任何自动化脚本，共用设备时必须遵守）
1. **操作前断言前台包名** —— `dumpsys activity activities | grep mResumedActivity` 必须含目标包名
2. **不符则先 `am start` 拉起，再断言一次**
3. **仍不符就抛错中止**，绝不带着错误前台继续点坐标
4. 日志里记录断言结果（前后各一次），便于事后追责

### 已实现
`scripts/run-five-actions-test.ps1` 现含两处断言（`$Pkg = "cn.jmail.app.debug"`）：
- L71 `=== 2b. assert foreground package ===`（启动前，记录 + 必要时 force-stop）
- L87 `foreground after launch:`（启动后，不符则 `throw "foreground-mismatch: refusing to operate on another app"`）

### 自检问句
「我这个脚本，怎么知道眼前的界面是我要测的那个 App？别的会话刚把别的 App 拉到前台，我怎么办？」


---

## 共用真机：禁用 `adb reverse --remove-all`（2026-12-12，Jmail 白等一轮的真因）

### 事故
Jmail 用 20 分钟等待式窗口验证 WorkManager 周期同步。等待到第 10 分钟时，`reverse --list` 变空 —— 我最初归因为"系统清理 / 设备休眠"。

**真因（LEAD 查证）：另一个会话在同一台设备上执行了 `adb reverse --remove-all`**，把所有人的反向隧道一起清掉了（包括我的 `tcp:1143`）。

后果：WorkManager 若在掉线期间跑过，会因连不上 mock 而失败；整轮窗口作废，无法判定任何一边。

### 规则（共用设备时必须遵守）
1. **绝不使用 `adb reverse --remove-all`** —— 它清的是**整台设备所有会话**的隧道
2. 只删自己建立的端口：`adb reverse --remove tcp:<自己的端口>`
3. 建隧道后**定期校验** `reverse --list`，掉线立即重建并**重置等待计时**
4. 收尾时也只删自己的端口，不碰别人的

### 已实现
`scripts/run-five-actions-test.ps1` 收尾段已改为：
```powershell
& $Adb -s $Serial reverse --remove ("tcp:{0}" -f $ImapPort)
```

### 自检问句
「我这个清理命令，只会动我自己的东西吗？会不会把别人的现场一起清掉？」


---

## 否定性结论必须双方式确认（2026-12-12，R-005 误判教训）

### 事故
Jmail R-005「阅读页附件条」取证前，我用一条 grep 搜 `attachments`，看到 Android 侧只有 `ComposeScreen.kt`（撰写页），就向 LEAD 报告「**阅读页附件条未实现**」，并建议开一条新需求。

**实际它实现了**：
```
AttachmentBar.kt:54   * 数据源 = MessageRecord.attachments（core 已下发 id/filename/mimeType/size/isInline）
AttachmentBar.kt:63   fun MessageAttachmentBar(...)          ← 245 行的完整组件
AttachmentBar.kt:140  read_attachments_title = "附件 · N"
AttachmentBar.kt:185  read_attachment_open = "下载并打开"
AttachmentBar.kt:195  read_attachment_save = "另存为"
ReadScreen.kt:201     if (m.hasAttachments && m.attachments.isEmpty())
ReadScreen.kt:701     if (record.attachments.isNotEmpty()) { MessageAttachmentBar(...) }
```

### 为什么搜漏
搜索模式带了不必要的限定（`\.attachments` 要求前面有点），且**从未按文件名扫过 `*Attachment*`**。

### 规则：任何"未实现 / 不存在 / 无此代码"的结论，必须两种方式都确认
1. **按目录/文件名扫描**：`Get-ChildItem -Recurse -Filter '*Attachment*'`、`'*Bar*'`、`'*Screen*'`
2. **宽松关键词检索**：不加前缀限定的 `attachments`（不是 `\.attachments`）
3. **任一种命中，即推翻否定结论**

### 为什么这条比"误判通过"更严重
- 误判「通过」→ 上线后被发现 → 可修
- 误判「未实现」→ 开发去实现一个**已有功能** → 重复劳动 + 可能覆盖正确实现 + 团队对探针信任度下降

### 自检问句
「我说'没有'之前，是按文件名找过一遍，还是只 grep 了一个可能写得太窄的关键词？」


---

## 证据口径：「看起来等价」的观测不能替代真实路径（2026-12-12 第三次同类错误）

### 事故
R-005 附件条真机验证失败。我用 Rust 测试证明 `extract_attachments` 能提取附件——但喂的数据是 `build_raw()` 生成的**完整邮件**（含 `Content-Type: multipart/mixed` 头）。而真实 IMAP 路径拿到的是 `BODY[TEXT]`——**只有 body 段**。两条路径的数据不同，所以一边成功、一边失败，我却把两者当成同一份证据，差点误报 App 缺陷。

真因：`mock_imap.py` 的 `handle_uid_fetch()` 对 `BODY.PEEK[TEXT]` 返回 `m["body"]`（纯文本字段），而非邮件的 body 段。

### 规则
做对照验证时，**输入必须从被测路径实际取回**，不能用手工构造的"看起来一样"的数据。

### 具体做法
1. 先用原始 socket 从服务端**真实取一次**（如 `UID FETCH 4 (BODY.PEEK[TEXT])` 拿到 1073 字节）
2. 把这**真实字节**落盘
3. 再用这落盘的字节喂给待验证函数
4. 结论里注明「数据源 = 真实 XXX」

### 反面例子（本项目的真实足迹）
| 验证 | 用的数据 | 是否真实路径 | 结果 |
|---|---|---|---|
| Rust 测试 ↔ extract_attachments | `build_raw()` 完整邮件 | ❌ | 通过，但与线上不一致 |
| **修正后**：Rust 测试 ↔ extract_attachments | **真实 BODY[TEXT] 1073 字节** | ✅ | 通过，与线上一致 |

### 自检问句
「我这个测试的输入，是从被测路径实际取的吗，还是我自己造的一份看起来一样的？」

---


---

## 附：本项目的三次同类错误（都是"不可靠观测 → 错误结论"）

| # | 表现 | 根因 |
|---|---|---|
| 1 | 「阅读页附件条未实现」 | grep 加多余前缀，没按文件名扫 `*Attachment*` |
| 2 | 「邮件头有双换行」 | PowerShell 渲染假象，没看 hex 字节 |
| 3 | 「R-005 疑 App 缺陷」 | Rust 测试用完整邮件，IMAP 路径用 BODY[TEXT] |

**共同点：用一个"看起来等价"的观测替代了真实路径，然后用它下结论。**


---

## 收尾前必须先停监控脚本（2026-12-12，reverse 反复重建的真因）

### 事故
R-006 窗口收尾时我执行 `reverse --remove tcp:1143`，回读"空"就报告"已删除"。
但 LEAD 14:28 实测 `reverse --list` 仍有 `host-23 tcp:1143`。

**真因不是命令失效，是我的监控脚本还在跑**：

```
[14:25:17] ★ reverse rebuilt #1     ← 我 14:25:11 删除后，脚本保活循环 6 秒后重建
[14:28:20] ★ reverse rebuilt #2     ← LEAD 实测那一刻
[14:29:21] ★ reverse rebuilt #3
[14:30:21] VERDICT（脚本这时才结束）
```

`run-idle-check.ps1` 的保活循环只认自己的 `$deadline`，**不知道窗口已经提前结束**。我删一次它建一次。

### 规则
1. **收尾三步（顺序不可换）**：
   ①**停循环**：kill 所有监控脚本 / 后台 job / 保活循环
   ②**删 reverse**：`adb reverse --remove tcp:<端口>`
   ③**回读**：`adb reverse --list` 为空（建议等 5-10 秒再读一次，确认无重建）
   之后才做 pm clear / uninstall / coord_release（同样每步回读）
2. 监控脚本的保活循环应能在"外部要求提前结束"时退出（读一个 stop 标志文件）
3. `| Out-Null` 会同时吞掉 stdout 和 stderr —— **清理类命令不要 Out-Null，要留输出**

### 回读纪律（配合上一条）
```
pm clear          → 回读 dumpsys package
uninstall debug   → 回读 pm list packages（只 1 个）
恢复 release      → 回读 dumpsys package versionName
reverse --remove  → 回读 reverse --list（空）
coord_release     → 回读 coord_status（不是 active）
```
**每一条都要贴回读原文，不写"已删除/已释放"这种结论句。**

### 一句话记住
**「删了又出现」≠「命令无效」** —— 先看有没有别的进程在重建它（保活循环、watchdog、守护脚本）。
这与「状态类结论必须当场实测」同类：要取**进程/时间线级证据**，不能只看单次快照。

### 自检问句
「我清理的时候，还有谁在自动重建它？我删完验证过一次，但那个验证是在其他进程也在动的情况下做的吗？」


---

## 真机测试收尾：用 `teardown-verify.ps1` 做回读验证（工作区共享）

收尾不能只"执行了命令"就报完成——必须逐项回读并拿到 `TEARDOWN-RESULT=PASS`。

```powershell
# Android
powershell -NoProfile -File ..\scripts\teardown-verify.ps1 `
    -Platform android -Package cn.jmail.app.debug -ReversePorts 1143 `
    -ExpectForeground launcher -ClearData

# HarmonyOS
powershell -NoProfile -File ..\scripts\teardown-verify.ps1 `
    -Platform harmony -Package com.jmail.app -ExpectForeground desktop
```

**五项检查**：①前台是否为 launcher/桌面 ②`reverse --list`（隔 `-SettleSeconds` 秒**二次回读**，证明稳定而非瞬间）③包是否仍在 ④测试进程是否清零 ⑤`-ClearData` 时数据是否已清。

**输出**：一行一项 `[PASS]/[FAIL] <项> :: <证据原文>`，末行 `TEARDOWN-RESULT=PASS|FAIL`（exit 0/1）。

**配套**：`adb-guard.ps1` 管操作前（前台断言 + 看门狗），本脚本管操作后。两者配对使用。
### 收尾第 4 步：卸载 debug 必须回读 release（2026-12-12 事故）

`pm uninstall cn.jmail.app.debug` 之后，**release 包 `cn.jmail.app` 也可能一起消失**（本机 HarmonyOS 复现一次，19:11:18；logcat 无 PackageManager 卸载记录，**机制未明**）。

**所以收尾清单增一步**：卸载测试包之后，**必须**回读 release 是否还在：

```bash
# 卸载 debug 之后立刻执行
adb -s <serial> shell "pm list packages | grep -x 'package:cn.jmail.app'"
adb -s <serial> shell "dumpsys package cn.jmail.app | grep versionName"
# 期望：包在、版本号符合预期。不在 → 立即重装并报告事故
```

`teardown-verify.ps1 -AlsoRequireRelease cn.jmail.app` 已内置这项检查，但**不能只靠脚本参数**——手工收尾时也要查。

**教训层级**：这是「执行了动作 ≠ 结果达成」的第三次变体。前两次是（①coord_release 没提交 ②reverse 被保活循环重建），这次是「删 A 连带了 B」——**动作的作用域比预期大**。


---

## 三端 versionCode 体系不同（勿据此判漂移）

对齐只看 **versionName**（Windows/Android/鸿蒙 均 `0.8.5`）。**versionCode 各端自成体系**：Android `80050`（`android/app/build.gradle.kts:32`）、鸿蒙 `14`（`harmony/AppScope/app.json5:5`）、Windows 无 code 概念（`windows/src-tauri/tauri.conf.json:5` 只有 version）。把它们并列不等于版本漂移；"四处一致"红线约束的是 versionName。
### 4.x 动作清单：编辑含中文 `.ps1` 后立即回读 BOM（硬约束，2026-12-13 立）

**规则不等于动作。** 本项目 2026-12-13 一天内**三次**踩同一坑（`gen-latest-json.ps1`、`verify-latest-online.ps1`、`verify-sums-from-archive.ps1`），每次都是"知道规则但没执行"。故把规则改写为**必须执行的动作**：

1. **每次用 `write`/`edit` 工具改完任何含中文的 `.ps1`，立即执行**（同一轮，不许留到下次）：
   ```powershell
   [System.IO.File]::ReadAllBytes($p)[0..2] -join ','
   ```
2. **必须是 `239,187,191`**；不是就立刻补 BOM（`New-Object System.Text.UTF8Encoding($true)` 重写）；
3. **不看结果不许继续**——不许"先跑一下看看"；BOM 不对时脚本报的是 `Missing closing '}'`/`Unexpected token '鐢?CI'` 这类**误导性语法错**，会把人带去改语法而不是补 BOM；
4. 补完再跑 `[System.Management.Automation.Language.Parser]::ParseFile($p,[ref]$null,[ref]$e)`，**`$e.Count` 必须为 0**；
5. **`.md`/`.json`/`.txt` 反之**：UTF-8 **无 BOM**（用 `UTF8Encoding($false)`），两类不要混。


---

## 编码与比对判据（2026-12-13 立，源于一次自造的公网乱码）

### 规则 A（写侧）：回写远端内容，必须从本地源生成
**禁止"读远端 → 改 → 写回"。** 远端读回会把远端的编码歧义带进结果；从本地可信源（如 `BUILD-MANIFEST.json`）重新生成，编码才是自己的。
> 事故：用 `Invoke-RestMethod` 读 Gitee Release（响应头无 `charset`）→ PS 按 Latin-1 解码 → 原样回写 PATCH ⇒ Release 正文双重编码，**公网可见乱码**。

### 规则 B（读侧）：无 `charset` 的响应不等于 UTF-8
`Invoke-RestMethod` / `Invoke-WebRequest` 对**无 `charset`** 的响应按 **ISO-8859-1** 解码（不是 UTF-8）。
**严格读法**：`curl -o file` 落盘 → `[Text.Encoding]::UTF8.GetString([IO.File]::ReadAllBytes(file))`。
**判据**：正文出现 `Ã` / `Â` / `â` 基本可判定"UTF-8 被当 Latin-1 解"（UTF-8 多字节序列在 Latin-1 下必然表现为这些字符）。

### 规则 C（比对）：字节数差 ≈ 行数 × 1 时，先验 EOL 归一
比对同一文件两份副本时，若 `字节数差 ≈ 行数 × 1`（差 1 常因末行无 EOL），先做 **EOL 归一**（`-replace "\r\n","\n"`）再比内容。
> 实例：本地 8,688B（CRLF） vs Gitee raw 8,541B（LF）= 差 147（148 行），**EOL 归一后逐字符相同**。
**结论措辞**：`哈希不等` ≠ `内容被改`；必须先给 EOL 归一结果。

### 规则 D（`.gitignore`）：模式要够特异，别用裸目录名
`releases/` 会匹配**任意层级**同名目录（`docs/releases/` 因此被忽略，`git add` 被拒）。
**做法**：**改自己的路径名**（`docs/release-manifests/`），**不要为了让某目录入库而放宽 `.gitignore`**（放宽会同时放开其他层级的同名目录，更危险）。

---

## 「判据起作用了，不是装饰」—— 门禁的可信度只能由"它挡住过什么"证明（Jmail 2026-12-14，LEAD 点名收录）

### 事实（同一次发布里的两个门禁，都真的挡了人）

| 门禁 | 挡住的实际内容 | 若不挡的后果 |
|---|---|---|
| `verify-hap-content-binding.ps1` | 04:12 那个 HAP：包内 `.so` `含所有账户`=0（**壳新 core 旧**） | 拿旧 core 上机验证，得出"0.8.7 通过了"的假结论 |
| `verify-push-readiness.ps1`（推前四项） | `docs\鸿蒙0.8.7验证执行单.md` 里两处 **真实 LAN 地址** `<LAN_HOST_B>:<PORT>`（CH-B 的真地址） | **推到公开 Gitee 仓库 = 内网拓扑泄露** |

### 规则

1. **一个新写的门禁，在它"挡下过至少一次真实违规"之前，不能算生效** —— 只说"我跑了一次 PASS"，证明不了它能挡人。
2. **报告门禁时，优先报"它挡住了什么"，而不是"它通过了"**：前者是能力证明，后者只是当前状态。
3. **推前门禁必须含"内网地址/凭据"这一类** —— 本项目真实踩到：脚本里抄了通道 IP:端口，自己没觉得是敏感信息（因为它在通道文档里是公开写法）。
4. **同族**：`负向自测证明闸门有判别力`（把缺陷写回去必须 FAIL）、`发布门禁的"拿不到就中止"分支` —— 本条补的是**"门禁的可信度来自它挡住过的真实事件"**。

### 自检问句

「我这个门禁，**挡住过什么**？如果答案是'没挡过任何东西'，那我怎么知道它不是永远 PASS？」

---

## 验证深度：三次"我以为我检查过了"（Jmail 2026-12-14，按价值排序）

同一晚同一维度（**检查了外层、没检查里层**）栽了三次，**第三次是自己重跑发现的**：

| # | 我检查了 | 实际里层 | 值钱程度 | 为什么 |
|---|---|---|---|---|
| 1 | 池"208 条 / 非终态 1"（05:0x 快照） | **210 条 / 非终态 3**（19:41 巡检新增 2 条） | ★★★ | **发布前的数字必须当场重跑**；这次是我自己重跑发现的，不是别人指出 |
| 2 | "设置页 11 项**入口可达**" | 账户管理页里**无按钮**（`deleteAccount` 是 throw 占位，R-20261214-002） | ★★ | **入口可达 ≠ 功能可用**；真机窗口只验了"能不能进去" |
| 3 | "AGENTS.md 文件在、我读过" | 150,818B 被系统**截断到 65,158B**，85KB 从未加载 | ★ | **读了规范 ≠ 规范被加载**；文件在但没生效 |

### 规则

1. **任何"已检查"的结论，必须说明检查到哪一层**：外层（文件在/入口在/命令成功）还是里层（内容对/功能可用/值被加载）。
2. **发布前必须重跑的三类数**：池非终态数、产物哈希、线上回读 —— **一律不用快照**。
3. **真机窗口的判据要穿透两层**：入口可达（dump 有该入口）+ 屏内可用（进去后有什么）。
4. **同族**：`命令被接受 ≠ 目标达成`、`验证替身形状`、`证据口径（真实路径）` —— 本条补的是**"验证深度"这一维度**。
---

## 「两层值不一致」的四形态 —— 判据必须查到**用户实际接触的那一层**（Jmail 2026-12-14，四项目同日各自发现）

### 事实（同一晚，四个项目各栽一次，形态完全同构）

| # | 我改的那一层 | 用户实际接触的那一层 | 发现者 | 后果 |
|---|---|---|---|---|
| 1 | **Rust core**（`.so` 重编） | **HAP 包内的 `.so`** | Jmail（我） | 包内 core 是 12-13 旧件 ⇒ 「壳新 core 旧」，上机验的是旧功能 |
| 2 | **`i18n.js` 的 `dl.win.ver`** | **`download.html` 的 `data-i18n` fallback 文本** | Jmail（我，发布后自查） | 无 JS/首屏/SEO 场景显示 v0.8.5，而运行时显示 v0.8.6 |
| 3 | **`AGENTS.md` 文件内容** | **系统实际加载的 65KB 前缀** | LEAD | 150,818B 被静默截断，85KB 规范从未被读到 |
| 4 | **源代码** | **已发布的 exe 产物** | EasySSH | 代码改了，exe 是旧基线构建的 ⇒ "改了但没生效" |

### 抽象

> **“我看到的那一层” ≠ “用户实际接触的那一层”。**
> 每一层都有一份“看起来应该对”的值：源码里有、i18n 里有、文件里有、代码里有。
> 但**真正生效的是下一层的副本**：包内、HTML fallback、加载后的内存、发布产物。

### 规则

1. **改完必须问到“最外层”**：改 core → 核包内 `.so`（strings）；改 i18n → 核 HTML fallback；改 AGENTS → 核加载字节数；改代码 → 核**发布产物**（不是构建缓存）。
2. **“两层都要改”不够，要判“哪层是用户接触的”**：
   - 有 JS 时 i18n 生效，**无 JS 时 HTML fallback 生效** ⇒ 两层都是用户层，都要对；
   - 打包后的包内文件才是用户层（`entry/libs` 只是输入）⇒ 必须查包内；
   - 加载后的前缀才是代理层（文件大小只是输入）⇒ 必须查体积门禁。
3. **每类资产配一个“外层判据”**（可直接跑）：
   | 资产 | 外层判据 |
   |---|---|
   | 鸿蒙 HAP | `verify-hap-content-binding.ps1`（L1 同源 + L2 strings 命中 + L2 对照） |
   | 官网页面 | 抓线上 HTML 原文，正正则匹配 `data-i18n="键"` 元素的**文本内容**（不是只 grep 键名） |
   | AGENTS.md | `verify-agents-size.ps1`（60,000 预警 / 65,536 失效） |
   | Windows exe | 产物哈希 + 版本资源 + 脱敏复扫（不是看 `target/` 时间戳） |
4. **同族**：`命令被接受 ≠ 目标达成`、`验证深度三层`、`证据口径（真实路径）`、`门禁可信度` —— 本条是它们的**共同根**：**判据的取样点必须落在用户接触层**。

### 自检问句

「我改的这份东西，要经过几层复制/转换才到用户手里？**我真的查了最后一层吗？**」
---

## `--remap-path-prefix` 是 **last-match-wins**，不是"最长前缀优先"（Jmail 2026-12-14 受控实验得出）

### 事实

`RUSTFLAGS` / `.cargo/config.toml` 里可以放多条 `--remap-path-prefix=FROM=TO`。**直觉会以为是"最长 FROM 优先"（像路由表），实测不是。**

受控实验（probe 放在被映射目录内，取 `file!()`，本机 target 与交叉编译行为一致）：

| 组 | 规则（按传入顺序） | 输出 | 结论 |
|---|---|---|---|
| A | 无 remap | `B:\Users\ZhenAn\Documents\...\Jmail\probe1.rs` | 基线 |
| B | 只放长前缀 `...\Jmail=SENTINEL_LONG` | `SENTINEL_LONG\probe1.rs` | 单条生效 |
| C | 长前缀在前 + 短前缀 `B:\Users\ZhenAn=~SHORT` 在后 | `~SHORT\Documents\deepseek-harness\...` | **短赢（后出现者覆盖）** |
| D | 短前缀在前 + 长前缀在后 | `SENTINEL_LONG\probe1.rs` | **长赢（后出现者覆盖）** |

⇒ **后出现的规则覆盖先出现的**（last-match-wins）。

### 真实事故（同一天踩到）

第一版把「最具体」放最前、「最宽」`B:\Users\ZhenAn=~` 放最后，结果：
```
.so 里 \ZhenAn = 0  ✅   B:\Users = 0  ✅
     deepseek-harness = 21 ❌   default-workspace = 21 ❌   .cargo = 404 ❌
样本：~\Documents\deepseek-harness\default-workspace\Jmail\core\crates\jmail-crypto
```
**宽前缀赢 ⇒ 只剩 `~`，中间段全留着。** 而我只看 `ZhenAn=0` 就差点宣布成功 —— **这是「两层值不一致」的又一形态：核了外层，没核中间段**。

### 规则

1. **多条 remap 一律「宽 → 窄」排列**，把**最具体**的前缀放**最后**。
2. **验证方式必须是"跑一次取 `file!()`"**，不能靠推理 —— 三条规则放一起时，谁赢不看长度看顺序。
3. **正/反斜杠两种写法都要写**：Windows 上 rustc 记录源码路径用反斜杠，而 remap 是字面前缀匹配；同时 cargo 在 crate 目录内编本地 crate 时传的是**相对路径**（不匹配任何绝对前缀，属正常）。
4. **验收必须扫"全部禁用词"而不是"最显眼那个"**：用户名消失 ≠ 工作区名消失。
5. **同族**：`两层值不一致（四形态）`、`验证深度（三层）` —— 本条补的是**"规则优先级不能靠直觉，要实测"**。