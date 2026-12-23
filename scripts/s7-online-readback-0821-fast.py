#!/usr/bin/env python3
"""Jmail 0.8.21 S7 线上回读（16 路 Range 加速，同判据）。
涵盖：latest/latest-harmony、四产物、mobile manifest/.sig、SHA256SUMS、download/changelog/index/i18n、
hero 8 资产、privacy、revoke、token 链、/qa 与 /ota 测试残留、历史版本下载、红线。
"""
import concurrent.futures as cf
import hashlib
import json
import os
import re
import sys
import urllib.error
import urllib.request

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BASE = "https://jmail.cn"


def lsha(p):
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def get(url, head=False, timeout=120):
    req = urllib.request.Request(url, headers={"User-Agent": "jmail-s7-0821", "Cache-Control": "no-cache"},
                                 method="HEAD" if head else "GET")
    r = urllib.request.urlopen(req, timeout=timeout)
    body = b"" if head else r.read()
    return r.status, {k.lower(): v for k, v in r.headers.items()}, body


def get_status(url):
    try:
        st, _, _ = get(url, head=True, timeout=60)
        return st
    except urllib.error.HTTPError as e:
        return e.code
    except Exception:
        return -1


def range_part(url, a, b):
    req = urllib.request.Request(url, headers={
        "User-Agent": "jmail-s7-0821", "Range": f"bytes={a}-{b}", "Cache-Control": "no-cache",
        "Accept-Encoding": "identity",
    })
    with urllib.request.urlopen(req, timeout=300) as r:
        if r.status not in (200, 206):
            raise IOError(f"HTTP {r.status}")
        data = r.read()
    if len(data) != b - a + 1:
        raise IOError(f"short read {len(data)} != {b - a + 1}")
    return data


def range_sha(url, size, n=16):
    step = (size + n - 1) // n
    jobs = [(i * step, min(size - 1, (i + 1) * step - 1)) for i in range(n) if i * step <= size - 1]
    with cf.ThreadPoolExecutor(n) as ex:
        parts = list(ex.map(lambda ab: range_part(url, ab[0], ab[1]), jobs))
    data = b"".join(parts)
    assert len(data) == size, (len(data), size)
    return hashlib.sha256(data).hexdigest()


def sha(b):
    return hashlib.sha256(b).hexdigest()


ok = 0
bad = 0


def chk(label, cond, extra=""):
    global ok, bad
    print(("PASS" if cond else "FAIL"), label, extra)
    if cond:
        ok += 1
    else:
        bad += 1


MANIFEST = os.path.join(REPO, "releases", "v0.8.21")
EXE_P = os.path.join(MANIFEST, "Jmail-0.8.21.exe")
APK64_P = os.path.join(MANIFEST, "Jmail-0.8.21-cn-arm64.apk")
APKV7_P = os.path.join(MANIFEST, "Jmail-0.8.21-cn-armv7.apk")
HAP_P = os.path.join(MANIFEST, "Jmail-0.8.21-harmony-signed.hap")
EXE, APK64, APKV7, HAP = lsha(EXE_P), lsha(APK64_P), lsha(APKV7_P), lsha(HAP_P)
EXE_SIZE, APK64_SIZE, APKV7_SIZE, HAP_SIZE = (os.path.getsize(p) for p in (EXE_P, APK64_P, APKV7_P, HAP_P))
CMD_FILE = os.path.join(REPO, "website", "downloads", "Jmail-Upgrade-Fix.cmd")
CMD = lsha(CMD_FILE)
CMD_SIZE = os.path.getsize(CMD_FILE)
LATEST_P = os.path.join(REPO, "website", "update", "latest.json")
LATEST_H_P = os.path.join(REPO, "website", "update", "latest-harmony.json")
LATEST, LATEST_H = lsha(LATEST_P), lsha(LATEST_H_P)
LOCAL_MOBILE = os.path.join(REPO, "evidence", "release-0821", "ota-mobile-manifest")
MOBILE_M, MOBILE_S = lsha(os.path.join(LOCAL_MOBILE, "manifest.json")), lsha(os.path.join(LOCAL_MOBILE, "manifest.json.sig"))
REVOKE = "b16c0a785f2f2992c2193660002224d4b5f1e6d16b0d01816926317501369968"
m_local = json.loads(open(LATEST_P, encoding="utf-8").read())
RELEASE_DATE = m_local["pub_date"]
dl_local = open(os.path.join(REPO, "website", "download.html"), encoding="utf-8").read()
mstamp = re.search(r"i18n\.js\?v=([0-9a-z]+)", dl_local)
STAMP = mstamp.group(1) if mstamp else "?"
MB = [f"{v / (1024 * 1024):.1f}MB" for v in (EXE_SIZE, APK64_SIZE, APKV7_SIZE, HAP_SIZE)]
print("EXPECT DATE=", RELEASE_DATE, "STAMP=", STAMP, "CMD_SHA=", CMD, "MB=", MB,
      "LATEST=", LATEST, "LATEST_H=", LATEST_H)

