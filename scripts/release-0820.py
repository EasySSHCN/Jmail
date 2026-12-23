#!/usr/bin/env python3
"""Jmail 0.8.20 双仓 Release 创建 + 4 附件上传（token 内存使用，不落盘不打印）。
GitHub 先直连，失败再用 SOCKS 127.0.0.1:1080；Gitee 直连。
tag 必须已指向 M'=d3e265c3385630637d4e6e7ececffcdddb95ffce；本脚本不创建 tag、不 push。
"""
import hashlib
import json
import os
import subprocess
import sys

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REL = os.path.join(REPO, "releases", "v0.8.20")
RELH = os.path.join(REPO, "releases", "v0.8.20-harmony")
TAG = "v0.8.20"
TARGET_DEFAULT = "d3e265c3385630637d4e6e7ececffcdddb95ffce"
ATTACH = [
    (os.path.join(REL, "Jmail-0.8.20.exe"), "Jmail-0.8.20.exe"),
    (os.path.join(REL, "Jmail-0.8.20-cn-arm64.apk"), "Jmail-0.8.20-cn-arm64.apk"),
    (os.path.join(REL, "Jmail-0.8.20-cn-armv7.apk"), "Jmail-0.8.20-cn-armv7.apk"),
    (os.path.join(RELH, "Jmail-0.8.20-harmony-signed.hap"), "Jmail-0.8.20-harmony-signed.hap"),
]
EXPECTED = {
    "Jmail-0.8.20.exe": (21270016, "62c7df21a6a5220873daaffb4b33f3ffaede22eb16e4b98c75c5f0a1b1028015"),
    "Jmail-0.8.20-cn-arm64.apk": (26149271, "db11b228ddf1eaa104eba874dad889085d5fdea8c895e0bc6ccac124b8589bc6"),
    "Jmail-0.8.20-cn-armv7.apk": (20745829, "951eec230ae134fb49a2d89379bb0620af81d8f461a4771fe54339258db3b208"),
    "Jmail-0.8.20-harmony-signed.hap": (22209542, "55cd882f57eed45e757e9baac660768e0e4bad6763bcde7300192c0525e46c0c"),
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
BODY = """Jmail 0.8.20 三端对齐版（桌面修复 + 移动 OTA）

## 桌面
- 延续 0.8.19 体验修复：分隔栏拖动只重分配相邻两栏（R-20261219-005）、纯文本邮件不显示「显示图片」按钮/无用说明（R-20261219-008）、隐私阻断文案改人话（R-20261219-009）、退出 ghost tray 修复（R-20261219-010）
- 独立进程 updater、single-instance 升级时序与 jmail.old.exe 清理加固

## 移动端 OTA（M1–M3b）
- Android：应用内检查/验签/下载，系统确认后安装；0.8.19 及更早为 debug 签名，0.8.20 起切 release 证书（包名相同、证书不同），需备份数据 → 卸载旧版 → 重装（清数据）
- Harmony：应用内检查/验签/下载（暂停/恢复/取消/重试/Range 续传）→ SHA-256/大小/HAP module 校验 → 系统文件选择器保存 → 安装引导（不做应用内直接安装）
- 当前 Harmony 0.8.20 HAP 为调试签名 profile（仅 2 个登记调试设备 UDID 可安装；非登记设备/普通用户无法本地安装，系统文件管理/系统确认不能绕过 UDID 白名单）；AppGallery 上架延后

## 升级须知（按平台）
- Windows 0.8.17 / 0.8.18 / 0.8.19 可应用内升级到 0.8.20（N-1/N-2 已实测）；0.8.15 / 0.8.16 仍需一次性救生包或手动覆盖到 0.8.17+
- Android 0.8.19 及更早：备份 → 卸载旧版 → 重装 0.8.20（清数据）；0.8.20 起可复用 release 证书应用内升级
- Harmony 0.8.19 及更早无 OTA 逻辑，须从官网下载/手动安装；0.8.20 起支持应用内下载 + 保存 + 引导
- 部分用户可能遇 360 拦截（HEUR/QVM 误报，包暂未代码签名，申诉中）

## 已知问题 / 未验项（如实披露）
- Harmony 用例8 断点续传 NOT_RUN；强制更新态 NOT_RUN；断网负路径 NOT_RUN；保存后「去安装」best-effort 不记安装成功
- Windows 测试机 失败态 WM_CLOSE 20s NOTE/UNVERIFIED；SWAP_VERIFY_FAILED 回滚路径 NOT_RUN（SHA_MISMATCH 失败路径已验）

## 工程
- 三端同版本 0.8.20（Android versionCode 80200，鸿蒙 versionCode 33）
- 构建树 M'=d3e265c3385630637d4e6e7ececffcdddb95ffce；tag v0.8.20=M'
- Windows 全量测试 64 套件 545 passed / 0 failed / 2 ignored；最终四产物脱敏/内容绑定/验签复核完成
- Android 测试基线为同载荷重签件（451/451 条目一致、同证书，仅签名块差异）；整包 EasySSH 命中为 MIT 版权行白名单，非脱敏残留

## SHA-256
- Windows exe: %s
- Android arm64: %s
- Android armv7: %s
- Harmony HAP: %s""" % (
    shas["Jmail-0.8.20.exe"], shas["Jmail-0.8.20-cn-arm64.apk"],
    shas["Jmail-0.8.20-cn-armv7.apk"], shas["Jmail-0.8.20-harmony-signed.hap"])

target_commit = os.environ.get("JMAIL_TARGET_COMMIT") or TARGET_DEFAULT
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
                        "-d", json.dumps({"tag_name": TAG, "name": "Jmail 0.8.20", "body": BODY,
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
                        "-d", f"target_commitish={target_commit}", "-d", "name=Jmail 0.8.20",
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
