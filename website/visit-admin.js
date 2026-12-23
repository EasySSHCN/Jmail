/* visit-admin.js — 官网后台「访客统计」标签页独立呈现模块（20261209）
 * 移植自同族 EasySSH admin.html 的 visit 渲染段（v5.1.x），改写为独立 IIFE：
 *   - 只挂 window.loadVisitTab = function(){...}（幂等，可重复调用 = 刷数据）
 *   - 渲染进 admin.html 预置的空容器 <div class="tab-panel" id="tab-visit"></div>
 *   - tab 按钮/面板切换与 <script> 引入由页面（admin.html 集成方）负责
 * 依赖：登录态 window.state.user / state.token（admin.html 已暴露 window.state；
 *       缺失时兜底读 sessionStorage 的 fb_user / fb_token，同 ab-admin-events.js 模式）
 * 数据源：POST api/visit/admin.php
 *   { action:"summary",  user, token }                          → { ok, summary:{...} }
 *   { action:"recent",   user, token, page, pageSize }          → { ok, rows, total }
 *   { action:"produced", user, token, page, pageSize }          → { ok, rows, total }
 *   { action:"detail",   user, token, type, scope, page, pageSize, filter? } → { ok, rows, total, kind }
 *   { action:"purge",    user, token }                          → { ok }
 * 呈现：9 卡（今日/本周/累计 × IP/UV/PV，数字可点开明细）+ 30 天趋势自绘条形（PV/UV/IP 三柱同比例尺，
 *       左侧 Y 轴刻度）+ TOP5 卡（热门页面/来源/浏览器/访客 IP，标题与行内数字联动明细弹窗）
 *       + 「已产生设备的访客记录」宽卡（完整分页）+ 「最近访客」分页列表 + 明细弹窗（modal-mask 同构）
 *       + 自动异步刷新（默认 6 秒可自定义，0=关闭，localStorage 记忆；页面后台/非本页/弹窗打开时跳过）
 * 纪律：样式 <style id="vst-style"> 幂等注入，全部引用 style.css 既有变量（--brand-red/--success/
 *       --danger/--text-secondary/--bg/--surface/--surface-alt/--border/--radius-*），零新色值；
 *       弹窗与分页复用页面既有 modal-mask/modal-box/modal-x/fb-pager/pg-btn/pg-size 类；
 *       所有动态文本经 esc() 转义。
 */
