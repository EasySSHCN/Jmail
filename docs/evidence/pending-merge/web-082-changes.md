# 官网 v0.8.2 内容改造报告（web-082）

> 执行会话：`web-082` 子代理（lead 委派）· 时间：2026-12-12 14:1x–14:3x（Asia/Shanghai）
> 范围：只改 `Jmail/website/`（12 文件）+ 本报告；未做 ssh/scp/部署、未 git 提交/推送、未跑构建；未读、未引用 `reqpool/`。

## 0. 结论

- 官网当前版本口径统一为 **v0.8.2（2026-12-12）**；changelog 补齐 **v0.8.1 + v0.8.2** 两版、**不跳版**；`latest.json` 指向 0.8.2；版本计数由「十二/十一」统一为 **十四**（v0.1.1~v0.8.2 实际 14 版，`cl-entry` 实测 14 条）。
- 顺手修掉两处结构缺陷：changelog 游离 `<section id="v081">`（错位在 `<body>` 之后）、download 页脚三处误插的「版本说明 `<li>`」。
- 全部未知数值一律占位符（4×SHA256、4×SIZE），共 30 处，见 §3。
- v0.8.1 卡片与下载页均已如实标注「本站未部署该版本安装包」。

## 1. 改动文件清单与逐文件改动

| # | 文件 | 改动摘要 |
|---|---|---|
| 1 | `website/changelog.html` | 删游离 section；新增 v0.8.2 / v0.8.1 两张同构卡片；撤 v0.8.0 的 `latest` 标签；title/description/og/twitter/JSON-LD/`cl.sub`/`cl.badge` 全部指向 0.8.2；style.css 戳升 20261218 |
| 2 | `website/download.html` | 三平台卡 → 0.8.2（links `downloads/Jmail-0.8.2*.exe/.apk/.hap`）；meta/OG/JSON-LD → 0.8.2；`certutil`/`shasum` 示例文件名 → 0.8.2；新增「近期版本历史」表（0.8.2 / 0.8.1 / 0.8.0）；删页脚三处误插 blob；style 戳 20261218 |
| 3 | `website/index.html` | JSON-LD → 0.8.2（fileSize/datePublished/downloadUrl）；`data-latest-ver` 兜底 v0.8.2；特性条/平台徽章 → 0.8.2；版本历史预览卡补 0.8.2 + 0.8.1，并把 v0.8.0 卡换成其自身说明；「十一个已发布版本」→ 十四；style 戳 20261218 |
| 4 | `website/update/latest.json` | `version` 0.8.2 / `pub_date` 2026-12-12 / `notes` 诚实版 / `url` …/Jmail-0.8.2.exe / `sha256` `SHA256_PLACEHOLDER_EXE` / `signature` 保持 `""` |
| 5 | `website/assets/site.js` | 真实点击下载链接与文件名 → 0.8.2；`WIN_SHA` → 占位符；徽章文案与三条 toast 默认文案 → 0.8.2 |
| 6 | `website/assets/i18n.js` | zh/hant/en 三语同步：`msg.dlStarted*`、`idx.badge`、`idx.badge.win/android`、`idx.cl.lead`(十四)、`idx.features.lead`、`an.badge`、`dl.status`、`dl.win.desc/ver/btn`、`dl.android.ver/btn`、`dl.harmony.ver`、`cl.title/sub/badge`、`docs.card2.p`(十四)、`docs.qs1.p`、`mn.note.html`、`cp.th5`、`ft.badge`、`ct.s2a`；新增 `an.v082.note` / `an.v081.note` / `an.v080.note` 三键三语。品牌区 `bw-j`/`bw-mail` 未触碰 |
| 7 | `website/features.html` | 状态徽章 → v0.8.2；style 戳 20261218 |
| 8 | `website/docs.html` | 更新日志卡文案 → `v0.1.1 → v0.8.2 十四个已发布版本`；快速上手 → `Jmail-0.8.2.exe（SIZE_PLACEHOLDER_EXE）`；style 戳 20261218 |
| 9 | `website/manual.html` | 「手册对应 v0.7.0」→ v0.8.2；下载步骤文件名 → `Jmail-0.8.2.exe`；style 戳 20261218 |
| 10 | `website/compare.html` | 对比表列头 `Jmail v0.7.0` → `Jmail v0.8.2`；style 戳 20261218 |
| 11 | `website/contributing.html` | 「（如 v0.7.0 正式版）」示例 → v0.8.2；style 戳 20261218 |
| 12 | `website/security.html` | 支持矩阵：当前正式版行 → v0.8.2、上一正式版行 → v0.8.1、「仅历史归档」区间 v0.1.1~v0.5.0 → v0.1.1~v0.8.0；style 戳 20261218 |

