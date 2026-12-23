/* stats-admin.js — 官网后台「客户端统计」标签页数据加载与呈现（移植自 EasySSH admin.html stats 渲染段）
 * 契约：
 *   IIFE 只挂 window.loadStatsTab = function(){...}（幂等：首次调用注入样式/骨架并拉数据，后续调用仅刷新）；
 *   渲染进 document.getElementById('tab-stats') 空容器（tab 按钮/面板/script 标签由 admin.html 集成）；
 *   API 端点：POST api/stats/admin.php（动作 summary/list/log/active_list/active_days_top/bucket_list/
 *   device/device_log/devices_by_ip/devices_by_region/devices_by_time/visit_link/tickets/delete/update/purge）；
 *   凭据：window.state（admin.html 已暴露）优先，兜底 sessionStorage 的 fb_user/fb_token（同 ab-admin-events.js 模式）；
 *   样式：<style id="st-style"> 幂等注入，全部走 style.css/admin.html 既有 CSS 变量，零新增色值；
 *   自动刷新：提交动态默认 10 秒（可调，最小 5 秒，0=关闭）、看板默认 60 秒（可调，0=关闭）；
 *            document.hidden / 非本 tab / 无凭据时跳过；localStorage 记忆（stlog_refresh_sec / st_full_refresh_sec）；
 *   危险操作（删除/批量删除/清空统计）一律 confirm 警示；全部动态文本经 esc() 转义。
 */
