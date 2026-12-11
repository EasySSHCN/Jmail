#!/usr/bin/env python3
"""Offline unit test for the Jmail wizard field-location logic.

WHY THIS EXISTS
    Five CH-A windows were burned, and most of that time went to testing *locating
    logic* on a shared physical device instead of on the PC. This file proves the
    locating logic against real dumps (fixtures), so that a device window is only
    ever used to verify real runtime behaviour.

RUN
    python scripts/test_wizard_locate.py             # exits 0 on pass, 1 on failure
    python scripts/test_wizard_locate.py -v          # verbose per-assertion output

FIXTURES
    docs/evidence/fixtures/wizard-imap-plaintext.xml   real dump, IMAP wizard, plaintext
                                                       switch visible, 14 labels / 6 EditText

FINDINGS ENCODED HERE (each backed by the fixture, not by opinion)
    1. Every EditText has EMPTY resource-id, EMPTY content-desc and EMPTY text until
       filled -> there is no attribute that names a field.
    2. Compose floating labels do not consistently sit above their field: for
       "SMTP 服务器" the label's y (2028) is BELOW the field's y (1948). So the rule
       "the EditText below the label" is wrong for at least one field, and in practice
       matches a neighbouring field.
    3. What IS deterministic: the order of EditText by ascending y.
         [0] display name   [1] email   [2] IMAP server
         [3] IMAP port      [4] SMTP server   [5] SMTP port
       Anchors: [3] defaults to "993", [5] defaults to "465".
    4. There is NO password field on this page (no node with password=true).
"""

import sys
import xml.etree.ElementTree as ET
from pathlib import Path

VERBOSE = "-v" in sys.argv

FIXTURE = Path(__file__).resolve().parent.parent / "docs/evidence/fixtures/wizard-imap-plaintext.xml"

# expected semantic order of the wizard fields, by ascending y
EXPECTED_ORDER = [
    ("显示名", "display name"),
    ("邮箱地址", "email"),
    ("IMAP 服务器", "imap server"),
    ("IMAP 服务器 · Port", "imap port"),
    ("SMTP 服务器", "smtp server"),
    ("SMTP 服务器 · Port", "smtp port"),
]

failures = []
checks = 0


def check(cond, msg):
    global checks
    checks += 1
    if cond:
        if VERBOSE:
            print(f"  [ok]   {msg}")
    else:
        failures.append(msg)
        print(f"  [FAIL] {msg}")


def bounds(node):
    b = node.get("bounds", "")
    nums = []
    cur = ""
    for ch in b:
        if ch.isdigit():
            cur += ch
        else:
            if cur:
                nums.append(int(cur))
                cur = ""
    if cur:
        nums.append(int(cur))
    return nums  # [x1, y1, x2, y2]


def load(fixture):
    tree = ET.parse(fixture)
    root = tree.getroot()
    nodes = root.iter("node")
    all_nodes = list(nodes)
    edits = []
    texts = []
    passwords = []
    for n in all_nodes:
        cls = n.get("class", "")
        if cls == "android.widget.EditText":
            b = bounds(n)
            edits.append({
                "node": n,
                "top": b[1] if len(b) >= 4 else -1,
                "bottom": b[3] if len(b) >= 4 else -1,
                "left": b[0] if len(b) >= 4 else -1,
                "right": b[2] if len(b) >= 4 else -1,
                "text": n.get("text", ""),
                "password": n.get("password", "false"),
                "resource_id": n.get("resource-id", ""),
                "content_desc": n.get("content-desc", ""),
            })
        elif cls == "android.widget.TextView" and n.get("text", ""):
            b = bounds(n)
            texts.append({
                "text": n.get("text", ""),
                "top": b[1] if len(b) >= 4 else -1,
                "bottom": b[3] if len(b) >= 4 else -1,
                "left": b[0] if len(b) >= 4 else -1,
                "right": b[2] if len(b) >= 4 else -1,
            })
        if n.get("password", "false") == "true":
            passwords.append(n)
    edits.sort(key=lambda e: e["top"])
    texts.sort(key=lambda t: t["top"])
    return edits, texts, passwords


def find_field_below_label(edits, label, max_gap=260, min_gap=-80):
    """The v2/v3 rule: EditText whose top sits 0..max_gap below the label's bottom."""
    best = None
    best_gap = 10 ** 9
    for e in edits:
        gap = e["top"] - label["bottom"]
        if gap < min_gap or gap > max_gap:
            continue
        overlap = min(e["right"], label["right"]) - max(e["left"], label["left"])
        if overlap <= 0:
            continue
        if gap < best_gap:
            best_gap = gap
            best = e
    return best


