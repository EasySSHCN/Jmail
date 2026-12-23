#!/usr/bin/env python3
"""0.8.22 v4 双仓附件替换收口（首轮 FAIL 后按重试≤1 修复）：
GitHub：用 release.upload_url 重传 exe+hap（直连失败切 SOCKS 重试一次）；
Gitee：attach_files 端点列出并删除全部同名 exe/hap 旧附件 → 重传 v4 → 回读 sha 4/4。
"""
import hashlib
import json
import os
import subprocess
import sys

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REL = os.path.join(REPO, "releases", "v0.8.22")
GH_RID = 491381871
GT_RID = 1490971
GH_API = "https://api.github.com/repos/EasySSHCN/Jmail"
GT_API = "https://gitee.com/api/v5/repos/easyssh/Jmail"
PROXY = ["--socks5-hostname", "127.0.0.1:1080"]
V4 = {
    "Jmail-0.8.22.exe": (21475328, "214c64c9a269a3d9359536092a8cb5f5fb90e1831f135d7482ac515e30e6b70e"),
    "Jmail-0.8.22-cn-arm64.apk": (26269183, "895cc59af062ea6908d2c8f01b8607b12195bdee25684590b9bd4133e81c6965"),
    "Jmail-0.8.22-cn-armv7.apk": (20832973, "c1bda99966b8b1af04a0d683790929050f6a66bfa5cc5297811672c6a8626fbc"),
    "Jmail-0.8.22-harmony-signed.hap": (22480088, "85daff9e0e6f1cd3dbe80830fc139c2a945bc25dce7d29c3d65409fb8b821942"),
}
REPLACE = ["Jmail-0.8.22.exe", "Jmail-0.8.22-harmony-signed.hap"]
KEEP = ["Jmail-0.8.22-cn-arm64.apk", "Jmail-0.8.22-cn-armv7.apk"]


def sha256(p):
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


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


for name in REPLACE + KEEP:
    p = os.path.join(REL, name)
    n, s = os.path.getsize(p), sha256(p)
    if V4[name] != (n, s):
        print("ATTACHMENT-IDENTITY-FAIL", name)
        sys.exit(2)
print("LOCAL-V4-IDENTITY=PASS")

gh_user, gh_token = cred("https://github.com/EasySSHCN/Jmail.git")
gt_user, gt_token = cred("https://gitee.com/easyssh/Jmail.git")
GH_HEADERS = ["-H", f"Authorization: Bearer {gh_token}", "-H", "Accept: application/vnd.github+json"]

# ── GitHub：重传 ──
prefix = []
rc, out, err = run(["curl", "-s", *prefix, "--max-time", "30", *GH_HEADERS, f"{GH_API}/releases/{GH_RID}"])
try:
    rel = json.loads(out)
except Exception:
    rel = None
if not isinstance(rel, dict) or not rel.get("upload_url"):
    prefix = PROXY
    rc, out, err = run(["curl", "-s", *prefix, "--max-time", "30", *GH_HEADERS, f"{GH_API}/releases/{GH_RID}"])
    rel = json.loads(out)
    print("GH-DIRECT-FAIL → SOCKS")
if not isinstance(rel, dict) or not rel.get("upload_url"):
    print("GH-RELEASE-FAIL", out[:400])
    sys.exit(2)
upload_url = rel["upload_url"].split("{")[0]
print(f"GH-UPLOAD-URL={upload_url}")
fails = 0
by_name = {a["name"]: a for a in rel.get("assets", [])}
print("GH-ASSETS-BEFORE=", sorted(by_name.keys()))
for name in REPLACE:
    if by_name.get(name):
        rc, out, err = run(["curl", "-s", *prefix, "--max-time", "60", "-X", "DELETE", *GH_HEADERS,
                            f"{GH_API}/releases/assets/{by_name[name]['id']}"])
        print(f"GH-DELETE {name} id={by_name[name]['id']} rc={rc}")
    ok = False
    attempts = []
    for pre in ([], PROXY):  # 重试≤1：直连失败切代理
        rc, out, err = run(["curl", "-s", *pre, "--max-time", "900", "-X", "POST", *GH_HEADERS,
                            "-H", "Content-Type: application/octet-stream", "--data-binary",
                            f"@{os.path.join(REL, name)}", f"{upload_url}?name={name}"])
        attempts.append(out[:200])
        try:
            ok = json.loads(out).get("state") == "uploaded"
        except Exception:
            ok = False
        if ok:
            break
    print(f"GH-UPLOAD {name}: {'OK' if ok else 'FAIL ' + ' | '.join(attempts)}")
    if not ok:
        fails += 1

