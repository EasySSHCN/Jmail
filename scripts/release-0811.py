#!/usr/bin/env python3
"""0.8.11 双仓 Release 创建 + 附件上传（token 注入式，零弹框）
GitHub 走 fleet socks（curl --socks5-hostname 127.0.0.1:1080）；Gitee 直连。
token 从 Windows 凭据管理器取，不落文档。"""
import base64, json, os, subprocess, sys

WS = r"<USERPROFILE>/<USER>\Documents\<WORKSPACE_ROOT>\<WORKSPACE>\Jmail"
REL = os.path.join(WS, "releases", "v0.8.11")
RELH = os.path.join(WS, "releases", "v0.8.11-harmony")
TAG = "v0.8.11"
BODY = "Jmail 0.8.11 三端对齐发布\n\n## 修复（联测缺陷 用例1–用例4）\n- 收件箱侧栏系统文件夹重复渲染去重（R-20261215-005）\n- 长纯文本正文叠字乱码修复（R-20261215-006）\n- 导出 MBOX/EML 可用 + SAF 授权持久化 + 报错本地化（R-20261215-007）\n- 应用锁无生物凭据可行引导（R-20261215-008）\n- 更新横幅交互修正：点击升级 + 横幅内进度条（R-20261214-008）\n\n## 安全 / 工程\n- Android/鸿蒙 debug 私网 TLS 例外（release 恒关闭）\n- 三端构建产物脱敏三层全 PASS\n\n## SHA-256\n- Windows exe: 597a8df8869f0789cc246f030979c1313754b0b8e6f88d1addf82dbaaac637b9\n- Android arm64: 57ff669270abb636acb4d9a0c3491ffd2bb12cbb6803f0b48f75fed3bddcc257\n- Android armv7: 7cc07816e0c18704be955339d003d6af38741bd2f0585f477f731f4772f36902\n- Harmony HAP: 4defa3776980efdcd6da1400c0b086232af7513ee23434689a145e75fa931cc7"
ATTACH = [
    (os.path.join(REL, "Jmail-0.8.11.exe"), "Jmail-0.8.11.exe"),
    (os.path.join(REL, "Jmail-0.8.11-cn-arm64.apk"), "Jmail-0.8.11-cn-arm64.apk"),
    (os.path.join(REL, "Jmail-0.8.11-cn-armv7.apk"), "Jmail-0.8.11-cn-armv7.apk"),
    (os.path.join(RELH, "Jmail-0.8.11-harmony-signed.hap"), "Jmail-0.8.11-harmony-signed.hap"),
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
gh_b64 = base64.b64encode(f"{gh_user}:{gh_token}".encode()).decode()

# ---- GitHub ----
gh_proxy = ["--socks5-hostname", "127.0.0.1:1080"]
# 幂等：先查已有 release
rc, out, err = run(["curl", "-s", *gh_proxy,
    "-H", f"Authorization: Bearer {gh_token}", "-H", "Accept: application/vnd.github+json",
    "https://api.github.com/repos/EasySSHCN/Jmail/releases/tags/v0.8.11"])
rel = {}
try:
    rel = json.loads(out)
except Exception:
    rel = {}
if not rel.get("id"):
    rc, out, err = run(["curl", "-s", *gh_proxy, "-X", "POST",
        "-H", f"Authorization: Bearer {gh_token}", "-H", "Accept: application/vnd.github+json",
        "-d", json.dumps({"tag_name": TAG, "name": "Jmail 0.8.11", "body": BODY, "draft": False, "prerelease": False}),
        "https://api.github.com/repos/EasySSHCN/Jmail/releases"])
    try:
        rel = json.loads(out)
    except Exception:
        rel = {}
try:
    rel = json.loads(out)
    rid, url = rel.get("id"), rel.get("upload_url", "").split("{")[0]
    print(f"GH-RELEASE id={rid} html={rel.get('html_url')}")
except Exception:
    print("GH-RELEASE-FAIL", out[:400], err[:200]); sys.exit(2)

fails = 0
for path, name in ATTACH:
    rc, out, err = run(["curl", "-s", *gh_proxy, "-X", "POST",
        "-H", f"Authorization: Bearer {gh_token}", "-H", "Content-Type: application/octet-stream",
        "--data-binary", f"@{path}",
        f"{url}?name={name}"])
    ok = '"state": "uploaded"' in out
    print(f"GH-ASSET {name}: {'OK' if ok else 'FAIL ' + out[:200]}")
    if not ok: fails += 1

# ---- Gitee ----
# 幂等：查已有 release 列表
rc, out, err = run(["curl", "-s",
    f"https://gitee.com/api/v5/repos/easyssh/Jmail/releases/tags/{TAG}"])
grel = {}
try:
    grel = json.loads(out)
except Exception:
    grel = {}
if not grel.get("id"):
    rc, out, err = run(["curl", "-s", "-X", "POST",
        "-d", f"access_token={gt_token}", "-d", f"tag_name={TAG}", "-d", "name=Jmail 0.8.11", "-d", f"body={BODY}",
        "https://gitee.com/api/v5/repos/easyssh/Jmail/releases"])
    try:
        grel = json.loads(out)
    except Exception:
        grel = {}
try:
    grel = json.loads(out)
    gid = grel.get("id")
    print(f"GITEE-RELEASE id={gid} html={grel.get('html_url')}")
except Exception:
    print("GITEE-RELEASE-FAIL", out[:400], err[:200]); sys.exit(2)

for path, name in ATTACH:
    rc, out, err = run(["curl", "-s", "-X", "POST",
        "-F", f"access_token={gt_token}", "-F", f"file=@{path}",
        f"https://gitee.com/api/v5/repos/easyssh/Jmail/releases/{gid}/attach_files"])
    ok = "browser_download_url" in out
    print(f"GITEE-ASSET {name}: {'OK' if ok else 'FAIL ' + out[:200]}")
    if not ok: fails += 1

print(f"RELEASE-RESULT={'PASS' if fails == 0 else 'FAIL'} fails={fails}")
