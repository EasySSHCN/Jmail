/* ============================================================
   Jmail admin「🚀 官网更新记录」tab 渲染（updates-admin.js）
   数据源：assets/data/site-updates.json（纯静态，无后端端点）
   参照 EasySSH admin.html 同名功能改写；契约：
   - IIFE 零全局污染，仅挂 window.loadUpdatesTab（幂等）
   - 渲染进 #tab-updates（面板骨架由本脚本自建，lead 只需引本文件
     并在 tab 切换时调用 window.loadUpdatesTab()）
   - 样式 <style id="upd-style"> 幂等注入，全用 admin 页既有 CSS
     变量（--brand-red/--surface/--border/--text-secondary 等），
     零新色值，浅/暗双皮肤自适应
   - 分页 localStorage 'upd_page_size'（数字，默认 5）
   ============================================================ */
(function () {
  "use strict";
  var UPD_DATA = null;
  var updPage = 1;
  var PAGE_MIN = 1, PAGE_MAX = 30, PAGE_DEFAULT = 5;
  var updPageSize = readPageSize();

  function readPageSize() {
    try {
      var v = parseInt(localStorage.getItem("upd_page_size") || String(PAGE_DEFAULT), 10);
      if (!isFinite(v) || v < PAGE_MIN) v = PAGE_DEFAULT;
      if (v > PAGE_MAX) v = PAGE_MAX;
      return v;
    } catch (e) { return PAGE_DEFAULT; }
  }
  function savePageSize(v) {
    try { localStorage.setItem("upd_page_size", String(v)); } catch (e) {}
  }
  function esc(s) {
    return String(s == null ? "" : s).replace(/[&<>"']/g, function (c) {
      return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c];
    });
  }
  function $(id) { return document.getElementById(id); }

  /* ---------- 样式（幂等）：全变量，浅/暗双皮肤自动适配 ---------- */
  function ensureStyle() {
    if ($("upd-style")) return;
    var st = document.createElement("style");
    st.id = "upd-style";
    st.textContent =
      "#tab-updates .upd-ver-card{background:var(--surface);border:1px solid var(--border);border-radius:var(--radius-md);padding:14px 16px;margin-bottom:14px;}" +
      "#tab-updates .upd-ver-card:hover{border-color:var(--brand-red);}" +
      "#tab-updates .upd-ver-card h3{margin:0;font-size:15px;font-weight:600;color:var(--text);display:flex;gap:8px;align-items:center;flex-wrap:wrap;cursor:pointer;user-select:none;}" +
      "#tab-updates .upd-badge-cur{font-size:12px;padding:2px 8px;border-radius:var(--radius-pill);background:var(--brand-red);color:#fff;font-weight:600;}" +
      "html.dark #tab-updates .upd-badge-cur{color:#111827;}" +
      "#tab-updates .upd-meta{font-size:13px;font-weight:normal;color:var(--text-secondary);}" +
      "#tab-updates .upd-sum{font-size:13px;font-weight:normal;color:var(--text);}" +
      "#tab-updates .upd-arrow{margin-left:auto;color:var(--text-secondary);font-size:12px;}" +
      "#tab-updates .upd-items{margin-top:8px;}" +
      "#tab-updates .upd-items details{padding:6px 0;border-bottom:1px dashed var(--border);}" +
      "#tab-updates .upd-items details:last-child{border-bottom:none;}" +
      "#tab-updates .upd-items summary{cursor:pointer;font-size:14px;color:var(--text);}" +
      "#tab-updates .upd-detail{margin:6px 0 2px;padding:8px 10px;background:var(--surface-alt);border:1px solid var(--border);border-radius:var(--radius-sm);font-size:13px;line-height:1.7;color:var(--text-secondary);white-space:pre-wrap;}" +
      "#tab-updates .upd-headrow{display:flex;gap:10px;align-items:center;justify-content:space-between;flex-wrap:wrap;margin-bottom:6px;}" +
      "#tab-updates .upd-headrow h2{margin:0;font-size:18px;color:var(--text);}" +
      "#tab-updates #upd-msg{font-size:13px;color:var(--text-secondary);margin:0 0 6px;}" +
      "#tab-updates #upd-msg.upd-err{color:var(--danger);}" +
      "#tab-updates #upd-cur{font-size:14px;color:var(--text);margin:0 0 4px;}" +
      "#tab-updates #upd-scheme{font-size:13px;color:var(--text-secondary);margin:0 0 14px;}" +
      "#tab-updates .upd-empty{color:var(--text-secondary);text-align:center;padding:24px 0;font-size:13px;}" +
      "#tab-updates #upd-pager{display:flex;gap:8px;align-items:center;flex-wrap:wrap;margin-top:12px;}" +
      "#tab-updates #upd-pager .upd-pg-info{color:var(--text-secondary);font-size:13px;}" +
      "#tab-updates #upd-pager input{width:64px;padding:4px 8px;font:inherit;font-size:13px;color:var(--text);background:var(--surface);border:1px solid var(--border);border-radius:var(--radius-sm);outline:none;text-align:center;}" +
      "#tab-updates #upd-pager input:focus{border-color:var(--brand-red);box-shadow:0 0 0 3px rgba(239,83,80,.18);}" +
      "#tab-updates #upd-pager label{color:var(--text-secondary);font-size:13px;display:inline-flex;gap:6px;align-items:center;}";
    document.head.appendChild(st);
  }

  /* ---------- 面板骨架（幂等）：#tab-updates 原为空 div，首次调用自建 ---------- */
  function ensurePanel(root) {
    if (root.querySelector("#upd-list")) return; /* 已有骨架 */
    root.innerHTML =
      '<div class="upd-headrow"><h2>🚀 官网更新记录</h2>' +
      '<button type="button" class="adm-btn" id="upd-refresh">⟳ 刷新</button></div>' +
      '<p id="upd-msg"></p>' +
      '<p id="upd-cur"></p>' +
      '<p id="upd-scheme"></p>' +
      '<div id="upd-list"></div>' +
      '<nav id="upd-pager"></nav>';
    $("upd-refresh").addEventListener("click", function () { loadUpdates(true); });
    $("upd-list").addEventListener("click", function (e) {
      var h = e.target.closest ? e.target.closest("[data-toggle-items]") : null;
      if (!h) return;
      var card = h.closest(".upd-ver-card");
      if (!card) return;
      var wrap = card.querySelector(".upd-items");
      if (!wrap) return;
      var showing = wrap.style.display !== "none";
      wrap.style.display = showing ? "none" : "";
      var ar = h.querySelector(".upd-arrow");
      if (ar) ar.textContent = showing ? "▸" : "▾";
    });
    $("upd-pager").addEventListener("click", function (e) {
      var b = e.target.closest ? e.target.closest("button[data-upd]") : null;
      if (!b || b.disabled) return;
      updPage = parseInt(b.getAttribute("data-upd"), 10) || 1;
      updRender();
    });
    $("upd-pager").addEventListener("change", function (e) {
      var t = e.target;
      if (t.getAttribute && t.getAttribute("data-updjump")) {
        var jp = parseInt(t.value, 10);
        if (isFinite(jp)) {
          var mx = parseInt(t.getAttribute("data-maxpages"), 10) || 1;
          updPage = Math.min(Math.max(1, jp), mx);
          updRender();
        }
        return;
      }
      if (!t.getAttribute || !t.getAttribute("data-updsize")) return;
      var v = parseInt(t.value, 10);
      if (!isFinite(v) || v < PAGE_MIN) v = PAGE_DEFAULT;
      if (v > PAGE_MAX) v = PAGE_MAX;
      updPageSize = v;
      savePageSize(v);
      updPage = 1;
      updRender();
    });
  }

  function updMsg(text, isErr) {
    var el = $("upd-msg");
    if (!el) return;
    el.textContent = text || "";
    el.className = isErr ? "upd-err" : "";
  }

  function loadUpdates(force) {
    if (UPD_DATA && !force) { updRender(); return; }
    updMsg("加载中…");
    fetch("assets/data/site-updates.json?t=" + Date.now(), { cache: "no-store" })
      .then(function (r) { if (!r.ok) throw new Error("HTTP " + r.status); return r.json(); })
      .then(function (j) {
        if (!j || !Array.isArray(j.versions)) throw new Error("数据格式异常");
        UPD_DATA = j;
        updMsg("");
        updRender();
      })
      .catch(function (e) { updMsg("官网更新记录加载失败：" + (e.message || e), true); });
  }

  /* ---------- 分页器（对齐 EasySSH fullPager：首页/上下页/窗口页码/末页+每页条数+跳页） ---------- */
  function pagerHtml(total, page, pageSize) {
    var pages = Math.max(1, Math.ceil(total / pageSize));
    if (page > pages) page = pages;
    if (page < 1) page = 1;
    var from = total === 0 ? 0 : (page - 1) * pageSize + 1;
    var to = Math.min(total, page * pageSize);
    function btn(label, p, dis, cur) {
      return '<button type="button" class="pg-btn' + (cur ? " on" : "") + '" data-upd="' + p + '"' +
        (dis ? ' disabled aria-disabled="true"' : "") + ">" + label + "</button>";
    }
    var nums = "", dots = false;
    for (var p = 1; p <= pages; p++) {
      if (pages > 9 && p > 2 && p < pages - 1 && Math.abs(p - page) > 1) {
        if (!dots) { nums += '<span class="pg-gap">…</span>'; dots = true; }
        continue;
      }
      dots = false;
      nums += btn(String(p), p, false, p === page);
    }
    var h = '<span class="upd-pg-info">当前显示第 ' + from + " - " + to + " 条 · 共 " + total +
      " 条 · 第 " + page + " / " + pages + " 页</span>" +
      '<span style="display:inline-flex;gap:6px;align-items:center;flex-wrap:wrap;">' +
      btn("« 首页", 1, page === 1, false) +
      btn("‹ 上一页", page - 1, page === 1, false) +
      nums +
      btn("下一页 ›", page + 1, page >= pages, false) +
      btn("末页 »", pages, page >= pages, false) +
      "</span>" +
      '<label>每页 <input type="number" data-updsize="1" min="' + PAGE_MIN + '" max="' + PAGE_MAX +
      '" value="' + pageSize + '"> 条</label>' +
      (pages > 1 ? '<label>跳至 <input type="number" data-updjump="1" data-maxpages="' + pages +
        '" min="1" max="' + pages + '" value="' + page + '"> / ' + pages + " 页</label>" : "");
    return h;
  }

  function updRender() {
    var j = UPD_DATA;
    if (!j) return;
    if ($("upd-cur")) $("upd-cur").textContent =
      "（当前官网版本 v" + j.current + " · 更新于 " + (j.updatedAt || "-") +
      " · 共 " + (j.total != null ? j.total : "—") + " 条事件 · " + j.versions.length + " 个版本）";
    if ($("upd-scheme")) $("upd-scheme").textContent = "版本号规范：" + (j.scheme || "");
    var total = j.versions.length;
    var pages = Math.max(1, Math.ceil(total / updPageSize));
    if (updPage > pages) updPage = pages;
    if (updPage < 1) updPage = 1;
    var start = (updPage - 1) * updPageSize;
    var slice = j.versions.slice(start, start + updPageSize);
    /* 折叠策略：全部默认折叠，仅最新版本（数据第一条）默认展开；点标题行 toggle */
    $("upd-list").innerHTML = slice.map(function (v, si) {
      var gi = start + si;
      var isCur = v.ver === j.current;
      var isLatest = gi === 0;
      var items = (v.items || []).map(function (it, i) {
        var det = it.detail
          ? '<div class="upd-detail">' + esc(it.detail) + "</div>"
          : "";
        return '<details><summary>' + (i + 1) + ". " + esc(it.title) + "</summary>" + det + "</details>";
      }).join("");
      var itemsWrap = '<div class="upd-items" style="' + (isLatest ? "" : "display:none;") + '">' + items + "</div>";
      var arrow = isLatest ? "▾" : "▸";
      return '<div class="upd-ver-card" data-vi="' + gi + '">' +
        '<h3 data-toggle-items="' + gi + '">🚀 v' + esc(v.ver) +
        (isCur ? ' <span class="upd-badge-cur">当前版本</span>' : "") +
        ' <span class="upd-meta">' + esc(v.date) + " · " + (v.items || []).length + " 项</span>" +
        ' <span class="upd-sum">' + esc(v.summary || "") + "</span>" +
        ' <span class="upd-arrow">' + arrow + "</span></h3>" +
        itemsWrap + "</div>";
    }).join("") || '<p class="upd-empty">暂无更新记录</p>';
    $("upd-pager").innerHTML = pagerHtml(total, updPage, updPageSize);
  }

  /* ---------- 契约入口（幂等） ---------- */
  window.loadUpdatesTab = function () {
    var root = $("tab-updates");
    if (!root) return;
    ensureStyle();
    ensurePanel(root);
    loadUpdates(false);
  };

  /* ---------- 启动竞态自愈 ----------
     admin.html boot() 的 profile fetch 回调可能先于本文件执行（解析阻塞脚本的
     下载间隙主线程让出），此时 activateTab("updates") 的 && 短路错失调用且无人补调。
     本文件晚到后轮询检测：面板处于激活态但骨架未建 → 幂等补调一次；
     骨架就绪或超时（10s）后停止，不常驻。 */
  (function () {
    var tries = 0;
    var timer = setInterval(function () {
      tries++;
      var p = $("tab-updates");
      var done = false;
      if (p && p.querySelector("#upd-list")) done = true;
      else if (p && p.classList.contains("on")) window.loadUpdatesTab();
      if (done || tries > 40) clearInterval(timer);
    }, 250);
  })();
})();
