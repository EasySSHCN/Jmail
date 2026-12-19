#!/usr/bin/env python3
"""0.8.18 发布 S4 上线（release-0818 2026-12-19）
纪律：逐件 .bak-0818-<ts> 备份 → sftp 上传 .tmp-0818 → 原子 mv → chown www:www → chmod 644 → 远端 sha256 回读比对。
红线：nginx、revoke.json、Jmail-Upgrade-Fix.cmd、token.php/file.php/dl-token.js 零触碰；latest.json 走唯一签名路径后原样上传。
纳入：四产物、SHA256SUMS、latest.json、latest-harmony.json、i18n.js、8 页面、hero 8 资产（已在线上，随本次提交）。
"""
import hashlib, os, sys, time
import paramiko

HOST, PORT, USER = "198.2.231.95", 22, "root"
KEY = r"P:\Program Files (x86)\EasySSH\keys\id_ed25519_easyssh"
ROOT = "/www/wwwroot/jmail.cn"
WS = r"B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail"
EVID = os.path.join(WS, "evidence", "release-0818")

FILES = [
    ("releases/v0.8.18", "Jmail-0.8.18.exe", "downloads"),
    ("releases/v0.8.18", "Jmail-0.8.18-cn-arm64.apk", "downloads"),
    ("releases/v0.8.18", "Jmail-0.8.18-cn-armv7.apk", "downloads"),
    ("releases/v0.8.18-harmony", "Jmail-0.8.18-harmony-signed.hap", "downloads"),
    ("website/downloads", "SHA256SUMS", "downloads"),
    ("website/update", "latest.json", "update"),
    ("website/update", "latest-harmony.json", "update"),
    ("website/assets", "i18n.js", "assets"),
    ("website/assets", "hero-home-dark@1x.gif", "assets"),
    ("website/assets", "hero-home-dark@1x.webp", "assets"),
    ("website/assets", "hero-home-dark@2x.gif", "assets"),
    ("website/assets", "hero-home-dark@2x.webp", "assets"),
    ("website/assets", "hero-home-light@1x.gif", "assets"),
    ("website/assets", "hero-home-light@1x.webp", "assets"),
    ("website/assets", "hero-home-light@2x.gif", "assets"),
    ("website/assets", "hero-home-light@2x.webp", "assets"),
    ("website", "download.html", ""),
    ("website", "changelog.html", ""),
    ("website", "index.html", ""),
    ("website", "manual.html", ""),
    ("website", "docs.html", ""),
    ("website", "features.html", ""),
    ("website", "compare.html", ""),
    ("website", "contributing.html", ""),
]

def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()

def main():
    os.makedirs(EVID, exist_ok=True)
    ts = time.strftime("%Y%m%d%H%M%S")
    ev = open(os.path.join(EVID, f"deploy-0818-{ts}.log"), "w", encoding="utf-8")
    def log(line):
        print(line); ev.write(line + "\n"); ev.flush()

    c = paramiko.SSHClient()
    c.set_missing_host_key_policy(paramiko.AutoAddPolicy())
    c.connect(HOST, port=PORT, username=USER, key_filename=KEY, timeout=30, banner_timeout=30, auth_timeout=30)
    sftp = c.open_sftp()
    fails = 0

    def run(cmd):
        i, o, e = c.exec_command(cmd)
        out = o.read().decode("utf-8", "replace"); err = e.read().decode("utf-8", "replace")
        rc = o.channel.recv_exit_status()
        return rc, out.strip(), err.strip()

    rc, out, _ = run(f'sha256sum "{ROOT}/update/revoke.json"')
    log("== 红线基线(revoke) =="); log(out); base_revoke = out
    rc, out, _ = run(f'sha256sum "{ROOT}/downloads/Jmail-Upgrade-Fix.cmd"')
    log("== 红线基线(救生包) =="); log(out); base_cmd = out
    rc, out, _ = run(f'sha256sum "{ROOT}/api/download/token.php" "{ROOT}/api/download/file.php" "{ROOT}/assets/dl-token.js"')
    log("== 红线基线(下载令牌) =="); log(out); base_tokens = out

    log("== 备份 ==")
    for sub, name, remote_sub in FILES:
        remote = f"{ROOT}/{remote_sub}/{name}" if remote_sub else f"{ROOT}/{name}"
        rc, out, _ = run(f'test -f "{remote}" && echo EXISTS || echo ABSENT')
        if "EXISTS" in out:
            bak = f"{remote}.bak-0818-{ts}"
            rc, out, err = run(f'cp -a "{remote}" "{bak}" && sha256sum "{remote}" "{bak}"')
            log(f"  bak {name}: " + out.replace("\n", " | "))
        else:
            log(f"  bak {name}: ABSENT（新文件，无旧件）")

    log("== 上传 ==")
    for sub, name, remote_sub in FILES:
        local = os.path.join(WS, sub, name)
        remote = f"{ROOT}/{remote_sub}/{name}" if remote_sub else f"{ROOT}/{name}"
        if not os.path.isfile(local):
            log(f"[FAIL] 本地缺失 {local}"); fails += 1; continue
        if remote_sub:
            run(f'mkdir -p "{ROOT}/{remote_sub}"')
        lsha = sha256(local)
        tmp = remote + ".tmp-0818"
        sftp.put(local, tmp)
        rc, out, err = run(f'mv "{tmp}" "{remote}" && chown www:www "{remote}" && chmod 644 "{remote}"')
        if rc != 0:
            log(f"[FAIL] mv/chown {name}: {err}"); fails += 1; continue
        rc, out, _ = run(f'sha256sum "{remote}"')
        rsha = out.split()[0] if rc == 0 else "ERR"
        ok = "OK" if rsha == lsha else "MISMATCH"
        if ok != "OK": fails += 1
        log(f"  {name}: local={lsha} remote={rsha} {ok}")

    rc, out, _ = run(f'sha256sum "{ROOT}/update/revoke.json"')
    log("== 红线后值(revoke) =="); log(out)
    if out != base_revoke: log("[FAIL] revoke.json 被改动"); fails += 1
    else: log("REDLINE-REVOKE-UNCHANGED=OK")
    rc, out, _ = run(f'sha256sum "{ROOT}/downloads/Jmail-Upgrade-Fix.cmd"')
    log("== 红线后值(救生包) =="); log(out)
    if out != base_cmd: log("[FAIL] 救生包被改动"); fails += 1
    else: log("REDLINE-CMD-UNCHANGED=OK")
    rc, out, _ = run(f'sha256sum "{ROOT}/api/download/token.php" "{ROOT}/api/download/file.php" "{ROOT}/assets/dl-token.js"')
    log("== 红线后值(下载令牌) =="); log(out)
    if out != base_tokens: log("[FAIL] 下载令牌链被改动"); fails += 1
    else: log("REDLINE-TOKENS-UNCHANGED=OK")

    c.close(); ev.close()
    print(f"S4-UPLOAD-RESULT={'PASS' if fails == 0 else 'FAIL'} fails={fails} ts={ts}")
    return 0 if fails == 0 else 2

if __name__ == "__main__":
    sys.exit(main())