# 1 latest.json
try:
    s, h, b = get(f"{BASE}/update/latest.json")
    m = json.loads(b)
    chk("latest.json 200+sha", s == 200 and sha(b) == LATEST, sha(b)[:16])
    chk("latest.json version=0.8.21", m.get("version") == "0.8.21")
    chk("latest.json sha256 field=exe", m.get("sha256") == EXE)
    chk("latest.json url", m.get("url") == "https://jmail.cn/downloads/Jmail-0.8.21.exe")
    chk("latest.json CR-free", b"\r" not in b)
    chk("latest.json signature present", isinstance(m.get("signature"), str) and "trusted comment" in m.get("signature", ""))
    cc = h.get("cache-control", "")
    chk("latest.json Cache-Control no-cache+must-revalidate", "no-cache" in cc and "must-revalidate" in cc, cc)
    notes = m.get("notes", "")
    need = ["用例8 NOT_RUN", "WM_CLOSE 20s", "NOTE/UNVERIFIED", "强制更新态", "断网负路径",
            "SWAP_VERIFY_FAILED 回滚路径 NOT_RUN", "调试签名 profile", "2 个登记调试设备", "卸载旧版",
            "debug 签名", "360", "进度型空闲超时", "folders_failed", "顺延 0.8.22", "0.8.20", "0.8.19"]
    chk("latest.json notes 关键项", all(x in notes for x in need),
        "missing=" + ",".join(x for x in need if x not in notes))
except Exception as e:
    chk("latest.json GET/parse", False, str(e))

# 2 latest-harmony.json
try:
    sh, hh, bh = get(f"{BASE}/update/latest-harmony.json")
    mh = json.loads(bh)
    chk("latest-harmony 200+sha", sh == 200 and sha(bh) == LATEST_H, sha(bh)[:16])
    chk("latest-harmony 0.8.21/vc34", mh.get("version") == "0.8.21" and str(mh.get("versionCode")) == "34")
    chk("latest-harmony hap sha/size/file", mh.get("sha256") == HAP and str(mh.get("size")) == str(HAP_SIZE) and mh.get("file") == "Jmail-0.8.21-harmony-signed.hap")
    chk("latest-harmony url", mh.get("url") == "https://jmail.cn/downloads/Jmail-0.8.21-harmony-signed.hap")
    hn = mh.get("notes", "")
    chk("latest-harmony notes 无 Windows 升级误导", "可应用内升级" not in hn and "N-1/N-2" not in hn)
    chk("latest-harmony notes 关键项", all(x in hn for x in ["0.8.20 起提供应用内检查更新", "调试签名 profile", "AppGallery 上架延后", "用例8 断点续传 NOT_RUN", "2 个登记调试设备"]))
    chk("latest-harmony superseded=0.8.20 hap", mh.get("supersededSha256") == "55cd882f57eed45e757e9baac660768e0e4bad6763bcde7300192c0525e46c0c")
    hcc = hh.get("cache-control", "")
    chk("latest-harmony Cache-Control no-cache", "no-cache" in hcc, hcc)
except Exception as e:
    chk("latest-harmony GET/parse", False, str(e))

