#!/usr/bin/env python3
"""Jmail 0.8.22 双仓 Release 创建 + 4 附件上传（token 内存使用，不落盘不打印）。
GitHub 先直连，失败再用 SOCKS 127.0.0.1:1080；Gitee 直连。
tag 必须已指向 0.8.22 发布提交（JMAIL_TARGET_COMMIT 或 TARGET_DEFAULT）；本脚本不创建 tag、不 push。
"""
import hashlib
import json
import os
import subprocess
import sys

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REL = os.path.join(REPO, "releases", "v0.8.22")
TAG = "v0.8.22"
TARGET_DEFAULT = os.environ.get("JMAIL_TARGET_COMMIT") or ""
ATTACH = [
    (os.path.join(REL, "Jmail-0.8.22.exe"), "Jmail-0.8.22.exe"),
    (os.path.join(REL, "Jmail-0.8.22-cn-arm64.apk"), "Jmail-0.8.22-cn-arm64.apk"),
    (os.path.join(REL, "Jmail-0.8.22-cn-armv7.apk"), "Jmail-0.8.22-cn-armv7.apk"),
    (os.path.join(REL, "Jmail-0.8.22-harmony-signed.hap"), "Jmail-0.8.22-harmony-signed.hap"),
]
EXPECTED = {
    "Jmail-0.8.22.exe": (21475328, "7a3f1ed58a75bd176741b1e844e6ae0b22ce062736b0bf861b89e7541f5551f0"),
    "Jmail-0.8.22-cn-arm64.apk": (26269183, "895cc59af062ea6908d2c8f01b8607b12195bdee25684590b9bd4133e81c6965"),
    "Jmail-0.8.22-cn-armv7.apk": (20832973, "c1bda99966b8b1af04a0d683790929050f6a66bfa5cc5297811672c6a8626fbc"),
    "Jmail-0.8.22-harmony-signed.hap": (22480071, "8e1c5000656f978a22f46a0ef28cb37e466fc64852305e72df2db5fa4a870f91"),
}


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


for path, name in ATTACH:
    if not os.path.isfile(path):
        print("MISSING-ATTACHMENT", path)
        sys.exit(2)
    n = os.path.getsize(path)
    s = sha256(path)
    if EXPECTED.get(name) != (n, s):
        print("ATTACHMENT-IDENTITY-FAIL", name, n, s)
        sys.exit(2)

shas = {name: sha256(path) for path, name in ATTACH}
BODY = """Jmail 0.8.22 功能批（12+ 项，池 R-20261220-004/005/006、R-20261214-004/008、R-20261217-001/004/013、R-20261215-002、R-20261221-001~007）

## 桌面端
- 发件人列字重：已读改正常字重（R-20261220-004）
- 版本号徽章金色：许可已激活时变金色（R-20261220-005）
- 拖拽移动 + 多选批量移动（R-20261220-006）
- 设备统计上报接入官网 admin 面板（R-20261214-004，C1；默认开启，设置可关）
- 更新横幅改「点击升级」横幅内升级+进度条（R-20261214-008）
- 同步体验缺口修复（R-20261217-001）；启动核心初始化失败提示与恢复入口（R-20261217-004）
- 存量应修复批量取优化（R-20261217-013）；update/revoke.json 强制降级机制随版启用（R-20261215-002）

## 鸿蒙端
- 阅读页纯文本正文乱码修复（R-20261221-002，C3；真机复验 UNVERIFIED，顺延 0.8.23 hint 化复验 R-20261221-009）
- 聚合项展开正文完整显示（R-20261221-004）；设置页功能名补齐四语言（R-20261221-005）
- 移除「发件箱」入口（R-20261221-006）；检查更新页单行排布（R-20261221-007）；添加账户全链过程反馈（R-20261221-001）

## 三端
- 邮件聚合显示开关（R-20261221-003，默认关闭=逐封平铺）

## 升级须知（按平台）
- Windows 0.8.17–0.8.21 可应用内升级到 0.8.22；0.8.15/0.8.16 仍需一次性救生包或手动覆盖到 0.8.17+
- Android 0.8.20 起可应用内升级（versionCode 80202）；0.8.19 及更早为 debug 签名，需备份数据 → 卸载旧版 → 重装（清数据）
- Harmony 0.8.20 起支持应用内检查/验签/下载及保存引导（versionCode 35）；当前 HAP 为调试签名 profile（仅登记调试设备 UDID 可安装，AppGallery 上架延后）
- 部分用户可能遇 360 拦截（HEUR/QVM 误报，包暂未代码签名；签名收口 R-20261218-008 维持待开发）

## 已知问题 / 未验项（如实披露）
- Harmony 阅读乱码修复 UNVERIFIED（0.8.23 hint 化复验）；Windows 拖拽多选批量移动自动化判据 UNVERIFIED（人工路径已验）
- 统计默认开启（可关闭）；Harmony 用例8 断点续传/强制更新态/断网负路径 NOT_RUN 口径延续

## 工程
- 三端同版本 0.8.22（Android versionCode 80202，鸿蒙 versionCode 35）
- 构建回执 docs/0.8.22-构建回执.md §9/§10；发布日志 docs/0.8.22-发布日志.md
- 三端脱敏三层 PASS；verify-version-sync 四处一致 0.8.22

## SHA-256
- Windows exe: %s
- Android arm64: %s
- Android armv7: %s
- Harmony HAP: %s""" % (
    shas["Jmail-0.8.22.exe"], shas["Jmail-0.8.22-cn-arm64.apk"],
    shas["Jmail-0.8.22-cn-armv7.apk"], shas["Jmail-0.8.22-harmony-signed.hap"])

target_commit = os.environ.get("JMAIL_TARGET_COMMIT") or TARGET_DEFAULT
if not target_commit:
    print("TARGET-COMMIT-MISSING（设 JMAIL_TARGET_COMMIT）")
    sys.exit(2)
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
    print("GH-RELEASE-FAIL", out[:400], err[:200])
    sys.exit(2)

if not rel.get("id"):
    rc, out, err = run(["curl", "-s", *proxy_prefix, "--max-time", "60", "-X", "POST", *GH_HEADERS,
                        "-d", json.dumps({"tag_name": TAG, "name": "Jmail 0.8.22", "body": BODY,
                                          "draft": False, "prerelease": False}),
                        f"{GH_API}/releases"])
    try:
        rel = json.loads(out)
    except Exception:
        print("GH-CREATE-FAIL", out[:400], err[:200])
        sys.exit(2)
rid, url = rel.get("id"), rel.get("upload_url", "").split("{")[0]
print(f"GH-RELEASE id={rid} html={rel.get('html_url')}")
if not rid:
    print("GH-RELEASE-FAIL", out[:400], err[:200])
    sys.exit(2)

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
    if not ok:
        fails += 1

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
                        "-d", f"access_token={gt_token}", "-d", f"tag_name={TAG}",
                        "-d", f"target_commitish={target_commit}", "-d", "name=Jmail 0.8.22",
                        "-d", f"body={BODY}",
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
    print("GITEE-RELEASE-FAIL", out[:400], err[:200])
    sys.exit(2)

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
    if not ok:
        fails += 1

print(f"RELEASE-RESULT={'PASS' if fails == 0 else 'FAIL'} fails={fails}")
sys.exit(0 if fails == 0 else 2)
