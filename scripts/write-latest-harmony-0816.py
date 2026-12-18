#!/usr/bin/env python3
"""0.8.16 latest-harmony.json（python json.dumps，ensure_ascii=False）"""
import json, hashlib, os, datetime

REPO = r"B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail"
HAP = os.path.join(REPO, "releases", "v0.8.16-harmony", "Jmail-0.8.16-harmony-signed.hap")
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
    "version": "0.8.16",
    "versionCode": 29,
    "file": "Jmail-0.8.16-harmony-signed.hap",
    "url": "https://jmail.cn/downloads/Jmail-0.8.16-harmony-signed.hap",
    "size": str(size),
    "sha256": hap_sha,
    "releasedAt": now,
    "notes": "Jmail 0.8.16 (HarmonyOS)：三端对齐功能与修复批——Windows 关闭窗口行为三态/单实例+托盘唯一性/QQ 文件夹树旧库归一化/新邮件通知点击聚焦；三端同版本 0.8.16，versionCode 29；L1/L2/L3 三层全 PASS，buildMode=release。",
    "note": "本清单仅描述 HarmonyOS 端产物。Windows 自更新清单见 update/latest.json；Android 见 downloads 目录 APK。sha256/size 为发布实测值。",
    "supersededSha256": "12380739eb2ef6ace8261fede1fed28fba79c0e7436e2561b5767dfd735bc321",
    "supersededNote": "上一版 0.8.15 hap（versionCode 28，三端对齐版），被本版 %s（0.8.16 / vc29）取代。" % hap_sha,
}
text = json.dumps(manifest, ensure_ascii=False, indent=4)
with open(OUT, "wb") as f:
    f.write(text.encode("utf-8"))
raw = open(OUT, "rb").read()
m = json.loads(raw.decode("utf-8"))
assert b"\r" not in raw
assert m["version"] == "0.8.16" and m["versionCode"] == 29 and m["sha256"] == hap_sha and m["size"] == str(size)
print("HAP_SIZE=%d HAP_SHA=%s releasedAt=%s" % (size, hap_sha, now))
print("LATEST_HARMONY_SHA256=%s BYTES=%d" % (sha256(OUT), len(raw)))
