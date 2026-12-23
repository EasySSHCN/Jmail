#!/usr/bin/env python3
"""官网首页 IA 整改部署（仅 index.html 一件；项目协调 19:53 批准四步清单版）。

步骤：①远端备份 index.html -> index.html.bak-home-ia-20261221（留存原文件+SHA256）
②仅上传 website/index.html（新件 sha 552064bc…383f）③红线文件不变 ④线上回读：
GET https://jmail.cn/ → 200 + v0.8. 版本卡标题 0 残留 + 链接行在场 + data-latest-ver 在；
GET https://jmail.cn/changelog.html → 200。任何一步 FAIL 非零退出，不自动重试。
不打印密钥；禁 commit；不动 changelog.html / update/ 等其它文件。
"""
from __future__ import annotations

import hashlib
import os
import posixpath
import sys
import time
import urllib.request

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
HOST, PORT, USER = "<DEPLOY_HOST>", 22, "root"
KEY = r"<DEPLOY_KEY>"
ROOT = "<WEBROOT>"
BAK_NAME = "index.html.bak-home-ia-20261221"
LOCAL_REL = "website/index.html"
EXPECT_SHA = "552064bc9326b2d512eba40192ae08986bcba5d5ebc64b36ffa28d4eff22383f"
EXPECT_SIZE = 20991
BASE = "https://jmail.cn"
REDLINE_FILES = [
    "update/latest.json",
    "update/latest-harmony.json",
    "update/revoke.json",
    "changelog.html",
    "downloads/SHA256SUMS",
    "api/download/token.php",
]
EVID = os.path.join(REPO, "evidence", "release-0821", "go-0821")
LOG = None


class DeployError(Exception):
    pass


def log(msg=""):
    print(msg, flush=True)
    if LOG is not None:
        LOG.write(msg + "\n")
        LOG.flush()


def sha_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def connect():
    try:
        import paramiko
    except Exception as e:
        raise DeployError(f"缺少 paramiko: {e}")
    c = paramiko.SSHClient()
    c.set_missing_host_key_policy(paramiko.AutoAddPolicy())
    c.connect(HOST, port=PORT, username=USER, key_filename=KEY, timeout=30,
              banner_timeout=30, auth_timeout=30)
    return c, c.open_sftp()


def remote_run(c, cmd):
    _, o, e = c.exec_command(cmd)
    out = o.read().decode("utf-8", "replace").strip()
    err = e.read().decode("utf-8", "replace").strip()
    rc = o.channel.recv_exit_status()
    return rc, out, err


def remote_sha(c, remote):
    rc, out, err = remote_run(c, f'sha256sum "{remote}"')
    if rc != 0 or not out.split():
        raise DeployError(f"远端 sha256sum 失败 {remote}: rc={rc} {err}")
    return out.split()[0]


def http_get(url, timeout=60):
    req = urllib.request.Request(url, headers={"User-Agent": "jmail-deploy-home-ia/1.0"})
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return r.status, r.read()


def main():
    global LOG
    ts = time.strftime("%Y%m%d%H%M%S")
    os.makedirs(EVID, exist_ok=True)
    LOG = open(os.path.join(EVID, f"deploy-home-ia-{ts}.log"), "w", encoding="utf-8")
    log(f"STAGE=home-ia TS={ts}")

    local = os.path.join(REPO, LOCAL_REL)
    lsha = sha_file(local)
    lsize = os.path.getsize(local)
    if lsha != EXPECT_SHA or lsize != EXPECT_SIZE:
        raise DeployError(f"本地新件不符: sha={lsha} size={lsize} 期望={EXPECT_SHA}/{EXPECT_SIZE}")
    log(f"LOCAL {LOCAL_REL} sha={lsha} size={lsize} OK")

    c, sftp = connect()
    try:
        remote = f"{ROOT}/index.html"
        # ① 备份（留存原文件 + SHA256）
        rc, out, err = remote_run(c, f'test -f "{remote}" && echo EXISTS || echo ABSENT')
        if "EXISTS" not in out:
            raise DeployError("远端 index.html 不存在，中止")
        old_sha = remote_sha(c, remote)
        rc, out, err = remote_run(
            c, f'cp -a "{remote}" "{ROOT}/{BAK_NAME}" && sha256sum "{remote}" "{ROOT}/{BAK_NAME}"')
        if rc != 0:
            raise DeployError(f"备份失败: {err}")
        log(f"BAK index.html -> {BAK_NAME} :: {out.replace(chr(10), ' | ')}")

        # ② 仅上传 index.html
        redline = {}
        for rel in REDLINE_FILES:
            redline[rel] = remote_sha(c, f"{ROOT}/{rel}")
            log(f"REDLINE-BEFORE {rel} {redline[rel]}")
        tmp = f"{remote}.tmp-homeia"
        try:
            sftp.put(local, tmp)
        except Exception as e:
            remote_run(c, f'rm -f "{tmp}"')
            raise DeployError(f"sftp 上传失败: {e}")
        rc, out, err = remote_run(
            c, f'mv -f "{tmp}" "{remote}" && chown www:www "{remote}" && chmod 644 "{remote}"')
        if rc != 0:
            remote_run(c, f'rm -f "{tmp}"')
            raise DeployError(f"原子替换失败: {err}")
        rsha = remote_sha(c, remote)
        if rsha != lsha:
            raise DeployError(f"上传回读不一致 local={lsha} remote={rsha}")
        log(f"UPLOAD index.html local={lsha} remote={rsha} size={lsize} OK")

        # ③ 红线
        bad = 0
        for rel, old in redline.items():
            now = remote_sha(c, f"{ROOT}/{rel}")
            same = now == old
            bad += 0 if same else 1
            log(f"REDLINE-{'UNCHANGED' if same else 'CHANGED'} {rel} {old} -> {now}")
        if bad:
            raise DeployError(f"红线文件被改动 {bad} 个")
        log("REDLINE-ALL-UNCHANGED=OK")
    finally:
        sftp.close()
        c.close()

    # ④ 线上回读
    st, body = http_get(f"{BASE}/")
    txt = body.decode("utf-8", "replace")
    cards = len(__import__("re").findall(r"<h3>v0\.8\.", txt))
    link = "查看完整更新日志" in txt
    lv = "data-latest-ver" in txt
    log(f"ONLINE / STATUS={st} bytes={len(body)} cards_v08={cards} linkline={link} latestver={lv}")
    st2, _ = http_get(f"{BASE}/changelog.html")
    log(f"ONLINE /changelog.html STATUS={st2}")
    ok = st == 200 and cards == 0 and link and lv and st2 == 200
    if not ok:
        raise DeployError(f"线上回读判据未满足 status={st} cards={cards} link={link} lv={lv} cl={st2}")
    log("HOME-IA-DEPLOY-RESULT=PASS")
    log("BAK_REMOTE_PATH=" + posixpath.join(ROOT, BAK_NAME))
    LOG.close()
    LOG = None


if __name__ == "__main__":
    try:
        main()
    except DeployError as e:
        print(f"HOME-IA-DEPLOY-RESULT=FAIL {e}", file=sys.stderr, flush=True)
        sys.exit(1)