# 3 四产物 HEAD + 16x Range
for name, hx, sz in [("Jmail-0.8.21.exe", EXE, EXE_SIZE), ("Jmail-0.8.21-cn-arm64.apk", APK64, APK64_SIZE),
                     ("Jmail-0.8.21-cn-armv7.apk", APKV7, APKV7_SIZE), ("Jmail-0.8.21-harmony-signed.hap", HAP, HAP_SIZE)]:
    url = f"{BASE}/downloads/{name}"
    try:
        hs, hhh, _ = get(url, head=True)
        clen = hhh.get("content-length")
        chk(name + " HEAD 200+size", hs == 200 and str(clen) == str(sz), "CL=" + str(clen))
        bb = range_sha(url, sz, 16)
        chk(name + " GET(16xRange) 200+sha", bb == hx, bb[:16])
    except Exception as e:
        chk(name + " HEAD/Range", False, str(e))

# 4 mobile manifest / sig
try:
    sm, hm, bm = get(f"{BASE}/ota/mobile/manifest.json")
    ss, hsig, bs = get(f"{BASE}/ota/mobile/manifest.json.sig")
    chk("mobile manifest 200+sha", sm == 200 and sha(bm) == MOBILE_M, sha(bm)[:16])
    chk("mobile sig 200+64+sha", ss == 200 and len(bs) == 64 and sha(bs) == MOBILE_S, sha(bs)[:16])
    chk("mobile manifest Cache-Control no-cache", "no-cache" in hm.get("cache-control", ""), hm.get("cache-control", ""))
    chk("mobile sig Cache-Control no-cache", "no-cache" in hsig.get("cache-control", ""), hsig.get("cache-control", ""))
    mt = bm.decode("utf-8", "replace")
    chk("mobile manifest schema/purpose", '"schema": "jmail.ota.mobile/1"' in mt and '"purpose": "ota-mobile-manifest"' in mt)
    chk("mobile manifest 无 0.8.22/qa/verify2 残留", "0.8.22" not in mt and "/qa" not in mt and "verify2" not in mt)
    chk("mobile manifest 版本 0.8.21/minVersion 0.8.21", '"0.8.21"' in mt)
    chk("mobile manifest 三 variant URL 全 /downloads/", mt.count("https://jmail.cn/downloads/") == 3)
except Exception as e:
    chk("mobile manifest/.sig GET", False, str(e))

# 5 SHA256SUMS
try:
    s7, h7, b7 = get(f"{BASE}/downloads/SHA256SUMS")
    chk("SHA256SUMS 200+0.8.21 四行", s7 == 200 and b7.count(b"Jmail-0.8.21") == 4, str(b7.count(b"Jmail-0.8.21")))
    for hx, nm in [(EXE, "Jmail-0.8.21.exe"), (APK64, "Jmail-0.8.21-cn-arm64.apk"),
                   (APKV7, "Jmail-0.8.21-cn-armv7.apk"), (HAP, "Jmail-0.8.21-harmony-signed.hap")]:
        chk("SHA256SUMS line " + nm, (hx + "  " + nm).encode() in b7)
    chk("SHA256SUMS 保留 0.8.20", b"Jmail-0.8.20.exe" in b7)
    chk("SHA256SUMS 保留 0.8.19", b"Jmail-0.8.19.exe" in b7)
except Exception as e:
    chk("SHA256SUMS GET", False, str(e))

