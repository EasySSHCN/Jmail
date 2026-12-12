#!/usr/bin/env python3
"""Add IDLE support to mock_imap.py.

WHY (2026-12-12, R-006 preparation)
    core's imap.rs:530 guards the whole realtime path:
        if !Capabilities::from_list(&self.capabilities).idle { ... fall back ... }
    Our mock advertised only `IMAP4rev1 AUTH=PLAIN` and implemented no IDLE/DONE.
    So the app would skip IDLE entirely and a 4-hour window would verify nothing.

WHAT
    1. CAPABILITY now includes IDLE
    2. IDLE command is handled: reply `+ idling`, then block briefly; when the client
       sends DONE, reply `<tag> OK IDLE terminated`
    3. A `* n EXISTS` push is emitted once per IDLE session so the client has
       something to react to (simulates new mail arriving while idling)

IMPLEMENTATION NOTE
    The mock serves one command per connection loop. IDLE needs to read the next
    line *inside* the IDLE handler (to catch DONE), so the handler is given access
    to the file object. The existing dispatch loop is not restructured: the IDLE
    handler consumes exactly one DONE line and then returns.
"""

import io
import sys

PATH = "scripts/mock_imap.py"

CAP_OLD = '            self.send("* CAPABILITY IMAP4rev1 AUTH=PLAIN")'
CAP_NEW = '            self.send("* CAPABILITY IMAP4rev1 AUTH=PLAIN IDLE")  # IDLE advertised so the app enters the realtime path'

IDLE_DISPATCH_OLD = '''        if cmd == "CAPABILITY":'''
IDLE_DISPATCH_NEW = '''        if cmd == "IDLE":
            self.handle_idle(tag, line)
            return

        if cmd == "DONE":
            # a stray DONE outside IDLE -- acknowledge so the client is not stuck
            self.send(f"{tag} OK DONE completed")
            return

        if cmd == "CAPABILITY":'''

HANDLER_ANCHOR = "    def handle_store(self, tag, line):"
HANDLER = '''    # ------------------------------------------------------------------ IDLE
    def handle_idle(self, tag, line):
        """Minimal IDLE: announce idling, push one EXISTS, wait for DONE."""
        self.send("+ idling")
        # 模拟"空闲期间来了一封新邮件"
        self.send("* %d EXISTS" % len(MESSAGES))
        # 阻塞读下一行，期望是 DONE（客户端结束 IDLE）
        deadline_seconds = 30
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

'''


def main():
    src = io.open(PATH, encoding="utf-8").read()

    if "handle_idle" in src:
        print("already patched")
        return 0

    changed = 0

    if CAP_OLD in src:
        src = src.replace(CAP_OLD, CAP_NEW, 1)
        changed += 1
    else:
        print("WARN: capability line not found", file=sys.stderr)

    if IDLE_DISPATCH_OLD in src:
        src = src.replace(IDLE_DISPATCH_OLD, IDLE_DISPATCH_NEW, 1)
        changed += 1
    else:
        print("WARN: dispatch anchor not found", file=sys.stderr)

    if HANDLER_ANCHOR in src:
        src = src.replace(HANDLER_ANCHOR, HANDLER + HANDLER_ANCHOR, 1)
        changed += 1
    else:
        print("ERROR: handler anchor not found", file=sys.stderr)
        return 1

    # IDLE handler needs self.sock (select) -- confirm the server keeps a socket ref
    if "self.conn" not in src:
        print("WARN: self.conn not found -- IDLE handler may need adjustment", file=sys.stderr)

    io.open(PATH, "w", encoding="utf-8", newline="\n").write(src)
    print("patched %d/3 parts" % changed)
    return 0


if __name__ == "__main__":
    sys.exit(main())
