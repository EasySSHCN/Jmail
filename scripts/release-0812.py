#!/usr/bin/env python3
"""0.8.12 hotfix 双仓 Release 创建 + HAP 附件上传（token 注入式，零弹框）
GitHub api.github.com 直连；Gitee 直连。token 从 Windows 凭据管理器取，不落文档。"""
import base64, json, os, subprocess, sys

WS = r"B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail"
RELH = os.path.join(WS, "releases", "v0.8.12-harmony")
TAG = "v0.8.12"
NAME = "Jmail 0.8.12 hotfix（仅鸿蒙 · 应用锁修复）"
BODY = """Jmail 0.8.12 hotfix —— 仅鸿蒙（HarmonyOS）应用锁修复

## 修复（R-20261216-002）
- 成功码修复（根因）：官方 UserAuthResultCode.SUCCESS=12500000（旧代码按 0 判成功，真实成功被误判为失败并触发降级重试）
- 凭据检测权限：声明 ohos.permission.ACCESS_BIOMETRIC（修复已录入人脸/指纹仍误报「未录入」）
- 生命周期接线：AppLockGate 挂载 / 冷启与前后台接线 / 完整结果码映射 / 发起延迟与就绪日志
- 真机 c/d/e/f 全 PASS；单测 87/87 PASS

## 范围
- 仅 HarmonyOS：0.8.12（versionCode 25）
- Windows / Android 仍为 0.8.11；update/latest.json 保持 0.8.11 不动

## SHA-256
- Harmony HAP: 0008253ef7aee5cf8fdb4f8d5161a4681b8a83d0bb1c4e549c1ff33594a671c1（21,808,981 B）
"""
ATTACH = [(os.path.join(RELH, "Jmail-0.8.12-harmony-signed.hap"), "Jmail-0.8.12-harmony-signed.hap")]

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
fails = 0

# ---- GitHub ----
pair = base64.b64encode(f"{gh_user}:{gh_token}".encode()).decode()
gh_auth = ["-H", f"Authorization: Bearer {gh_token}"]
rc, out, err = run(["curl", "-s", *gh_auth, "-H", "Accept: application/vnd.github+json",
    f"https://api.github.com/repos/EasySSHCN/Jmail/releases/tags/{TAG}"])
rel = {}
try: rel = json.loads(out)
except Exception: rel = {}
if not rel.get("id"):
    rc, out, err = run(["curl", "-s", *gh_auth, "-H", "Accept: application/vnd.github+json", "-X", "POST",
        "-d", json.dumps({"tag_name": TAG, "name": NAME, "body": BODY, "draft": False, "prerelease": False}),
        "https://api.github.com/repos/EasySSHCN/Jmail/releases"])
    try: rel = json.loads(out)
    except Exception: rel = {}
if not rel.get("id"):
    print("GH-RELEASE-FAIL", out[:400], err[:200]); fails += 1
else:
    rid, url = rel.get("id"), rel.get("upload_url", "").split("{")[0]
    print(f"GH-RELEASE id={rid} html={rel.get('html_url')}")
    # 幂等：已有同名 asset 则跳过
    rc, out, err = run(["curl", "-s", *gh_auth, "-H", "Accept: application/vnd.github+json",
        f"https://api.github.com/repos/EasySSHCN/Jmail/releases/{rid}/assets"])
    existing = set()
    try:
        for a in json.loads(out): existing.add(a.get("name"))
    except Exception: pass
    for path, name in ATTACH:
        if name in existing:
            print(f"GH-ASSET {name}: EXISTS-OK"); continue
        rc, out, err = run(["curl", "-s", *gh_auth, "-X", "POST",
            "-H", f"Authorization: Bearer {gh_token}", "-H", "Content-Type: application/octet-stream",
            "--data-binary", f"@{path}", f"{url}?name={name}"])
        try:
            aj = json.loads(out)
        except Exception:
            aj = {}
        ok = isinstance(aj, dict) and aj.get("state") == "uploaded" and aj.get("name") == name
        print(f"GH-ASSET {name}: {'OK' if ok else 'FAIL ' + out[:200]}")
        if not ok: fails += 1

# ---- Gitee ----
rc, out, err = run(["curl", "-s", f"https://gitee.com/api/v5/repos/easyssh/Jmail/releases/tags/{TAG}"])
grel = {}
try: grel = json.loads(out)
except Exception: grel = {}
if not isinstance(grel, dict): grel = {}
if not grel.get("id"):
    rc, out, err = run(["curl", "-s", "-X", "POST",
        "-d", f"access_token={gt_token}", "-d", f"tag_name={TAG}", "-d", "target_commitish=0d390e1791ffcb41a0d361754297eee5e996eadb", "-d", f"name={NAME}", "-d", f"body={BODY}",
        "https://gitee.com/api/v5/repos/easyssh/Jmail/releases"])
    try: grel = json.loads(out)
    except Exception: grel = {}
if not grel.get("id"):
    print("GITEE-RELEASE-FAIL", out[:400], err[:200]); fails += 1
else:
    gid = grel.get("id")
    print(f"GITEE-RELEASE id={gid} html={grel.get('html_url')}")
    for path, name in ATTACH:
        rc, out, err = run(["curl", "-s", "-X", "POST",
            "-F", f"access_token={gt_token}", "-F", f"file=@{path}",
            f"https://gitee.com/api/v5/repos/easyssh/Jmail/releases/{gid}/attach_files"])
        ok = "browser_download_url" in out
        if not ok and "已经存在" in out:
            ok = True
        if not ok:
            try:
                aj = json.loads(out)
                ok = isinstance(aj, dict) and aj.get("name") == name
            except Exception:
                pass
        print(f"GITEE-ASSET {name}: {'OK' if ok else 'FAIL ' + out[:200]}")
        if not ok: fails += 1

print(f"RELEASE-RESULT={'PASS' if fails == 0 else 'FAIL'} fails={fails}")
sys.exit(0 if fails == 0 else 2)
