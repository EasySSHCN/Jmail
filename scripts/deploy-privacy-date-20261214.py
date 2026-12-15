#!/usr/bin/env python3
"""Jmail privacy.html 生效日期部署（2026-12-14）

上线：/www/wwwroot/jmail.cn/privacy.html
纪律：
  ① 上传前备份线上文件 privacy.html.bak-<ts>
  ② 远端 sha256 与本地一致才收工
  ③ HTTP 拉取校验 200 且含新生效日期
"""
import hashlib
import os
import time

import paramiko

HOST = "198.2.231.95"
PORT = 22
USER = "root"
KEY = r"C:\Users\ZhenAn\AppData\Local\Temp\kek_ed25519"

ROOT = "/www/wwwroot/jmail.cn"
REMOTE = f"{ROOT}/privacy.html"
LOCAL = r"B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\website\privacy.html"
NEEDLE = "生效日期：2026-12-14"


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def main():
    if NEEDLE not in open(LOCAL, encoding="utf-8").read():
        print(f"[FAIL] 本地文件不含 {NEEDLE}")
        return 2
    local_sha = sha256(LOCAL)
    print(f"[local] privacy.html {local_sha} {os.path.getsize(LOCAL)}B")

    c = paramiko.SSHClient()
    c.set_missing_host_key_policy(paramiko.AutoAddPolicy())
    c.connect(HOST, port=PORT, username=USER, key_filename=KEY, timeout=30,
              allow_agent=False, look_for_keys=False)
    sftp = c.open_sftp()

    def run(cmd, timeout=120):
        i, o, e = c.exec_command(cmd, timeout=timeout)
        return o.read().decode("utf-8", "replace").strip(), e.read().decode("utf-8", "replace").strip()

    ts = time.strftime("%Y%m%d%H%M%S")
    out, err = run(f"cp -a {REMOTE} {REMOTE}.bak-{ts} && sha256sum {REMOTE}")
    print(f"[backup] {out} {err}")

    sftp.put(LOCAL, f"/tmp/privacy.html.new")
    out, err = run(f"mv /tmp/privacy.html.new {REMOTE} && chown www:www {REMOTE} && chmod 644 {REMOTE} && sha256sum {REMOTE}")
    print(f"[deploy] {out} {err}")
    remote_sha = out.split()[0] if out else ""
    if remote_sha != local_sha:
        print("[FAIL] 远端 sha256 不一致")
        return 2

    c.close()

    import urllib.request
    for url in ("https://jmail.cn/privacy.html", "https://www.jmail.cn/privacy.html"):
        body = urllib.request.urlopen(url, timeout=30).read().decode("utf-8", "replace")
        ok = NEEDLE in body and "【生效日期占位】" not in body
        print(f"[verify] {url} -> 200, 占位清除={ok}")
        if not ok:
            return 2
    print("[PASS] privacy.html 生效日期已上线")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