未改动页面的 `style.css?v=20261217` 保持原样（404 / admin / agreement / code-of-conduct / feedback / migration / privacy / pro）。

## 2. changelog 卡片事实口径（写卡依据，全部诚实）

**v0.8.2（验证收口版，2026-12-12）**
- ✨ 首条即写「本版功能面零变化、三端行为与 v0.8.1 一致、普通用户不必升级」。
- Android 真机取证：`A0006 UID STORE 4 FLAGS.SILENT (\Seen)` / `A0007 UID STORE 4 FLAGS.SILENT (\Flagged)`；长按→菜单→多选（「已选 1」）；附件条 `附件 · 1` / `mock-attachment.txt` / `512 B` / `另存为`；IDLE 服务常驻 + 服务端 `A0006 IDLE` / `+ idling`，并写明「握手失败真因是测试侧 mock 缺陷，非产品缺陷」。
- 🛠 修复：debug 包专属「明文测试（本地 fixture）」开关因 `ssl` 分支排在 `plainFixture` 之前成为死代码；明确指出开关在 `if (BuildConfig.DEBUG)` 内、release 包不含、用户侧加密行为不变。
- 🔒 工程：设备操作红线脚本、mock IMAP 的 UID 前缀命令 / IDLE / 附件 multipart、离线定位单测。
- ⚠️ 未验证项照实列出：IDLE 29 分钟预算与 ≥4h 连续稳定性未测；阅读页回复/转发/标未读/删除未逐项取证；附件「另存为」落盘成功路径未验；并加一条「不建议为 v0.8.2 升级」。

**v0.8.1（鸿蒙端首次纳入正式发布，2026-12-12）**
- 鸿蒙 HAP 与 exe/APK 同版本（versionCode 10）；NAPI so 在 Windows 宿主重建成功、冷启零 panic；POP3 真实可用（schema v9 新增 `pop3_host`/`port`/`security`，向导放开、标签按 provider 分支）；OAuth2 凭据来源校验（`oauth2:` 前缀，向导拒手填口令）；向导 `imePadding`、Android `contentDescription` 挂可点击节点；core schema v10（HTML 草稿）、跨端备份包、免费额度 UI。
- 未采用上次误插 section 里「HAP 22.83MB」「搜索 p95 362ms→23ms」两项（无归档实值支撑，按占位符纪律不编造）。

## 3. 占位符清单（供主会话一次性替换）

> 命名严格按 brief：`SHA256_PLACEHOLDER_EXE/APK64/APKV7/HAP`、`SIZE_PLACEHOLDER_EXE/APK64/APKV7/HAP`。行号为改后当前行号。

