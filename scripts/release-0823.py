#!/usr/bin/env python3
"""Jmail 0.8.23 双仓 Release 创建（新 tag v0.8.23）+ 4 附件上传 + 回读（token 内存使用，不落盘不打印）。
GitHub 先直连，失败再用 SOCKS 127.0.0.1:1080；Gitee 直连。
tag 必须已推送到远端（JMAIL_TARGET_COMMIT 或已存在 tag）；本脚本不创建/不 push tag。
适配自 scripts/release-0822.py（0.8.22 初版）与 evidence/release-0822/go-0822-v5/release-0822-v5.py（回读口径）。
"""
import hashlib
import json
import os
import subprocess
import sys

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REL = os.path.join(REPO, "releases", "v0.8.23")
EVID = os.path.join(REPO, "evidence", "release-0823", "go-0823")
TAG = "v0.8.23"
TARGET_DEFAULT = os.environ.get("JMAIL_TARGET_COMMIT") or ""
ATTACH = [
    (os.path.join(REL, "Jmail-0.8.23.exe"), "Jmail-0.8.23.exe"),
    (os.path.join(REL, "Jmail-0.8.23-cn-arm64.apk"), "Jmail-0.8.23-cn-arm64.apk"),
    (os.path.join(REL, "Jmail-0.8.23-cn-armv7.apk"), "Jmail-0.8.23-cn-armv7.apk"),
    (os.path.join(REL, "Jmail-0.8.23-harmony-signed.hap"), "Jmail-0.8.23-harmony-signed.hap"),
]
EXPECTED = {
    "Jmail-0.8.23.exe": (21494272, "ebaa1c34b5ef6ef5cfce9aa87b6ac0cfdfee49aada3a4f229ac347b4be6a7c8b"),
    "Jmail-0.8.23-cn-arm64.apk": (26285571, "ea6137aaf0d24d6b2460f3ea7e13d82ce28fe09c90a0e6ad1c792dd6cb7aed4f"),
    "Jmail-0.8.23-cn-armv7.apk": (20832977, "5734ce4a1433fdb0949fca6879bbf5bae944d972a6d96739a444d41c18b87999"),
    "Jmail-0.8.23-harmony-signed.hap": (22516125, "9bd056751f0d5066866eebd156be58df1f450b2f1c1a4c91574128b7f6893788"),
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
BODY = """Jmail 0.8.23 定向修复批（0.8.22 之后：清理诊断埋点 + 加密选择器 + SMTP hint + 继承 v5 移动修复）

## 桌面端
- 清理 0.8.22 v5 诊断埋点（移除 [diag] toast、debug-move.log 文件日志及 diag_move_log 命令/IPC；旧 debug-move.log 不自动删除）
- 继承 0.8.22 v4-r2/v5 移动三路径修复：多选右键转移优先级（多选集 >1 时集合优先）、拖拽移动 disable_drag_drop_handler、吞错点显式错误 toast、无 COPYUID 服务器 SEARCH 精确定位 new_uid 与撞键降级本地重同步
- 0.8.23 清理后的 exe 须经 Windows 测试机 高频冒烟 10 条复验三路径（0.8.22 v5 证据不替代本版构建证据）

## 鸿蒙端
- 其他 IMAP/SMTP 新增加密方式选择器（SSL/TLS 默认 / 无加密明文，R-20261223-004）；SMTP 端口随加密档 hint 化（993/143、465/25）；其他 IMAP 端口 hint 保留
- C3 复验 PASS（鸿蒙真机 C3-W6，12 行正文判据：逐行分离/1.6× 行距/无叠字乱码；证据 evidence/ch-b-smoke-0822/c3-w6/RESULT.txt）；聚合展开/HTML 邮件/暗色主题同窗取证 NOT_RUN（池 R-20261221-002 / R-20261221-009）；加密选择器底色 UNVERIFIED

## Android
- 随 0.8.23 重建打包（versionCode 80203），无独立功能变更

## 升级须知
- Windows 0.8.17–0.8.22 可应用内升级到 0.8.23；0.8.15/0.8.16 仍需救生包或手动覆盖
- Android 0.8.20 起可应用内升级（versionCode 80203）；Harmony 0.8.20 起支持应用内检查/验签/下载及保存引导（versionCode 36，仍为调试签名 profile，仅登记 UDID 可安装，AppGallery 延后）
- 部分用户可能遇 360 拦截（HEUR/QVM 误报，包暂未代码签名；签名收口池 R-20261218-008 维持待开发）

## 已知问题 / 未验项（如实披露）
- C3 复验 PASS（12 行正文判据）；聚合展开/HTML/暗色同窗 NOT_RUN；选择器底色 UNVERIFIED；签名收口待证书；360 表述保留
- 撤销 0.8.22 迭代记录中 Windows 多选/拖拽批量移动自动化判据 UNVERIFIED 的旧口径（v5 真实交互复测三路径 PASS；本版仍须 Windows 测试机 冒烟复验）

## 工程
- 三端同版本 0.8.23（Android versionCode 80203，鸿蒙 versionCode 36）
- 构建回执 docs/0.8.23-构建回执.md；发布执行清单 docs/0.8.23-发布执行清单.md；发布日志 docs/0.8.23-发布日志.md
- 三端脱敏三层 PASS；verify-version-sync 四处一致 0.8.23

## SHA-256
- Windows exe: %s
- Android arm64: %s
- Android armv7: %s
- Harmony HAP: %s""" % (
    shas["Jmail-0.8.23.exe"], shas["Jmail-0.8.23-cn-arm64.apk"],
    shas["Jmail-0.8.23-cn-armv7.apk"], shas["Jmail-0.8.23-harmony-signed.hap"])

target_commit = os.environ.get("JMAIL_TARGET_COMMIT") or TARGET_DEFAULT
print("TARGET_COMMIT=", target_commit or "(empty; only new Gitee release needs it)")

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
                        "-d", json.dumps({"tag_name": TAG, "name": "Jmail 0.8.23", "body": BODY,
                                          "draft": False, "prerelease": False}),
                        f"{GH_API}/releases"])
    try:
        rel = json.loads(out)
    except Exception:
        print("GH-CREATE-FAIL", out[:400], err[:200])
        sys.exit(2)
