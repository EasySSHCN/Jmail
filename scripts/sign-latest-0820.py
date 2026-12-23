#!/usr/bin/env python3
"""0.8.20 latest.json 生成（唯一签名路径，输出直接落 website/update/latest.json）
  1) minisign -S -l 对 canonical (url\nsha256\nversion\npub_date, no trailing newline) 签名
  2) python json.dumps(ensure_ascii=False, indent=4) 组装清单（signature/notes 由序列化器转义）
  3) minisign -V 双验：①对 canon 原文验签 ②客户端同路径：从清单 signature 还原字节 + 由清单四字段重建 canonical → 验签

用法：
  python scripts/sign-latest-0820.py              生成并双验（会重签，仅执行一次）
  python scripts/sign-latest-0820.py --verify-only 只读复验已有 website/update/latest.json（不改字节）
"""
import argparse
import hashlib
import json
import os
import subprocess
import sys

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
WORKSPACE = os.path.dirname(REPO)
VAULT = os.path.join(WORKSPACE, "secrets-vault", "jmail", "minisign")
MINISIGN = os.path.join(REPO, "core", ".tools", "minisign", "minisign-win64", "minisign.exe")
KEY = os.path.join(VAULT, "minisign.key")
PUB = os.path.join(VAULT, "minisign.pub")
PASSFILE = os.path.join(VAULT, "MINISIGN_PASSWORD")
EXE = os.path.join(REPO, "releases", "v0.8.20", "Jmail-0.8.20.exe")
OUTDIR = os.path.join(REPO, "website", "update")
OUT = os.path.join(OUTDIR, "latest.json")
VERIFYDIR = os.path.join(REPO, "evidence", "release-0820", "latest", "verify")
VERSION = "0.8.20"
EXPECT_SHA = "62c7df21a6a5220873daaffb4b33f3ffaede22eb16e4b98c75c5f0a1b1028015"
EXPECT_SIZE = 21270016
PUB_DATE = os.environ.get("JMAIL_RELEASE_DATE") or "2026-12-20"
URL = "https://jmail.cn/downloads/Jmail-0.8.20.exe"
NOTES = (
    "v0.8.20（桌面修复与移动 OTA）：桌面端延续 0.8.19 已发布的体验修复——分隔栏拖动只重分配相邻两栏（R-20261219-005），"
    "纯文本邮件不显示「显示图片」按钮/无用说明（R-20261219-008），隐私阻断文案改人话（R-20261219-009），"
    "退出 ghost tray 修复（R-20261219-010）；包含独立进程 updater、single-instance 升级时序与 jmail.old.exe 清理加固。"
    "移动端 OTA（M1–M3b）：Android 支持应用内检查/验签/下载并在系统确认后安装，0.8.20 起切换 release 证书；"
    "Harmony 支持应用内检查/验签/下载（暂停/恢复/取消/重试/Range 续传）、sha256/大小/HAP module 校验、"
    "系统文件选择器保存及安装引导（不做应用内直接安装）。"
    "升级须知：Windows 0.8.17/0.8.18/0.8.19 用户可应用内升级到 0.8.20（N-1/N-2 已实测），"
    "0.8.15/0.8.16 仍需一次性救生包或手动覆盖到 0.8.17+；部分用户可能遇 360 拦截（待签名/申诉）。"
    "Android 0.8.19 及更早为 debug 签名，0.8.20 起切 release 证书（包名相同、证书不同），"
    "需先备份数据 → 卸载旧版 → 重装 0.8.20（清数据）；0.8.20 起可复用 release 证书应用内升级。"
    "Harmony 0.8.19 及更早无 OTA 逻辑，须从官网下载/手动安装；当前 0.8.20 HAP 为调试签名 profile"
    "（仅 2 个登记调试设备 UDID 可安装；普通设备安装受限，非登记设备无法本地安装；"
    "系统文件管理/系统确认安装不能绕过 UDID 白名单），登记设备上的普通用户需经系统文件管理/系统确认安装"
    "（应用不能代码安装）；AppGallery 上架延后；0.8.20 阶段提供应用内下载+保存+引导。"
    "已知问题/未验项：Harmony 用例8 断点续传 NOT_RUN、强制更新态 NOT_RUN、断网负路径 NOT_RUN、"
    "保存后「去安装」best-effort 不记安装成功；Windows 测试机 失败态 WM_CLOSE 20s NOTE/UNVERIFIED、"
    "SWAP_VERIFY_FAILED 回滚路径 NOT_RUN（SHA_MISMATCH 路径已验）。"
    "三端同版本 0.8.20（Android versionCode 80200，鸿蒙 versionCode 33）。"
)
EXPECTED_KEYS = ["$comment", "version", "pub_date", "notes", "min_version", "url", "sha256", "signature"]
REQUIRED_NOTE_TERMS = (
    "用例8 断点续传 NOT_RUN", "WM_CLOSE 20s NOTE/UNVERIFIED", "强制更新态 NOT_RUN",
    "断网负路径 NOT_RUN", "SWAP_VERIFY_FAILED 回滚路径 NOT_RUN",
    "调试签名 profile", "2 个登记调试设备", "卸载旧版", "debug 签名", "360",
)