| 文件 | 行 | 占位符 | 含义 / 替换为 |
|---|---|---|---|
| `website/update/latest.json` | 8 | `SHA256_PLACEHOLDER_EXE` | v0.8.2 Windows exe 的 SHA-256（小写 hex，取 `releases/v0.8.2/` 归档实发值） |
| `website/update/latest.json` | 2 | `SHA256_PLACEHOLDER_EXE`（`$comment` 内文字） | 同上，仅说明文字；替换 sha256 后可一并改写该注释 |
| `website/changelog.html` | 43 | `SIZE_PLACEHOLDER_EXE` | JSON-LD `fileSize`（exe 体积，如 `20.66MB`） |
| `website/changelog.html` | 83 | `SIZE_PLACEHOLDER_EXE` / `APK64` / `APKV7` / `HAP` | `cl.badge` 当前版本徽章四端体积 |
| `website/changelog.html` | 94 | `SIZE_PLACEHOLDER_EXE` / `APK64` / `APKV7` / `HAP` | v0.8.2 卡片 `cl-meta` 体积 |
| `website/changelog.html` | 119 | `SHA256_PLACEHOLDER_EXE` / `APK64` / `APKV7` / `HAP` | v0.8.2 卡片 `cl-sha` 四个哈希 |
| `website/changelog.html` | 127 | `SIZE_PLACEHOLDER_EXE` / `APK64` / `APKV7` / `HAP` | v0.8.1 卡片 `cl-meta` 体积 |
| `website/changelog.html` | 146 | `SHA256_PLACEHOLDER_EXE` / `APK64` / `APKV7` / `HAP` | v0.8.1 卡片 `cl-sha` 四个哈希 |
| `website/download.html` | 12 | `SIZE_PLACEHOLDER_EXE` / `APK64` / `APKV7` / `HAP` | `<meta name="description">` 四端体积 |
| `website/download.html` | 35 | `SIZE_PLACEHOLDER_EXE` | JSON-LD `fileSize` |
| `website/download.html` | 72 | `SIZE_PLACEHOLDER_EXE` | 页首版本徽章（`data-i18n="idx.badge"` 静态首绘） |
| `website/download.html` | 85 | `SIZE_PLACEHOLDER_EXE` | Windows 卡描述（`dl.win.desc` 静态首绘） |
| `website/download.html` | 87 | `SHA256_PLACEHOLDER_EXE` | Windows exe SHA-256 公示位 |
| `website/download.html` | 100 | `SHA256_PLACEHOLDER_APK64` | Android arm64 APK SHA-256 |
| `website/download.html` | 101 | `SHA256_PLACEHOLDER_APKV7` | Android armv7 APK SHA-256 |
| `website/download.html` | 103 | `SIZE_PLACEHOLDER_APK64` | arm64 按钮内体积文案（`dl.android.btn` 静态首绘） |
| `website/download.html` | 106 | `SIZE_PLACEHOLDER_APKV7` | armv7 按钮内体积文案（无 i18n 键，纯静态） |
| `website/download.html` | 118 | `SHA256_PLACEHOLDER_HAP` | 鸿蒙 HAP SHA-256 |
| `website/index.html` | 39 | `SIZE_PLACEHOLDER_EXE` | 首页 JSON-LD `fileSize` |
| `website/index.html` | 202 | `SIZE_PLACEHOLDER_EXE` / `APK64` / `APKV7` / `HAP` | 首页 v0.8.2 预览卡 `cl-meta` |
| `website/index.html` | 207 | `SIZE_PLACEHOLDER_EXE` / `APK64` / `HAP` | 首页 v0.8.1 预览卡 `cl-meta` |
| `website/docs.html` | 95 | `SIZE_PLACEHOLDER_EXE` | 快速上手「Jmail-0.8.2.exe（…）」（`docs.qs1.p` 静态首绘） |
| `website/manual.html` | 111 | `SIZE_PLACEHOLDER_EXE` | 手册下载步骤体积（无 i18n 键） |
| `website/assets/i18n.js` | 72 | `SIZE_PLACEHOLDER_EXE` | `idx.badge` ×3 语 |
| `website/assets/i18n.js` | 157 | `SIZE_PLACEHOLDER_EXE` | `dl.win.desc` ×3 语 |
| `website/assets/i18n.js` | 167 | `SIZE_PLACEHOLDER_APK64` | `dl.android.btn` ×3 语 |
| `website/assets/i18n.js` | 289 | `SIZE_PLACEHOLDER_EXE` | `docs.qs1.p` ×3 语 |
| `website/assets/i18n.js` | 484 | `SIZE_PLACEHOLDER_EXE` / `APK64` / `APKV7` / `HAP` | `cl.badge` ×3 语 |
| `website/assets/site.js` | 77 | `SHA256_PLACEHOLDER_EXE` | 下载徽章 `WIN_SHA`（`.slice(0,16)` 显示短哈希） |
| `website/assets/site.js` | 88 | `SIZE_PLACEHOLDER_EXE` | `.dl-sha` 徽章文案体积 |

替换提示：`APK64` = `Jmail-0.8.2-cn-arm64.apk`，`APKV7` = `Jmail-0.8.2-cn-armv7.apk`，`HAP` = `Jmail-0.8.2-harmony-signed.hap`，`EXE` = `Jmail-0.8.2.exe`。同一文件内多次出现需 `replace_all`。另：`website/downloads/` 目前只有 0.8.0 四个产物文件，0.8.2 包体上传与 `SHA256SUMS` 更新属发布流水线职责，不在本次改动内。

## 4. 残留 grep 分类表（`0.7.0` / `0.8.0` / `0.8.1` 全命中逐条定性）

未使用的「遗留」行：**0 条**（全部为历史行 / 必要的「与 v0.8.1 一致」诚实对比说明 / 历史归档链接）。

