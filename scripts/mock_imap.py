#!/usr/bin/env python3
"""minimal IMAP server for Jmail mobile real-device testing.

Serves a tiny fixed mailbox so the app has real messages to drive
read-view actions (reply/forward/star/mark-unread/delete) and gestures.

Plain IMAP (no TLS) so the app can be configured as "no encryption".
Bound to 127.0.0.1 only -- the phone reaches it through `adb reverse`,
never over the LAN. The mock server is a local test helper and does not
initiate outbound LAN connections.

Usage:
    python scripts/mock_imap.py [--port 1143] [--user test@example.invalid] [--pass test123]
"""

import argparse
import socket
import threading
import time

# ---------------------------------------------------------------- mailbox data

ATTACHMENT_NAME = "mock-attachment.txt"
IDLE_PUSH_AFTER_SECONDS = 0   # >0 才在 IDLE 期间推 EXISTS；默认 0 = 纯保持  # 4th message carries this attachment

MESSAGES = [
    {
        "uid": 1,
        "subject": "Mock Mail One - action test",
        "from": "sender1 <sender1@example.invalid>",
        "to": "test@example.invalid",
        "date": "Mon, 01 Dec 2026 10:00:00 +0800",
        "body": "This is the FIRST mock message.\r\nUse it to test reply/forward/star/mark-unread/delete.\r\n",
        "flags": set(),
    },
    {
        "uid": 2,
        "subject": "Mock Mail Two - with attachment notice",
        "from": "sender2 <sender2@example.invalid>",
        "to": "test@example.invalid",
        "date": "Tue, 02 Dec 2026 11:30:00 +0800",
        "body": "This is the SECOND mock message.\r\nSecond line for gesture/batch-select testing.\r\n",
        "flags": set(),
    },
    {
        "uid": 3,
        "subject": "Mock Mail Three",
        "from": "sender3 <sender3@example.invalid>",
        "to": "test@example.invalid",
        "date": "Wed, 03 Dec 2026 09:15:00 +0800",
        "body": "THIRD mock message body.\r\n",
        "flags": set(),
    },
    {
        "uid": 4,
        "subject": "Mock Mail Four - with attachment",
        "from": "sender4 <sender4@example.invalid>",
        "to": "test@example.invalid",
        "date": "Thu, 04 Dec 2026 14:20:00 +0800",
        "body": "FOURTH mock message. This one carries an attachment.\r\n",
        "attachment": ATTACHMENT_NAME,
        "flags": set(),
    },
]


def build_raw(msg, uid):
    """Return a complete RFC822 message (multipart/mixed when msg has attachments)."""
    if msg.get("attachment"):
        import base64
        boundary = "----mockboundary%d" % uid
        filler = ("This is mock attachment content. " * 16).encode("utf-8")[:512]
        b64 = base64.encodebytes(filler).decode("ascii").replace("\n", "\r\n").rstrip()
        part_text = msg["body"].rstrip("\r\n")
        lines = [
            "Return-Path: <sender4@example.invalid>",
            "Delivered-To: " + msg["to"],
            "Message-ID: <mock-%d@example.invalid>" % uid,
            "Date: " + msg["date"],
            "From: " + msg["from"],
            "To: " + msg["to"],
            "Subject: " + msg["subject"],
            "MIME-Version: 1.0",
            'Content-Type: multipart/mixed; boundary="%s"' % boundary,
            "",
            "--" + boundary,
            'Content-Type: text/plain; charset="utf-8"',
            "Content-Transfer-Encoding: 8bit",
            "",
            part_text,
            "",
            "--" + boundary,
            'Content-Type: application/octet-stream; name="%s"' % ATTACHMENT_NAME,
            "Content-Transfer-Encoding: base64",
            'Content-Disposition: attachment; filename="%s"' % ATTACHMENT_NAME,
            "",
            b64,
            "",
            "--" + boundary + "--",
            "",
        ]
        return "\r\n".join(lines)

    lines = [
        f"Return-Path: <{msg['from'].split('<')[-1].rstrip('>')}>",
        f"Delivered-To: {msg['to']}",
        f"Message-ID: <mock-{uid}@example.invalid>",
        f"Date: {msg['date']}",
        f"From: {msg['from']}",
        f"To: {msg['to']}",
        f"Subject: {msg['subject']}",
        "MIME-Version: 1.0",
        'Content-Type: text/plain; charset="utf-8"',
        "Content-Transfer-Encoding: 8bit",
        "",
        msg["body"],
    ]
    return "\r\n".join(lines)


