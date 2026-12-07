// w27-mock.mjs — Jmail 本地回环 mini IMAP+SMTP mock（node 零依赖，复刻 core testmock.rs 响应格式）
// 端口：IMAP 127.0.0.1:1143 · SMTP 127.0.0.1:1025 · HTTP 控制 127.0.0.1:19260
// 控制：
//   GET  /state                       -> {imap:[msg...], smtp:[received...], commands:[...]}
//   POST /messages  body=[{uid,subject,from,to,body,messageId,parts:[{path,bytesB64}]}]  -> 追加并 notify EXISTS
//   POST /reset     body={messages:[...]} -> 重置
//   POST /notify    body={n}            -> 手动推 * n EXISTS
// 凭据：user=w27 pass=w27pass
import net from 'node:net';
import http from 'node:http';

const USER = 'w27@mock.local', PASS = 'w27pass';
const state = {
  uidvalidity: 4242,
  messages: [],   // {uid, subject, from, to, body, messageId}
  smtp: [],       // {from, rcpts, data}
  commands: [],   // IMAP 命令记录
  smtpCommands: [],
  idleWaiters: new Set(),
};

function envelopeOf(m) {
  const splitAddr = a => {
    const i = a.indexOf('@');
    if (i < 0) return 'NIL';
    return `((NIL NIL "${a.slice(0, i)}" "${a.slice(i + 1)}"))`;
  };
  return `ENVELOPE ("Mon, 01 Jan 2026 00:00:00 +0000" "${m.subject.replace(/"/g, '\\"')}" ${splitAddr(m.from)} NIL ${splitAddr(m.from)} ${splitAddr(m.to)} NIL NIL NIL "${m.messageId}")`;
}

function headerOf(m) {
  return `From: ${m.from}\r\nTo: ${m.to}\r\nSubject: ${m.subject}\r\nMessage-ID: ${m.messageId}\r\nDate: Mon, 01 Jan 2026 00:00:00 +0000\r\n\r\n`;
}

function extractPartRequest(upper) {
  // BODY.PEEK[<part>] / BODY[<part>]（非 TEXT）
  for (const pre of ['BODY.PEEK[', 'BODY[']) {
    let i = upper.indexOf(pre);
    while (i >= 0) {
      const j = upper.indexOf(']', i + pre.length);
      if (j >= 0) {
        const part = upper.slice(i + pre.length, j);
        if (part && part !== 'TEXT' && part !== 'HEADER') return part;
      }
      i = upper.indexOf(pre, i + 1);
    }
  }
  return null;
}

