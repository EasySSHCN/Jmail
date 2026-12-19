#!/usr/bin/env python3
"""0.8.19 latest-harmony.json（python json.dumps，ensure_ascii=False）"""
import json, hashlib, os, datetime

REPO = r"B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail"
HAP = os.path.join(REPO, "releases", "v0.8.19-harmony", "Jmail-0.8.19-harmony-signed.hap")
OUT = os.path.join(REPO, "website", "update", "latest-harmony.json")
PREV_HAP_SHA = "25469ed190116bbffeaf0bb4c69bbce076366e39f21a59afb1dd45626cea4f2e"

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
    "version": "0.8.19",
    "versionCode": 32,
    "file": "Jmail-0.8.19-harmony-signed.hap",
    "url": "https://jmail.cn/downloads/Jmail-0.8.19-harmony-signed.hap",
    "size": str(size),
    "sha256": hap_sha,
    "releasedAt": now,
    "notes": "Jmail 0.8.19 (HarmonyOS)：分隔栏拖动修复（R-20261219-005）+ 三条反馈修复（纯文本无显示图片按钮、隐私阻断文案改人话、退出 ghost tray）+ CSP 代理图加载；三端同版本 0.8.19，versionCode 32；L1/L2/L3 三层全 PASS，buildMode=release。0.8.18 用户可自动升级到 0.8.19（新独立进程 updater 链首验 PASS）；0.8.17 可先自动升级到 0.8.18（legacy 兼容链已验）再升级；0.8.15/0.8.16 仍需救生包或手动到 0.8.17+。",
    "note": "本清单仅描述 HarmonyOS 端产物。Windows 自更新清单见 update/latest.json；Android 见 downloads 目录 APK。sha256/size 为发布实测值。",
    "supersededSha256": PREV_HAP_SHA,
    "supersededNote": "上一版 0.8.18 hap（versionCode 31，三端对齐版），被本版 %s（0.8.19 / vc32）取代。" % hap_sha,
}
text = json.dumps(manifest, ensure_ascii=False, indent=4)
with open(OUT, "wb") as f:
    f.write(text.encode("utf-8"))
raw = open(OUT, "rb").read()
m = json.loads(raw.decode("utf-8"))
assert b"\r" not in raw
assert m["version"] == "0.8.19" and m["versionCode"] == 32 and m["sha256"] == hap_sha and m["size"] == str(size)
print("HAP_SIZE=%d HAP_SHA=%s releasedAt=%s" % (size, hap_sha, now))
print("LATEST_HARMONY_SHA256=%s BYTES=%d" % (sha256(OUT), len(raw)))
