#!/usr/bin/env python3
"""0.8.18 latest-harmony.json（python json.dumps，ensure_ascii=False）"""
import json, hashlib, os, datetime

REPO = r"B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail"
HAP = os.path.join(REPO, "releases", "v0.8.18-harmony", "Jmail-0.8.18-harmony-signed.hap")
OUT = os.path.join(REPO, "website", "update", "latest-harmony.json")
PREV_HAP_SHA = "ed477946df7757f8bcd8ff60cd089dc4d805de60f90b715b5f499678bfb251e2"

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
    "version": "0.8.18",
    "versionCode": 31,
    "file": "Jmail-0.8.18-harmony-signed.hap",
    "url": "https://jmail.cn/downloads/Jmail-0.8.18-harmony-signed.hap",
    "size": str(size),
    "sha256": hap_sha,
    "releasedAt": now,
    "notes": "Jmail 0.8.18 (HarmonyOS)：加固与修复批——存量 base64 正文启动离线迁移、独立进程 updater 结构加固、single-instance 升级时序修复、jmail.old.exe 清理退避重试；三端同版本 0.8.18，versionCode 31；L1/L2/L3 三层全 PASS，buildMode=release。0.8.17 用户可自动升级到 0.8.18（新独立 updater 链随 0.8.19 验证）；0.8.15/0.8.16 仍需救生包或手动到 0.8.17+。",
    "note": "本清单仅描述 HarmonyOS 端产物。Windows 自更新清单见 update/latest.json；Android 见 downloads 目录 APK。sha256/size 为发布实测值。",
    "supersededSha256": PREV_HAP_SHA,
    "supersededNote": "上一版 0.8.17 hap（versionCode 30，三端对齐版），被本版 %s（0.8.18 / vc31）取代。" % hap_sha,
}
text = json.dumps(manifest, ensure_ascii=False, indent=4)
with open(OUT, "wb") as f:
    f.write(text.encode("utf-8"))
raw = open(OUT, "rb").read()
m = json.loads(raw.decode("utf-8"))
assert b"\r" not in raw
assert m["version"] == "0.8.18" and m["versionCode"] == 31 and m["sha256"] == hap_sha and m["size"] == str(size)
print("HAP_SIZE=%d HAP_SHA=%s releasedAt=%s" % (size, hap_sha, now))
print("LATEST_HARMONY_SHA256=%s BYTES=%d" % (sha256(OUT), len(raw)))