function imapServe(sock) {
  let authed = false;
  let buf = Buffer.alloc(0);
  const wr = data => sock.write(data);
  wr('* OK Jmail mock IMAP4rev1 ready\r\n');
  let idleMode = false;

  function tryLine() {
    let idx;
    while ((idx = buf.indexOf('\n')) >= 0) {
      let line = buf.slice(0, idx).toString('utf8').replace(/\r$/, '');
      buf = buf.slice(idx + 1);
      // literal {n}（APPEND）：读 n 字节
      const brace = line.lastIndexOf('{');
      if (brace >= 0 && line.endsWith('}')) {
        const n = parseInt(line.slice(brace + 1, -1), 10);
        if (!Number.isNaN(n)) {
          if (buf.length < n + 2) return; // 等更多数据
          const literal = buf.slice(0, n);
          buf = buf.slice(n + 2); // 跳过 CRLF
          handle(line, literal);
          continue;
        }
      }
      handle(line, null);
    }
  }

  function handle(line, literal) {
    state.commands.push(line);
    const parts = line.split(/\s+/);
    const tag = parts[0] || '*';
    const cmd = (parts[1] || '').toUpperCase();
    const done = () => { if (!idleMode) tryLine(); };

    switch (cmd) {
      case 'CAPABILITY':
        wr('* CAPABILITY IMAP4rev1 IDLE UIDPLUS SPECIAL-USE LITERAL+\r\n');
        wr(`${tag} OK CAPABILITY completed\r\n`); break;
      case 'LOGIN': {
        const u = (parts[2] || '').replace(/"/g, '');
        const p = (parts[3] || '').replace(/"/g, '');
        if (u === USER && p === PASS) { authed = true; wr(`${tag} OK [CAPABILITY IMAP4rev1 IDLE UIDPLUS] logged in\r\n`); }
        else wr(`${tag} NO [AUTHENTICATIONFAILED] bad credentials\r\n`);
        break;
      }
      case 'LIST':
        wr('* LIST (\\HasNoChildren) "/" INBOX\r\n');
        wr('* LIST (\\Sent) "/" "Sent Items"\r\n');
        wr(`${tag} OK LIST completed\r\n`); break;
      case 'SELECT': {
        const name = line.split(' ').pop().replace(/"/g, '');
        const exists = name === 'INBOX' ? state.messages.length : 0;
        const uidnext = name === 'INBOX' ? Math.max(0, ...state.messages.map(m => m.uid)) + 1 : 1;
        wr(`* ${exists} EXISTS\r\n* 0 RECENT\r\n`);
        wr(`* OK [UIDVALIDITY ${state.uidvalidity}] UIDs valid\r\n`);
        wr(`* OK [UIDNEXT ${uidnext}] Predicted next UID\r\n`);
        wr('* OK [HIGHESTMODSEQ 7] Highest\r\n');
        wr(`${tag} OK [READ-WRITE] ${name} selected\r\n`);
        break;
      }
      case 'UID': {
        if (!authed) { wr(`${tag} NO not authenticated\r\n`); break; }
        const rest = line.split(' ').slice(2).join(' ').trim();
        const upper = rest.toUpperCase();
        if (upper.startsWith('SEARCH')) {
          let uids = '';
          const range = rest.split(' ').pop();
          const ci = range.indexOf(':');
          if (ci >= 0) {
            const a = parseInt(range.slice(0, ci), 10) || 1;
            const bRaw = range.slice(ci + 1);
            const b = bRaw === '*' ? 0xFFFFFFFF : (parseInt(bRaw, 10) || 0xFFFFFFFF);
            for (const m of state.messages) if (m.uid >= a && m.uid <= b) uids += ` ${m.uid}`;
          }
          wr(`* SEARCH${uids}\r\n${tag} OK SEARCH completed\r\n`);
        } else if (upper.startsWith('FETCH')) {
          const tokens = rest.split(' ');
          const range = tokens[1] || '1:*';
          const wantsText = upper.includes('BODY.PEEK[TEXT]') || upper.includes('BODY[TEXT]');
          const partReq = extractPartRequest(upper);
          const ci = range.indexOf(':');
          const a = ci >= 0 ? (parseInt(range.slice(0, ci), 10) || 1) : (parseInt(range, 10) || 1);
          const bRaw = ci >= 0 ? range.slice(ci + 1) : range;
          const b = bRaw === '*' ? 0xFFFFFFFF : (parseInt(bRaw, 10) || 0xFFFFFFFF);
          state.messages.forEach((m, i) => {
            if (m.uid < a || m.uid > b) return;
            const seq = i + 1;
            const part = partReq && (m.parts || []).find(p => p.path === partReq);
            if (part) {
              const bytes = Buffer.from(part.bytesB64, 'base64');
              wr(`* ${seq} FETCH (UID ${m.uid} BODY[${part.path}] {${bytes.length}}\r\n`);
              wr(bytes);
              wr(')\r\n');
              return;
            }
            const header = headerOf(m);
            if (wantsText) {
              wr(`* ${seq} FETCH (UID ${m.uid} BODY[TEXT] {${Buffer.byteLength(m.body)}}\r\n`);
              wr(m.body);
              wr(')\r\n');
            } else {
              const env = envelopeOf(m);
              wr(`* ${seq} FETCH (UID ${m.uid} FLAGS () INTERNALDATE "01-Jan-2026 00:00:00 +0000" ${env} BODY[HEADER] {${Buffer.byteLength(header)}}\r\n`);
              wr(header);
              wr(')\r\n');
            }
          });
          wr(`${tag} OK FETCH completed\r\n`);
        } else if (upper.startsWith('STORE')) {
          wr(`${tag} OK STORE completed\r\n`);
        } else {
          wr(`${tag} BAD unknown uid subcommand\r\n`);
        }
        break;
      }
      case 'IDLE': {
        if (!authed) { wr(`${tag} NO not authenticated\r\n`); break; }
        wr('+ idling\r\n');
        idleMode = true;
        const w = { push: s => wr(s) };
        state.idleWaiters.add(w);
        // DONE 检测：后续行进入 handle 也会 push state.commands；监听 DONE
        const orig = handle;
        // 简化：轮询 buf 中 DONE 不必要——handle 每行都会被调（tryLine 继续被 idle 期间数据触发？不会，idleMode 阻止 tryLine 递归）
        w.doneCheck = l => {
          if (l.trim().toUpperCase() === 'DONE') {
            state.idleWaiters.delete(w);
            idleMode = false;
            wr(`${tag} OK IDLE terminated\r\n`);
          }
        };
        break;
      }
      case 'APPEND': {
        if (!literal) { wr(`${tag} BAD APPEND needs literal\r\n`); break; }
        wr('+ Ready for literal data\r\n');
        const uid = state.uidvalidity * 1000 + state.messages.length + 1;
        wr(`${tag} OK [APPENDUID ${state.uidvalidity} ${uid}] APPEND completed\r\n`);
        break;
      }
      case 'LOGOUT':
        wr('* BYE mock logging out\r\n');
        wr(`${tag} OK LOGOUT completed\r\n`);
        sock.end();
        return;
      default:
        if (tag.toUpperCase() === 'DONE') {
          for (const w of state.idleWaiters) { state.idleWaiters.delete(w); w.doneCheck(line); }
          if (idleMode) return; // 已处理
          return;
        }
        wr(`${tag} BAD unknown command ${cmd}\r\n`);
    }
    if (idleMode) {
      // IDLE 期间的新行 = DONE 等
      if (line.trim().toUpperCase() === 'DONE') {
        for (const w of [...state.idleWaiters]) { state.idleWaiters.delete(w); }
        idleMode = false;
        wr(`${tag} OK IDLE terminated\r\n`);
      }
    } else tryLine();
  }

  // 重写数据入口：IDLE 期间也要喂行给 handle（DONE）
  sock.on('data', d => {
    buf = Buffer.concat([buf, d]);
    if (idleMode) {
      // IDLE 期间逐行检查 DONE
      let idx;
      while ((idx = buf.indexOf('\n')) >= 0) {
        let line = buf.slice(0, idx).toString('utf8').replace(/\r$/, '');
        buf = buf.slice(idx + 1);
        state.commands.push(line);
        if (line.trim().toUpperCase() === 'DONE') {
          for (const w of [...state.idleWaiters]) state.idleWaiters.delete(w);
          // 需要响应 IDLE 的 tag——存 idleTag
          wr(`${state.idleTag || 'x'} OK IDLE terminated\r\n`);
          idleMode = false;
          tryLine();
          return;
        }
      }
      return;
    }
    tryLine();
  });
  // 记录 IDLE 的 tag
  const origHandle = handle;
  // 在 handle('IDLE') 分支存 tag：直接改 state
  sock.on('error', () => {});
  // 用包装方式抓 IDLE tag：
  sock.w27Handle = handle;
}

function pushExists() {
  for (const w of [...state.idleWaiters]) w.push(`* ${state.messages.length} EXISTS\r\n`);
}

// ── SMTP ──
function smtpServe(sock) {
  let from = '', rcpts = [], dataBuf = [], inData = false, authed = true;
  let buf = Buffer.alloc(0);
  sock.write('220 mock ESMTP Jmail-ready\r\n');
  sock.on('data', d => {
    buf = Buffer.concat([buf, d]);
    let idx;
    while ((idx = buf.indexOf('\n')) >= 0) {
      const line = buf.slice(0, idx).toString('utf8').replace(/\r$/, '');
      buf = buf.slice(idx + 1);
      if (inData) {
        if (line === '.') {
          state.smtp.push({ from, rcpts: [...rcpts], data: dataBuf.join('\r\n') });
          dataBuf = []; inData = false; from = ''; rcpts = [];
          sock.write('250 2.0.0 OK stored\r\n');
        } else dataBuf.push(line.replace(/^\.\./, '.'));
        continue;
      }
      state.smtpCommands.push(line);
      const U = line.toUpperCase();
      if (U.startsWith('EHLO') || U.startsWith('HELO')) {
        sock.write('250-mock greets you\r\n250-SIZE 26214400\r\n250-8BITMIME\r\n250-AUTH PLAIN\r\n250 SMTPUTF8\r\n');
      } else if (U === 'STARTTLS') sock.write('454 TLS not available (mock)\r\n');
      else if (U.startsWith('AUTH PLAIN')) {
        const b64 = line.split(' ')[2] || '';
        let dec = '';
        try { dec = Buffer.from(b64, 'base64').toString('utf8'); } catch {}
        if (dec === `\x00${USER}\x00${PASS}`) { authed = true; sock.write('235 2.7.0 accepted\r\n'); }
        else sock.write('535 5.7.8 authentication credentials rejected\r\n');
      } else if (U.startsWith('MAIL FROM:')) {
        if (!authed) { sock.write('530 auth required\r\n'); continue; }
        const m = line.match(/<(.+?)>/);
        from = m ? m[1] : '';
        sock.write('250 2.1.0 sender ok\r\n');
      } else if (U.startsWith('RCPT TO:')) {
        const m = line.match(/<(.+?)>/);
        rcpts.push(m ? m[1] : '');
        sock.write('250 2.1.5 recipient ok\r\n');
      } else if (U === 'DATA') {
        sock.write('354 end with <CRLF>.<CRLF>\r\n');
        inData = true;
      } else if (U === 'QUIT') { sock.write('221 mock closing\r\n'); sock.end(); return; }
      else if (U === 'RSET') { from = ''; rcpts = []; sock.write('250 2.0.0 ok\r\n'); }
      else if (U === 'NOOP') sock.write('250 2.0.0 ok\r\n');
      else sock.write(`500 unrecognized\r\n`);
    }
  });
  sock.on('error', () => {});
}

// ── HTTP 控制台 ──
function httpServe(req, res) {
  let body = '';
  req.on('data', d => body += d);
  req.on('end', () => {
    res.setHeader('Content-Type', 'application/json; charset=utf-8');
    if (req.url === '/state') {
      res.end(JSON.stringify({ imap: state.messages, smtp: state.smtp, commands: state.commands.slice(-40), smtpCommands: state.smtpCommands.slice(-40) }));
    } else if (req.url === '/messages' && req.method === 'POST') {
      const arr = JSON.parse(body);
      let maxUid = Math.max(0, ...state.messages.map(m => m.uid));
      for (const m of arr) { m.uid = m.uid || ++maxUid; m.messageId = m.messageId || `<${m.uid}@mock.local>`; state.messages.push(m); }
      pushExists();
      res.end(JSON.stringify({ ok: true, count: state.messages.length }));
    } else if (req.url === '/reset' && req.method === 'POST') {
      const o = JSON.parse(body || '{}');
      state.messages = o.messages || [];
      state.smtp = []; state.commands = []; state.smtpCommands = [];
      pushExists();
      res.end(JSON.stringify({ ok: true, count: state.messages.length }));
    } else if (req.url === '/notify' && req.method === 'POST') {
      pushExists();
      res.end(JSON.stringify({ ok: true }));
    } else { res.statusCode = 404; res.end('{"err":"nf"}'); }
  });
}

net.createServer(imapServe).listen(1143, '127.0.0.1');
net.createServer(smtpServe).listen(1025, '127.0.0.1');
http.createServer(httpServe).listen(19260, '127.0.0.1');
console.log('mock ready: IMAP 1143 SMTP 1025 CTRL 19260');