(function () {
  'use strict';
  var VST_API = 'api/visit/admin.php';

  /* ---------- 小工具 ---------- */

  function esc(s) {
    return String(s == null ? '' : s).replace(/[&<>"']/g, function (c) {
      return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c];
    });
  }

  function $(id) { return document.getElementById(id); }

  function creds() {
    var s = window.state || {};
    try {
      var ss = window.sessionStorage;
      if (!s.user && ss) s.user = ss.getItem('fb_user') || '';
      if (!s.token && ss) s.token = ss.getItem('fb_token') || '';
    } catch (e) {}
    return { user: s.user || '', token: s.token || '' };
  }

  function vstPost(body) {
    var c = creds();
    body.user = c.user;
    body.token = c.token;
    return fetch(VST_API, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'X-Requested-With': 'fetch' },
      body: JSON.stringify(body)
    }).then(function (r) { return r.json(); });
  }

  function intPref(key, def) {
    try {
      var n = parseInt(localStorage.getItem(key) || '', 10);
      if (isFinite(n) && n >= 1) return n;
    } catch (e) {}
    return def;
  }

  /* ---------- 状态 ---------- */

  var vstPage = 1;
  var vstPageSize = intPref('v_page_size', 20);
  var vProdPage = 1;
  var vProdPageSize = intPref('vprod_page_size', 10);
  var vRows = [];      /* 最近一次「最近访客」页行（供「来自xxx」链接回显详情） */
  var vProdRows = [];  /* 当前「已产生设备」页行 */
  var vDetail = { type: 'visits', scope: 'today', title: '', filter: null, page: 1, pageSize: intPref('vdetail_page_size', 10) };
  var vFullTimer = null;

  /* ---------- 样式（幂等注入；全 CSS 变量，零新色值） ---------- */

  function ensureStyle() {
    if (document.getElementById('vst-style')) return;
    var s = document.createElement('style');
    s.id = 'vst-style';
    s.textContent =
      '#tab-visit .vst-muted{color:var(--text-secondary);font-size:13px;font-weight:normal;}' +
      '#tab-visit .vst-yaxis{display:flex;flex-direction:column;justify-content:space-between;height:58px;' +
      'font-size:10px;color:var(--text-secondary);text-align:right;min-width:34px;line-height:1;}' +
      '#tab-visit .vst-trend-row{flex:1;display:flex;align-items:flex-end;}' +
      '#tab-visit .vst-numlink{color:var(--brand-red-deep);text-decoration:none;cursor:pointer;font-weight:600;}' +
      'html.dark #tab-visit .vst-numlink{color:var(--brand-red);}' +
      '#tab-visit .vst-numlink:hover{text-decoration:underline;}' +
      '#tab-visit .vst-distlink{color:var(--brand-red-deep);cursor:pointer;font-weight:600;}' +
      'html.dark #tab-visit .vst-distlink{color:var(--brand-red);}' +
      '#tab-visit .vst-table{width:100%;font-size:13px;border-collapse:collapse;}' +
      '#tab-visit .vst-table th{text-align:left;padding:7px 10px;background:var(--surface-alt);' +
      'color:var(--text-secondary);border-bottom:2px solid var(--border);font-weight:600;white-space:nowrap;}' +
      '#tab-visit .vst-table th.num,#tab-visit .vst-table td.num{text-align:right;white-space:nowrap;}' +
      '#tab-visit .vst-table td{padding:7px 10px;border-bottom:1px solid var(--border);vertical-align:top;}' +
      '#tab-visit .vst-table tbody tr:last-child td{border-bottom:none;}' +
      '#tab-visit .vst-table tbody tr:hover td{background:var(--surface-alt);}' +
      '#tab-visit .vst-pginfo{color:var(--text-secondary);font-size:13px;}' +
      '#tab-visit #v-msg.fb-msg{font-size:13px;}' +
      /* 20261209 统一：分页每页/跳页输入直接吃 admin.html 全局 .pg-size input/.pg-jump input
         （vst-num-input 三套宽度之一退役）；仅独立控件（自动刷新秒数）保留本地样式 */
      '#v-full-refresh-sec{width:64px;padding:4px 8px;font:inherit;font-size:13px;' +
      'text-align:center;color:var(--text);background:var(--bg);border:1px solid var(--border);' +
      'border-radius:var(--radius-sm);outline:none;}' +
      '#v-full-refresh-sec:focus{border-color:var(--brand-red);}' +
      /* TOP5 四卡一排四列（≤1100px 两列、≤720px 单列，对齐页面 720px 断点体系） */
      '#tab-visit #v-tops{grid-template-columns:repeat(4,1fr);}' +
      '@media (max-width:1100px){#tab-visit #v-tops{grid-template-columns:repeat(2,1fr);}}' +
      '@media (max-width:720px){#tab-visit #v-tops{grid-template-columns:1fr;}}' +
      '.modal-box .vst-meta{color:var(--text-secondary);font-size:13px;margin-top:6px;word-break:break-all;overflow-wrap:anywhere;}' +
      '.modal-box .vst-meta b{color:var(--text);}' +
      /* 20261209 修正：vst-wide 与 modal-box 同元素，后代选择器 .modal-box .vst-wide 永不命中，
         弹窗实际回落到基础宽度（项目负责人 截图 420px 实况）→ 改复合选择器；项目负责人 指令所有弹窗至少翻倍。
         max-width 沿用 .modal-box 基础 92vw，不重复声明 */
      '.modal-box.vst-wide{width:1000px;}';
    document.head.appendChild(s);
  }

  /* ---------- 标准分页条（fb-pager 既有体系：pg-btn/.on/pg-size + 跳页） ---------- */

  function vstPagerHtml(total, page, pageSize, prefix) {
    var pages = Math.max(1, Math.ceil(total / pageSize));
    if (page > pages) page = pages;
    var from = total === 0 ? 0 : (page - 1) * pageSize + 1;
    var to = Math.min(total, page * pageSize);
    var btn = function (label, p, dis, cur) {
      return '<button type="button" class="pg-btn' + (cur ? ' on' : '') + '" data-' + prefix + '="' + p + '"' +
        (dis ? ' disabled' : '') + '>' + label + '</button>';
    };
    var nums = '';
    var dots = false; /* 连续跳页只输出一个省略号 */
    for (var p = 1; p <= pages; p++) {
      if (pages > 9 && p > 2 && p < pages - 1 && Math.abs(p - page) > 1) {
        if (!dots) { nums += '<span class="pg-gap">…</span>'; dots = true; }
        continue;
      }
      dots = false;
      nums += btn(String(p), p, false, p === page);
    }
    return '<span class="vst-pginfo">当前显示第 ' + from + ' - ' + to + ' 条 · 共 ' + total + ' 条 · 第 ' + page + ' / ' + pages + ' 页</span>' +
      '<span class="pg-btns">' +
      btn('« 首页', 1, page === 1, false) +
      btn('‹ 上一页', page - 1, page === 1, false) +
      nums +
      btn('下一页 ›', page + 1, page >= pages, false) +
      btn('末页 »', pages, page >= pages, false) +
      '</span>' +
      '<span class="pg-size">每页 <input type="number" data-vsize="' + prefix + '" min="1" max="100" value="' + pageSize + '"> 条</span>' +
      (pages > 1 ? '<span class="pg-size">跳至 <input type="number" style="width:56px;" data-vjump="' + prefix + '" data-maxpages="' + pages + '" min="1" max="' + pages + '" value="' + page + '"> / ' + pages + ' 页</span>' : '');
  }

  /* ---------- 面板骨架（构建一次；数据渲染只替换内层节点） ---------- */

  function ensureSkeleton() {
    var box = $('tab-visit');
    if (!box) return;
    if ($('v-recent')) return; /* 骨架已存在，直接复用（幂等） */
    box.innerHTML =
      /* 9 卡：今日/本周/累计 × IP/UV/PV（数字可点开明细弹窗） */
      '<div class="stats-cards" style="margin-bottom:12px;">' +
        '<div class="stat-card"><div class="num"><a href="javascript:void(0)" class="vst-numlink" data-vd="ip" data-vs="today" data-vt="今日独立 IP 明细" title="点击查看明细列表" id="v-today-ip">-</a></div><div class="label">今日 IP 数</div></div>' +
        '<div class="stat-card"><div class="num"><a href="javascript:void(0)" class="vst-numlink" data-vd="uv" data-vs="today" data-vt="今日 UV 明细" title="点击查看明细列表" id="v-today-uv">-</a></div><div class="label">今日 UV</div></div>' +
        '<div class="stat-card"><div class="num"><a href="javascript:void(0)" class="vst-numlink" data-vd="visits" data-vs="today" data-vt="今日 PV 明细" title="点击查看明细列表" id="v-today-pv">-</a></div><div class="label">今日 PV</div></div>' +
      '</div>' +
      '<div class="stats-cards" style="margin-bottom:12px;">' +
        '<div class="stat-card"><div class="num"><a href="javascript:void(0)" class="vst-numlink" data-vd="ip" data-vs="week" data-vt="本周独立 IP 明细" title="点击查看明细列表" id="v-week-ip">-</a></div><div class="label">本周 IP 数</div></div>' +
        '<div class="stat-card"><div class="num"><a href="javascript:void(0)" class="vst-numlink" data-vd="uv" data-vs="week" data-vt="本周 UV 明细" title="点击查看明细列表" id="v-week-uv">-</a></div><div class="label">本周 UV</div></div>' +
        '<div class="stat-card"><div class="num"><a href="javascript:void(0)" class="vst-numlink" data-vd="visits" data-vs="week" data-vt="本周 PV 明细" title="点击查看明细列表" id="v-week-pv">-</a></div><div class="label">本周 PV</div></div>' +
      '</div>' +
      '<div class="stats-cards" style="margin-bottom:20px;">' +
        '<div class="stat-card"><div class="num"><a href="javascript:void(0)" class="vst-numlink" data-vd="ip" data-vs="total" data-vt="累计独立 IP 明细" title="点击查看明细列表" id="v-total-ip">-</a></div><div class="label">累计 IP 数</div></div>' +
        '<div class="stat-card"><div class="num"><a href="javascript:void(0)" class="vst-numlink" data-vd="uv" data-vs="total" data-vt="累计 UV 明细" title="点击查看明细列表" id="v-total-uv">-</a></div><div class="label">累计 UV(按日去重)</div></div>' +
        '<div class="stat-card"><div class="num"><a href="javascript:void(0)" class="vst-numlink" data-vd="visits" data-vs="total" data-vt="累计 PV 明细" title="点击查看明细列表" id="v-total-pv">-</a></div><div class="label">累计 PV</div></div>' +
      '</div>' +
      /* 30 天趋势（自绘三柱条形，Y 轴刻度） */
      '<div id="v-trend" class="dist-card" style="margin-top:14px;"></div>' +
      /* TOP5 卡 ×4 */
      '<div class="stats-grid" id="v-tops" style="margin-top:14px;"></div>' +
      /* 已产生设备的访客记录（宽卡 + 完整分页 + 自动刷新） */
      '<div class="stats-toolbar" style="margin-top:14px;">' +
        '<h2><span>已产生设备的访客记录</span> <span class="vst-muted">（该次访问已归因出设备的访客流水，来自最近 1000 条）</span></h2>' +
        '<div style="display:flex;gap:10px;align-items:center;flex-wrap:wrap;">' +
          '<label class="vst-muted" style="display:inline-flex;gap:6px;align-items:center;cursor:pointer;">自动刷新' +
            '<input type="number" id="v-full-refresh-sec" min="0" max="86400" step="1" title="访客统计页数据自动异步刷新间隔秒数，0 表示关闭"> 秒（0=关闭）' +
          '</label>' +
          '<button type="button" class="adm-btn" id="v-prod-refresh">刷新</button>' +
        '</div>' +
      '</div>' +
      '<div id="v-produced" class="dist-card" style="margin-top:12px;padding:12px 16px;"></div>' +
      '<div id="v-prod-pager" class="fb-pager" style="margin-bottom:14px;"></div>' +
      /* 最近访客（完整分页列表 + 刷新 + 清空） */
      '<div class="stats-toolbar">' +
        '<h2><span class="vst-distlink" data-vfull="1" title="点击查看全部访客记录（标准分页）">最近访客 ›</span> <span class="vst-muted">（完整 IP 记录 / UV 为按日轮换单向哈希，保留最新 1000 条）</span></h2>' +
        '<div>' +
          '<button type="button" class="adm-btn" id="v-refresh">刷新</button>' +
          '<button type="button" class="adm-btn danger" id="v-purge">清空访客统计</button>' +
        '</div>' +
      '</div>' +
      '<div id="v-recent"></div>' +
      '<div id="v-pager" class="fb-pager"></div>' +
      '<div id="v-msg" class="fb-msg"></div>';

    bindSkeleton(box);
    bindDelegates(box);
    applyAutoRefresh();
  }

  function vstMsg(text, isErr) {
    var el = $('v-msg');
    if (!el) return;
    el.textContent = text || '';
    el.style.color = isErr ? 'var(--danger)' : 'var(--success)';
  }

  /* ---------- 渲染：summary（9 卡 + 趋势 + TOP5） ---------- */

  function renderVisitSummary(s) {
    $('v-today-pv').textContent = s.todayPv;
    $('v-today-uv').textContent = s.todayUv;
    $('v-today-ip').textContent = s.todayIps;
    $('v-week-pv').textContent = s.weekPv;
    $('v-week-uv').textContent = s.weekUv;
    $('v-week-ip').textContent = s.weekIps;
    $('v-total-pv').textContent = s.totalPv;
    $('v-total-uv').textContent = s.totalUv;
    $('v-total-ip').textContent = s.totalIps;
    /* 近 30 天趋势:PV/UV/IP 三柱并排,共用同一比例尺(高度与实际数字成正比),左侧带 Y 轴数字刻度 */
    var maxP = 0;
    (s.trend || []).forEach(function (t) { maxP = Math.max(maxP, t.pv, t.uv, t.ips || 0); });
    if (!maxP) maxP = 1;
    var yTop = maxP, yMid = Math.round(maxP / 2);
    $('v-trend').innerHTML =
      '<div style="display:flex;align-items:flex-end;gap:8px;">' +
      '<div class="vst-yaxis"><span>' + yTop + '</span><span>' + yMid + '</span><span>0</span></div>' +
      '<div class="vst-trend-row">' + (s.trend || []).map(function (t) {
        var ip = t.ips || 0;
        var hp = Math.max(t.pv > 0 ? 2 : 0, Math.round(t.pv / maxP * 58));
        var hu = Math.max(t.uv > 0 ? 2 : 0, Math.round(t.uv / maxP * 58));
        var hi = Math.max(ip > 0 ? 2 : 0, Math.round(ip / maxP * 58));
        return '<div class="trend-col" title="' + esc(t.date) + ' : PV ' + t.pv + ' / UV ' + t.uv + ' / IP ' + ip + '">' +
          '<span style="display:flex;align-items:flex-end;justify-content:center;gap:2px;height:58px;width:100%;">' +
          '<span style="flex:1 1 0;max-width:8px;height:' + hp + 'px;background:var(--brand-red);border-radius:2px 2px 0 0;' + (hp ? '' : 'height:0;') + '" title="PV ' + t.pv + '"></span>' +
          '<span style="flex:1 1 0;max-width:8px;height:' + hu + 'px;background:var(--brand-red);opacity:.55;border-radius:2px 2px 0 0;' + (hu ? '' : 'height:0;') + '" title="UV ' + t.uv + '"></span>' +
          '<span style="flex:1 1 0;max-width:4px;height:' + hi + 'px;background:var(--success);border-radius:2px 2px 0 0;' + (hi ? '' : 'height:0;') + '" title="独立 IP ' + ip + '"></span>' +
          '</span>' +
          '<div class="t-date">' + esc(String(t.date || '').slice(5)) + '</div></div>';
      }).join('') + '</div></div>';

    var topTable = function (title, entries, filterKey, topType, topTitle) {
      entries = (entries || []).slice(0, 5);
      var head = topType
        ? '<span class="vst-distlink" data-vtop="' + esc(topType) + '" data-vt="' + esc(topTitle) + '" title="点击查看完整排序明细">' + esc(title) + ' ›</span>'
        : esc(title);
      return '<div class="dist-card"><h3>' + head + '</h3>' + (entries.length
        ? '<table class="vst-table"><tbody>' + entries.map(function (e) {
            var t = filterKey === 'p' ? ('页面 [' + e.name + '] 访客明细') : (filterKey === 'r' ? ('来源 [' + e.name + '] 访客明细') : (filterKey === 'ua' ? ('浏览器 [' + e.name + '] 访客明细') : ('IP [' + e.name + '] 访客明细')));
            var nameCell = esc(e.name) + (e.region ? ' <span class="vst-muted">(' + esc(e.region) + ')</span>' : '');
            return '<tr><td style="word-break:break-all;">' + nameCell + '</td><td class="num"><a href="javascript:void(0)" class="vst-numlink" data-vfilter="' + esc(filterKey) +
              '" data-vvalue="' + esc(e.name) + '" data-vt="' + esc(t) + '" title="点击查看访客明细">' + esc(e.c) + '</a></td></tr>';
          }).join('') + '</tbody></table>'
        : '<span class="vst-muted">暂无数据</span>') + '</div>';
    };
    var toEntries = function (bucket) {
      return Object.keys(bucket || {}).map(function (k) { return { name: k, c: bucket[k], region: '' }; });
    };
    $('v-tops').innerHTML = topTable('热门页面 TOP5', toEntries(s.topPages), 'p', 'pages', '全部页面明细（按访问次数排序）') +
      topTable('来源 TOP5', toEntries(s.topRefs), 'r', 'refs', '全部来源明细（按访问次数排序）') +
      topTable('浏览器 TOP5', toEntries(s.topUas), 'ua', 'uas', '浏览器家族明细（按访问次数排序，来自最近访客流水）') +
      topTable('访客 IP 分布 TOP5', (s.topIps || []).map(function (r) {
        return { name: r.ip || '', c: r.c || 0, region: '' };
      }), 'ip', 'ip', '全部独立 IP 明细（按访问次数排序）');
  }

  /* ---------- 行内动态片段 ---------- */

  function vFromHtml(r, idx) {
    var host = r.r || '直接访问';
    return '来自 <a href="javascript:void(0)" class="vst-numlink" data-vrow="' + idx +
      '" title="点击查看该条记录详情(含完整来源链接)"> ' + esc(host) + '</a>';
  }

  function vDevicesHtml(r) {
    var ds = (r && Array.isArray(r.devices)) ? r.devices : [];
    if (!ds.length) return '';
    return ' <span style="color:var(--success);">→ 已产生设备 ' + ds.map(function (id) {
      return '<span class="vst-muted" title="已归因设备匿名 ID">' + esc(String(id).slice(0, 12)) + '…</span>';
    }).join('、') + '</span>';
  }

  function visitRowHtml(r, i, idxAttr) {
    var t = new Date(r.t || 0).toLocaleString();
    var from = idxAttr === 'vprow'
      ? '来自 <a href="javascript:void(0)" class="vst-numlink" data-vprow="' + i + '" title="点击查看该条记录详情(含完整来源链接)">' + esc(r.r || '直接访问') + '</a>'
      : vFromHtml(r, i);
    return '<div class="meta">🕘 ' + esc(t) + ' · ' + esc(r.p || '') + ' · ' + from +
      ' · IP ' + esc(r.f || r.ip || '') + (r.region ? ' <span class="vst-muted">(' + esc(r.region) + ')</span>' : '') +
      ' · ' + esc(r.ua || '') + ' · UV ' + esc(r.uv || '') + vDevicesHtml(r) + '</div>';
  }

  /* ---------- 渲染：最近访客 / 已产生设备 ---------- */

  function renderVisitRecent(rows, total) {
    var box = $('v-recent');
    vRows = rows || [];
    if (!rows.length) { box.innerHTML = '<p class="vst-muted" style="padding:10px 2px;">暂无访客记录</p>'; $('v-pager').innerHTML = ''; return; }
    box.innerHTML = '<div class="fb-item">' + rows.map(function (r, i) { return visitRowHtml(r, i, 'vrow'); }).join('') + '</div>';
    $('v-pager').innerHTML = vstPagerHtml(total, vstPage, vstPageSize, 'vpage');
  }

  function renderVisitProduced(rows, total) {
    var box = $('v-produced');
    vProdRows = rows || [];
    if (!rows.length) { box.innerHTML = '<p class="vst-muted">暂无已产生设备的访客记录</p>'; $('v-prod-pager').innerHTML = ''; return; }
    box.innerHTML = rows.map(function (r, i) { return visitRowHtml(r, i, 'vprow'); }).join('');
    $('v-prod-pager').innerHTML = vstPagerHtml(total, vProdPage, vProdPageSize, 'vprodpage');
  }

  /* ---------- 数据加载 ---------- */

  function loadVisitSummary() {
    vstPost({ action: 'summary' }).then(function (j) {
      if (j.ok) renderVisitSummary(j.summary || {});
      else vstMsg(j.message || '加载失败', true);
    }).catch(function () { vstMsg('加载失败，请重试', true); });
  }

  function loadVisitRecent() {
    vstPost({ action: 'recent', page: vstPage, pageSize: vstPageSize }).then(function (j) {
      if (j.ok) renderVisitRecent(j.rows || [], j.total || 0);
    }).catch(function () {});
  }

  function loadVisitProduced() {
    vstPost({ action: 'produced', page: vProdPage, pageSize: vProdPageSize }).then(function (j) {
      if (j.ok) renderVisitProduced(j.rows || [], j.total || 0);
      else $('v-produced').innerHTML = '<p style="color:var(--danger);">' + esc(j.message || '加载失败') + '</p>';
    }).catch(function () {});
  }

  function loadVisit() {
    loadVisitSummary();
    loadVisitRecent();
    loadVisitProduced();
  }

  /* ---------- 明细弹窗（modal-mask/modal-box 既有类同构） ---------- */

  function vDetailEnsure() {
    if (document.getElementById('visitModal')) return;
    var m = document.createElement('div');
    m.id = 'visitModal';
    m.className = 'modal-mask';
    m.innerHTML =
      '<div class="modal-box vst-wide">' +
      '<span class="modal-x" id="visit-close" title="关闭">×</span>' +
      '<h3 id="visit-title"></h3>' +
      '<div id="visit-wrap" style="margin-top:10px;"></div>' +
      '<div id="visit-pager" class="fb-pager"></div>' +
      '</div>';
    document.body.appendChild(m);
    m.addEventListener('click', function (e) {
      if (e.target === m || e.target.id === 'visit-close') m.style.display = 'none';
    });
    /* 弹窗内动态内容委托：分页 / 来自xxx 单条详情 / 返回列表 */
    m.addEventListener('click', function (e) {
      var b = e.target.closest('button[data-vdpage]');
      if (b && !b.disabled) {
        var p = parseInt(b.getAttribute('data-vdpage'), 10);
        if (p >= 1 && p !== vDetail.page) { vDetail.page = p; vDetailLoad(); }
        return;
      }
      var back = e.target.closest('button[data-vdback]');
      if (back) { vDetailLoad(); return; }
      var a = e.target.closest('a[data-vrow]');
      if (a) {
        var idx = parseInt(a.getAttribute('data-vrow'), 10);
        var row = vRows && vRows[idx];
        if (row) vRecordShow(row);
      }
    });
    m.addEventListener('change', function (e) {
      if (e.target.getAttribute('data-vjump') === 'vdpage') {
        var vjp = parseInt(e.target.value, 10);
        if (isFinite(vjp)) {
          var vmx = parseInt(e.target.getAttribute('data-maxpages'), 10) || 1;
          vDetail.page = Math.min(Math.max(1, vjp), vmx);
          vDetailLoad();
        }
        return;
      }
      if (e.target.getAttribute('data-vsize') !== 'vdpage') return;
      var n = parseInt(e.target.value, 10);
      if (!isFinite(n)) n = 10;
      if (n < 1) n = 1;
      if (n > 100) n = 100;
      vDetail.pageSize = n; vDetail.page = 1;
      try { localStorage.setItem('vdetail_page_size', String(n)); } catch (err) {}
      vDetailLoad();
    });
  }

  function vDetailLoad() {
    vDetailEnsure();
    $('visitModal').style.display = 'flex';
    $('visit-title').textContent = vDetail.title;
    $('visit-wrap').innerHTML = '<p class="vst-muted">加载中…</p>';
    var req = { action: 'detail', type: vDetail.type, scope: vDetail.scope, page: vDetail.page, pageSize: vDetail.pageSize };
    if (vDetail.filter) req.filter = vDetail.filter;
    vstPost(req).then(function (j) {
      if (!j.ok) { $('visit-wrap').innerHTML = '<p style="color:var(--danger);">' + esc(j.message || '加载失败') + '</p>'; return; }
      var rows = j.rows || [], total = j.total || 0, kind = j.kind || vDetail.type;
      var from0 = (vDetail.page - 1) * vDetail.pageSize; /* 当前页起始序号（明细表 # 列） */
      var body;
      if (kind === 'pages' || kind === 'refs' || kind === 'uas') {
        var nameLabel = kind === 'pages' ? '页面' : (kind === 'refs' ? '来源' : '浏览器家族');
        body = '<table class="vst-table"><thead><tr><th class="num">#</th><th>' + nameLabel + '</th><th class="num">访问次数</th></tr></thead><tbody>' +
          (rows.length ? rows.map(function (r, i) {
            return '<tr><td class="num">' + (from0 + i + 1) + '</td><td style="word-break:break-all;">' + esc(r.name || '') +
              '</td><td class="num">' + esc(r.c) + '</td></tr>';
          }).join('') : '<tr><td colspan="3" class="vst-muted">暂无数据</td></tr>') + '</tbody></table>';
      } else if (kind === 'visits') {
        vRows = rows; /* 记录当前页行，供行内「来自xxx」链接打开单条记录详情 */
        body = rows.length ? '<div class="fb-item">' + rows.map(function (r, i) { return visitRowHtml(r, i, 'vrow'); }).join('') + '</div>'
          : '<p class="vst-muted">暂无明细记录(访客流水分片保留最近 1000 条)</p>';
      } else if (kind === 'uv') {
        body = '<table class="vst-table"><thead><tr><th class="num">#</th><th>UV(按日轮换哈希)</th><th class="num">次数</th><th>最后活跃日</th></tr></thead><tbody>' +
          (rows.length ? rows.map(function (r, i) {
            return '<tr><td class="num">' + (from0 + i + 1) + '</td><td>' + esc(r.uv || '') + '</td><td class="num">' + esc(r.c) + '</td><td>' + esc(r.last || '') + '</td></tr>';
          }).join('') : '<tr><td colspan="4" class="vst-muted">暂无数据</td></tr>') + '</tbody></table>';
      } else {
        body = '<table class="vst-table"><thead><tr><th class="num">#</th><th>完整 IP(IPv4/IPv6)</th><th>归属地</th><th class="num">次数</th><th>最后访问</th></tr></thead><tbody>' +
          (rows.length ? rows.map(function (r, i) {
            var lt = r.last ? new Date(r.last).toLocaleString() : '-';
            return '<tr><td class="num">' + (from0 + i + 1) + '</td><td style="word-break:break-all;">' + esc(r.ip || '') +
              (r.region ? ' <span class="vst-muted">(' + esc(r.region) + ')</span>' : '') +
              '</td><td>' + esc(r.region || '-') + '</td><td class="num">' + esc(r.c) + '</td><td>' + esc(lt) + '</td></tr>';
          }).join('') : '<tr><td colspan="5" class="vst-muted">暂无数据</td></tr>') + '</tbody></table>';
      }
      $('visit-wrap').innerHTML = body;
      $('visit-pager').innerHTML = vstPagerHtml(total, vDetail.page, vDetail.pageSize, 'vdpage');
    }).catch(function () {
      $('visit-wrap').innerHTML = '<p style="color:var(--danger);">加载失败，请重试</p>';
    });
  }

  /* 单条访客记录详情（弹窗内切换展示，含完整来源链接） */
  function vRecordShow(r) {
    vDetailEnsure();
    $('visitModal').style.display = 'flex';
    $('visit-title').textContent = '访客记录详情';
    var t = r.t ? new Date(r.t).toLocaleString() : '-';
    var full = r.rf || '';
    /* 搜索引擎等来源站点按浏览器 Referrer-Policy(strict-origin-when-cross-origin)
       只回传主域——rf 为裸主域且属搜索域名时,提示这是生态级隐私限制而非记录缺失 */
    var refHost = '';
    try { refHost = full ? new URL(full).hostname.toLowerCase() : ''; } catch (e) {}
    var bareSearch = /^https?:\/\/[^\/]+\/?$/.test(full) &&
      /(^|\.)((bing|duckduckgo|sogou|sm|yandex|yahoo)\.com|google\.[a-z.]+|baidu\.com|so\.com)$/i.test(refHost || ' ');
    var searchNote = bareSearch
      ? '<div class="vst-meta"><b>ℹ️ 说明：</b><span class="vst-muted">该搜索引擎按浏览器隐私策略（Referrer-Policy: strict-origin-when-cross-origin）只回传主域，/search?q=… 等完整搜索词在浏览器端即被剥离，不会发送给任何目标网站——此为现代浏览器默认行为，并非记录缺失。</span></div>'
      : '';
    var refLine;
    if (full) {
      refLine = '<div class="vst-meta"><b>完整来源链接：</b><a href="' + esc(full) +
        '" target="_blank" rel="noreferrer noopener" style="word-break:break-all;color:var(--brand-red-deep);">' + esc(full) + '</a></div>';
    } else {
      refLine = '<div class="vst-meta"><b>完整来源链接：</b><span class="vst-muted">' +
        (r.r && r.r !== '直接访问'
          ? '未记录（旧数据仅存来源域名 ' + esc(r.r) + '，升级后新访问记录将保存完整链接）'
          : '无（直接访问）') + '</span></div>';
    }
    $('visit-wrap').innerHTML =
      '<div class="fb-item">' +
      '<div class="vst-meta"><b>访问时间：</b>' + esc(t) + '</div>' +
      '<div class="vst-meta"><b>访问页面：</b>' + esc(r.p || '') + '</div>' +
      '<div class="vst-meta"><b>来源域名：</b>' + esc(r.r || '直接访问') + '</div>' +
      refLine +
      searchNote +
      '<div class="vst-meta"><b>IP（掩码）：</b>' + esc(r.ip || '-') + '</div>' +
      '<div class="vst-meta"><b>IP（完整）：</b>' + esc(r.f || r.ip || '-') +
      (r.region ? ' <span class="vst-muted">(' + esc(r.region) + ')</span>' : '') + '</div>' +
      '<div class="vst-meta"><b>浏览器：</b>' + esc(r.ua || '-') + '</div>' +
      '<div class="vst-meta"><b>UV（按日轮换哈希）：</b>' + esc(r.uv || '-') + '</div>' +
      '<div style="margin-top:10px;"><button type="button" class="adm-btn" data-vdback>« 返回列表</button></div>' +
      '</div>';
    $('visit-pager').innerHTML = '';
  }

  /* ---------- 骨架固定元素绑定（构建一次） ---------- */

  function bindSkeleton(box) {
    $('v-refresh').addEventListener('click', function () { loadVisit(); });
    $('v-prod-refresh').addEventListener('click', function () { loadVisitProduced(); });
    $('v-purge').addEventListener('click', function () {
      if (!window.confirm('确定清空全部官网访客统计数据？此操作不可恢复。')) return;
      vstPost({ action: 'purge' })
        .then(function (j) { if (j.ok) { vstMsg('已清空'); vstPage = 1; loadVisit(); } else vstMsg(j.message || '失败', true); });
    });
    $('v-full-refresh-sec').addEventListener('change', applyAutoRefresh);
    (function () {
      var saved = parseInt((function () { try { return localStorage.getItem('v_full_refresh_sec') || ''; } catch (e) { return ''; } })(), 10);
      if (!isFinite(saved) || saved < 0 || saved > 86400) saved = 6;
      $('v-full-refresh-sec').value = saved;
    })();
  }

  /* ---------- 容器级事件委托（动态内容：卡片/TOP/分页/行内链接） ---------- */

  function bindDelegates(box) {
    box.addEventListener('click', function (e) {
      var el;
      /* 卡片数字 → 明细弹窗 */
      el = e.target.closest('a[data-vd]');
      if (el) {
        vDetail.type = el.getAttribute('data-vd') || 'visits';
        vDetail.scope = el.getAttribute('data-vs') || 'today';
        vDetail.title = el.getAttribute('data-vt') || '明细';
        vDetail.filter = null;
        vDetail.page = 1;
        vDetailLoad();
        return;
      }
      /* 「最近访客 ›」标题 → 全部访客记录 */
      el = e.target.closest('[data-vfull]');
      if (el) {
        vDetail.type = 'visits';
        vDetail.scope = 'total';
        vDetail.title = '全部访客记录';
        vDetail.filter = null;
        vDetail.page = 1;
        vDetailLoad();
        return;
      }
      /* TOP 卡标题 → 全量排序明细 */
      el = e.target.closest('[data-vtop]');
      if (el) {
        vDetail.type = el.getAttribute('data-vtop') || 'pages';
        vDetail.scope = 'total';
        vDetail.title = el.getAttribute('data-vt') || '排序明细';
        vDetail.filter = null;
        vDetail.page = 1;
        vDetailLoad();
        return;
      }
      /* TOP 行内数字 → 带过滤的访客明细 */
      el = e.target.closest('a[data-vfilter]');
      if (el) {
        var key = el.getAttribute('data-vfilter');
        vDetail.type = 'visits';
        vDetail.scope = 'total';
        vDetail.title = el.getAttribute('data-vt') || '访客明细';
        var f = {};
        f[key] = el.getAttribute('data-vvalue') || '';
        vDetail.filter = f;
        vDetail.page = 1;
        vDetailLoad();
        return;
      }
      /* 最近访客行内「来自xxx」→ 单条详情 */
      el = e.target.closest('a[data-vrow]');
      if (el) {
        var idx = parseInt(el.getAttribute('data-vrow'), 10);
        var row = vRows && vRows[idx];
        if (row) { vDetailEnsure(); $('visitModal').style.display = 'flex'; vRecordShow(row); }
        return;
      }
      /* 已产生设备行内「来自xxx」→ 单条详情 */
      el = e.target.closest('a[data-vprow]');
      if (el) {
        var idx2 = parseInt(el.getAttribute('data-vprow'), 10);
        var row2 = vProdRows && vProdRows[idx2];
        if (row2) { vDetailEnsure(); $('visitModal').style.display = 'flex'; vRecordShow(row2); }
        return;
      }
      /* 最近访客分页 */
      el = e.target.closest('button[data-vpage]');
      if (el && !el.disabled) {
        vstPage = parseInt(el.getAttribute('data-vpage'), 10) || 1;
        loadVisitRecent();
        return;
      }
      /* 已产生设备分页 */
      el = e.target.closest('button[data-vprodpage]');
      if (el && !el.disabled) {
        vProdPage = parseInt(el.getAttribute('data-vprodpage'), 10) || 1;
        loadVisitProduced();
      }
    });

    box.addEventListener('change', function (e) {
      var t = e.target;
      /* 跳页输入（最近访客 / 已产生设备） */
      if (t.getAttribute('data-vjump') === 'vpage') {
        var rjp = parseInt(t.value, 10);
        if (isFinite(rjp)) {
          var rmx = parseInt(t.getAttribute('data-maxpages'), 10) || 1;
          vstPage = Math.min(Math.max(1, rjp), rmx);
          loadVisitRecent();
        }
        return;
      }
      if (t.getAttribute('data-vjump') === 'vprodpage') {
        var pjp = parseInt(t.value, 10);
        if (isFinite(pjp)) {
          var pmx = parseInt(t.getAttribute('data-maxpages'), 10) || 1;
          vProdPage = Math.min(Math.max(1, pjp), pmx);
          loadVisitProduced();
        }
        return;
      }
      /* 每页条数输入（最近访客） */
      if (t.getAttribute('data-vsize') === 'vpage') {
        var n = parseInt(t.value, 10);
        if (!isFinite(n)) n = 20;
        if (n < 1) n = 1;
        if (n > 100) n = 100;
        vstPageSize = n; vstPage = 1;
        try { localStorage.setItem('v_page_size', String(n)); } catch (err) {}
        loadVisitRecent();
        return;
      }
      /* 每页条数输入（已产生设备） */
      if (t.getAttribute('data-vsize') === 'vprodpage') {
        var n2 = parseInt(t.value, 10);
        if (!isFinite(n2)) n2 = 10;
        if (n2 < 1) n2 = 1;
        if (n2 > 100) n2 = 100;
        vProdPageSize = n2; vProdPage = 1;
        try { localStorage.setItem('vprod_page_size', String(n2)); } catch (err) {}
        loadVisitProduced();
      }
    });
  }

  /* ---------- 自动异步刷新（默认 6 秒，localStorage 记忆；后台/非本页/弹窗打开时跳过） ---------- */

  function applyAutoRefresh() {
    var inp = $('v-full-refresh-sec');
    if (!inp) return;
    var n = parseInt(inp.value, 10);
    if (!isFinite(n) || n < 0) n = 6;
    if (n > 86400) n = 86400;
    try { localStorage.setItem('v_full_refresh_sec', String(n)); } catch (err) {}
    if (vFullTimer) { clearInterval(vFullTimer); vFullTimer = null; }
    if (n >= 1) {
      vFullTimer = setInterval(function () {
        if (document.hidden) return;
        var box = $('tab-visit');
        if (!box || !box.classList.contains('on')) return;
        var vm = document.getElementById('visitModal');
        if (vm && vm.style.display === 'flex') return; /* 详情弹窗打开时不刷,保持用户浏览位置 */
        loadVisit();
      }, n * 1000);
    }
  }

  /* ---------- 对外入口（幂等：重复调用 = 刷新数据） ---------- */

  window.loadVisitTab = function () {
    var box = $('tab-visit');
    if (!box) return;
    ensureStyle();
    ensureSkeleton();
    loadVisit();
  };
})();
