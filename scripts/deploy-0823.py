#!/usr/bin/env python3
"""Jmail 0.8.23 发布部署脚本（同构复用 deploy-0822-v5.py 替换式管线，0.8.23 整版四件 + 三清单 + 官网 10 件）。

硬序（docs/08 §7.3.2）：
  replace     上传替换四件产物（exe/apk64/apkv7/hap；旧件先备份 .bak-0823-<ts>）→ 线上 HEAD/16 路 Range GET sha 回读 4 件
  manifests   先强制 verify-artifacts → 本地三清单身份/验签 → mobile manifest+sig → latest-harmony.json → latest.json 逐步切换并回读
  website     上传官网 10 件（SHA256SUMS/index/download/changelog/manual/docs/features/compare/contributing/i18n.js）
  verify-artifacts 只读复验四产物
  verify-manifests 只读复验线上三清单

不打印密钥/口令；任何一步 FAIL 立即非零退出，不自动重试。
"""
from __future__ import annotations

import argparse
import concurrent.futures as cf
import hashlib
import json
import os
import posixpath
import subprocess
import sys
import time
import urllib.request

def _env_required(name: str) -> str:
    """读取必填的环境变量；默认空值并报错提示（部署信息不得硬编码）。"""
    value = os.environ.get(name, "").strip()
    if not value:
        raise SystemExit(f"请设置环境变量 {name}")
    return value


REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
# 部署信息一律来自环境变量（占位符：JM_DEPLOY_HOST=<DEPLOY_HOST> / JM_DEPLOY_USER=<DEPLOY_USER> /
# JM_DEPLOY_KEY=<PATH_TO_SSH_KEY> / JM_WEBROOT=<WEBROOT>）
HOST = _env_required("JM_DEPLOY_HOST")
PORT = int(os.environ.get("JM_DEPLOY_PORT", "22") or "22")
USER = _env_required("JM_DEPLOY_USER")
KEY = _env_required("JM_DEPLOY_KEY")
ROOT = _env_required("JM_WEBROOT")
EVID = os.path.join(REPO, "evidence", "release-0823", "go-0823")
BASE = "https://jmail.cn"
MOBILE_DIR = os.path.join(REPO, "evidence", "release-0823", "ota-mobile-manifest")
OTA_SCRIPT = os.path.join(REPO, "scripts", "ota-mobile-manifest.py")
SIGN_LATEST = os.path.join(REPO, "scripts", "sign-latest-0823.py")
WRITE_HARMONY = os.path.join(REPO, "scripts", "write-latest-harmony-0823.py")

# 0.8.23 终候选四件身份（构建回执 §8 安全页修复重打终版，2026-12-23 本地复算一致）
EXE_SHA = "ebaa1c34b5ef6ef5cfce9aa87b6ac0cfdfee49aada3a4f229ac347b4be6a7c8b"
EXE_SIZE = 21494272
APK64_SHA = "ea6137aaf0d24d6b2460f3ea7e13d82ce28fe09c90a0e6ad1c792dd6cb7aed4f"
APK64_SIZE = 26285571
APKV7_SHA = "5734ce4a1433fdb0949fca6879bbf5bae944d972a6d96739a444d41c18b87999"
APKV7_SIZE = 20832977
HAP_SHA = "9bd056751f0d5066866eebd156be58df1f450b2f1c1a4c91574128b7f6893788"
HAP_SIZE = 22516125

# (local_rel, size, sha, remote_rel, upload)
ARTIFACTS = [
    ("releases/v0.8.23/Jmail-0.8.23.exe", EXE_SIZE, EXE_SHA, "downloads/Jmail-0.8.23.exe", True),
    ("releases/v0.8.23/Jmail-0.8.23-cn-arm64.apk", APK64_SIZE, APK64_SHA, "downloads/Jmail-0.8.23-cn-arm64.apk", True),
    ("releases/v0.8.23/Jmail-0.8.23-cn-armv7.apk", APKV7_SIZE, APKV7_SHA, "downloads/Jmail-0.8.23-cn-armv7.apk", True),
    ("releases/v0.8.23/Jmail-0.8.23-harmony-signed.hap", HAP_SIZE, HAP_SHA, "downloads/Jmail-0.8.23-harmony-signed.hap", True),
]
WEBSITE_FILES = [
    ("website/downloads/SHA256SUMS", "downloads/SHA256SUMS"),
    ("website/index.html", "index.html"),
    ("website/download.html", "download.html"),
    ("website/changelog.html", "changelog.html"),
    ("website/manual.html", "manual.html"),
    ("website/docs.html", "docs.html"),
    ("website/features.html", "features.html"),
    ("website/compare.html", "compare.html"),
    ("website/contributing.html", "contributing.html"),
    ("website/assets/i18n.js", "assets/i18n.js"),
]
REDLINE_FILES = [
    "update/revoke.json",
    "downloads/Jmail-Upgrade-Fix.cmd",
    "api/download/token.php",
    "api/download/file.php",
    "assets/dl-token.js",
]
LOG = None


