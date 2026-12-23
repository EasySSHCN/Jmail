#!/usr/bin/env python3
"""0.8.23 latest-harmony.json 生成（输出直接落 website/update/latest-harmony.json）。
格式沿用 0.8.22（python json.dumps，ensure_ascii=False，indent=4，无尾随换行，无签名字段）。
sha256 字段始终是 HAP 产物 sha256，不是清单文件自身 sha256。

用法：
  python scripts/write-latest-harmony-0823.py              生成并复验
  python scripts/write-latest-harmony-0823.py --verify-only 只读复验已有 website/update/latest-harmony.json
"""
import argparse
import datetime
import hashlib
import json
import os
import sys

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
HAP = os.path.join(REPO, "releases", "v0.8.23", "Jmail-0.8.23-harmony-signed.hap")
OUTDIR = os.path.join(REPO, "website", "update")
OUT = os.path.join(OUTDIR, "latest-harmony.json")
EXPECT_SHA = "9bd056751f0d5066866eebd156be58df1f450b2f1c1a4c91574128b7f6893788"
EXPECT_SIZE = 22516125
# 0.8.22 v5 实发 HAP（线上当前件，被 0.8.23 取代）
PREV_HAP_SHA = "67d5b600c4fd92f35695ff0e8da9bf7792d44cbb0d6591756597a9df1969f4fd"
EXPECTED_KEYS = [
    "product", "platform", "version", "versionCode", "file", "url", "size", "sha256",
    "releasedAt", "notes", "note", "supersededSha256", "supersededNote",
]
HARMONY_NOTES = (
    "Jmail 0.8.23 (HarmonyOS)：其他 IMAP/SMTP 新增加密选择器（SSL/TLS 默认 / 无加密明文，R-20261223-004）"
    "+ SMTP 端口 hint 化（993/143、465/25，随加密档动态提示）；其他 IMAP 端口 hint 保留；"
    "0.8.20 起提供应用内检查更新、验签、应用内下载"
    "（暂停/恢复/取消/重试/Range 续传）→ SHA-256/大小/HAP module 校验 → 系统文件选择器保存 → "
    "viewData best-effort/安装引导（不做应用内直接安装）；当前 0.8.23 HAP 为调试签名 profile"
    "（仅登记调试设备 UDID 可安装；普通设备安装受限，非登记设备无法本地安装；"
    "系统文件管理/系统确认安装不能绕过 UDID 白名单）；登记设备上的普通用户需经系统文件管理/系统确认安装"
    "（应用不能代码安装）；AppGallery 上架延后，In-house/上架另裁。"
    "known issues 参考 changelog：C3 复验 PASS（鸿蒙真机 C3-W6，12 行正文判据：逐行分离/1.6× 行距/无叠字乱码；证据 evidence/ch-b-smoke-0822/c3-w6/RESULT.txt）；"
    "聚合展开/HTML 邮件/暗色主题同窗取证 NOT_RUN（池 R-20261221-002/R-20261221-009）；"
    "加密选择器底色 UNVERIFIED；断点续传 NOT_RUN、强制更新态 NOT_RUN、断网负路径 NOT_RUN、保存后「去安装」best-effort 不记安装成功。"
)
REQUIRED_NOTE_TERMS = (
    "0.8.20 起提供应用内检查更新", "调试签名 profile", "AppGallery 上架延后",
    "R-20261223-004", "SMTP 端口 hint 化", "加密选择器",
    "NOT_RUN", "UNVERIFIED", "C3 复验 PASS", "12 行", "R-20261221-002", "R-20261221-009",
    "聚合展开", "HTML", "暗色", "选择器底色",
    "断点续传 NOT_RUN", "强制更新态 NOT_RUN", "断网负路径 NOT_RUN",
)
FORBIDDEN_NOTE_TERMS = ("可应用内升级", "N-1/N-2")


