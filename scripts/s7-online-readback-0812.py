#!/usr/bin/env python3
"""0.8.12 hotfix 线上回读（release-0812 2026-12-16）：新 HAP 200+sha、latest.json 未动、latest-harmony 值、页面改动、token 网关签发。"""
import hashlib, json, sys, urllib.request

BASE = "https://jmail.cn"
HAP = "Jmail-0.8.12-harmony-signed.hap"
HAP_SHA = "0008253ef7aee5cf8fdb4f8d5161a4681b8a83d0bb1c4e549c1ff33594a671c1"
LATEST_SHA = "2d65119e1cc59c0c71399ca10b270503e2063c33991fb5f725dcf9307b2bc502"

def get(url, timeout=120):
    req = urllib.request.Request(url, headers={"User-Agent": "jmail-release-readback/0.8.12"})
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return r.status, r.read(), dict(r.headers)

fails = []
def chk(name, ok, evidence=""):
    print(("PASS " if ok else "FAIL ") + name + (" :: " + evidence if evidence else ""))
    if not ok: fails.append(name)

# 1) 新 HAP 200 + 字节数 + sha256
st, body, hd = get(f"{BASE}/downloads/{HAP}")
chk("HAP HTTP 200", st == 200, f"status={st} bytes={len(body)}")
chk("HAP bytes=21808981", len(body) == 21808981, f"bytes={len(body)}")
sha = hashlib.sha256(body).hexdigest()
chk("HAP sha256 match", sha == HAP_SHA, sha)

# 2) latest.json 原样未动
st, body, hd = get(f"{BASE}/update/latest.json")
lsha = hashlib.sha256(body).hexdigest()
chk("latest.json sha unchanged", lsha == LATEST_SHA, lsha)
try:
    lj = json.loads(body); chk("latest.json version=0.8.11", lj.get("version") == "0.8.11", str(lj.get("version")))
except Exception as e:
    chk("latest.json parse", False, str(e))

# 3) latest-harmony 值
st, body, hd = get(f"{BASE}/update/latest-harmony.json")
lh = json.loads(body)
chk("latest-harmony version=0.8.12", lh.get("version") == "0.8.12", str(lh.get("version")))
chk("latest-harmony versionCode=25", str(lh.get("versionCode")) == "25", str(lh.get("versionCode")))
chk("latest-harmony sha", lh.get("sha256") == HAP_SHA, str(lh.get("sha256")))
chk("latest-harmony size", str(lh.get("size")) == "21808981", str(lh.get("size")))
chk("latest-harmony file", lh.get("file") == HAP, str(lh.get("file")))
chk("latest-harmony url", lh.get("url") == f"{BASE}/downloads/{HAP}", str(lh.get("url")))

# 4) download.html / changelog.html 改动命中
st, body, hd = get(f"{BASE}/download.html")
d = body.decode("utf-8", "replace")
chk("download.html data-dl-file 0.8.12", f'data-dl-file="{HAP}"' in d)
chk("download.html harmony sha", HAP_SHA in d)
chk("download.html i18n 0.8.12", "v0.8.12" in d)
st, body, hd = get(f"{BASE}/changelog.html")
c = body.decode("utf-8", "replace")
chk("changelog.html v0.8.12 entry", 'class="cl-ver">v0.8.12<' in c)
chk("changelog.html 12500000", "12500000" in c)
chk("changelog.html 21,808,981B", "21,808,981B" in c)
chk("changelog.html 仅鸿蒙单端", "仅鸿蒙单端" in c)
st, body, hd = get(f"{BASE}/assets/i18n.js?v=20261220")
i = body.decode("utf-8", "replace")
chk("i18n.js harmony 0.8.12", "v0.8.12（signed HAP hotfix，HarmonyOS）" in i)

# 5) token 网关：新 HAP 可签发（白名单动态扫描 Jmail-*.hap，无需改 token.php）
st, body, hd = get(f"{BASE}/api/download/token.php?f={HAP}")
try:
    tj = json.loads(body)
    chk("token.php issues for 0.8.12 HAP", tj.get("ok") is True and bool(tj.get("t")), f"ok={tj.get('ok')} t_len={len(str(tj.get('t','')))}")
except Exception as e:
    chk("token.php json", False, str(e)[:120])

print("S7-READBACK-RESULT=" + ("PASS" if not fails else "FAIL") + f" fails={len(fails)}")
sys.exit(0 if not fails else 2)
