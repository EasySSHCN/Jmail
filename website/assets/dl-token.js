/* ============================================================
 * Jmail 官网下载直链 URL 隐藏（token 机制）· assets/dl-token.js
 * 2026-12-15 抽单点：替代 download.html 内联版，download/changelog/index 三页共用。
 * 机制：点击 a[data-dl-file] → fetch api/download/token.php?f=<basename> 换签名 token
 *       → location.href = api/download/file.php?t=<token>（流式中转，绝不 302）
 * 直链不出现在 HTML 源码；data-dl-file 用 -file 后缀避免与 stats-admin.js 的
 * 数值型 data-dl 属性冲突。无 JS 环境由页面 noscript 文案明示（fail-closed）。
 * 服务端配套：api/download/token.php（签发）+ file.php（中转流式），
 * 白名单=downloads/ 下 Jmail-*.exe|apk|hap + SHA256SUMS + 升级救生包 Jmail-Upgrade-Fix*.cmd；
 * token 当日有效 + IP /24 宽松绑定。
 * ============================================================ */
(function () {
  "use strict";
  var TOKEN_API = "api/download/token.php";
  var FILE_API = "api/download/file.php";
  var MSG = "下载服务暂时不可用（令牌签发失败），请稍后重试，或前往 Gitee Release 页下载镜像附件。";

  function toast(msg) {
    var t = document.getElementById("site-toast");
    if (t) {
      t.textContent = msg;
      t.classList.add("show");
      setTimeout(function () { t.classList.remove("show"); }, 4500);
    } else {
      try { alert(msg); } catch (e) { /* ignore */ }
    }
  }

  document.addEventListener("click", function (ev) {
    var a = ev.target && ev.target.closest ? ev.target.closest("a[data-dl-file]") : null;
    if (!a) return;
    var f = a.getAttribute("data-dl-file");
    if (!f || !/^Jmail-.+\.(exe|apk|hap|cmd)$/.test(f)) return;
    ev.preventDefault();
    // 防重复点击：同一链接签名换取进行中时忽略再次点击
    if (a.dataset.dlBusy === "1") return;
    a.dataset.dlBusy = "1";
    fetch(TOKEN_API + "?f=" + encodeURIComponent(f), { credentials: "same-origin" })
      .then(function (r) { if (!r.ok) throw new Error("token http " + r.status); return r.json(); })
      .then(function (j) {
        if (!j || j.ok !== true || typeof j.t !== "string" || j.t.length !== 97) throw new Error("token bad payload");
        location.href = FILE_API + "?t=" + encodeURIComponent(j.t);
      })
      .catch(function () {
        // fail-closed：直链已不在 HTML，签发失败仅提示，不放行任何 /downloads/ 直链
        toast(MSG);
      })
      .finally(function () { setTimeout(function () { delete a.dataset.dlBusy; }, 3000); });
  }, true);
})();
