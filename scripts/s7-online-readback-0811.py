#!/usr/bin/env python3
import json, urllib.request, hashlib
def get(url):
    r = urllib.request.urlopen(urllib.request.Request(url, headers={'User-Agent':'release-0811','Cache-Control':'no-cache'}), timeout=60)
    return r.status, dict(r.headers), r.read()
def sha(b): return hashlib.sha256(b).hexdigest()
ok=0; bad=0
def chk(label, cond, extra=''):
    global ok,bad
    print(('PASS' if cond else 'FAIL'), label, extra)
    if cond: ok+=1
    else: bad+=1

s,h,b = get('https://jmail.cn/update/latest.json'); m = json.loads(b)
chk('latest.json version=0.8.11', m.get('version')=='0.8.11', 'sha='+sha(b)[:16])
chk('latest.json sha256 field', m.get('sha256')=='597a8df8869f0789cc246f030979c1313754b0b8e6f88d1addf82dbaaac637b9')
chk('latest.json CR-free', b'\r' not in b)
s2,h2,b2 = get('https://jmail.cn/downloads/Jmail-0.8.11.exe')
chk('exe 200+sha', s2==200 and sha(b2)=='597a8df8869f0789cc246f030979c1313754b0b8e6f88d1addf82dbaaac637b9', str(len(b2))+'B')
s3,h3,b3 = get('https://jmail.cn/downloads/Jmail-0.8.11-cn-arm64.apk')
chk('apk64 sha', sha(b3)=='57ff669270abb636acb4d9a0c3491ffd2bb12cbb6803f0b48f75fed3bddcc257', str(len(b3))+'B')
s4,h4,b4 = get('https://jmail.cn/downloads/Jmail-0.8.11-cn-armv7.apk')
chk('apkv7 sha', sha(b4)=='7cc07816e0c18704be955339d003d6af38741bd2f0585f477f731f4772f36902', str(len(b4))+'B')
s5,h5,b5 = get('https://jmail.cn/downloads/Jmail-0.8.11-harmony-signed.hap')
chk('hap sha', sha(b5)=='4defa3776980efdcd6da1400c0b086232af7513ee23434689a145e75fa931cc7', str(len(b5))+'B')
s6,h6,b6 = get('https://jmail.cn/update/latest-harmony.json'); mh = json.loads(b6)
chk('latest-harmony 0.8.11/vc20', mh.get('version')=='0.8.11' and str(mh.get('versionCode'))=='20')
chk('latest-harmony sha field', mh.get('sha256')=='4defa3776980efdcd6da1400c0b086232af7513ee23434689a145e75fa931cc7')
s7,h7,b7 = get('https://jmail.cn/downloads/SHA256SUMS')
chk('SHA256SUMS 0.8.11 四行', b7.count(b'Jmail-0.8.11')==4)
s8,h8,b8 = get('https://jmail.cn/download.html')
chk('download.html v0.8.11', b8.count(b'0.8.11')>=20)
chk('download.html token 链接', b'data-dl-file="Jmail-0.8.11.exe"' in b8)
s9,h9,b9 = get('https://jmail.cn/changelog.html')
chk('changelog.html v0.8.11+latest', b'v0.8.11' in b9 and b'cl-tag latest' in b9)
s10,h10,b10 = get('https://jmail.cn/update/revoke.json')
chk('revoke.json gen4 未动', sha(b10)=='b16c0a785f2f2992c2193660002224d4b5f1e6d16b0d01816926317501369968')
print(f'S7-ONLINE-RESULT: ok={ok} bad={bad}')
