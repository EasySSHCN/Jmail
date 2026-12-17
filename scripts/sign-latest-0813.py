#!/usr/bin/env python3
"""0.8.13 latest.json 唯一允许路径（Jmail/AGENTS.md 永久硬规则）:
  1) minisign -S -l 对 canonical (url\\nsha256\\nversion\\npub_date, no trailing newline) 签名
  2) python json.dumps(ensure_ascii=False) 组装清单（signature/notes 由序列化器转义）
  3) minisign -V：①对 canon 原文验签 ②客户端同路径：从清单 signature 还原字节 + 由清单四字段重建 canonical → 验签
  4) 上传由 scripts/deploy-0813.py 完成
"""
import hashlib, json, os, subprocess, sys

REPO = r"B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail"
VAULT = r"B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\secrets-vault\jmail\minisign"
MINISIGN = os.path.join(REPO, "core", ".tools", "minisign", "minisign-win64", "minisign.exe")
KEY = os.path.join(VAULT, "minisign.key")
PUB = os.path.join(VAULT, "minisign.pub")
PASSFILE = os.path.join(VAULT, "MINISIGN_PASSWORD")
EXE = os.path.join(REPO, "releases", "v0.8.13", "Jmail-0.8.13.exe")
OUT = os.path.join(REPO, "website", "update", "latest.json")
REL = os.path.join(REPO, "releases", "v0.8.13")
VERSION = "0.8.13"
PUB_DATE = "2026-12-17"
URL = "https://jmail.cn/downloads/Jmail-0.8.13.exe"
NOTES = ("v0.8.13：文件夹映射与同步修复（R-20261216-004）——映射候选含标准文件夹（INBOX/Sent/Drafts/Trash/Junk/Archive）、"
         "企业邮箱 INBOX.* 不再被误当全部、按服务器 delimiter 建 parent_id 层级树、mUTF-7 文件夹名解码显示、Noselect 仅容器不可选、"
         "Noinferiors 不展子夹、同步单夹失败隔离并可重连；A+B 同步修复——SINCE 命中 UID 集合抓取、literal 短超时/畸形判/重置连接、"
         "ingest 不吞错；官网全站版本串统一（R-20261216-003）；ThreadList 空态副文案条件化。三端同版本 0.8.13"
         "（Android versionCode 80130，鸿蒙 versionCode 26）。")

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
    canon_file = os.path.join(REL, "canon0813.txt")
    sig_file = os.path.join(REL, "canon0813.txt.minisig")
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

    comment = (f"v{VERSION} 由 scripts/sign-latest-0813.py 按唯一签名路径生成（minisign -S -l → python json.dumps(ensure_ascii=False) → minisign -V）；"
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
    sf = os.path.join(REL, "sig-from-latest-0813.txt")
    cf = os.path.join(REL, "canon-from-latest-0813.txt")
    open(sf, "wb").write(m2["signature"].encode("utf-8") + b"\n")
    open(cf, "wb").write(canon2.encode("utf-8"))
    rc2, out2, err2 = run([MINISIGN, "-V", "-p", PUB, "-m", cf, "-x", sf])
    print("VERIFY-FROM-MANIFEST rc=", rc2, (out2 + err2).strip())
    if rc1 != 0 or rc2 != 0:
        print("SIGN-LATEST-RESULT=FAIL"); return 6
    print("LATEST_JSON_SHA256=" + sha256(OUT) + f" BYTES={len(raw)}")
    print("SIGN-LATEST-RESULT=PASS")
    return 0

if __name__ == "__main__":
    sys.exit(main())
