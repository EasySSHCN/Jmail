#!/usr/bin/env python3
"""0.8.15 latest-harmony.json（python json.dumps，ensure_ascii=False）"""
import json, hashlib, os, datetime

REPO = r"B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail"
HAP = os.path.join(REPO, "releases", "v0.8.15-harmony", "Jmail-0.8.15-harmony-signed.hap")
OUT = os.path.join(REPO, "website", "update", "latest-harmony.json")

def sha256(p):
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()

hap_sha = sha256(HAP)
size = os.path.getsize(HAP)
now = datetime.datetime.now(datetime.timezone(datetime.timedelta(hours=8))).replace(microsecond=0).isoformat()
manifest = {
    "product": "Jmail",
    "platform": "harmonyos",
    "version": "0.8.15",
    "versionCode": 28,
    "file": "Jmail-0.8.15-harmony-signed.hap",
    "url": "https://jmail.cn/downloads/Jmail-0.8.15-harmony-signed.hap",
    "size": str(size),
    "sha256": hap_sha,
    "releasedAt": now,
    "notes": "Jmail 0.8.15 (HarmonyOS)：三端对齐缺陷修复批——存量 base64 正文修复（按同一 UID 重取 header/text 重解 + 按账户 v2 令牌 + 未决不写令牌）；三端同版本 0.8.15，versionCode 28；L1/L2/L3 三层全 PASS，buildMode=release。",
    "note": "本清单仅描述 HarmonyOS 端产物。Windows 自更新清单见 update/latest.json；Android 见 downloads 目录 APK。sha256/size 为发布实测值。",
    "supersededSha256": "cd6d2af7354905178a9dfd653588bab2b5b3304b719f9c8a7a0be1a3239cc894",
    "supersededNote": "上一版 0.8.14 hap（versionCode 27，三端对齐版），被本版 %s（0.8.15 / vc28）取代。" % hap_sha,
}
text = json.dumps(manifest, ensure_ascii=False, indent=4)
with open(OUT, "wb") as f:
    f.write(text.encode("utf-8"))
raw = open(OUT, "rb").read()
m = json.loads(raw.decode("utf-8"))
assert b"\r" not in raw
assert m["version"] == "0.8.15" and m["versionCode"] == 28 and m["sha256"] == hap_sha and m["size"] == str(size)
print("HAP_SIZE=%d HAP_SHA=%s releasedAt=%s" % (size, hap_sha, now))
print("LATEST_HARMONY_SHA256=%s BYTES=%d" % (sha256(OUT), len(raw)))
