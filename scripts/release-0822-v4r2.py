#!/usr/bin/env python3
"""Jmail 0.8.22 替换式发布 v4：双仓 Release（GitHub 491381871 / Gitee 1490971）
四件附件全部替换为 v4-r2 + 回读 sha 4/4 双仓 + Release 正文 SHA 段更新。
token 经 git credential fill 内存使用，不落盘不打印。失败非零退出，不自动重试。
"""
import hashlib
import json
import os
import subprocess
import sys
import urllib.request

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REL = os.path.join(REPO, "releases", "v0.8.22")
GH_RID = 491381871
GT_RID = 1490971
GH_API = "https://api.github.com/repos/EasySSHCN/Jmail"
GT_API = "https://gitee.com/api/v5/repos/easyssh/Jmail"
PROXY = ["--socks5-hostname", "127.0.0.1:1080"]
V4R2 = {
    "Jmail-0.8.22.exe": (21494272, "67246692359afd1200e54b57d463d21842ed1188763c6bceeec71685861b9179"),
    "Jmail-0.8.22-cn-arm64.apk": (26285567, "4c8e31ff07ccb8414fe6a776e1473ddaf000a3b13516ef320d0f498ef492fbcf"),
    "Jmail-0.8.22-cn-armv7.apk": (20832973, "6ea16b3a7adca35844cebc23ce711f19832056ef5d274ebe10c60631d30afb78"),
    "Jmail-0.8.22-harmony-signed.hap": (22504458, "67d5b600c4fd92f35695ff0e8da9bf7792d44cbb0d6591756597a9df1969f4fd"),
}
REPLACE = ["Jmail-0.8.22.exe", "Jmail-0.8.22-harmony-signed.hap", "Jmail-0.8.22-cn-arm64.apk", "Jmail-0.8.22-cn-armv7.apk"]
KEEP = []

for name in REPLACE + KEEP:
    p = os.path.join(REL, name)
    n, s = os.path.getsize(p), hashlib.sha256(open(p, "rb").read()).hexdigest()
    if V4R2[name] != (n, s):
        print("ATTACHMENT-IDENTITY-FAIL", name, n, s)
        sys.exit(2)
print("LOCAL-V4R2-IDENTITY=PASS")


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


gh_user, gh_token = cred("https://github.com/EasySSHCN/Jmail.git")
gt_user, gt_token = cred("https://gitee.com/easyssh/Jmail.git")
GH_HEADERS = ["-H", f"Authorization: Bearer {gh_token}", "-H", "Accept: application/vnd.github+json"]

# ── GitHub ──
prefix = []
rc, out, err = run(["curl", "-s", *prefix, "--max-time", "30", *GH_HEADERS, f"{GH_API}/releases/{GH_RID}"])
try:
    rel = json.loads(out)
except Exception:
    rel = None
if not isinstance(rel, dict) or not rel.get("id"):
    prefix = PROXY
    rc, out, err = run(["curl", "-s", *prefix, "--max-time", "30", *GH_HEADERS, f"{GH_API}/releases/{GH_RID}"])
    rel = json.loads(out)
    print("GH-DIRECT-FAIL → SOCKS 127.0.0.1:1080")
if not isinstance(rel, dict) or not rel.get("id"):
    print("GH-RELEASE-FAIL", out[:400], err[:200])
    sys.exit(2)
print(f"GH-RELEASE id={rel['id']} assets={len(rel.get('assets', []))}")

