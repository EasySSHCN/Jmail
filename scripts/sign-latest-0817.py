#!/usr/bin/env python3
"""0.8.17 latest.json 唯一允许路径（Jmail/AGENTS.md 永久硬规则）:
  1) minisign -S -l 对 canonical (url\\nsha256\\nversion\\npub_date, no trailing newline) 签名
  2) python json.dumps(ensure_ascii=False) 组装清单（signature/notes 由序列化器转义）
  3) minisign -V：①对 canon 原文验签 ②客户端同路径：从清单 signature 还原字节 + 由清单四字段重建 canonical → 验签
  4) 上传由 scripts/deploy-0817.py 完成
"""
import hashlib, json, os, subprocess, sys, datetime

REPO = r"B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail"
VAULT = r"B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\secrets-vault\jmail\minisign"
MINISIGN = os.path.join(REPO, "core", ".tools", "minisign", "minisign-win64", "minisign.exe")
KEY = os.path.join(VAULT, "minisign.key")
PUB = os.path.join(VAULT, "minisign.pub")
PASSFILE = os.path.join(VAULT, "MINISIGN_PASSWORD")
EXE = os.path.join(REPO, "releases", "v0.8.17", "Jmail-0.8.17.exe")
OUT = os.path.join(REPO, "website", "update", "latest.json")
REL = os.path.join(REPO, "releases", "v0.8.17")
VERSION = "0.8.17"
PUB_DATE = os.environ.get("JMAIL_RELEASE_DATE") or datetime.datetime.now(
    datetime.timezone(datetime.timedelta(hours=8))).strftime("%Y-%m-%d")
URL = "https://jmail.cn/downloads/Jmail-0.8.17.exe"
NOTES = ("v0.8.17（升级链路热修）：① Windows 应用内升级替换后校验修复（R-20261218-005）——SHA-256 为主判据；PE 版本直读不符时复制到独立临时路径复读，"
         "修复旧进程读自身原路径返回旧版本号导致的误判回滚；② 旧版用户升级修复：官网 download.html#upgrade-fix 提供「Jmail 升级修复助手」"
         "（Jmail-Upgrade-Fix.cmd：关闭→备份→下载/离线→校验→替换→启动验证→失败回滚），亦可手动下载 0.8.17 覆盖；"
         "③ 0.8.15/0.8.16 内置 updater 早于本修复，应用内升级到 0.8.17 仍会失败并回滚，请用救生包或手动覆盖完成这一次升级，"
         "之后恢复应用内自动升级（成功链从 0.8.17→0.8.18 起验）；④ 部分用户可能遇 360 等安全软件拦截（HEUR/QVM 误报，安装包暂未代码签名、在申诉中），"
         "请选择允许/加白或稍后再试。三端同版本 0.8.17（Android versionCode 80170，鸿蒙 versionCode 30）。")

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
    sha = sha256(EXE)
    size = os.path.getsize(EXE)
    print(f"EXE={EXE} size={size} sha256={sha}")
    canonical = f"{URL}\n{sha}\n{VERSION}\n{PUB_DATE}"
    canon_bytes = canonical.encode("utf-8")
    assert b"\r" not in canon_bytes and not canon_bytes.endswith(b"\n")
    canon_file = os.path.join(REL, "canon0817.txt")
    sig_file = os.path.join(REL, "canon0817.txt.minisig")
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

    comment = (f"v{VERSION} 由 scripts/sign-latest-0817.py 按唯一签名路径生成（minisign -S -l → python json.dumps(ensure_ascii=False) → minisign -V）；"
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

    # ---- verification 2: client same path: read manifest bytes, strip CR check, decode signature, rebuild canonical ----
    raw = open(OUT, "rb").read()
    if b"\r" in raw:
        print("MANIFEST-CR-FAIL"); return 4
    m2 = json.loads(raw.decode("utf-8"))
    canon2 = f"{m2['url']}\n{m2['sha256']}\n{m2['version']}\n{m2['pub_date']}"
    if m2["version"] != VERSION or m2["sha256"] != sha or m2["url"] != URL or m2["pub_date"] != PUB_DATE:
        print("MANIFEST-FIELDS-FAIL"); return 5
    sf = os.path.join(REL, "sig-from-latest-0817.txt")
    cf = os.path.join(REL, "canon-from-latest-0817.txt")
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
