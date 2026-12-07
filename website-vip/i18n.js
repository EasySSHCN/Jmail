/* ============================================================
   Jmail VIP 站 i18n · i18n.js（引擎与主站 assets/i18n.js 同源复制维护）
   ① 中/英字典（VIP 站 data-i18n 键 + API 错误提示映射）
   ② 语言引擎（zh 默认 / EN 切换，localStorage('jmail-lang') 记忆）
   ============================================================ */
(function () {
  "use strict";

  var DICT = {
    /* ---------- 公共 ---------- */
    "nav.home": { zh: "首页", en: "Home" },
    "nav.benefits": { zh: "权益", en: "Benefits" },
    "nav.pricing": { zh: "定价", en: "Pricing" },
    "nav.register": { zh: "注册", en: "Sign up" },
    "nav.login": { zh: "登录", en: "Log in" },
    "nav.member": { zh: "会员中心", en: "Member Center" },
    "nav.logout": { zh: "退出", en: "Sign out" },
    "aria.theme": { zh: "切换深浅主题", en: "Toggle light/dark theme" },
    "aria.lang": { zh: "切换语言", en: "Toggle language" },
    "theme.toDark": { zh: "🌙 深色", en: "🌙 Dark" },
    "theme.toLight": { zh: "☀️ 浅色", en: "☀️ Light" },
    "vip.footer.copyright": { zh: "© 2026 Jmail VIP · jmail.vip", en: "© 2026 Jmail VIP · jmail.vip" },
    "vip.footer.antifake": { zh: "🔒 防假冒提示：Jmail VIP 会员服务只通过 jmail.vip 提供。", en: "🔒 Anti-impersonation notice: the Jmail VIP membership service is provided only through jmail.vip." },

    /* ---------- VIP 首页 ---------- */
    "vip.title": { zh: "Jmail VIP 会员 · jmail.vip", en: "Jmail VIP Membership · jmail.vip" },
    "vip.h1": { zh: "Jmail VIP 会员", en: "Jmail VIP Membership" },
    "vip.sub": { zh: "为热爱 Jmail 的你，准备多一点专属与先行", en: "A little extra, for the people who love Jmail" },
    "vip.cta.register": { zh: "注册 VIP 会员", en: "Sign up for VIP" },
    "vip.cta.login": { zh: "登录会员中心", en: "Member login" },
    "vip.hero.note": { zh: "Jmail VIP 是邮件客户端 Jmail（捷妹儿）的会员计划；定价即将公布，先注册先受益。", en: "Jmail VIP is the membership program for Jmail, the local-first email client. Pricing is coming soon — sign up early to lock in your spot." },
    "vip.trust1": { zh: "本地优先，邮件在自己手里", en: "Local-first: your mail stays yours" },
    "vip.trust2": { zh: "永不广告", en: "No ads, ever" },
    "vip.trust3": { zh: "不卖数据", en: "No data selling" },
    "vip.trust4": { zh: "VIP 增值体验，不动数据主权", en: "VIP adds experience, not data ownership trade-offs" },
    "vip.benefits.h2": { zh: "专属权益", en: "Member benefits" },
    "vip.benefits.lead": { zh: "以下为 Jmail VIP 会员规划中的权益方向，最终权益清单以正式上线公告为准。", en: "The directions below are planned benefit areas; the final list will be defined in the launch announcement." },
    "vip.b1.h3": { zh: "高级功能抢先体验", en: "Early access to advanced features" },
    "vip.b1.p": { zh: "VIP 会员优先试用新功能与 Beta 通道，重要更新第一时间推送，你的反馈直接影响产品走向。", en: "VIP members try new features and the Beta channel first, get major updates pushed immediately, and their feedback steers the product." },
    "vip.b2.h3": { zh: "专属客服通道", en: "Dedicated support channel" },
    "vip.b2.p": { zh: "会员专属支持入口，问题更快响应、更快跟进，使用中的疑难有专人协助排查。", en: "A members-only support lane with faster responses, faster follow-ups, and a real person for the hard cases." },
    "vip.b3.h3": { zh: "会员身份标识", en: "Member identity badge" },
    "vip.b3.p": { zh: "会员中心专属标识与权益凭证，属于 Jmail 早期支持者的专属荣誉。", en: "An exclusive badge and benefit credentials in the Member Center — an honor reserved for early Jmail supporters." },
    "vip.benefits.note": { zh: "能力对照与已交付明细以正式上线公告为准（对照表反映当前已交付能力，开发中能力随版本更新逐步兑现）。", en: "The capability comparison and shipped details follow the official launch announcement (the comparison reflects current delivered capabilities; work-in-progress items land with upcoming releases)." },
    "vip.pricing.h2": { zh: "定价", en: "Pricing" },
    "vip.pricing.lead.html": { zh: "定价方案<strong>即将公布</strong>。上线后将支持订阅与买断等多种方式，公测期注册用户将获得专属优惠。", en: "Pricing will be <strong>announced soon</strong>. Subscriptions, one-time purchases and more will be supported; beta-phase members get exclusive discounts." },
    "vip.p1.h3": { zh: "📌 定价方案", en: "📌 Pricing plan" },
    "vip.p1.p": { zh: "即将公布。权益、时长与价格组合以正式公告为准；支付与激活服务随产品节奏开放。", en: "Coming soon. Benefits, durations and price tiers follow the official announcement; payment and activation open with the product roadmap." },
    "vip.p2.h3": { zh: "🎁 先注册，先受益", en: "🎁 Sign up early, benefit early" },
    "vip.p2.p": { zh: "现在即可免费注册 VIP 会员账号锁定名额；定价公布后，早期注册用户享有优先权益。", en: "You can register a free VIP account right now to lock in your spot; early registrants get priority benefits once pricing lands." },
    "vip.start.h2": { zh: "开始使用", en: "Get started" },
    "vip.start.lead": { zh: "注册只需一个邮箱：设置密码 + 图形验证码，全程 HTTPS。", en: "All you need is one email address: pick a password, pass the image captcha — all over HTTPS." },
    "vip.start.register": { zh: "立即注册", en: "Sign up now" },
    "vip.start.login": { zh: "已有账号 · 登录", en: "Have an account · Log in" },
    "vip.antifake.html": { zh: "🔒 防假冒提示：Jmail VIP 会员服务只通过 <strong>jmail.vip</strong> 提供。", en: "🔒 Anti-impersonation notice: the Jmail VIP membership service is provided only through <strong>jmail.vip</strong>." },

    /* ---------- 注册页 ---------- */
    "vip.reg.title": { zh: "注册 VIP 会员 · Jmail VIP", en: "Sign up for VIP · Jmail VIP" },
    "vip.reg.h2": { zh: "注册 VIP 会员", en: "Sign up for VIP" },
    "vip.reg.note": { zh: "只需一个邮箱。密码至少 8 位；定价公布前注册免费。", en: "Just one email address. Passwords are 8+ characters; registration is free before pricing launches." },
    "vip.reg.email": { zh: "邮箱", en: "Email" },
    "vip.reg.email.ph": { zh: "you@example.com", en: "you@example.com" },
    "vip.reg.pass": { zh: "密码", en: "Password" },
    "vip.reg.pass.ph": { zh: "至少 8 位", en: "At least 8 characters" },
    "vip.reg.pass2": { zh: "确认密码", en: "Confirm password" },
    "vip.reg.pass2.ph": { zh: "再输入一次", en: "Type it once more" },
    "vip.reg.captcha": { zh: "图形验证码", en: "Image captcha" },
    "vip.reg.captcha.ph": { zh: "输入右侧字符", en: "Type the characters shown" },
    "vip.reg.captcha.note": { zh: "看不清？点击图片刷新。", en: "Hard to read? Click the image to refresh." },
    "vip.reg.submit": { zh: "注册", en: "Sign up" },
    "vip.reg.submitting": { zh: "提交中…", en: "Submitting…" },
    "vip.reg.hint.login": { zh: "已有账号？", en: "Already have an account?" },
    "vip.reg.hint.loginlink": { zh: "直接登录", en: "Log in instead" },

    /* ---------- 登录页 ---------- */
    "vip.login.title": { zh: "登录 · Jmail VIP", en: "Log in · Jmail VIP" },
    "vip.login.h2": { zh: "登录", en: "Log in" },
    "vip.login.regok": { zh: "注册成功，请登录。", en: "Registration complete — please log in." },
    "vip.login.email": { zh: "邮箱", en: "Email" },
    "vip.login.pass": { zh: "密码", en: "Password" },
    "vip.login.pass.ph": { zh: "你的密码", en: "Your password" },
    "vip.login.captcha": { zh: "图形验证码", en: "Image captcha" },
    "vip.login.captcha.ph": { zh: "输入右侧字符", en: "Type the characters shown" },
    "vip.login.captcha.note": { zh: "看不清？点击图片刷新。", en: "Hard to read? Click the image to refresh." },
    "vip.login.submit": { zh: "登录", en: "Log in" },
    "vip.login.submitting": { zh: "登录中…", en: "Logging in…" },
    "vip.login.hint.signup": { zh: "还没有账号？", en: "No account yet?" },
    "vip.login.hint.signuplink": { zh: "注册 VIP 会员", en: "Sign up for VIP" },

    /* ---------- 会员中心 ---------- */
    "vip.member.title": { zh: "会员中心 · Jmail VIP", en: "Member Center · Jmail VIP" },
    "vip.member.loading": { zh: "正在验证登录状态…", en: "Verifying your session…" },
    "vip.member.h2": { zh: "会员中心", en: "Member Center" },
    "vip.member.welcome": { zh: "欢迎回来，", en: "Welcome back, " },
    "vip.member.info.h3": { zh: "会员信息", en: "Membership" },
    "vip.member.level": { zh: "会员等级", en: "Tier" },
    "vip.member.expire": { zh: "有效期至", en: "Valid until" },
    "vip.member.expire.open": { zh: "长期有效（定价公布前）", en: "Open-ended (until pricing launches)" },
    "vip.member.account.h3": { zh: "账户信息", en: "Account" },
    "vip.member.email": { zh: "注册邮箱", en: "Email" },
    "vip.member.created": { zh: "注册时间", en: "Registered" },
    "vip.member.perks.h3": { zh: "我的权益", en: "My benefits" },
    "vip.member.perk1.h3": { zh: "高级功能抢先体验", en: "Early access to advanced features" },
    "vip.member.perkp": { zh: "权益上线后在此展示与领取。定价与权益细则即将公布。", en: "Benefits appear here for claiming once they launch. Pricing and details are coming soon." },
    "vip.member.perk2.h3": { zh: "专属客服通道", en: "Dedicated support channel" },
    "vip.member.perk3.h3": { zh: "会员身份标识", en: "Member identity badge" },
    "vip.member.logout": { zh: "退出登录", en: "Sign out" },
    "vip.member.verifyfail": { zh: "验证失败，请稍后刷新重试。", en: "Verification failed — refresh and try again shortly." },

    /* ---------- API 错误提示（前端侧映射：zh 服务器消息 → 本地化文案） ---------- */
    "vip.err.captcha": { zh: "验证码不正确或已过期，请刷新后重试。", en: "Captcha is wrong or expired — refresh and try again." },
    "vip.err.email": { zh: "邮箱格式不正确。", en: "That email address doesn't look valid." },
    "vip.err.shortpass": { zh: "密码至少 8 位（最长 72 位）。", en: "Passwords are 8–72 characters." },
    "vip.err.mismatch": { zh: "两次输入的密码不一致。", en: "The two passwords don't match." },
    "vip.err.fillall": { zh: "请填写完整所有字段。", en: "Please fill in every field." },
    "vip.err.exists": { zh: "该邮箱已注册，请直接登录。", en: "That email is already registered — please log in." },
    "vip.err.ratelimit": { zh: "注册过于频繁，请 10 分钟后再试。", en: "Too many sign-up attempts — try again in 10 minutes." },
    "vip.err.ratelimitlogin": { zh: "尝试过于频繁，请 10 分钟后再试。", en: "Too many attempts — try again in 10 minutes." },
    "vip.err.badcred": { zh: "邮箱或密码不正确。", en: "Email or password is incorrect." },
    "vip.err.server": { zh: "服务暂时不可用，请稍后重试。", en: "The service is temporarily unavailable — please try again later." },
    "vip.err.session": { zh: "登录状态无效，请重新登录。", en: "Your session is no longer valid — please log in again." },
    "vip.err.network": { zh: "网络异常，请稍后重试。", en: "Network hiccup — please try again later." }
  };

  /* 服务端 zh 消息 → 字典键（API 错误提示本地化映射） */
  var SRV_MAP = {
    "验证码不正确或已过期，请刷新后重试。": "vip.err.captcha",
    "邮箱格式不正确。": "vip.err.email",
    "密码至少 8 位（最长 72 位）。": "vip.err.shortpass",
    "该邮箱已注册，请直接登录。": "vip.err.exists",
    "注册过于频繁，请 10 分钟后再试。": "vip.err.ratelimit",
    "尝试过于频繁，请 10 分钟后再试。": "vip.err.ratelimitlogin",
    "邮箱或密码不正确。": "vip.err.badcred",
    "服务暂时不可用，请稍后重试。": "vip.err.server",
    "未登录或登录已过期。": "vip.err.session",
    "登录状态无效，请重新登录。": "vip.err.session",
    "登录已过期，请重新登录。": "vip.err.session"
  };

  function current() {
    try { return localStorage.getItem("jmail-lang") === "en" ? "en" : "zh"; } catch (e) { return "zh"; }
  }
  function t(key) {
    var e = DICT[key];
    if (!e) return null;
    var lang = current();
    return e[lang] != null ? e[lang] : e.zh;
  }
  /* 服务端消息本地化：zh 精确匹配映射键；未命中原样返回 */
  function srv(msg) {
    var key = SRV_MAP[msg];
    if (key) { var v = t(key); if (v) return v; }
    return msg;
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
    window.JM_SRV = srv;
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
        try { localStorage.setItem("jmail-lang", next); } catch (e) { /* 忽略 */ }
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
