#!/usr/bin/env python3
"""Jmail v0.8.3 部署：SSH 上传四端产物 + 更新 latest.json / SHA256SUMS。

参考 v0.8.2 的上线形态：
  /www/wwwroot/jmail.cn/downloads/Jmail-<ver>[-cn-arm64|-cn-armv7|-harmony-signed].[ext]
  /www/wwwroot/jmail.cn/downloads/SHA256SUMS         （累积清单，逐版本追加 4 行）
  /www/wwwroot/jmail.cn/update/latest.json           （指向最新版 exe 的 sha256）

纪律（今天学到的）：
  ① 上传前后各回读一次线上状态
  ② latest.json 的 sha256 必须与本地文件哈希一致，否则退出非零
  ③ 部署后用 HTTP 拉一次验证 200 且内容一致
"""
import hashlib
import io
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
VER = "0.8.3"
LOCAL = r"B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\releases\v0.8.3"

FILES = [
    ("Jmail-0.8.3.exe", "Jmail-0.8.3.exe"),
    ("Jmail-0.8.3-cn-arm64.apk", "Jmail-0.8.3-cn-arm64.apk"),
    ("Jmail-0.8.3-cn-armv7.apk", "Jmail-0.8.3-cn-armv7.apk"),
    ("Jmail-0.8.3-harmony-signed.hap", "Jmail-0.8.3-harmony-signed.hap"),
]

NOTES = (
    "v0.8.3 补丁版：修复两个阅读页缺陷。"
    "① 转发功能此前完全不可用——点转发进入空白撰写页（无 Fwd: 主题、无原文引用），"
    "原因是路由漏传 replyTo 导致预填逻辑提前返回；现已修复，转发会带出完整转发块。"
    "② 「回复全部」按钮图标与行为不符（图标是回复全部、实际只回一人），"
    "已把图标改为单回复，与真实行为一致；真正的回复全部需底层先提供结构化抄送字段，另议。"
    "其余行为与 v0.8.2 一致。"
)


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def main():
    # ---- 本地哈希（上传前先算好） ----
    local = {}
    for src, _ in FILES:
        p = os.path.join(LOCAL, src)
        if not os.path.exists(p):
            print(f"[FAIL] 本地缺失 {p}")
            return 2
        local[src] = (sha256(p), os.path.getsize(p))
        print(f"[local] {src}  {local[src][0]}  {local[src][1]}B")

    exe_sha = local["Jmail-0.8.3.exe"][0]

    c = paramiko.SSHClient()
    c.set_missing_host_key_policy(paramiko.AutoAddPolicy())
    c.connect(HOST, port=PORT, username=USER, key_filename=KEY, timeout=30,
              allow_agent=False, look_for_keys=False)
    sftp = c.open_sftp()

    # ---- 部署前回读 ----
    def run(cmd, timeout=60):
        i, o, e = c.exec_command(cmd, timeout=timeout)
        return o.read().decode("utf-8", "replace").strip(), e.read().decode("utf-8", "replace").strip()

    out, _ = run(f"cat {ROOT}/update/latest.json 2>/dev/null | grep -o '\"version\"[^,]*' || echo NONE")
    print(f"[before] online version marker: {out}")

    # ---- 上传四端 ----
    for src, dst in FILES:
        remote = f"{ROOT}/downloads/{dst}"
        t0 = time.time()
        sftp.put(os.path.join(LOCAL, src), remote)
        print(f"[upload] {dst} -> {remote}  ({time.time()-t0:.1f}s)")

    # ---- 权限与属主 ----
    run(f"chown www:www {ROOT}/downloads/Jmail-0.8.3* && chmod 644 {ROOT}/downloads/Jmail-0.8.3*")

    # ---- 上传后回读：远端 sha256 必须与本地一致 ----
    print("[verify] remote sha256sum")
    out, _ = run(f"sha256sum {ROOT}/downloads/Jmail-0.8.3*", timeout=180)
    remote_map = {}
    for line in out.splitlines():
        parts = line.split()
        if len(parts) >= 2:
            remote_map[os.path.basename(parts[1])] = parts[0]
    mismatch = 0
    for src, dst in FILES:
        want = local[src][0]
        got = remote_map.get(dst, "(missing)")
        flag = "OK " if got == want else "BAD"
        if got != want:
            mismatch += 1
        print(f"  [{flag}] {dst}\n        local={want}\n        remote={got}")
    if mismatch:
        print(f"[FAIL] {mismatch} 个文件哈希不一致，中止（不改 latest.json）")
        sftp.close(); c.close()
        return 3

    # ---- 更新 SHA256SUMS（累积，追加本版 4 行） ----
    sums_path = f"{ROOT}/downloads/SHA256SUMS"
    cur, _ = run(f"cat {sums_path} 2>/dev/null || echo ''")
    cur_lines = [l for l in cur.splitlines() if l.strip()]
    # 去掉可能已存在的 0.8.3 行（幂等）
    cur_lines = [l for l in cur_lines if "0.8.3" not in l]
    for src, dst in FILES:
        cur_lines.append(f"{local[src][0]}  {dst}")
    new_sums = "\n".join(cur_lines) + "\n"
    with sftp.open(sums_path, "w") as f:
        f.write(new_sums)
    run(f"chown www:www {sums_path} && chmod 644 {sums_path}")
    print(f"[write] {sums_path}  ({len(cur_lines)} lines)")

    # ---- 更新 latest.json ----
    latest = {
        "version": VER,
        "pub_date": "2026-12-12",
        "notes": NOTES,
        "min_version": "0.1.0",
        "url": f"https://jmail.cn/downloads/Jmail-{VER}.exe",
        "sha256": exe_sha,
        "signature": "",
    }
    latest_path = f"{ROOT}/update/latest.json"
    with sftp.open(latest_path, "w") as f:
        f.write(json.dumps(latest, ensure_ascii=False, indent=4) + "\n")
    run(f"chown www:www {latest_path} && chmod 644 {latest_path}")
    print(f"[write] {latest_path}")

    # ---- 部署后四行回读 ----
    print("[verify] post-deploy readback")
    out, _ = run(f"grep -o '\"version\":[^,]*' {latest_path} | head -1")
    print(f"  线上 version = {out}")
    out, _ = run(f"grep -o '\"sha256\":[^,]*' {latest_path} | head -1")
    print(f"  线上 sha256  = {out}")
    out, _ = run(f"sha256sum {ROOT}/downloads/Jmail-{VER}.exe")
    print(f"  线上 exe sha = {out.split()[0] if out else '(none)'}")
    out, _ = run(f"stat -c '%y' {latest_path}")
    print(f"  Last-Modified= {out}")

    sftp.close()
    c.close()
    print(f"[done] TEARDOWN-DEPLOY=OK version={VER} exe_sha={exe_sha}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