class DeployError(Exception):
    pass


def log(msg=""):
    print(msg, flush=True)
    if LOG is not None:
        LOG.write(msg + "\n")
        LOG.flush()


def init_log(stage):
    global LOG
    os.makedirs(EVID, exist_ok=True)
    ts = time.strftime("%Y%m%d%H%M%S")
    LOG = open(os.path.join(EVID, f"deploy-0823-{stage}-{ts}.log"), "w", encoding="utf-8")
    log(f"STAGE={stage} TS={ts}")


def close_log():
    global LOG
    if LOG is not None:
        LOG.close()
        LOG = None


def sha_bytes(data):
    return hashlib.sha256(data).hexdigest()


def sha_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def local_path(rel):
    return os.path.join(REPO, rel)


def assert_local(rel, size=None, sha=None):
    p = local_path(rel)
    if not os.path.isfile(p):
        raise DeployError(f"本地文件缺失: {p}")
    got = sha_file(p)
    n = os.path.getsize(p)
    if size is not None and n != size:
        raise DeployError(f"本地大小不符 {rel}: {n} != {size}")
    if sha is not None and got != sha:
        raise DeployError(f"本地 sha256 不符 {rel}: {got} != {sha}")
    return got, n


def run_proc(cmd):
    r = subprocess.run(cmd, capture_output=True)
    out = (r.stdout + r.stderr).decode("utf-8", "replace")
    log(f"$ {' '.join(cmd)}")
    if out.strip():
        log(out.strip()[-4000:])
    if r.returncode != 0:
        raise DeployError(f"命令失败 rc={r.returncode}: {' '.join(cmd)}")


def connect():
    import paramiko
    c = paramiko.SSHClient()
    c.set_missing_host_key_policy(paramiko.AutoAddPolicy())
    c.connect(HOST, port=PORT, username=USER, key_filename=KEY, timeout=30,
              banner_timeout=30, auth_timeout=30)
    return c, c.open_sftp()


def remote_run(c, cmd):
    _, o, e = c.exec_command(cmd, timeout=120)
    out = o.read().decode("utf-8", "replace").strip()
    err = e.read().decode("utf-8", "replace").strip()
    rc = o.channel.recv_exit_status()
    return rc, out, err


def remote_sha(c, remote):
    rc, out, err = remote_run(c, f'sha256sum "{remote}"')
    if rc != 0 or not out.split():
        raise DeployError(f"远端 sha256sum 失败 {remote}: rc={rc} {err}")
    return out.split()[0]


def remote_size(c, remote):
    rc, out, err = remote_run(c, f'stat -c %s "{remote}"')
    if rc != 0:
        raise DeployError(f"远端 stat 失败 {remote}: rc={rc} {err}")
    return int(out.strip())


def redline_snapshot(c):
    snap = {}
    for rel in REDLINE_FILES:
        snap[rel] = remote_sha(c, f"{ROOT}/{rel}")
        log(f"REDLINE-BEFORE {rel} {snap[rel]}")
    return snap


def redline_verify(c, before):
    bad = 0
    for rel, old in before.items():
        now = remote_sha(c, f"{ROOT}/{rel}")
        same = now == old
        if not same:
            bad += 1
        log(f"REDLINE-{'UNCHANGED' if same else 'CHANGED'} {rel} before={old} after={now}")
    if bad:
        raise DeployError(f"红线文件被改动 {bad} 个")
    log("REDLINE-ALL-UNCHANGED=OK")


