#!/usr/bin/env python3
"""0.8.13 双仓 Release 创建 + 附件上传（token 注入式，零弹框）
GitHub 走 fleet socks（curl --socks5-hostname 127.0.0.1:1080，若直连失败再用）；Gitee 直连。
token 从 Windows 凭据管理器取（git credential fill），不落文档。"""
import base64, json, os, subprocess, sys

WS = r"B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail"
REL = os.path.join(WS, "releases", "v0.8.13")
RELH = os.path.join(WS, "releases", "v0.8.13-harmony")
TAG = "v0.8.13"
BODY = """Jmail 0.8.13 三端对齐发布

## 修复
- 文件夹映射与同步修复（R-20261216-004）：标准文件夹进候选、企业邮箱 INBOX.* 不再被误当全部、delimiter/parent_id 层级树、mUTF-7 解码、Noselect/Noinferiors、单夹失败隔离可重连
- A+B 同步修复：SINCE 命中 UID 集合抓取（不再抓连续区间旧信）、IMAP literal 短超时/畸形判/重置连接、ingest 不吞错
- 官网全站版本串统一（R-20261216-003）；ThreadList 空态副文案条件化

## 工程
- 三端同版本 0.8.13（Android versionCode 80130，鸿蒙 versionCode 26）
- 三端构建产物脱敏三层全 PASS

## SHA-256
- Windows exe: 9c83f546a27ec52d63e18d256f11ce481eac8afa967abd6a3cc6f6909e2fec42
- Android arm64: 0cbeb6bf681829fda7fffce4ba20a549a595c974a0b0bda375cb2d5443ea89ee
- Android armv7: 8f6b5143a02e165596f7bd0db428aec6930a8e78381d91243510a49c07d203f1
- Harmony HAP: 6826dfe7a220003de4fba13f37e8b9b136aa96b0dbe340a180c724e79b4a47bb"""
ATTACH = [
    (os.path.join(REL, "Jmail-0.8.13.exe"), "Jmail-0.8.13.exe"),
    (os.path.join(REL, "Jmail-0.8.13-cn-arm64.apk"), "Jmail-0.8.13-cn-arm64.apk"),
    (os.path.join(REL, "Jmail-0.8.13-cn-armv7.apk"), "Jmail-0.8.13-cn-armv7.apk"),
    (os.path.join(RELH, "Jmail-0.8.13-harmony-signed.hap"), "Jmail-0.8.13-harmony-signed.hap"),
]

def cred(url):
    out = subprocess.run(["git", "credential", "fill"], input=f"url={url}\n\n", capture_output=True, text=True).stdout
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
USE_PROXY = os.environ.get("JMAIL_RELEASE_SOCKS", "1") != "0"
gh_proxy = ["--socks5-hostname", "127.0.0.1:1080"] if USE_PROXY else []

# ---- GitHub ----
rc, out, err = run(["curl", "-s", *gh_proxy, "--max-time", "30",
    "-H", f"Authorization: Bearer {gh_token}", "-H", "Accept: application/vnd.github+json",
    f"https://api.github.com/repos/EasySSHCN/Jmail/releases/tags/{TAG}"])
rel = {}
try:
    rel = json.loads(out)
except Exception:
    rel = {}
if not rel.get("id"):
    rc, out, err = run(["curl", "-s", *gh_proxy, "--max-time", "60", "-X", "POST",
        "-H", f"Authorization: Bearer {gh_token}", "-H", "Accept: application/vnd.github+json",
        "-d", json.dumps({"tag_name": TAG, "name": "Jmail 0.8.13", "body": BODY, "draft": False, "prerelease": False}),
        "https://api.github.com/repos/EasySSHCN/Jmail/releases"])
try:
    rel = json.loads(out)
    rid, url = rel.get("id"), rel.get("upload_url", "").split("{")[0]
    print(f"GH-RELEASE id={rid} html={rel.get('html_url')}")
except Exception:
    print("GH-RELEASE-FAIL", out[:400], err[:200]); sys.exit(2)

fails = 0
gh_existing = {}
for a in rel.get("assets", []) if isinstance(rel, dict) else []:
    gh_existing[a.get("name")] = a.get("state")
for path, name in ATTACH:
    if gh_existing.get(name) == "uploaded":
        print(f"GH-ASSET {name}: SKIP (already uploaded)")
        continue
    rc, out, err = run(["curl", "-s", *gh_proxy, "--max-time", "900", "-X", "POST",
        "-H", f"Authorization: Bearer {gh_token}", "-H", "Content-Type: application/octet-stream",
        "--data-binary", f"@{path}",
        f"{url}?name={name}"])
    ok = False
    try:
        j = json.loads(out)
        ok = j.get("state") == "uploaded"
    except Exception:
        ok = False
    print(f"GH-ASSET {name}: {'OK' if ok else 'FAIL ' + out[:200]}")
    if not ok: fails += 1

# ---- Gitee ----
rc, out, err = run(["curl", "-s", "--max-time", "30",
    f"https://gitee.com/api/v5/repos/easyssh/Jmail/releases/tags/{TAG}"])
grel = None
try:
    grel = json.loads(out)
except Exception:
    grel = None
if not isinstance(grel, dict):
    grel = {}
if not grel.get("id"):
    rc, out, err = run(["curl", "-s", "--max-time", "60", "-X", "POST",
        "-d", f"access_token={gt_token}", "-d", f"tag_name={TAG}", "-d", "target_commitish=fdb9c0be7d1e18dfbd1e241cfeef1adc96b032f0", "-d", "name=Jmail 0.8.13", "-d", f"body={BODY}",
        "https://gitee.com/api/v5/repos/easyssh/Jmail/releases"])
    try:
        grel = json.loads(out)
    except Exception:
        grel = None
    if not isinstance(grel, dict):
        grel = {}
try:
    gid = grel.get("id")
    print(f"GITEE-RELEASE id={gid} html={grel.get('html_url')}")
    if not gid:
        print("GITEE-RELEASE-FAIL", out[:400], err[:200]); sys.exit(2)
except Exception:
    print("GITEE-RELEASE-FAIL", out[:400], err[:200]); sys.exit(2)

gt_existing = {}
for a in grel.get("assets", []):
    gt_existing[a.get("name")] = a.get("browser_download_url")
for path, name in ATTACH:
    if gt_existing.get(name):
        print(f"GITEE-ASSET {name}: SKIP (already uploaded)")
        continue
    rc, out, err = run(["curl", "-s", "--max-time", "900", "-X", "POST",
        "-F", f"access_token={gt_token}", "-F", f"file=@{path}",
        f"https://gitee.com/api/v5/repos/easyssh/Jmail/releases/{gid}/attach_files"])
    ok = "browser_download_url" in out
    print(f"GITEE-ASSET {name}: {'OK' if ok else 'FAIL ' + out[:200]}")
    if not ok: fails += 1

print(f"RELEASE-RESULT={'PASS' if fails == 0 else 'FAIL'} fails={fails}")
