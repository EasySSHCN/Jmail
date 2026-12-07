/* ============================================================
   Jmail 官网脚本 · assets/site.js
   职责：① 导航高亮（按 body[data-page] 匹配 nav[data-nav]）
        ② 主题切换（dark class + localStorage，配合 <head> 内联预置防闪烁）
        ③ 下载/购买占位按钮事件（data-download / data-coming-soon → toast）
   纯原生 JS，零依赖，file:// 直开可用
   ============================================================ */
(function () {
  "use strict";

  /* ---------- i18n 桥（i18n.js 先于本脚本加载，注册 window.JM_T） ---------- */
  function JM(key, fallback) {
    try {
      if (typeof window.JM_T === "function") {
        var v = window.JM_T(key);
        if (v) return v;
      }
    } catch (e) { /* 忽略 */ }
    return fallback;
  }

  /* ---------- ② 主题切换 ---------- */
  function isDark() {
    return document.documentElement.classList.contains("dark");
  }
  function bindThemeBtn() {
    var btn = document.getElementById("theme-toggle");
    if (!btn) return;
    function label() {
      btn.textContent = isDark() ? JM("theme.toLight", "☀️ 浅色") : JM("theme.toDark", "🌙 深色");
      btn.setAttribute("aria-label", JM("aria.theme", "切换深浅主题"));
    }
    label();
    // 语言切换时刷新主题按钮文案（i18n.js 调用）
    window.JM_ONLANGCHANGE = function () { label(); };
    btn.addEventListener("click", function () {
      var dark = document.documentElement.classList.toggle("dark");
      try { localStorage.setItem("jmail-theme", dark ? "dark" : "light"); } catch (e) { /* file:// 隐私模式忽略 */ }
      label();
    });
  }

  /* ---------- ① 导航高亮 ---------- */
  function highlightNav() {
    var page = document.body.getAttribute("data-page");
    if (!page) return;
    var links = document.querySelectorAll(".site-nav a[data-nav]");
    for (var i = 0; i < links.length; i++) {
      if (links[i].getAttribute("data-nav") === page) {
        links[i].setAttribute("aria-current", "page");
      }
    }
  }

  /* ---------- ③ 占位按钮事件 ---------- */
  var toastTimer = null;
  function showToast(msg) {
    var t = document.getElementById("site-toast");
    if (!t) {
      t = document.createElement("div");
      t.id = "site-toast";
      t.className = "toast";
      t.setAttribute("role", "status");
      document.body.appendChild(t);
    }
    t.textContent = msg;
    t.classList.add("show");
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(function () { t.classList.remove("show"); }, 4500);
  }

  function bindPlaceholderActions() {
    // 下载按钮（v0.1.5 公测版上线）：Windows=官网自营直链；APK/HAP 保持公测占位
    var WIN_DL = "https://jmail.cn/downloads/Jmail-0.1.5.exe";
    var WIN_SHA = "3b961885d23099ebff12a88f9c495876d6d4416e4136b6bc16e0fddc92d07075";
    var dl = document.querySelectorAll("a[data-download]");
    for (var i = 0; i < dl.length; i++) {
      (function (a) {
        var plat = a.getAttribute("data-download");
        if (plat === "win") {
          a.setAttribute("href", WIN_DL);
          a.setAttribute("download", "Jmail-0.1.5.exe");
          var badge = a.parentElement.querySelector(".dl-sha");
          if (badge) badge.textContent = "v0.1.5 公测版 · 20.3MB · SHA256 " + WIN_SHA.slice(0, 16) + "…";
          a.addEventListener("click", function () {
            showToast(JM("msg.dlStarted", "下载已开始：Jmail-0.1.5.exe（公测版）。首次运行 SmartScreen 提示选「仍要运行」。"));
          });
        } else {
          a.addEventListener("click", function (ev) {
            ev.preventDefault();
            showToast(JM("msg.downloadSoon", "该平台安装包构建中——欢迎到「反馈」页报名移动端公测。"));
          });
        }
      })(dl[i]);
    }
    // 购买按钮：占位「公测后开放」
    var buy = document.querySelectorAll("[data-coming-soon]");
    for (var j = 0; j < buy.length; j++) {
      buy[j].addEventListener("click", function (ev) {
        if (buy[j].tagName === "A" && buy[j].getAttribute("href") === "#") ev.preventDefault();
        showToast(JM("msg.comingSoon", "购买功能将在公测后开放，敬请期待。"));
      });
    }
  }

  /* ---------- feedback.html：mailto 占位提交 ---------- */
  function bindFeedbackForm() {
    var form = document.getElementById("feedback-form");
    if (!form) return;
    form.addEventListener("submit", function (ev) {
      ev.preventDefault();
      var type = document.getElementById("fb-type");
      var nick = document.getElementById("fb-nick");
      var mail = document.getElementById("fb-mail");
      var body = document.getElementById("fb-body");
      var subject = "[Jmail反馈][" + (type ? type.value : "功能建议") + "]" +
        (nick && nick.value ? nick.value : "匿名用户");
      var text = "类型：" + (type ? type.value : "") + "\n昵称：" + (nick && nick.value ? nick.value : "匿名") +
        "\n邮箱：" + (mail && mail.value ? mail.value : "未填写") + "\n内容：\n" + (body ? body.value : "");
      // 占位动作：正式提交接口部署后替换为 API 调用（进入 S1→S2→需求池）
      window.location.href = "mailto:support@jmail.cn?subject=" + encodeURIComponent(subject) +
        "&body=" + encodeURIComponent(text);
      showToast(JM("msg.mailto", "已唤起邮件客户端（mailto 占位通道）。正式提交接口部署后启用，反馈将进入需求池复核流程（S1→S2→入池）。"));
    });
  }

  document.addEventListener("DOMContentLoaded", function () {
    bindThemeBtn();
    highlightNav();
    bindPlaceholderActions();
    bindFeedbackForm();
  });
})();