def upload_atomic(c, sftp, local_rel, remote_rel, ts):
    local = local_path(local_rel)
    lsha, lsize = assert_local(local_rel)
    remote = f"{ROOT}/{remote_rel}"
    parent = posixpath.dirname(remote)
    rc, _, err = remote_run(c, f'mkdir -p "{parent}"')
    if rc != 0:
        raise DeployError(f"mkdir 失败 {parent}: {err}")
    rc, out, _ = remote_run(c, f'test -f "{remote}" && echo EXISTS || echo ABSENT')
    if "EXISTS" in out:
        bak = f"{remote}.bak-0823-{ts}"
        rc, bout, berr = remote_run(c, f'cp -a "{remote}" "{bak}" && sha256sum "{remote}" "{bak}"')
        if rc != 0:
            raise DeployError(f"备份失败 {remote}: {berr}")
        log(f"BAK {remote_rel} -> {posixpath.basename(bak)} :: " + bout.replace("\n", " | "))
    else:
        log(f"BAK {remote_rel} ABSENT（新文件）")
    tmp = f"{remote}.tmp-0823"
    try:
        sftp.put(local, tmp)
    except Exception as e:
        remote_run(c, f'rm -f "{tmp}"')
        raise DeployError(f"sftp 上传失败 {local_rel}: {e}")
    rc, out, err = remote_run(
        c, f'mv -f "{tmp}" "{remote}" && chown www:www "{remote}" && chmod 644 "{remote}"')
    if rc != 0:
        remote_run(c, f'rm -f "{tmp}"')
        raise DeployError(f"原子替换失败 {remote_rel}: {err}")
    rsha = remote_sha(c, remote)
    rsize = remote_size(c, remote)
    if rsha != lsha or rsize != lsize:
        raise DeployError(f"上传回读不一致 {remote_rel}: local={lsha}/{lsize} remote={rsha}/{rsize}")
    log(f"UPLOAD {remote_rel} local={lsha} remote={rsha} size={lsize} OK")
    return rsha, lsize


def http_open(url, method="GET", headers=None, timeout=120):
    h = {
        "User-Agent": "Jmail-Deploy-0823/1",
        "Cache-Control": "no-cache",
        "Pragma": "no-cache",
        "Accept-Encoding": "identity",
    }
    if headers:
        h.update(headers)
    req = urllib.request.Request(url, method=method, headers=h)
    return urllib.request.urlopen(req, timeout=timeout)


def http_get(url, timeout=120):
    with http_open(url, "GET", timeout=timeout) as r:
        if r.status != 200:
            raise DeployError(f"GET {url} -> HTTP {r.status}")
        return r.read(), {k.lower(): v for k, v in r.headers.items()}


def http_head(url, timeout=60):
    with http_open(url, "HEAD", timeout=timeout) as r:
        if r.status != 200:
            raise DeployError(f"HEAD {url} -> HTTP {r.status}")
        h = {k.lower(): v for k, v in r.headers.items()}
        return r.status, h


def range_part(url, a, b):
    req = urllib.request.Request(url, headers={
        "User-Agent": "Jmail-Deploy-0823/1",
        "Range": f"bytes={a}-{b}",
        "Cache-Control": "no-cache",
        "Accept-Encoding": "identity",
    })
    with urllib.request.urlopen(req, timeout=300) as r:
        if r.status not in (200, 206):
            raise DeployError(f"Range {url} -> HTTP {r.status}")
        data = r.read()
    if len(data) != b - a + 1:
        raise DeployError(f"Range 短读 {url} {a}-{b}: {len(data)}")
    return data


def range_sha(url, size, parts=16):
    step = (size + parts - 1) // parts
    jobs = [(i * step, min(size - 1, (i + 1) * step - 1)) for i in range(parts) if i * step <= size - 1]
    with cf.ThreadPoolExecutor(parts) as ex:
        data = list(ex.map(lambda ab: range_part(url, ab[0], ab[1]), jobs))
    return sha_bytes(b"".join(data)), sum(len(x) for x in data)


def verify_artifacts_online():
    bad = 0
    ok = 0
    for rel, size, sha, remote_rel, _up in ARTIFACTS:
        assert_local(rel, size, sha)
        url = f"{BASE}/{remote_rel}"
        try:
            st, hdr = http_head(url)
            cl = int(hdr.get("content-length", "-1"))
            gsha, glen = range_sha(url, size)
            good = st == 200 and cl == size and glen == size and gsha == sha
        except Exception as e:
            log(f"ARTIFACT FAIL {remote_rel}: {e}")
            bad += 1
            continue
        log(f"ARTIFACT {'PASS' if good else 'FAIL'} {remote_rel} URL={url} HEAD={st} CL={cl} GET={glen} SHA={gsha}")
        if good:
            ok += 1
        else:
            bad += 1
    log(f"ARTIFACTS-0823-RESULT={'PASS' if bad == 0 else 'FAIL'} ok={ok} bad={bad}")
    return bad == 0