# 6 download.html
try:
    s8, h8, b8 = get(f"{BASE}/download.html")
    t8 = b8.decode("utf-8", "replace")
    chk("download.html 200+v0.8.21", s8 == 200 and b"0.8.21" in b8 and ("v0.8.21（三端对齐版）· " + RELEASE_DATE).encode() in b8)
    chk("download.html 救生包入口 id=upgrade-fix", b'id="upgrade-fix"' in b8 and b'data-dl-file="Jmail-Upgrade-Fix.cmd"' in b8 and b'Jmail-0.8.17.exe' in b8)
    chk("download.html 救生包 360 提示", "360" in t8 and "HEUR/QVM" in t8)
    for f in ["Jmail-0.8.21.exe", "Jmail-0.8.21-cn-arm64.apk", "Jmail-0.8.21-cn-armv7.apk", "Jmail-0.8.21-harmony-signed.hap"]:
        chk("download.html data-dl-file " + f, ('data-dl-file="' + f + '"').encode() in b8)
    for hx in [EXE, APK64, APKV7, HAP]:
        chk("download.html sha " + hx[:8], hx.encode() in b8)
    chk("download.html 三平台通栏 3 行", t8.count('class="dl-prow"') == 3 and "dl-platform-rows" in t8)
    for v in ["v0.8.21", "v0.8.20", "v0.8.19"]:
        chk("download.html history " + v, ("<strong>" + v + "</strong>") in t8)
    chk("download.html history 3 版（无 0.8.18/0.8.17/0.8.16 行）",
        "<strong>v0.8.18</strong>" not in t8 and "<strong>v0.8.17</strong>" not in t8 and "<strong>v0.8.16</strong>" not in t8)
    chk("download.html 0.8.21 体积", all(x in t8 for x in MB), ",".join(MB))
    chk("download.html known issues", all(x in t8 for x in ["用例8", "WM_CLOSE", "强制更新态", "断网负路径", "SWAP_VERIFY_FAILED"]))
    chk("download.html Harmony UDID 白名单", "2 个登记" in t8 and "UDID 白名单" in t8)
    chk("download.html no placeholder", "待回填" not in t8 and "__JMAIL_0821" not in t8)
    chk("download.html i18n stamp " + STAMP, ("i18n.js?v=" + STAMP).encode() in b8)
except Exception as e:
    chk("download.html GET", False, str(e))

# 7 changelog.html
try:
    s9, h9, b9 = get(f"{BASE}/changelog.html")
    t9 = b9.decode("utf-8", "replace")
    chk("changelog.html v0.8.21+latest", s9 == 200 and "v0.8.21" in t9 and 'cl-ver">v0.8.21' in t9 and "cl-tag latest" in t9)
    chk("changelog.html shas", all(hx in t9 for hx in [EXE, APK64, APKV7, HAP]))
    chk("changelog.html 0.8.21 keywords", all(x in t9 for x in ["R-20261220-007", "进度型空闲超时", "folders_failed", "360", "HEUR/QVM", "顺延 0.8.22"]))
    chk("changelog.html known issues", all(x in t9 for x in ["用例8", "WM_CLOSE 20s", "强制更新态", "断网负路径", "SWAP_VERIFY_FAILED", "best-effort"]))
    chk("changelog.html Harmony debug profile/UDID", "调试签名 profile" in t9 and "2 个登记" in t9 and "UDID 白名单" in t9)
    chk("changelog.html Android 卸载重装", "卸载旧版" in t9 and "debug 签名" in t9)
    chk("changelog.html 鸿蒙真机 BLOCKED/NETWORK 口径", "BLOCKED/NETWORK" in t9)
except Exception as e:
    chk("changelog.html GET", False, str(e))

# 8 index.html
try:
    s10, h10, b10 = get(f"{BASE}/index.html")
    t10 = b10.decode("utf-8", "replace")
    chk("index.html 0.8.21", s10 == 200 and "0.8.21" in t10 and '"softwareVersion": "0.8.21"' in t10)
    chk("index.html 0.8.21 note + date", "an.v0821.note" in t10 and RELEASE_DATE in t10 and "2 个登记" in t10 and "UDID 白名单" in t10)
    chk("index.html hero 切换在位", "data-hero-shot" in t10 and "hero-home-light" in t10 and "hero-home" in t10)
except Exception as e:
    chk("index.html GET", False, str(e))

# 9 i18n.js
try:
    s12, h12, b12 = get(f"{BASE}/assets/i18n.js")
    t12 = b12.decode("utf-8", "replace")
    chk("assets/i18n.js 0.8.21 + date + note", s12 == 200 and "0.8.21" in t12 and RELEASE_DATE in t12 and "an.v0821.note" in t12)
    chk("assets/i18n.js Harmony UI 口径", "2 个登记调试设备 UDID" in t12 and "UDID 白名单" in t12 and "非登记设备" in t12)
