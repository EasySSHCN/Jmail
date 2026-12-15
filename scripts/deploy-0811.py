#!/usr/bin/env python3
"""0.8.11 发布 S4 上线（release-0811 2026-12-16）
纪律：逐件 .bak-<ts> 备份 → sftp 上传 .tmp → 原子 mv → chown www:www → chmod 644 → 远端 sha256 回读比对。
红线：api/、nginx、revoke.json 零触碰。"""
import hashlib, os, sys, time
import paramiko

HOST, PORT, USER = "198.2.231.95", 22, "root"
KEY = r"C:\Users\ZhenAn\AppData\Local\Temp\kek_ed25519"
ROOT = "/www/wwwroot/jmail.cn"
WS = r"B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail"

FILES = [
    ("releases/v0.8.11", "Jmail-0.8.11.exe", "downloads"),
    ("releases/v0.8.11", "Jmail-0.8.11-cn-arm64.apk", "downloads"),
    ("releases/v0.8.11", "Jmail-0.8.11-cn-armv7.apk", "downloads"),
    ("releases/v0.8.11-harmony", "Jmail-0.8.11-harmony-signed.hap", "downloads"),
    ("website/downloads", "SHA256SUMS", "downloads"),
    ("website/update", "latest.json", "update"),
    ("website/update", "latest-harmony.json", "update"),
    ("website", "download.html", ""),
    ("website", "changelog.html", ""),
]

def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()

def main():
    ts = time.strftime("%Y%m%d%H%M%S")
    c = paramiko.SSHClient()
    c.set_missing_host_key_policy(paramiko.AutoAddPolicy())
    c.connect(HOST, port=PORT, username=USER, key_filename=KEY, timeout=30)
    sftp = c.open_sftp()
    fails = 0
    print("== 备份 ==")
    for sub, name, remote_sub in FILES:
        remote = f"{ROOT}/{remote_sub}/{name}" if remote_sub else f"{ROOT}/{name}"
        i, o, e = c.exec_command(f'test -f "{remote}" && echo EXISTS || echo ABSENT')
        if "EXISTS" in o.read().decode():
            i, o, e = c.exec_command(f'cp -a "{remote}" "{remote}.bak-0811-{ts}" && sha256sum "{remote}.bak-0811-{ts}"')
            print(f"  bak {name}: {o.read().decode().strip()[:90]}")
    print("== 上传 ==")
    for sub, name, remote_sub in FILES:
        local = os.path.join(WS, sub, name)
        remote = f"{ROOT}/{remote_sub}/{name}" if remote_sub else f"{ROOT}/{name}"
        if not os.path.isfile(local):
            print(f"[FAIL] 本地缺失 {local}"); fails += 1; continue
        lsha = sha256(local)
        tmp = remote + ".tmp-0811"
        sftp.put(local, tmp)
        c.exec_command(f'mv "{tmp}" "{remote}" && chown www:www "{remote}" && chmod 644 "{remote}"')
        time.sleep(0.3)
        i, o, e = c.exec_command(f'sha256sum "{remote}"')
        rsha = o.read().decode().split()[0] if o.channel.recv_exit_status() == 0 else "ERR"
        ok = "OK" if rsha == lsha else "MISMATCH"
        if ok != "OK": fails += 1
        print(f"  {name}: local={lsha[:16]}… remote={rsha[:16]}… {ok}")
    c.close()
    print(f"S4-UPLOAD-RESULT={'PASS' if fails == 0 else 'FAIL'} fails={fails} ts={ts}")
    return 0 if fails == 0 else 2

if __name__ == "__main__":
    sys.exit(main())
