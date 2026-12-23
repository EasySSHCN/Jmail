#!/usr/bin/env python3
"""Jmail 0.8.21 双仓 Release 创建 + 4 附件上传（token 内存使用，不落盘不打印）。
GitHub 先直连，失败再用 SOCKS 127.0.0.1:1080；Gitee 直连。
tag 必须已指向 C′=5db59e097119aa8a1cfd4845fbd5b64d4da7a636；本脚本不创建 tag、不 push。
"""
import hashlib
import json
import os
import subprocess
import sys

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REL = os.path.join(REPO, "releases", "v0.8.21")
TAG = "v0.8.21"
TARGET_DEFAULT = "5db59e097119aa8a1cfd4845fbd5b64d4da7a636"
ATTACH = [
    (os.path.join(REL, "Jmail-0.8.21.exe"), "Jmail-0.8.21.exe"),
    (os.path.join(REL, "Jmail-0.8.21-cn-arm64.apk"), "Jmail-0.8.21-cn-arm64.apk"),
    (os.path.join(REL, "Jmail-0.8.21-cn-armv7.apk"), "Jmail-0.8.21-cn-armv7.apk"),
    (os.path.join(REL, "Jmail-0.8.21-harmony-signed.hap"), "Jmail-0.8.21-harmony-signed.hap"),
]
EXPECTED = {
    "Jmail-0.8.21.exe": (21274112, "a9878440e8abc9a8ffe3bb5591d48855dcd2f3c8d03eeebc0a03628f5ccac25f"),
    "Jmail-0.8.21-cn-arm64.apk": (26165659, "699b8cfa02a298ea20f6efa1b2e10a9ab1ce583a8fc7a6cfcc5b413346f05f6e"),
    "Jmail-0.8.21-cn-armv7.apk": (20745833, "58a1974a1ee333ff0c2e091cc21a1dd02af1b8bf6d7103e03824a3f37a090a59"),
    "Jmail-0.8.21-harmony-signed.hap": (22216753, "ed99ce8458f424fc07e98f53dc91f111112879f834029aa2291ad02f90b4a77f"),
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
BODY = """Jmail 0.8.21 hotfix（仅 P0，池 R-20261220-007）

## 桌面 / 移动端（P0）
- IMAP 大 literal 进度型空闲超时修复：首字节与 chunk 间空闲 3s（每收到数据重置）、总预算 max(60s, n/256KiB/s) 封顶 600s、声明上限 256MiB（超限先拒绝）、64KiB 流式追加、控制行 30s 空闲、取消旗标；28.9MB 级大邮件在慢网不再被误杀「字面量读取超时」
- 单文件夹同步失败不再拖垮整账户：单夹失败自动重连重试一次，仍失败该夹标记未同步可重试，本轮任一夹成功即部分成功（folders_failed=N）；鸿蒙添加账号向导不再因 Sent/Drafts 失败停在「添加账号失败」
- 顺带修复中文 Subject 头行的字节切片 panic

## 升级须知（按平台）
- Windows 0.8.17–0.8.20 可应用内升级到 0.8.21（N-1/N-2 升级回归已实测，坏 SHA 回滚已验）；0.8.15/0.8.16 仍需一次性救生包或手动覆盖到 0.8.17+
- Android 0.8.20 起可应用内升级；0.8.19 及更早为 debug 签名，需备份数据 → 卸载旧版 → 重装（清数据）
- Harmony 0.8.20 起支持应用内检查/验签/下载及保存引导；当前 HAP 为调试签名 profile（仅 2 个登记调试设备 UDID 可安装，AppGallery 上架延后）
- 部分用户可能遇 360 拦截（HEUR/QVM 误报，包暂未代码签名）

## 已知问题 / 未验项（如实披露）
- Harmony 用例8 断点续传 NOT_RUN；强制更新态 NOT_RUN；断网负路径 NOT_RUN；保存后「去安装」best-effort 不记安装成功
- Windows 测试机 失败态 WM_CLOSE 20s NOTE/UNVERIFIED；SWAP_VERIFY_FAILED 回滚路径 NOT_RUN（SHA_MISMATCH 失败路径已验）
- 鸿蒙真机 P0 UI 整链 BLOCKED/NETWORK（公网 TLS mock 带宽受限，不伪 PASS）；P0 证据 = core 单测/集成 + Windows 测试机 Windows 同 core 端到端
- Windows 三项需求（发件人列字重 / VIP 金色徽章 / 拖拽多选批量移动）顺延 0.8.22

## 工程
- 三端同版本 0.8.21（Android versionCode 80201，鸿蒙 versionCode 34）
- 构建树 C′=5db59e097119aa8a1cfd4845fbd5b64d4da7a636；tag v0.8.21=C′
- cargo 全绿（jmail-protocol 101+1 / jmail-mail 71+3 / jmail-sync 63 / jmail-api 60+6+1）；三端脱敏三层 PASS

## SHA-256
- Windows exe: %s
- Android arm64: %s
- Android armv7: %s
- Harmony HAP: %s""" % (
    shas["Jmail-0.8.21.exe"], shas["Jmail-0.8.21-cn-arm64.apk"],
    shas["Jmail-0.8.21-cn-armv7.apk"], shas["Jmail-0.8.21-harmony-signed.hap"])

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
                        "-d", json.dumps({"tag_name": TAG, "name": "Jmail 0.8.21", "body": BODY,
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
                        "-d", f"target_commitish={target_commit}", "-d", "name=Jmail 0.8.21",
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
