#!/usr/bin/env python3
"""Fix mock_imap.py BODY[TEXT] to return the message body section (not the plain-text field).

BUG (found 2026-12-12 during R-005 attachment-bar verification)
    handle_uid_fetch() answered `BODY.PEEK[TEXT]` with m["body"], i.e. the plain text
    string.  For an attachment message the BODY section IS the multipart structure, so
    core's extract_attachments() received plain text, found no parts, wrote zero rows
    into the attachment table, and the read-view attachment bar never rendered.

    A Rust test (core/crates/jmail-mail/tests/mock_attachment_probe.rs) fed the FULL
    raw message (headers + body) and successfully extracted mock-attachment.txt --
    which is exactly why the two results disagreed: the probe used build_raw(), while
    the IMAP path used this hand-built text field.

FIX
    BODY[TEXT] now returns everything after the first blank line of build_raw(m, uid).
    For plain-text fixtures that is the same text as before; for the attachment fixture
    it is the multipart/mixed body, which extract_attachments can parse.
"""

import io
import sys

PATH = "scripts/mock_imap.py"

OLD = '''            elif want_text:
                body = m["body"]
                label = "BODY[TEXT]"'''

NEW = '''            elif want_text:
                # BODY[TEXT] = the message body section (after the first blank line).
                # For an attachment message this is the multipart structure; returning
                # the plain-text field here makes extract_attachments see nothing.
                parts_split = raw.split("\\r\\n\\r\\n", 1)
                body = parts_split[1] if len(parts_split) > 1 else m["body"]
                label = "BODY[TEXT]"'''


def main():
    src = io.open(PATH, encoding="utf-8").read()
    if "parts_split" in src:
        print("already patched")
        return 0
    if OLD not in src:
        print("ERROR: anchor not found", file=sys.stderr)
        return 1
    src = src.replace(OLD, NEW, 1)
    io.open(PATH, "w", encoding="utf-8", newline="\n").write(src)
    print("patched: BODY[TEXT] now returns the body section")
    return 0


if __name__ == "__main__":
    sys.exit(main())
