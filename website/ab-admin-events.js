/* ab-admin-events.js — 官网后台「登录防护」标签页数据加载与呈现（20261209c）
 * 依赖：页面登录后有全局 state.user / state.token（admin.html 已暴露 window.state；
 *       缺失时兜底读 sessionStorage 的 fb_user/fb_token，防回归）
 * 数据源：POST api/feedback/ab_events.php
 *   { action:"abevents", user, token }                    → { ok, events:[...] }
 *   { action:"abevents_delete", user, token, indices }    → { ok, removed, total }
 *   { action:"abevents_clear",  user, token }             → { ok, removed, total }
 * 呈现：统计卡（24h 窗口）+ 选择列（表头全选本页/行复选）+ 工具行（删除选中/清空记录）
 *       + 可排序表格（表头点击切换升/降序；行分隔线/列分隔线/行悬停高亮；
 *         双皮肤走 style.css 既有变量，零新增色值）
 *       + 完整分页（首页/上一页/页码窗口/下一页/末页 + 每页条数自定义数字输入框，
 *         默认 20，min 1 / max 100；input 实时生效 + change 归一（非法→20、超上限→100）+ 焦点保持）
 * 选择语义：跨页保留勾选（键=返回数组的原始下标 __i，排序/翻页不影响）；
 *          重新拉取后下标基准变化，强制清空勾选集防误删。
 */