rid = rel.get("id")
url = (rel.get("upload_url") or "").split("{")[0]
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
    if not target_commit:
        print("TARGET-COMMIT-MISSING（Gitee 新建 Release 需设 JMAIL_TARGET_COMMIT 为已推送 tag 指向的 commit）")
        sys.exit(2)
    rc, out, err = run(["curl", "-s", "--max-time", "60", "-X", "POST",
                        "-d", f"access_token={gt_token}", "-d", f"tag_name={TAG}",
                        "-d", f"target_commitish={target_commit}", "-d", "name=Jmail 0.8.23",
                        "--data-urlencode", f"body={BODY}",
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

# ---- 回读 4/4：GitHub asset digest + Gitee 直下 sha ----
rc, out, err = run(["curl", "-s", "--max-time", "60", *GH_HEADERS, f"{GH_API}/releases/tags/{TAG}"])
try:
    rel2 = json.loads(out)
except Exception:
    rc, out, err = run(["curl", "-s", "--max-time", "60", *PROXY, *GH_HEADERS, f"{GH_API}/releases/tags/{TAG}"])
    rel2 = json.loads(out)
by2 = {a["name"]: a for a in rel2.get("assets", [])}
gh_ok = 0
for name, (n, s) in EXPECTED.items():
    a = by2.get(name)
    if not a:
        print(f"GH-ASSET-VERIFY FAIL {name} ABSENT")
        fails += 1
        continue
    good = a.get("size") == n and a.get("digest", "").endswith(s)
    print(f"GH-ASSET-VERIFY {'PASS' if good else 'FAIL'} {name} size={a.get('size')} digest={a.get('digest', '')[:24]}")
    gh_ok += good
    if not good:
        fails += 1
print(f"GH-ASSET-READBACK {gh_ok}/4")

os.makedirs(EVID, exist_ok=True)
gt_ok = 0
for name, (n, s) in EXPECTED.items():
    url2 = f"https://gitee.com/easyssh/Jmail/releases/download/{TAG}/{name}"
    tmp = os.path.join(EVID, "_dl-gt.tmp")
    rc, out, err = run(["curl", "-sL", "--max-time", "900", "-o", tmp, url2])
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

print(f"RELEASE-0823-RESULT={'PASS' if fails == 0 else 'FAIL'} fails={fails}")
sys.exit(0 if fails == 0 else 2)