def flags_str(msg):
    if not msg["flags"]:
        return ""
    return "FLAGS (" + " ".join(sorted(msg["flags"])) + ")"


# ---------------------------------------------------------------- server impl

class Session(threading.Thread):
    def __init__(self, conn, addr, user, password):
        super().__init__(daemon=True)
        self.conn = conn
        self.addr = addr
        self.user = user
        self.password = password
        self.authed = False
        self.selected = None
        self.f = conn.makefile("rwb")

    # -- io helpers

    def send(self, text):
        self.f.write((text + "\r\n").encode())
        self.f.flush()

    def readline(self):
        line = self.f.readline()
        if not line:
            return None
        return line.decode("utf-8", "replace").rstrip("\r\n")

    # -- command loop

    def run(self):
        try:
            self.send("* OK [CAPABILITY IMAP4rev1] mock imap ready")
            while True:
                line = self.readline()
                if line is None:
                    break
                if not line.strip():
                    continue
                try:
                    self.dispatch(line)
                except Exception as exc:  # keep serving on per-command errors
                    tag = line.split(" ", 1)[0]
                    self.send(f"{tag} NO server error: {exc}")
        except Exception:
            pass
        finally:
            try:
                self.f.close()
            except Exception:
                pass
            try:
                self.conn.close()
            except Exception:
                pass

    def dispatch(self, line):
        parts = line.split(" ")
        tag = parts[0]
        cmd = parts[1].upper() if len(parts) > 1 else ""
        print(f"[mock-imap] CMD> {line}", flush=True)  # log every command verbatim

        if cmd == "IDLE":
            self.handle_idle(tag, line)
            return

        if cmd == "DONE":
            # a stray DONE outside IDLE -- acknowledge so the client is not stuck
            self.send(f"{tag} OK DONE completed")
            return

        if cmd == "CAPABILITY":
            self.send("* CAPABILITY IMAP4rev1 AUTH=PLAIN IDLE")  # IDLE advertised so the app enters the realtime path
            self.send(f"{tag} OK CAPABILITY completed")
            return

        if cmd == "LOGIN":
            args = line.split(" ", 2)[2] if len(parts) > 2 else ""
            toks = self._tokenize(args)
            if len(toks) >= 2 and toks[0] == self.user and toks[1] == self.password:
                self.authed = True
                print(f"[mock-imap] LOGIN OK user={toks[0]}", flush=True)
                self.send(f"{tag} OK LOGIN completed")
            else:
                self.send(f"{tag} NO [AUTHENTICATIONFAILED] invalid credentials")
            return

        if cmd == "NOOP":
            self.send(f"{tag} OK NOOP completed")
            return

        if cmd == "LOGOUT":
            self.send("* BYE mock imap logging out")
            self.send(f"{tag} OK LOGOUT completed")
            raise SystemExit

        if not self.authed and cmd not in ("CAPABILITY", "NOOP", "LOGOUT"):
            self.send(f"{tag} NO not authenticated")
            return

        if cmd == "LIST":
            self.send('* LIST (\\HasNoChildren) "/" "INBOX"')
            self.send(f"{tag} OK LIST completed")
            return

        if cmd in ("SELECT", "EXAMINE"):
            self.selected = "INBOX"
            n = len(MESSAGES)
            self.send(f"* {n} EXISTS")
            self.send("* 0 RECENT")
            self.send("* FLAGS (\\Seen \\Answered \\Flagged \\Deleted \\Draft)")
            self.send("* OK [UIDVALIDITY 1] UIDs valid")
            self.send(f"* OK [UIDNEXT {n + 1}] Predicted next UID")
            self.send(f"* OK [PERMANENTFLAGS (\\Seen \\Answered \\Flagged \\Deleted \\Draft \\*)] Limited")
            self.send(f"{tag} OK [READ-WRITE] {cmd} completed")
            return

        if cmd == "UID":
            sub = parts[2].upper() if len(parts) > 2 else ""
            if sub == "FETCH":
                self.handle_uid_fetch(tag, line)
            elif sub == "SEARCH":
                self.handle_uid_search(tag, line)
            elif sub == "STORE":
                self.handle_uid_store(tag, line)
            elif sub == "COPY":
                self.send(f"{tag} OK UID COPY completed")
            else:
                self.send(f"{tag} OK UID {sub} completed")
            return

        if cmd == "FETCH":
            self.handle_fetch(tag, line)
            return

        if cmd == "SEARCH":
            nums = " ".join(str(i + 1) for i in range(len(MESSAGES)))
            self.send(f"* SEARCH {nums}")
            self.send(f"{tag} OK SEARCH completed")
            return

        if cmd == "STORE":
            self.handle_store(tag, line)
            return

        if cmd == "CLOSE":
            self.selected = None
            self.send(f"{tag} OK CLOSE completed")
            return

        if cmd == "STATUS":
            n = len(MESSAGES)
            self.send(f'* STATUS INBOX (MESSAGES {n} UIDNEXT {n + 1} UIDVALIDITY 1 UNSEEN 0)')
            self.send(f"{tag} OK STATUS completed")
            return

        self.send(f"{tag} NO unsupported command {cmd}")

    def _tokenize(self, s):
        """Split on spaces, strip quotes."""
        out, cur, in_q = [], "", False
        for ch in s:
            if ch == '"':
                in_q = not in_q
                continue
            if ch == " " and not in_q:
                if cur:
                    out.append(cur)
                    cur = ""
                continue
            cur += ch
        if cur:
            out.append(cur)
        return out

    def handle_fetch(self, tag, line):
        # supports: FETCH n (BODY[] ...) / UID FETCH n (FLAGS ...) / FETCH 1:* ...
        upper = line.upper()
        want_body = "BODY[]" in upper or "RFC822" in upper
        want_flags = "FLAGS" in upper
        want_headers = "BODY[HEADER" in upper and "BODY[]" not in upper

        # extract sequence numbers (last token group that looks like digits or *)
        seqs = self._extract_seqs(line)
        for seq in seqs:
            if seq < 1 or seq > len(MESSAGES):
                continue
            m = MESSAGES[seq - 1]
            raw = build_raw(m, m["uid"])
            parts = []
            if want_flags:
                parts.append(flags_str(m) or "FLAGS ()")
            if want_body:
                parts.append(f"BODY[] {{{len(raw.encode('utf-8'))}}}")
                self.send(f"* {seq} FETCH (" + " ".join(parts))
                self.f.write(raw.encode("utf-8"))
                self.f.flush()
                self.send(")")
            elif want_headers:
                head = raw.split("\r\n\r\n")[0]
                parts.append(f"BODY[HEADER] {{{len(head.encode('utf-8'))}}}")
                self.send(f"* {seq} FETCH (" + " ".join(parts))
                self.f.write(head.encode("utf-8"))
                self.f.flush()
                self.send(")")
            else:
                self.send(f"* {seq} FETCH (" + " ".join(parts) if parts else f"* {seq} FETCH (FLAGS ())")
        self.send(f"{tag} OK FETCH completed")

    def _extract_seqs(self, line):
        # find the sequence-set token (e.g. "1", "1:*", "1,2,3")
        toks = line.split(" ")
        for tok in toks:
            t = tok.strip("()")
            if t and all(c.isdigit() or c in ":,*" for c in t):
                return self._expand(t)
        return []

    def _expand(self, spec):
        out = []
        for part in spec.split(","):
            if ":" in part:
                a, b = part.split(":", 1)
                start = 1 if a == "*" else int(a)
                end = len(MESSAGES) if b == "*" else int(b)
                if start > end:
                    start, end = end, start
                out.extend(range(start, end + 1))
            elif part == "*":
                out.append(len(MESSAGES))
            elif part.isdigit():
                out.append(int(part))
        return out


    # ---------------------------------------------------------- UID handlers
    # Jmail talks in UIDs. Our 3 fixtures use uid == seq (1,2,3), so a UID set can
    # be mapped directly onto the list index.

    def _uid_to_msg(self, uid):
        for m in MESSAGES:
            if m["uid"] == uid:
                return m
        return None

    def _expand_uid_set(self, spec):
        out = []
        for part in spec.split(","):
            if ":" in part:
                a, b = part.split(":", 1)
                lo = MESSAGES[0]["uid"] if a == "*" else int(a)
                hi = MESSAGES[-1]["uid"] if b == "*" else int(b)
                if lo > hi:
                    lo, hi = hi, lo
                for u in range(lo, hi + 1):
                    if self._uid_to_msg(u):
                        out.append(u)
            elif part == "*":
                out.append(MESSAGES[-1]["uid"])
            elif part.isdigit():
                if self._uid_to_msg(int(part)):
                    out.append(int(part))
        return out

    def _extract_uid_set(self, line):
        # UID FETCH <set> (...)   /   UID STORE <set> ...
        toks = line.split(" ")
        for t in toks[3:]:
            t2 = t.strip("()")
            if t2 and all(c.isdigit() or c in ":,*" for c in t2):
                return t2
        return ""

    def _envelope(self, msg, uid):
        frm = msg["from"]
        # ENVELOPE (date subject from sender reply-to to cc bcc in-reply-to message-id)
        addr_from = '((NIL NIL "%s" "%s"))' % (
            frm.split("@")[0] if "@" in frm else frm,
            frm.split("@")[-1].rstrip(">") if "@" in frm else "example.invalid",
        )
        addr_to = '((NIL NIL "%s" "%s"))' % ("test", "test.com")
        return '("%s" "%s" %s %s %s NIL NIL NIL NIL "<mock-%d@example.invalid>")' % (
            msg["date"], msg["subject"], addr_from, addr_from, addr_to, uid
        )

    def handle_uid_fetch(self, tag, line):
        upper = line.upper()
        uid_set = self._extract_uid_set(line)
        uids = self._expand_uid_set(uid_set) if uid_set else [m["uid"] for m in MESSAGES]
        want_header = "HEADER" in upper
        want_text = "BODY.PEEK[TEXT]" in upper or "BODY[TEXT]" in upper
        want_envelope = "ENVELOPE" in upper
        want_full = "BODY.PEEK[]" in upper or "BODY[]" in upper

        for uid in uids:
            m = self._uid_to_msg(uid)
            if not m:
                continue
            raw = build_raw(m, uid)
            parts = []
            items = ["UID %d" % uid, flags_str(m) or "FLAGS ()"]
            if "INTERNALDATE" in upper:
                items.append('INTERNALDATE "01-Dec-2026 10:00:00 +0800"')
            if want_envelope:
                items.append("ENVELOPE " + self._envelope(m, uid))
            body = None
            label = None
            if want_header:
                body = raw.split("\r\n\r\n")[0] + "\r\n\r\n"
                label = "BODY[HEADER]"
            elif want_text:
                # BODY[TEXT] = the message body section (after the first blank line).
                # For an attachment message this is the multipart structure; returning
                # the plain-text field here makes extract_attachments see nothing.
                parts_split = raw.split("\r\n\r\n", 1)
                body = parts_split[1] if len(parts_split) > 1 else m["body"]
                label = "BODY[TEXT]"
            elif want_full:
                body = raw
                label = "BODY[]"
            if body is not None:
                items.append("%s {%d}" % (label, len(body.encode("utf-8"))))
                self.send("* %d FETCH (%s" % (uid, " ".join(items)))
                self.f.write(body.encode("utf-8"))
                self.f.flush()
                self.send(")")
            else:
                self.send("* %d FETCH (%s)" % (uid, " ".join(items)))
        self.send("%s OK UID FETCH completed" % tag)

    def handle_uid_search(self, tag, line):
        upper = line.upper()
        if "SINCE" in upper or "ALL" in upper or upper.strip().endswith("SEARCH"):
            uids = " ".join(str(m["uid"]) for m in MESSAGES)
            self.send("* SEARCH " + uids)
        else:
            self.send("* SEARCH")
        self.send("%s OK UID SEARCH completed" % tag)

    def handle_uid_store(self, tag, line):
        upper = line.upper()
        uid_set = self._extract_uid_set(line)
        uids = self._expand_uid_set(uid_set) if uid_set else []
        silent = ".SILENT" in upper
        add = "+FLAGS" in upper
        remove = "-FLAGS" in upper
        flags = []
        if "(" in line and ")" in line:
            inner = line[line.index("(") + 1:line.rindex(")")]
            for tok in inner.replace(",", " ").split():
                tok = tok.strip()
                if tok and not tok.isdigit():
                    flags.append(tok if tok.startswith("\\") else "\\" + tok)
        for uid in uids:
            m = self._uid_to_msg(uid)
            if not m:
                continue
            if add:
                for fl in flags:
                    m["flags"].add(fl)
            elif remove:
                for fl in flags:
                    m["flags"].discard(fl)
            else:
                # 2026-12-12 fix: bare "FLAGS (...)" (no +/-) means REPLACE the whole set.
                # Jmail sends "UID STORE 4 FLAGS.SILENT (\Flagged)" -- the + branch never ran,
                # which produced the misleading "flags=[]" in earlier evidence logs.
                m["flags"] = set(flags)
            print("[mock-imap] UID STORE uid=%d flags=%s raw=%s" % (uid, sorted(m["flags"]), line.strip()), flush=True)
            if not silent:
                self.send("* %d FETCH (%s)" % (uid, flags_str(m) or "FLAGS ()"))
        self.send("%s OK UID STORE completed" % tag)

    # ------------------------------------------------------------------ IDLE
    def handle_idle(self, tag, line):
        """IDLE: announce idling and HOLD until the client sends DONE.

        2026-12-12（协调方 纠正）：超时值必须是"远大于 App 的 29 分钟预算"，
        否则 mock 每 30 秒 timeout 会强制结束 IDLE，客户端被迫重连，
        App 侧 29 分钟主动重发那条判据就永远观察不到。
        """
        deadline_seconds = 3600
        self.send("+ idling")
        # 2026-12-12 fix: 不要在 IDLE 一开始就推 EXISTS。
        # 客户端收到 EXISTS 会立即 DONE -> SELECT -> FETCH -> 再 IDLE，
        # 造成秒级重连（实测 A0290-A0293 四次命令在一秒内完成）与日志爆炸。
        # 现在改为：IDLE 保持住，只有到达 deadline 时才推一次 EXISTS。
        # 需要"空闲期来新邮件"场景时，用 --idle-push-after 参数控制秒数。
        # 2026-12-12（协调方 纠正）：IDLE 期间**绝不主动推 EXISTS**。
        # 推 EXISTS 会让客户端立刻 DONE -> SELECT -> FETCH -> 再 IDLE，
        # 连接永远是新的，App 侧的 29 分钟预算永远触发不了 —— 那个判据就废了。
        # 正确做法：纯保持连接，让客户端自己数到 29 分钟后主动重发。
        # 需要"空闲期来新邮件"场景时，另开 --idle-push-after 参数（默认关闭）。
        # 2026-12-12 真凶：Session 类没有 server 属性。
        # 原写法 getattr(self.server, ...) 抛 AttributeError，
        # 异常处理器随即发出 "A3 NO server error: ..."，
        # 客户端等 "A3 OK IDLE terminated" 却收到 NO → idle_once 返回 Err
        # → failures 累积 → 退避到 5 分钟。IDLE 从未真正建立。
        # 现在用一个模块级开关，默认关闭（纯保持，不推 EXISTS）。
        push_after = IDLE_PUSH_AFTER_SECONDS
        if push_after > 0:
            import time as _t
            _t.sleep(push_after)
            self.send("* %d EXISTS" % len(MESSAGES))
        # 阻塞读下一行，期望是 DONE（客户端结束 IDLE）
        import select as _select
        got_done = False
        try:
            ready, _, _ = _select.select([self.conn], [], [], deadline_seconds)
            if ready:
                raw = self.f.readline()
                if raw:
                    txt = raw.decode("utf-8", "replace").strip()
                    if "DONE" in txt.upper():
                        got_done = True
        except Exception as e:
            print("[mock-imap] IDLE read error: %s" % e, flush=True)
        if got_done:
            self.send(f"{tag} OK IDLE terminated")
        else:
            # 超时未收到 DONE：服务端主动结束本轮 IDLE（真实服务端也会在 29 分钟后这么做）
            self.send(f"{tag} OK IDLE timeout, session kept")
        print("[mock-imap] IDLE session ended (done=%s)" % got_done, flush=True)

    def handle_store(self, tag, line):
        upper = line.upper()
        seqs = self._extract_seqs(line)
        silent = "+FLAGS.SILENT" in upper or "-FLAGS.SILENT" in upper
        add = "+FLAGS" in upper
        remove = "-FLAGS" in upper
        # extract flag names from parenthesis
        flags = []
        if "(" in line and ")" in line:
            inner = line[line.index("(") + 1:line.rindex(")")]
            for tok in inner.replace(",", " ").split():
                tok = tok.strip()
                if tok and not tok.isdigit():
                    flags.append(tok if tok.startswith("\\") else "\\" + tok)
        for seq in seqs:
            if seq < 1 or seq > len(MESSAGES):
                continue
            m = MESSAGES[seq - 1]
            if add:
                for fl in flags:
                    m["flags"].add(fl)
            elif remove:
                for fl in flags:
                    m["flags"].discard(fl)
            else:
                # 2026-12-12 fix: bare "FLAGS (...)" (no +/-) means REPLACE the whole set.
                # Jmail sends "UID STORE 4 FLAGS.SILENT (\Flagged)" -- the + branch never ran,
                # which produced the misleading "flags=[]" in earlier evidence logs.
                m["flags"] = set(flags)
            if not silent:
                self.send(f"* {seq} FETCH ({flags_str(m) or 'FLAGS ()'})")
            print(f"[mock-imap] STORE seq={seq} flags={sorted(m['flags'])}", flush=True)
        self.send(f"{tag} OK STORE completed")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--port", type=int, default=1143)
    ap.add_argument("--user", default="test@example.invalid")
    ap.add_argument("--pass", dest="password", default="test123")
    args = ap.parse_args()

    srv = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    srv.bind(("127.0.0.1", args.port))
    srv.listen(8)
    print(f"[mock-imap] listening on 127.0.0.1:{args.port}", flush=True)
    print(f"[mock-imap] user={args.user} pass={args.password} messages={len(MESSAGES)}", flush=True)

    while True:
        conn, addr = srv.accept()
        print(f"[mock-imap] connection from {addr}", flush=True)
        Session(conn, addr, args.user, args.password).start()


if __name__ == "__main__":
    main()
