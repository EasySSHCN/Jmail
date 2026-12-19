#!/usr/bin/env python3
"""0.8.19 双仓 Release 创建 + 附件上传（token 注入式，零弹框）
GitHub 先直连，失败再用 fleet-us SOCKS 127.0.0.1:1080；Gitee 直连。
token 从 Windows 凭据管理器取（git credential fill），仅内存使用不落盘不打印。"""
import json, os, subprocess, sys, hashlib

WS = r"B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail"
REL = os.path.join(WS, "releases", "v0.8.19")
RELH = os.path.join(WS, "releases", "v0.8.19-harmony")
TAG = "v0.8.19"
ATTACH = [
    (os.path.join(REL, "Jmail-0.8.19.exe"), "Jmail-0.8.19.exe"),
    (os.path.join(REL, "Jmail-0.8.19-cn-arm64.apk"), "Jmail-0.8.19-cn-arm64.apk"),
    (os.path.join(REL, "Jmail-0.8.19-cn-armv7.apk"), "Jmail-0.8.19-cn-armv7.apk"),
    (os.path.join(RELH, "Jmail-0.8.19-harmony-signed.hap"), "Jmail-0.8.19-harmony-signed.hap"),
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
BODY = """Jmail 0.8.19 三端对齐修复版

## 修复
- 分隔栏拖动只重分配相邻两栏（R-20261219-005）：列表列分隔线（from/time/size）拖动时只重分配相邻两列、其余列宽保持不变；主三栏（sidebar↔list、list↔reader）与底部预览分隔线同样只动相邻两栏
- 各分隔线独立持久化：ui-config 持久化 sidebarWidth / readerWidth / readerHeight / threadColWidths，重启、切账号、窗口缩放后保持；侧栏收起/展开正常
- 纯文本邮件不再显示「显示图片」按钮或无用说明（R-20261219-008）
- 远程内容隐私阻断文案改为通俗提示并移除条款编号（R-20261219-009）
- 修复 Windows 退出后托盘图标残留 ghost tray（R-20261219-010）
- CSP 允许 http://jmail-img.localhost，点击「显示图片」后远程图片经本地代理正常加载

## 升级须知
- 0.8.18 用户可应用内自动升级到 0.8.19（0.8.18→0.8.19 新独立进程 updater 链首验 PASS：UPDATER_START → SWAP_VERIFY_OK → SWAP_OK → LAUNCH_OK → UPGRADED_BOOT → BOOT_ACK → HEALTH_OK → COMPLETE_OK → OLD_CLEANED → UPDATER_DONE）
- 0.8.17 用户可先应用内自动升级到 0.8.18（legacy updater 兼容链已验），再升级到 0.8.19
- 0.8.15 / 0.8.16 用户仍需一次性救生包或手动覆盖到 0.8.17+；之后恢复应用内自动升级
- 部分用户可能遇 360 等安全软件拦截（HEUR/QVM 误报；安装包暂未代码签名，正在申诉）——请选择允许/加入信任区或稍后再试

## 工程
- 三端同版本 0.8.19（Android versionCode 80190，鸿蒙 versionCode 32）
- 构建树 = Z=1a79fa4abb8c8b42a117b68553ef3cdecf7d9e94 干净树（含 0.8.18 全部修复 + bump 0.8.19 + lock + R-005 分隔栏 6 文件 + 三反馈 9 文件 + CSP tauri.conf；不含 hero_seed/hero bin）
- Windows 全量测试 64 套件 536 passed / 0 failed / 2 ignored；三端构建产物脱敏三层全 PASS

## SHA-256
- Windows exe: %s
- Android arm64: %s
- Android armv7: %s
- Harmony HAP: %s""" % (shas["Jmail-0.8.19.exe"], shas["Jmail-0.8.19-cn-arm64.apk"],
                        shas["Jmail-0.8.19-cn-armv7.apk"], shas["Jmail-0.8.19-harmony-signed.hap"])

target_commit = os.environ.get("JMAIL_TARGET_COMMIT") or "1a79fa4abb8c8b42a117b68553ef3cdecf7d9e94"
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
        "-d", json.dumps({"tag_name": TAG, "name": "Jmail 0.8.19", "body": BODY, "draft": False, "prerelease": False}),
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
        "-d", "name=Jmail 0.8.19", "-d", f"body={BODY}",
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
