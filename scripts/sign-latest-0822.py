#!/usr/bin/env python3
"""0.8.22 latest.json 生成（唯一签名路径，输出直接落 website/update/latest.json）
  1) minisign -S -l 对 canonical (url\nsha256\nversion\npub_date, no trailing newline) 签名
  2) python json.dumps(ensure_ascii=False, indent=4) 组装清单（signature/notes 由序列化器转义）
  3) minisign -V 双验：①对 canon 原文验签 ②客户端同路径：从清单 signature 还原字节 + 由清单四字段重建 canonical → 验签

用法：
  python scripts/sign-latest-0822.py              生成并双验（会重签，仅执行一次）
  python scripts/sign-latest-0822.py --verify-only 只读复验已有 website/update/latest.json（不改字节）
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
EXE = os.path.join(REPO, "releases", "v0.8.22", "Jmail-0.8.22.exe")
OUTDIR = os.path.join(REPO, "website", "update")
OUT = os.path.join(OUTDIR, "latest.json")
VERIFYDIR = os.path.join(REPO, "evidence", "release-0822", "latest", "verify")
VERSION = "0.8.22"
EXPECT_SHA = "90f2904130fb15129c30313a0791ac734ea1441b1e01c3e0205b4b933932d727"
EXPECT_SIZE = 21496832
PUB_DATE = os.environ.get("JMAIL_RELEASE_DATE") or "2026-12-22"
URL = "https://jmail.cn/downloads/Jmail-0.8.22.exe"
NOTES = (
    "v0.8.22（功能批，池 R-20261220-004/005/006、R-20261214-004/008、R-20261217-001/004/013、R-20261215-002、R-20261221-001~007）："
    "Windows：发件人列已读改正常字重（未读保持加粗）；右上版本号徽章许可已激活时变金色（浅/深双主题）；"
    "邮件列表拖拽移动到文件夹 + Shift 连续范围/Ctrl 切换多选 + 多选拖拽批量移动；"
    "更新横幅交互修正：移除无效「查看更新」，「前往下载」改「点击升级」=横幅内执行升级并显示进度条；"
    "添加账户/首同步全链过程反馈（连接中→认证→同步中→已收 N 封，可取消）；"
    "同步体验缺口修复（状态栏夹名滞后/FolderStarted、进度子窗丢 running 事件、整夹 FETCH 总超时与分块进度）；"
    "启动核心初始化失败（DPAPI 不解/库损坏/占用）给出提示与恢复入口，不再静默闪退；"
    "存量应修复批量取优化（select_failed 逐候选 SELECT 致服务端断连 → 逐夹批量取）；"
    "设备统计上报接入（统计默认开启，设置内可关闭，关闭即停止上报）；update/revoke.json 强制降级机制随版启用。"
    "Harmony：阅读页纯文本正文多行重叠乱码修复（Text.lineHeight 单位修正）；阅读聚合项展开正文完整显示、标题/正文底色区分；"
    "设置页功能名丢失修复（应用锁/设备统计行 label 补齐四语言）；移除设置菜单「发件箱」入口；"
    "检查更新页四按钮改单行自适应排布；添加账户向导不再长时间无反馈。"
    "三端：邮件聚合显示开关（默认关闭=逐封平铺，可在设置切换）。"
    "升级须知：Windows 0.8.17–0.8.21 用户可应用内升级到 0.8.22（升级回归口径见 changelog）；"
    "0.8.15/0.8.16 仍需救生包（Jmail-Upgrade-Fix.cmd 保持）或手动覆盖；"
    "360 等安全软件可能拦截（HEUR/QVM 误报，包暂未代码签名），允许/加入信任区/稍后重试。"
    "Android：0.8.20 起可应用内升级（本版 versionCode 80202）；0.8.19 及更早为 debug 签名需备份数据→卸载→重装。"
    "Harmony：0.8.20 起支持应用内检查/验签/下载及保存引导（本版 versionCode 35）；当前 HAP 仍为调试签名 profile，"
    "仅登记调试设备 UDID 可安装；AppGallery 上架延后。"
    "已知问题/未验项：Harmony 阅读乱码修复 UNVERIFIED（真机复验顺延 0.8.23 hint 化复验，池 R-20261221-009）；"
    "Windows 拖拽多选批量移动自动化判据 UNVERIFIED（人工路径已验）；"
    "发布物代码签名收口待证书（池 R-20261218-008 维持待开发，360 申诉随之）；"
    "统计上报默认开启（可关闭），关闭后不上报任何设备统计。"
    "三端同版本 0.8.22（Android versionCode 80202，鸿蒙 versionCode 35）。"
    "替换式发布（v4-r2，2026-12-22，池 R-20261222-001）：0.8.22 初版移动回归事故已修复并在 v4-r2 彻底收敛"
    "（验收方真实环境复现=无 COPYUID 服务器静默失败，R2 热修：无 COPYUID 服务器 SEARCH 精确定位 new_uid、"
    "撞键降级本地重同步不回滚远端、三处吞错点改显式 toast 透传服务器错误文本），"
    "本清单指向 v4-r2 exe（67246692…B9179）；线上产物/三清单/双仓附件已全链替换，v4 exe（214c64c9）作废。"
    "已知问题/未验项：Harmony 阅读乱码修复 UNVERIFIED（真机复验顺延 0.8.23 hint 化复验，池 R-20261221-009）；"
    "项目负责人 装机重试要点：本次操作移动失败会有显式错误 toast（含服务器错误文本），成功含「已移动，详情稍后同步」提示；"
    "多选/拖拽 UNVERIFIED 属工具边界如实口径：自动化判据受工具边界限制未取行为级证据，"
    "修复源码级在位（源码级已验），不以「源码在位」冒充行为级 PASS。"
    "hint 化复验说明：UNVERIFIED 项顺延 0.8.23 以 hint 化判据（界面提示/状态取样）复验，复验前不改判 PASS。"
    "替换式发布（v5，2026-12-23，池 R-20261222-001）：本清单指向 v5 exe（90f29041…D727，21,496,832 B）；"
    "Windows 修复：多选右键转移修复（优先级：多选集 >1 时集合优先，右键所指行仅在单封态生效，修复「多选 4 封右键转移只移 1 封」）+ "
    "拖拽修复（wry 拖放处理器 IDropTarget 占用导致 HTML5 DnD 失效 → disable_drag_drop_handler，保留 drag_and_drop(false)）；"
    "发布版保留诊断埋点：文件日志 + [diag] toast（测试件即发布件原则，0.8.23 再清理）；"
    "本版仅替换 Windows exe（v4-r2 exe 67246692…B9179 作废），APK/HAP 未变，mobile manifest 与 latest-harmony 引用未变不动。"
)
EXPECTED_KEYS = ["$comment", "version", "pub_date", "notes", "min_version", "url", "sha256", "signature"]
REQUIRED_NOTE_TERMS = (
    "R-20261220-004", "发件人列", "拖拽", "点击升级", "统计默认开启", "可关闭",
    "revoke", "lineHeight", "发件箱", "聚合显示开关", "乱码", "hint 化复验", "R-20261221-009",
    "拖拽", "UNVERIFIED", "签名收口", "R-20261218-008", "360", "versionCode 80202", "versionCode 35",
    "替换式发布", "v4-r2", "无 COPYUID", "SEARCH 精确定位", "撞键降级", "显式错误 toast", "R-20261222-001",
    "0.8.22 初版移动回归事故已修复", "hint 化复验说明",
    "v5", "90f29041", "多选右键转移修复", "disable_drag_drop_handler", "IDropTarget", "诊断埋点",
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
    canon_file = os.path.join(VERIFYDIR, "canon0822.txt")
    sig_file = os.path.join(VERIFYDIR, "canon0822.txt.minisig")
    sig_from_manifest = os.path.join(VERIFYDIR, "sig-from-latest-0822.txt")
    canon_from_manifest = os.path.join(VERIFYDIR, "canon-from-latest-0822.txt")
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
    canon_file = os.path.join(VERIFYDIR, "canon0822.txt")
    sig_file = os.path.join(VERIFYDIR, "canon0822.txt.minisig")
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
    comment = (f"v{VERSION} 由 scripts/sign-latest-0822.py 按唯一签名路径生成（minisign -S -l → python json.dumps(ensure_ascii=False) → minisign -V）；"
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
    ap = argparse.ArgumentParser(description="0.8.22 latest.json 唯一签名路径生成/复验")
    ap.add_argument("--verify-only", action="store_true", help="只读复验 website/update/latest.json（不重签）")
    args = ap.parse_args()
    rc = verify_existing() if args.verify_only else generate()
    if rc != 0:
        return rc
    print("SIGN-LATEST-RESULT=PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
