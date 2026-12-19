#!/usr/bin/env python3
"""0.8.19 latest.json 唯一允许路径（Jmail/AGENTS.md 永久硬规则）:
  1) minisign -S -l 对 canonical (url\nsha256\nversion\npub_date, no trailing newline) 签名
  2) python json.dumps(ensure_ascii=False) 组装清单（signature/notes 由序列化器转义）
  3) minisign -V：①对 canon 原文验签 ②客户端同路径：从清单 signature 还原字节 + 由清单四字段重建 canonical → 验签
  4) 上传由 scripts/deploy-0819.py 完成
"""
import hashlib, json, os, subprocess, sys, datetime

REPO = r"B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail"
VAULT = r"B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\secrets-vault\jmail\minisign"
MINISIGN = os.path.join(REPO, "core", ".tools", "minisign", "minisign-win64", "minisign.exe")
KEY = os.path.join(VAULT, "minisign.key")
PUB = os.path.join(VAULT, "minisign.pub")
PASSFILE = os.path.join(VAULT, "MINISIGN_PASSWORD")
EXE = os.path.join(REPO, "releases", "v0.8.19", "Jmail-0.8.19.exe")
OUT = os.path.join(REPO, "website", "update", "latest.json")
REL = os.path.join(REPO, "releases", "v0.8.19")
VERSION = "0.8.19"
PUB_DATE = os.environ.get("JMAIL_RELEASE_DATE") or datetime.datetime.now(
    datetime.timezone(datetime.timedelta(hours=8))).strftime("%Y-%m-%d")
URL = "https://jmail.cn/downloads/Jmail-0.8.19.exe"
NOTES = ("v0.8.19（分隔栏拖动与三条反馈修复）：① 分隔栏拖动只重分配相邻两栏（R-20261219-005）——列表列分隔线拖动时只重分配相邻两列、其余列宽保持不变，"
         "主三栏/底部预览分隔线同样只动相邻两栏；各分隔线独立持久化（ui-config：sidebarWidth / readerWidth / readerHeight / threadColWidths），"
         "重启、切账号、窗口缩放后保持；② 纯文本邮件不再显示「显示图片」按钮或无用说明（R-20261219-008）；③ 远程内容隐私阻断文案改为通俗提示"
         "「为保护隐私，已阻止加载邮件中的网络图片」并移除条款编号（R-20261219-009）；④ 修复退出后托盘图标残留（ghost tray，R-20261219-010）；"
         "⑤ CSP 允许 http://jmail-img.localhost，点击「显示图片」后远程图片可经本地代理加载。"
         "升级须知：0.8.18 用户可自动升级到 0.8.19（0.8.18→0.8.19 新独立进程 updater 链首验 PASS：UPDATER_START→SWAP_VERIFY_OK→SWAP_OK→LAUNCH_OK→"
         "UPGRADED_BOOT→BOOT_ACK→HEALTH_OK→COMPLETE_OK→OLD_CLEANED→UPDATER_DONE）；0.8.17 用户可先自动升级到 0.8.18（legacy 兼容链已验）再升级到 0.8.19；"
         "0.8.15/0.8.16 仍需一次性救生包或手动覆盖到 0.8.17+；部分用户可能遇 360 拦截（待签名/申诉）。"
         "三端同版本 0.8.19（Android versionCode 80190，鸿蒙 versionCode 32）。")

def sha256(p):
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()

def run(cmd, stdin=None):
    r = subprocess.run(cmd, input=stdin, capture_output=True)
    return r.returncode, r.stdout.decode("utf-8", "replace"), r.stderr.decode("utf-8", "replace")

def main():
    assert os.path.isfile(MINISIGN) and os.path.isfile(KEY) and os.path.isfile(PUB) and os.path.isfile(PASSFILE)
    assert os.path.isfile(EXE)
    os.makedirs(REL, exist_ok=True)
    sha = sha256(EXE)
    size = os.path.getsize(EXE)
    print(f"EXE={EXE} size={size} sha256={sha}")
    canonical = f"{URL}\n{sha}\n{VERSION}\n{PUB_DATE}"
    canon_bytes = canonical.encode("utf-8")
    assert b"\r" not in canon_bytes and not canon_bytes.endswith(b"\n")
    canon_file = os.path.join(REL, "canon0819.txt")
    sig_file = os.path.join(REL, "canon0819.txt.minisig")
    for p in (canon_file, sig_file):
        if os.path.exists(p):
            os.remove(p)
    with open(canon_file, "wb") as f:
        f.write(canon_bytes)
    pw = open(PASSFILE, "r", encoding="utf-8").read().strip()
    rc, out, err = run([MINISIGN, "-S", "-l", "-s", KEY, "-m", canon_file, "-x", sig_file], stdin=(pw + "\n").encode("utf-8"))
    print("SIGN_RC=", rc, out.strip(), err.strip())
    if rc != 0 or not os.path.isfile(sig_file):
        print("SIGN-FAIL"); return 2
    sig_text = open(sig_file, "rb").read().decode("utf-8")
    sig_text = sig_text.replace("\r\n", "\n").replace("\r", "\n").strip()
    if "\r" in sig_text:
        print("SIG-CR-FAIL"); return 3

    comment = (f"v{VERSION} 由 scripts/sign-latest-0819.py 按唯一签名路径生成（minisign -S -l → python json.dumps(ensure_ascii=False) → minisign -V）；"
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
    assert b"\r" not in data
    with open(OUT, "wb") as f:
        f.write(data)

    # ---- verification 1: direct on canon ----
    rc1, out1, err1 = run([MINISIGN, "-V", "-p", PUB, "-m", canon_file, "-x", sig_file])
    print("VERIFY-DIRECT rc=", rc1, (out1 + err1).strip())

    # ---- verification 2: client same path ----
    raw = open(OUT, "rb").read()
    if b"\r" in raw:
        print("MANIFEST-CR-FAIL"); return 4
    m2 = json.loads(raw.decode("utf-8"))
    canon2 = f"{m2['url']}\n{m2['sha256']}\n{m2['version']}\n{m2['pub_date']}"
    if m2["version"] != VERSION or m2["sha256"] != sha or m2["url"] != URL or m2["pub_date"] != PUB_DATE:
        print("MANIFEST-FIELDS-FAIL"); return 5
    sf = os.path.join(REL, "sig-from-latest-0819.txt")
    cf = os.path.join(REL, "canon-from-latest-0819.txt")
    open(sf, "wb").write(m2["signature"].encode("utf-8") + b"\n")
    open(cf, "wb").write(canon2.encode("utf-8"))
    rc2, out2, err2 = run([MINISIGN, "-V", "-p", PUB, "-m", cf, "-x", sf])
    print("VERIFY-FROM-MANIFEST rc=", rc2, (out2 + err2).strip())
    if rc1 != 0 or rc2 != 0:
        print("SIGN-LATEST-RESULT=FAIL"); return 6
    print("LATEST_JSON_SHA256=" + sha256(OUT) + f" BYTES={len(raw)}")
    print("PUB_DATE=" + PUB_DATE)
    print("SIGN-LATEST-RESULT=PASS")
    return 0

if __name__ == "__main__":
    sys.exit(main())