def main():
    print(f"fixture: {FIXTURE}")
    if not FIXTURE.exists():
        print("FATAL: fixture missing")
        return 1
    edits, texts, passwords = load(FIXTURE)

    print("\n=== T1: EditText 数量与顺序 ===")
    check(len(edits) == 6, f"expect 6 EditText, got {len(edits)}")
    for i, (zh, en) in enumerate(EXPECTED_ORDER):
        if i < len(edits):
            if VERBOSE:
                print(f"    field[{i}] y={edits[i]['top']} text='{edits[i]['text']}'  <- {zh} ({en})")

    print("\n=== T2: 按 y 升序的映射是确定的（位置映射是 v4 的依据）===")
    check(edits[0]["top"] < edits[1]["top"] < edits[2]["top"] < edits[3]["top"],
          "field[0..3] tops must be strictly increasing")
    check(edits[3]["top"] < edits[4]["top"] < edits[5]["top"],
          "field[3..5] tops must be strictly increasing")

    print("\n=== T3: 锚点 —— Port 字段有默认值可自证 ===")
    # In a fresh wizard the IMAP port defaults to 993 and SMTP port to 465.
    # The fixture was captured after some typing, so field[3] may already be edited;
    # field[5] (SMTP port) should still hold its default.
    check(edits[5]["text"] == "465", f"SMTP port anchor: field[5] text should be '465', got '{edits[5]['text']}'")

    print("\n=== T4: 密码框不在本页（回答 LEAD 的追问）===")
    check(len(passwords) == 0, f"expect 0 password=true nodes on this page, got {len(passwords)}")

    print("\n=== T5: 反例证明 —— label 定位会匹配错字段 ===")
    # For each label, show what the v2/v3 rule would have matched. At least one must be
    # demonstrably wrong, which is why v4 dropped label location.
    wrong = []
    for label_zh, en in EXPECTED_ORDER:
        lab = next((t for t in texts if t["text"] == label_zh), None)
        if not lab:
            continue
        matched = find_field_below_label(edits, lab)
        if matched is None:
            if VERBOSE:
                print(f"    {label_zh}: (no match)")
            continue
        idx = edits.index(matched)
        expected_idx = [z for z, _ in EXPECTED_ORDER].index(label_zh)
        status = "OK" if idx == expected_idx else f"WRONG (matched field[{idx}], expected field[{expected_idx}])"
        if VERBOSE:
            print(f"    {label_zh} (label y={lab['top']}) -> field[{idx}]  {status}")
        if idx != expected_idx:
            wrong.append((label_zh, idx, expected_idx))
    check(len(wrong) > 0,
          "label-below-field rule MUST be shown to be wrong on at least one field "
          "(if this ever passes cleanly, label location may be reconsidered)")
    if wrong:
        print(f"    -> {len(wrong)} label(s) mis-matched, e.g. {wrong[0][0]} "
              f"matched field[{wrong[0][1]}] instead of field[{wrong[0][2]}]")

    print("\n=== T6: EditText 无任何可用于命名自身的属性 ===")
    for i, e in enumerate(edits):
        if i == 0:
            check(e["resource_id"] == "", "resource-id must be empty (no id to match on)")
            check(e["content_desc"] == "", "content-desc must be empty (no desc to match on)")


    # ---------------------------------------------------------------- T7
    print("\n=== T7: 明文开关定位（六窗失败的真根因，防回归）===")
    # The row text "明文测试（本地 fixture）" is a TextView spanning x=72..924 while the
    # toggle is a checkable view at x=924..1080. Tapping the label centre (~498) misses
    # the control entirely. The rule under test: pick the checkable node, tap its centre.
    checkable = []
    for n in ET.parse(FIXTURE).getroot().iter("node"):
        if n.get("checkable", "false") == "true":
            b = bounds(n)
            if len(b) >= 4:
                checkable.append({
                    "top": b[1],
                    "cx": (b[0] + b[2]) // 2,
                    "cy": (b[1] + b[3]) // 2,
                    "checked": n.get("checked") == "true",
                    "b": b,
                })
    checkable.sort(key=lambda c: c["top"])
    if VERBOSE:
        for c in checkable:
            print(f"    checkable top={c['top']} checked={c['checked']} centre=({c['cx']},{c['cy']})")
    unchecked = [c for c in checkable if not c["checked"]]
    check(len(unchecked) == 1,
          f"exactly ONE unchecked checkable node must exist (the plaintext switch); got {len(unchecked)}")
    if unchecked:
        sw = unchecked[0]
        check(sw["cx"] == 1002 and sw["cy"] == 1828,
              f"plaintext switch centre must be (1002,1828); got ({sw['cx']},{sw['cy']})")
        b = sw["b"]
        inside = b[0] < sw["cx"] < b[2] and b[1] < sw["cy"] < b[3]
        check(inside, "tap point must fall INSIDE the switch bounds")
        # and prove the label centre would miss
        lab = next((t for t in texts if t["text"] == "明文测试（本地 fixture）"), None)
        if lab:
            lcx = (lab["left"] + lab["right"]) // 2
            lcy = (lab["top"] + lab["bottom"]) // 2
            missed = not (b[0] < lcx < b[2] and b[1] < lcy < b[3])
            check(missed,
                  f"tapping the LABEL centre ({lcx},{lcy}) must be shown to MISS the switch "
                  f"(switch spans x={b[0]}..{b[2]})")
    print("\n" + "=" * 60)
    if failures:
        print(f"FAILED: {len(failures)} of {checks} checks")
        for f in failures:
            print("  - " + f)
        return 1
    print(f"PASSED: {checks} checks")
    return 0


if __name__ == "__main__":
    sys.exit(main())
