#!/usr/bin/env python3
"""0.8.18 双仓 Release 创建 + 附件上传（token 注入式，零弹框）
GitHub 先直连，失败再用 fleet-us SOCKS 127.0.0.1:1080；Gitee 直连。
token 从 Windows 凭据管理器取（git credential fill），仅内存使用不落盘不打印。"""
import json, os, subprocess, sys, hashlib

WS = r"B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail"
REL = os.path.join(WS, "releases", "v0.8.18")
RELH = os.path.join(WS, "releases", "v0.8.18-harmony")
TAG = "v0.8.18"
ATTACH = [
    (os.path.join(REL, "Jmail-0.8.18.exe"), "Jmail-0.8.18.exe"),
    (os.path.join(REL, "Jmail-0.8.18-cn-arm64.apk"), "Jmail-0.8.18-cn-arm64.apk"),
    (os.path.join(REL, "Jmail-0.8.18-cn-armv7.apk"), "Jmail-0.8.18-cn-armv7.apk"),
    (os.path.join(RELH, "Jmail-0.8.18-harmony-signed.hap"), "Jmail-0.8.18-harmony-signed.hap"),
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

shas = {name: sha256(path) for path, name in ATTACH}
BODY = """Jmail 0.8.18 三端对齐加固版

## 修复与加固
- 存量 base64 正文启动离线迁移（R-20261219-002）：升级后首次打开即在本地修复旧邮件 base64 正文乱码，不依赖网络、不点收取也生效；幂等并重算摘要/FTS
- 独立进程 updater 结构加固（R-20261219-003 记录）：下载/替换/校验/回滚下沉独立进程 deferred updater；SHA-256 为主判据 + 磁盘版本校验 + boot-ok 健康确认；新版启动失败自动回滚；旧进程不再对自身路径做 PE 版本判定
- 升级链 single-instance 时序修复（R-20261219-004）：升级拉起的新进程不再被误判为第二实例；等待旧进程互斥量释放后注册，超时仍保新进程存活；数据库 busy/日志锁短暂重试
- jmail.old.exe 清理退避重试（R-20261219-006）：清理失败按退避重试，仍失败留待下次启动继续清理

## 升级须知
- 0.8.17 用户可应用内自动升级到 0.8.18（本次走 legacy updater 兼容链并已实测通过：0.8.17→0.8.18 升级/启动/单实例/old 清理全 PASS）；全新独立进程 updater 链将随 0.8.19 首次验证
- 0.8.15 / 0.8.16 用户仍需一次性救生包或手动覆盖到 0.8.17+；之后恢复应用内自动升级
- 部分用户可能遇 360 等安全软件拦截（HEUR/QVM 误报；安装包暂未代码签名，正在申诉）——请选择允许/加入信任区或稍后再试

## 工程
- 三端同版本 0.8.18（Android versionCode 80180，鸿蒙 versionCode 31）
- 构建树 = ba7f2d289acfe4935cc84baf63e0aede3d22dbdc 干净树（release-0.8.18；不含 0.8.19 分隔栏与 hero 代码）
- 三端构建产物脱敏三层全 PASS

## SHA-256
- Windows exe: %s
- Android arm64: %s
- Android armv7: %s
- Harmony HAP: %s""" % (shas["Jmail-0.8.18.exe"], shas["Jmail-0.8.18-cn-arm64.apk"],
                        shas["Jmail-0.8.18-cn-armv7.apk"], shas["Jmail-0.8.18-harmony-signed.hap"])

target_commit = os.environ.get("JMAIL_TARGET_COMMIT") or "ba7f2d289acfe4935cc84baf63e0aede3d22dbdc"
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
        "-d", json.dumps({"tag_name": TAG, "name": "Jmail 0.8.18", "body": BODY, "draft": False, "prerelease": False}),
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
        "-d", "name=Jmail 0.8.18", "-d", f"body={BODY}",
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
