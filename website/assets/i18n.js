/* ============================================================
   Jmail 官网 i18n · assets/i18n.js（M1-W37 三语版：简 / 繁 / EN）
   职责：① 简/繁/英字典（全站 data-i18n 键）② 语言引擎（zh 默认，
         zh→hant→en 循环切换）③ localStorage('jmail-lang') 记忆
         ④ <html lang> 同步（zh-CN / zh-Hant / en）
   约定：页面元素标记 data-i18n（textContent）/ data-i18n-html（innerHTML，
        允许 <strong>/<a>/<code>）/ data-i18n-ph（placeholder）；
        <title data-i18n-doc="键"> 切换标题。
   品牌红线（AGENTS.md §3-8）：页头「Jmail」bw-j/bw-mail 拆分不得被
   i18n 覆盖——品牌字符不挂任何 data-i18n。
   引擎与 VIP 站 i18n.js 同源结构维护（静态站零构建）。
   ============================================================ */
(function () {
  "use strict";

  var DICT = {
    /* ---------- 全站公共 ---------- */
    "nav.home": { zh: "首页", hant: "首頁", en: "Home" },
    "nav.download": { zh: "下载", hant: "下載", en: "Download" },
    "nav.announcement": { zh: "公告", hant: "公告", en: "Changelog" },
    "nav.docs": { zh: "文档", hant: "文檔", en: "Docs" },
    "nav.pro": { zh: "Pro", hant: "Pro", en: "Pro" },
    "nav.feedback": { zh: "反馈", hant: "反饋", en: "Feedback" },
    "footer.privacy": { zh: "隐私政策", hant: "隱私政策", en: "Privacy Policy" },
    "footer.announcement": { zh: "升级公告", hant: "升級公告", en: "Release Notes" },
    "footer.download": { zh: "下载", hant: "下載", en: "Download" },
    "footer.feedback": { zh: "反馈与公测报名", hant: "反饋與公測報名", en: "Feedback & Beta Signup" },
    "footer.icp": { zh: "ICP 备案号占位", hant: "ICP 備案號佔位", en: "ICP license placeholder" },
    "footer.brand.desc": { zh: "Jmail（捷妹儿）——多账户聚合、本地优先的邮件客户端。单文件绿色免安装，邮件只存在你自己的设备里。", hant: "Jmail（捷妹兒）——多帳戶聚合、本地優先的郵件用戶端。單檔案綠色免安裝，郵件只存在你自己的裝置裡。", en: "Jmail — a local-first, multi-account email client. One portable file, no install; your mail lives only on your own devices." },
    "footer.col.product": { zh: "产品", hant: "產品", en: "Product" },
    "footer.col.resources": { zh: "资源", hant: "資源", en: "Resources" },
    "footer.col.community": { zh: "社区", hant: "社區", en: "Community" },
    "footer.col.docs": { zh: "文档中心", hant: "文檔中心", en: "Documentation" },
    "footer.col.faq": { zh: "常见问题", hant: "常見問題", en: "FAQ" },
    "footer.col.pro": { zh: "Pro 方案", hant: "Pro 方案", en: "Pro plans" },
    "footer.col.github": { zh: "GitHub 仓库", hant: "GitHub 倉庫", en: "GitHub repository" },
    "footer.col.gitee": { zh: "Gitee 仓库", hant: "Gitee 倉庫", en: "Gitee repository" },
    "footer.col.release": { zh: "Release 下载", hant: "Release 下載", en: "Release downloads" },
    "footer.friends": { zh: "友情链接", hant: "友情連結", en: "Friends" },
    "footer.copyright": { zh: "© 2026 Jmail · 本页与 update/latest.json 清单同源发布", hant: "© 2026 Jmail · 本頁與 update/latest.json 清單同源發布", en: "© 2026 Jmail · published from the same source as update/latest.json" },
    "aria.theme": { zh: "切换深浅主题", hant: "切換深淺主題", en: "Toggle light/dark theme" },
    "aria.lang": { zh: "切换语言", hant: "切換語言", en: "Toggle language" },
    "theme.toDark": { zh: "🌙 深色", hant: "🌙 深色", en: "🌙 Dark" },
    "theme.toLight": { zh: "☀️ 浅色", hant: "☀️ 淺色", en: "☀️ Light" },
    "msg.downloadSoon": { zh: "该平台安装包仍在筹备——欢迎到「反馈」页报名移动端公测。", hant: "該平台安裝包仍在籌備——歡迎到「反饋」頁報名行動端公測。", en: "This installer is still in preparation — sign up for the mobile beta on the Feedback page." },
    "msg.comingSoon": { zh: "购买功能将在公测后开放，敬请期待。", hant: "購買功能將在公測後開放，敬請期待。", en: "Purchases will open after the public beta. Stay tuned." },
    "msg.dlStarted": { zh: "下载已开始：Jmail-0.1.5.exe（公测版）。首次运行 SmartScreen 提示选「仍要运行」。", hant: "下載已開始：Jmail-0.1.5.exe（公測版）。首次執行 SmartScreen 提示選「仍要執行」。", en: "Download started: Jmail-0.1.5.exe (public beta). On first run, choose \"Run anyway\" at the SmartScreen prompt." },
    "msg.mailto": { zh: "已唤起邮件客户端（本地预览降级通道）。线上访问时表单将直接加密提交到官网接口。", hant: "已喚起郵件用戶端（本地預覽降級通道）。線上存取時表單將直接加密提交到官網介面。", en: "Your mail app has been opened (local-preview fallback channel). Online, the form submits directly to the site API over an encrypted envelope." },
    "msg.fbSending": { zh: "正在加密提交…", hant: "正在加密提交…", en: "Encrypting and submitting…" },
    "msg.fbOk": { zh: "✅ 已收录（编号 {id}）！反馈进入需求池复核流程（S1 官网反馈 → S2 复审 → 入池）。", hant: "✅ 已收錄（編號 {id}）！反饋進入需求池複核流程（S1 官網反饋 → S2 複審 → 入池）。", en: "✅ Received (ID {id})! Your feedback enters the review pipeline (S1 site feedback → S2 review → pool)." },
    "msg.fbRate": { zh: "⏳ 提交过于频繁：同一 IP 每小时限 5 条、两条间隔 1 分钟，请稍后再试。", hant: "⏳ 提交過於頻繁：同一 IP 每小時限 5 條、兩條間隔 1 分鐘，請稍後再試。", en: "⏳ Rate limited: 5 submissions per IP per hour with a 1-minute gap. Please try later." },
    "msg.fbErr": { zh: "❌ 提交失败：{msg}。可稍后重试，或发送邮件至 support@jmail.cn。", hant: "❌ 提交失敗：{msg}。可稍後重試，或發送郵件至 support@jmail.cn。", en: "❌ Submission failed: {msg}. Try again later, or email support@jmail.cn." },
    "msg.fbShort": { zh: "反馈内容至少 5 个字。", hant: "反饋內容至少 5 個字。", en: "Your message must be at least 5 characters." },
    "msg.fbLong": { zh: "反馈内容最长 2000 字，请精简后提交。", hant: "反饋內容最長 2000 字，請精簡後提交。", en: "Your message is limited to 2000 characters. Please shorten it." },

    /* ---------- 首页 ---------- */
    "idx.title": { zh: "Jmail · 本地优先的多账户邮件客户端（绿色免安装 · 毫秒级搜索）", hant: "Jmail · 本地優先的多帳戶郵件用戶端（綠色免安裝 · 毫秒級搜尋）", en: "Jmail · Local-first multi-account email client (portable · instant search)" },
    "idx.h1": { zh: "邮件，快如闪电", hant: "郵件，快如閃電", en: "Email, fast as lightning" },
    "idx.sub": { zh: "多账户聚合 · 本地优先 · 绿色免安装", hant: "多帳戶聚合 · 本地優先 · 綠色免安裝", en: "Multi-account · Local-first · Portable, zero install" },
    "idx.badge": { zh: "v0.1.5 公测版 · Windows 20.30MB", hant: "v0.1.5 公測版 · Windows 20.30MB", en: "v0.1.5 Public Beta · Windows 20.30 MB" },
    "idx.cta.download": { zh: "免费下载", hant: "免費下載", en: "Download Free" },
    "idx.cta.docs": { zh: "使用文档", hant: "使用文檔", en: "Documentation" },
    "idx.trust1": { zh: "本地优先，邮件在自己手里", hant: "本地優先，郵件在自己手裡", en: "Local-first: your mail stays yours" },
    "idx.trust2": { zh: "永不广告", hant: "永不廣告", en: "No ads, ever" },
    "idx.trust3": { zh: "不卖数据", hant: "不賣數據", en: "No data selling" },
    "idx.trust4": { zh: "邮件不经 Jmail 服务器中转", hant: "郵件不經 Jmail 伺服器中轉", en: "Mail never touches Jmail's servers" },
    "idx.shot.aria": { zh: "Jmail 软件界面截图", hant: "Jmail 軟體介面截圖", en: "Jmail app screenshot" },
    "idx.shot.caption": { zh: "Jmail v0.1.5 公测版真实界面示例：左栏账户与文件夹、中栏邮件列表、右栏阅读窗——浅色 / 暗色随主题自动切换。", hant: "Jmail v0.1.5 公測版真實介面示例：左欄帳戶與資料夾、中欄郵件列表、右欄閱讀窗——淺色 / 深色隨主題自動切換。", en: "Jmail v0.1.5 public beta, real UI: accounts and folders on the left, message list in the middle, reading pane on the right — light / dark follows your theme." },
    "idx.features.h2": { zh: "核心特性", hant: "核心特性", en: "Core features" },
    "idx.features.lead": { zh: "v0.1.5 公测版已包含的全部大特性——快、静、密，一个都不少。", hant: "v0.1.5 公測版已包含的全部大特性——快、靜、密，一個都不少。", en: "Every major capability shipped in the v0.1.5 public beta — fast, quiet, private. Nothing held back." },
    "idx.f1.h3": { zh: "多账户聚合", hant: "多帳戶聚合", en: "Multi-account aggregation" },
    "idx.f1.p": { zh: "QQ / 163 / 126 授权码向导、Gmail / Outlook OAuth、企业自建 IMAP，聚合收件箱 + 会话视图统一管理。", hant: "QQ / 163 / 126 授權碼精靈、Gmail / Outlook OAuth、企業自建 IMAP，聚合收件匣 + 會話檢視統一管理。", en: "QQ / 163 / 126 app-password wizards, Gmail / Outlook OAuth, self-hosted IMAP — one unified inbox with conversation view." },
    "idx.f1.chip": { zh: "免费版支持多账户", hant: "免費版支援多帳戶", en: "Multiple accounts, free" },
    "idx.f2.h3": { zh: "分级加密存储", hant: "分級加密儲存", en: "Tiered encrypted storage" },
    "idx.f2.p": { zh: "SQLCipher 数据库分级加密 + 附件逐文件加密落盘；凭据由 DPAPI / Keystore / Asset Store 系统级保护。", hant: "SQLCipher 資料庫分級加密 + 附件逐檔案加密落盤；憑證由 DPAPI / Keystore / Asset Store 系統級保護。", en: "SQLCipher tiered database encryption plus per-file attachment encryption; credentials protected by DPAPI / Keystore / Asset Store." },
    "idx.f2.chip": { zh: "安全基线永久免费", hant: "安全基線永久免費", en: "Free forever baseline" },
    "idx.f3.h3": { zh: "毫秒级本地搜索", hant: "毫秒級本地搜尋", en: "Instant local search" },
    "idx.f3.p": { zh: "FTS5 全文索引：10 万封邮件搜索 P95 ≤ 100ms，完整离线可用，找旧邮件像想起它一样快。", hant: "FTS5 全文索引：10 萬封郵件搜尋 P95 ≤ 100ms，完整離線可用，找舊郵件像想起它一樣快。", en: "FTS5 full-text index: search 100,000 messages at P95 ≤ 100 ms, fully offline — finding old mail feels like remembering it." },
    "idx.f4.h3": { zh: "OpenPGP 端到端", hant: "OpenPGP 端到端", en: "OpenPGP end-to-end" },
    "idx.f4.p": { zh: "邮件端到端加解密，密钥本地生成与管理，服务商也看不到明文。", hant: "郵件端到端加解密，金鑰本地生成與管理，服務商也看不到明文。", en: "End-to-end mail encryption with locally generated keys — even your provider can't read the plaintext." },
    "idx.f4.chip": { zh: "v0.1.3 起", hant: "v0.1.3 起", en: "since v0.1.3" },
    "idx.f5.h3": { zh: "规则引擎", hant: "規則引擎", en: "Rules engine" },
    "idx.f5.p": { zh: "收件规则自动分拣到文件夹，批量整理不再手工。", hant: "收件規則自動分揀到資料夾，批次整理不再手工。", en: "Incoming rules sort mail into folders automatically — no more manual filing." },
    "idx.f5.chip": { zh: "v0.1.3 起", hant: "v0.1.3 起", en: "since v0.1.3" },
    "idx.f6.h3": { zh: "定时发送", hant: "定時傳送", en: "Scheduled sending" },
    "idx.f6.p": { zh: "定时 / 稍后发送，写完不急发，到点自动送出。", hant: "定時 / 稍後傳送，寫完不急發，到點自動送出。", en: "Schedule or snooze sending — write now, deliver on time." },
    "idx.f6.chip": { zh: "v0.1.3 起", hant: "v0.1.3 起", en: "since v0.1.3" },
    "idx.f7.h3": { zh: "设备绑定", hant: "裝置綁定", en: "Device binding" },
    "idx.f7.p": { zh: "账户可绑定常用设备，防异地滥用；绑定状态本地校验零漂移。", hant: "帳戶可綁定常用裝置，防異地濫用；綁定狀態本地校驗零漂移。", en: "Bind accounts to your usual devices to stop remote abuse; binding checks run locally with zero drift." },
    "idx.f7.chip": { zh: "v0.1.3 起", hant: "v0.1.3 起", en: "since v0.1.3" },
    "idx.f8.h3": { zh: "智能通知", hant: "智慧通知", en: "Smart notifications" },
    "idx.f8.p": { zh: "按账户 / 会话聚合通知，只打扰值得打扰的时刻。", hant: "按帳戶 / 會話聚合通知，只打擾值得打擾的時刻。", en: "Notifications grouped per account and thread — only the moments that matter." },
    "idx.f8.chip": { zh: "v0.1.3 起", hant: "v0.1.3 起", en: "since v0.1.3" },
    "idx.f9.h3": { zh: "追踪像素防护", hant: "追蹤像素防護", en: "Tracking-pixel shield" },
    "idx.f9.p": { zh: "自动检测并拦截邮件中的追踪像素，读信不被暗中上报。", hant: "自動偵測並攔截郵件中的追蹤像素，讀信不被暗中上報。", en: "Detects and blocks tracking pixels in mail — reading stays private." },
    "idx.f9.chip": { zh: "v0.1.3 起", hant: "v0.1.3 起", en: "since v0.1.3" },
    "idx.f10.h3": { zh: "代理全链", hant: "代理全鏈", en: "Full proxy support" },
    "idx.f10.p": { zh: "SOCKS5 + HTTP CONNECT + 系统代理，收发全链路可走代理，死代理错误浮出。", hant: "SOCKS5 + HTTP CONNECT + 系統代理，收發全鏈路可走代理，失效代理錯誤浮出。", en: "SOCKS5 + HTTP CONNECT + system proxy across the whole send/receive chain; dead proxies surface clearly." },
    "idx.f10.chip": { zh: "v0.1.5 新增", hant: "v0.1.5 新增", en: "new in v0.1.5" },
    "idx.f11.h3": { zh: "子夹离线先行", hant: "子夾離線先行", en: "Offline-first subfolders" },
    "idx.f11.p": { zh: "深层文件夹操作本地先行 + 同步回放，弱网不卡手；失败原因原文上浮。", hant: "深層資料夾操作本地先行 + 同步回放，弱網不卡手；失敗原因原文上浮。", en: "Deep-folder actions run locally first and replay on sync — smooth on weak networks, with original errors surfaced." },
    "idx.f11.chip": { zh: "v0.1.5 新增", hant: "v0.1.5 新增", en: "new in v0.1.5" },
    "idx.f12.h3": { zh: "未读徽章", hant: "未讀徽章", en: "Unread badges" },
    "idx.f12.p": { zh: "未读数徽章点开即时减少、收取保真、冷启动补载，永远和真实状态一致。", hant: "未讀數徽章點開即時減少、收取保真、冷啟動補載，永遠和真實狀態一致。", en: "Unread badges decrease instantly on open, stay faithful on fetch, and reload on cold start — always true state." },
    "idx.f12.chip": { zh: "v0.1.5 新增", hant: "v0.1.5 新增", en: "new in v0.1.5" },
    "idx.f13.h3": { zh: "简繁英三语", hant: "簡繁英三語", en: "Three languages" },
    "idx.f13.p": { zh: "简体中文 / 繁體中文 / English 一键切换，客户端与本站同步支持。", hant: "簡體中文 / 繁體中文 / English 一鍵切換，用戶端與本站同步支援。", en: "Simplified / Traditional Chinese and English, one click — the client and this site switch together." },
    "idx.f14.h3": { zh: "深色模式", hant: "深色模式", en: "Dark mode" },
    "idx.f14.p": { zh: "浅 / 深双主题等权对待：跟随系统，也可手动切换并记忆。", hant: "淺 / 深雙主題等權對待：跟隨系統，也可手動切換並記憶。", en: "Light and dark treated as equals: follow the system, or switch manually — your choice is remembered." },
    "idx.f15.h3": { zh: "单文件绿色", hant: "單檔案綠色", en: "Single-file portable" },
    "idx.f15.p": { zh: "一个 exe 双击即用，零注册表、零残留，可移动盘自动便携，U 盘带走。", hant: "一個 exe 雙擊即用，零登錄檔、零殘留，可移動磁碟自動便攜，USB 隨身帶走。", en: "One exe, double-click to run. No registry, no leftovers; auto-portable on removable drives." },
    "idx.f16.h3": { zh: "自动更新三重校验", hant: "自動更新三重校驗", en: "Triple-verified updates" },
    "idx.f16.p": { zh: "Ed25519 签名 + SHA-256 + Authenticode 三重校验才安装；jmail.old.exe 随时回滚。", hant: "Ed25519 簽章 + SHA-256 + Authenticode 三重校驗才安裝；jmail.old.exe 隨時回滾。", en: "Installs only after Ed25519 signature + SHA-256 + Authenticode checks; jmail.old.exe rolls back anytime." },
    "idx.platforms.h2": { zh: "全平台覆盖", hant: "全平台覆蓋", en: "Every platform" },
    "idx.platforms.lead": { zh: "同一核心，三种形态，按你的设备选择。", hant: "同一核心，三種形態，按你的裝置選擇。", en: "One core, three shapes — pick your device." },
    "idx.badge.win": { zh: "🪟 Windows · v0.1.5 公测版已发布（单文件绿色 exe）", hant: "🪟 Windows · v0.1.5 公測版已發布（單檔案綠色 exe）", en: "🪟 Windows · v0.1.5 public beta released (single-file portable exe)" },
    "idx.badge.android": { zh: "🤖 Android · 原生应用（公测筹备中）", hant: "🤖 Android · 原生應用（公測籌備中）", en: "🤖 Android · native app (beta in preparation)" },
    "idx.badge.harmony": { zh: "🌊 鸿蒙 · HarmonyOS NEXT 原生（公测筹备中）", hant: "🌊 鴻蒙 · HarmonyOS NEXT 原生（公測籌備中）", en: "🌊 HarmonyOS · NEXT native (beta in preparation)" },
    "idx.platforms.cta": { zh: "前往下载", hant: "前往下載", en: "Go to downloads" },
    "idx.cl.h2": { zh: "版本更新历史", hant: "版本更新歷史", en: "Version history" },
    "idx.cl.lead": { zh: "五个已发布版本全程可考，SHA-256 与 releases/ 归档一致；完整日志见升级公告。", hant: "五個已發布版本全程可考，SHA-256 與 releases/ 歸檔一致；完整日誌見升級公告。", en: "Five released builds, fully traceable; SHA-256 matches the releases/ archive. Full log on the Release Notes page." },
    "idx.cl.more": { zh: "查看完整更新日志 →", hant: "查看完整更新日誌 →", en: "See the full changelog →" },
    "idx.story.h2": { zh: "我们的故事", hant: "我們的故事", en: "Our story" },
    "idx.story.p": { zh: "「捷妹儿」之名——「捷」为快、「妹儿」为亲——诞生于一个朴素的愿望：让邮件回到自己手里。Jmail 住在你的电脑里，也住在你的 U 盘里；你走到哪，它跟到哪。快，是它的天性；安静，是它的教养。它不认识你的密码之外的世界。", hant: "「捷妹兒」之名——「捷」為快、「妹兒」為親——誕生於一個樸素的願望：讓郵件回到自己手裡。Jmail 住在你的電腦裡，也住在你的 USB 隨身碟裡；你走到哪，它跟到哪。快，是它的天性；安靜，是它的教養。它不認識你的密碼之外的世界。", en: "The name Jmail — Jié for swift, mèi'er for dear — was born of a simple wish: to put email back into your own hands. Jmail lives on your PC and on your USB stick; it follows you wherever you go. Speed is its nature; quietness, its manners. It knows nothing beyond your own password." },
    "idx.story.cite": { zh: "—— Jmail = 快捷 · 轻盈 · 贴心", hant: "—— Jmail = 快捷 · 輕盈 · 貼心", en: "— Jmail = swift · light · caring" },
    "idx.faq.h2": { zh: "常见问题", hant: "常見問題", en: "FAQ" },
    "idx.faq1.q": { zh: "Jmail 免费吗？", hant: "Jmail 免費嗎？", en: "Is Jmail free?" },
    "idx.faq1.a": { zh: "免费。核心功能免费使用：多账户聚合、本地全文搜索、绿色便携、深浅主题，一个都不少。安全与隐私基线永远免费；未来 Pro 只卖「效率与扩展」。", hant: "免費。核心功能免費使用：多帳戶聚合、本地全文搜尋、綠色便攜、深淺主題，一個都不少。安全與隱私基線永遠免費；未來 Pro 只賣「效率與擴展」。", en: "Yes. The core is free: multiple accounts, instant local search, portable single file, light and dark themes — all included. The security and privacy baseline stays free forever; the future Pro sells only \"efficiency and extensions\"." },
    "idx.faq2.q": { zh: "我的邮件数据在哪里？", hant: "我的郵件資料在哪裡？", en: "Where does my mail data live?" },
    "idx.faq2.a": { zh: "在你的设备里。邮件、索引、凭据默认只存本机并加密落盘；除你自己的邮件服务商外，唯一常规出站是 jmail.cn 的更新检查（无设备标识、无 cookie）。无广告、不卖数据、邮件不经 Jmail 服务器中转，详见隐私政策。", hant: "在你的裝置裡。郵件、索引、憑證預設只存本機並加密落盤；除你自己的郵件服務商外，唯一常規出站是 jmail.cn 的更新檢查（無裝置標識、無 cookie）。無廣告、不賣數據、郵件不經 Jmail 伺服器中轉，詳見隱私政策。", en: "On your device. Mail, indexes and credentials stay local and encrypted by default; apart from your own mail provider, the only routine outbound request is the update check to jmail.cn (no device identifiers, no cookies). No ads, no data selling, no server-side relay — see the Privacy Policy." },
    "idx.faq3.q": { zh: "Jmail 和 Foxmail 是什么关系？", hant: "Jmail 和 Foxmail 是什麼關係？", en: "Is Jmail related to Foxmail?" },
    "idx.faq3.a": { zh: "没有任何关联。Jmail 是独立开发的全新邮件客户端，传承「免安装、本地存储」的经典使用习惯，并在其上提供毫秒级搜索、三端一致体验与「永不广告」承诺。", hant: "沒有任何關聯。Jmail 是獨立開發的全新郵件用戶端，傳承「免安裝、本地儲存」的經典使用習慣，並在其上提供毫秒級搜尋、三端一致體驗與「永不廣告」承諾。", en: "No connection at all. Jmail is an independently developed, brand-new email client. It carries forward the classic install-free, local-storage habits — and adds instant search, a consistent three-platform experience and a never-ads promise." },
    "idx.faq4.q": { zh: "QQ / 163 / 126 邮箱能用吗？怎么登录？", hant: "QQ / 163 / 126 信箱能用嗎？怎麼登入？", en: "Do QQ / 163 / 126 mailboxes work? How do I sign in?" },
    "idx.faq4.a": { zh: "能用。QQ / 163 / 126 使用「授权码 + IMAP/SMTP」方式接入，客户端内置授权码向导逐步指引；Gmail / Outlook 走 OAuth 授权。", hant: "能用。QQ / 163 / 126 使用「授權碼 + IMAP/SMTP」方式接入，用戶端內建授權碼精靈逐步指引；Gmail / Outlook 走 OAuth 授權。", en: "Yes. QQ / 163 / 126 connect via \"app password + IMAP/SMTP\" with a built-in step-by-step wizard; Gmail / Outlook use OAuth." },
    "idx.faq5.q": { zh: "Android / 鸿蒙版什么时候发布？", hant: "Android / 鴻蒙版什麼時候發布？", en: "When do the Android / HarmonyOS versions arrive?" },
    "idx.faq5.a": { zh: "公测筹备中。Android 与鸿蒙（HarmonyOS NEXT）与 Windows 共用同一核心，发布节奏以官网公告与升级公告页为准。", hant: "公測籌備中。Android 與鴻蒙（HarmonyOS NEXT）與 Windows 共用同一核心，發布節奏以官網公告與升級公告頁為準。", en: "In preparation for the public beta. Android and HarmonyOS NEXT share the same core as Windows; release timing follows announcements on this site and the Release Notes page." },

    /* ---------- 下载页 ---------- */
    "dl.title": { zh: "下载 Jmail · Windows 绿色版 / Android / 鸿蒙", hant: "下載 Jmail · Windows 綠色版 / Android / 鴻蒙", en: "Download Jmail · Windows portable / Android / HarmonyOS" },
    "dl.h1": { zh: "下载 Jmail", hant: "下載 Jmail", en: "Download Jmail" },
    "dl.sub": { zh: "三个平台 · 官网直下 · 每个版本公示 SHA-256", hant: "三個平台 · 官網直下 · 每個版本公示 SHA-256", en: "Three platforms · direct from the official site · SHA-256 published for every build" },
    "dl.status": { zh: "🚀 当前状态：v0.1.5 公测版已发布 · Windows 直下 · Android / 鸿蒙筹备中", hant: "🚀 目前狀態：v0.1.5 公測版已發布 · Windows 直下 · Android / 鴻蒙籌備中", en: "🚀 Status: v0.1.5 public beta released · Windows direct download · Android / HarmonyOS in preparation" },
    "dl.win.h3": { zh: "Windows 绿色版", hant: "Windows 綠色版", en: "Windows portable" },
    "dl.harmony.h3": { zh: "鸿蒙 HarmonyOS", hant: "鴻蒙 HarmonyOS", en: "HarmonyOS" },
    "dl.win.desc": { zh: "单文件 exe · 20.30MB · 免安装 · 双击即用 · 可放 U 盘", hant: "單檔案 exe · 20.30MB · 免安裝 · 雙擊即用 · 可放 USB 隨身碟", en: "Single exe · 20.30 MB · no install · double-click to run · fits a USB stick" },
    "dl.ver": { zh: "版本：", hant: "版本：", en: "Version: " },
    "dl.win.ver": { zh: "v0.1.5（公测版 Public Beta）· 2026-12-07", hant: "v0.1.5（公測版 Public Beta）· 2026-12-07", en: "v0.1.5 (Public Beta) · 2026-12-07" },
    "dl.sha": { zh: "SHA-256：", hant: "SHA-256：", en: "SHA-256: " },
    "dl.shapend": { zh: "发布后公示（小写 hex，可复制）", hant: "發布後公示（小寫 hex，可複製）", en: "published after release (lowercase hex, copyable)" },
    "dl.win.btn": { zh: "下载 Jmail-0.1.5.exe", hant: "下載 Jmail-0.1.5.exe", en: "Download Jmail-0.1.5.exe" },
    "dl.backup": { zh: "备选：", hant: "備選：", en: "Mirrors: " },
    "dl.win.note": { zh: "公测版免签名：首次运行 SmartScreen 提示选「仍要运行」即可", hant: "公測版免簽章：首次執行 SmartScreen 提示選「仍要執行」即可", en: "Public beta is unsigned: at the first-run SmartScreen prompt choose \"Run anyway\"" },
    "dl.mobile.ver": { zh: "公测筹备中", hant: "公測籌備中", en: "beta in preparation" },
    "dl.android.desc": { zh: "原生应用 · 国内五大商店与 Google Play 上架后商店为主，官网 APK 直下兜底", hant: "原生應用 · 國內五大商店與 Google Play 上架後商店為主，官網 APK 直下兜底", en: "Native app · store listings lead once available in the major China stores and Google Play; direct APK from this site as the fallback" },
    "dl.android.btn": { zh: "下载 APK", hant: "下載 APK", en: "Download APK" },
    "dl.harmony.desc": { zh: "HarmonyOS NEXT 走 AGC 市场；OpenHarmony 提供 HAP sideload 包", hant: "HarmonyOS NEXT 走 AGC 市場；OpenHarmony 提供 HAP sideload 包", en: "HarmonyOS NEXT ships via AppGallery; OpenHarmony gets a sideloadable HAP" },
    "dl.harmony.btn": { zh: "下载 HAP", hant: "下載 HAP", en: "Download HAP" },
    "dl.note": { zh: "移动端公测筹备中 · 欢迎到「反馈」页报名", hant: "行動端公測籌備中 · 歡迎到「反饋」頁報名", en: "Mobile beta in preparation · sign up on the Feedback page" },
    "dl.antifake.html": { zh: "🔒 防假冒提示：请只从 <strong>jmail.cn</strong> 下载 Jmail。每个安装包在下载页公示 SHA-256；发现捆绑/假冒包请在<a href=\"feedback.html\">反馈页</a>举报。", hant: "🔒 防假冒提示：請只從 <strong>jmail.cn</strong> 下載 Jmail。每個安裝包在下載頁公示 SHA-256；發現捆綁/假冒包請在<a href=\"feedback.html\">反饋頁</a>舉報。", en: "🔒 Anti-impersonation notice: download Jmail only from <strong>jmail.cn</strong>. Every installer's SHA-256 is published on this page; report bundles or fakes on the <a href=\"feedback.html\">Feedback page</a>." },
    "dl.sha.h2": { zh: "SHA-256 校验说明", hant: "SHA-256 校驗說明", en: "SHA-256 verification" },
    "dl.sha.lead": { zh: "下载完成后建议校验文件哈希，与下载页公示值比对一致后再运行。", hant: "下載完成後建議校驗檔案雜湊，與下載頁公示值比對一致後再執行。", en: "After downloading, verify the file hash against the published value before running it." },
    "dl.sha.win.h3": { zh: "Windows（cmd / PowerShell）", hant: "Windows（cmd / PowerShell）", en: "Windows (cmd / PowerShell)" },
    "dl.sha.unix.h3": { zh: "macOS / Linux / 通用", hant: "macOS / Linux / 通用", en: "macOS / Linux / universal" },
    "dl.sha.example": { zh: "示例格式：<code class=\"inline\">ab12cd34…（64 位小写 hex）</code>。每个版本的 SHA-256 与签名证书指纹将随发布在下载页与历史版本归档同步公示。", hant: "示例格式：<code class=\"inline\">ab12cd34…（64 位小寫 hex）</code>。每個版本的 SHA-256 與簽章憑證指紋將隨發布在下載頁與歷史版本歸檔同步公示。", en: "Example format: <code class=\"inline\">ab12cd34… (64 lowercase hex chars)</code>. Each build's SHA-256 and signing-certificate fingerprint are published on the download page and in the release archive." },
    "dl.channel.h2": { zh: "stable / beta 双通道", hant: "stable / beta 雙通道", en: "stable / beta channels" },
    "dl.channel.th1": { zh: "通道", hant: "通道", en: "Channel" },
    "dl.channel.th2": { zh: "入口", hant: "入口", en: "Where" },
    "dl.channel.th3": { zh: "更新清单", hant: "更新清單", en: "Update feed" },
    "dl.channel.th4": { zh: "说明", hant: "說明", en: "Notes" },
    "dl.ch.stable": { zh: "stable 正式", hant: "stable 正式", en: "stable" },
    "dl.ch.stable.where": { zh: "本页", hant: "本頁", en: "This page" },
    "dl.ch.stable.note": { zh: "面向所有用户，版本号无后缀", hant: "面向所有用戶，版本號無後綴", en: "For everyone; version numbers carry no suffix" },
    "dl.ch.beta": { zh: "beta 内测", hant: "beta 內測", en: "beta" },
    "dl.ch.beta.where": { zh: "公测报名获取", hant: "公測報名獲取", en: "Get via beta signup" },
    "dl.ch.beta.note": { zh: "版本号后缀 <code class=\"inline\">-beta.N</code>；内测数据目录与正式版隔离（<code class=\"inline\">--data-dir</code> 区分）", hant: "版本號後綴 <code class=\"inline\">-beta.N</code>；內測資料目錄與正式版隔離（<code class=\"inline\">--data-dir</code> 區分）", en: "Versions carry a <code class=\"inline\">-beta.N</code> suffix; beta uses an isolated data directory (<code class=\"inline\">--data-dir</code>)" },
    "dl.channel.note.html": { zh: "客户端自更新采用 Ed25519 签名 + SHA-256 + Authenticode 三重校验，任何一步失败即回滚（<code class=\"inline\">jmail.old.exe</code>），详情见<a href=\"docs.html\">文档中心</a>。", hant: "用戶端自更新採用 Ed25519 簽章 + SHA-256 + Authenticode 三重校驗，任何一步失敗即回滾（<code class=\"inline\">jmail.old.exe</code>），詳見<a href=\"docs.html\">文檔中心</a>。", en: "The client's self-update runs a triple check — Ed25519 signature + SHA-256 + Authenticode — and rolls back (<code class=\"inline\">jmail.old.exe</code>) if any step fails. See the <a href=\"docs.html\">Docs center</a>." },
    "dl.auto.h2": { zh: "自动检查更新（客户端内完成）", hant: "自動檢查更新（用戶端內完成）", en: "Automatic updates (handled in the client)" },
    "dl.auto.lead": { zh: "已安装的 Jmail 会自动保持最新：无需手动下载覆盖，升级在客户端内完成，全程零注册表、零残留。", hant: "已安裝的 Jmail 會自動保持最新：無需手動下載覆蓋，升級在用戶端內完成，全程零登錄檔、零殘留。", en: "Installed copies of Jmail stay current automatically: no manual downloads — updates happen inside the client with zero registry writes and zero leftovers." },
    "dl.auto1.h3": { zh: "🔍 自动检查", hant: "🔍 自動檢查", en: "🔍 Automatic checks" },
    "dl.auto1.p": { zh: "启动约 30 秒后进行首次检查，之后按复查周期自动检查——默认每 24 小时一次，间隔可在「设置 → 常用」自定义；也可随时在「设置 → 常用」手动「检查更新」。检查仅向 <code class=\"inline\">https://jmail.cn/update/latest.json</code> 发送一次 GET 请求——不带 cookie、不带任何设备标识（抓包可验证）。", hant: "啟動約 30 秒後進行首次檢查，之後按複查週期自動檢查——預設每 24 小時一次，間隔可在「設定 → 常用」自訂；也可隨時在「設定 → 常用」手動「檢查更新」。檢查僅向 <code class=\"inline\">https://jmail.cn/update/latest.json</code> 發送一次 GET 請求——不帶 cookie、不帶任何裝置標識（抓包可驗證）。", en: "The first check runs about 30 seconds after launch, then automatically on the recheck interval — every 24 hours by default, adjustable in Settings → General; you can also check manually anytime in Settings → General. The check sends a single GET to <code class=\"inline\">https://jmail.cn/update/latest.json</code> — no cookies, no device identifiers (verifiable by packet capture)." },
    "dl.auto2.h3": { zh: "🛡️ 三重校验", hant: "🛡️ 三重校驗", en: "🛡️ Triple verification" },
    "dl.auto2.p": { zh: "发现新版本后自动下载更新包，依次通过 <strong>Ed25519 签名验签 → SHA-256 比对 → Authenticode 代码签名校验</strong> 才会安装；任何一步失败即删除暂存并通知，绝不安装来源不明的包。", hant: "發現新版本後自動下載更新包，依次通過 <strong>Ed25519 簽章驗證 → SHA-256 比對 → Authenticode 程式碼簽章校驗</strong> 才會安裝；任何一步失敗即刪除暫存並通知，絕不安裝來源不明的包。", en: "When a new version is found, the package downloads automatically and installs only after passing <strong>Ed25519 signature verification → SHA-256 comparison → Authenticode code-signing check</strong>. Any failure deletes the staging file and notifies you — packages of unknown origin are never installed." },
    "dl.auto3.h3": { zh: "↩️ 可回滚", hant: "↩️ 可回滾", en: "↩️ Rollback ready" },
    "dl.auto3.p": { zh: "升级采用「重命名替换」：旧版保留为 <code class=\"inline\">jmail.old.exe</code>，新版启动异常可自动还原；也可在「设置 → 常用」手动「回滚到上一版」。低于 <code class=\"inline\">min_version</code> 的安全版本会被强制更新（不可跳过）。", hant: "升級採用「重新命名替換」：舊版保留為 <code class=\"inline\">jmail.old.exe</code>，新版啟動異常可自動還原；也可在「設定 → 常用」手動「回滾到上一版」。低於 <code class=\"inline\">min_version</code> 的安全版本會被強制更新（不可跳過）。", en: "Upgrades replace by renaming: the previous build is kept as <code class=\"inline\">jmail.old.exe</code> and restores automatically if the new one misbehaves; you can also roll back manually in Settings → General. Security releases below <code class=\"inline\">min_version</code> update forcefully (cannot be skipped)." },
    "dl.auto.note.html": { zh: "不想自动检查？设置页可关闭自动检查（改为仅手动）或选择「仅检查不下载」；内网环境同样只影响本机行为，检查请求仍不含任何标识。每个版本的新增与修复内容见<a href=\"announcement.html\">升级公告</a>。", hant: "不想自動檢查？設定頁可關閉自動檢查（改為僅手動）或選擇「僅檢查不下載」；內網環境同樣只影響本機行為，檢查請求仍不含任何標識。每個版本的新增與修復內容見<a href=\"announcement.html\">升級公告</a>。", en: "Prefer manual? Settings can disable automatic checks (manual only) or choose \"check but don't download\"; on intranets this only affects local behavior and the check still carries no identifiers. What each build adds and fixes is on the <a href=\"announcement.html\">Release Notes</a> page." },
    "dl.history.h2": { zh: "历史版本归档", hant: "歷史版本歸檔", en: "Release archive" },
    "dl.history.lead": { zh: "stable 全量保留；公测期保留最近 10 个版本，与 CI 发布产物同源同哈希（禁止二次打包）。SHA-256 与 releases/ 归档一致。", hant: "stable 全量保留；公測期保留最近 10 個版本，與 CI 發布產物同源同雜湊（禁止二次打包）。SHA-256 與 releases/ 歸檔一致。", en: "stable builds are kept in full; during the beta the latest 10 builds are kept — same source and hashes as the CI artifacts (no re-packaging). SHA-256 matches the releases/ archive." },
    "dl.history.th1": { zh: "版本", hant: "版本", en: "Version" },
    "dl.history.th2": { zh: "发布日期", hant: "發布日期", en: "Released" },
    "dl.history.th3": { zh: "体积", hant: "體積", en: "Size" },
    "dl.history.th4": { zh: "SHA-256", hant: "SHA-256", en: "SHA-256" },
    "dl.history.th5": { zh: "说明", hant: "說明", en: "Notes" },
    "dl.history.note": { zh: "历史版本安装包不设官网直链（避免旧版滞留）；需要旧版请通过 GitHub / Gitee Release 归档获取，并以对应 SHA256SUMS 核对。", hant: "歷史版本安裝包不設官網直鏈（避免舊版滯留）；需要舊版請通過 GitHub / Gitee Release 歸檔獲取，並以對應 SHA256SUMS 核對。", en: "Older installers have no direct link here (to avoid stale builds); fetch previous releases from the GitHub / Gitee Release archives and verify against their SHA256SUMS." },

    /* ---------- 公告页（changelog） ---------- */
    "an.title": { zh: "升级公告 · Jmail 版本更新日志", hant: "升級公告 · Jmail 版本更新日誌", en: "Release Notes · Jmail changelog" },
    "an.h1": { zh: "升级公告", hant: "升級公告", en: "Release Notes" },
    "an.sub": { zh: "每个版本做了什么 · 修了什么 · 与客户端自动更新同步公示", hant: "每個版本做了什麼 · 修了什麼 · 與用戶端自動更新同步公示", en: "What each build adds and fixes · published in sync with the client's auto-update" },
    "an.badge": { zh: "📌 当前版本：v0.1.5 公测版（Public Beta）· 2026-12-07 发布", hant: "📌 目前版本：v0.1.5 公測版（Public Beta）· 2026-12-07 發布", en: "📌 Current build: v0.1.5 Public Beta · released 2026-12-07" },
    "an.hero.note.html": { zh: "已安装用户无需手动操作：客户端会自动检查并升级（<a href=\"download.html\">自动更新说明</a>）。本页与 <code class=\"inline\">update/latest.json</code> 清单同源发布；历史版本 SHA-256 与 <code class=\"inline\">releases/</code> 归档一致。", hant: "已安裝用戶無需手動操作：用戶端會自動檢查並升級（<a href=\"download.html\">自動更新說明</a>）。本頁與 <code class=\"inline\">update/latest.json</code> 清單同源發布；歷史版本 SHA-256 與 <code class=\"inline\">releases/</code> 歸檔一致。", en: "Installed users need do nothing: the client checks and updates itself (<a href=\"download.html\">how auto-update works</a>). This page publishes from the same source as the <code class=\"inline\">update/latest.json</code> manifest; historic SHA-256 values match the <code class=\"inline\">releases/</code> archive." },
    "an.tag.beta": { zh: "公测版", hant: "公測版", en: "Public Beta" },
    "an.tag.latest": { zh: "最新", hant: "最新", en: "Latest" },
    "an.added": { zh: "✨ 新增 / 优化", hant: "✨ 新增 / 優化", en: "✨ Added / improved" },
    "an.fixed": { zh: "🛠 修复", hant: "🛠 修復", en: "🛠 Fixed" },
    "an.sec": { zh: "🔒 安全 / 工程", hant: "🔒 安全 / 工程", en: "🔒 Security / engineering" },
    "an.v015.add1": { zh: "代理全链：SOCKS5 + HTTP CONNECT + 系统代理，收发全链路可走代理，死代理错误浮出", hant: "代理全鏈：SOCKS5 + HTTP CONNECT + 系統代理，收發全鏈路可走代理，失效代理錯誤浮出", en: "Full proxy chain: SOCKS5 + HTTP CONNECT + system proxy across send/receive, with dead-proxy errors surfaced" },
    "an.v015.add2": { zh: "未读徽章：点开即时减少 + 收取保真 + 冷启动补载", hant: "未讀徽章：點開即時減少 + 收取保真 + 冷啟動補載", en: "Unread badges: instant decrease on open, fetch-faithful, cold-start reload" },
    "an.v015.add3": { zh: "子夹离线先行：深层文件夹操作本地先行 + 回放器收口（毒 op 不再饿死整轮、失败原文上浮）", hant: "子夾離線先行：深層資料夾操作本地先行 + 回放器收口（毒 op 不再餓死整輪、失敗原文上浮）", en: "Offline-first subfolders: local-first deep-folder ops + replay hardening (poison ops no longer stall the round; original errors surfaced)" },
    "an.v015.add4": { zh: "标记垃圾双向真实 QQ 闭环（COPYUID + stale 复核 + 单事务回写）；升级卡三色、设置开关统一、转移弹窗三修", hant: "標記垃圾雙向真實 QQ 閉環（COPYUID + stale 複核 + 單事務回寫）；升級卡三色、設定開關統一、轉移彈窗三修", en: "Mark-as-spam closed loop verified against real QQ (COPYUID + stale recheck + single-transaction write-back); upgrade card colors, unified settings switches, three transfer-dialog fixes" },
    "an.v015.fix1": { zh: "弹窗主窗居中（HTML 层 + 原生框挂主窗 + 三子窗）；远程阻断条同宽一行；HTML 红色三形态识别", hant: "彈窗主窗置中（HTML 層 + 原生框掛主窗 + 三子窗）；遠端阻斷條同寬一行；HTML 紅色三形態識別", en: "Dialogs center on the main window (HTML layer + native frame + three sub-windows); remote-block bar one full-width line; all three HTML red-color forms recognized" },
    "an.v015.sec1": { zh: "出包链路根因修复：beforeBuildCommand 空=前端从不进包；dist 断言门禁固化（tsc → vite build → 七项断言 → tauri build）", hant: "出包鏈路根因修復：beforeBuildCommand 空=前端從不進包；dist 斷言門禁固化（tsc → vite build → 七項斷言 → tauri build）", en: "Root-cause fix of the packaging chain: empty beforeBuildCommand meant the frontend never shipped; dist assertion gate hardened (tsc → vite build → seven assertions → tauri build)" },
    "an.v014.note": { zh: "全面回修 20 项台账（R-058/068/079/083/085~098 + LB 追加 17~20）：分隔线拖拽校准、摘要关闭列头联动、已读状态重启持久化（P0 根因落库）、双击适配等行为实测逐一收口。", hant: "全面回修 20 項臺賬（R-058/068/079/083/085~098 + LB 追加 17~20）：分隔線拖拽校準、摘要關閉列頭聯動、已讀狀態重啟持久化（P0 根因落庫）、雙擊適配等行為實測逐一收口。", en: "Comprehensive 20-item fix ledger (R-058/068/079/083/085–098 + LB items 17–20): divider drag calibration, summary-off header alignment, read-state persistence across restart (P0 root cause now persisted), double-click adaptation — all closed by behavioral testing." },
    "an.v013.add1": { zh: "大特性批次上线：OpenPGP 端到端加密、规则引擎、定时发送、设备绑定、智能通知、追踪像素防护、自定义主题、生物识别预留", hant: "大特性批次上線：OpenPGP 端到端加密、規則引擎、定時傳送、裝置綁定、智慧通知、追蹤像素防護、自訂主題、生物辨識預留", en: "Major feature batch: OpenPGP end-to-end encryption, rules engine, scheduled sending, device binding, smart notifications, tracking-pixel shield, custom themes, biometric groundwork" },
    "an.v013.fix1": { zh: "复测九项修复（R-093 五项 + R-094 四项核验）全交付；core 测试扩至 252 项", hant: "複測九項修復（R-093 五項 + R-094 四項核驗）全交付；core 測試擴至 252 項", en: "All nine retest fixes delivered (five R-093 + four R-094 verified); core tests grew to 252" },
    "an.v012.note": { zh: "自动化自测发布门禁 v4 全 PASS；自测 FAIL 修复（R-075：P0×3 + P1×3 + 附带×3）；复测八任务修复（R-077~084）与列式表格。", hant: "自動化自測發布門禁 v4 全 PASS；自測 FAIL 修復（R-075：P0×3 + P1×3 + 附帶×3）；複測八任務修復（R-077~084）與列式表格。", en: "Automated self-test release gate v4 all PASS; self-test FAIL fixes (R-075: P0×3 + P1×3 + 3 extras); eight retest tasks (R-077–084) and column-style tables." },
    "an.v011.note": { zh: "首个公开发布归档版本：三栏工作台、多账户聚合、FTS5 毫秒搜索、DPAPI 凭据、净化渲染、自更新三件套、文件夹体系、布局三模式、列表分页、outbox 独立页、jmail-img:// 图片代理、便携主密码、splash ≤3s。", hant: "首個公開發布歸檔版本：三欄工作臺、多帳戶聚合、FTS5 毫秒搜尋、DPAPI 憑證、淨化渲染、自更新三件套、資料夾體系、佈局三模式、列表分頁、outbox 獨立頁、jmail-img:// 圖片代理、便攜主密碼、splash ≤3s。", en: "First publicly archived release: three-pane workbench, multi-account aggregation, FTS5 instant search, DPAPI credentials, sanitized rendering, triple-verified self-update, folder system, three layouts, list pagination, standalone outbox, jmail-img:// image proxy, portable master password, splash ≤3s." },
    "an.history.h2": { zh: "更早版本", hant: "更早版本", en: "Earlier builds" },
    "an.history.p": { zh: "v0.1.0 及更早为内部里程碑版本，未公开发布。后续每个 stable / beta 版本将在此按倒序追加同构日志块，与 update/latest.json 清单同源。", hant: "v0.1.0 及更早為內部里程碑版本，未公開發布。後續每個 stable / beta 版本將在此按倒序追加同構日誌塊，與 update/latest.json 清單同源。", en: "v0.1.0 and earlier were internal milestones, never publicly released. From now on, every stable / beta build appends a matching block here, newest first, in sync with the update/latest.json manifest." },

    /* ---------- 文档页 ---------- */
    "docs.title": { zh: "文档中心 · Jmail", hant: "文檔中心 · Jmail", en: "Documentation · Jmail" },
    "docs.h1": { zh: "文档中心", hant: "文檔中心", en: "Documentation" },
    "docs.sub": { zh: "上手 5 分钟，用得安心一辈子", hant: "上手 5 分鐘，用得安心一輩子", en: "Up and running in 5 minutes; comfortable for years" },
    "docs.card1.h3": { zh: "快速上手", hant: "快速上手", en: "Quick start" },
    "docs.card1.p": { zh: "三步开始：下载绿色版 → 首次运行放行 SmartScreen → 账户向导添加邮箱（QQ/163/126 授权码、Gmail/Outlook OAuth）。", hant: "三步開始：下載綠色版 → 首次執行放行 SmartScreen → 帳戶精靈新增信箱（QQ/163/126 授權碼、Gmail/Outlook OAuth）。", en: "Three steps: grab the portable build → allow SmartScreen on first run → add mailboxes in the account wizard (QQ/163/126 app passwords, Gmail/Outlook OAuth)." },
    "docs.card2.h3": { zh: "更新日志", hant: "更新日誌", en: "Changelog" },
    "docs.card2.p": { zh: "v0.1.1 → v0.1.5 五个已发布版本的完整变更、修复清单与 SHA-256 公示。", hant: "v0.1.1 → v0.1.5 五個已發布版本的完整變更、修復清單與 SHA-256 公示。", en: "Full changes, fix lists and published SHA-256 for the five released builds, v0.1.1 → v0.1.5." },
    "docs.card3.h3": { zh: "隐私政策", hant: "隱私政策", en: "Privacy Policy" },
    "docs.card3.p": { zh: "数据清单逐类说明：邮件数据仅存本机、凭据系统级加密、崩溃上报 opt-in 默认关。", hant: "資料清單逐類說明：郵件資料僅存本機、憑證系統級加密、崩潰上報 opt-in 預設關。", en: "Data inventories item by item: mail stays on-device, credentials encrypted at OS level, crash reporting opt-in and off by default." },
    "docs.card4.h3": { zh: "安全白皮书", hant: "安全白皮書", en: "Security Whitepaper" },
    "docs.card4.p": { zh: "TLS 强校验、SQLCipher + 附件加密、自更新三重校验（Ed25519 + SHA-256 + Authenticode）、漏洞报告渠道。", hant: "TLS 強校驗、SQLCipher + 附件加密、自更新三重校驗（Ed25519 + SHA-256 + Authenticode）、漏洞報告渠道。", en: "Strict TLS, SQLCipher plus per-file attachment encryption, triple-verified self-updates (Ed25519 + SHA-256 + Authenticode), and a vulnerability reporting channel." },
    "docs.go": { zh: "前往 →", hant: "前往 →", en: "Open →" },
    "docs.qs.h2": { zh: "快速上手", hant: "快速上手", en: "Quick start" },
    "docs.qs1.h3": { zh: "1 · 下载", hant: "1 · 下載", en: "1 · Download" },
    "docs.qs1.p": { zh: "从下载页获取 Jmail-0.1.5.exe（20.30MB），按需核对 SHA-256 后放到任意目录（建议非系统临时目录）。", hant: "從下載頁獲取 Jmail-0.1.5.exe（20.30MB），按需核對 SHA-256 後放到任意目錄（建議非系統臨時目錄）。", en: "Get Jmail-0.1.5.exe (20.30 MB) from the download page, verify SHA-256 if you like, and drop it in any folder (not a system temp dir)." },
    "docs.qs2.h3": { zh: "2 · 首次运行", hant: "2 · 首次執行", en: "2 · First run" },
    "docs.qs2.p": { zh: "双击即用。公测版未签名，SmartScreen 提示选「仍要运行」；每次更新后会重新提示一次。", hant: "雙擊即用。公測版未簽章，SmartScreen 提示選「仍要執行」；每次更新後會重新提示一次。", en: "Double-click to run. The public beta is unsigned — choose \"Run anyway\" at the SmartScreen prompt (it asks again once after each update)." },
    "docs.qs3.h3": { zh: "3 · 添加账户", hant: "3 · 新增帳戶", en: "3 · Add accounts" },
    "docs.qs3.p": { zh: "账户向导里选服务商：QQ / 163 / 126 按引导生成并填入授权码；Gmail / Outlook 走 OAuth 授权；企业邮箱填 IMAP/SMTP 服务器与凭据。", hant: "帳戶精靈裡選服務商：QQ / 163 / 126 按引導產生並填入授權碼；Gmail / Outlook 走 OAuth 授權；企業信箱填 IMAP/SMTP 伺服器與憑證。", en: "Pick your provider in the account wizard: QQ / 163 / 126 generate and paste an app password; Gmail / Outlook use OAuth; self-hosted mail takes IMAP/SMTP servers and credentials." },
    "docs.kb.h2": { zh: "使用要点", hant: "使用要點", en: "Usage notes" },
    "docs.kb1.h3": { zh: "⌨️ 快捷键", hant: "⌨️ 快捷鍵", en: "⌨️ Shortcuts" },
    "docs.kb1.p": { zh: "四套预设（Jmail / Gmail / Outlook / Foxmail 风格）可在设置中一键切换，覆盖列表导航、阅读、撰写与全局搜索。", hant: "四套預設（Jmail / Gmail / Outlook / Foxmail 風格）可在設定中一鍵切換，覆蓋列表導航、閱讀、撰寫與全域搜尋。", en: "Four presets (Jmail / Gmail / Outlook / Foxmail styles) switchable in Settings, covering list navigation, reading, composing and global search." },
    "docs.kb2.h3": { zh: "💼 便携与主密码", hant: "💼 便攜與主密碼", en: "💼 Portable mode & master password" },
    "docs.kb2.p": { zh: "可移动盘自动进入便携模式，数据随 U 盘走；便携环境可选主密码三选一策略保护凭据。", hant: "可移動磁碟自動進入便攜模式，資料隨 USB 走；便攜環境可選主密碼三選一策略保護憑證。", en: "Removable drives switch to portable mode automatically — data travels with the stick; portable setups offer three master-password strategies." },
    "docs.kb3.h3": { zh: "🔁 更新与回滚", hant: "🔁 更新與回滾", en: "🔁 Updates & rollback" },
    "docs.kb3.p": { zh: "升级自动完成、三重校验；异常时 jmail.old.exe 自动还原，也可在「设置 → 常用」手动回滚。", hant: "升級自動完成、三重校驗；異常時 jmail.old.exe 自動還原，也可在「設定 → 常用」手動回滾。", en: "Updates run automatically with triple verification; jmail.old.exe restores on trouble, or roll back manually in Settings → General." },
    "docs.kb4.h3": { zh: "🛡️ SmartScreen 与杀软误报", hant: "🛡️ SmartScreen 與防毒誤報", en: "🛡️ SmartScreen & antivirus false positives" },
    "docs.kb4.p": { zh: "公测版免签名（EV 证书在法务清单中）会触发提示；请核对下载页 SHA-256 后放行。杀软误报可提交反馈页协助申诉。", hant: "公測版免簽章（EV 憑證在法務清單中）會觸發提示；請核對下載頁 SHA-256 後放行。防毒誤報可提交反饋頁協助申訴。", en: "The unsigned public beta (EV certificate pending in the legal checklist) triggers prompts; verify the SHA-256 on the download page, then allow. Report antivirus false positives via the Feedback page." },
    "docs.sec.h2": { zh: "安全基线", hant: "安全基線", en: "Security baseline" },
    "docs.sec1.h3": { zh: "传输", hant: "傳輸", en: "Transport" },
    "docs.sec1.p": { zh: "自研协议栈 + rustls（证书源 webpki-roots only），强校验不降级；证书与主机名不匹配即拒绝。", hant: "自研協定棧 + rustls（憑證源 webpki-roots only），強校驗不降級；憑證與主機名不匹配即拒絕。", en: "Self-built protocol stack on rustls (webpki-roots only), strict validation with no downgrade; mismatched certificates or hostnames are rejected." },
    "docs.sec2.h3": { zh: "存储", hant: "儲存", en: "Storage" },
    "docs.sec2.p": { zh: "SQLCipher 数据库分级加密；附件逐文件加密落盘；凭据 secrets.enc 系统级加密（DPAPI / Keystore / Asset Store）。", hant: "SQLCipher 資料庫分級加密；附件逐檔案加密落盤；憑證 secrets.enc 系統級加密（DPAPI / Keystore / Asset Store）。", en: "SQLCipher tiered database encryption; per-file attachment encryption; credentials in secrets.enc protected by DPAPI / Keystore / Asset Store." },
    "docs.sec3.h3": { zh: "更新", hant: "更新", en: "Updates" },
    "docs.sec3.p": { zh: "更新包依次通过 minisign Ed25519 清单签名、SHA-256 比对、Authenticode 代码签名三重校验，任何一步失败即拒绝安装。", hant: "更新包依次通過 minisign Ed25519 清單簽章、SHA-256 比對、Authenticode 程式碼簽章三重校驗，任何一步失敗即拒絕安裝。", en: "Update packages pass minisign Ed25519 manifest signature, SHA-256 comparison and Authenticode code-signing checks — any failure rejects the install." },
    "docs.sec4.h3": { zh: "漏洞报告", hant: "漏洞報告", en: "Vulnerability reports" },
    "docs.sec4.p": { zh: "发现安全问题请通过反馈页类型「缺陷」提交，或邮件 support@jmail.cn；我们将在复核后致谢并跟进修复。", hant: "發現安全問題請通過反饋頁類型「缺陷」提交，或郵件 support@jmail.cn；我們將在複核後致謝並跟進修復。", en: "Found a security issue? Submit via the Feedback page (type \"Bug\") or email support@jmail.cn; we'll acknowledge after review and follow through." },
    "docs.cover.h2": { zh: "文档将覆盖", hant: "文檔將覆蓋", en: "What the docs will cover" },
    "docs.cover.list.html": { zh: "✓ 添加邮箱账户（授权码 / OAuth 图文步骤）　✓ 快捷键与命令面板　✓ 便携模式与 U 盘使用<br>✓ SmartScreen 弹窗处理与杀软误报申诉　✓ 更新与回滚说明（jmail.old.exe）　✓ Foxmail/Outlook/Thunderbird 迁移指引（M4）", hant: "✓ 新增信箱帳戶（授權碼 / OAuth 圖文步驟）　✓ 快捷鍵與命令面板　✓ 便攜模式與 USB 使用<br>✓ SmartScreen 彈窗處理與防毒誤報申訴　✓ 更新與回滾說明（jmail.old.exe）　✓ Foxmail/Outlook/Thunderbird 遷移指引（M4）", en: "✓ Adding mail accounts (app-password / OAuth walkthroughs)　✓ Shortcuts and the command palette　✓ Portable mode on USB drives<br>✓ Handling SmartScreen prompts and antivirus false positives　✓ Updates and rollback (jmail.old.exe)　✓ Migration from Foxmail/Outlook/Thunderbird (M4)" },
    "docs.oss.h2": { zh: "开源与社区", hant: "開源與社區", en: "Open source & community" },
    "docs.oss.p.html": { zh: "源码与 Release 归档：<a href=\"https://github.com/EasySSHCN/Jmail\" target=\"_blank\" rel=\"noopener\">github.com/EasySSHCN/Jmail</a> · <a href=\"https://gitee.com/easyssh/Jmail\" target=\"_blank\" rel=\"noopener\">gitee.com/easyssh/Jmail</a> —— Issues 与 Discussions 随公测开放，欢迎通过<a href=\"feedback.html\">反馈页</a>提交问题。", hant: "原始碼與 Release 歸檔：<a href=\"https://github.com/EasySSHCN/Jmail\" target=\"_blank\" rel=\"noopener\">github.com/EasySSHCN/Jmail</a> · <a href=\"https://gitee.com/easyssh/Jmail\" target=\"_blank\" rel=\"noopener\">gitee.com/easyssh/Jmail</a> —— Issues 與 Discussions 隨公測開放，歡迎透過<a href=\"feedback.html\">反饋頁</a>提交問題。", en: "Source and Release archives: <a href=\"https://github.com/EasySSHCN/Jmail\" target=\"_blank\" rel=\"noopener\">github.com/EasySSHCN/Jmail</a> · <a href=\"https://gitee.com/easyssh/Jmail\" target=\"_blank\" rel=\"noopener\">gitee.com/easyssh/Jmail</a> — Issues and Discussions open with the public beta; file problems via the <a href=\"feedback.html\">Feedback page</a>." },
    "docs.oss.note": { zh: "WebView2 运行时指引与离线包（Windows 老系统）：将随首个 Windows 正式版发布于独立页面。", hant: "WebView2 執行時指引與離線包（Windows 舊系統）：將隨首個 Windows 正式版發布於獨立頁面。", en: "WebView2 runtime guidance and an offline installer (for older Windows): a dedicated page shipping with the first stable Windows release." },

    /* ---------- 反馈页 ---------- */
    "fb.title": { zh: "反馈与公测报名 · Jmail", hant: "反饋與公測報名 · Jmail", en: "Feedback & Beta Signup · Jmail" },
    "fb.h1": { zh: "反馈与公测报名", hant: "反饋與公測報名", en: "Feedback & Beta Signup" },
    "fb.lead": { zh: "你的每一条反馈都会被认真对待：反馈收集后 ≤72 小时进入复核，通过后登记入需求池并全程可追溯。", hant: "你的每一條反饋都會被認真對待：反饋收集後 ≤72 小時進入複核，通過後登記入需求池並全程可追溯。", en: "Every piece of feedback is taken seriously: review starts within 72 hours; accepted items enter the requirements pool with a full audit trail." },
    "fb.nick": { zh: "昵称", hant: "暱稱", en: "Nickname" },
    "fb.nick.ph": { zh: "怎么称呼你（可留空）", hant: "怎麼稱呼你（可留空）", en: "What should we call you? (optional)" },
    "fb.mail.html": { zh: "邮箱 <span class=\"opt\">（选填，用于回访）</span>", hant: "信箱 <span class=\"opt\">（選填，用於回訪）</span>", en: "Email <span class=\"opt\">(optional, for follow-up)</span>" },
    "fb.mail.note": { zh: "仅用于回访你的反馈，不用于营销；无邮箱则无法逐条回复。", hant: "僅用於回訪你的反饋，不用於行銷；無信箱則無法逐條回覆。", en: "Used only to follow up on your feedback, never for marketing; without an email we cannot reply individually." },
    "fb.type": { zh: "反馈类型", hant: "反饋類型", en: "Feedback type" },
    "fb.opt1": { zh: "功能建议", hant: "功能建議", en: "Feature request" },
    "fb.opt2": { zh: "缺陷", hant: "缺陷", en: "Bug" },
    "fb.opt3": { zh: "兼容问题", hant: "相容問題", en: "Compatibility issue" },
    "fb.body": { zh: "反馈内容", hant: "反饋內容", en: "Your message" },
    "fb.body.ph": { zh: "请描述：期望的功能 / 复现步骤 / 所用邮箱服务商与系统环境。", hant: "請描述：期望的功能 / 重現步驟 / 所用信箱服務商與系統環境。", en: "Please describe: the feature you want / steps to reproduce / your mail provider and system environment." },
    "fb.body.note": { zh: "表单不自动采集设备指纹或诊断数据；如需附诊断包，请先在客户端「导出诊断包」，再粘贴其摘要。", hant: "表單不自動採集裝置指紋或診斷資料；如需附診斷包，請先在用戶端「匯出診斷包」，再貼上其摘要。", en: "This form never collects device fingerprints or diagnostics; to attach a diagnostics package, export it in the client first and paste its summary here." },
    "fb.submit": { zh: "提交反馈", hant: "提交反饋", en: "Submit feedback" },
    "fb.submit.note.html": { zh: "📮 提交经加密信封直送官网接口（<code class=\"inline\">api/feedback/submit.php</code>），成功即显示「已收录」并生成编号（fb-时间-随机码），随后进入需求池复核流程（S1 官网反馈 → S2 复审 → 入池），全链可追溯。同一 IP 每小时限 5 条。", hant: "📮 提交經加密信封直送官網介面（<code class=\"inline\">api/feedback/submit.php</code>），成功即顯示「已收錄」並產生編號（fb-時間-隨機碼），隨後進入需求池複核流程（S1 官網反饋 → S2 複審 → 入池），全鏈可追溯。同一 IP 每小時限 5 條。", en: "📮 Submissions go straight to the site API (<code class=\"inline\">api/feedback/submit.php</code>) in an encrypted envelope; success shows \"Received\" with an ID (fb-time-random), then the review pipeline (S1 site feedback → S2 review → pool), fully traceable. Rate limit: 5 per IP per hour." },
    "fb.beta.note": { zh: "🧪 想尝鲜？在内容里写「报名公测」即可加入内测名单（beta 与正式版数据目录隔离）。", hant: "🧪 想嘗鮮？在內容裡寫「報名公測」即可加入內測名單（beta 與正式版資料目錄隔離）。", en: "🧪 Want early builds? Include \"beta signup\" in your message to join the beta list (beta and stable use isolated data directories)." },

    /* ---------- 隐私政策 ---------- */
    "pv.title": { zh: "隐私政策 · Jmail（v1.0）", hant: "隱私政策 · Jmail（v1.0）", en: "Privacy Policy · Jmail (v1.0)" },
    "pv.h1": { zh: "隐私政策", hant: "隱私政策", en: "Privacy Policy" },
    "pv.meta.html": { zh: "版本：v1.0 · 生效日期：<!-- 生效日期占位：待法务复核后替换 --><span>【生效日期占位】</span> · 历史版本永久存档于 <code class=\"inline\">/privacy/v1.0/</code>", hant: "版本：v1.0 · 生效日期：<!-- 生效日期佔位：待法務複核後替換 --><span>【生效日期佔位】</span> · 歷史版本永久存檔於 <code class=\"inline\">/privacy/v1.0/</code>", en: "Version: v1.0 · Effective date: <!-- placeholder, pending legal review --><span>【effective date placeholder】</span> · Historic versions permanently archived under <code class=\"inline\">/privacy/v1.0/</code>" },
    "pv.lead.html": { zh: "Jmail 以「本地优先」为产品底线。本政策说明我们对每一类数据的处理方式；核心承诺一句话——<strong>邮件是你的，只存在你的设备里。</strong>", hant: "Jmail 以「本地優先」為產品底線。本政策說明我們對每一類資料的處理方式；核心承諾一句話——<strong>郵件是你的，只存在你的裝置裡。</strong>", en: "Jmail draws the line at \"local-first\". This policy explains how every category of data is handled; the core promise in one sentence — <strong>your mail is yours and lives only on your devices.</strong>" },
    "pv.pledge.h2": { zh: "一、四条基本承诺", hant: "一、四條基本承諾", en: "1. Four basic commitments" },
    "pv.pledge1": { zh: "无广告", hant: "無廣告", en: "No ads" },
    "pv.pledge2": { zh: "不出售邮件数据", hant: "不出售郵件數據", en: "No selling of mail data" },
    "pv.pledge3": { zh: "邮件不经 Jmail 服务器中转", hant: "郵件不經 Jmail 伺服器中轉", en: "No relay through Jmail servers" },
    "pv.pledge4": { zh: "无行为遥测", hant: "無行為遙測", en: "No behavioral telemetry" },
    "pv.pledge.note": { zh: "除你自己的邮件服务商（收发同步）外，客户端唯一常规出站是 jmail.cn 的更新检查；该请求不携带任何设备标识与 cookie。", hant: "除你自己的郵件服務商（收發同步）外，用戶端唯一常規出站是 jmail.cn 的更新檢查；該請求不攜帶任何裝置標識與 cookie。", en: "Apart from your own mail provider (send/receive sync), the client's only routine outbound call is the jmail.cn update check; it carries no device identifiers and no cookies." },
    "pv.inventory.h2": { zh: "二、数据清单（逐类说明）", hant: "二、資料清單（逐類說明）", en: "2. Data inventory (category by category)" },
    "pv.th1": { zh: "数据类别", hant: "資料類別", en: "Category" },
    "pv.th2": { zh: "存放位置", hant: "存放位置", en: "Where it lives" },
    "pv.th3": { zh: "保护方式", hant: "保護方式", en: "How it's protected" },
    "pv.th4": { zh: "是否出站", hant: "是否出站", en: "Leaves the device?" },
    "pv.r1c1": { zh: "邮件正文 / 附件 / 索引", hant: "郵件正文 / 附件 / 索引", en: "Mail bodies / attachments / index" },
    "pv.r1c2.html": { zh: "仅存本机（<code class=\"inline\">jmail.db</code> + 附件目录）", hant: "僅存本機（<code class=\"inline\">jmail.db</code> + 附件目錄）", en: "On-device only (<code class=\"inline\">jmail.db</code> + attachment folders)" },
    "pv.r1c3": { zh: "数据库加密 + 附件逐文件加密落盘", hant: "資料庫加密 + 附件逐檔案加密落盤", en: "Encrypted database + per-file attachment encryption" },
    "pv.r1c4": { zh: "仅同步收发，目的地为你自己的邮件服务商", hant: "僅同步收發，目的地為你自己的郵件服務商", en: "Send/receive sync only, to your own mail provider" },
    "pv.r2c1": { zh: "账户凭据 / 授权码", hant: "帳戶憑證 / 授權碼", en: "Account credentials / app passwords" },
    "pv.r2c2.html": { zh: "本机 <code class=\"inline\">secrets.enc</code>", hant: "本機 <code class=\"inline\">secrets.enc</code>", en: "On-device <code class=\"inline\">secrets.enc</code>" },
    "pv.r2c3.html": { zh: "<strong>系统级加密</strong>：Windows DPAPI / Android Keystore / 鸿蒙 Asset Store；便携模式主密码", hant: "<strong>系統級加密</strong>：Windows DPAPI / Android Keystore / 鴻蒙 Asset Store；便攜模式主密碼", en: "<strong>OS-level encryption</strong>: Windows DPAPI / Android Keystore / HarmonyOS Asset Store; portable master password" },
    "pv.r2c4": { zh: "零出站", hant: "零出站", en: "Never" },
    "pv.r3c1": { zh: "OAuth 访问/刷新令牌", hant: "OAuth 存取/重新整理權杖", en: "OAuth access / refresh tokens" },
    "pv.r3c2": { zh: "本机密钥库", hant: "本機金鑰庫", en: "On-device keystore" },
    "pv.r3c3": { zh: "同上系统级加密", hant: "同上系統級加密", en: "OS-level encryption, as above" },
    "pv.r3c4": { zh: "仅令牌交换（Google / Microsoft）", hant: "僅權杖交換（Google / Microsoft）", en: "Token exchange only (Google / Microsoft)" },
    "pv.r4c1": { zh: "运行日志", hant: "執行日誌", en: "Runtime logs" },
    "pv.r4c2": { zh: "本机日志目录", hant: "本機日誌目錄", en: "On-device log folder" },
    "pv.r4c3": { zh: "分文件保存，邮箱地址 / IP 自动脱敏", hant: "分檔案保存，信箱地址 / IP 自動脫敏", en: "Per-file storage; email addresses / IPs auto-redacted" },
    "pv.r4c4": { zh: "零出站", hant: "零出站", en: "Never" },
    "pv.r5c1": { zh: "更新检查", hant: "更新檢查", en: "Update check" },
    "pv.r5c2": { zh: "内存", hant: "記憶體", en: "In memory" },
    "pv.r5c3": { zh: "无设备标识、无 cookie", hant: "無裝置標識、無 cookie", en: "No device identifiers, no cookies" },
    "pv.r5c4": { zh: "GET 更新清单 → jmail.cn", hant: "GET 更新清單 → jmail.cn", en: "GET the update feed → jmail.cn" },
    "pv.r6c1": { zh: "推送（移动端可选）", hant: "推送（行動端可選）", en: "Push (mobile, optional)" },
    "pv.r6c3.html": { zh: "<strong>opt-in 默认关</strong>；中继零邮件内容，仅「账户 X 有变化」唤醒信号", hant: "<strong>opt-in 預設關</strong>；中繼零郵件內容，僅「帳戶 X 有變化」喚醒訊號", en: "<strong>Opt-in, off by default</strong>; the relay carries zero mail content — only an \"account changed\" wake signal" },
    "pv.r6c4": { zh: "仅在用户主动开启后", hant: "僅在使用者主動開啟後", en: "Only after you enable it" },
    "pv.r7c1": { zh: "崩溃统计", hant: "崩潰統計", en: "Crash statistics" },
    "pv.r7c3.html": { zh: "<strong>opt-in 默认关</strong>，无同意不上传一字节；匿名安装 ID，地址脱敏", hant: "<strong>opt-in 預設關</strong>，無同意不上傳一位元組；匿名安裝 ID，地址脫敏", en: "<strong>Opt-in, off by default</strong> — without consent not one byte uploads; anonymous install ID, addresses redacted" },
    "pv.r7c4": { zh: "仅在用户主动开启后 → jmail.cn 自建接收端", hant: "僅在使用者主動開啟後 → jmail.cn 自建接收端", en: "Only after you enable it → Jmail's own collector" },
    "pv.r8c1": { zh: "行为遥测 / 广告数据", hant: "行為遙測 / 廣告數據", en: "Behavioral telemetry / ad data" },
    "pv.r8c2": { zh: "不存在", hant: "不存在", en: "Does not exist" },
    "pv.r8c3": { zh: "本承诺写入隐私政策", hant: "本承諾寫入隱私政策", en: "This commitment is part of the policy" },
    "pv.inventory.note": { zh: "以上清单口径与客户端实际实现一致（协议与安全规范之隐私数据清单）。", hant: "以上清單口徑與用戶端實際實現一致（協定與安全規範之隱私資料清單）。", en: "This inventory matches the client's actual implementation (privacy data inventory in the protocol & security spec)." },
    "pv.third.h2": { zh: "三、第三方共享", hant: "三、第三方共享", en: "3. Third-party sharing" },
    "pv.third.p": { zh: "默认无第三方数据共享。仅在以下情形涉及第三方，且不涉及你的邮件内容：", hant: "預設無第三方資料共享。僅在以下情形涉及第三方，且不涉及你的郵件內容：", en: "No third-party data sharing by default. Third parties appear only in the cases below, and never touch your mail content:" },
    "pv.third.b1": { zh: "厂商推送 SDK（国内移动端，opt-in）", hant: "廠商推送 SDK（國內行動端，opt-in）", en: "Vendor push SDKs (China Android, opt-in)" },
    "pv.third.b2": { zh: "Google FCM（Play 版，opt-in）", hant: "Google FCM（Play 版，opt-in）", en: "Google FCM (Play build, opt-in)" },
    "pv.third.b3": { zh: "华为 Push Kit（鸿蒙，opt-in）", hant: "華為 Push Kit（鴻蒙，opt-in）", en: "Huawei Push Kit (HarmonyOS, opt-in)" },
    "pv.third.b4": { zh: "WebView2 运行时（Windows 本机渲染组件）", hant: "WebView2 執行時（Windows 本機渲染元件）", en: "WebView2 runtime (Windows local rendering component)" },
    "pv.third.note": { zh: "增值服务（如未来上线）的数据边界将以正式公告与本政策更新为准。", hant: "加值服務（如未來上線）的資料邊界將以正式公告與本政策更新為準。", en: "Data boundaries for future paid services will be defined by their official announcements and updates to this policy." },
    "pv.diag.h2": { zh: "四、诊断数据不传第三方", hant: "四、診斷資料不傳第三方", en: "4. Diagnostics never go to third parties" },
    "pv.diag.p.html": { zh: "诊断包由你从客户端「导出诊断包」主动生成并自行附上（反馈表单不自动采集）；崩溃数据仅送往 Jmail 自建接收端，<strong>不传输、不共享给任何第三方</strong>，保留期不超过 90 天，并可在客户端「清除全部崩溃数据」联动服务端删除。", hant: "診斷包由你從用戶端「匯出診斷包」主動產生並自行附上（反饋表單不自動採集）；崩潰資料僅送往 Jmail 自建接收端，<strong>不傳輸、不共享給任何第三方</strong>，保留期不超過 90 天，並可在用戶端「清除全部崩潰資料」聯動伺服器端刪除。", en: "Diagnostics packages are generated by you via \"Export diagnostics\" in the client and attached by you (the feedback form never auto-collects); crash data goes only to Jmail's own collector, is <strong>never transmitted or shared with any third party</strong>, is retained at most 90 days, and can be deleted server-side together via the client's \"Clear all crash data\"." },
    "pv.rights.h2": { zh: "五、你的权利", hant: "五、你的權利", en: "5. Your rights" },
    "pv.rights.p": { zh: "✅ 一键导出全部邮件为 EML / MBOX　✅ 删除本地全部数据（卸载即净）　✅ 随时关闭崩溃上报与推送", hant: "✅ 一鍵匯出全部郵件為 EML / MBOX　✅ 刪除本地全部資料（解除安裝即淨）　✅ 隨時關閉崩潰上報與推送", en: "✅ Export all mail to EML / MBOX in one click　✅ Delete all local data (uninstall = clean)　✅ Turn off crash reporting and push anytime" },
    "pv.change.h2": { zh: "六、政策变更", hant: "六、政策變更", en: "6. Policy changes" },
    "pv.change.p": { zh: "重大变更经法务复核后版本号 +1 并在此公示，历史版本永久存档可回溯；应用内将在下次启动时提示重大变更。", hant: "重大變更經法務複核後版本號 +1 並在此公示，歷史版本永久存檔可回溯；應用內將在下次啟動時提示重大變更。", en: "Material changes are legally reviewed, bump the version by +1 and are published here; historic versions stay permanently retrievable, and the app flags material changes at next launch." },

    /* ---------- 404 ---------- */
    "nf.title": { zh: "页面未找到（404） · Jmail", hant: "頁面未找到（404） · Jmail", en: "Page not found (404) · Jmail" },
    "nf.lead": { zh: "这封邮件……不是，这个页面不存在。", hant: "這封郵件……不是，這個頁面不存在。", en: "This email… rather — this page does not exist." },
    "nf.home": { zh: "返回首页", hant: "返回首頁", en: "Back to home" },
    "nf.download": { zh: "前往下载", hant: "前往下載", en: "Get the download" },

    /* ---------- Pro ---------- */
    "pro.title": { zh: "Jmail Pro · 效率与扩展（¥60/年 · ¥198 买断）", hant: "Jmail Pro · 效率與擴展（¥60/年 · ¥198 買斷）", en: "Jmail Pro · efficiency & extensions (¥60/yr · ¥198 lifetime)" },
    "pro.h1": { zh: "Jmail Pro", hant: "Jmail Pro", en: "Jmail Pro" },
    "pro.sub": { zh: "Pro 只卖「效率与扩展」；安全与隐私基线永远免费", hant: "Pro 只賣「效率與擴展」；安全與隱私基線永遠免費", en: "Pro sells only \"efficiency and extensions\"; the security & privacy baseline stays free forever" },
    "pro.badge": { zh: "🧪 公测期购买暂未开放 · 定价已定，开通时间以官网公告为准", hant: "🧪 公測期購買暫未開放 · 定價已定，開通時間以官網公告為準", en: "🧪 Purchases not open during the public beta · pricing is final; availability follows site announcements" },
    "pro.free.h3": { zh: "免费版", hant: "免費版", en: "Free" },
    "pro.free.num": { zh: "¥0", hant: "¥0", en: "¥0" },
    "pro.free.note": { zh: "公测版全功能免费体验", hant: "公測版全功能免費體驗", en: "Full-featured, free during the beta" },
    "pro.year.h3": { zh: "订阅 · 年付", hant: "訂閱 · 年付", en: "Subscription · yearly" },
    "pro.year.num": { zh: "¥60", hant: "¥60", en: "¥60" },
    "pro.year.unit": { zh: " / 年", hant: " / 年", en: " / yr" },
    "pro.year.note": { zh: "公测期首年 ¥48", hant: "公測期首年 ¥48", en: "First year ¥48 during beta" },
    "pro.month.h3": { zh: "订阅 · 月付", hant: "訂閱 · 月付", en: "Subscription · monthly" },
    "pro.month.num": { zh: "¥12", hant: "¥12", en: "¥12" },
    "pro.month.unit": { zh: " / 月", hant: " / 月", en: " / mo" },
    "pro.month.note": { zh: "试用入口", hant: "試用入口", en: "Trial entry" },
    "pro.life.h3": { zh: "买断制", hant: "買斷制", en: "Lifetime" },
    "pro.life.num": { zh: "¥198", hant: "¥198", en: "¥198" },
    "pro.life.note": { zh: "含 3 年更新，之后可选续", hant: "含 3 年更新，之後可選續", en: "Includes 3 years of updates, renewable after" },
    "pro.buy": { zh: "公测后开放购买", hant: "公測後開放購買", en: "Available after the beta" },
    "pro.table.h2": { zh: "免费 / Pro 能力对照", hant: "免費 / Pro 能力對照", en: "Free vs Pro" },
    "pro.th1": { zh: "能力", hant: "能力", en: "Capability" },
    "pro.th2": { zh: "免费", hant: "免費", en: "Free" },
    "pro.th3": { zh: "Pro", hant: "Pro", en: "Pro" },
    "pro.r1c1": { zh: "账户数", hant: "帳戶數", en: "Mail accounts" },
    "pro.r1c2": { zh: "5 个", hant: "5 個", en: "5 accounts" },
    "pro.r1c3": { zh: "不限", hant: "不限", en: "Unlimited" },
    "pro.r2c1": { zh: "收件规则", hant: "收件規則", en: "Incoming rules" },
    "pro.r2c2": { zh: "10 条 · 单条件单动作", hant: "10 條 · 單條件單動作", en: "10 rules · single condition/action" },
    "pro.r2c3": { zh: "不限 · 多条件多动作 · 正则 · 规则链", hant: "不限 · 多條件多動作 · 正規表示式 · 規則鏈", en: "Unlimited · multi-condition/action · regex · rule chains" },
    "pro.r3c1": { zh: "主题", hant: "主題", en: "Themes" },
    "pro.r3c2": { zh: "亮 / 暗 2 套", hant: "亮 / 暗 2 套", en: "Light / dark" },
    "pro.r3c3": { zh: "全部主题 + 自定义色", hant: "全部主題 + 自訂色", en: "All themes + custom colors" },
    "pro.r4c1": { zh: "应用锁 / 生物识别", hant: "應用鎖 / 生物辨識", en: "App lock / biometrics" },
    "pro.r4c2": { zh: "便携主密码（安全基线，免费）", hant: "便攜主密碼（安全基線，免費）", en: "Portable master password (free baseline)" },
    "pro.r4c3": { zh: "应用锁 + 生物识别", hant: "應用鎖 + 生物辨識", en: "App lock + biometrics" },
    "pro.r5c1": { zh: "定时发送 / 稍后发送", hant: "定時傳送 / 稍後傳送", en: "Scheduled / snoozed sending" },
    "pro.r5c2": { zh: "支持", hant: "支援", en: "Included" },
    "pro.r5c3": { zh: "支持", hant: "支援", en: "Included" },
    "pro.r6c1": { zh: "智能通知 · 追踪像素报告", hant: "智慧通知 · 追蹤像素報告", en: "Smart notifications · tracking-pixel reports" },
    "pro.r6c2": { zh: "基础防护", hant: "基礎防護", en: "Basic protection" },
    "pro.r6c3": { zh: "完整能力", hant: "完整能力", en: "Full capability" },
    "pro.r7c1": { zh: "设备数", hant: "裝置數", en: "Devices" },
    "pro.r7c2": { zh: "不限（本地无账号）", hant: "不限（本地無帳號）", en: "Unlimited (local, no account)" },
    "pro.r7c3": { zh: "1 个 Pro 账号 ≤ 5 台", hant: "1 個 Pro 帳號 ≤ 5 臺", en: "1 Pro account ≤ 5 devices" },
    "pro.r8c1": { zh: "支持", hant: "支援", en: "Support" },
    "pro.r8c2": { zh: "社区 / 文档", hant: "社區 / 文檔", en: "Community / docs" },
    "pro.r8c3": { zh: "优先邮件支持", hant: "優先郵件支援", en: "Priority email support" },
    "pro.pledge.h2": { zh: "不变的红线", hant: "不變的紅線", en: "The lines that never move" },
    "pro.pledge.lead": { zh: "收入只来自 Pro；以下承诺写入隐私政策，买断与订阅都不改变：", hant: "收入只來自 Pro；以下承諾寫入隱私政策，買斷與訂閱都不改變：", en: "Revenue comes only from Pro; these promises are written into the privacy policy and hold for both subscriptions and lifetime licenses:" },
    "pro.pledge1": { zh: "无广告", hant: "無廣告", en: "No ads" },
    "pro.pledge2": { zh: "不出售邮件数据", hant: "不出售郵件數據", en: "No selling of mail data" },
    "pro.pledge3": { zh: "邮件不经 Jmail 服务器中转", hant: "郵件不經 Jmail 伺服器中轉", en: "No relay through Jmail servers" },
    "pro.faq.h2": { zh: "Pro 常见问题", hant: "Pro 常見問題", en: "Pro FAQ" },
    "pro.faq1.q": { zh: "现在能买吗？", hant: "現在能買嗎？", en: "Can I buy it now?" },
    "pro.faq1.a": { zh: "暂未开放。公测期全功能免费；支付渠道（微信 / 支付宝 / 商店 IAP）在公测正式开通时上线，届时本页可直接购买并在应用内兑换激活码。", hant: "暫未開放。公測期全功能免費；支付渠道（微信 / 支付寶 / 商店 IAP）在公測正式開通時上線，屆時本頁可直接購買並在應用內兌換啟用碼。", en: "Not yet. Everything is free during the beta; payment channels (WeChat / Alipay / store IAP) go live when Pro opens — you'll buy here and redeem an activation code in the app." },
    "pro.faq2.q": { zh: "鸿蒙端怎么携带 Pro 权益？", hant: "鴻蒙端怎麼攜帶 Pro 權益？", en: "How does HarmonyOS carry Pro entitlements?" },
    "pro.faq2.a": { zh: "双通道：华为账号 Login Kit（可选）+ 激活码（邮箱 + 订单号）；不与邮件账户绑定，非必需登录。", hant: "雙通道：華為帳號 Login Kit（可選）+ 啟用碼（信箱 + 訂單號）；不與郵件帳戶綁定，非必需登入。", en: "Two channels: Huawei Login Kit (optional) plus activation codes (email + order number); never bound to a mail account, sign-in never required." }
  };

  /* ---------- 引擎（zh 默认 · zh→hant→en 循环） ---------- */
  var LANGS = ["zh", "hant", "en"];
  var LANG_LABEL = { zh: "繁", hant: "EN", en: "中" };   // 按钮显示“下一语言”
  var LANG_HTML = { zh: "zh-CN", hant: "zh-Hant", en: "en" };

  function current() {
    try {
      var v = localStorage.getItem("jmail-lang");
      if (v === "en" || v === "hant") return v;
    } catch (e) { /* file:// 隐私模式忽略 */ }
    return "zh";
  }
  function t(key) {
    var e = DICT[key];
    if (!e) return null;
    var lang = current();
    return e[lang] != null ? e[lang] : e.zh;
  }
  function apply() {
    var lang = current();
    document.documentElement.lang = LANG_HTML[lang] || "zh-CN";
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
    if (btn) btn.textContent = LANG_LABEL[current()] || "繁";
  }
  function init() {
    var btn = document.getElementById("lang-toggle");
    if (btn) {
      btn.addEventListener("click", function () {
        var idx = LANGS.indexOf(current());
        var next = LANGS[(idx + 1) % LANGS.length];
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