def verify_local_manifests():
    run_proc([sys.executable, SIGN_LATEST, "--verify-only"])
    run_proc([sys.executable, WRITE_HARMONY, "--verify-only"])
    run_proc([sys.executable, OTA_SCRIPT, "verify-local",
              "--manifest", os.path.join(MOBILE_DIR, "manifest.json"),
              "--sig", os.path.join(MOBILE_DIR, "manifest.json.sig")])
    log("LOCAL-MANIFESTS-0823-IDENTITY=PASS")


def verify_mobile_manifest_online():
    lm = open(os.path.join(MOBILE_DIR, "manifest.json"), "rb").read()
    ls = open(os.path.join(MOBILE_DIR, "manifest.json.sig"), "rb").read()
    rm, hm = http_get(f"{BASE}/ota/mobile/manifest.json")
    rs, hs = http_get(f"{BASE}/ota/mobile/manifest.json.sig")
    if rm != lm or rs != ls:
        raise DeployError("线上 mobile manifest/.sig 与本地字节不一致")
    if "no-cache" not in hm.get("cache-control", "").lower():
        raise DeployError("线上 mobile manifest 缺 Cache-Control: no-cache")
    if "no-cache" not in hs.get("cache-control", "").lower():
        raise DeployError("线上 mobile .sig 缺 Cache-Control: no-cache")
    text = rm.decode("utf-8")
    if HAP_SHA not in text or APK64_SHA not in text or APKV7_SHA not in text:
        raise DeployError("线上 mobile manifest 缺 0.8.23 产物 sha")
    if EXE_SHA in text:
        raise DeployError("线上 mobile manifest 不应引用 exe sha")
    run_proc([sys.executable, OTA_SCRIPT, "verify-online", "--channel", "stable", "--local-dir", MOBILE_DIR])
    log(f"MOBILE-MANIFEST-ONLINE-0823=PASS sha={sha_bytes(rm)} sig={sha_bytes(rs)}")
    return rm, rs


def verify_latest_harmony_online():
    lp = local_path("website/update/latest-harmony.json")
    lb = open(lp, "rb").read()
    rb, hdr = http_get(f"{BASE}/update/latest-harmony.json")
    if rb != lb:
        raise DeployError("线上 latest-harmony.json 与本地字节不一致")
    if "no-cache" not in hdr.get("cache-control", "").lower():
        raise DeployError("线上 latest-harmony.json 缺 Cache-Control: no-cache")
    m = json.loads(rb.decode("utf-8"))
    if m.get("version") != "0.8.23" or m.get("versionCode") != 36:
        raise DeployError("latest-harmony 版本字段不符")
    if m.get("sha256") != HAP_SHA or m.get("size") != str(HAP_SIZE):
        raise DeployError("latest-harmony 的 sha256/size 字段与 HAP 不一致")
    st, hh = http_head(m["url"])
    if int(hh.get("content-length", "-1")) != HAP_SIZE:
        raise DeployError("latest-harmony 指向的 HAP HEAD Content-Length 不符")
    log(f"LATEST-HARMONY-ONLINE-0823=PASS sha={sha_bytes(rb)} bytes={len(rb)} HAP_HEAD={st}")
    return rb


def verify_latest_online():
    lp = local_path("website/update/latest.json")
    lb = open(lp, "rb").read()
    rb, hdr = http_get(f"{BASE}/update/latest.json")
    if rb != lb:
        raise DeployError("线上 latest.json 与本地字节不一致")
    cc = hdr.get("cache-control", "").lower()
    if "no-cache" not in cc or "must-revalidate" not in cc:
        raise DeployError(f"线上 latest.json Cache-Control 不符: {cc!r}")
    if b"\r" in rb:
        raise DeployError("线上 latest.json 含 CR")
    m = json.loads(rb.decode("utf-8"))
    if m.get("version") != "0.8.23" or m.get("sha256") != EXE_SHA:
        raise DeployError("latest.json 版本或 0.8.23 exe sha256 字段不符")
    if m.get("url") != "https://jmail.cn/downloads/Jmail-0.8.23.exe":
        raise DeployError("latest.json url 字段不符")
    notes = m.get("notes", "")
    for term in ("0.8.23", "清理诊断埋点", "R-20261223-004", "SMTP 端口", "R-20261222-001",
                 "无 COPYUID", "撞键降级", "显式错误 toast", "C3 复验 PASS", "12 行",
                 "聚合展开", "HTML", "暗色", "NOT_RUN", "UNVERIFIED", "选择器底色",
                 "签名收口", "360", "versionCode 80203", "versionCode 36"):
        if term not in notes:
            raise DeployError(f"latest.json notes 缺 {term}")
    st, hh = http_head(m["url"])
    if int(hh.get("content-length", "-1")) != EXE_SIZE:
        raise DeployError("latest.json 指向的 exe HEAD Content-Length 不符")
    log(f"ONLINE-LATEST-0823-RESULT=PASS sha={sha_bytes(rb)} bytes={len(rb)} EXE_HEAD={st}")
    return rb