except Exception as e:
    chk("i18n.js GET", False, str(e))

try:
    s12b, h12b, b12b = get(f"{BASE}/assets/dl-token.js")
    chk("assets/dl-token.js cmd allowed (unchanged)", b"(exe|apk|hap|cmd)" in b12b)
except Exception as e:
    chk("dl-token.js GET", False, str(e))

# 10 hero 8 assets
for theme in ["light", "dark"]:
    for scale in ["1x", "2x"]:
        for ext in ["webp", "gif"]:
            nm = f"hero-home-{theme}@{scale}.{ext}"
            p = os.path.join(REPO, "website", "assets", nm)
            try:
                hs, hhh, bb = get(f"{BASE}/assets/{nm}")
                chk("hero asset " + nm, hs == 200 and sha(bb) == lsha(p), str(len(bb)) + "B")
            except Exception as e:
                chk("hero asset " + nm, False, str(e))

# 11 privacy / revoke
try:
    s13, h13, b13 = get(f"{BASE}/privacy.html")
    chk("privacy.html v1.1 title", "隐私政策 · Jmail（v1.1）".encode() in b13 and "Jmail 隐私政策 v1.1".encode() in b13)
    chk("privacy.html archive link", b"/privacy/v1.0/" in b13)
    s14, h14, b14 = get(f"{BASE}/privacy/v1.0/index.html")
    chk("privacy/v1.0/index.html 200+noindex", s14 == 200 and b"noindex" in b14)
    s15, h15, b15 = get(f"{BASE}/update/revoke.json")
    chk("revoke.json gen4 未动", sha(b15) == REVOKE, sha(b15)[:16])
except Exception as e:
    chk("privacy/revoke GET", False, str(e))

# 12 token chain
for f in ["Jmail-0.8.21.exe", "Jmail-0.8.21-cn-arm64.apk", "Jmail-0.8.21-cn-armv7.apk",
          "Jmail-0.8.21-harmony-signed.hap", "Jmail-Upgrade-Fix.cmd"]:
    try:
        st, hh, bb = get(f"{BASE}/api/download/token.php?f=" + f)
        j = json.loads(bb)
        chk("token.php " + f, st == 200 and j.get("ok") is True and isinstance(j.get("t"), str) and len(j.get("t", "")) > 0,
            "ok=" + str(j.get("ok")) + " expires_in=" + str(j.get("expires_in")))
    except Exception as e:
        chk("token.php " + f, False, str(e))
try:
    st, hh, bb = get(f"{BASE}/api/download/token.php?f=Jmail-Upgrade-Fix.cmd")
    j = json.loads(bb)
    st2, h2, b2 = get(f"{BASE}/api/download/file.php?t=" + j.get("t", ""))
    chk("救生包 token→file.php 200+sha", st2 == 200 and sha(b2) == CMD and len(b2) == CMD_SIZE,
        str(len(b2)) + "B " + sha(b2)[:16])
except Exception as e:
    chk("救生包 token→file.php", False, str(e))

# 13 /qa 与 /ota 测试残留
for u in ["/qa/", "/qa/latest-0821.json", "/qa/latest-0821-bad.json",
          "/qa/Jmail-0.8.21-verify2.exe", "/ota/mobile/beta/manifest.json"]:
    code = get_status(f"{BASE}{u}")
    chk("测试残留 404 " + u, code == 404, "HTTP=" + str(code))

# 14 历史版本下载
for f in ["Jmail-0.8.20.exe", "Jmail-0.8.19.exe", "Jmail-0.8.18.exe"]:
    try:
        hs, hhh, _ = get(f"{BASE}/downloads/{f}", head=True)
        chk("历史版本 HEAD 200 " + f, hs == 200 and int(hhh.get("content-length", "0")) > 0,
            "CL=" + str(hhh.get("content-length")))
    except Exception as e:
        chk("历史版本 HEAD " + f, False, str(e))

print(f"S7-ONLINE-RESULT: ok={ok} bad={bad}")
sys.exit(0 if bad == 0 else 2)
