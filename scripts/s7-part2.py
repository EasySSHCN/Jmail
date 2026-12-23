#!/usr/bin/env python3
import json, urllib.request, hashlib
def get(url, to=30):
    r = urllib.request.urlopen(urllib.request.Request(url, headers={'User-Agent':'release-0811','Cache-Control':'no-cache'}), timeout=to)
    return r.read()
def sha(b): return hashlib.sha256(b).hexdigest()
ok=bad=0
def chk(l,c,e=''):
    global ok,bad
    print(('PASS' if c else 'FAIL'),l,e); ok+=c; bad+=(0 if c else 1)
b=get('https://jmail.cn/update/latest.json'); m=json.loads(b)
chk('latest.json version',m['version']=='0.8.11',sha(b)[:16])
chk('latest.json sha field',m['sha256']=='597a8df8869f0789cc246f030979c1313754b0b8e6f88d1addf82dbaaac637b9')
chk('latest CR-free',b'\r' not in b)
b6=get('https://jmail.cn/update/latest-harmony.json'); mh=json.loads(b6)
chk('latest-harmony 0.8.11/vc20',mh['version']=='0.8.11' and str(mh['versionCode'])=='20')
chk('latest-harmony sha field',mh['sha256']=='4defa3776980efdcd6da1400c0b086232af7513ee23434689a145e75fa931cc7')
b7=get('https://jmail.cn/downloads/SHA256SUMS')
chk('SHA256SUMS 0.8.11 四行',b7.count(b'Jmail-0.8.11')==4)
b8=get('https://jmail.cn/download.html')
chk('download v0.8.11 >=20 处',b8.count(b'0.8.11')>=20)
tok=b'data-dl-file=' + b'"' + b'Jmail-0.8.11.exe' + b'"'
chk('download token 链',tok in b8)
b9=get('https://jmail.cn/changelog.html')
chk('changelog v0.8.11+latest',b'v0.8.11' in b9 and b'cl-tag latest' in b9)
b10=get('https://jmail.cn/update/revoke.json')
chk('revoke gen4 未动',sha(b10)=='b16c0a785f2f2992c2193660002224d4b5f1e6d16b0d01816926317501369968')
print('S7-PART2 ok=%d bad=%d'%(ok,bad))