def cmd_replace(c, sftp, ts):
    before = redline_snapshot(c)
    for local_rel, size, sha, remote_rel, do_upload in ARTIFACTS:
        if not do_upload:
            rsha = remote_sha(c, f"{ROOT}/{remote_rel}")
            rsize = remote_size(c, f"{ROOT}/{remote_rel}")
            if rsha != sha or rsize != size:
                raise DeployError(f"线上字节与本地不符 {remote_rel}: {rsha}/{rsize}")
            log(f"UNCHANGED-VERIFIED {remote_rel} remote={rsha} size={rsize} OK")
            continue
        upload_atomic(c, sftp, local_rel, remote_rel, ts)
    redline_verify(c, before)
    if not verify_artifacts_online():
        raise DeployError("四产物线上回读 FAIL")
    log("REPLACE-0823-RESULT=PASS")


def cmd_manifests(c, sftp, ts):
    before = redline_snapshot(c)
    log("HARD-ORDER 1/3: verify-artifacts（未通过不得切清单）")
    if not verify_artifacts_online():
        raise DeployError("硬序失败：四产物未全部 200/sha 对齐，拒绝切清单")
    log("HARD-ORDER 1/3 PASS")
    log("HARD-ORDER 2/3: 本地三清单身份与签名复验")
    verify_local_manifests()
    log("HARD-ORDER 2/3 PASS")
    log("HARD-ORDER 3/3: mobile manifest → latest-harmony → latest.json 逐步切换并回读")
    upload_atomic(c, sftp, "evidence/release-0823/ota-mobile-manifest/manifest.json", "ota/mobile/manifest.json", ts)
    upload_atomic(c, sftp, "evidence/release-0823/ota-mobile-manifest/manifest.json.sig", "ota/mobile/manifest.json.sig", ts)
    verify_mobile_manifest_online()
    upload_atomic(c, sftp, "website/update/latest-harmony.json", "update/latest-harmony.json", ts)
    verify_latest_harmony_online()
    upload_atomic(c, sftp, "website/update/latest.json", "update/latest.json", ts)
    verify_latest_online()
    redline_verify(c, before)
    log("MANIFESTS-0823-RESULT=PASS")


def cmd_verify_manifests():
    verify_mobile_manifest_online()
    verify_latest_harmony_online()
    verify_latest_online()
    log("VERIFY-MANIFESTS-0823-RESULT=PASS")


def cmd_website(c, sftp, ts):
    before = redline_snapshot(c)
    log("WEBSITE PRECHECK: 四产物与三清单必须先已上线并通过回读")
    if not verify_artifacts_online():
        raise DeployError("WEBSITE 前置失败：四产物未通过")
    verify_mobile_manifest_online()
    verify_latest_harmony_online()
    verify_latest_online()
    for local_rel, remote_rel in WEBSITE_FILES:
        upload_atomic(c, sftp, local_rel, remote_rel, ts)
    redline_verify(c, before)
    log("WEBSITE-0823-RESULT=PASS")


def main():
    ap = argparse.ArgumentParser(description="Jmail 0.8.23 发布部署")
    ap.add_argument("stage", choices=["replace", "manifests", "website",
                                      "verify-artifacts", "verify-manifests"])
    args = ap.parse_args()
    init_log(args.stage)
    try:
        if args.stage == "verify-artifacts":
            if not verify_artifacts_online():
                raise DeployError("verify-artifacts FAIL")
            return 0
        if args.stage == "verify-manifests":
            cmd_verify_manifests()
            return 0
        ts = time.strftime("%Y%m%d%H%M%S")
        c, sftp = connect()
        try:
            if args.stage == "replace":
                cmd_replace(c, sftp, ts)
            elif args.stage == "manifests":
                cmd_manifests(c, sftp, ts)
            else:
                cmd_website(c, sftp, ts)
        finally:
            try:
                sftp.close()
            finally:
                c.close()
        return 0
    except Exception as e:
        log(f"DEPLOY-0823-ERROR {e}")
        log("DEPLOY-0823-RESULT=FAIL")
        return 2
    finally:
        close_log()


if __name__ == "__main__":
    sys.exit(main())
