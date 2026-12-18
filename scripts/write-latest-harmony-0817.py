#!/usr/bin/env python3
"""0.8.17 latest-harmony.json（python json.dumps，ensure_ascii=False）"""
import json, hashlib, os, datetime

REPO = r"B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail"
HAP = os.path.join(REPO, "releases", "v0.8.17-harmony", "Jmail-0.8.17-harmony-signed.hap")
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
    "version": "0.8.17",
    "versionCode": 30,
    "file": "Jmail-0.8.17-harmony-signed.hap",
    "url": "https://jmail.cn/downloads/Jmail-0.8.17-harmony-signed.hap",
    "size": str(size),
    "sha256": hap_sha,
    "releasedAt": now,
    "notes": "Jmail 0.8.17 (HarmonyOS)：三端对齐升级链路热修——Windows 应用内升级替换后校验修复（SHA256 优先 + 独立副本版本回退）/官网升级修复助手（救生包）；三端同版本 0.8.17，versionCode 30；L1/L2/L3 三层全 PASS，buildMode=release。0.8.15/0.8.16 用户需一次性救生包或手动覆盖到 0.8.17。",
    "note": "本清单仅描述 HarmonyOS 端产物。Windows 自更新清单见 update/latest.json；Android 见 downloads 目录 APK。sha256/size 为发布实测值。",
    "supersededSha256": "bf4a52b4f0723e030893885f31dd3979f94238d173c4472dce975cfb9fc0cfb1",
    "supersededNote": "上一版 0.8.16 hap（versionCode 29，三端对齐版），被本版 %s（0.8.17 / vc30）取代。" % hap_sha,
}
text = json.dumps(manifest, ensure_ascii=False, indent=4)
with open(OUT, "wb") as f:
    f.write(text.encode("utf-8"))
raw = open(OUT, "rb").read()
m = json.loads(raw.decode("utf-8"))
assert b"\r" not in raw
assert m["version"] == "0.8.17" and m["versionCode"] == 30 and m["sha256"] == hap_sha and m["size"] == str(size)
print("HAP_SIZE=%d HAP_SHA=%s releasedAt=%s" % (size, hap_sha, now))
print("LATEST_HARMONY_SHA256=%s BYTES=%d" % (sha256(OUT), len(raw)))