fails = 0
by_name = {a["name"]: a for a in rel.get("assets", [])}
for name in REPLACE:
    a = by_name.get(name)
    if a:
        rc, out, err = run(["curl", "-s", *prefix, "--max-time", "60", "-X", "DELETE", *GH_HEADERS,
                            f"{GH_API}/releases/assets/{a['id']}"])
        print(f"GH-DELETE {name} asset_id={a['id']} rc={rc} out={out[:120]}")
    rc, out, err = run(["curl", "-s", *prefix, "--max-time", "900", "-X", "POST", *GH_HEADERS,
                        "-H", "Content-Type: application/octet-stream", "--data-binary",
                        f"@{os.path.join(REL, name)}",
                        f"{GH_API}/releases/{GH_RID}/assets?name={name}"])
    ok = False
    try:
        ok = json.loads(out).get("state") == "uploaded"
    except Exception:
        ok = False
    print(f"GH-UPLOAD {name}: {'OK' if ok else 'FAIL ' + out[:300]}")
    if not ok:
        fails += 1

# GitHub 正文更新（SHA 段 v4 + 替换式发布说明）
body = rel.get("body", "")
new_sha_lines = [
    f"- Windows exe: {V4R2['Jmail-0.8.22.exe'][1]}（v4-r2 替换式发布 2026-12-22）",
    f"- Android arm64: {V4R2['Jmail-0.8.22-cn-arm64.apk'][1]}",
    f"- Android armv7: {V4R2['Jmail-0.8.22-cn-armv7.apk'][1]}",
    f"- Harmony HAP: {V4R2['Jmail-0.8.22-harmony-signed.hap'][1]}（v4-r2 替换式发布 2026-12-22）",
]
import re
body = re.sub(r"## SHA-256[\s\S]*$", "## SHA-256\n" + "\n".join(new_sha_lines)
              + "\n\n替换式发布（v4，2026-12-22）：0.8.22 初版移动回归事故（邮件移动三路径全失效，池 R-20261222-001）"
                "已修复于本版，exe/HAP 附件已替换为 v4；多选/拖拽自动化判据 UNVERIFIED（工具边界，修复源码级在位，"
                "0.8.23 hint 化复验）。", body)
rc, out, err = run(["curl", "-s", *prefix, "--max-time", "60", "-X", "PATCH", *GH_HEADERS,
                    "-d", json.dumps({"body": body}), f"{GH_API}/releases/{GH_RID}"])
print("GH-BODY-PATCH rc=", rc, "ok" if '"body"' in out else out[:200])

# ── Gitee ──
rc, out, err = run(["curl", "-s", "--max-time", "30", f"{GT_API}/releases/{GT_RID}?access_token={gt_token}"])
try:
    grel = json.loads(out)
except Exception:
    grel = None
if not isinstance(grel, dict) or not grel.get("id"):
    print("GITEE-RELEASE-FAIL", out[:400])
    sys.exit(2)
print(f"GITEE-RELEASE id={grel['id']} assets={len(grel.get('assets', []))}")
gt_by_name = {a["name"]: a for a in grel.get("assets", [])}
for name in REPLACE:
    a = gt_by_name.get(name)
    if a:
        aid = a.get("id")
        rc, out, err = run(["curl", "-s", "--max-time", "60", "-X", "DELETE",
                            f"{GT_API}/releases/{GT_RID}/attach_files/{aid}?access_token={gt_token}"])
        print(f"GITEE-DELETE {name} attach_id={aid} out={out[:200]} err={err[:120]}")
    rc, out, err = run(["curl", "-s", "--max-time", "900", "-X", "POST",
                        "-F", f"access_token={gt_token}", "-F", f"file=@{os.path.join(REL, name)}",
                        f"{GT_API}/releases/{GT_RID}/attach_files"])
    ok = "browser_download_url" in out
    print(f"GITEE-UPLOAD {name}: {'OK' if ok else 'FAIL ' + out[:300]}")
    if not ok:
        fails += 1

gt_body = grel.get("body", "")
gt_body = re.sub(r"## SHA-256[\s\S]*$", "## SHA-256\n" + "\n".join(new_sha_lines)
                 + "\n\n替换式发布（v4，2026-12-22）：0.8.22 初版移动回归事故（邮件移动三路径全失效，池 R-20261222-001）"
                   "已修复于本版，exe/HAP 附件已替换为 v4；多选/拖拽自动化判据 UNVERIFIED（工具边界，修复源码级在位，"
                   "0.8.23 hint 化复验）。", gt_body)