| 文件:行 | 命中内容（截断） | 分类 | 处置 |
|---|---|---|---|
| changelog.html:45 | JSON-LD `releaseNotes` 提到「与 v0.8.1 完全一致」 | 现势（新写） | 保留：诚实对比 |
| changelog.html:93 | v0.8.2 卡 `cl-tag latest` | 现势（新写） | 保留 |
| changelog.html:98 | 「三端行为与 v0.8.1 完全一致」 | 现势（新写） | 保留：诚实对比 |
| changelog.html:122/125 | `<!-- v0.8.1 -->` / `cl-ver v0.8.1` | 历史行（新增版卡） | 保留 |
| changelog.html:144 | 「取 `releases/v0.8.1/` 归档实发值」 | 历史行（新增版卡） | 保留 |
| changelog.html:146 | v0.8.1 卡下载链接 `Jmail-0.8.1.*` | 历史行（新增版卡） | 保留（站点未部署该包，已在下载页标注） |
| changelog.html:149/152/182 | v0.8.0 卡注释 / `cl-ver` / `cl-sha` | 历史行（既有） | 未改写 |
| changelog.html:185/188/204/206 | v0.7.0 卡注释 / `cl-ver` / 文案 / `cl-sha` | 历史行（既有） | 未改写 |
| download.html:128 | 注释「近期版本历史（0.8.2 / 0.8.1 / 0.8.0）」 | 现势（新写） | 保留 |
| download.html:141 | 「三端行为与 v0.8.1 一致」 | 现势（新写） | 保留 |
| download.html:145/151/154 | 历史表 v0.8.1 / v0.8.0 行与其下载链接 | 历史行（新写表） | 保留 |
| index.html:201/203 | v0.8.2 预览卡 | 现势（新写） | 保留 |
| index.html:206/211/216 | v0.8.1 / v0.8.0 / v0.7.0 预览卡 | 历史行 | v0.8.1/0.8.0 为新写；v0.7.0 未改写 |
| security.html:107/112 | v0.8.1 受支持行 / `v0.1.1 ~ v0.8.0` 归档区间 | 现势（支持矩阵） | 已按 0.8.2 现势更新 |
| assets/i18n.js:219 | `an.v082.note` 提到「与 v0.8.1 一致」 | 现势（新写） | 保留 |
| assets/i18n.js:229 | `cl.v070.sec2` 提到 `releases/v0.7.0/` | 历史行 | 未改写 |
| update/latest.json:2/5 | `$comment` 提及流水线回填 / notes 提及 v0.8.1 对比 | 现势（新写） | 保留 |

「现势文案残留 v0.7.0/0.8.0」复核：`features / docs / manual / compare / contributing / security / index / download / changelog` 全部改为 0.8.2，**0 处遗留**。

## 5. 自检记录

| 检查 | 结果 |
|---|---|
| `git status` 改前 | 工作树仅 6 处他人在改文件（README/android build.gradle/core Cargo/harmony app.json5/windows Cargo.lock+tauri.conf）+ 1 未跟踪 md；`website/` 干净，无冲突 |
| `git status --porcelain -- website` 改后 | 12 个 M，全部在 `website/` 内（`git diff --stat` 224 插入 / 116 删除） |
| `node --check` | `assets/i18n.js` OK、`assets/site.js` OK |
| JSON 合法性 | `update/latest.json` `JSON.parse` OK（version 0.8.2 / pub_date 2026-12-12 / sha256 占位 / signature ""） |
| 全站 JSON-LD | 17 页 `<script type="application/ld+json">` 全 `JSON.parse` 通过（0 失败） |
| 全站内联 `<script>` | 语法编译扫描 0 失败 |
| 标签平衡 | changelog / download / index 三页 div/section/ul/li/table 栈配平，0 错误 0 未闭合 |
| changelog 版本数 | `class="cl-entry"` = **14**（0.1.1,0.1.2,0.1.3,0.1.4,0.1.5,0.2.0,0.3.0,0.4.0,0.5.0,0.6.0,0.7.0,0.8.0,0.8.1,0.8.2），分页脚本按 `main section .cl-entry` 自动纳入，新版卡默认展开 |
| 游离结构 | `id="v081"` 已 0 命中；download 页脚误插 `<li>` 已 0 命中 |
| 编码 | 12 文件均 UTF-8 **无 BOM**；6 个用 .NET 重写的页面替换字符扫描 0，中文完好 |
| 缓存戳 | 改过页面 style/i18n/site 均 `?v=20261218`；未改页面保持 20261217 |
| 品牌红线 | 未新增色值、未改 CSS、`bw-j`/`bw-mail` 拆分未触碰 |
| 越界 | 未改 `website/` 外任何文件（除本报告）；未执行 ssh/scp/部署/git 提交/构建 |

## 6. 挂账与需主会话注意

1. **产物缺失**：`website/downloads/` 无 0.8.2 四个包，下载链接在部署产物前为 404（预期，属发布流水线）。
2. **v0.8.1 从未部署**：下载页已写明「本站未部署该版本安装包」，changelog 卡片保留其下载链接（历史行口径），如需彻底避免 404 可在部署阶段决定是否补包。
3. **既有历史错误（未改写，遵红线）**：`changelog.html:206` v0.7.0 卡片的 exe 链接指向 `Jmail-0.8.0.exe`（应为 0.7.0），属历史行，本次按「历史记录不改写」保留原样，建议单独授权后修。
4. **`an.badge` 键**：当前无页面引用（历史遗留键），已同步为 0.8.2 以免复用时报错口径。
5. 占位符替换后建议复跑：`node --check assets/i18n.js assets/site.js` + 本报告的 JSON-LD 扫描。
