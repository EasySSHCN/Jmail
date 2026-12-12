#!/usr/bin/env python3
"""Add a 4th mock message carrying a real attachment, so the attachment path
(Jmail R-20261212-005) becomes testable on a device.

WHY
    The mock mailbox was text-only (3 plain messages).  The read-view actions and
    the attachment open/save path could not be exercised because there was nothing
    to attach.  Adding one multipart/mixed message makes R-20261212-005 verifiable
    in the same window as the other actions.

WHAT
    MESSAGES gains an entry with:
      - UID 4
      - Subject "Mock Mail Four - with attachment"
      - multipart/mixed: part 1 text/plain, part 2 application/octet-stream
        named "mock-attachment.txt" (base64, 512 bytes of filler text)

    The mock's build_raw() only emits a simple text/plain body, so this patch
    also teaches build_raw() to emit the multipart body when the message dict
    carries an "attachment" key.

USAGE
    python scripts/patch_mock_attachment.py
    # then restart mock_imap.py -- it will report messages=4
"""

import io
import sys

PATH = "scripts/mock_imap.py"

ATTACHMENT_NAME = "mock-attachment.txt"


def main():
    src = io.open(PATH, encoding="utf-8").read()

    if "Mock Mail Four" in src:
        print("already patched")
        return 0

    # ---- 1) append the message definition -------------------------------------
    msg_anchor = '''    {
        "uid": 3,
        "subject": "Mock Mail Three",
        "from": "sender3 <sender3@example.invalid>",
        "to": "test@example.invalid",
        "date": "Wed, 03 Dec 2026 09:15:00 +0800",
        "body": "THIRD mock message body.\\r\\n",
        "flags": set(),
    },
]'''
    msg_new = '''    {
        "uid": 3,
        "subject": "Mock Mail Three",
        "from": "sender3 <sender3@example.invalid>",
        "to": "test@example.invalid",
        "date": "Wed, 03 Dec 2026 09:15:00 +0800",
        "body": "THIRD mock message body.\\r\\n",
        "flags": set(),
    },
    {
        "uid": 4,
        "subject": "Mock Mail Four - with attachment",
        "from": "sender4 <sender4@example.invalid>",
        "to": "test@example.invalid",
        "date": "Thu, 04 Dec 2026 14:20:00 +0800",
        "body": "FOURTH mock message. This one carries an attachment.\\r\\n",
        "attachment": ATTACHMENT_NAME,
        "flags": set(),
    },
]'''
    if msg_anchor not in src:
        print("ERROR: message anchor not found", file=sys.stderr)
        return 1
    src = src.replace(msg_anchor, msg_new, 1)

    # ---- 2) teach build_raw() to emit multipart/mixed -------------------------
    raw_anchor = '''def build_raw(msg, uid):
    """Return a complete RFC822 message."""
    lines = ['''
    raw_new = '''def build_raw(msg, uid):
    """Return a complete RFC822 message (multipart/mixed when msg has attachments)."""
    if msg.get("attachment"):
        import base64
        boundary = "----mockboundary%d" % uid
        filler = ("This is mock attachment content. " * 16).encode("utf-8")[:512]
        b64 = base64.encodebytes(filler).decode("ascii").replace("\\n", "\\r\\n").rstrip()
        part_text = msg["body"].rstrip("\\r\\n")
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
        return "\\r\\n".join(lines)

    lines = ['''
    if raw_anchor not in src:
        print("ERROR: build_raw anchor not found", file=sys.stderr)
        return 1
    src = src.replace(raw_anchor, raw_new, 1)

    io.open(PATH, "w", encoding="utf-8", newline="\n").write(src)
    print("patched: added UID 4 with attachment '%s'; build_raw emits multipart/mixed" % ATTACHMENT_NAME)
    return 0


if __name__ == "__main__":
    sys.exit(main())
