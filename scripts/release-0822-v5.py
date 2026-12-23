#!/usr/bin/env python3
"""Jmail 0.8.22 替换式发布 v5：双仓 Release（GitHub 491381871 / Gitee 1490971）
仅替换 Windows exe 附件为 v5（90f29041…D727）+ 四件 sha 回读 4/4 双仓 + Release 正文 v5 说明。
token 经 git credential fill 内存使用，不落盘不打印。失败非零退出，不自动重试。
"""
import hashlib
import json
import os
import re
import subprocess
import sys

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REL = os.path.join(REPO, "releases", "v0.8.22")
EVID = os.path.join(REPO, "evidence", "release-0822", "go-0822-v5")
GH_RID = 491381871
GT_RID = 1490971
GH_API = "https://api.github.com/repos/EasySSHCN/Jmail"
GH_UPLOAD = f"https://uploads.github.com/repos/EasySSHCN/Jmail/releases/{GH_RID}/assets"
GT_API = "https://gitee.com/api/v5/repos/easyssh/Jmail"
PROXY = ["--socks5-hostname", "127.0.0.1:1080"]
V5 = {
    "Jmail-0.8.22.exe": (21496832, "90f2904130fb15129c30313a0791ac734ea1441b1e01c3e0205b4b933932d727"),
    "Jmail-0.8.22-cn-arm64.apk": (26285567, "4c8e31ff07ccb8414fe6a776e1473ddaf000a3b13516ef320d0f498ef492fbcf"),
    "Jmail-0.8.22-cn-armv7.apk": (20832973, "6ea16b3a7adca35844cebc23ce711f19832056ef5d274ebe10c60631d30afb78"),
    "Jmail-0.8.22-harmony-signed.hap": (22504458, "67d5b600c4fd92f35695ff0e8da9bf7792d44cbb0d6591756597a9df1969f4fd"),
}
EXE = "Jmail-0.8.22.exe"


def sha256(p):
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


for name, (n, s) in V5.items():
    p = os.path.join(REL, name)
    if os.path.getsize(p) != n or sha256(p) != s:
        print("ATTACHMENT-IDENTITY-FAIL", name)
        sys.exit(2)
print("LOCAL-V5-IDENTITY=PASS")


def cred(url):
    out = subprocess.run(["git", "credential", "fill"], input=f"url={url}\n\n",
                         capture_output=True, text=True).stdout
    d = {}
    for line in out.splitlines():
        if "=" in line:
            k, v = line.split("=", 1)
            d[k] = v
    return d.get("username", ""), d.get("password", "")


def run(cmd):
    r = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace")
    return r.returncode, r.stdout or "", r.stderr or ""


gh_user, gh_token = cred("https://github.com/EasySSHCN/Jmail.git")
gt_user, gt_token = cred("https://gitee.com/easyssh/Jmail.git")
GH_HEADERS = ["-H", f"Authorization: Bearer {gh_token}", "-H", "Accept: application/vnd.github+json"]
fails = 0

# ── GitHub ──
rc, out, err = run(["curl", "-s", "--max-time", "30", *GH_HEADERS, f"{GH_API}/releases/{GH_RID}"])
try:
    rel = json.loads(out)
    assert rel.get("id")
except Exception:
    rc, out, err = run(["curl", "-s", "--max-time", "30", *PROXY, *GH_HEADERS, f"{GH_API}/releases/{GH_RID}"])
    rel = json.loads(out)
print(f"GH-RELEASE id={rel['id']} assets={len(rel.get('assets', []))}")
by_name = {a["name"]: a for a in rel.get("assets", [])}
a = by_name.get(EXE)
if a:
    rc, out, err = run(["curl", "-s", "--max-time", "60", "-X", "DELETE", *GH_HEADERS,
                        f"{GH_API}/releases/assets/{a['id']}"])
    print(f"GH-DELETE {EXE} asset_id={a['id']} rc={rc}")
else:
    print("GH-DELETE exe ABSENT")
rc, out, err = run(["curl", "-s", "--max-time", "900", "-X", "POST", *GH_HEADERS,
                    "-H", "Content-Type: application/octet-stream", "--data-binary",
                    f"@{os.path.join(REL, EXE)}",
                    f"{GH_UPLOAD}?name={EXE}"])
ok = False
try:
    j = json.loads(out)
    ok = j.get("state") == "uploaded"
except Exception:
    j = {}
print(f"GH-UPLOAD {EXE}: {'OK id=' + str(j.get('id')) if ok else 'FAIL ' + out[:300]}")
if not ok:
    fails += 1

# GitHub 正文：exe SHA 行改 v5 + 追加 v5 说明（保留 v4-r2 段）
body = rel.get("body", "")
new_exe_line = f"- Windows exe: {V5[EXE][1]}（v5 替换式发布 2026-12-23）"
body2, nsub = re.subn(r"- Windows exe: [0-9a-f]{64}(?:（[^）]*）)?", new_exe_line, body, count=1)
if nsub != 1:
    print("GH-BODY-EXE-LINE-MISSING", nsub)
    fails += 1
