#!/usr/bin/env python3
"""Jmail 0.8.21 部署脚本（S2/S3/S4；不自动发布、不自动重试、不做回滚）。

硬序（docs/08-engineering-release.md §7.3.2）：
  verify-artifacts（四产物线上 HEAD 200 + 16 路 Range GET sha256 对齐）
  → 才允许 manifests 切换（/ota/mobile → latest-harmony → latest）
  → 每步立即回读。

子命令：
  artifacts        上传四产物到 /downloads/ 并做线上 HEAD/Range/sha 回读（不碰清单）
  manifests        先强制 verify-artifacts；再切 mobile manifest+.sig、latest-harmony、latest；逐步回读
  website          S4：先复验四产物与三份清单已上线；再上传 website 10 文件
  verify-artifacts 只读复验四产物
  verify-manifests 只读复验三份线上清单（含 mobile 验签与 latest 字段/notes）

不打印密钥/口令；token 不涉及。任何一步 FAIL 立即非零退出，不自动重试。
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
import urllib.error
import urllib.request

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
HOST, PORT, USER = "<DEPLOY_HOST>", 22, "root"
KEY = r"<DEPLOY_KEY>"
ROOT = "<WEBROOT>"
EVID = os.path.join(REPO, "evidence", "release-0821", "go-0821")
BASE = "https://jmail.cn"
MOBILE_DIR = os.path.join(REPO, "evidence", "release-0821", "ota-mobile-manifest")
OTA_SCRIPT = os.path.join(REPO, "scripts", "ota-mobile-manifest.py")
SIGN_LATEST = os.path.join(REPO, "scripts", "sign-latest-0821.py")
WRITE_HARMONY = os.path.join(REPO, "scripts", "write-latest-harmony-0821.py")
MINISIGN = os.path.join(REPO, "core", ".tools", "minisign", "minisign-win64", "minisign.exe")
PUBKEY = os.path.join(os.path.dirname(REPO), "secrets-vault", "jmail", "minisign", "minisign.pub")

ARTIFACTS = [
    ("releases/v0.8.21/Jmail-0.8.21.exe", "Jmail-0.8.21.exe", 21274112,
     "a9878440e8abc9a8ffe3bb5591d48855dcd2f3c8d03eeebc0a03628f5ccac25f", "downloads/Jmail-0.8.21.exe"),
    ("releases/v0.8.21/Jmail-0.8.21-cn-arm64.apk", "Jmail-0.8.21-cn-arm64.apk", 26165659,
     "699b8cfa02a298ea20f6efa1b2e10a9ab1ce583a8fc7a6cfcc5b413346f05f6e", "downloads/Jmail-0.8.21-cn-arm64.apk"),
    ("releases/v0.8.21/Jmail-0.8.21-cn-armv7.apk", "Jmail-0.8.21-cn-armv7.apk", 20745833,
     "58a1974a1ee333ff0c2e091cc21a1dd02af1b8bf6d7103e03824a3f37a090a59", "downloads/Jmail-0.8.21-cn-armv7.apk"),
    ("releases/v0.8.21/Jmail-0.8.21-harmony-signed.hap", "Jmail-0.8.21-harmony-signed.hap", 22216753,
     "ed99ce8458f424fc07e98f53dc91f111112879f834029aa2291ad02f90b4a77f", "downloads/Jmail-0.8.21-harmony-signed.hap"),
]
MOBILE_MANIFEST_SHA = "7135c4ff5d28637797cd8d6f9bcd8bddc51e6d33e1f3cea966128f91891a49ac"
MOBILE_SIG_SHA = "bc7004f890973cebcdd37dbe6dfca15084f6bbb96f4deafd0fc92c7b57ed6d66"
LATEST_SHA = "a05e51cf301cdf702ac14b88d730d49ff15f0102f63510d58d7f69ff012e82ef"
LATEST_BYTES = 3399
LATEST_HARMONY_SHA = "2cb258104575fe7b31dfc159e017c41312bddf58c519c33776074900b343d14a"
LATEST_HARMONY_BYTES = 1806
WEBSITE_FILES = [
    ("website/downloads/SHA256SUMS", "downloads/SHA256SUMS"),
    ("website/assets/i18n.js", "assets/i18n.js"),
    ("website/download.html", "download.html"),
    ("website/changelog.html", "changelog.html"),
    ("website/index.html", "index.html"),
    ("website/manual.html", "manual.html"),
    ("website/docs.html", "docs.html"),
    ("website/features.html", "features.html"),
    ("website/compare.html", "compare.html"),
    ("website/contributing.html", "contributing.html"),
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
    LOG = open(os.path.join(EVID, f"deploy-0821-{stage}-{ts}.log"), "w", encoding="utf-8")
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
        bak = f"{remote}.bak-0821-{ts}"
        rc, bout, berr = remote_run(c, f'cp -a "{remote}" "{bak}" && sha256sum "{remote}" "{bak}"')
        if rc != 0:
            raise DeployError(f"备份失败 {remote}: {berr}")
        log(f"BAK {remote_rel} -> {posixpath.basename(bak)} :: " + bout.replace("\n", " | "))
    else:
        log(f"BAK {remote_rel} ABSENT（新文件）")
    tmp = f"{remote}.tmp-0821"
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
        "User-Agent": "Jmail-Deploy-0821/1",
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
        "User-Agent": "Jmail-Deploy-0821/1",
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
    for rel, name, size, sha, remote_rel in ARTIFACTS:
        assert_local(rel, size, sha)
        url = f"{BASE}/{remote_rel}"
        try:
            st, hdr = http_head(url)
            cl = int(hdr.get("content-length", "-1"))
            gsha, glen = range_sha(url, size)
            good = st == 200 and cl == size and glen == size and gsha == sha
        except Exception as e:
            log(f"ARTIFACT FAIL {name}: {e}")
            bad += 1
            continue
        log(f"ARTIFACT {'PASS' if good else 'FAIL'} {name} URL={url} HEAD={st} CL={cl} GET={glen} SHA={gsha}")
        if good:
            ok += 1
        else:
            bad += 1
    log(f"ARTIFACTS-0821-RESULT={'PASS' if bad == 0 else 'FAIL'} ok={ok} bad={bad}")
    return bad == 0


def verify_local_manifests():
    run_proc([sys.executable, SIGN_LATEST, "--verify-only"])
    run_proc([sys.executable, WRITE_HARMONY, "--verify-only"])
    run_proc([sys.executable, OTA_SCRIPT, "verify-local",
              "--manifest", os.path.join(MOBILE_DIR, "manifest.json"),
              "--sig", os.path.join(MOBILE_DIR, "manifest.json.sig")])
    assert_local("website/update/latest.json", LATEST_BYTES, LATEST_SHA)
    assert_local("website/update/latest-harmony.json", LATEST_HARMONY_BYTES, LATEST_HARMONY_SHA)
    assert_local("evidence/release-0821/ota-mobile-manifest/manifest.json", sha=MOBILE_MANIFEST_SHA)
    assert_local("evidence/release-0821/ota-mobile-manifest/manifest.json.sig", sha=MOBILE_SIG_SHA)
    log("LOCAL-MANIFESTS-IDENTITY=PASS")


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
    if "0.8.22" in text or "/qa" in text or "verify2" in text:
        raise DeployError("线上 mobile manifest 含 0.8.22 / /qa / verify2 测试残留")
    run_proc([sys.executable, OTA_SCRIPT, "verify-online", "--channel", "stable", "--local-dir", MOBILE_DIR])
    log(f"MOBILE-MANIFEST-ONLINE=PASS sha={sha_bytes(rm)} sig={sha_bytes(rs)}")


def verify_latest_harmony_online():
    lp = local_path("website/update/latest-harmony.json")
    lb = open(lp, "rb").read()
    rb, hdr = http_get(f"{BASE}/update/latest-harmony.json")
    if rb != lb:
        raise DeployError("线上 latest-harmony.json 与本地字节不一致")
    if "no-cache" not in hdr.get("cache-control", "").lower():
        raise DeployError("线上 latest-harmony.json 缺 Cache-Control: no-cache")
    m = json.loads(rb.decode("utf-8"))
    if m.get("version") != "0.8.21" or m.get("versionCode") != 34:
        raise DeployError("latest-harmony 版本字段不符")
    if m.get("sha256") != ARTIFACTS[3][3] or m.get("size") != str(ARTIFACTS[3][2]):
        raise DeployError("latest-harmony 的 sha256/size 字段与 HAP 不一致")
    if m.get("file") != "Jmail-0.8.21-harmony-signed.hap":
        raise DeployError("latest-harmony file 字段不符")
    notes = m.get("notes", "")
    if "可应用内升级" in notes or "N-1/N-2" in notes:
        raise DeployError("latest-harmony notes 出现 Windows 升级误导")
    for term in ("0.8.20 起提供应用内检查更新", "调试签名 profile", "AppGallery 上架延后"):
        if term not in notes:
            raise DeployError(f"latest-harmony notes 缺 {term}")
    st, hh = http_head(m["url"])
    if int(hh.get("content-length", "-1")) != ARTIFACTS[3][2]:
        raise DeployError("latest-harmony 指向的 HAP HEAD Content-Length 不符")
    log(f"LATEST-HARMONY-ONLINE=PASS sha={sha_bytes(rb)} bytes={len(rb)} HAP_HEAD={st}")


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
    if m.get("version") != "0.8.21" or m.get("sha256") != ARTIFACTS[0][3]:
        raise DeployError("latest.json 版本或 exe sha256 字段不符")
    if m.get("url") != "https://jmail.cn/downloads/Jmail-0.8.21.exe":
        raise DeployError("latest.json url 字段不符")
    notes = m.get("notes", "")
    required = ("用例8 NOT_RUN", "WM_CLOSE 20s", "NOTE/UNVERIFIED", "强制更新态",
                "断网负路径", "SWAP_VERIFY_FAILED 回滚路径 NOT_RUN",
                "调试签名 profile", "2 个登记调试设备", "卸载旧版", "debug 签名", "360",
                "进度型空闲超时", "folders_failed", "顺延 0.8.22")
    for term in required:
        if term not in notes:
            raise DeployError(f"latest.json notes 缺 {term}")
    st, hh = http_head(m["url"])
    if int(hh.get("content-length", "-1")) != ARTIFACTS[0][2]:
        raise DeployError("latest.json 指向的 exe HEAD Content-Length 不符")
    log(f"ONLINE-LATEST-RESULT=PASS sha={sha_bytes(rb)} bytes={len(rb)} EXE_HEAD={st}")


def cmd_artifacts(c, sftp, ts):
    before = redline_snapshot(c)
    for local_rel, name, size, sha, remote_rel in ARTIFACTS:
        assert_local(local_rel, size, sha)
        upload_atomic(c, sftp, local_rel, remote_rel, ts)
    redline_verify(c, before)
    if not verify_artifacts_online():
        raise DeployError("四产物线上回读 FAIL")
    log("S2-ARTIFACTS-RESULT=PASS")


def cmd_manifests(c, sftp, ts):
    before = redline_snapshot(c)
    log("HARD-ORDER 1/3: verify-artifacts（未通过不得切清单）")
    if not verify_artifacts_online():
        raise DeployError("硬序失败：四产物未全部 200/sha 对齐，拒绝切清单")
    log("HARD-ORDER 1/3 PASS")
    log("HARD-ORDER 2/3: 本地清单身份与签名复验")
    verify_local_manifests()
    log("HARD-ORDER 2/3 PASS")
    log("HARD-ORDER 3/3: 切清单并按 mobile → latest-harmony → latest 顺序逐步回读")
    upload_atomic(c, sftp, "evidence/release-0821/ota-mobile-manifest/manifest.json.sig",
                  "ota/mobile/manifest.json.sig", ts)
    upload_atomic(c, sftp, "evidence/release-0821/ota-mobile-manifest/manifest.json",
                  "ota/mobile/manifest.json", ts)
    verify_mobile_manifest_online()
    upload_atomic(c, sftp, "website/update/latest-harmony.json", "update/latest-harmony.json", ts)
    verify_latest_harmony_online()
    upload_atomic(c, sftp, "website/update/latest.json", "update/latest.json", ts)
    verify_latest_online()
    redline_verify(c, before)
    log("MANIFESTS-0821-RESULT=PASS")


def cmd_verify_manifests():
    verify_mobile_manifest_online()
    verify_latest_harmony_online()
    verify_latest_online()
    log("VERIFY-MANIFESTS-0821-RESULT=PASS")


def cmd_website(c, sftp, ts):
    before = redline_snapshot(c)
    log("S4 PRECHECK: 四产物与三份清单必须先已上线并通过回读")
    if not verify_artifacts_online():
        raise DeployError("S4 前置失败：四产物未通过")
    verify_mobile_manifest_online()
    verify_latest_harmony_online()
    verify_latest_online()
    for local_rel, remote_rel in WEBSITE_FILES:
        upload_atomic(c, sftp, local_rel, remote_rel, ts)
    redline_verify(c, before)
    log("S4-UPLOAD-RESULT=PASS fails=0")


def main():
    ap = argparse.ArgumentParser(description="Jmail 0.8.21 部署（S2 产物 / S3 清单 / S4 website）")
    ap.add_argument("stage", choices=["artifacts", "manifests", "website", "verify-artifacts", "verify-manifests"])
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
            if args.stage == "artifacts":
                cmd_artifacts(c, sftp, ts)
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
        log(f"DEPLOY-0821-ERROR {e}")
        log("DEPLOY-0821-RESULT=FAIL")
        return 2
    finally:
        close_log()


if __name__ == "__main__":
    sys.exit(main())
