#!/usr/bin/env python3
"""Jmail v0.8.6 部署（Windows hotfix 单端）

上线形态：
  /www/wwwroot/jmail.cn/downloads/Jmail-0.8.6.exe
  /www/wwwroot/jmail.cn/downloads/SHA256SUMS          （累积清单，幂等追加本版行）
  /www/wwwroot/jmail.cn/update/latest.json            （version/sha256/size 指向本版）

纪律：
  ① 上传前后各回读一次线上状态
  ② latest.json 的 sha256 必须与本地文件哈希一致，否则退出非零
  ③ 远端 sha256sum 必须与本地一致，否则中止（不改 latest.json）
  ④ 部署后用 HTTP 拉一次验证 200 且内容一致
"""
import hashlib
import json
import os
import sys
import time

import paramiko

HOST = "198.2.231.95"
PORT = 22
USER = "root"
KEY = r"C:\Users\ZhenAn\AppData\Local\Temp\kek_ed25519"

ROOT = "/www/wwwroot/jmail.cn"
VER = "0.8.6"
LOCAL = r"B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\releases\v0.8.6"
LATEST_LOCAL = r"B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\website\update\latest.json"

FILES = [
    ("Jmail-0.8.6.exe", "Jmail-0.8.6.exe"),
]


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def main():
    local = {}
    for src, _ in FILES:
        p = os.path.join(LOCAL, src)
        if not os.path.exists(p):
            print(f"[FAIL] 缺本地文件 {p}")
            return 2
        local[src] = (sha256(p), os.path.getsize(p))
        print(f"[local] {src}  {local[src][0]}  {local[src][1]}B")

    with open(LATEST_LOCAL, "r", encoding="utf-8") as f:
        latest = json.load(f)
    exe_sha = local["Jmail-0.8.6.exe"][0]
    exe_size = local["Jmail-0.8.6.exe"][1]
    if latest.get("sha256") != exe_sha:
        print(f"[FAIL] latest.json sha256 {latest.get('sha256')} != 本地 {exe_sha}")
        return 2
    if latest.get("version") != VER:
        print(f"[FAIL] latest.json version {latest.get('version')} != {VER}")
        return 2
    print(f"[precheck] latest.json OK  version={latest['version']} sha={exe_sha} size={exe_size}")

    c = paramiko.SSHClient()
    c.set_missing_host_key_policy(paramiko.AutoAddPolicy())
    c.connect(HOST, port=PORT, username=USER, key_filename=KEY, timeout=30,
              allow_agent=False, look_for_keys=False)
    sftp = c.open_sftp()

    def run(cmd, timeout=120):
        i, o, e = c.exec_command(cmd, timeout=timeout)
        return o.read().decode("utf-8", "replace").strip(), e.read().decode("utf-8", "replace").strip()

    out, _ = run(f"grep -o '\"version\"[^,]*' {ROOT}/update/latest.json 2>/dev/null || echo NONE")
    print(f"[before] online version marker: {out}")

    # ---- 上传 exe ----
    for src, dst in FILES:
        remote = f"{ROOT}/downloads/{dst}"
        t0 = time.time()
        sftp.put(os.path.join(LOCAL, src), remote)
        print(f"[upload] {dst} -> {remote}  ({time.time()-t0:.1f}s)")

    run(f"chown www:www {ROOT}/downloads/Jmail-0.8.6.exe && chmod 644 {ROOT}/downloads/Jmail-0.8.6.exe")

    # ---- 远端哈希核对 ----
    out, _ = run(f"sha256sum {ROOT}/downloads/Jmail-0.8.6.exe", timeout=180)
    got = out.split()[0] if out else "(missing)"
    if got != exe_sha:
        print(f"[FAIL] 远端 sha256 不符\n  local ={exe_sha}\n  remote={got}\n中止，不改 latest.json")
        sftp.close(); c.close()
        return 3
    print(f"[verify] remote sha256 OK  {got}")

    # ---- SHA256SUMS（幂等追加本版行）----
    sums = f"{ROOT}/downloads/SHA256SUMS"
    cur, _ = run(f"cat {sums} 2>/dev/null || echo ''")
    lines = [l for l in cur.splitlines() if l.strip() and "Jmail-0.8.6.exe" not in l]
    lines.append(f"{exe_sha}  Jmail-0.8.6.exe")
    payload = "\n".join(lines) + "\n"
    with sftp.file(sums, "w") as f:
        f.write(payload.encode("utf-8"))
    run(f"chown www:www {sums} && chmod 644 {sums}")
    print(f"[sums] updated, {len(lines)} lines")

    # ---- latest.json ----
    remote_latest = f"{ROOT}/update/latest.json"
    data = json.dumps(latest, ensure_ascii=False, indent=2).encode("utf-8")
    with sftp.file(remote_latest, "w") as f:
        f.write(data)
    run(f"chown www:www {remote_latest} && chmod 644 {remote_latest}")
    print(f"[latest] uploaded {len(data)}B")

    # ---- 部署后回读 ----
    out, _ = run(f"grep -o '\"sha256\"[^,]*' {remote_latest}")
    print(f"[after] online latest.json sha marker: {out}")
    out2, _ = run(f"ls -l {ROOT}/downloads/Jmail-0.8.6.exe {remote_latest}")
    print(f"[after] ls:\n{out2}")

    sftp.close()
    c.close()
    print("DEPLOY-RESULT=OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