v5_note = ("\n\n替换式发布（v5，2026-12-23，池 R-20261222-001）：Windows exe 替换为 v5 诊断件即发布件"
           f"（{V5[EXE][1][:8]}…{V5[EXE][1][-4:]}，{V5[EXE][0]:,} B；保留文件日志 + [diag] toast 诊断埋点，0.8.23 清理）；"
           "修复多选右键转移优先级（多选集 >1 时集合优先）+ 拖拽移动（wry 拖放处理器 IDropTarget 占用 → disable_drag_drop_handler）；"
           "APK/HAP 未变；v4-r2 exe（67246692…B9179）作废。")
if "替换式发布（v5" not in body2:
    body2 += v5_note
rc, out, err = run(["curl", "-s", "--max-time", "60", "-X", "PATCH", *GH_HEADERS,
                    "-d", json.dumps({"body": body2}), f"{GH_API}/releases/{GH_RID}"])
print("GH-BODY-PATCH rc=", rc, "ok" if '"body"' in out else out[:200])
if '"body"' not in out:
    fails += 1

# ── Gitee ──
rc, out, err = run(["curl", "-s", "--max-time", "30",
                    f"{GT_API}/releases/{GT_RID}/attach_files?access_token={gt_token}"])
att_list = json.loads(out)
gt_att = {x["name"]: x for x in att_list if isinstance(x, dict)}
print(f"GITEE-ATTACH-LIST count={len(gt_att)}")
a = gt_att.get(EXE)
if a:
    rc, out, err = run(["curl", "-s", "--max-time", "60", "-X", "DELETE",
                        f"{GT_API}/releases/{GT_RID}/attach_files/{a['id']}?access_token={gt_token}"])
    print(f"GITEE-DELETE {EXE} attach_id={a['id']} rc={rc}")
else:
    print("GITEE-DELETE exe ABSENT")
rc, out, err = run(["curl", "-s", "--max-time", "900", "-X", "POST",
                    "-F", f"access_token={gt_token}", "-F", f"file=@{os.path.join(REL, EXE)}",
                    f"{GT_API}/releases/{GT_RID}/attach_files"])
ok = "browser_download_url" in out
print(f"GITEE-UPLOAD {EXE}: {'OK' if ok else 'FAIL ' + out[:300]}")
if not ok:
    fails += 1

# Gitee 正文
rc, out, err = run(["curl", "-s", "--max-time", "60",
                    f"{GT_API}/releases/{GT_RID}?access_token={gt_token}"])
grel = json.loads(out)
gt_body = grel.get("body", "")
gt_body2, nsub = re.subn(r"- Windows exe: [0-9a-f]{64}(?:（[^）]*）)?", new_exe_line, gt_body, count=1)
if nsub != 1:
    print("GT-BODY-EXE-LINE-MISSING", nsub)
    fails += 1
if "替换式发布（v5" not in gt_body2:
    gt_body2 += v5_note
rc, out, err = run(["curl", "-s", "--max-time", "60", "-X", "PATCH",
                    "--data-urlencode", f"tag_name={grel.get('tag_name','v0.8.22')}",
                    "--data-urlencode", f"name={grel.get('name','Jmail 0.8.22')}",
                    "--data-urlencode", f"body={gt_body2}",
                    f"{GT_API}/releases/{GT_RID}?access_token={gt_token}"])
print("GITEE-BODY-PATCH:", "id" in out)
if "id" not in out:
    fails += 1

# ── 回读 4/4：GitHub asset digest + Gitee 直下 sha ──
rc, out, err = run(["curl", "-s", "--max-time", "60", *GH_HEADERS, f"{GH_API}/releases/{GH_RID}"])
try:
    rel2 = json.loads(out)
except Exception:
    rc, out, err = run(["curl", "-s", "--max-time", "60", *PROXY, *GH_HEADERS, f"{GH_API}/releases/{GH_RID}"])
    rel2 = json.loads(out)
by2 = {a["name"]: a for a in rel2.get("assets", [])}
gh_ok = 0
for name, (n, s) in V5.items():
    a = by2.get(name)
    if not a:
        print(f"GH-ASSET-VERIFY FAIL {name} ABSENT")
        fails += 1
        continue
    good = a.get("size") == n and a.get("digest", "").endswith(s)
    print(f"GH-ASSET-VERIFY {'PASS' if good else 'FAIL'} {name} size={a.get('size')} digest={a.get('digest','')[:24]}")
    gh_ok += good
    if not good:
        fails += 1
print(f"GH-ASSET-READBACK {gh_ok}/4")

gt_ok = 0
for name, (n, s) in V5.items():
    url = f"https://gitee.com/easyssh/Jmail/releases/download/v0.8.22/{name}"
    tmp = os.path.join(EVID, "_dl-gt.tmp")
    rc, out, err = run(["curl", "-sL", "--max-time", "900", "-o", tmp, url])
    got = sha256(tmp) if os.path.isfile(tmp) else ""
    sz = os.path.getsize(tmp) if os.path.isfile(tmp) else -1
    if os.path.isfile(tmp):
        os.remove(tmp)
    good = rc == 0 and got == s and sz == n
    print(f"GT-DL-VERIFY {'PASS' if good else 'FAIL'} {name} size={sz} sha={got[:16]}")
    gt_ok += good
    if not good:
        fails += 1
print(f"GT-ASSET-READBACK {gt_ok}/4")

print(f"RELEASE-V5-RESULT={'PASS' if fails == 0 else 'FAIL'} fails={fails}")
sys.exit(0 if fails == 0 else 2)