def sha256(p):
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def run(cmd, stdin=None):
    r = subprocess.run(cmd, input=stdin, capture_output=True)
    return r.returncode, r.stdout.decode("utf-8", "replace"), r.stderr.decode("utf-8", "replace")


def verify_existing():
    """只读复验 OUT；不改动 latest.json。"""
    for p, label in ((MINISIGN, "minisign"), (PUB, "minisign.pub"), (OUT, "latest.json")):
        if not os.path.isfile(p):
            print(f"{label.upper()}-MISSING {p}")
            return 1
    raw = open(OUT, "rb").read()
    if b"\r" in raw:
        print("MANIFEST-CR-FAIL")
        return 4
    try:
        m = json.loads(raw.decode("utf-8"))
    except Exception as e:
        print("MANIFEST-JSON-FAIL", e)
        return 5
    if list(m.keys()) != EXPECTED_KEYS:
        print("MANIFEST-KEYORDER-FAIL", list(m.keys()))
        return 5
    if m.get("version") != VERSION or m.get("sha256") != EXPECT_SHA or m.get("url") != URL or m.get("pub_date") != PUB_DATE:
        print("MANIFEST-FIELDS-FAIL")
        return 5
    notes = m.get("notes", "")
    missing = [t for t in REQUIRED_NOTE_TERMS if t not in notes]
    if missing:
        print("MANIFEST-NOTES-MISSING", missing)
        return 5
    canonical = f"{m['url']}\n{m['sha256']}\n{m['version']}\n{m['pub_date']}"
    canon_bytes = canonical.encode("utf-8")
    if b"\r" in canon_bytes or canon_bytes.endswith(b"\n"):
        print("CANONICAL-TAIL-FAIL")
        return 5
    os.makedirs(VERIFYDIR, exist_ok=True)
    canon_file = os.path.join(VERIFYDIR, "canon0820.txt")
    sig_file = os.path.join(VERIFYDIR, "canon0820.txt.minisig")
    sig_from_manifest = os.path.join(VERIFYDIR, "sig-from-latest-0820.txt")
    canon_from_manifest = os.path.join(VERIFYDIR, "canon-from-latest-0820.txt")
    with open(canon_file, "wb") as f:
        f.write(canon_bytes)
    with open(sig_from_manifest, "wb") as f:
        f.write(m["signature"].encode("utf-8") + b"\n")
    # 若存在原始 minisign 签名文件，直接使用；否则用清单内 signature 副本
    sig_for_direct = sig_file if os.path.isfile(sig_file) else sig_from_manifest
    rc1, out1, err1 = run([MINISIGN, "-V", "-p", PUB, "-m", canon_file, "-x", sig_for_direct])
    print("VERIFY-DIRECT rc=", rc1, (out1 + err1).strip())
    with open(canon_from_manifest, "wb") as f:
        f.write(canonical.encode("utf-8"))
    rc2, out2, err2 = run([MINISIGN, "-V", "-p", PUB, "-m", canon_from_manifest, "-x", sig_from_manifest])
    print("VERIFY-FROM-MANIFEST rc=", rc2, (out2 + err2).strip())
    if rc1 != 0 or rc2 != 0:
        print("SIGN-LATEST-RESULT=FAIL")
        return 6
    print("LATEST_JSON_SHA256=" + sha256(OUT) + f" BYTES={len(raw)}")
    print("PUB_DATE=" + PUB_DATE)
    return 0


