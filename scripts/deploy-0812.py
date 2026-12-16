#!/usr/bin/env python3
"""0.8.12 hotfix 发布 S4 上线（release-0812 2026-12-16，仅鸿蒙单端）
纪律：逐件 .bak-0812-<ts> 备份 → sftp 上传 .tmp → 原子 mv → chown www:www → chmod 644 → 远端 sha256 回读比对。
红线：update/latest.json、revoke.json、api/download/*、nginx 零触碰。"""
import hashlib, os, sys, time
import paramiko

HOST, PORT, USER = "198.2.231.95", 22, "root"
KEY = r"P:\Program Files (x86)\EasySSH\keys\id_ed25519_easyssh"
ROOT = "/www/wwwroot/jmail.cn"
WS = r"B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail"
EVID = os.path.join(WS, "evidence", "release-0812")

FILES = [
    ("releases/v0.8.12-harmony", "Jmail-0.8.12-harmony-signed.hap", "downloads"),
    ("website/downloads", "SHA256SUMS", "downloads"),
    ("website/update", "latest-harmony.json", "update"),
    ("website", "download.html", ""),
    ("website", "changelog.html", ""),
    ("website/assets", "i18n.js", "assets"),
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
    ev = open(os.path.join(EVID, f"deploy-0812-{ts}.log"), "w", encoding="utf-8")
    def log(line):
        print(line); ev.write(line + "\n"); ev.flush()

    c = paramiko.SSHClient()
    c.set_missing_host_key_policy(paramiko.AutoAddPolicy())
    c.connect(HOST, port=PORT, username=USER, key_filename=KEY, timeout=30)
    sftp = c.open_sftp()
    fails = 0

    def run(cmd):
        i, o, e = c.exec_command(cmd)
        out = o.read().decode("utf-8", "replace"); err = e.read().decode("utf-8", "replace")
        rc = o.channel.recv_exit_status()
        return rc, out.strip(), err.strip()

    # 红线基线：latest.json / revoke.json 前值
    rc, out, _ = run(f'sha256sum "{ROOT}/update/latest.json" "{ROOT}/update/revoke.json"')
    log("== 红线基线 =="); log(out); base_redline = out

    log("== 备份 ==")
    for sub, name, remote_sub in FILES:
        remote = f"{ROOT}/{remote_sub}/{name}" if remote_sub else f"{ROOT}/{name}"
        rc, out, _ = run(f'test -f "{remote}" && echo EXISTS || echo ABSENT')
        if "EXISTS" in out:
            bak = f"{remote}.bak-0812-{ts}"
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
        lsha = sha256(local)
        tmp = remote + ".tmp-0812"
        sftp.put(local, tmp)
        rc, out, err = run(f'mv "{tmp}" "{remote}" && chown www:www "{remote}" && chmod 644 "{remote}"')
        if rc != 0:
            log(f"[FAIL] mv/chown {name}: {err}"); fails += 1; continue
        rc, out, _ = run(f'sha256sum "{remote}"')
        rsha = out.split()[0] if rc == 0 else "ERR"
        ok = "OK" if rsha == lsha else "MISMATCH"
        if ok != "OK": fails += 1
        log(f"  {name}: local={lsha} remote={rsha} {ok}")

    # 红线后值
    rc, out, _ = run(f'sha256sum "{ROOT}/update/latest.json" "{ROOT}/update/revoke.json"')
    log("== 红线后值 =="); log(out)
    if out != base_redline:
        log("[FAIL] 红线文件被改动"); fails += 1
    else:
        log("REDLINE-UNCHANGED=OK")

    c.close(); ev.close()
    print(f"S4-UPLOAD-RESULT={'PASS' if fails == 0 else 'FAIL'} fails={fails} ts={ts}")
    return 0 if fails == 0 else 2

if __name__ == "__main__":
    sys.exit(main())
