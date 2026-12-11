#!/usr/bin/env python3
"""Patch mock_imap.py to support the UID-prefixed commands Jmail actually sends.

WHAT WAS MISSING (discovered 2026-12-12 by reading core/crates/jmail-protocol/src/imap.rs)
    Jmail sends, in order:
        CAPABILITY
        LOGIN "user" "pass"
        LIST "" "*"
        SELECT {folder}
        UID FETCH {from}:{to} (UID FLAGS INTERNALDATE ENVELOPE BODY.PEEK[HEADER])
        UID FETCH {uid} (BODY.PEEK[TEXT])
        UID SEARCH SINCE {date}
        UID STORE {uid_set} {query}
        CLOSE / LOGOUT

    The original mock implemented plain FETCH/SEARCH/STORE only. It dispatched
    "UID ..." to a handler that treated the UID set as a *sequence* set and did not
    understand ENVELOPE / BODY.PEEK[...] sections, so the client got unusable data
    and concluded the mailbox was empty ("此文件夹暂无邮件").

THIS PATCH
    - routes "UID FETCH" / "UID SEARCH" / "UID STORE" to UID-aware handlers
    - answers the exact item list Jmail asks for: UID, FLAGS, INTERNALDATE,
      ENVELOPE, BODY.PEEK[HEADER], BODY.PEEK[TEXT], BODY[section]
    - keeps the mailbox tiny (3 fixed messages) and the code readable
"""

import io
import re
import sys

PATH = "scripts/mock_imap.py"


def main():
    src = io.open(PATH, encoding="utf-8").read()

    if "def handle_uid_fetch" in src:
        print("already patched")
        return 0

    # ---------------------------------------------------------------- routing
    old_route = '''        if cmd in ("FETCH", "UID"):
            self.handle_fetch(tag, line)
            return

        if cmd == "SEARCH":
            nums = " ".join(str(i + 1) for i in range(len(MESSAGES)))
            self.send(f"* SEARCH {nums}")
            self.send(f"{tag} OK SEARCH completed")
            return

        if cmd == "STORE":
            self.handle_store(tag, line)
            return'''

    new_route = '''        if cmd == "UID":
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
            return'''

    if old_route not in src:
        print("ERROR: routing anchor not found", file=sys.stderr)
        return 1
    src = src.replace(old_route, new_route, 1)

    # ---------------------------------------------------------------- new handlers
    handlers = '''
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
                body = raw.split("\\r\\n\\r\\n")[0] + "\\r\\n\\r\\n"
                label = "BODY[HEADER]"
            elif want_text:
                body = m["body"]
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
                    flags.append(tok if tok.startswith("\\\\") else "\\\\" + tok)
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
            print("[mock-imap] UID STORE uid=%d flags=%s" % (uid, sorted(m["flags"])), flush=True)
            if not silent:
                self.send("* %d FETCH (%s)" % (uid, flags_str(m) or "FLAGS ()"))
        self.send("%s OK UID STORE completed" % tag)

'''

    # insert before handle_store definition
    anchor = "    def handle_store(self, tag, line):"
    if anchor not in src:
        print("ERROR: handle_store anchor not found", file=sys.stderr)
        return 1
    src = src.replace(anchor, handlers + anchor, 1)

    io.open(PATH, "w", encoding="utf-8", newline="\n").write(src)
    print("patched: UID FETCH / UID SEARCH / UID STORE handlers added")
    return 0


if __name__ == "__main__":
    sys.exit(main())
