#!/usr/bin/env python3
"""0.8.23 latest.json 生成（唯一签名路径，输出直接落 website/update/latest.json）
  1) minisign -S -l 对 canonical (url\nsha256\nversion\npub_date, no trailing newline) 签名
  2) python json.dumps(ensure_ascii=False, indent=4) 组装清单（signature/notes 由序列化器转义）
  3) minisign -V 双验：①对 canon 原文验签 ②客户端同路径：从清单 signature 还原字节 + 由清单四字段重建 canonical → 验签

用法：
  python scripts/sign-latest-0823.py              生成并双验（会重签，仅执行一次）
  python scripts/sign-latest-0823.py --verify-only 只读复验已有 website/update/latest.json（不改字节）

【0.8.23 适配自 scripts/sign-latest-0822.py；占位已于 2026-12-23 回填（19 处字面/11 个唯一命名 → 0 残留）】
  - EXE：releases/v0.8.23/Jmail-0.8.23.exe（21,494,272 B，脱敏后 sha ebaa1c34…7c8b；含安全页 device not found 修复重打 §8）
  - PUB_DATE：2026-12-23（可用 JMAIL_RELEASE_DATE 覆盖）
  - NOTES：按 docs/0.8.23-发布说明草案.md 与真实变更填写（清理诊断埋点 / 加密选择器 R-20261223-004 /
    SMTP hint / 继承 0.8.22 v4-r2/v5 移动三路径修复 / known issues 如实含 C3 复验 PASS（12 行正文判据）、
    聚合展开/HTML/暗色 NOT_RUN、选择器底色 UNVERIFIED、签名收口待证书、360 表述；撤销多选/拖拽旧 UNVERIFIED 口径）
  - 执行时：先 grep 自检无残留 → generate 唯一路径 → minisign -V 双验 PASS 才可上传。
  - 注意：本脚本会重签并覆盖 website/update/latest.json，按发布窗指令执行（不在预准备阶段运行）。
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
EXE = os.path.join(REPO, "releases", "v0.8.23", "Jmail-0.8.23.exe")
OUTDIR = os.path.join(REPO, "website", "update")
OUT = os.path.join(OUTDIR, "latest.json")
VERIFYDIR = os.path.join(REPO, "evidence", "release-0823", "latest", "verify")
VERSION = "0.8.23"
EXPECT_SHA = "ebaa1c34b5ef6ef5cfce9aa87b6ac0cfdfee49aada3a4f229ac347b4be6a7c8b"
EXPECT_SIZE = 21494272
PUB_DATE = os.environ.get("JMAIL_RELEASE_DATE") or "2026-12-23"
URL = "https://jmail.cn/downloads/Jmail-0.8.23.exe"
NOTES = (
    "v0.8.23（定向修复批，池 R-20261223-004 等）："
    "Windows：清理诊断埋点（0.8.22 v5 诊断件；移除可见 [diag] toast、debug-move.log 文件日志及 diag_move_log 命令/IPC 调用；"
    "已存在的旧 debug-move.log 不自动删除，用户可自行清理）；"
    "继承 0.8.22 v4-r2/v5 移动三路径修复（池 R-20261222-001 已收敛）：无 COPYUID 服务器 SEARCH 精确定位 new_uid、"
    "撞键降级本地重同步不回滚远端、三处吞错点改显式错误 toast 透传服务器文本；"
    "多选右键转移优先级（多选集 >1 时集合优先，右键所指行仅单封态生效）；"
    "拖拽移动 disable_drag_drop_handler 修复（保留 drag_and_drop(false)）。"
    "安全页 device not found P0 修复：同一 device_id 已在其他账号名下时登记 upsert 冲突补齐 account_id（重新登记落回当前账号，不再 NotFound）；"
    "安全页设备加载遇 device not found 降级为空态并显示「重新登记」引导（不弹错误框），其它存储/业务错误仍显式报错；i18n 三语补齐。"
    "Harmony：其他 IMAP/SMTP 新增加密选择器（SSL/TLS 默认 / 无加密明文，池 R-20261223-004），"
    "SMTP 端口随加密档 hint 化（993/143、465/25）；其他 IMAP 端口 hint 保留。"
    "Android：随版本重建（versionCode 80203），含 core 设备登记 upsert 修复，无独立 Android UI 变更。"
    "hint 化复验说明：UNVERIFIED 项以 hint 化判据（界面提示/状态取样）复验，复验前不改判 PASS；"
    "本版复验项：C3 阅读页纯文本乱码修复（R-20261221-002）复验 PASS（12 行正文判据）；聚合展开 NOT_RUN。"
    "已知问题/未验项（如实披露）：Windows 安全页 device not found 修复已过单测（verify-win-device-notfound 10/10、w25 5/5），Windows 测试机复验 NOT_RUN（未取证，不写 PASS）；"
    "C3 复验 PASS（鸿蒙真机 C3-W6，12 行正文判据：逐行分离/1.6× 行距/无叠字乱码；证据 evidence/ch-b-smoke-0822/c3-w6/RESULT.txt）；"
    "聚合展开/HTML 邮件/暗色主题同窗取证 NOT_RUN（池 R-20261221-009/R-20261221-002）；"
    "Harmony 其他 IMAP 加密选择器底色 UNVERIFIED（未取证）；"
    "发布物代码签名收口待证书（池 R-20261218-008 维持待开发）；"
    "360 等安全软件可能拦截（HEUR/QVM 误报，包暂未代码签名），允许/加入信任区/稍后重试。"
    "口径更正：撤销 0.8.22 迭代记录中 Windows 多选/拖拽批量移动自动化判据 UNVERIFIED 的旧口径——"
    "0.8.22 v5 已在真实交互环境复测单封拖拽/多选拖拽/多选右键转移三路径 PASS（工具边界表述撤销）；"
    "0.8.23 清理后的 exe 须在 Windows 测试机 高频冒烟 10 条中复验三路径，0.8.22 v5 证据不替代 0.8.23 构建证据。"
    "升级须知：Windows 0.8.17–0.8.22 用户可应用内升级到 0.8.23；0.8.15/0.8.16 仍需救生包（Jmail-Upgrade-Fix.cmd 保持）或手动覆盖；"
    "Android：0.8.20 起可应用内升级（本版 versionCode 80203）。"
    "Harmony：0.8.20 起支持应用内检查/验签/下载及保存引导（本版 versionCode 36）；"
    "当前 HAP 仍为调试签名 profile，仅登记调试设备 UDID 可安装。"
    "三端同版本 0.8.23（Android versionCode 80203，鸿蒙 versionCode 36）。"
)
EXPECTED_KEYS = ["$comment", "version", "pub_date", "notes", "min_version", "url", "sha256", "signature"]
REQUIRED_NOTE_TERMS = (
    # 0.8.23 口径（2026-12-23 对齐：按真实变更 + known issues 如实口径）
    "R-20261221-009", "R-20261221-002", "C3 复验 PASS", "乱码", "复验", "12 行",
    "R-20261222-001", "v4-r2", "无 COPYUID", "撞键降级", "显式错误 toast",
    "R-20261223-004", "加密选择器", "选择器底色", "SMTP 端口", "hint 化",
    "清理诊断埋点", "debug-move.log", "diag_move_log",
    "多选右键转移", "disable_drag_drop_handler", "撤销",
    "device not found", "重新登记", "account_id",
    "0.8.23", "UNVERIFIED", "聚合展开", "HTML", "暗色",
    "R-20261218-008", "签名收口", "360",
    "versionCode 80203", "versionCode 36",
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
    canon_file = os.path.join(VERIFYDIR, "canon0823.txt")
    sig_file = os.path.join(VERIFYDIR, "canon0823.txt.minisig")
    sig_from_manifest = os.path.join(VERIFYDIR, "sig-from-latest-0823.txt")
    canon_from_manifest = os.path.join(VERIFYDIR, "canon-from-latest-0823.txt")
    with open(canon_file, "wb") as f:
        f.write(canon_bytes)
    with open(sig_from_manifest, "wb") as f:
        f.write(m["signature"].encode("utf-8") + b"\n")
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
    if not EXPECT_SHA or len(EXPECT_SHA) != 64 or EXPECT_SIZE <= 0 or not PUB_DATE:
        print("PREP0823-IDENTITY-CONST-MISSING: 期望 sha/大小/日期常量缺失，拒绝执行")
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
    canon_file = os.path.join(VERIFYDIR, "canon0823.txt")
    sig_file = os.path.join(VERIFYDIR, "canon0823.txt.minisig")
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
    comment = (f"v{VERSION} 由 scripts/sign-latest-0823.py 按唯一签名路径生成（minisign -S -l → python json.dumps(ensure_ascii=False) → minisign -V）；"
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
    ap = argparse.ArgumentParser(description="0.8.23 latest.json 唯一签名路径生成/复验")
    ap.add_argument("--verify-only", action="store_true", help="只读复验 website/update/latest.json（不重签）")
    args = ap.parse_args()
    rc = verify_existing() if args.verify_only else generate()
    if rc != 0:
        return rc
    print("SIGN-LATEST-RESULT=PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