(function () {
  "use strict";
  var ST_API = "api/stats/admin.php";

  /* ================= 工具 ================= */
  function $(id) { return document.getElementById(id); }
  /* localStorage 读侧统一防护（20261209：隐私模式 Safari 下裸 getItem 抛异常会中断 IIFE 致整 tab 空白） */
  function readIntLS(key, def, min) {
    try {
      var n = parseInt(localStorage.getItem(key) || "", 10);
      if (isFinite(n) && n >= (min || 1)) return n;
    } catch (e) {}
    return def;
  }
  function esc(s) { return String(s == null ? "" : s).replace(/[&<>"']/g, function (c) {
    return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]; }); }
  function fmtT(ms) { if (!ms) return "-"; var d = new Date(ms); function p(n) { return (n < 10 ? "0" : "") + n; }
    return d.getFullYear() + "-" + p(d.getMonth() + 1) + "-" + p(d.getDate()) + " " + p(d.getHours()) + ":" + p(d.getMinutes()) + ":" + p(d.getSeconds()); }

  function getAuth() {
    var s = window.state || {};
    var u = s.user || "", t = s.token || "";
    if (!u || !t) {
      try { /* 兜底：页面未暴露全局 state 时读会话存储（显式走 window.sessionStorage，防回归） */
        var ss = window.sessionStorage;
        u = u || ss.getItem("fb_user") || "";
        t = t || ss.getItem("fb_token") || "";
      } catch (err) { /* sessionStorage 不可用时忽略 */ }
    }
    return (u && t) ? { user: u, token: t } : null;
  }

  function post(url, body) {
    return fetch(url, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) })
      .then(function (r) {
        if (!r.ok) throw new Error(r.status === 503 ? "服务器限流/繁忙(HTTP 503)，请稍后重试" : r.status === 502 ? "网关未上线或繁忙(HTTP 502)，请稍后重试" : "服务端错误(HTTP " + r.status + ")");
        return r.json();
      });
  }
  var authCache = null;
  function stApi(body) {
    if (!authCache) authCache = getAuth();
    if (!authCache) return Promise.reject(new Error("NOT_AUTHED"));
    body.user = authCache.user; body.token = authCache.token;
    return post(ST_API, body).then(function (j) {
      if (j && j.ok === false && (j.message || "").indexOf("未登录") >= 0) authCache = null; // 会话失效：下次重新读凭据
      return j;
    });
  }

  function stMsg(text, isErr) {
    var el = $("st-msg"); if (!el) return;
    el.textContent = text || "";
    el.style.color = isErr ? "var(--danger)" : "var(--success)";
  }

  /* ================= 语言映射（同 EasySSH：分布卡片与设备列表展示） ================= */
  var LANG_ZH = {
    "zh": "中文", "zh-CN": "简体中文", "zh-SG": "简体中文(新加坡)", "zh-TW": "繁体中文(台湾)", "zh-HK": "繁体中文(香港)", "zh-Hant": "繁体中文", "zh-Hans": "简体中文",
    "en": "英语", "en-US": "英语(美国)", "en-GB": "英语(英国)", "en-AU": "英语(澳大利亚)", "en-CA": "英语(加拿大)", "en-IN": "英语(印度)",
    "ja": "日语", "ja-JP": "日语", "ko": "韩语", "ko-KR": "韩语",
    "fr": "法语", "fr-FR": "法语", "fr-CA": "法语(加拿大)", "de": "德语", "de-DE": "德语", "de-AT": "德语(奥地利)", "de-CH": "德语(瑞士)",
    "es": "西班牙语", "es-ES": "西班牙语", "es-MX": "西班牙语(墨西哥)", "es-AR": "西班牙语(阿根廷)",
    "pt": "葡萄牙语", "pt-BR": "葡萄牙语(巴西)", "pt-PT": "葡萄牙语(葡萄牙)",
    "ru": "俄语", "ru-RU": "俄语", "it": "意大利语", "it-IT": "意大利语",
    "nl": "荷兰语", "nl-NL": "荷兰语", "sv": "瑞典语", "sv-SE": "瑞典语", "da": "丹麦语", "fi": "芬兰语", "nb": "挪威语", "nn": "挪威语(新)",
    "pl": "波兰语", "cs": "捷克语", "sk": "斯洛伐克语", "sl": "斯洛文尼亚语", "hr": "克罗地亚语", "sr": "塞尔维亚语", "bg": "保加利亚语", "ro": "罗马尼亚语",
    "el": "希腊语", "hu": "匈牙利语", "tr": "土耳其语", "tr-TR": "土耳其语", "uk": "乌克兰语", "he": "希伯来语", "ar": "阿拉伯语", "fa": "波斯语",
    "hi": "印地语", "th": "泰语", "vi": "越南语", "id": "印尼语", "ms": "马来语", "tl": "菲律宾语"
  };
  var LANG_ZH_LCID = {
    "2052": "zh-CN", "1028": "zh-TW", "3076": "zh-HK", "4100": "zh-SG", "1025": "ar", "1031": "de-DE", "3079": "de-AT", "2055": "de-CH",
    "1033": "en-US", "2057": "en-GB", "4105": "en-CA", "3081": "en-AU", "16393": "en-IN", "1034": "es-ES", "3082": "es-MX", "11274": "es-AR",
    "1035": "fi", "1036": "fr-FR", "4108": "fr-CA", "1040": "it-IT", "1041": "ja-JP", "1042": "ko-KR", "1043": "nl-NL", "1038": "hu",
    "1030": "da", "1053": "sv-SE", "1044": "is", "1045": "pl", "1029": "cs", "1051": "sk", "1060": "sl", "1050": "hr", "419": "ru", "1046": "pt-BR", "2070": "pt-PT", "1048": "ro", "1049": "ru-RU", "1059": "hy", "1055": "tr-TR", "1058": "uk", "1037": "he", "1026": "bg", "1052": "sq", "1062": "lv", "1063": "lt", "1054": "th", "1066": "vi", "1057": "id", "1086": "ms", "1056": "fa"
  };
  function langDisp(code) {
    code = String(code || "").trim();
    if (!code) return code;
    if (code.indexOf("（") >= 0) return code;
    if (LANG_ZH_LCID[code]) code = LANG_ZH_LCID[code];
    var zh = LANG_ZH[code] || LANG_ZH[code.split("-")[0]];
    return zh ? code + "（" + zh + "）" : code;
  }
  var SRC_LABEL = { "github": "GitHub", "gitee": "Gitee", "search": "搜索引擎",
    "direct": "直接访问", "other": "其他", "app-update": "应用内升级", "unknown": "未知" };
  function srcLabel(k) { return SRC_LABEL[k] || k; }
  function srcBadgeText(o) {
    var name = "🔗 " + srcLabel(o.src);
    return (o.via === "heuristic" || o.confidence === "low") ? name + "（疑似）" : name;
  }

  /* ================= 样式（幂等，全 CSS 变量零新色值） ================= */
  function ensureStyle() {
    if ($("st-style")) return;
    var st = document.createElement("style");
    st.id = "st-style";
    st.textContent =
      /* stats 弹窗体系（modal-box 同构，id 独立防冲突） */
      ".st-modal-mask { position:fixed; inset:0; background:rgba(0,0,0,.6); z-index:220; display:none; align-items:center; justify-content:center; }" +
      ".st-modal-mask.on { display:flex; }" +
      ".st-modal-panel { width:1360px; max-width:94vw; max-height:86vh; display:flex; flex-direction:column;" +
      "  background:var(--surface); border:1px solid var(--border); border-radius:var(--radius-lg); padding:18px 20px; position:relative; }" +
      ".st-modal-panel h3 { margin:0 0 12px; font-size:15px; color:var(--text); }" +
      ".st-modal-panel .modal-x { position:absolute; top:10px; right:14px; cursor:pointer; color:var(--text-secondary); font-size:20px; line-height:1; user-select:none; }" +
      ".st-modal-panel .modal-x:hover { color:var(--brand-red); }" +
      ".st-modal-scroll { overflow-y:auto; min-height:60px; }" +
      /* 分布卡网格与可点击链接 */
      "#tab-stats .stats-grid { display:grid; grid-template-columns:repeat(auto-fill,minmax(300px,1fr)); gap:14px; margin-bottom:8px; }" +
      "#tab-stats .num-link, #tab-stats .dist-link { color:var(--brand-red); cursor:pointer; text-decoration:none; transition:color .15s ease; }" +
      "#tab-stats .num-link:hover, #tab-stats .dist-link:hover { color:var(--brand-red-deep); text-decoration:underline; }" +
      "#tab-stats .bar-num a { margin-left:2px; }" +
      "#tab-stats .trend-card h3, #tab-stats .dist-card h3 { word-break:break-all; }" +
      /* 分页条（20261209 统一：分页按钮/当前页/省略号全用页面既有 .pg-btn/.on/.pg-gap，
         每页/跳页输入与分页容器直接吃 admin.html 全局 .pg-size input/.pg-jump input/.fb-pager
         （原 #tab-stats 前缀版在弹窗内不命中=裸样式，且 56px 与全局 70px 双值不一致）） */
      ".pg-info { color:var(--text-secondary); font-size:12.5px; }" +
      /* 设备卡片（20261209 统一：卡内/编辑表单按钮全用页面既有 .adm-btn 全套，
         删除 #tab-stats .fb-item button 第三套局部样式——原局部样式在弹窗内不命中导致裸按钮） */
      "#tab-stats .fb-item { padding:10px 14px; margin-bottom:10px; }" +
      "#tab-stats .meta { font-size:12.5px; color:var(--text-secondary); margin-top:4px; word-break:break-all; }" +
      "#tab-stats .meta b { color:var(--text); }" +
      "#tab-stats .fb-item strong { color:var(--text); font-size:13.5px; }" +
      "#tab-stats .edit-form { margin-top:10px; padding:10px 12px; border:1px dashed var(--border); border-radius:var(--radius-md); }" +
      "#tab-stats .edit-form label { display:block; margin-top:6px; font-size:12.5px; color:var(--text-secondary); }" +
      "#tab-stats .edit-form input { display:block; width:100%; margin-top:2px; padding:5px 8px; font:inherit; font-size:13px; color:var(--text);" +
      "  background:var(--surface-alt); border:1px solid var(--border); border-radius:var(--radius-sm); outline:none; box-sizing:border-box; }" +
      "#tab-stats .edit-form input:focus { border-color:var(--brand-red); }" +
      "#tab-stats .sysinfo { margin-top:8px; }" +
      "#tab-stats .sysinfo summary { cursor:pointer; font-size:13px; color:var(--text-secondary); user-select:none; }" +
      "#tab-stats .sysinfo summary:hover { color:var(--brand-red); }" +
      "#tab-stats .sysinfo-table { width:100%; border-collapse:collapse; font-size:12.5px; margin-top:6px; }" +
      "#tab-stats .sysinfo-table td { padding:4px 8px; border-bottom:1px solid var(--border); vertical-align:top; word-break:break-all; }" +
      "#tab-stats .sysinfo-table td:first-child { color:var(--text-secondary); white-space:nowrap; width:120px; }" +
      "#tab-stats .sysinfo-table tr:last-child td { border-bottom:none; }" +
      /* 提交动态行 */
      "#tab-stats .stlog-row { padding:5px 2px; border-bottom:1px dashed var(--border); font-size:12.5px; color:var(--text-secondary); }" +
      "#tab-stats .stlog-row:last-child { border-bottom:none; }" +
      /* 消息行 */
      "#tab-stats .st-inline-input { width:70px; padding:4px 8px; font:inherit; font-size:13px; text-align:center; color:var(--text);" +
      "  background:var(--surface-alt); border:1px solid var(--border); border-radius:var(--radius-sm); outline:none; }" +
      "#tab-stats .st-inline-input:focus { border-color:var(--brand-red); }";
    document.head.appendChild(st);
  }

  /* ================= 骨架（幂等） ================= */
  var skeletonReady = false;
  function ensureSkeleton() {
    if (skeletonReady) return;
    var box = $("tab-stats");
    if (!box) return;
    box.innerHTML =
      '<div class="stats-cards">' +
      '  <div class="stat-card"><div class="num"><a href="javascript:void(0)" class="num-link" data-topstat="all" data-title="累计设备数明细" title="点击查看设备明细列表" id="st-total">-</a></div><div class="label">累计设备数</div></div>' +
      '  <div class="stat-card"><div class="num"><a href="javascript:void(0)" class="num-link" data-topstat="week" data-title="近 7 天活跃设备明细" title="点击查看设备明细列表" id="st-week">-</a></div><div class="label">近 7 天活跃</div></div>' +
      '  <div class="stat-card"><div class="num"><a href="javascript:void(0)" class="num-link" data-topstat="day" data-title="近 24 小时活跃设备明细" title="点击查看设备明细列表" id="st-day">-</a></div><div class="label">近 24 小时活跃</div></div>' +
      '</div>' +
      '<div class="stats-grid" id="st-grid"></div>' +
      '<div class="stats-toolbar">' +
      '  <h2><span class="dist-link" data-stlogfull="1" title="点击查看全部提交动态列表（完整分页）">最近提交动态 ›</span> <span style="font-size:13px;font-weight:normal;color:var(--text-secondary);">（每次上报一条，同一设备重复提交也可见，最新 500 条）</span></h2>' +
      '  <div style="display:flex;gap:8px;align-items:center;flex-wrap:wrap;font-size:13px;color:var(--text-secondary);">' +
      '    <label style="display:inline-flex;gap:6px;align-items:center;cursor:pointer;">自动刷新同步' +
      '      <input type="number" id="stlog-refresh-sec" class="st-inline-input" min="0" max="86400" step="1" title="自动刷新间隔秒数，0 表示关闭" /> 秒（0=关闭）' +
      '    </label>' +
      '  </div>' +
      '</div>' +
      '<div id="st-log"></div>' +
      '<div id="st-log-pager" class="fb-pager"></div>' +
      '<div class="stats-toolbar">' +
      '  <h2>最近上报设备</h2>' +
      '  <div style="display:flex;gap:8px;align-items:center;">' +
      '    <label style="display:inline-flex;gap:6px;align-items:center;font-size:13px;color:var(--text-secondary);cursor:pointer;">看板自动刷新' +
      '      <input type="number" id="st-full-refresh-sec" class="st-inline-input" min="0" max="86400" step="1" title="看板数据自动异步刷新间隔秒数，0 表示关闭" /> 秒（0=关闭）' +
      '    </label>' +
      '    <button type="button" class="adm-btn" id="st-refresh">刷新</button>' +
      '    <button type="button" class="adm-btn danger" id="st-purge">清空统计数据</button>' +
      '  </div>' +
      '</div>' +
      '<div id="st-list"></div>' +
      '<div id="st-pager" class="fb-pager"></div>' +
      '<div id="st-msg" class="fb-msg"></div>';
    skeletonReady = true;
    wireEvents();
    applySavedRefresh();
  }

  /* ================= 看板渲染 ================= */
  function distCard(title, bucket, unit, fullKey, dispFn) {
    var keys = Object.keys(bucket || {});
    var max = 0;
    keys.forEach(function (k) { max = Math.max(max, bucket[k]); });
    if (!max) max = 1;
    var rows = keys.map(function (k) {
      var label = dispFn ? dispFn(k) : k;
      return '<div class="bar-row"><span class="bar-label" title="' + esc(label) + '">' + esc(label) + '</span>' +
        '<span class="bar-track"><span class="bar-fill" style="width:' + Math.round(bucket[k] / max * 100) + '%"></span></span>' +
        '<span class="bar-num"><a href="javascript:void(0)" class="num-link" data-dist="' + esc(fullKey) + '" data-value="' + esc(k) +
        '" data-label="' + esc(label) + '" title="点击查看该类设备明细列表">' + bucket[k] + (unit || "台") + '</a></span></div>';
    }).join("");
    var head = fullKey
      ? '<span class="dist-link" data-dist="' + fullKey + '" data-title="' + esc(title) + '" title="点击查看完整列表">' + esc(title) + ' ›</span>'
      : esc(title);
    return '<div class="dist-card"><h3>' + head + '</h3>' + (rows || '<span style="color:var(--text-secondary);font-size:12px;">暂无数据</span>') + '</div>';
  }

  var lastSummary = null;
  var lastDaysTop = null;
  function devDaysCard(title, rows) {
    var max = 0;
    (rows || []).forEach(function (r) { max = Math.max(max, r.days || 0); });
    if (!max) max = 1;
    var body = (rows || []).map(function (r) {
      var id = String(r.anonId || "");
      var label = id.length > 7 ? id.slice(0, 7) + "…" : id;
      return '<div class="bar-row"><span class="bar-label" title="' + esc(id) + '" style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis;flex:none;max-width:96px;">' + esc(label) + '</span>' +
        '<span class="bar-track"><span class="bar-fill" style="width:' + Math.round((r.days || 0) / max * 100) + '%"></span></span>' +
        '<span class="bar-num"><a href="javascript:void(0)" class="num-link" data-recdays="' + esc(id) +
        '" data-days="' + (r.days || 0) + '" title="点击查看该设备的上报动态记录">' + (r.days || 0) + ' 天</a></span></div>';
    }).join("");
    var head = '<span class="dist-link" data-daysfull="1" data-title="' + esc(title) + '" title="点击查看完整列表">' + esc(title) + ' ›</span>';
    return '<div class="dist-card" id="st-days-inner"><h3>' + head + '</h3>' + (body || '<span style="color:var(--text-secondary);font-size:12px;">暂无数据</span>') + '</div>';
  }

  function renderSummary(s) {
    lastSummary = s;
    $("st-total").textContent = s.total + " 台";
    $("st-week").textContent = s.weekActive + " 台";
    $("st-day").textContent = s.dayActive + " 台";
    var grid = $("st-grid");
    var maxT = 0;
    s.trend.forEach(function (t) { maxT = Math.max(maxT, t.count); });
    if (!maxT) maxT = 1;
    var trend = '<div class="dist-card trend-card"><h3>近 30 天每日上报活跃</h3><div class="trend-row">' +
      s.trend.map(function (t) {
        return '<div class="trend-col" title="' + esc(t.date) + ' : ' + t.count + ' 台">' +
          '<div class="t-bar" style="height:' + Math.max(2, Math.round(t.count / maxT * 80)) + 'px"></div>' +
          '<div class="t-date">' + esc(t.date.slice(5)) + '</div></div>';
      }).join("") + '</div></div>';
    var cards = [
      distCard("显卡分布 TOP5", s.byGpu, "台", "byGpu"),
      distCard("操作系统分布 TOP5", s.byOs, "台", "byOs"),
      distCard("CPU 分布 TOP5", s.byCpu, "台", "byCpu"),
      distCard("地域分布 TOP5", s.byRegion, "台", "byRegion"),
      distCard("磁盘容量分布 TOP5", s.byDisk, "台", "byDisk"),
      distCard("版本分布 TOP5", s.byVersion, "台", "byVersion"),
      distCard("系统语言分布 TOP5", s.byLang, "台", "byLang", langDisp),
      distCard("内存分布 TOP5", s.byMem, "台", "byMem"),
      distCard("来源分布 TOP5", s.bySrc, "台", "bySrc", srcLabel),
      '<div id="st-days-card">' + devDaysCard("累计活跃天数TOP5", (lastDaysTop && lastDaysTop.rows) || []) + '</div>'
    ];
    grid.innerHTML = trend + cards.join("");
  }

  function loadActiveDaysTop() {
    return stApi({ action: "active_days_top", top: 5 }).then(function (j) {
      if (!j.ok) return;
      var jstr = JSON.stringify(j);
      if (jstr === loadActiveDaysTop._last) return;
      loadActiveDaysTop._last = jstr;
      lastDaysTop = j;
      var g = $("st-days-card");
      if (g) g.innerHTML = devDaysCard("累计活跃天数TOP5", j.rows || []);
    }).catch(function () {});
  }

  /* ================= 通用弹窗 ================= */
  /* 弹窗内视图重载（删除/保存后按宿主弹窗刷新当前列表） */
  function modalReload(id) {
    if (id === "stTopModal") topLoad();
    else if (id === "stRecModal") recLoad();
    else if (id === "stlogModal") loadStLogModal();
    else if (id === "stDistModal") distRender();
    else if (id === "stDaysModal") daysFullLoad();
  }

  /* 弹窗内 click 委托（20261209 修复：弹窗挂 body 下，box 级监听不可达——
     分页/全选/批量删除/设备卡编辑删除保存/行内动态链接此前全部悬空） */
  function modalDelegateClick(m, e) {
    var t = e.target;
    var pg = t.closest && t.closest("button[data-stlogm]");
    if (pg && !pg.disabled) { stLogModalPage = parseInt(pg.getAttribute("data-stlogm"), 10) || 1; loadStLogModal(); return; }
    pg = t.closest && t.closest("button[data-dpage]");
    if (pg && !pg.disabled) { distState.page = parseInt(pg.getAttribute("data-dpage"), 10) || 1; distRender(); return; }
    pg = t.closest && t.closest("button[data-toppage]");
    if (pg && !pg.disabled) { topState.page = parseInt(pg.getAttribute("data-toppage"), 10) || 1; topLoad(); return; }
    pg = t.closest && t.closest("button[data-recpage]");
    if (pg && !pg.disabled) { recState.page = parseInt(pg.getAttribute("data-recpage"), 10) || 1; recLoad(); return; }
    /* rec 弹窗批量删除 */
    if (t.id === "st-rec-batch-del") {
      var ids = recSelectedIds();
      if (!ids.length) return;
      if (!window.confirm("确定删除选中的 " + ids.length + " 台设备统计记录？此操作不可恢复。")) return;
      var btn = $("st-rec-batch-del");
      btn.disabled = true; btn.textContent = "删除中…";
      stApi({ action: "delete", anonIds: ids }).then(function (j) {
        if (j.ok) stMsg("已删除 " + (j.deleted || ids.length) + " 台");
        else stMsg(j.message || "删除失败", true);
        recLoad(); loadStats();
      }).catch(function () { stMsg("网络错误，请重试", true); recLoad(); });
      return;
    }
    /* 弹窗内设备卡：删除 */
    var del = t.closest("[data-anon-del]");
    if (del) {
      var did = del.getAttribute("data-anon-del");
      if (!window.confirm("确定删除该设备的统计记录？")) return;
      stApi({ action: "delete", anonId: did }).then(function (j) {
        if (j.ok) { stMsg("已删除"); loadStats(); modalReload(m.id); } else stMsg(j.message || "失败", true);
      });
      return;
    }
    /* 弹窗内设备卡：编辑表单展开（显式 block/none，"" 会回落 .fb-item .edit-form{display:none} 永不开） */
    var ed = t.closest("[data-anon-edit]");
    if (ed) {
      var item = ed.closest(".fb-item");
      var form = item && item.querySelector("[data-editform]");
      if (form) form.style.display = form.style.display === "block" ? "none" : "block";
      return;
    }
    /* 弹窗内编辑保存/取消 */
    var actBtn = t.closest("[data-act]");
    if (actBtn) {
      var item2 = actBtn.closest(".fb-item");
      var form2 = item2 && item2.querySelector("[data-editform]");
      if (!form2) return;
      if (actBtn.getAttribute("data-act") === "ecancel") { form2.style.display = "none"; return; }
      if (actBtn.getAttribute("data-act") !== "esave") return;
      var fields = {};
      form2.querySelectorAll("input[data-ef]").forEach(function (inp) {
        var v = inp.value.trim();
        if (v !== "") fields[inp.getAttribute("data-ef")] = v;
      });
      stApi({ action: "update", anonId: item2.getAttribute("data-anon"), fields: fields }).then(function (j) {
        if (j.ok) { stMsg("已保存"); loadStats(); modalReload(m.id); }
        else stMsg(j.message || "保存失败", true);
      }).catch(function () { stMsg("网络错误，请重试", true); });
      return;
    }
    /* 弹窗内动态行链接（提交动态/来源归因） */
    var dev = t.closest("a[data-stdev]");
    if (dev) {
      var idv = dev.getAttribute("data-stdev");
      var ts = dev.getAttribute("data-sttime");
      if (ts) recOpen({ mode: "time", value: ts, label: "时间 " + new Date(parseInt(ts, 10) || 0).toLocaleString() + " 的所有动态记录" });
      else recOpen({ mode: "anon", value: idv, label: "设备 " + idv + " 的详细记录" });
      return;
    }
    var rep = t.closest("a[data-streports]");
    if (rep) { recOpen({ mode: "anonlog", value: rep.getAttribute("data-streports"), label: "设备 " + rep.getAttribute("data-streports") + " 的上报明细（累计上报记录）" }); return; }
    var ip = t.closest("a[data-stip]");
    if (ip) { recOpen({ mode: "ip", value: ip.getAttribute("data-stip"), label: "IP " + ip.getAttribute("data-stip") + " 的所有设备" }); return; }
    var reg = t.closest("a[data-stregion]");
    if (reg) { recOpen({ mode: "region", value: reg.getAttribute("data-stregion"), label: "归属地 " + reg.getAttribute("data-stregion") + " 的所有设备" }); return; }
    var ori = t.closest("a[data-storigin]");
    if (ori) {
      originModalShow({
        visitId: ori.getAttribute("data-storigin") || "",
        src: ori.getAttribute("data-src") || "",
        url: ori.getAttribute("data-url") || "",
        downloadAt: parseInt(ori.getAttribute("data-dl") || "0", 10) || 0,
        attributedAt: parseInt(ori.getAttribute("data-aa") || "0", 10) || 0,
        via: ori.getAttribute("data-via") || "",
        confidence: ori.getAttribute("data-conf") || ""
      });
    }
  }

  /* 弹窗内 change 委托（全选/行复选/每页条数/跳页——原 box 级监听对 body 下弹窗不可达） */
  function modalDelegateChange(m, e) {
    var el = e.target;
    if (el.id === "st-rec-sel-all") {
      var on = el.checked;
      m.querySelectorAll(".sel-item[data-id]").forEach(function (c) { c.checked = on; });
      recUpdateBatch();
      return;
    }
    if (el.classList && el.classList.contains("sel-item") && el.hasAttribute("data-id")) { recUpdateBatch(); return; }
    if (el.hasAttribute && el.hasAttribute("data-stlogmsize")) {
      stLogModalPageSize = clampInt(el.value, stLogModalPageSize, 1, 200);
      stLogModalPage = 1;
      try { localStorage.setItem("stlogm_page_size", String(stLogModalPageSize)); } catch (err) {}
      loadStLogModal();
      return;
    }
    if (el.hasAttribute && el.hasAttribute("data-stlogmjump")) {
      var mx1 = parseInt(el.getAttribute("data-maxpages"), 10) || 1;
      stLogModalPage = Math.min(Math.max(1, parseInt(el.value, 10) || 1), mx1);
      loadStLogModal();
      return;
    }
    if (el.hasAttribute && el.hasAttribute("data-dpagesize")) {
      distState.pageSize = clampInt(el.value, distState.pageSize, 1, 100);
      distState.page = 1;
      try { localStorage.setItem("dist_page_size", String(distState.pageSize)); } catch (err) {}
      distRender();
      return;
    }
    if (el.hasAttribute && el.hasAttribute("data-dpagejump")) {
      var mx2 = parseInt(el.getAttribute("data-maxpages"), 10) || 1;
      distState.page = Math.min(Math.max(1, parseInt(el.value, 10) || 1), mx2);
      distRender();
      return;
    }
    if (el.hasAttribute && el.hasAttribute("data-toppagesize")) {
      topState.pageSize = clampInt(el.value, topState.pageSize, 1, 100);
      topState.page = 1;
      try { localStorage.setItem("top_page_size", String(topState.pageSize)); } catch (err) {}
      topLoad();
      return;
    }
    if (el.hasAttribute && el.hasAttribute("data-toppagejump")) {
      var mx3 = parseInt(el.getAttribute("data-maxpages"), 10) || 1;
      topState.page = Math.min(Math.max(1, parseInt(el.value, 10) || 1), mx3);
      topLoad();
      return;
    }
    if (el.hasAttribute && el.hasAttribute("data-recpagesize")) {
      recState.pageSize = clampInt(el.value, recState.pageSize, 1, 100);
      recState.page = 1;
      try { localStorage.setItem("rec_page_size", String(recState.pageSize)); } catch (err) {}
      recLoad();
      return;
    }
    if (el.hasAttribute && el.hasAttribute("data-recpagejump")) {
      var mx4 = parseInt(el.getAttribute("data-maxpages"), 10) || 1;
      recState.page = Math.min(Math.max(1, parseInt(el.value, 10) || 1), mx4);
      recLoad();
      return;
    }
  }

  function ensureModal(id) {
    var m = document.getElementById(id);
    if (m) return m;
    m = document.createElement("div");
    m.id = id;
    m.className = "st-modal-mask";
    m.innerHTML = '<div class="st-modal-panel"><span class="modal-x" data-close="1" title="关闭">×</span><h3 class="st-modal-title"></h3><div class="st-modal-body st-modal-scroll"></div><div class="st-modal-foot fb-pager"></div></div>';
    document.body.appendChild(m);
    m.addEventListener("click", function (e) {
      if (e.target === m || e.target.getAttribute("data-close") === "1") { m.classList.remove("on"); return; }
      modalDelegateClick(m, e);
    });
    m.addEventListener("change", function (e) { modalDelegateChange(m, e); });
    return m;
  }
  function modalTitle(id, text) { var el = $(id).querySelector(".st-modal-title"); if (el) el.textContent = text; }
  function modalBody(id, html) { var el = $(id).querySelector(".st-modal-body"); if (el) el.innerHTML = html; }
  function modalFoot(id, html) { var el = $(id).querySelector(".st-modal-foot"); if (el) el.innerHTML = html || ""; }

  /* 通用完整分页条（项目级规范：区间信息 + 首末/前后页 + 页码窗口 + 每页条数 + 跳页） */
  function fullPager(total, page, pageSize, prefix, sizes) {
    sizes = sizes || [10, 20, 50, 100, 200];
    var pages = Math.max(1, Math.ceil(total / pageSize));
    if (page > pages) page = pages;
    var from = total === 0 ? 0 : (page - 1) * pageSize + 1;
    var to = Math.min(total, page * pageSize);
    var btn = function (label, p, dis, cur) {
      return '<button type="button" class="pg-btn' + (cur ? " on" : "") + '" data-' + prefix + '="' + p + '"' +
        (dis ? " disabled" : "") + '>' + label + '</button>';
    };
    var nums = "";
    var dots = false;
    for (var p = 1; p <= pages; p++) {
      if (pages > 9 && p > 2 && p < pages - 1 && Math.abs(p - page) > 1) {
        if (!dots) { nums += '<span class="pg-gap">…</span>'; dots = true; }
        continue;
      }
      dots = false;
      nums += btn(String(p), p, false, p === page);
    }
    var maxSize = Math.max(1, sizes[sizes.length - 1] || 200);
    return '<span class="pg-info">当前显示第 ' + from + ' - ' + to + ' 条 · 共 ' + total + ' 条 · 第 ' + page + ' / ' + pages + ' 页</span>' +
      '<span class="pg-btns">' +
      btn("« 首页", 1, page === 1, false) +
      btn("‹ 上一页", page - 1, page === 1, false) +
      nums +
      btn("下一页 ›", page + 1, page >= pages, false) +
      btn("末页 »", pages, page >= pages, false) +
      '</span>' +
      '<span class="pg-size">每页 <input type="number" data-' + prefix + 'size="1" min="1" max="' + maxSize + '" value="' + pageSize + '"> 条</span>' +
      (pages > 1 ? '<span class="pg-jump">跳至 <input type="number" data-' + prefix + 'jump="1" data-maxpages="' + pages + '" min="1" max="' + pages + '" value="' + page + '"> / ' + pages + ' 页</span>' : "");
  }

  /* ================= 设备卡片（主列表与弹窗共用） ================= */
  var EDITABLE_FIELDS = ["软件版本", "操作系统", "CPU", "内存", "磁盘容量", "显卡", "系统语言代码", "地域"];
  function deviceItemHtml(r, opts) {
    opts = opts || {};
    var seen = new Date((r.lastSeen || 0)).toLocaleString();
    var first = new Date((r.firstSeen || 0)).toLocaleDateString();
    var actLine = "";
    if (r.activity && typeof r.activity === "object") {
      actLine = " · 近30天活跃 " + (r.activity.days30 || 0) + " 天";
      if ((r.activity.streak || 0) > 0) actLine += " · 连续活跃 " + r.activity.streak + " 天";
      actLine += " · 累计活跃 " + (r.activity.total || 0) + " 天";
    }
    var meta = [];
    ["软件版本", "操作系统", "系统架构", "CPU", "内存", "磁盘容量", "显卡", "系统语言代码", "地域", "启动次数", "首次上报", "客户端类型"].forEach(function (k) {
      var v = r[k];
      if (!v) return;
      if (k === "系统语言代码") v = langDisp(v);
      meta.push('<tr><td>' + esc(k) + '</td><td>' + esc(v) + '</td></tr>');
    });
    var editForm = '<div class="edit-form" style="display:none;" data-editform>' +
      '<strong style="font-size:13px;">编辑统计字段（留空表示清除该字段）</strong>' +
      EDITABLE_FIELDS.map(function (f) {
        return '<label>' + esc(f) + '<input type="text" data-ef="' + esc(f) + '" value="' + esc(r[f] || "") + '" /></label>';
      }).join("") +
      '<div class="fb-actions"><button type="button" class="adm-btn primary" data-act="esave">保存</button>' +
      '<button type="button" class="adm-btn" data-act="ecancel">取消</button></div></div>';
    var originBlock = "";
    var o = r.origin;
    if (o && typeof o === "object") {
      var suspect = (o.via === "heuristic" || o.confidence === "low");
      var viaText = o.via === "ticket"
        ? ("票据归因" + (suspect ? "（超窗，疑似）" : "（精确）"))
        : "IP+时间启发式（疑似来源）";
      var urlLine = o.url
        ? '<div class="meta"><b>来源链接：</b><a href="' + esc(o.url) + '" target="_blank" rel="noreferrer noopener" style="word-break:break-all;color:var(--brand-red);">' + esc(o.url) + '</a></div>'
        : '<div class="meta"><b>来源链接：</b><span style="color:var(--text-secondary);">无（直接访问）</span></div>';
      var visitLine = o.visitId
        ? '<a href="javascript:void(0)" class="num-link" data-storigin="' + esc(o.visitId) +
          '" data-src="' + esc(o.src || "") + '" data-url="' + esc(o.url || "") +
          '" data-dl="' + esc(String(o.downloadAt || 0)) + '" data-aa="' + esc(String(o.attributedAt || 0)) +
          '" data-via="' + esc(o.via || "") + '" data-conf="' + esc(o.confidence || "") +
          '" title="点击查看该次访问详情">📋 查看该次访问详情</a>'
        : '<span style="color:var(--text-secondary);">（该次访问流水已被裁剪归档）</span>';
      originBlock =
        '<details class="sysinfo"><summary>🔗 来源归因' + (suspect ? '（疑似）' : '') + '</summary>' +
        '<table class="sysinfo-table">' +
        '<tr><td>来源分类</td><td>' + esc(srcBadgeText(o)) + '</td></tr>' +
        '<tr><td>归因方式</td><td>' + esc(viaText) + '</td></tr>' +
        '<tr><td>下载时间</td><td>' + esc(o.downloadAt ? new Date(o.downloadAt).toLocaleString() : "—") + '</td></tr>' +
        '<tr><td>归因时间</td><td>' + esc(o.attributedAt ? new Date(o.attributedAt).toLocaleString() : "—") + '</td></tr>' +
        '<tr><td>访问流水</td><td>' + visitLine + '</td></tr>' +
        '</table>' + urlLine + '</details>';
    }
    var head = (opts.sel
      ? '<label style="display:inline-flex;gap:6px;align-items:center;cursor:pointer;">' +
        '<input type="checkbox" class="sel-item" data-id="' + esc(r.anonId) + '" />' +
        '<strong>🖥 设备唯一ID: ' + esc(String(r.anonId)) + '</strong></label>'
      : '<strong>🖥 设备唯一ID: ' + esc(String(r.anonId)) + '</strong>');
    var btns = [];
    if (!opts.noBtns) {
      if (opts.canEdit) btns.push('<button type="button" class="adm-btn" data-anon-edit="' + esc(r.anonId) + '">编辑</button>');
      btns.push('<button type="button" class="adm-btn danger" data-anon-del="' + esc(r.anonId) + '">删除</button>');
    }
    return '<div class="fb-item" data-anon="' + esc(r.anonId) + '">' +
      '<div class="fb-toolbar"><span>' + head + '</span><div>' + btns.join("") + '</div></div>' +
      '<div class="meta">最近上报: ' + esc(seen) + ' · 首次: ' + esc(first) + ' · 累计上报 ' + esc(r.reports) + ' 次' + actLine + '</div>' +
      originBlock +
      '<details class="sysinfo"><summary>统计字段</summary><table class="sysinfo-table">' + meta.join("") + '</table></details>' +
      editForm + '</div>';
  }

  /* ================= 最近上报设备列表 ================= */
  var stPage = 1;
  var stPageSize = readIntLS("st_page_size", 5, 1);
  function renderStList(rows) {
    var box = $("st-list");
    if (!rows.length) { box.innerHTML = '<p style="color:var(--text-secondary);">暂无设备上报</p>'; return; }
    box.innerHTML = rows.map(function (r) { return deviceItemHtml(r, {}); }).join("");
  }
  function renderStPager(total) {
    $("st-pager").innerHTML = fullPager(total, stPage, stPageSize, "stpage", [5, 10, 20, 50, 100, 200]);
  }
  var lastStListJSON = "";
  function loadListPart() {
    return stApi({ action: "list", page: stPage, pageSize: stPageSize }).then(function (j) {
      if (!j.ok) return;
      var jstr = JSON.stringify({ p: stPage, t: j.total || 0, r: j.rows || [] });
      if (jstr === lastStListJSON) return;
      lastStListJSON = jstr;
      renderStList(j.rows || []);
      renderStPager(j.total || 0);
    }).catch(function () {});
  }

  /* ================= 最近提交动态 ================= */
  var stLogPage = 1;
  var stLogPageSize = readIntLS("stlog_page_size", 10, 1);
  var stLinkUid = 0;
  function stLinkUidNext(p) { return p + '-' + Date.now().toString(36) + '-' + (++stLinkUid); }
  function stLogRowsHtml(rows) {
    return rows.map(function (r) {
      var t = new Date(r.t || 0).toLocaleString();
      var id = String(r.anonId || r.id || "");
      var bits = [];
      if (r.v) bits.push('<span style="color:var(--brand-red);">v' + esc(r.v) + '</span>');
      if (r.region) {
        var mIP = String(r.region).match(/((?:\d{1,3}\.){2}x\.x)\s*$/);
        if (mIP) {
          var reg = String(r.region).slice(0, mIP.index).replace(/\s+$/, '');
          bits.push('📍' + (reg ? '<a href="javascript:void(0)" class="num-link" data-stregion="' + esc(reg) + '" title="点击查看该归属地的所有设备详细记录">' + esc(reg) + '</a> ' : '') +
            '<a href="javascript:void(0)" class="num-link" data-stip="' + esc(mIP[1]) + '" title="点击查看该 IP 的所有设备详细记录">' + esc(mIP[1]) + '</a>');
        }
        else bits.push('📍' + esc(r.region));
      }
      if (r.reports) bits.push('<a href="javascript:void(0)" class="num-link" data-streports="' + esc(id) + '" title="点击查看该设备上报明细列表">上报' + esc(String(r.reports)) + '次</a>');
      if (r.activityTotal) bits.push('累计活跃 ' + esc(String(r.activityTotal)) + ' 天');
      if (r.origin && typeof r.origin === "object") {
        var oa = ' class="num-link" data-storigin="' + esc(r.origin.visitId || "") +
          '" data-src="' + esc(r.origin.src || "") + '" data-url="' + esc(r.origin.url || "") +
          '" data-dl="' + esc(String(r.origin.downloadAt || 0)) + '" data-aa="' + esc(String(r.origin.attributedAt || 0)) +
          '" data-via="' + esc(r.origin.via || "") + '" data-conf="' + esc(r.origin.confidence || "") + '"';
        if (r.origin.visitId) bits.push('<a href="javascript:void(0)"' + oa + ' title="点击查看该次来源访问详情">' + esc(srcBadgeText(r.origin)) + '</a>');
        else bits.push('<span' + oa + ' style="color:var(--text-secondary);">' + esc(srcBadgeText(r.origin)) + '</span>');
      }
      return '<div class="stlog-row">' +
        '<a href="javascript:void(0)" class="num-link" data-stdev="' + esc(id) + '" data-sttime="' + esc(String(r.t || 0)) + '" title="点击查看此时间的所有动态记录">🕘 ' + esc(t) + '</a> · ' +
        '设备 ' + esc(id) + ' · ' +
        (bits.length ? ' · ' + bits.join(' · ') : '') + '</div>';
    }).join("");
  }
  function renderStLog(rows, total) {
    var box = $("st-log");
    if (!rows || !rows.length) { box.innerHTML = '<p style="color:var(--text-secondary);">暂无提交动态</p>'; $("st-log-pager").innerHTML = ""; return; }
    box.innerHTML = '<div class="fb-item">' + stLogRowsHtml(rows) + '</div>';
    $("st-log-pager").innerHTML = fullPager(total, stLogPage, stLogPageSize, "stlog");
  }
  function loadStLog() {
    stApi({ action: "log", page: stLogPage, pageSize: stLogPageSize }).then(function (j) {
      if (j.ok) renderStLog(j.rows || [], j.total || 0);
    }).catch(function () {});
  }

  /* ================= 分布维度设备明细弹窗（bucket/anon/anonlog/time/ip/region） ================= */
  var recState = { mode: "bucket", bucket: "", value: "", label: "", page: 1, total: 0, rows: [],
    pageSize: readIntLS("rec_page_size", 10, 1), extra: null };
  function recSelectedIds() {
    var m = $("stRecModal");
    if (!m) return [];
    /* [data-id] 排除全选框自身（20261209：全选框补 sel-item 样式类后须排除，防 null id 混入 POST） */
    return Array.prototype.slice.call(m.querySelectorAll(".sel-item[data-id]:checked"))
      .map(function (c) { return c.getAttribute("data-id"); });
  }
  function recUpdateBatch() {
    var m = $("stRecModal"); if (!m) return;
    var n = recSelectedIds().length;
    var boxes = m.querySelectorAll(".sel-item[data-id]");
    var btn = m.querySelector("#st-rec-batch-del");
    var all = m.querySelector("#st-rec-sel-all");
    if (btn) { btn.disabled = n === 0; btn.textContent = "删除选中（" + n + "）"; }
    if (all) { all.checked = boxes.length > 0 && n === boxes.length; all.indeterminate = n > 0 && n < boxes.length; }
  }
  function recRenderList() {
    var body = $("stRecModal").querySelector(".st-modal-body");
    if (!recState.rows.length) {
      body.innerHTML = '<p style="color:var(--text-secondary);">暂无设备记录</p>';
      recUpdateBatch();
      return;
    }
    body.innerHTML = recState.rows.map(function (r) { return deviceItemHtml(r, { sel: true, canEdit: true }); }).join("");
    recUpdateBatch();
  }
  function recRenderPager() {
    modalFoot("stRecModal", fullPager(recState.total, recState.page, recState.pageSize, "recpage", [5, 10, 20, 50, 100]));
  }
  function recLoad() {
    modalBody("stRecModal", '<p style="color:var(--text-secondary);">加载中…</p>');
    if (recState.mode === "time") {
      stApi({ action: "devices_by_time", ts: parseInt(recState.value, 10) || 0 }).then(function (j) {
        if (!j.ok) { modalBody("stRecModal", '<p style="color:var(--danger);">' + esc(j.message || "加载失败") + '</p>'); modalFoot("stRecModal", ""); return; }
        var rows = j.rows || [];
        recState.total = rows.length;
        recState.rows = rows.slice((recState.page - 1) * recState.pageSize, recState.page * recState.pageSize);
        if (!recState.rows.length) { modalBody("stRecModal", '<p style="color:var(--text-secondary);">该时间暂无动态记录（流水仅保留最新 500 条）</p>'); modalFoot("stRecModal", ""); return; }
        modalBody("stRecModal", recState.rows.map(function (r) {
          var head = '<div class="meta"><b>🕘 上报时间：' + esc(new Date(r.t || 0).toLocaleString()) + '</b>' +
            (r.v ? ' · <span style="color:var(--brand-red);">v' + esc(r.v) + '</span>' : '') +
            (r.anonId ? ' · 设备 ' + esc(String(r.anonId).slice(0, 12)) + '…' : '') + '</div>';
          var card = r.device ? deviceItemHtml(r.device, { canEdit: true })
            : '<p style="color:var(--text-secondary);">该设备的统计档案已被删除，仅剩流水记录</p>';
          return head + card + '<hr style="border:none;border-top:1px dashed var(--border);margin:10px 0;" />';
        }).join(""));
        recRenderPager();
      }).catch(function () { modalBody("stRecModal", '<p style="color:var(--danger);">加载失败，请重试</p>'); });
      return;
    }
    if (recState.mode === "anonlog") {
      var pDev = recState.extra ? Promise.resolve({ ok: true, row: recState.extra })
        : stApi({ action: "device", anonId: recState.value });
      Promise.all([
        pDev,
        stApi({ action: "device_log", anonId: recState.value, page: recState.page, pageSize: recState.pageSize })
      ]).then(function (rs) {
        var jDev = rs[0], jLog = rs[1];
        if (!jLog.ok) { modalBody("stRecModal", '<p style="color:var(--danger);">' + esc(jLog.message || "加载失败") + '</p>'); modalFoot("stRecModal", ""); return; }
        if (jDev.ok && jDev.row) recState.extra = jDev.row;
        var devRow = recState.extra;
        var rows = jLog.rows || [];
        recState.total = jLog.total || 0;
        if (!rows.length || !devRow) {
          modalBody("stRecModal", '<p style="color:var(--text-secondary);">暂无上报流水（全局流水仅保留最新 500 条）' + (!devRow ? '；设备档案已被删除' : '') + '</p>');
          modalFoot("stRecModal", "");
          return;
        }
        modalBody("stRecModal", rows.map(function (r) {
          return '<div class="meta"><b>🕘 本次上报时间：' + esc(new Date(r.t || 0).toLocaleString()) + '</b>' +
            (r.v ? ' · <span style="color:var(--brand-red);">v' + esc(r.v) + '</span>' : '') + '</div>' +
            deviceItemHtml(devRow, { canEdit: true }) +
            '<hr style="border:none;border-top:1px dashed var(--border);margin:10px 0;" />';
        }).join(""));
        recRenderPager();
      }).catch(function () { modalBody("stRecModal", '<p style="color:var(--danger);">加载失败，请重试</p>'); });
      return;
    }
    if (recState.mode === "anon") {
      stApi({ action: "device", anonId: recState.value }).then(function (j) {
        if (!j.ok) { modalBody("stRecModal", '<p style="color:var(--danger);">' + esc(j.message || "加载失败") + '</p>'); modalFoot("stRecModal", ""); return; }
        recState.rows = [j.row]; recState.total = 1;
        recRenderList(); recRenderPager();
      }).catch(function () { modalBody("stRecModal", '<p style="color:var(--danger);">加载失败，请重试</p>'); });
      return;
    }
    if (recState.mode === "region") {
      stApi({ action: "devices_by_region", region: recState.value }).then(function (j) {
        if (!j.ok) { modalBody("stRecModal", '<p style="color:var(--danger);">' + esc(j.message || "加载失败") + '</p>'); modalFoot("stRecModal", ""); return; }
        recState.total = (j.rows || []).length;
        recState.rows = j.rows.slice((recState.page - 1) * recState.pageSize, recState.page * recState.pageSize);
        recRenderList(); recRenderPager();
      }).catch(function () { modalBody("stRecModal", '<p style="color:var(--danger);">加载失败，请重试</p>'); });
      return;
    }
    if (recState.mode === "ip") {
      stApi({ action: "devices_by_ip", ip: recState.value }).then(function (j) {
        if (!j.ok) { modalBody("stRecModal", '<p style="color:var(--danger);">' + esc(j.message || "加载失败") + '</p>'); modalFoot("stRecModal", ""); return; }
        recState.total = (j.rows || []).length;
        recState.rows = j.rows.slice((recState.page - 1) * recState.pageSize, recState.page * recState.pageSize);
        recRenderList(); recRenderPager();
      }).catch(function () { modalBody("stRecModal", '<p style="color:var(--danger);">加载失败，请重试</p>'); });
      return;
    }
    stApi({ action: "bucket_list", bucket: recState.bucket, value: recState.value, page: recState.page, pageSize: recState.pageSize })
      .then(function (j) {
        if (!j.ok) { modalBody("stRecModal", '<p style="color:var(--danger);">' + esc(j.message || "加载失败") + '</p>'); return; }
        recState.rows = j.rows || [];
        recState.total = j.total || 0;
        recRenderList();
        recRenderPager();
      }).catch(function () {
        modalBody("stRecModal", '<p style="color:var(--danger);">加载失败，请重试</p>');
      });
  }
  function recOpen(cfg) {
    var m = ensureModal("stRecModal");
    /* 弹窗工具行（全选 + 批量删除）只在设备列表模式下出现 */
    if (!m.querySelector("#st-rec-batch-del")) {
      var panel = m.querySelector(".st-modal-panel");
      var bar = document.createElement("div");
      bar.className = "fb-toolbar";
      bar.innerHTML = '<label style="display:inline-flex;gap:6px;align-items:center;cursor:pointer;font-size:13px;color:var(--text-secondary);">' +
        '<input type="checkbox" id="st-rec-sel-all" class="sel-item" /> 全选本页</label>' +
        '<button type="button" class="adm-btn danger" id="st-rec-batch-del" disabled>删除选中（0）</button>';
      panel.insertBefore(bar, m.querySelector(".st-modal-body"));
    }
    recState.mode = cfg.mode;
    recState.bucket = cfg.bucket || "";
    recState.value = cfg.value;
    recState.label = cfg.label || cfg.value || "";
    recState.extra = cfg.extra === undefined ? null : cfg.extra;
    recState.page = 1;
    m.classList.add("on");
    modalTitle("stRecModal", recState.label + " — 设备明细");
    recLoad();
  }

  /* ================= 分布全量取值弹窗 ================= */
  var distState = { key: "", title: "", page: 1, pageSize: readIntLS("dist_page_size", 10, 1) };
  function distEntries(key) {
    var b = (lastSummary && lastSummary.full && lastSummary.full[key]) || {};
    return Object.keys(b).map(function (k) {
      var name = key === "byLang" ? langDisp(k) : (key === "bySrc" ? srcLabel(k) : k);
      return { name: name, key: k, count: b[k] };
    });
  }
  function distRender() {
    var items = distEntries(distState.key);
    var pages = Math.max(1, Math.ceil(items.length / distState.pageSize));
    if (distState.page > pages) distState.page = pages;
    if (distState.page < 1) distState.page = 1;
    var from = items.length === 0 ? 0 : (distState.page - 1) * distState.pageSize + 1;
    var to = Math.min(items.length, distState.page * distState.pageSize);
    modalTitle("stDistModal", distState.title + "（共 " + items.length + " 项）");
    var rows = items.slice((distState.page - 1) * distState.pageSize, distState.page * distState.pageSize)
      .map(function (it, i) {
        return '<tr><td>' + (from + i) + '</td><td>' + esc(it.name) + '</td><td><a href="javascript:void(0)" class="num-link" data-recdist="' + esc(distState.key) + '" data-recvalue="' + esc(it.key) + '" data-reclabel="' + esc(it.name) + '" title="点击查看该取值下的设备明细列表">' + it.count + ' 台</a></td></tr>';
      }).join("");
    modalBody("stDistModal",
      '<table class="sysinfo-table"><thead><tr><td>#</td><td>名称 / 数值</td><td>上报台数</td></tr></thead><tbody>' +
      (rows || '<tr><td colspan="3" style="color:var(--text-secondary);">暂无数据</td></tr>') + '</tbody></table>');
    modalFoot("stDistModal", fullPager(items.length, distState.page, distState.pageSize, "dpage", [5, 10, 20, 50, 100]));
  }

  /* ================= 顶部统计卡片明细弹窗 ================= */
  var topState = { window: "all", title: "", page: 1, pageSize: readIntLS("top_page_size", 10, 1) };
  function topLoad() {
    var m = ensureModal("stTopModal");
    m.classList.add("on");
    modalTitle("stTopModal", topState.title);
    modalBody("stTopModal", '<p style="color:var(--text-secondary);">加载中…</p>');
    stApi({ action: "active_list", window: topState.window, page: topState.page, pageSize: topState.pageSize }).then(function (j) {
      if (!j.ok) { modalBody("stTopModal", '<p style="color:var(--danger);">' + esc(j.message || "加载失败") + '</p>'); modalFoot("stTopModal", ""); return; }
      var rows = j.rows || [], total = j.total || 0;
      modalBody("stTopModal", rows.length
        ? rows.map(function (r) { return deviceItemHtml(r, {}); }).join("")
        : '<p style="color:var(--text-secondary);">暂无设备记录</p>');
      modalFoot("stTopModal", fullPager(total, topState.page, topState.pageSize, "toppage", [5, 10, 20, 50, 100]));
    }).catch(function () {
      modalBody("stTopModal", '<p style="color:var(--danger);">加载失败，请重试</p>');
    });
  }

  /* ================= 累计活跃天数全量弹窗 ================= */
  function daysFullLoad() {
    var m = ensureModal("stDaysModal");
    m.classList.add("on");
    modalTitle("stDaysModal", "累计活跃天数（全量）");
    modalBody("stDaysModal", '<p style="color:var(--text-secondary);">加载中…</p>');
    stApi({ action: "active_days_top", top: 20 }).then(function (j) {
      if (!j.ok) { modalBody("stDaysModal", '<p style="color:var(--danger);">' + esc(j.message || "加载失败") + '</p>'); return; }
      var full = j.full || {};
      var ids = Object.keys(full);
      ids.sort(function (a, b) { return (full[b] || 0) - (full[a] || 0); });
      modalBody("stDaysModal", ids.length
        ? '<table class="sysinfo-table"><thead><tr><td>#</td><td>设备 ID</td><td>累计活跃天数</td></tr></thead><tbody>' +
          ids.map(function (id, i) {
            return '<tr><td>' + (i + 1) + '</td><td><a href="javascript:void(0)" class="num-link" data-recdays="' + esc(id) + '" data-days="' + (full[id] || 0) + '">' + esc(id) + '</a></td><td>' + (full[id] || 0) + '</td></tr>';
          }).join("") + '</tbody></table>'
        : '<p style="color:var(--text-secondary);">暂无数据</p>');
      modalFoot("stDaysModal", "");
    }).catch(function () {
      modalBody("stDaysModal", '<p style="color:var(--danger);">加载失败，请重试</p>');
    });
  }

  /* ================= 提交动态全量弹窗 ================= */
  var stLogModalPage = 1;
  var stLogModalPageSize = readIntLS("stlogm_page_size", 10, 1);
  function loadStLogModal() {
    var m = ensureModal("stlogModal");
    m.classList.add("on");
    modalBody("stlogModal", '<p style="color:var(--text-secondary);">加载中…</p>');
    stApi({ action: "log", page: stLogModalPage, pageSize: stLogModalPageSize }).then(function (j) {
      if (!j.ok) { modalBody("stlogModal", '<p style="color:var(--danger);">' + esc(j.message || "加载失败") + '</p>'); modalFoot("stlogModal", ""); return; }
      var rows = j.rows || [], total = j.total || 0;
      if (!rows.length) { modalBody("stlogModal", '<p style="color:var(--text-secondary);">暂无提交动态</p>'); modalFoot("stlogModal", ""); return; }
      modalBody("stlogModal", '<div class="fb-item">' + stLogRowsHtml(rows) + '</div>');
      modalFoot("stlogModal", fullPager(total, stLogModalPage, stLogModalPageSize, "stlogm"));
      modalTitle("stlogModal", "全部提交动态（共 " + total + " 条）");
    }).catch(function () {
      modalBody("stlogModal", '<p style="color:var(--danger);">加载失败，请重试</p>');
    });
  }

  /* ================= 来源详情弹窗（visit_link 联查） ================= */
  function originModalShow(origin) {
    var m = ensureModal("stOriginModal");
    m.classList.add("on");
    modalTitle("stOriginModal", "来源详情 — " + srcBadgeText(origin));
    var base =
      '<div class="fb-item">' +
      '<div class="meta"><b>来源分类：</b>' + esc(srcBadgeText(origin)) + '</div>' +
      '<div class="meta"><b>归因方式：</b>' + esc(origin.via === "ticket"
        ? ("下载票据" + ((origin.via === "heuristic" || origin.confidence === "low") ? "（超窗，疑似）" : "（精确）"))
        : "IP+时间启发式（疑似来源）") + '</div>' +
      '<div class="meta"><b>下载时间：</b>' + esc(origin.downloadAt ? new Date(origin.downloadAt).toLocaleString() : "—") + '</div>' +
      '<div class="meta"><b>归因时间：</b>' + esc(origin.attributedAt ? new Date(origin.attributedAt).toLocaleString() : "—") + '</div>' +
      (origin.url
        ? '<div class="meta"><b>完整来源URL：</b><a href="' + esc(origin.url) + '" target="_blank" rel="noreferrer noopener" style="word-break:break-all;color:var(--brand-red);">' + esc(origin.url) + '</a></div>'
        : '<div class="meta"><b>完整来源URL：</b><span style="color:var(--text-secondary);">无（直接访问）</span></div>') +
      '</div>';
    modalBody("stOriginModal", base + '<p style="color:var(--text-secondary);">加载访问详情…</p>');
    modalFoot("stOriginModal", "");
    if (!origin.visitId) { modalBody("stOriginModal", base + '<p style="color:var(--text-secondary);">该次访问流水已被裁剪归档，无详情。</p>'); return; }
    stApi({ action: "visit_link", visitId: origin.visitId }).then(function (j) {
      var v = j.row;
      if (!j.ok || !v) { modalBody("stOriginModal", base + '<p style="color:var(--text-secondary);">' + esc(j.message || "该次访问流水已被裁剪归档，无详情。") + '</p>'); return; }
      modalBody("stOriginModal", base +
        '<div class="fb-item">' +
        '<div class="meta"><b>该次访问详情：</b></div>' +
        '<div class="meta">🕘 ' + esc(new Date(v.t || 0).toLocaleString()) + ' · 页面 ' + esc(v.p || "") + '</div>' +
        '<div class="meta">来源域名：' + esc(v.r || "直接访问") + '</div>' +
        (v.rf ? '<div class="meta">完整来源链接：<a href="' + esc(v.rf) + '" target="_blank" rel="noreferrer noopener" style="word-break:break-all;color:var(--brand-red);">' + esc(v.rf) + '</a></div>' : '') +
        '<div class="meta">IP：' + esc(v.f || v.ip || "-") + (v.region ? ' <span style="color:var(--text-secondary);">(' + esc(v.region) + ')</span>' : '') + '</div>' +
        '<div class="meta">浏览器：' + esc(v.ua || "-") + ' · UV ' + esc(v.uv || "-") + '</div>' +
        '</div>');
    }).catch(function () {
      modalBody("stOriginModal", base + '<p style="color:var(--danger);">加载失败，请重试</p>');
    });
  }

  /* ================= 事件绑定（骨架创建后一次性委托） ================= */
  function wireEvents() {
    var box = $("tab-stats");
    if (!box || box.getAttribute("data-st-wired") === "1") return;
    box.setAttribute("data-st-wired", "1");

    /* --- click 委托 --- */
    box.addEventListener("click", function (e) {
      var t = e.target;

      /* 主列表/提交动态分页按钮（20261209 修复：原挂 change 的 BUTTON 分支永不触发=分页点击悬空） */
      var mp = t.closest && t.closest("button[data-stpage]");
      if (mp && !mp.disabled) { var p0 = parseInt(mp.getAttribute("data-stpage"), 10); if (p0 >= 1 && p0 !== stPage) { stPage = p0; loadListPart(); } return; }
      mp = t.closest && t.closest("button[data-stlog]");
      if (mp && !mp.disabled) { stLogPage = parseInt(mp.getAttribute("data-stlog"), 10) || 1; loadStLog(); return; }

      /* 顶部三卡明细 */
      var top = t.closest("a[data-topstat]");
      if (top) { topState.window = top.getAttribute("data-topstat") || "all"; topState.title = top.getAttribute("data-title") || "设备明细"; topState.page = 1; topLoad(); return; }

      /* 分布卡数字 → 该取值设备明细 */
      var numEl = t.closest(".num-link");
      if (numEl && numEl.hasAttribute("data-dist") && !numEl.hasAttribute("data-recdays")) {
        recOpen({ mode: "bucket", bucket: numEl.getAttribute("data-dist"), value: numEl.getAttribute("data-value"),
          label: numEl.getAttribute("data-label") || numEl.getAttribute("data-value") });
        return;
      }
      /* 累计活跃天数 N 天链接 → 单设备上报动态 */
      var rd = t.closest("a[data-recdays]");
      if (rd) { recOpen({ mode: "anonlog", value: rd.getAttribute("data-recdays"), label: "设备 " + rd.getAttribute("data-recdays") + " 的上报动态（累计活跃 " + (rd.getAttribute("data-days") || "0") + " 天）" }); return; }
      /* days 全量弹窗 */
      if (t.closest("[data-daysfull]")) { daysFullLoad(); return; }
      /* 分布卡标题 → 全量取值弹窗 */
      var dl = t.closest(".dist-link[data-dist]");
      if (dl && lastSummary) { distState.key = dl.getAttribute("data-dist"); distState.title = dl.getAttribute("data-title"); distState.page = 1; ensureModal("stDistModal").classList.add("on"); distRender(); return; }
      /* 动态标题 → 全量动态弹窗 */
      if (t.closest("[data-stlogfull]")) { stLogModalPage = 1; loadStLogModal(); return; }
      /* 动态行内：时间/设备 → 记录弹窗 */
      var dev = t.closest("a[data-stdev]");
      if (dev) {
        var id = dev.getAttribute("data-stdev");
        var ts = dev.getAttribute("data-sttime");
        if (ts) recOpen({ mode: "time", value: ts, label: "时间 " + new Date(parseInt(ts, 10) || 0).toLocaleString() + " 的所有动态记录" });
        else recOpen({ mode: "anon", value: id, label: "设备 " + id + " 的详细记录" });
        return;
      }
      var rep = t.closest("a[data-streports]");
      if (rep) { recOpen({ mode: "anonlog", value: rep.getAttribute("data-streports"), label: "设备 " + rep.getAttribute("data-streports") + " 的上报明细（累计上报记录）" }); return; }
      var ip = t.closest("a[data-stip]");
      if (ip) { recOpen({ mode: "ip", value: ip.getAttribute("data-stip"), label: "IP " + ip.getAttribute("data-stip") + " 的所有设备" }); return; }
      var reg = t.closest("a[data-stregion]");
      if (reg) { recOpen({ mode: "region", value: reg.getAttribute("data-stregion"), label: "归属地 " + reg.getAttribute("data-stregion") + " 的所有设备" }); return; }
      /* dist 弹窗内台数链接 → 该取值设备明细（rec 弹窗） */
      var rcd = t.closest("a[data-recdist]");
      if (rcd) {
        recOpen({ mode: "bucket", bucket: rcd.getAttribute("data-recdist"), value: rcd.getAttribute("data-recvalue"),
          label: rcd.getAttribute("data-reclabel") || rcd.getAttribute("data-recvalue") });
        return;
      }
      /* 来源归因详情 */
      var ori = t.closest("a[data-storigin]");
      if (ori) {
        originModalShow({
          visitId: ori.getAttribute("data-storigin") || "",
          src: ori.getAttribute("data-src") || "",
          url: ori.getAttribute("data-url") || "",
          downloadAt: parseInt(ori.getAttribute("data-dl") || "0", 10) || 0,
          attributedAt: parseInt(ori.getAttribute("data-aa") || "0", 10) || 0,
          via: ori.getAttribute("data-via") || "",
          confidence: ori.getAttribute("data-conf") || ""
        });
        return;
      }
      /* 主列表删除 */
      var del = t.closest("[data-anon-del]");
      if (del) {
        var did = del.getAttribute("data-anon-del");
        if (!window.confirm("确定删除该设备的统计记录？")) return;
        stApi({ action: "delete", anonId: did }).then(function (j) {
          if (j.ok) { stMsg("已删除"); loadStats(); } else stMsg(j.message || "失败", true);
        });
        return;
      }
      /* 编辑按钮 → 展开表单（显式 block/none，"" 会回落 .fb-item .edit-form{display:none} 永不开） */
      var ed = t.closest("[data-anon-edit]");
      if (ed) {
        var item = ed.closest(".fb-item");
        var form = item && item.querySelector("[data-editform]");
        if (form) form.style.display = form.style.display === "block" ? "none" : "block";
        return;
      }
      /* 编辑保存/取消 */
      var actBtn = t.closest("[data-act]");
      if (actBtn) {
        var item2 = actBtn.closest(".fb-item");
        var form2 = item2 && item2.querySelector("[data-editform]");
        if (!form2) return;
        if (actBtn.getAttribute("data-act") === "ecancel") { form2.style.display = "none"; return; }
        if (actBtn.getAttribute("data-act") !== "esave") return;
        var fields = {};
        form2.querySelectorAll("input[data-ef]").forEach(function (inp) {
          var v = inp.value.trim();
          if (v !== "") fields[inp.getAttribute("data-ef")] = v;
        });
        stApi({ action: "update", anonId: item2.getAttribute("data-anon"), fields: fields }).then(function (j) {
          if (j.ok) { stMsg("已保存"); loadStats(); }
          else stMsg(j.message || "保存失败", true);
        }).catch(function () { stMsg("网络错误，请重试", true); });
        return;
      }
      /* rec 弹窗批量删除 */
      if (t.id === "st-rec-batch-del") {
        var ids = recSelectedIds();
        if (!ids.length) return;
        if (!window.confirm("确定删除选中的 " + ids.length + " 台设备统计记录？此操作不可恢复。")) return;
        var btn = $("st-rec-batch-del");
        btn.disabled = true; btn.textContent = "删除中…";
        stApi({ action: "delete", anonIds: ids }).then(function (j) {
          if (j.ok) stMsg("已删除 " + (j.deleted || ids.length) + " 台");
          else stMsg(j.message || "删除失败", true);
          recLoad();
        }).catch(function () { stMsg("网络错误，请重试", true); recLoad(); });
        return;
      }
    });

    /* --- change 委托（主列表每页条数/跳页 + 自动刷新秒数；分页按钮分支已移入 click，
         弹窗内交互走 ensureModal 的弹窗级委托——box 监听对 body 下弹窗不可达） --- */
    box.addEventListener("change", function (e) {
      var el = e.target;
      /* 主列表每页条数 */
      if (el.hasAttribute && el.hasAttribute("data-stpagesize")) {
        stPageSize = clampInt(el.value, stPageSize, 1, 200);
        stPage = 1;
        try { localStorage.setItem("st_page_size", String(stPageSize)); } catch (err) {}
        loadListPart();
        return;
      }
      /* 提交动态每页条数/跳页 */
      if (el.hasAttribute && el.hasAttribute("data-stlogsize")) {
        stLogPageSize = clampInt(el.value, stLogPageSize, 1, 200);
        stLogPage = 1;
        try { localStorage.setItem("stlog_page_size", String(stLogPageSize)); } catch (err) {}
        loadStLog();
        return;
      }
      if (el.hasAttribute && el.hasAttribute("data-stlogjump")) {
        var mx2 = parseInt(el.getAttribute("data-maxpages"), 10) || 1;
        stLogPage = Math.min(Math.max(1, parseInt(el.value, 10) || 1), mx2);
        loadStLog();
        return;
      }
      /* 自动刷新秒数 */
      if (el.id === "stlog-refresh-sec") { applyLogRefresh(); return; }
      if (el.id === "st-full-refresh-sec") { applyFullRefresh(); return; }
    });

    /* 刷新 / 清空 */
    var refreshBtn = $("st-refresh");
    if (refreshBtn) refreshBtn.addEventListener("click", function () { loadStats(); });
    var purgeBtn = $("st-purge");
    if (purgeBtn) purgeBtn.addEventListener("click", function () {
      if (!window.confirm("确定清空全部客户端统计数据？此操作不可恢复。")) return;
      stApi({ action: "purge" }).then(function (j) {
        if (j.ok) { stMsg("已清空"); loadStats(); } else stMsg(j.message || "失败", true);
      });
    });

    /* 全局委托已由 ensureModal 的弹窗级 click/change 接管（20261209：原 document 级
       stlogModal 专用监听只覆盖 stlogModal 且漏 rec/top 弹窗，随弹窗级委托一并退役） */
  }

  function clampInt(v, fallback, min, max) {
    var n = parseInt(v, 10);
    if (!isFinite(n)) n = fallback;
    if (n < min) n = min;
    if (n > max) n = max;
    return n;
  }

  /* ================= 自动刷新 ================= */
  var stLogTimer = null;
  var stFullTimer = null;
  function stVisible() {
    if (document.hidden) return false;
    var tab = $("tab-stats");
    if (!tab || !tab.classList.contains("on")) return false;
    if (!getAuth()) return false;
    return true;
  }
  function applyLogRefresh() {
    var inp = $("stlog-refresh-sec");
    if (!inp) return;
    var sec = clampInt(inp.value, 10, 0, 86400);
    if (sec > 0 && sec < 5) sec = 5;
    inp.value = sec;
    try { localStorage.setItem("stlog_refresh_sec", String(sec)); } catch (err) {}
    if (stLogTimer) { clearInterval(stLogTimer); stLogTimer = null; }
    if (sec >= 1) stLogTimer = setInterval(function () {
      if (!stVisible()) return;
      var m = $("stlogModal");
      if (m && m.classList.contains("on")) return; /* 全量弹窗打开时不刷新，保持分页位置 */
      loadStLog();
    }, sec * 1000);
  }
  function applyFullRefresh() {
    var inp = $("st-full-refresh-sec");
    if (!inp) return;
    var n = clampInt(inp.value, 60, 0, 86400);
    inp.value = n;
    try { localStorage.setItem("st_full_refresh_sec", String(n)); } catch (err) {}
    if (stFullTimer) { clearInterval(stFullTimer); stFullTimer = null; }
    if (n >= 1) stFullTimer = setInterval(function () {
      if (!stVisible()) return;
      loadSummaryPart();
      loadActiveDaysTop();
      loadListPart();
    }, n * 1000);
  }
  function applySavedRefresh() {
    var logInp = $("stlog-refresh-sec");
    if (logInp) {
      var saved = readIntLS("stlog_refresh_sec", 10, 0);
      if (!isFinite(saved) || saved < 0 || saved > 86400) saved = 10;
      if (saved > 0 && saved < 5) saved = 10;
      logInp.value = saved;
    }
    var fullInp = $("st-full-refresh-sec");
    if (fullInp) {
      var saved2 = readIntLS("st_full_refresh_sec", 60, 0);
      if (!isFinite(saved2) || saved2 < 0 || saved2 > 86400) saved2 = 60;
      fullInp.value = saved2;
    }
    applyLogRefresh();
    applyFullRefresh();
  }

  /* ================= 入口 ================= */
  var lastSummaryJSON = "";
  function loadSummaryPart() {
    return stApi({ action: "summary" }).then(function (j) {
      if (!j.ok) { stMsg(j.message || "加载失败，请重试", true); return; }
      var jstr = JSON.stringify(j.summary);
      if (jstr === lastSummaryJSON) return;
      lastSummaryJSON = jstr;
      renderSummary(j.summary);
    }).catch(function (err) {
      if (err && err.message === "NOT_AUTHED") stMsg("请先登录管理后台", true);
    });
  }
  function loadStats() {
    authCache = getAuth();
    if (!authCache) {
      var box = $("tab-stats");
      if (box) box.innerHTML = '<p style="color:var(--text-secondary);padding:20px 0;">统计看板需先登录管理后台。</p>';
      skeletonReady = false;
      return;
    }
    loadSummaryPart();
    loadActiveDaysTop();
    stLogPage = 1;
    loadStLog();
    loadListPart();
  }

  window.loadStatsTab = function () {
    ensureStyle();
    ensureSkeleton();
    loadStats();
  };

  /* 供单测/fixture 断言的内部引用（不对外承诺） */
  window.__stTest = { esc: esc, fullPager: fullPager, langDisp: langDisp, distCard: distCard, deviceItemHtml: deviceItemHtml, stLogRowsHtml: stLogRowsHtml };
})();