def generate():
    for p, label in ((MINISIGN, "minisign"), (KEY, "minisign.key"), (PUB, "minisign.pub"),
                     (PASSFILE, "password file"), (EXE, "exe")):
        if not os.path.isfile(p):
            print(f"{label.upper()}-MISSING {p}")
            return 1
    sha = sha256(EXE)
    size = os.path.getsize(EXE)
    print(f"EXE={EXE} size={size} sha256={sha}")
    if sha != EXPECT_SHA or size != EXPECT_SIZE:
        print("EXE-IDENTITY-FAIL expected %s/%d" % (EXPECT_SHA, EXPECT_SIZE))
        return 1
    canonical = f"{URL}\n{sha}\n{VERSION}\n{PUB_DATE}"
    canon_bytes = canonical.encode("utf-8")
    if b"\r" in canon_bytes or canon_bytes.endswith(b"\n"):
        print("CANONICAL-TAIL-FAIL")
        return 1
    os.makedirs(VERIFYDIR, exist_ok=True)
    os.makedirs(OUTDIR, exist_ok=True)
    canon_file = os.path.join(VERIFYDIR, "canon0820.txt")
    sig_file = os.path.join(VERIFYDIR, "canon0820.txt.minisig")
    for p in (canon_file, sig_file):
        if os.path.exists(p):
            os.remove(p)
    with open(canon_file, "wb") as f:
        f.write(canon_bytes)
    pw = open(PASSFILE, "r", encoding="utf-8").read().strip()
    rc, out, err = run([MINISIGN, "-S", "-l", "-s", KEY, "-m", canon_file, "-x", sig_file],
                       stdin=(pw + "\n").encode("utf-8"))
    print("SIGN_RC=", rc, out.strip(), err.strip())
    if rc != 0 or not os.path.isfile(sig_file):
        print("SIGN-FAIL")
        return 2
    sig_text = open(sig_file, "rb").read().decode("utf-8")
    sig_text = sig_text.replace("\r\n", "\n").replace("\r", "\n").strip()
    if "\r" in sig_text:
        print("SIG-CR-FAIL")
        return 3
    comment = (f"v{VERSION} 由 scripts/sign-latest-0820.py 按唯一签名路径生成（minisign -S -l → python json.dumps(ensure_ascii=False) → minisign -V）；"
               f"version/pub_date/url/sha256 均为本次实测值，sha256 取自 {os.path.basename(EXE)}（{size:,} B，脱敏后）。"
               "signature 由 minisign Ed25519 legacy 签名。契约见 docs/09 §4.1 与 docs/04 §6.1。")
    manifest = {
        "$comment": comment,
        "version": VERSION,
        "pub_date": PUB_DATE,
        "notes": NOTES,
        "min_version": "0.1.0",
        "url": URL,
        "sha256": sha,
        "signature": sig_text,
    }
    text = json.dumps(manifest, ensure_ascii=False, indent=4)
    data = text.encode("utf-8")
    if b"\r" in data:
        print("MANIFEST-CR-FAIL")
        return 4
    with open(OUT, "wb") as f:
        f.write(data)
    return verify_existing()


def main():
    ap = argparse.ArgumentParser(description="0.8.20 latest.json 唯一签名路径生成/复验")
    ap.add_argument("--verify-only", action="store_true", help="只读复验 website/update/latest.json（不重签）")
    args = ap.parse_args()
    rc = verify_existing() if args.verify_only else generate()
    if rc != 0:
        return rc
    print("SIGN-LATEST-RESULT=PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
