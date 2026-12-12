/* ============================================================
   Jmail 官网脚本 · assets/site.js（M1-W37 梳理版）
   职责：① 导航高亮（按 body[data-page] 匹配 nav[data-nav]）
         ② 主题切换（dark class + localStorage，配合 <head> 内联预置防闪烁）
         ③ 下载/购买按钮事件（data-download / data-coming-soon → toast）
         ④ 反馈表单加密信封提交（WebCrypto AES-256-GCM + HMAC-SHA256 →
            api/feedback/submit.php；file:// 预览降级 mailto）
   纯原生 JS，零依赖，file:// 直开可用；文案 i18n 键见 assets/i18n.js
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
    // 下载按钮（v0.8.2 正式版上线）：Windows=官网自营直链；Android=cn APK 官网直下（arm64）；鸿蒙=signed HAP sideload 官网直下
    var WIN_DL = "https://jmail.cn/downloads/Jmail-0.8.2.exe";
    var WIN_SHA = "a085f6c593a6cf419601bd0350e5a22dad1a3349a1d0720be51abf5fbd38869e";
    var APK_DL = "https://jmail.cn/downloads/Jmail-0.8.2-cn-arm64.apk";
    var HAP_DL = "https://jmail.cn/downloads/Jmail-0.8.2-harmony-signed.hap";
    var dl = document.querySelectorAll("a[data-download]");
    for (var i = 0; i < dl.length; i++) {
      (function (a) {
        var plat = a.getAttribute("data-download");
        if (plat === "win") {
          a.setAttribute("href", WIN_DL);
          a.setAttribute("download", "Jmail-0.8.2.exe");
          var badge = a.parentElement.querySelector(".dl-sha");
          if (badge) badge.textContent = "v0.8.2 正式版 · 19.91MB · SHA256 " + WIN_SHA.slice(0, 16) + "…";
          a.addEventListener("click", function () {
            showToast(JM("msg.dlStarted", "下载已开始：Jmail-0.8.2.exe（正式版）。首次运行 SmartScreen 提示选「仍要运行」。"));
          });
        } else if (plat === "android") {
          a.setAttribute("href", APK_DL);
          a.setAttribute("download", "Jmail-0.8.2-cn-arm64.apk");
          a.addEventListener("click", function () {
            showToast(JM("msg.dlStartedApk", "下载已开始：Jmail-0.8.2-cn-arm64.apk（正式版 cn 包）。安装时需允许「安装未知来源应用」。"));
          });
        } else if (plat === "harmony") {
          a.setAttribute("href", HAP_DL);
          a.setAttribute("download", "Jmail-0.8.2-harmony-signed.hap");
          a.addEventListener("click", function () {
            showToast(JM("msg.dlStartedHap", "下载已开始：Jmail-0.8.2-harmony-signed.hap（signed HAP sideload 包）。安装需设备开启开发者模式。"));
          });
        } else {
          a.addEventListener("click", function (ev) {
            ev.preventDefault();
            showToast(JM("msg.downloadSoon", "该平台安装包仍在筹备——欢迎到「反馈」页留下移动端期望。"));
          });
        }
      })(dl[i]);
    }
    // 购买按钮：占位「即将开放」
    var buy = document.querySelectorAll("[data-coming-soon]");
    for (var j = 0; j < buy.length; j++) {
      buy[j].addEventListener("click", function (ev) {
        if (buy[j].tagName === "A" && buy[j].getAttribute("href") === "#") ev.preventDefault();
        showToast(JM("msg.comingSoon", "购买功能即将开放，敬请期待。"));
      });
    }
  }

  /* ---------- feedback.html：加密信封真实提交（2026-12-07 api/feedback 上线） ---------- */
  var FB_API = "api/feedback/";
  var FB_MASTER = null; // 经 envkey.php 获取的公开混淆密钥（协议完整性用途，见 keys.example.php 说明）

  function fbB64(bytes) {
    var s = "";
    for (var i = 0; i < bytes.length; i++) s += String.fromCharCode(bytes[i]);
    return btoa(s);
  }
  function fbB64d(str) {
    var s = atob(str), out = new Uint8Array(s.length);
    for (var i = 0; i < s.length; i++) out[i] = s.charCodeAt(i);
    return out;
  }
  function fbHmacBytes(keyRaw, msgStr) {
    return crypto.subtle.importKey("raw", keyRaw, { name: "HMAC", hash: "SHA-256" }, false, ["sign"])
      .then(function (k) { return crypto.subtle.sign("HMAC", k, new TextEncoder().encode(msgStr)); })
      .then(function (buf) { return new Uint8Array(buf); });
  }
  function fbBuildEnvelope(payload) {
    var masterReady = FB_MASTER
      ? Promise.resolve(FB_MASTER)
      : fetch(FB_API + "envkey.php", { cache: "no-store" })
          .then(function (r) { return r.json(); })
          .then(function (j) {
            if (!j || !j.ok || !j.master) throw new Error(j && j.message ? j.message : "环境密钥获取失败");
            FB_MASTER = fbB64d(j.master);
            return FB_MASTER;
          });
    return masterReady.then(function (masterRaw) {
      return fbHmacBytes(masterRaw, "enc").then(function (encKeyRaw) {
        return fbHmacBytes(masterRaw, "mac").then(function (macKeyRaw) {
          return crypto.subtle.importKey("raw", encKeyRaw, { name: "AES-GCM" }, false, ["encrypt"])
            .then(function (encKey) {
              var nonce = crypto.getRandomValues(new Uint8Array(12));
              var plain = new TextEncoder().encode(JSON.stringify(payload));
              return crypto.subtle.encrypt({ name: "AES-GCM", iv: nonce, tagLength: 128 }, encKey, plain)
                .then(function (buf) {
                  var ctTag = new Uint8Array(buf);
                  var ct = ctTag.subarray(0, ctTag.length - 16);
                  var tag = ctTag.subarray(ctTag.length - 16);
                  var nonceB = fbB64(nonce), ctB = fbB64(ct), tagB = fbB64(tag);
                  var ts = String(Date.now());
                  return fbHmacBytes(macKeyRaw, ts + "." + nonceB + "." + ctB + "." + tagB)
                    .then(function (mac) {
                      return { v: 1, alg: "A256GCM-HS256", ts: ts, nonce: nonceB, ct: ctB, tag: tagB, mac: fbB64(mac) };
                    });
                });
            });
        });
      });
    });
  }
  function fbMailtoFallback(type, nick, mail, body) {
    var subject = "[Jmail反馈][" + (type || "功能建议") + "]" + (nick || "匿名用户");
    var text = "类型：" + (type || "") + "\n昵称：" + (nick || "匿名") +
      "\n邮箱：" + (mail || "未填写") + "\n内容：\n" + (body || "");
    window.location.href = "mailto:support@jmail.cn?subject=" + encodeURIComponent(subject) +
      "&body=" + encodeURIComponent(text);
    showToast(JM("msg.mailto", "已唤起邮件客户端（本地预览降级通道；线上页面将直接提交到官网接口）。"));
  }
  function bindFeedbackForm() {
    var form = document.getElementById("feedback-form");
    if (!form) return;
    var btn = form.querySelector("button[type=submit]");
    form.addEventListener("submit", function (ev) {
      ev.preventDefault();
      var type = (document.getElementById("fb-type") || {}).value || "功能建议";
      var nick = ((document.getElementById("fb-nick") || {}).value || "").trim();
      var mail = ((document.getElementById("fb-mail") || {}).value || "").trim();
      var body = ((document.getElementById("fb-body") || {}).value || "").trim();
      if (body.length < 5) {
        showToast(JM("msg.fbShort", "反馈内容至少 5 个字。"));
        return;
      }
      if (body.length > 2000) {
        showToast(JM("msg.fbLong", "反馈内容最长 2000 字，请精简后提交。"));
        return;
      }
      // 联系方式：昵称 + 邮箱（服务端上限 120 字符，客户端先截断避免被拒）
      var contact = mail ? (nick ? nick + " <" + mail + ">" : mail) : nick;
      if (contact.length > 120) contact = contact.slice(0, 120);
      // file:// 本地预览无 secure context（WebCrypto 不可用）→ 降级 mailto
      if (!window.crypto || !crypto.subtle || location.protocol === "file:") {
        fbMailtoFallback(type, nick, mail, body);
        return;
      }
      if (btn) btn.disabled = true;
      showToast(JM("msg.fbSending", "正在加密提交…"));
      fbBuildEnvelope({ type: type, contact: contact, content: body, appVersion: "" })
        .then(function (env) {
          return fetch(FB_API + "submit.php", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify(env)
          });
        })
        .then(function (r) {
          return r.json().catch(function () { return null; }).then(function (j) { return { status: r.status, j: j }; });
        })
        .then(function (res) {
          var j = res.j;
          if (res.status === 200 && j && j.ok) {
            showToast(JM("msg.fbOk", "✅ 已收录（编号 {id}）！反馈进入需求池复核流程（S1 官网反馈 → S2 复审 → 入池）。").replace("{id}", j.id || "FB"));
            form.reset();
          } else if (res.status === 429) {
            showToast(JM("msg.fbRate", "⏳ " + (j && j.message ? j.message : "提交过于频繁：同一 IP 每小时限 5 条、两条间隔 1 分钟。")));
          } else {
            showToast(JM("msg.fbErr", "❌ 提交失败：" + (j && j.message ? j.message : "HTTP " + res.status) + "。可稍后重试，或邮件 support@jmail.cn。"));
          }
        })
        .catch(function (e) {
          showToast(JM("msg.fbErr", "❌ 提交失败：" + (e && e.message ? e.message : "网络错误") + "。可稍后重试，或邮件 support@jmail.cn。"));
        })
        .then(function () { if (btn) btn.disabled = false; });
    });
  }

  /* ---------- ⑤ 最新版本号回填（data-latest-ver ← update/latest.json；file:// 或异常时保留静态值） ---------- */
  function fillLatestVer() {
    var els = document.querySelectorAll("[data-latest-ver]");
    if (!els.length) return;
    fetch("update/latest.json", { cache: "no-store" })
      .then(function (r) { if (!r.ok) throw new Error("HTTP " + r.status); return r.json(); })
      .then(function (j) {
        if (j && j.version) {
          for (var i = 0; i < els.length; i++) els[i].textContent = "v" + j.version;
        }
      })
      .catch(function () { /* 静态兜底：HTML 内置版本号 */ });
  }

  document.addEventListener("DOMContentLoaded", function () {
    bindThemeBtn();
    highlightNav();
    bindPlaceholderActions();
    bindFeedbackForm();
    fillLatestVer();
  });
})();