rc, out, err = run(["curl", "-s", "--max-time", "60", "-X", "PATCH",
                    "-d", f"access_token={gt_token}", "-d", f"body={gt_body}",
                    f"{GT_API}/releases/{GT_RID}"])
print("GITEE-BODY-PATCH:", "id" in out)

# ── 回读 4/4：下载 URL 逐件 sha256 ──
DL = {
    "GitHub exe": f"https://github.com/EasySSHCN/Jmail/releases/download/v0.8.22/Jmail-0.8.22.exe",
    "GitHub hap": f"https://github.com/EasySSHCN/Jmail/releases/download/v0.8.22/Jmail-0.8.22-harmony-signed.hap",
    "GitHub apk64": f"https://github.com/EasySSHCN/Jmail/releases/download/v0.8.22/Jmail-0.8.22-cn-arm64.apk",
    "GitHub apkv7": f"https://github.com/EasySSHCN/Jmail/releases/download/v0.8.22/Jmail-0.8.22-cn-armv7.apk",
    "Gitee exe": f"https://gitee.com/easyssh/Jmail/releases/download/v0.8.22/Jmail-0.8.22.exe",
    "Gitee hap": f"https://gitee.com/easyssh/Jmail/releases/download/v0.8.22/Jmail-0.8.22-harmony-signed.hap",
    "Gitee apk64": f"https://gitee.com/easyssh/Jmail/releases/download/v0.8.22/Jmail-0.8.22-cn-arm64.apk",
    "Gitee apkv7": f"https://gitee.com/easyssh/Jmail/releases/download/v0.8.22/Jmail-0.8.22-cn-armv7.apk",
}
EXPECT_DL = {
    "GitHub exe": V4R2["Jmail-0.8.22.exe"][1], "GitHub hap": V4R2["Jmail-0.8.22-harmony-signed.hap"][1],
    "GitHub apk64": V4R2["Jmail-0.8.22-cn-arm64.apk"][1], "GitHub apkv7": V4R2["Jmail-0.8.22-cn-armv7.apk"][1],
    "Gitee exe": V4R2["Jmail-0.8.22.exe"][1], "Gitee hap": V4R2["Jmail-0.8.22-harmony-signed.hap"][1],
    "Gitee apk64": V4R2["Jmail-0.8.22-cn-arm64.apk"][1], "Gitee apkv7": V4R2["Jmail-0.8.22-cn-armv7.apk"][1],
}
ok = 0
bad = 0
for label, url in DL.items():
    cmd = ["curl", "-sL", "--max-time", "900"]
    if label.startswith("GitHub"):
        cmd += PROXY
    cmd += ["-o", os.devnull, "-w", "%{http_code}", url]
    rc, code, err = run(cmd)
    # 流到 devnull 拿不到 sha；改下载到临时文件
    tmp = os.path.join(REL, "_dl-verify.tmp")
    cmd2 = ["curl", "-sL", "--max-time", "900"]
    if label.startswith("GitHub"):
        cmd2 += PROXY
    cmd2 += ["-o", tmp, url]
    run(cmd2)
    got = sha256(tmp)
    os.remove(tmp)
    good = got == EXPECT_DL[label]
    print(f"DL-VERIFY {'PASS' if good else 'FAIL'} {label} sha={got}")
    ok += good
    bad += not good
print(f"DL-VERIFY-RESULT={'PASS' if bad == 0 else 'FAIL'} ok={ok} bad={bad}")
print(f"RELEASE-V4R2-RESULT={'PASS' if fails == 0 and bad == 0 else 'FAIL'} fails={fails} dl_bad={bad}")
sys.exit(0 if fails == 0 and bad == 0 else 2)