# ── Gitee：attach_files 列表删同名 → 重传 ──
rc, out, err = run(["curl", "-s", "--max-time", "30", f"{GT_API}/releases/{GT_RID}/attach_files?access_token={gt_token}"])
try:
    atts = json.loads(out)
except Exception:
    atts = []
if not isinstance(atts, list):
    print("GITEE-ATTACH-LIST-FAIL", out[:400])
    sys.exit(2)
print("GITEE-ATTACH-BEFORE=", [(a.get("name"), a.get("id")) for a in atts])
for name in REPLACE:
    for a in atts:
        if a.get("name") == name:
            aid = a.get("id")
            rc, out, err = run(["curl", "-s", "--max-time", "60", "-X", "DELETE",
                                f"{GT_API}/releases/{GT_RID}/attach_files/{aid}?access_token={gt_token}"])
            print(f"GITEE-DELETE {name} attach_id={aid} out={out[:150]}")
    rc, out, err = run(["curl", "-s", "--max-time", "900", "-X", "POST",
                        "-F", f"access_token={gt_token}", "-F", f"file=@{os.path.join(REL, name)}",
                        f"{GT_API}/releases/{GT_RID}/attach_files"])
    ok = "browser_download_url" in out
    print(f"GITEE-UPLOAD {name}: {'OK' if ok else 'FAIL ' + out[:300]}")
    if not ok:
        fails += 1
rc, out, err = run(["curl", "-s", "--max-time", "30", f"{GT_API}/releases/{GT_RID}/attach_files?access_token={gt_token}"])
try:
    atts2 = json.loads(out)
except Exception:
    atts2 = []
print("GITEE-ATTACH-AFTER=", sorted(a.get("name") for a in atts2 if isinstance(atts2, list)))

# ── 回读：双仓 4 附件下载 sha ──
TMP = os.path.join(REL, "_dl-verify.tmp")
DL = [
    ("GH exe", "https://github.com/EasySSHCN/Jmail/releases/download/v0.8.22/Jmail-0.8.22.exe", V4["Jmail-0.8.22.exe"][1], True),
    ("GH hap", "https://github.com/EasySSHCN/Jmail/releases/download/v0.8.22/Jmail-0.8.22-harmony-signed.hap", V4["Jmail-0.8.22-harmony-signed.hap"][1], True),
    ("GH apk64", "https://github.com/EasySSHCN/Jmail/releases/download/v0.8.22/Jmail-0.8.22-cn-arm64.apk", V4["Jmail-0.8.22-cn-arm64.apk"][1], True),
    ("GH apkv7", "https://github.com/EasySSHCN/Jmail/releases/download/v0.8.22/Jmail-0.8.22-cn-armv7.apk", V4["Jmail-0.8.22-cn-armv7.apk"][1], True),
    ("Gitee exe", "https://gitee.com/easyssh/Jmail/releases/download/v0.8.22/Jmail-0.8.22.exe", V4["Jmail-0.8.22.exe"][1], False),
    ("Gitee hap", "https://gitee.com/easyssh/Jmail/releases/download/v0.8.22/Jmail-0.8.22-harmony-signed.hap", V4["Jmail-0.8.22-harmony-signed.hap"][1], False),
    ("Gitee apk64", "https://gitee.com/easyssh/Jmail/releases/download/v0.8.22/Jmail-0.8.22-cn-arm64.apk", V4["Jmail-0.8.22-cn-arm64.apk"][1], False),
    ("Gitee apkv7", "https://gitee.com/easyssh/Jmail/releases/download/v0.8.22/Jmail-0.8.22-cn-armv7.apk", V4["Jmail-0.8.22-cn-armv7.apk"][1], False),
]
ok = bad = 0
for label, url, expect, use_proxy in DL:
    if os.path.exists(TMP):
        os.remove(TMP)
    cmd = ["curl", "-fsSL", "--max-time", "900"]
    if use_proxy:
        cmd += PROXY
    cmd += ["-o", TMP, url]
    rc, out, err = run(cmd)
    got = sha256(TMP) if os.path.isfile(TMP) else "MISSING"
    good = got == expect
    print(f"DL-VERIFY {'PASS' if good else 'FAIL'} {label} rc={rc} sha={got}")
    ok += good
    bad += not good
if os.path.exists(TMP):
    os.remove(TMP)
print(f"DL-VERIFY-RESULT={'PASS' if bad == 0 else 'FAIL'} ok={ok} bad={bad}")
print(f"RELEASE-V4-FIX-RESULT={'PASS' if fails == 0 and bad == 0 else 'FAIL'} fails={fails} dl_bad={bad}")
sys.exit(0 if fails == 0 and bad == 0 else 2)
