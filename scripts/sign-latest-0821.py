#!/usr/bin/env python3
"""0.8.21 latest.json 生成（唯一签名路径，输出直接落 website/update/latest.json）
  1) minisign -S -l 对 canonical (url\nsha256\nversion\npub_date, no trailing newline) 签名
  2) python json.dumps(ensure_ascii=False, indent=4) 组装清单（signature/notes 由序列化器转义）
  3) minisign -V 双验：①对 canon 原文验签 ②客户端同路径：从清单 signature 还原字节 + 由清单四字段重建 canonical → 验签

用法：
  python scripts/sign-latest-0821.py              生成并双验（会重签，仅执行一次）
  python scripts/sign-latest-0821.py --verify-only 只读复验已有 website/update/latest.json（不改字节）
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
EXE = os.path.join(REPO, "releases", "v0.8.21", "Jmail-0.8.21.exe")
OUTDIR = os.path.join(REPO, "website", "update")
OUT = os.path.join(OUTDIR, "latest.json")
VERIFYDIR = os.path.join(REPO, "evidence", "release-0821", "latest", "verify")
VERSION = "0.8.21"
EXPECT_SHA = "a9878440e8abc9a8ffe3bb5591d48855dcd2f3c8d03eeebc0a03628f5ccac25f"
EXPECT_SIZE = 21274112
PUB_DATE = os.environ.get("JMAIL_RELEASE_DATE") or "2026-12-21"
URL = "https://jmail.cn/downloads/Jmail-0.8.21.exe"
NOTES = (
    "v0.8.21（hotfix，仅 P0，池 R-20261220-007）："
    "IMAP 大 literal 3s 整段超时修复——改为进度型空闲超时（首字节与 chunk 间空闲 3s，每收到数据重置），"
    "总预算 max(60s, n/256KiB/s) 封顶 600s；声明上限 256MiB（超限先拒绝不分配）；64KiB 流式追加不再整块预分配；"
    "控制行 30s 空闲；读循环支持取消旗标（置位即丢连接）。28.9MB 级大邮件在慢网不再被误杀「字面量读取超时」。"
    "单文件夹同步失败不再拖垮整账户：单夹失败自动重连重试一次，仍失败该夹标记未同步可重试，"
    "本轮任一夹成功即部分成功（folders_failed=N），仅全失败才报错；鸿蒙添加账号向导不再因 Sent/Drafts 失败停在「添加账号失败」。"
    "顺带修复中文 Subject 头行的字节切片 panic（同步解码时整个 sync 任务崩溃）。"
    "cargo 全绿（jmail-protocol 102 / jmail-mail 74 / jmail-sync 63 / jmail-api 67 通过）；"
    "P0 证据 = core 单测/集成 + Windows 测试机 Windows 同 core 端到端；鸿蒙真机 P0 UI 整链因公网 TLS mock 带宽受限记 BLOCKED/NETWORK，不伪 PASS。"
    "升级须知：Windows 0.8.17/0.8.18/0.8.19/0.8.20 用户可应用内升级到 0.8.21（N-1/N-2 升级回归以 Windows 测试机 实测回填为准）；"
    "0.8.15/0.8.16 仍需救生包（Jmail-Upgrade-Fix.cmd 保持）或手动覆盖；"
    "360 等安全软件可能拦截（HEUR/QVM 误报，包暂未代码签名），允许/加入信任区/稍后重试。"
    "Android：0.8.19 及更早为 debug 签名，需先备份数据 → 卸载旧版 → 重装（清数据）；0.8.20 起可应用内升级。"
    "Harmony：当前 HAP 为调试签名 profile，仅 2 个登记调试设备 UDID 可安装；非登记设备/普通用户无法本地安装"
    "（系统文件管理/系统确认不能绕过 UDID 白名单）；AppGallery 上架延后；0.8.20 起支持应用内检查/验签/下载及保存引导。"
    "已知问题/未验项：Harmony 用例8 NOT_RUN（断点续传）、强制更新态（minVersion）NOT_RUN、断网负路径 NOT_RUN"
    "（WiFi adb/hdc 红线约束）、保存后「去安装」best-effort 不记安装成功；"
    "Windows 测试机 失败态 WM_CLOSE 20s 未退出 NOTE/UNVERIFIED、SWAP_VERIFY_FAILED 回滚路径 NOT_RUN（SHA_MISMATCH 路径已验）。"
    "范围说明：Windows 三项需求（发件人列字重 / VIP 金色徽章 / 拖拽多选批量移动）顺延 0.8.22，本版不含。"
    "三端同版本 0.8.21（Android versionCode 80201，鸿蒙 versionCode 34）。"
)
EXPECTED_KEYS = ["$comment", "version", "pub_date", "notes", "min_version", "url", "sha256", "signature"]
REQUIRED_NOTE_TERMS = (
    "用例8 NOT_RUN", "WM_CLOSE 20s", "NOTE/UNVERIFIED", "强制更新态", "NOT_RUN",
    "断网负路径", "SWAP_VERIFY_FAILED 回滚路径 NOT_RUN",
    "调试签名 profile", "2 个登记调试设备", "卸载旧版", "debug 签名", "360",
    "进度型空闲超时", "folders_failed", "顺延 0.8.22",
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
    canon_file = os.path.join(VERIFYDIR, "canon0821.txt")
    sig_file = os.path.join(VERIFYDIR, "canon0821.txt.minisig")
    sig_from_manifest = os.path.join(VERIFYDIR, "sig-from-latest-0821.txt")
    canon_from_manifest = os.path.join(VERIFYDIR, "canon-from-latest-0821.txt")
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
    canon_file = os.path.join(VERIFYDIR, "canon0821.txt")
    sig_file = os.path.join(VERIFYDIR, "canon0821.txt.minisig")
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
    comment = (f"v{VERSION} 由 scripts/sign-latest-0821.py 按唯一签名路径生成（minisign -S -l → python json.dumps(ensure_ascii=False) → minisign -V）；"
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
    ap = argparse.ArgumentParser(description="0.8.21 latest.json 唯一签名路径生成/复验")
    ap.add_argument("--verify-only", action="store_true", help="只读复验 website/update/latest.json（不重签）")
    args = ap.parse_args()
    rc = verify_existing() if args.verify_only else generate()
    if rc != 0:
        return rc
    print("SIGN-LATEST-RESULT=PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