(function () {
  var TYPE_LABELS = {
    login: '登录尝试', 'budget-deny': '超预算封禁', 'risk-deny': '风控拒绝',
    'pow-fail': 'PoW 失败', 'slide-fail': '滑条失败', 'slide-block': '滑条封禁',
    'ticket-reject': '票据无效', 'bad-session': '坏会话', 'rate-limit': '限流'
  };
  var COLS = [
    { key: 'ts', label: '时间' },
    { key: 'type', label: '类型' },
    { key: 'ip', label: 'IP' }
  ];
  var DEFAULT_PAGE_SIZE = 20;
  var MAX_PAGE_SIZE = 100;

  function readPerPref(def) {
    try {
      var n = parseInt(localStorage.getItem('abev_page_size') || '', 10);
      if (isFinite(n) && n >= 1 && n <= MAX_PAGE_SIZE) return n;
    } catch (e) {}
    return def;
  }

  var st = { events: [], page: 1, pageSize: readPerPref(DEFAULT_PAGE_SIZE), sortKey: 'ts', sortDir: 'desc', sel: {} };

  function esc(s) {
    return String(s == null ? '' : s).replace(/[&<>"']/g, function (c) {
      return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c];
    });
  }

  function pad2(n) { return String(n).padStart(2, '0'); }

  function fmtTs(ts) {
    var d = new Date(ts || 0);
    return pad2(d.getMonth() + 1) + '-' + pad2(d.getDate()) + ' ' + pad2(d.getHours()) + ':' + pad2(d.getMinutes());
  }

  /* ---------- 纯逻辑（挂 __abevTest 供自动化断言） ---------- */

  function sortEvents(events, key, dir) {
    var k = key || st.sortKey;
    var d = (dir || st.sortDir) === 'asc' ? 1 : -1;
    return (events || []).slice().sort(function (a, b) {
      var va = a ? a[k] : undefined, vb = b ? b[k] : undefined;
      if (k === 'ts') { va = Number(va) || 0; vb = Number(vb) || 0; return (va - vb) * d; }
      va = String(va == null ? '' : va).toLowerCase();
      vb = String(vb == null ? '' : vb).toLowerCase();
      if (va < vb) return -d;
      if (va > vb) return d;
      return 0;
    });
  }

  /* 页码窗口：1 … cur-2..cur+2 … total（省略号只在跨度 ≥2 页时使用） */
  function pageItems(totalPages, cur) {
    if (!(totalPages >= 1)) totalPages = 1;
    if (!(cur >= 1)) cur = 1;
    if (cur > totalPages) cur = totalPages;
    var out = [];
    var winStart = Math.max(1, cur - 2);
    var winEnd = Math.min(totalPages, cur + 2);
    var p;
    if (winStart > 1) {
      out.push(1);
      if (winStart === 3) out.push(2);           /* 只缺 1 页时直接列出，不用省略号 */
      else if (winStart > 3) out.push('…');
    }
    for (p = winStart; p <= winEnd; p++) out.push(p);
    if (winEnd < totalPages) {
      if (winEnd === totalPages - 2) out.push(totalPages - 1); /* 同上：只缺 1 页直接列出 */
      else if (winEnd < totalPages - 2) out.push('…');
      out.push(totalPages);
    }
    return out;
  }

  function normalizePageSize(v) {
    var n = parseInt(v, 10);
    if (isNaN(n) || n < 1) return DEFAULT_PAGE_SIZE;
    if (n > MAX_PAGE_SIZE) return MAX_PAGE_SIZE;
    return n;
  }

  function selCount() { return Object.keys(st.sel).length; }

  /* ---------- 样式（幂等注入；全部引用 style.css 既有变量，双皮肤自动生效） ---------- */

  function ensureStyle() {
    if (document.getElementById('ab-ev-style')) return;
    var s = document.createElement('style');
    s.id = 'ab-ev-style';
    s.textContent =
      '.abev-error{color:var(--danger);}' +
      '.abev-empty{color:var(--text-secondary);margin-top:12px;}' +
      '.abev-tools{display:flex;gap:8px;align-items:center;flex-wrap:wrap;margin-top:14px;}' +
      '.abev-msg{color:var(--danger);font-size:13px;}' +
      '.abev-table-wrap{border:1px solid var(--border);border-radius:var(--radius-md);overflow:hidden;margin-top:12px;}' +
      '.abev-table{width:100%;font-size:13px;border-collapse:collapse;}' +
      '.abev-table thead th{text-align:left;padding:9px 12px;background:var(--surface-alt);color:var(--text-secondary);' +
      'border-bottom:2px solid var(--border);border-right:1px solid var(--border);font-weight:600;white-space:nowrap;' +
      'cursor:pointer;user-select:none;}' +
      '.abev-table thead th:last-child{border-right:none;}' +
      '.abev-table thead th:hover{color:var(--primary);}' +
      '.abev-table thead th.abev-sorted{color:var(--primary);}' +
      '.abev-table thead th .abev-arrow{font-size:10px;margin-left:4px;}' +
      '.abev-table tbody td{padding:8px 12px;border-bottom:1px solid var(--border);border-right:1px solid var(--border);}' +
      '.abev-table tbody td:last-child{border-right:none;}' +
      '.abev-table tbody tr:last-child td{border-bottom:none;}' +
      '.abev-table tbody tr:hover td{background:var(--surface-alt);}' +
      '.abev-table .abev-col-sel{text-align:center;width:44px;padding:8px 4px;}' +
      '.abev-table thead th.abev-col-sel{cursor:default;}' +
      '.abev-table thead th.abev-col-sel:hover{color:var(--text-secondary);}' +
      '.abev-table .abev-col-sel input{width:15px;height:15px;accent-color:var(--brand-red);cursor:pointer;vertical-align:middle;}' +
      '.abev-pager{display:flex;flex-wrap:wrap;align-items:center;gap:6px;margin-top:12px;font-size:13px;color:var(--text-secondary);}' +
      '.abev-btn{padding:4px 12px;font-size:13px;border:1px solid var(--border);border-radius:var(--radius-sm);' +
      'background:var(--surface);color:var(--text);cursor:pointer;line-height:1.5;}' +
      '.abev-btn:hover{border-color:var(--primary);color:var(--primary);}' +
      '.abev-btn[disabled]{opacity:.45;cursor:default;}' +
      '.abev-btn[disabled]:hover{border-color:var(--border);color:var(--text);background:var(--surface);}' +
      '.abev-btn[aria-current="true"]{color:var(--primary);border-color:var(--primary);font-weight:600;}' +
      '.abev-danger{color:var(--danger);border-color:var(--danger);background:transparent;}' +
      '.abev-danger:hover:not(:disabled){background:rgba(220,38,38,.08);color:var(--danger);border-color:var(--danger);}' +
      /* 对齐 admin.html .adm-btn.danger 既有 hover 惯例（同色值） */
      '.abev-danger:disabled{opacity:.35;cursor:not-allowed;}' +
      '.abev-ellipsis{padding:0 4px;}' +
      '.abev-per{display:inline-flex;align-items:center;gap:6px;margin-left:8px;}' +
      '.abev-per input{width:64px;padding:4px 6px;font-size:13px;border:1px solid var(--border);border-radius:var(--radius-sm);' +
      'background:var(--surface);color:var(--text);}' +
      '.abev-summary{margin-left:8px;}';
    document.head.appendChild(s);
  }

  /* ---------- 渲染 ---------- */

  function render(box) {
    ensureStyle();
    /* 附原始下标（排序/分页只重排视图，勾选键始终指向本次返回数组的原始下标） */
    var ev = st.events.map(function (e, i) { if (e && typeof e === 'object') e.__i = i; return e; });
    ev = sortEvents(ev);
    var total = ev.length;
    var totalPages = Math.max(1, Math.ceil(total / st.pageSize));
    if (st.page > totalPages) st.page = totalPages;
    if (st.page < 1) st.page = 1;
    var start = (st.page - 1) * st.pageSize;
    var rows = ev.slice(start, start + st.pageSize);
    var pageIdx = rows.map(function (e) { return e && e.__i; });

    var html = '';

    /* 统计卡（24h 窗口，与分页无关） */
    var dayStart = Date.now() - 86400000;
    var day = st.events.filter(function (e) { return (Number(e && e.ts) || 0) >= dayStart; });
    var logins = day.filter(function (e) { return e.type === 'login'; }).length;
    var byIp = {};
    day.forEach(function (e) { if (e.type !== 'login' && e.ip) byIp[e.ip] = (byIp[e.ip] || 0) + 1; });
    html += '<div class="stats-cards">' +
      '<div class="stat-card"><div class="num">' + logins + '</div><div class="label">24h 登录尝试</div></div>' +
      '<div class="stat-card"><div class="num">' + (day.length - logins) + '</div><div class="label">24h 异常事件</div></div>' +
      '<div class="stat-card"><div class="num">' + Object.keys(byIp).length + '</div><div class="label">涉及 IP</div></div>' +
      '</div>';

    /* 工具行（统计卡与表格之间）：删除选中 / 清空记录 + 操作反馈 */
    var n = selCount();
    html += '<div class="abev-tools">' +
      '<button type="button" class="abev-btn abev-danger" id="abev-del"' + (n ? '' : ' disabled') + '>删除选中（' + n + '）</button>' +
      '<button type="button" class="abev-btn abev-danger" id="abev-clear"' + (total ? '' : ' disabled') + '>清空记录</button>' +
      '<span id="abev-msg" class="abev-msg"></span>' +
      '</div>';

    if (!total) {
      html += '<div class="abev-empty">暂无记录</div>';
      box.innerHTML = html;
      return;
    }

    /* 表格（选择列 + 列分隔 + 行分隔 + 悬停高亮 + 表头点击排序） */
    html += '<div class="abev-table-wrap"><table class="abev-table"><thead><tr>';
    html += '<th class="abev-col-sel"><input type="checkbox" id="abev-selall" aria-label="全选本页" /></th>';
    COLS.forEach(function (c) {
      var sorted = st.sortKey === c.key;
      html += '<th data-abev-sort="' + c.key + '"' +
        (sorted ? ' class="abev-sorted" aria-sort="' + (st.sortDir === 'asc' ? 'ascending' : 'descending') + '"' : '') +
        '>' + esc(c.label) +
        (sorted ? '<span class="abev-arrow">' + (st.sortDir === 'asc' ? '▲' : '▼') + '</span>' : '') +
        '</th>';
    });
    html += '</tr></thead><tbody>';
    rows.forEach(function (e) {
      var checked = (e && e.__i != null && st.sel[e.__i]) ? ' checked' : '';
      html += '<tr><td class="abev-col-sel"><input type="checkbox" class="abev-sel" data-idx="' + (e ? e.__i : '') + '"' + checked + ' /></td>' +
        '<td>' + esc(fmtTs(e && e.ts)) + '</td>' +
        '<td>' + esc(TYPE_LABELS[e && e.type] || (e && e.type) || '') + '</td>' +
        '<td>' + esc(e && e.ip) + '</td></tr>';
    });
    html += '</tbody></table></div>';

    /* 完整分页（首页/上一页/页码窗口/下一页/末页 + 每页条数输入框 + 摘要同行） */
    html += '<div class="abev-pager">';
    html += '<button type="button" class="abev-btn" data-abev-page="1"' + (st.page <= 1 ? ' disabled' : '') + '>首页</button>';
    html += '<button type="button" class="abev-btn" data-abev-page="' + (st.page - 1) + '"' + (st.page <= 1 ? ' disabled' : '') + '>上一页</button>';
    pageItems(totalPages, st.page).forEach(function (it) {
      if (it === '…') { html += '<span class="abev-ellipsis">…</span>'; return; }
      html += '<button type="button" class="abev-btn" data-abev-page="' + it + '"' +
        (it === st.page ? ' aria-current="true"' : '') + '>' + it + '</button>';
    });
    html += '<button type="button" class="abev-btn" data-abev-page="' + (st.page + 1) + '"' + (st.page >= totalPages ? ' disabled' : '') + '>下一页</button>';
    html += '<button type="button" class="abev-btn" data-abev-page="' + totalPages + '"' + (st.page >= totalPages ? ' disabled' : '') + '>末页</button>';
    html += '<span class="abev-per">每页 <input type="number" id="abev-per" min="1" max="' + MAX_PAGE_SIZE + '" step="1" value="' + st.pageSize + '" /> 条</span>';
    html += '<span class="abev-summary">第 ' + (start + 1) + '–' + (start + rows.length) + ' 条 · 共 ' + total + ' 条</span>';
    html += '</div>';

    box.innerHTML = html;

    /* ---- 事件绑定 ---- */
    Array.prototype.forEach.call(box.querySelectorAll('th[data-abev-sort]'), function (th) {
      th.addEventListener('click', function () {
        var k = this.getAttribute('data-abev-sort');
        if (st.sortKey === k) st.sortDir = (st.sortDir === 'asc' ? 'desc' : 'asc');
        else { st.sortKey = k; st.sortDir = 'desc'; }
        render(box);
      });
    });
    Array.prototype.forEach.call(box.querySelectorAll('.abev-btn[data-abev-page]'), function (b) {
      b.addEventListener('click', function () {
        var p = parseInt(this.getAttribute('data-abev-page'), 10);
        if (!isNaN(p) && p >= 1) { st.page = p; render(box); }
      });
    });

    /* 选择列：全选本页 + 行勾选（跨页保留） */
    var selall = document.getElementById('abev-selall');
    if (selall) {
      updateSelUI(box);
      selall.addEventListener('change', function () {
        var on = this.checked;
        pageIdx.forEach(function (i) { if (i != null) { if (on) st.sel[i] = true; else delete st.sel[i]; } });
        Array.prototype.forEach.call(box.querySelectorAll('.abev-sel'), function (c) {
          c.checked = on && st.sel[c.getAttribute('data-idx')];
        });
        updateSelUI(box);
      });
    }
    Array.prototype.forEach.call(box.querySelectorAll('.abev-sel'), function (c) {
      c.addEventListener('change', function () {
        var i = parseInt(this.getAttribute('data-idx'), 10);
        if (isNaN(i)) return;
        if (this.checked) st.sel[i] = true; else delete st.sel[i];
        updateSelUI(box);
      });
    });

    /* 删除选中 / 清空记录 */
    var msg = function (t) { var m = document.getElementById('abev-msg'); if (m) m.textContent = t || ''; };
    var delBtn = document.getElementById('abev-del');
    var clrBtn = document.getElementById('abev-clear');
    function manage(url, body, busyText, confirmText) {
      if (!window.confirm(confirmText)) return;
      msg('');
      delBtn.disabled = true; clrBtn.disabled = true;
      var oldDel = delBtn.textContent;
      delBtn.textContent = busyText;
      var s = window.state || {};
      try {
        var ss = window.sessionStorage;
        if (!s.user && ss) s.user = ss.getItem('fb_user') || '';
        if (!s.token && ss) s.token = ss.getItem('fb_token') || '';
      } catch (e) {}
      body.user = s.user || ''; body.token = s.token || '';
      fetch('api/feedback/ab_events.php', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json', 'X-Requested-With': 'fetch' },
        body: JSON.stringify(body)
      })
        .then(function (r) { return r.json(); })
        .then(function (j) {
          if (!j || !j.ok) {
            delBtn.textContent = oldDel;
            delBtn.disabled = !selCount(); clrBtn.disabled = false;
            msg((j && j.message) || '操作失败');
            return;
          }
          st.sel = {};            /* 下标基准已变，强制清空勾选集防误删 */
          window.loadAbevents();  /* 重新拉取渲染 */
        })
        .catch(function () {
          delBtn.textContent = oldDel;
          delBtn.disabled = !selCount(); clrBtn.disabled = false;
          msg('网络失败，请重试');
        });
    }
    if (delBtn) {
      delBtn.addEventListener('click', function () {
        var n2 = selCount();
        if (!n2) return;
        manage('delete', { action: 'abevents_delete', indices: Object.keys(st.sel).map(Number) },
          '删除中…', '确认删除选中的 ' + n2 + ' 条事件记录？该操作不可恢复。');
      });
    }
    if (clrBtn) {
      clrBtn.addEventListener('click', function () {
        if (clrBtn.disabled) return;
        manage('clear', { action: 'abevents_clear' },
          '清空中…', '确认清空全部 ' + total + ' 条事件记录？该操作不可恢复。');
      });
    }

    /* 每页条数输入框 */
    var per = document.getElementById('abev-per');
    if (per) {
      var rerenderFocus = function () {
        render(box);
        var el = document.getElementById('abev-per');      /* 重建后恢复焦点与光标到末尾 */
        if (el) { try { el.focus(); var L = String(el.value).length; el.setSelectionRange(L, L); } catch (e) {} }
      };
      per.addEventListener('input', function () {
        var v = parseInt(this.value, 10);
        if (isNaN(v) || v < 1 || v > MAX_PAGE_SIZE) return; /* 中间态不生效（焦点天然保持） */
        if (v === st.pageSize) return;
        st.pageSize = v; st.page = 1;
        try { localStorage.setItem('abev_page_size', String(v)); } catch (e) {}
        rerenderFocus();
      });
      per.addEventListener('change', function () {
        var v = normalizePageSize(this.value);
        if (v !== st.pageSize) { st.pageSize = v; st.page = 1; }
        try { localStorage.setItem('abev_page_size', String(st.pageSize)); } catch (e) {}
        rerenderFocus();
      });
    }
  }

  /* 全选框三态 + 删除按钮计数（当前页视角） */
  function updateSelUI(box) {
    var selall = document.getElementById('abev-selall');
    var delBtn = document.getElementById('abev-del');
    var n = selCount();
    if (delBtn) {
      delBtn.textContent = '删除选中（' + n + '）';
      delBtn.disabled = !n;
    }
    if (!selall) return;
    var pageBoxes = box.querySelectorAll('.abev-sel');
    var checkedInPage = 0;
    Array.prototype.forEach.call(pageBoxes, function (c) { if (c.checked) checkedInPage++; });
    selall.checked = pageBoxes.length > 0 && checkedInPage === pageBoxes.length;
    try { selall.indeterminate = checkedInPage > 0 && checkedInPage < pageBoxes.length; } catch (e) {}
  }

  /* ---------- 对外入口 ---------- */

  window.loadAbevents = function () {
    var box = document.getElementById('tab-abevents');
    if (!box) return;
    var s = window.state || {};
    try { /* 兜底：页面未暴露全局 state 时读会话存储（显式走 window.sessionStorage，防回归） */
      var ss = window.sessionStorage;
      if (!s.user && ss) s.user = ss.getItem('fb_user') || '';
      if (!s.token && ss) s.token = ss.getItem('fb_token') || '';
    } catch (e) {}
    fetch('api/feedback/ab_events.php', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'X-Requested-With': 'fetch' },
      body: JSON.stringify({ action: 'abevents', user: s.user || '', token: s.token || '' })
    })
      .then(function (r) { return r.json(); })
      .then(function (j) {
        if (!j || !j.ok) {
          box.innerHTML = '<div class="abev-error">' + esc((j && j.message) || '加载失败') + '</div>';
          return;
        }
        st.events = j.events || [];
        st.page = 1;
        st.sel = {};            /* 下标基准已变，强制清空勾选集防误删 */
        render(box);
      })
      .catch(function () {
        var b = document.getElementById('tab-abevents');
        if (b) b.innerHTML = '<div class="abev-error">拉取失败</div>';
      });
  };

  /* 自动化断言钩子（纯逻辑，无副作用） */
  window.__abevTest = { sortEvents: sortEvents, pageItems: pageItems, normalizePageSize: normalizePageSize };
})();
