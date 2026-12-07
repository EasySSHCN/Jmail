/* ============================================================
   Jmail 官网 i18n · assets/i18n.js
   职责：① 中/英字典（全站 data-i18n 键）② 语言引擎（zh 默认 / EN 切换）
        ③ localStorage('jmail-lang') 记忆 ④ <html lang> 同步
   约定：页面元素标记 data-i18n（textContent）/ data-i18n-html（innerHTML，
        允许 <strong>/<a>/<code>）/ data-i18n-ph（placeholder）；
        <title data-i18n-doc="键"> 切换标题。
   引擎与 VIP 站 i18n.js 同源复制维护（静态站零构建）。
   ============================================================ */
(function () {
  "use strict";

  var DICT = {
    /* ---------- 全站公共 ---------- */
    "nav.home": { zh: "首页", en: "Home" },
    "nav.download": { zh: "下载", en: "Download" },
    "nav.docs": { zh: "文档", en: "Docs" },
    "nav.feedback": { zh: "反馈", en: "Feedback" },
    "footer.privacy": { zh: "隐私政策", en: "Privacy Policy" },
    "footer.announcement": { zh: "升级公告", en: "Release Notes" },
    "footer.download": { zh: "下载", en: "Download" },
    "footer.feedback": { zh: "反馈与公测报名", en: "Feedback & Beta Signup" },
    "footer.icp": { zh: "ICP 备案号占位", en: "ICP license placeholder" },
    "aria.theme": { zh: "切换深浅主题", en: "Toggle light/dark theme" },
    "aria.lang": { zh: "切换语言", en: "Toggle language" },
    "theme.toDark": { zh: "🌙 深色", en: "🌙 Dark" },
    "theme.toLight": { zh: "☀️ 浅色", en: "☀️ Light" },
    "msg.downloadSoon": { zh: "该平台安装包构建中，正式下载将在公测后开放——欢迎到「反馈」页报名公测。", en: "This installer is still being built; official downloads open after the public beta — sign up on the Feedback page." },
    "msg.comingSoon": { zh: "购买功能将在公测后开放，敬请期待。", en: "Purchases will open after the public beta. Stay tuned." },
    "msg.mailto": { zh: "已唤起邮件客户端（本地预览降级通道）。线上访问时表单将直接加密提交到官网接口。", en: "Your mail app has been opened (local-preview fallback channel). Online, the form submits directly to the site API over an encrypted envelope." },
    "msg.fbSending": { zh: "正在加密提交…", en: "Encrypting and submitting…" },
    "msg.fbOk": { zh: "✅ 已收录（编号 {id}）！反馈进入需求池复核流程（S1 官网反馈 → S2 复审 → 入池）。", en: "✅ Received (ID {id})! Your feedback enters the review pipeline (S1 site feedback → S2 review → pool)." },
    "msg.fbRate": { zh: "⏳ 提交过于频繁：同一 IP 每小时限 5 条、两条间隔 1 分钟，请稍后再试。", en: "⏳ Rate limited: 5 submissions per IP per hour with a 1-minute gap. Please try later." },
    "msg.fbErr": { zh: "❌ 提交失败：{msg}。可稍后重试，或发送邮件至 support@jmail.cn。", en: "❌ Submission failed: {msg}. Try again later, or email support@jmail.cn." },
    "msg.fbShort": { zh: "反馈内容至少 5 个字。", en: "Your message must be at least 5 characters." },
    "msg.fbLong": { zh: "反馈内容最长 2000 字，请精简后提交。", en: "Your message is limited to 2000 characters. Please shorten it." },

    /* ---------- 首页 ---------- */
    "idx.title": { zh: "Jmail · 本地优先的多账户邮件客户端（绿色免安装 · 毫秒级搜索）", en: "Jmail · Local-first multi-account email client (portable · instant search)" },
    "idx.h1": { zh: "邮件，快如闪电", en: "Email, fast as lightning" },
    "idx.sub": { zh: "多账户聚合 · 本地优先 · 绿色免安装", en: "Multi-account · Local-first · Portable, zero install" },
    "idx.cta.download": { zh: "免费下载", en: "Download Free" },
    "idx.cta.docs": { zh: "使用文档", en: "Documentation" },
    "idx.trust1": { zh: "本地优先，邮件在自己手里", en: "Local-first: your mail stays yours" },
    "idx.trust2": { zh: "永不广告", en: "No ads, ever" },
    "idx.trust3": { zh: "不卖数据", en: "No data selling" },
    "idx.trust4": { zh: "邮件不经 Jmail 服务器中转", en: "Mail never touches Jmail's servers" },
    "idx.selling.h2": { zh: "三大卖点", en: "Three things we obsess over" },
    "idx.shot.aria": { zh: "Jmail 软件界面截图", en: "Jmail app screenshot" },
    "idx.shot.caption": { zh: "Jmail v0.1.1 真实界面示例：左栏账户与文件夹、中栏邮件列表、右栏阅读窗——浅色 / 暗色随主题自动切换。", en: "Jmail v0.1.1, real UI: accounts and folders on the left, message list in the middle, reading pane on the right — light / dark follows your theme." },
    "idx.sell1.h3": { zh: "单文件绿色便携", en: "One file, truly portable" },
    "idx.sell1.p": { zh: "一个 exe，U 盘带走，双击即用。零注册表、零残留，放在哪都能跑，可移动盘自动便携。", en: "One exe on your USB drive — double-click and go. No registry, no leftovers; it runs anywhere and goes portable automatically on removable drives." },
    "idx.sell2.h3": { zh: "本地全文搜索毫秒级", en: "Instant local search" },
    "idx.sell2.p": { zh: "10 万封邮件全文搜索 P95 ≤ 100ms，完整离线可用。找一封旧邮件，快得像在自己脑子里想。", en: "Full-text search across 100,000 messages at P95 ≤ 100 ms, fully offline. Finding an old email feels like remembering it." },
    "idx.sell3.h3": { zh: "三端同核心", en: "One core, three platforms" },
    "idx.sell3.p": { zh: "Windows · Android · 鸿蒙同一核心、同一体验。数据模型同源，换机不掉队。永不广告，不卖数据。", en: "Windows · Android · HarmonyOS share one core and one experience. Same data model, seamless device switches. No ads, no data selling." },
    "idx.support": { zh: "支持 QQ / 163 / 126 授权码向导、Gmail / Outlook OAuth、企业自建 IMAP——免费版即可添加多个邮件账户。", en: "QQ / 163 / 126 app-password wizards, Gmail / Outlook OAuth, and self-hosted IMAP are all supported — the free version handles multiple mail accounts." },
    "idx.platforms.h2": { zh: "全平台覆盖", en: "Every platform" },
    "idx.platforms.lead": { zh: "同一核心，三种形态，按你的设备选择。", en: "One core, three shapes — pick your device." },
    "idx.badge.win": { zh: "🪟 Windows · 单文件绿色 exe（≤25MB）", en: "🪟 Windows · single-file portable exe (≤25 MB)" },
    "idx.badge.android": { zh: "🤖 Android · 原生应用", en: "🤖 Android · native app" },
    "idx.badge.harmony": { zh: "🌊 鸿蒙 · HarmonyOS NEXT 原生", en: "🌊 HarmonyOS · NEXT native" },
    "idx.platforms.cta": { zh: "前往下载", en: "Go to downloads" },
    "idx.story.h2": { zh: "我们的故事", en: "Our story" },
    "idx.story.p": { zh: "「捷妹儿」之名——「捷」为快、「妹儿」为亲——诞生于一个朴素的愿望：让邮件回到自己手里。Jmail 住在你的电脑里，也住在你的 U 盘里；你走到哪，它跟到哪。快，是它的天性；安静，是它的教养。它不认识你的密码之外的世界。", en: "The name Jmail — Jié for swift, mèi'er for dear — was born of a simple wish: to put email back into your own hands. Jmail lives on your PC and on your USB stick; it follows you wherever you go. Speed is its nature; quietness, its manners. It knows nothing beyond your own password." },
    "idx.story.cite": { zh: "—— Jmail = 快捷 · 轻盈 · 贴心", en: "— Jmail = swift · light · caring" },
    "idx.faq.h2": { zh: "常见问题", en: "FAQ" },
    "idx.faq1.q": { zh: "Jmail 免费吗？", en: "Is Jmail free?" },
    "idx.faq1.a": { zh: "免费。核心功能免费使用：多账户聚合、本地全文搜索、绿色便携、深浅主题，一个都不少。安全与隐私基线永远免费。", en: "Yes. The core is free: multiple accounts, instant local search, portable single file, light and dark themes — all included. The security and privacy baseline stays free forever." },
    "idx.faq2.q": { zh: "我的邮件数据在哪里？", en: "Where does my mail data live?" },
    "idx.faq2.a": { zh: "在你的设备里。邮件、索引、凭据默认只存本机并加密落盘；除你自己的邮件服务商外，唯一常规出站是 jmail.cn 的更新检查（无设备标识、无 cookie）。无广告、不卖数据、邮件不经 Jmail 服务器中转，详见隐私政策。", en: "On your device. Mail, indexes and credentials stay local and encrypted by default; apart from your own mail provider, the only routine outbound request is the update check to jmail.cn (no device identifiers, no cookies). No ads, no data selling, no server-side relay — see the Privacy Policy." },
    "idx.faq3.q": { zh: "Jmail 和 Foxmail 是什么关系？", en: "Is Jmail related to Foxmail?" },
    "idx.faq3.a": { zh: "没有任何关联。Jmail 是独立开发的全新邮件客户端，传承「免安装、本地存储」的经典使用习惯，并在其上提供毫秒级搜索、三端一致体验与「永不广告」承诺。", en: "No connection at all. Jmail is an independently developed, brand-new email client. It carries forward the classic install-free, local-storage habits — and adds instant search, a consistent three-platform experience and a never-ads promise." },

    /* ---------- 下载页 ---------- */
    "dl.title": { zh: "下载 Jmail · Windows 绿色版 / Android / 鸿蒙", en: "Download Jmail · Windows portable / Android / HarmonyOS" },
    "dl.h1": { zh: "下载 Jmail", en: "Download Jmail" },
    "dl.sub": { zh: "三个平台 · 官网直下 · 每个版本公示 SHA-256", en: "Three platforms · direct from the official site · SHA-256 published for every build" },
    "dl.status": { zh: "🔧 当前状态：安装包构建中 · 公测报名开放（见反馈页）", en: "🔧 Status: installers in build · public beta signup open (see the Feedback page)" },
    "dl.win.h3": { zh: "Windows 绿色版", en: "Windows portable" },
    "dl.harmony.h3": { zh: "鸿蒙 HarmonyOS", en: "HarmonyOS" },
    "dl.win.desc": { zh: "单文件 exe · ≤25MB · 免安装 · 双击即用 · 可放 U 盘", en: "Single exe · ≤25 MB · no install · double-click to run · fits a USB stick" },
    "dl.ver": { zh: "版本：", en: "Version: " },
    "dl.verval": { zh: "v0.1.1（stable）", en: "v0.1.1 (stable)" },
    "dl.sha": { zh: "SHA-256：", en: "SHA-256: " },
    "dl.shapend": { zh: "发布后公示（小写 hex，可复制）", en: "published after release (lowercase hex, copyable)" },
    "dl.win.btn": { zh: "下载 Jmail.exe", en: "Download Jmail.exe" },
    "dl.note": { zh: "安装包构建中 · 公测报名", en: "Installer in build · beta signup open" },
    "dl.android.desc": { zh: "原生应用 · 国内五大商店与 Google Play 上架后商店为主，官网 APK 直下兜底", en: "Native app · store listings lead once available in the major China stores and Google Play; direct APK from this site as the fallback" },
    "dl.android.btn": { zh: "下载 APK", en: "Download APK" },
    "dl.harmony.desc": { zh: "HarmonyOS NEXT 走 AGC 市场；OpenHarmony 提供 HAP sideload 包", en: "HarmonyOS NEXT ships via AppGallery; OpenHarmony gets a sideloadable HAP" },
    "dl.harmony.btn": { zh: "下载 HAP", en: "Download HAP" },
    "dl.antifake.html": { zh: "🔒 防假冒提示：请只从 <strong>jmail.cn</strong> 下载 Jmail。安装包均经代码签名；发现捆绑/假冒包请在<a href=\"feedback.html\">反馈页</a>举报。", en: "🔒 Anti-impersonation notice: download Jmail only from <strong>jmail.cn</strong>. Installers are code-signed; report bundles or fakes on the <a href=\"feedback.html\">Feedback page</a>." },
    "dl.sha.h2": { zh: "SHA-256 校验说明", en: "SHA-256 verification" },
    "dl.sha.lead": { zh: "下载完成后建议校验文件哈希，与下载页公示值比对一致后再运行。", en: "After downloading, verify the file hash against the published value before running it." },
    "dl.sha.win.h3": { zh: "Windows（cmd / PowerShell）", en: "Windows (cmd / PowerShell)" },
    "dl.sha.unix.h3": { zh: "macOS / Linux / 通用", en: "macOS / Linux / universal" },
    "dl.sha.example": { zh: "示例格式：<code class=\"inline\">ab12cd34…（64 位小写 hex）</code>。每个版本的 SHA-256 与签名证书指纹将随发布在下载页与历史版本归档同步公示。", en: "Example format: <code class=\"inline\">ab12cd34… (64 lowercase hex chars)</code>. Each build's SHA-256 and signing-certificate fingerprint are published on the download page and in the release archive." },
    "dl.channel.h2": { zh: "stable / beta 双通道", en: "stable / beta channels" },
    "dl.channel.th1": { zh: "通道", en: "Channel" },
    "dl.channel.th2": { zh: "入口", en: "Where" },
    "dl.channel.th3": { zh: "更新清单", en: "Update feed" },
    "dl.channel.th4": { zh: "说明", en: "Notes" },
    "dl.ch.stable": { zh: "stable 正式", en: "stable" },
    "dl.ch.stable.where": { zh: "本页", en: "This page" },
    "dl.ch.stable.note": { zh: "面向所有用户，版本号无后缀", en: "For everyone; version numbers carry no suffix" },
    "dl.ch.beta": { zh: "beta 内测", en: "beta" },
    "dl.ch.beta.where": { zh: "公测报名获取", en: "Get via beta signup" },
    "dl.ch.beta.note": { zh: "版本号后缀 <code class=\"inline\">-beta.N</code>；内测数据目录与正式版隔离（<code class=\"inline\">--data-dir</code> 区分）", en: "Versions carry a <code class=\"inline\">-beta.N</code> suffix; beta uses an isolated data directory (<code class=\"inline\">--data-dir</code>)" },
    "dl.channel.note.html": { zh: "客户端自更新采用 Ed25519 签名 + SHA-256 + Authenticode 三重校验，任何一步失败即回滚（<code class=\"inline\">jmail.old.exe</code>），详情见<a href=\"docs.html\">文档中心</a>。", en: "The client's self-update runs a triple check — Ed25519 signature + SHA-256 + Authenticode — and rolls back (<code class=\"inline\">jmail.old.exe</code>) if any step fails. See the <a href=\"docs.html\">Docs center</a>." },
    "dl.auto.h2": { zh: "自动检查更新（客户端内完成）", en: "Automatic updates (handled in the client)" },
    "dl.auto.lead": { zh: "已安装的 Jmail 会自动保持最新：无需手动下载覆盖，升级在客户端内完成，全程零注册表、零残留。", en: "Installed copies of Jmail stay current automatically: no manual downloads — updates happen inside the client with zero registry writes and zero leftovers." },
    "dl.auto1.h3": { zh: "🔍 自动检查", en: "🔍 Automatic checks" },
    "dl.auto1.p": { zh: "启动约 30 秒后进行首次检查，之后按复查周期自动检查——默认每 24 小时一次，间隔可在「设置 → 常用」自定义；也可随时在「设置 → 常用」手动「检查更新」。检查仅向 <code class=\"inline\">https://jmail.cn/update/latest.json</code> 发送一次 GET 请求——不带 cookie、不带任何设备标识（抓包可验证）。", en: "The first check runs about 30 seconds after launch, then automatically on the recheck interval — every 24 hours by default, adjustable in Settings → General; you can also check manually anytime in Settings → General. The check sends a single GET to <code class=\"inline\">https://jmail.cn/update/latest.json</code> — no cookies, no device identifiers (verifiable by packet capture)." },
    "dl.auto2.h3": { zh: "🛡️ 三重校验", en: "🛡️ Triple verification" },
    "dl.auto2.p": { zh: "发现新版本后自动下载更新包，依次通过 <strong>Ed25519 签名验签 → SHA-256 比对 → Authenticode 代码签名校验</strong> 才会安装；任何一步失败即删除暂存并通知，绝不安装来源不明的包。", en: "When a new version is found, the package downloads automatically and installs only after passing <strong>Ed25519 signature verification → SHA-256 comparison → Authenticode code-signing check</strong>. Any failure deletes the staging file and notifies you — packages of unknown origin are never installed." },
    "dl.auto3.h3": { zh: "↩️ 可回滚", en: "↩️ Rollback ready" },
    "dl.auto3.p": { zh: "升级采用「重命名替换」：旧版保留为 <code class=\"inline\">jmail.old.exe</code>，新版启动异常可自动还原；也可在「设置 → 关于」手动「回滚到上一版」。低于 <code class=\"inline\">min_version</code> 的安全版本会被强制更新（不可跳过）。", en: "Upgrades replace by renaming: the previous build is kept as <code class=\"inline\">jmail.old.exe</code> and restores automatically if the new one misbehaves; you can also roll back manually in Settings → About. Security releases below <code class=\"inline\">min_version</code> update forcefully (cannot be skipped)." },
    "dl.auto.note.html": { zh: "不想自动检查？设置页可关闭自动检查（改为仅手动）或选择「仅检查不下载」；内网环境同样只影响本机行为，检查请求仍不含任何标识。每个版本的新增与修复内容见<a href=\"announcement.html\">升级公告</a>。", en: "Prefer manual? Settings can disable automatic checks (manual only) or choose \"check but don't download\"; on intranets this only affects local behavior and the check still carries no identifiers. What each build adds and fixes is on the <a href=\"announcement.html\">Release Notes</a> page." },
    "dl.history.h2": { zh: "历史版本归档", en: "Release archive" },
    "dl.history.lead": { zh: "stable 全量保留；公测期保留最近 10 个版本，与 CI 发布产物同源同哈希（禁止二次打包）。", en: "stable builds are kept in full; during the beta the latest 10 builds are kept — same source and hashes as the CI artifacts (no re-packaging)." },
    "dl.history.note": { zh: "📋 历史版本列表占位：首个正式版发布后，此处将按版本倒序列出各平台安装包与 SHA256SUMS 归档。", en: "📋 Placeholder: after the first stable release, this area will list per-platform installers and SHA256SUMS archives, newest first." },

    /* ---------- 文档页 ---------- */
    "docs.title": { zh: "文档中心 · Jmail", en: "Documentation · Jmail" },
    "docs.h1": { zh: "文档中心", en: "Documentation" },
    "docs.sub": { zh: "上手 5 分钟，用得安心一辈子", en: "Up and running in 5 minutes; comfortable for years" },
    "docs.card1.h3": { zh: "使用手册", en: "User Guide" },
    "docs.card1.p": { zh: "快速上手：QQ / 163 / 126 授权码向导、Gmail / Outlook OAuth 添加账户；聚合收件箱与会话视图；快捷键四套预设（Jmail / Gmail / Outlook / Foxmail 风格）；便携模式与主密码。", en: "Get started fast: QQ / 163 / 126 app-password wizards, Gmail / Outlook OAuth setup; unified inbox and conversation view; four keyboard-shortcut presets (Jmail / Gmail / Outlook / Foxmail styles); portable mode and master password." },
    "docs.go.placeholder": { zh: "前往（占位）→", en: "Open (placeholder) →" },
    "docs.card2.h3": { zh: "更新日志", en: "Changelog" },
    "docs.card2.p": { zh: "每个版本的变更说明、修复清单与已知问题；含 beta 通道变更记录。", en: "What changed in every build: fixes and known issues, including beta-channel notes." },
    "docs.card3.h3": { zh: "隐私政策", en: "Privacy Policy" },
    "docs.card3.p": { zh: "数据清单逐类说明：邮件数据仅存本机、凭据系统级加密、崩溃上报 opt-in 默认关。", en: "Data inventories item by item: mail stays on-device, credentials encrypted at OS level, crash reporting opt-in and off by default." },
    "docs.go": { zh: "前往 →", en: "Open →" },
    "docs.card4.h3": { zh: "安全白皮书", en: "Security Whitepaper" },
    "docs.card4.p": { zh: "TLS 强校验、SQLCipher + 附件加密、自更新三重校验（Ed25519 + SHA-256 + Authenticode）、漏洞报告渠道。", en: "Strict TLS, SQLCipher plus per-file attachment encryption, triple-verified self-updates (Ed25519 + SHA-256 + Authenticode), and a vulnerability reporting channel." },
    "docs.cover.h2": { zh: "文档将覆盖", en: "What the docs will cover" },
    "docs.cover.list.html": { zh: "✓ 添加邮箱账户（授权码 / OAuth 图文步骤）　✓ 快捷键与命令面板　✓ 便携模式与 U 盘使用<br>✓ SmartScreen 弹窗处理与杀软误报申诉　✓ 更新与回滚说明（jmail.old.exe）　✓ Foxmail/Outlook/Thunderbird 迁移指引（M4）", en: "✓ Adding mail accounts (app-password / OAuth walkthroughs)　✓ Shortcuts and the command palette　✓ Portable mode on USB drives<br>✓ Handling SmartScreen prompts and antivirus false positives　✓ Updates and rollback (jmail.old.exe)　✓ Migration from Foxmail/Outlook/Thunderbird (M4)" },
    "docs.oss.h2": { zh: "开源与社区", en: "Open source & community" },
    "docs.oss.p.html": { zh: "GitHub 仓库（占位）：<a href=\"#\" data-download>github.com/&lt;仓库地址占位&gt;</a> —— Issues 与 Discussions 将随公测开放。", en: "GitHub repository (placeholder): <a href=\"#\" data-download>github.com/&lt;repo placeholder&gt;</a> — Issues and Discussions open with the public beta." },
    "docs.oss.note": { zh: "WebView2 运行时指引与离线包（Windows 老系统）：将随首个 Windows 正式版发布于独立页面。", en: "WebView2 runtime guidance and an offline installer (for older Windows): a dedicated page shipping with the first stable Windows release." },

    /* ---------- 反馈页 ---------- */
    "fb.title": { zh: "反馈与公测报名 · Jmail", en: "Feedback & Beta Signup · Jmail" },
    "fb.h1": { zh: "反馈与公测报名", en: "Feedback & Beta Signup" },
    "fb.lead": { zh: "你的每一条反馈都会被认真对待：反馈收集后 ≤72 小时进入复核，通过后登记入需求池并全程可追溯。", en: "Every piece of feedback is taken seriously: review starts within 72 hours; accepted items enter the requirements pool with a full audit trail." },
    "fb.nick": { zh: "昵称", en: "Nickname" },
    "fb.nick.ph": { zh: "怎么称呼你（可留空）", en: "What should we call you? (optional)" },
    "fb.mail.html": { zh: "邮箱 <span class=\"opt\">（选填，用于回访）</span>", en: "Email <span class=\"opt\">(optional, for follow-up)</span>" },
    "fb.mail.note": { zh: "仅用于回访你的反馈，不用于营销；无邮箱则无法逐条回复。", en: "Used only to follow up on your feedback, never for marketing; without an email we cannot reply individually." },
    "fb.type": { zh: "反馈类型", en: "Feedback type" },
    "fb.opt1": { zh: "功能建议", en: "Feature request" },
    "fb.opt2": { zh: "缺陷", en: "Bug" },
    "fb.opt3": { zh: "兼容问题", en: "Compatibility issue" },
    "fb.body": { zh: "反馈内容", en: "Your message" },
    "fb.body.ph": { zh: "请描述：期望的功能 / 复现步骤 / 所用邮箱服务商与系统环境。", en: "Please describe: the feature you want / steps to reproduce / your mail provider and system environment." },
    "fb.body.note": { zh: "表单不自动采集设备指纹或诊断数据；如需附诊断包，请先在客户端「导出诊断包」，再粘贴其摘要。", en: "This form never collects device fingerprints or diagnostics; to attach a diagnostics package, export it in the client first and paste its summary here." },
    "fb.submit": { zh: "提交反馈", en: "Submit feedback" },
    "fb.submit.note.html": { zh: "📮 提交经加密信封直送官网接口（<code class=\"inline\">api/feedback/submit.php</code>），成功即显示「已收录」并生成编号（fb-时间-随机码），随后进入需求池复核流程（S1 官网反馈 → S2 复审 → 入池），全链可追溯。同一 IP 每小时限 5 条。", en: "📮 Submissions go straight to the site API (<code class=\"inline\">api/feedback/submit.php</code>) in an encrypted envelope; success shows \"Received\" with an ID (fb-time-random), then the review pipeline (S1 site feedback → S2 review → pool), fully traceable. Rate limit: 5 per IP per hour." },
    "fb.beta.note": { zh: "🧪 想尝鲜？在内容里写「报名公测」即可加入内测名单（beta 与正式版数据目录隔离）。", en: "🧪 Want early builds? Include \"beta signup\" in your message to join the beta list (beta and stable use isolated data directories)." },

    /* ---------- 隐私政策 ---------- */
    "pv.title": { zh: "隐私政策 · Jmail（v1.0）", en: "Privacy Policy · Jmail (v1.0)" },
    "pv.h1": { zh: "隐私政策", en: "Privacy Policy" },
    "pv.meta.html": { zh: "版本：v1.0 · 生效日期：<!-- 生效日期占位：待法务复核后替换 --><span>【生效日期占位】</span> · 历史版本永久存档于 <code class=\"inline\">/privacy/v1.0/</code>", en: "Version: v1.0 · Effective date: <!-- placeholder, pending legal review --><span>【effective date placeholder】</span> · Historic versions permanently archived under <code class=\"inline\">/privacy/v1.0/</code>" },
    "pv.lead.html": { zh: "Jmail 以「本地优先」为产品底线。本政策说明我们对每一类数据的处理方式；核心承诺一句话——<strong>邮件是你的，只存在你的设备里。</strong>", en: "Jmail draws the line at \"local-first\". This policy explains how every category of data is handled; the core promise in one sentence — <strong>your mail is yours and lives only on your devices.</strong>" },
    "pv.pledge.h2": { zh: "一、四条基本承诺", en: "1. Four basic commitments" },
    "pv.pledge1": { zh: "无广告", en: "No ads" },
    "pv.pledge2": { zh: "不出售邮件数据", en: "No selling of mail data" },
    "pv.pledge3": { zh: "邮件不经 Jmail 服务器中转", en: "No relay through Jmail servers" },
    "pv.pledge4": { zh: "无行为遥测", en: "No behavioral telemetry" },
    "pv.pledge.note": { zh: "除你自己的邮件服务商（收发同步）外，客户端唯一常规出站是 jmail.cn 的更新检查；该请求不携带任何设备标识与 cookie。", en: "Apart from your own mail provider (send/receive sync), the client's only routine outbound call is the jmail.cn update check; it carries no device identifiers and no cookies." },
    "pv.inventory.h2": { zh: "二、数据清单（逐类说明）", en: "2. Data inventory (category by category)" },
    "pv.th1": { zh: "数据类别", en: "Category" },
    "pv.th2": { zh: "存放位置", en: "Where it lives" },
    "pv.th3": { zh: "保护方式", en: "How it's protected" },
    "pv.th4": { zh: "是否出站", en: "Leaves the device?" },
    "pv.r1c1": { zh: "邮件正文 / 附件 / 索引", en: "Mail bodies / attachments / index" },
    "pv.r1c2.html": { zh: "仅存本机（<code class=\"inline\">jmail.db</code> + 附件目录）", en: "On-device only (<code class=\"inline\">jmail.db</code> + attachment folders)" },
    "pv.r1c3": { zh: "数据库加密 + 附件逐文件加密落盘", en: "Encrypted database + per-file attachment encryption" },
    "pv.r1c4": { zh: "仅同步收发，目的地为你自己的邮件服务商", en: "Send/receive sync only, to your own mail provider" },
    "pv.r2c1": { zh: "账户凭据 / 授权码", en: "Account credentials / app passwords" },
    "pv.r2c2.html": { zh: "本机 <code class=\"inline\">secrets.enc</code>", en: "On-device <code class=\"inline\">secrets.enc</code>" },
    "pv.r2c3.html": { zh: "<strong>系统级加密</strong>：Windows DPAPI / Android Keystore / 鸿蒙 Asset Store；便携模式主密码", en: "<strong>OS-level encryption</strong>: Windows DPAPI / Android Keystore / HarmonyOS Asset Store; portable master password" },
    "pv.r2c4": { zh: "零出站", en: "Never" },
    "pv.r3c1": { zh: "OAuth 访问/刷新令牌", en: "OAuth access / refresh tokens" },
    "pv.r3c2": { zh: "本机密钥库", en: "On-device keystore" },
    "pv.r3c3": { zh: "同上系统级加密", en: "OS-level encryption, as above" },
    "pv.r3c4": { zh: "仅令牌交换（Google / Microsoft）", en: "Token exchange only (Google / Microsoft)" },
    "pv.r4c1": { zh: "运行日志", en: "Runtime logs" },
    "pv.r4c2": { zh: "本机日志目录", en: "On-device log folder" },
    "pv.r4c3": { zh: "分文件保存，邮箱地址 / IP 自动脱敏", en: "Per-file storage; email addresses / IPs auto-redacted" },
    "pv.r4c4": { zh: "零出站", en: "Never" },
    "pv.r5c1": { zh: "更新检查", en: "Update check" },
    "pv.r5c2": { zh: "内存", en: "In memory" },
    "pv.r5c3": { zh: "无设备标识、无 cookie", en: "No device identifiers, no cookies" },
    "pv.r5c4": { zh: "GET 更新清单 → jmail.cn", en: "GET the update feed → jmail.cn" },
    "pv.r6c1": { zh: "推送（移动端可选）", en: "Push (mobile, optional)" },
    "pv.r6c3.html": { zh: "<strong>opt-in 默认关</strong>；中继零邮件内容，仅「账户 X 有变化」唤醒信号", en: "<strong>Opt-in, off by default</strong>; the relay carries zero mail content — only an \"account changed\" wake signal" },
    "pv.r6c4": { zh: "仅在用户主动开启后", en: "Only after you enable it" },
    "pv.r7c1": { zh: "崩溃统计", en: "Crash statistics" },
    "pv.r7c3.html": { zh: "<strong>opt-in 默认关</strong>，无同意不上传一字节；匿名安装 ID，地址脱敏", en: "<strong>Opt-in, off by default</strong> — without consent not one byte uploads; anonymous install ID, addresses redacted" },
    "pv.r7c4": { zh: "仅在用户主动开启后 → jmail.cn 自建接收端", en: "Only after you enable it → Jmail's own collector" },
    "pv.r8c1": { zh: "行为遥测 / 广告数据", en: "Behavioral telemetry / ad data" },
    "pv.r8c2": { zh: "不存在", en: "Does not exist" },
    "pv.r8c3": { zh: "本承诺写入隐私政策", en: "This commitment is part of the policy" },
    "pv.inventory.note": { zh: "以上清单口径与客户端实际实现一致（协议与安全规范之隐私数据清单）。", en: "This inventory matches the client's actual implementation (privacy data inventory in the protocol & security spec)." },
    "pv.third.h2": { zh: "三、第三方共享", en: "3. Third-party sharing" },
    "pv.third.p": { zh: "默认无第三方数据共享。仅在以下情形涉及第三方，且不涉及你的邮件内容：", en: "No third-party data sharing by default. Third parties appear only in the cases below, and never touch your mail content:" },
    "pv.third.b1": { zh: "厂商推送 SDK（国内移动端，opt-in）", en: "Vendor push SDKs (China Android, opt-in)" },
    "pv.third.b2": { zh: "Google FCM（Play 版，opt-in）", en: "Google FCM (Play build, opt-in)" },
    "pv.third.b3": { zh: "华为 Push Kit（鸿蒙，opt-in）", en: "Huawei Push Kit (HarmonyOS, opt-in)" },
    "pv.third.b4": { zh: "WebView2 运行时（Windows 本机渲染组件）", en: "WebView2 runtime (Windows local rendering component)" },
    "pv.third.note": { zh: "增值服务（如未来上线）的数据边界将以正式公告与本政策更新为准。", en: "Data boundaries for future paid services will be defined by their official announcements and updates to this policy." },
    "pv.diag.h2": { zh: "四、诊断数据不传第三方", en: "4. Diagnostics never go to third parties" },
    "pv.diag.p.html": { zh: "诊断包由你从客户端「导出诊断包」主动生成并自行附上（反馈表单不自动采集）；崩溃数据仅送往 Jmail 自建接收端，<strong>不传输、不共享给任何第三方</strong>，保留期不超过 90 天，并可在客户端「清除全部崩溃数据」联动服务端删除。", en: "Diagnostics packages are generated by you via \"Export diagnostics\" in the client and attached by you (the feedback form never auto-collects); crash data goes only to Jmail's own collector, is <strong>never transmitted or shared with any third party</strong>, is retained at most 90 days, and can be deleted server-side together via the client's \"Clear all crash data\"." },
    "pv.rights.h2": { zh: "五、你的权利", en: "5. Your rights" },
    "pv.rights.p": { zh: "✅ 一键导出全部邮件为 EML / MBOX　✅ 删除本地全部数据（卸载即净）　✅ 随时关闭崩溃上报与推送", en: "✅ Export all mail to EML / MBOX in one click　✅ Delete all local data (uninstall = clean)　✅ Turn off crash reporting and push anytime" },
    "pv.change.h2": { zh: "六、政策变更", en: "6. Policy changes" },
    "pv.change.p": { zh: "重大变更经法务复核后版本号 +1 并在此公示，历史版本永久存档可回溯；应用内将在下次启动时提示重大变更。", en: "Material changes are legally reviewed, bump the version by +1 and are published here; historic versions stay permanently retrievable, and the app flags material changes at next launch." },

    /* ---------- 升级公告 ---------- */
    "an.title": { zh: "升级公告 · Jmail 版本更新日志", en: "Release Notes · Jmail changelog" },
    "an.h1": { zh: "升级公告", en: "Release Notes" },
    "an.sub": { zh: "每个版本做了什么 · 修了什么 · 与客户端自动更新同步公示", en: "What each build adds and fixes · published in sync with the client's auto-update" },
    "an.badge": { zh: "📌 当前 stable：v0.1.1 · 发布日期占位（以 CI 签名清单 pub_date 为准）", en: "📌 Current stable: v0.1.1 · release date placeholder (per the CI signed manifest pub_date)" },
    "an.hero.note.html": { zh: "已安装用户无需手动操作：客户端会自动检查并升级（<a href=\"download.html\">自动更新说明</a>）。本页与 <code class=\"inline\">update/latest.json</code> 清单同源发布。", en: "Installed users need do nothing: the client checks and updates itself (<a href=\"download.html\">how auto-update works</a>). This page publishes from the same source as the <code class=\"inline\">update/latest.json</code> manifest." },
    "an.v.html": { zh: "v0.1.1<span class=\"muted\" style=\"font-size:16px;font-weight:400;\">（发布日期：<code class=\"inline\">&lt;发布日期占位&gt;</code>）</span>", en: "v0.1.1<span class=\"muted\" style=\"font-size:16px;font-weight:400;\"> (release date: <code class=\"inline\">&lt;release date placeholder&gt;</code>)</span>" },
    "an.added": { zh: "✨ 新增", en: "✨ Added" },
    "an.fixed": { zh: "🛠 修复", en: "🛠 Fixed" },
    "an.sec": { zh: "🔒 安全", en: "🔒 Security" },
    "an.li.add1": { zh: "&lt;新增功能 1 占位：一句话描述&gt;", en: "&lt;Added feature 1 placeholder: one line&gt;" },
    "an.li.add2": { zh: "&lt;新增功能 2 占位：一句话描述&gt;", en: "&lt;Added feature 2 placeholder: one line&gt;" },
    "an.li.fix1": { zh: "&lt;修复问题 1 占位：现象 → 原因 → 影响&gt;", en: "&lt;Fixed issue 1 placeholder: symptom → cause → impact&gt;" },
    "an.li.fix2": { zh: "&lt;修复问题 2 占位&gt;", en: "&lt;Fixed issue 2 placeholder&gt;" },
    "an.li.sec1": { zh: "&lt;安全修复/加固项占位（如有）&gt;", en: "&lt;Security fix / hardening placeholder (if any)&gt;" },
    "an.dl.h3": { zh: "⬇️ 下载与校验", en: "⬇️ Downloads & verification" },
    "an.th1": { zh: "平台", en: "Platform" },
    "an.th2": { zh: "下载链接", en: "Download" },
    "an.row1": { zh: "Windows 绿色版 exe", en: "Windows portable exe" },
    "an.row1sha": { zh: "&lt;更新包SHA256-小写hex-占位（以清单 sha256 为准）&gt;", en: "&lt;update package SHA-256 lowercase hex placeholder (per manifest sha256)&gt;" },
    "an.row2": { zh: "Android APK", en: "Android APK" },
    "an.row2link": { zh: "&lt;APK 下载链接占位：商店上架后以商店为准&gt;", en: "&lt;APK link placeholder: prefer store listings once available&gt;" },
    "an.row2sha": { zh: "&lt;SHA256 占位&gt;", en: "&lt;SHA-256 placeholder&gt;" },
    "an.row3": { zh: "鸿蒙 HAP", en: "HarmonyOS HAP" },
    "an.row3link": { zh: "&lt;HAP 下载链接占位：AGC 商店 + sideload 兜底&gt;", en: "&lt;HAP link placeholder: AppGallery + sideload fallback&gt;" },
    "an.row3sha": { zh: "&lt;SHA256 占位&gt;", en: "&lt;SHA-256 placeholder&gt;" },
    "an.dl.note.html": { zh: "校验方法见<a href=\"download.html\">下载页 SHA-256 校验说明</a>；更新包另附 minisign Ed25519 清单签名与 Authenticode 代码签名，客户端安装前自动完成三重校验。", en: "Verification steps are on the <a href=\"download.html\">download page</a>; update packages also carry a minisign Ed25519 manifest signature and Authenticode code signing — the client completes the triple check before installing." },
    "an.history.h2": { zh: "历史公告", en: "Historic releases" },
    "an.history.p": { zh: "📋 历史版本公告占位：v0.1.0 及更早版本为内部里程碑版本，未公开发布；正式公测起每个 stable / beta 版本在此按倒序追加一条与上方同构的日志块。", en: "📋 Placeholder: v0.1.0 and earlier were internal milestones, never publicly released; from the public beta on, every stable / beta build appends a matching changelog block here, newest first." },

    /* ---------- 404 ---------- */
    "nf.title": { zh: "页面未找到（404） · Jmail", en: "Page not found (404) · Jmail" },
    "nf.lead": { zh: "这封邮件……不是，这个页面不存在。", en: "This email… rather — this page does not exist." },
    "nf.home": { zh: "返回首页", en: "Back to home" },
    "nf.download": { zh: "前往下载", en: "Get the download" },

    /* ---------- pro.html 孤儿占位页 ---------- */
    "pro.title": { zh: "Jmail · 页面调整中", en: "Jmail · Page under adjustment" },
    "pro.h1": { zh: "页面调整中", en: "Page under adjustment" },
    "pro.line": { zh: "本页面内容正在调整，暂时停用。", en: "This page is being reworked and is temporarily unavailable." },
    "pro.back": { zh: "返回 Jmail 首页", en: "Back to the Jmail home page" }
  };

  /* ---------- 引擎 ---------- */
  function current() {
    try { return localStorage.getItem("jmail-lang") === "en" ? "en" : "zh"; } catch (e) { return "zh"; }
  }
  function t(key) {
    var e = DICT[key];
    if (!e) return null;
    var lang = current();
    return e[lang] != null ? e[lang] : e.zh;
  }
  function apply() {
    var lang = current();
    document.documentElement.lang = lang === "en" ? "en" : "zh-CN";
    var i, n, v;
    n = document.querySelectorAll("[data-i18n]");
    for (i = 0; i < n.length; i++) { v = t(n[i].getAttribute("data-i18n")); if (v != null) n[i].textContent = v; }
    n = document.querySelectorAll("[data-i18n-html]");
    for (i = 0; i < n.length; i++) { v = t(n[i].getAttribute("data-i18n-html")); if (v != null) n[i].innerHTML = v; }
    n = document.querySelectorAll("[data-i18n-ph]");
    for (i = 0; i < n.length; i++) { v = t(n[i].getAttribute("data-i18n-ph")); if (v != null) n[i].setAttribute("placeholder", v); }
    n = document.querySelector("title[data-i18n-doc]");
    if (n) { v = t(n.getAttribute("data-i18n-doc")); if (v) document.title = v; }
    window.JM_T = t;
    window.JM_LANG = lang;
    updateBtn();
  }
  function updateBtn() {
    var btn = document.getElementById("lang-toggle");
    if (btn) btn.textContent = current() === "en" ? "中文" : "EN";
  }
  function init() {
    var btn = document.getElementById("lang-toggle");
    if (btn) {
      btn.addEventListener("click", function () {
        var next = current() === "en" ? "zh" : "en";
        try { localStorage.setItem("jmail-lang", next); } catch (e) { /* file:// 隐私模式忽略 */ }
        apply();
        if (typeof window.JM_ONLANGCHANGE === "function") { try { window.JM_ONLANGCHANGE(); } catch (e) { /* 忽略 */ } }
      });
    }
    apply();
  }
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
})();
