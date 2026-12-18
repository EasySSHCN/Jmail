#!/usr/bin/env python3
"""0.8.16 双仓 Release 创建 + 附件上传（token 注入式，零弹框）
GitHub 先直连，失败再用 fleet-us SOCKS 127.0.0.1:1080；Gitee 直连。
token 从 Windows 凭据管理器取（git credential fill），仅内存使用不落盘不打印。"""
import json, os, subprocess, sys, hashlib

WS = r"B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail"
CLEAN = r"B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\backup\Jmail-clean-20261213"
REL = os.path.join(WS, "releases", "v0.8.16")
RELH = os.path.join(WS, "releases", "v0.8.16-harmony")
TAG = "v0.8.16"
ATTACH = [
    (os.path.join(REL, "Jmail-0.8.16.exe"), "Jmail-0.8.16.exe"),
    (os.path.join(REL, "Jmail-0.8.16-cn-arm64.apk"), "Jmail-0.8.16-cn-arm64.apk"),
    (os.path.join(REL, "Jmail-0.8.16-cn-armv7.apk"), "Jmail-0.8.16-cn-armv7.apk"),
    (os.path.join(RELH, "Jmail-0.8.16-harmony-signed.hap"), "Jmail-0.8.16-harmony-signed.hap"),
]

def sha256(p):
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()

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

def git_head(path, ref="HEAD"):
    rc, out, err = run(["git", "-C", path, "rev-parse", ref])
    return out.strip() if rc == 0 else ""

shas = {name: sha256(path) for path, name in ATTACH}
BODY = """Jmail 0.8.16 三端对齐发布（功能与修复批）

## 新增与修复
- Windows 关闭窗口行为三态（R-20261217-010）：点 X 弹「最小化到托盘 / 完全关闭（托盘也退出）」并记忆；设置项三态（每次询问 / 最小化到托盘 / 完全退出）；close-exit 缺口补齐（统一落盘 + 5s 兜底看门狗）
- Windows 新邮件通知与点击聚焦（R-20261217-011）：按账号聚合「您收到 N 封新邮件」、轮内合并与控频、遵守智能通知开关、点击气泡聚焦收件箱；状态栏计数与气泡同源；同步进度窗完成后 1.5s 自动隐藏
- Windows 单实例守卫 + 托盘唯一性（R-20261218-001）：关闭到托盘后再启动不再出现多托盘图标
- QQ 文件夹树旧库修复（R-20261218-002）：旧库全路径 display_name 归一化 + 同名根虚拟组头去重

## 工程
- 三端同版本 0.8.16（Android versionCode 80160，鸿蒙 versionCode 29）
- 构建树 = cdf0f72 干净树（与验证件 verify2 e4570b60 同源）
- 三端构建产物脱敏三层全 PASS

## SHA-256
- Windows exe: %s
- Android arm64: %s
- Android armv7: %s
- Harmony HAP: %s""" % (shas["Jmail-0.8.16.exe"], shas["Jmail-0.8.16-cn-arm64.apk"],
                        shas["Jmail-0.8.16-cn-armv7.apk"], shas["Jmail-0.8.16-harmony-signed.hap"])

target_commit = os.environ.get("JMAIL_TARGET_COMMIT") or "cdf0f72efdeca97f15e45ac50e49dbd364351546"
print("TARGET_COMMIT=", target_commit)

gh_user, gh_token = cred("https://github.com/EasySSHCN/Jmail.git")
gt_user, gt_token = cred("https://gitee.com/easyssh/Jmail.git")
GH_API = "https://api.github.com/repos/EasySSHCN/Jmail"
GH_HEADERS = ["-H", f"Authorization: Bearer {gh_token}", "-H", "Accept: application/vnd.github+json"]
PROXY = ["--socks5-hostname", "127.0.0.1:1080"]

def gh_get_release(prefix):
    rc, out, err = run(["curl", "-s", *prefix, "--max-time", "30", *GH_HEADERS, f"{GH_API}/releases/tags/{TAG}"])
    try:
        rel = json.loads(out)
    except Exception:
        rel = None
    return rel, out, err

proxy_prefix = []
rel, out, err = gh_get_release(proxy_prefix)
usable = isinstance(rel, dict) and (rel.get("id") or rel.get("message") == "Not Found")
if not usable:
    proxy_prefix = PROXY
    rel, out, err = gh_get_release(proxy_prefix)
    print("GH-DIRECT-FAIL → 使用 SOCKS 127.0.0.1:1080")
if not isinstance(rel, dict):
    print("GH-RELEASE-FAIL", out[:400], err[:200]); sys.exit(2)

if not rel.get("id"):
    rc, out, err = run(["curl", "-s", *proxy_prefix, "--max-time", "60", "-X", "POST", *GH_HEADERS,
        "-d", json.dumps({"tag_name": TAG, "name": "Jmail 0.8.16", "body": BODY, "draft": False, "prerelease": False}),
        f"{GH_API}/releases"])
    try:
        rel = json.loads(out)
    except Exception:
        print("GH-CREATE-FAIL", out[:400], err[:200]); sys.exit(2)
rid, url = rel.get("id"), rel.get("upload_url", "").split("{")[0]
print(f"GH-RELEASE id={rid} html={rel.get('html_url')}")
if not rid:
    print("GH-RELEASE-FAIL", out[:400], err[:200]); sys.exit(2)

fails = 0
gh_existing = {}
for a in rel.get("assets", []) if isinstance(rel, dict) else []:
    gh_existing[a.get("name")] = a.get("state")
for path, name in ATTACH:
    if gh_existing.get(name) == "uploaded":
        print(f"GH-ASSET {name}: SKIP (already uploaded)")
        continue
    rc, out, err = run(["curl", "-s", *proxy_prefix, "--max-time", "900", "-X", "POST", *GH_HEADERS,
        "-H", "Content-Type: application/octet-stream", "--data-binary", f"@{path}",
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
        "-d", f"access_token={gt_token}", "-d", f"tag_name={TAG}", "-d", f"target_commitish={target_commit}",
        "-d", "name=Jmail 0.8.16", "-d", f"body={BODY}",
        "https://gitee.com/api/v5/repos/easyssh/Jmail/releases"])
    try:
        grel = json.loads(out)
    except Exception:
        grel = None
    if not isinstance(grel, dict):
        grel = {}
gid = grel.get("id")
print(f"GITEE-RELEASE id={gid} html={grel.get('html_url')}")
if not gid:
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
