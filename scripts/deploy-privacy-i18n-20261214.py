#!/usr/bin/env python3
"""Jmail privacy 生效日期补部署：i18n.js 字典 + 缓存版本号（2026-12-14 第二棒）

上线：
  /www/wwwroot/jmail.cn/assets/i18n.js
  /www/wwwroot/jmail.cn/privacy.html
纪律：备份 -> 上传 -> 远端 sha256 比对 -> HTTP 校验字典含 2026-12-14。
"""
import hashlib
import time
import urllib.request

import paramiko

HOST = "198.2.231.95"
PORT = 22
USER = "root"
KEY = r"C:\Users\ZhenAn\AppData\Local\Temp\kek_ed25519"

ROOT = "/www/wwwroot/jmail.cn"
WS = r"B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\website"

FILES = [
    (rf"{WS}\assets\i18n.js", f"{ROOT}/assets/i18n.js"),
    (rf"{WS}\privacy.html", f"{ROOT}/privacy.html"),
]


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def main():
    c = paramiko.SSHClient()
    c.set_missing_host_key_policy(paramiko.AutoAddPolicy())
    c.connect(HOST, port=PORT, username=USER, key_filename=KEY, timeout=30,
              allow_agent=False, look_for_keys=False)
    sftp = c.open_sftp()

    def run(cmd, timeout=120):
        i, o, e = c.exec_command(cmd, timeout=timeout)
        return o.read().decode("utf-8", "replace").strip(), e.read().decode("utf-8", "replace").strip()

    ts = time.strftime("%Y%m%d%H%M%S")
    for local, remote in FILES:
        body = open(local, encoding="utf-8").read()
        if "2026-12-14" not in body:
            print(f"[FAIL] 本地不含日期标记: {local}")
            return 2
        out, err = run(f"cp -a {remote} {remote}.bak-{ts}")
        print(f"[backup] {remote}.bak-{ts} {err}")
        sftp.put(local, "/tmp/deploy.tmp")
        out, err = run(f"mv /tmp/deploy.tmp {remote} && chown www:www {remote} && chmod 644 {remote} && sha256sum {remote}")
        remote_sha = out.split()[0] if out else ""
        print(f"[deploy] {remote} sha={remote_sha} {'OK' if remote_sha == sha256(local) else 'MISMATCH'}")
        if remote_sha != sha256(local):
            return 2
    c.close()

    for url in ("https://jmail.cn/assets/i18n.js?v=20261214b", "https://jmail.cn/privacy.html"):
        body = urllib.request.urlopen(url, timeout=30).read().decode("utf-8", "replace")
        ok = "生效日期：2026-12-14" in body or "2026-12-14b" in body
        print(f"[verify] {url} -> 200 ok={ok}")
        if not ok:
            return 2
    print("[PASS] i18n 字典与页面已上线")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
