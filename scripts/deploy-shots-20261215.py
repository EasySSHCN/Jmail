#!/usr/bin/env python3
"""Jmail 截图素材接入上线（2026-12-15 18:35 LEAD 批复）

上线：/www/wwwroot/jmail.cn/ 15 页 html + assets/style.css + 12 件素材
纪律：①逐件 .bak-<ts> 备份+sha ②sftp 上传→mv→chown www:www→chmod 644 ③远端 sha256 一致
红线：update/*.json、revoke.json、api/、nginx、downloads/ 零触碰。
"""
import hashlib, os, posixpath, sys, time
import paramiko

HOST, PORT, USER = "198.2.231.95", 22, "root"
KEY = r"C:\Users\ZhenAn\AppData\Local\Temp\kek_ed25519"
ROOT = "/www/wwwroot/jmail.cn"
WS = r"B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\website"

PAGES = ["404.html","agreement.html","changelog.html","code-of-conduct.html","compare.html",
         "contributing.html","docs.html","download.html","features.html","feedback.html",
         "index.html","manual.html","migration.html","privacy.html","security.html"]
ASSETS = ["hero-win-0.8.9@1x.webp","hero-win-0.8.9@1x.jpg","hero-win-0.8.9@2x.webp","hero-win-0.8.9@2x.jpg",
          "manual-win-02@1x.webp","manual-win-02@1x.jpg","manual-win-02@2x.webp","manual-win-02@2x.jpg",
          "manual-win-compose@1x.webp","manual-win-compose@1x.jpg","manual-win-compose@2x.webp","manual-win-compose@2x.jpg"]
FILES = [("", p) for p in PAGES] + [("assets", "style.css")] + [("assets", a) for a in ASSETS]

def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()

def run(c, cmd, timeout=120):
    i, o, e = c.exec_command(cmd, timeout=timeout)
    return o.read().decode("utf-8", "replace").strip(), e.read().decode("utf-8", "replace").strip()

def main():
    ts = time.strftime("%Y%m%d%H%M%S")
    pairs = []
    for sub, name in FILES:
        local = os.path.join(WS, sub, name) if sub else os.path.join(WS, name)
        pairs.append((local, f"{ROOT}/{sub}/{name}" if sub else f"{ROOT}/{name}"))
        if not os.path.isfile(local):
            print(f"[FAIL] 本地缺失 {local}"); return 2

    c = paramiko.SSHClient()
    c.set_missing_host_key_policy(paramiko.AutoAddPolicy())
    c.connect(HOST, port=PORT, username=USER, key_filename=KEY, timeout=30,
              allow_agent=False, look_for_keys=False)
    sftp = c.open_sftp()

    # 线上敏感件基线（上线前后 sha 必须逐字未动）
    for f in ("update/latest.json","update/latest-harmony.json","update/revoke.json"):
        out, err = run(c, f"sha256sum {ROOT}/{f} 2>&1")
        print(f"[baseline] {f} {out}")

    # ① 备份（仅对线上已存在的目标）
    backup_lines = []
    for _, remote in pairs:
        out, _ = run(c, f"if [ -f {remote} ]; then cp -a {remote} {remote}.bak-{ts} && sha256sum {remote}.bak-{ts}; else echo NEW {remote}; fi")
        backup_lines.append(out)
    print("[backup]"); print("\n".join(backup_lines))
    if any(l.startswith("cp:") for l in backup_lines):
        print("[FAIL] 备份异常，停止"); c.close(); return 2

    # ② 上传 → mv 原子替换 → 属主权限
    for local, remote in pairs:
        tmp = "/tmp/jmail-shots-" + posixpath.basename(remote)
        sftp.put(local, tmp)
        out, err = run(c, f"mv -f {tmp} {remote} && chown www:www {remote} && chmod 644 {remote}")
        if err:
            print(f"[FAIL] {remote}: {err}"); c.close(); return 2

    # ③ 线上 sha 回读一致
    ok = True
    for local, remote in pairs:
        out, _ = run(c, f"sha256sum {remote}")
        remote_sha = out.split()[0] if out else ""
        if remote_sha != sha256(local):
            print(f"[FAIL] sha 不一致 {remote} local={sha256(local)} remote={remote_sha}"); ok = False
    if not ok:
        c.close(); return 2
    print(f"[deploy] {len(pairs)} 件全部 sha 一致")

    # 敏感件复验
    for f in ("update/latest.json","update/latest-harmony.json","update/revoke.json"):
        out, _ = run(c, f"sha256sum {ROOT}/{f} 2>&1")
        print(f"[after] {f} {out}")

    c.close()
    print("[SFTP-OK]")
    return 0

if __name__ == "__main__":
    raise SystemExit(main())