def sha256(p):
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def verify_existing():
    if not os.path.isfile(HAP):
        print("HAP-MISSING", HAP)
        return 1
    hap_sha = sha256(HAP)
    size = os.path.getsize(HAP)
    if hap_sha != EXPECT_SHA or size != EXPECT_SIZE:
        print("HAP-IDENTITY-FAIL expected %s/%d" % (EXPECT_SHA, EXPECT_SIZE))
        return 1
    if not os.path.isfile(OUT):
        print("LATEST-HARMONY-MISSING", OUT)
        return 1
    raw = open(OUT, "rb").read()
    if b"\r" in raw:
        print("HARMONY-CR-FAIL")
        return 4
    try:
        m = json.loads(raw.decode("utf-8"))
    except Exception as e:
        print("HARMONY-JSON-FAIL", e)
        return 5
    if list(m.keys()) != EXPECTED_KEYS:
        print("HARMONY-KEYORDER-FAIL", list(m.keys()))
        return 5
    if (m.get("product") != "Jmail" or m.get("platform") != "harmonyos"
            or m.get("version") != "0.8.23" or m.get("versionCode") != 36
            or m.get("file") != "Jmail-0.8.23-harmony-signed.hap"
            or m.get("url") != "https://jmail.cn/downloads/Jmail-0.8.23-harmony-signed.hap"):
        print("HARMONY-FIELDS-FAIL")
        return 5
    if m.get("sha256") != hap_sha or m.get("size") != str(size):
        print("HARMONY-ARTIFACT-IDENTITY-FAIL")
        return 5
    if m.get("supersededSha256") != PREV_HAP_SHA:
        print("HARMONY-SUPERSEDED-FAIL")
        return 5
    if "signature" in m or "sig" in m:
        print("HARMONY-SIGNATURE-FIELD-UNEXPECTED")
        return 5
    notes = m.get("notes", "")
    missing = [t for t in REQUIRED_NOTE_TERMS if t not in notes]
    if missing:
        print("HARMONY-NOTES-MISSING", missing)
        return 5
    forbidden = [t for t in FORBIDDEN_NOTE_TERMS if t in notes]
    if forbidden:
        print("HARMONY-NOTES-FORBIDDEN", forbidden)
        return 5
    print("HAP=%s HAP_SIZE=%d HAP_SHA=%s" % (HAP, size, hap_sha))
    print("LATEST_HARMONY_SHA256=%s BYTES=%d" % (sha256(OUT), len(raw)))
    print("WRITE-LATEST-HARMONY-RESULT=PASS")
    return 0


def main():
    ap = argparse.ArgumentParser(description="0.8.23 latest-harmony.json 生成/复验")
    ap.add_argument("--verify-only", action="store_true", help="只读复验 website/update/latest-harmony.json")
    args = ap.parse_args()
    if args.verify_only:
        return verify_existing()
    if not os.path.isfile(HAP):
        print("HAP-MISSING", HAP)
        return 1
    hap_sha = sha256(HAP)
    size = os.path.getsize(HAP)
    print("HAP=%s size=%d sha256=%s" % (HAP, size, hap_sha))
    if hap_sha != EXPECT_SHA or size != EXPECT_SIZE:
        print("HAP-IDENTITY-FAIL expected %s/%d" % (EXPECT_SHA, EXPECT_SIZE))
        return 1
    now = os.environ.get("JMAIL_RELEASE_TIME") or datetime.datetime.now(
        datetime.timezone(datetime.timedelta(hours=8))).replace(microsecond=0).isoformat()
    manifest = {
        "product": "Jmail",
        "platform": "harmonyos",
        "version": "0.8.23",
        "versionCode": 36,
        "file": "Jmail-0.8.23-harmony-signed.hap",
        "url": "https://jmail.cn/downloads/Jmail-0.8.23-harmony-signed.hap",
        "size": str(size),
        "sha256": hap_sha,
        "releasedAt": now,
        "notes": HARMONY_NOTES,
        "note": "本清单仅描述 HarmonyOS 端产物。Windows 自更新清单见 update/latest.json；Android 见 downloads 目录 APK。sha256/size 为发布实测值。",
        "supersededSha256": PREV_HAP_SHA,
        "supersededNote": "supersededSha256 为本版取代的 0.8.22 v5 实发 hap（67d5b600…，22,504,458 B，2026-12-23 替换式发布）；更早的 0.8.22 v4/v4-r2 与初版 hap 及 0.8.21 hap（ed99ce84…，vc34）亦被本版取代。",
    }
    os.makedirs(OUTDIR, exist_ok=True)
    text = json.dumps(manifest, ensure_ascii=False, indent=4)
    raw = text.encode("utf-8")
    if b"\r" in raw:
        print("HARMONY-CR-FAIL")
        return 4
    with open(OUT, "wb") as f:
        f.write(raw)
    print("HAP_SIZE=%d HAP_SHA=%s releasedAt=%s" % (size, hap_sha, now))
    return verify_existing()


if __name__ == "__main__":
    raise SystemExit(main())
