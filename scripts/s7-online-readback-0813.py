#!/usr/bin/env python3
"""0.8.13 S7 线上回读（jmail.cn）：清单/产物/页面/令牌/红线全判据"""
import json, urllib.request, hashlib

def get(url, head=False):
    req = urllib.request.Request(url, headers={'User-Agent': 'release-0813', 'Cache-Control': 'no-cache'}, method='HEAD' if head else 'GET')
    r = urllib.request.urlopen(req, timeout=60)
    return r.status, dict(r.headers), (b'' if head else r.read())

def sha(b):
    return hashlib.sha256(b).hexdigest()

ok = 0; bad = 0
def chk(label, cond, extra=''):
    global ok, bad
    print(('PASS' if cond else 'FAIL'), label, extra)
    if cond: ok += 1
    else: bad += 1

EXE = '9c83f546a27ec52d63e18d256f11ce481eac8afa967abd6a3cc6f6909e2fec42'
APK64 = '0cbeb6bf681829fda7fffce4ba20a549a595c974a0b0bda375cb2d5443ea89ee'
APKV7 = '8f6b5143a02e165596f7bd0db428aec6930a8e78381d91243510a49c07d203f1'
HAP = '6826dfe7a220003de4fba13f37e8b9b136aa96b0dbe340a180c724e79b4a47bb'
LATEST = 'e4e87b80c33edd43d3c18e4b0130e6bec7f5227cae0511fbb41cdb392491e062'
LATEST_H = '6fdcb54bfab9e8e57393a187949ee82a4831326ae80d4ceb9200d23f42956ab3'
REVOKE = 'b16c0a785f2f2992c2193660002224d4b5f1e6d16b0d01816926317501369968'

s, h, b = get('https://jmail.cn/update/latest.json'); m = json.loads(b)
chk('latest.json 200+sha', s == 200 and sha(b) == LATEST, sha(b)[:16])
chk('latest.json version=0.8.13', m.get('version') == '0.8.13')
chk('latest.json sha256 field', m.get('sha256') == EXE)
chk('latest.json url', m.get('url') == 'https://jmail.cn/downloads/Jmail-0.8.13.exe')
chk('latest.json CR-free', b'\r' not in b)
chk('latest.json signature present', isinstance(m.get('signature'), str) and 'trusted comment' in m.get('signature', ''))
cc = h.get('Cache-Control', '') or h.get('cache-control', '')
chk('latest.json Cache-Control no-cache', 'no-cache' in cc and 'must-revalidate' in cc, cc)

s2, h2, b2 = get('https://jmail.cn/downloads/Jmail-0.8.13.exe')
chk('exe 200+sha', s2 == 200 and sha(b2) == EXE, str(len(b2)) + 'B')
s3, h3, b3 = get('https://jmail.cn/downloads/Jmail-0.8.13-cn-arm64.apk')
chk('apk64 200+sha', s3 == 200 and sha(b3) == APK64, str(len(b3)) + 'B')
s4, h4, b4 = get('https://jmail.cn/downloads/Jmail-0.8.13-cn-armv7.apk')
chk('apkv7 200+sha', s4 == 200 and sha(b4) == APKV7, str(len(b4)) + 'B')
s5, h5, b5 = get('https://jmail.cn/downloads/Jmail-0.8.13-harmony-signed.hap')
chk('hap 200+sha', s5 == 200 and sha(b5) == HAP, str(len(b5)) + 'B')

s6, h6, b6 = get('https://jmail.cn/update/latest-harmony.json'); mh = json.loads(b6)
chk('latest-harmony sha', sha(b6) == LATEST_H, sha(b6)[:16])
chk('latest-harmony 0.8.13/vc26', mh.get('version') == '0.8.13' and str(mh.get('versionCode')) == '26')
chk('latest-harmony hap sha/size/file', mh.get('sha256') == HAP and str(mh.get('size')) == '21946004' and mh.get('file') == 'Jmail-0.8.13-harmony-signed.hap')

s7, h7, b7 = get('https://jmail.cn/downloads/SHA256SUMS')
chk('SHA256SUMS 0.8.13 四行', b7.count(b'Jmail-0.8.13') == 4, str(b7.count(b'Jmail-0.8.13')))
for hx, nm in [(EXE, 'Jmail-0.8.13.exe'), (APK64, 'Jmail-0.8.13-cn-arm64.apk'), (APKV7, 'Jmail-0.8.13-cn-armv7.apk'), (HAP, 'Jmail-0.8.13-harmony-signed.hap')]:
    chk('SHA256SUMS line ' + nm, (hx + '  ' + nm).encode() in b7)

s8, h8, b8 = get('https://jmail.cn/download.html')
chk('download.html v0.8.13', b'0.8.13' in b8)
for f in ['Jmail-0.8.13.exe', 'Jmail-0.8.13-cn-arm64.apk', 'Jmail-0.8.13-cn-armv7.apk', 'Jmail-0.8.13-harmony-signed.hap']:
    chk('download.html data-dl-file ' + f, ('data-dl-file="' + f + '"').encode() in b8)
for hx in [EXE, APK64, APKV7, HAP]:
    chk('download.html sha ' + hx[:8], hx.encode() in b8)
chk('download.html no placeholder', '待回填' not in b8.decode('utf-8', 'replace') and '发布后公示（0.8.13' not in b8.decode('utf-8', 'replace'))
chk('download.html i18n stamp 20261217a', b'i18n.js?v=20261217a' in b8)

s9, h9, b9 = get('https://jmail.cn/changelog.html')
chk('changelog.html v0.8.13+latest', b'v0.8.13' in b9 and b'cl-tag latest' in b9)
chk('changelog.html A+B + shas', all(hx.encode() in b9 for hx in [EXE, APK64, APKV7, HAP]) and 'UID 集合抓取'.encode() in b9)

s10, h10, b10 = get('https://jmail.cn/index.html')
chk('index.html 0.8.13', s10 == 200 and b'0.8.13' in b10 and b'"softwareVersion": "0.8.13"' in b10)
chk('index.html A+B note + 2026-12-17', 'A+B 同步修复'.encode() in b10 and b'2026-12-17' in b10)

s12, h12, b12 = get('https://jmail.cn/assets/i18n.js')
chk('assets/i18n.js 0.8.13 + 2026-12-17 + A+B', s12 == 200 and b'0.8.13' in b12 and b'2026-12-17' in b12 and 'A+B 同步修复'.encode() in b12)

s13, h13, b13 = get('https://jmail.cn/privacy.html')
chk('privacy.html v1.1 title', '隐私政策 · Jmail（v1.1）'.encode() in b13 and 'Jmail 隐私政策 v1.1'.encode() in b13)
chk('privacy.html archive link', b'/privacy/v1.0/' in b13)
s14, h14, b14 = get('https://jmail.cn/privacy/v1.0/index.html')
chk('privacy/v1.0/index.html 200+noindex', s14 == 200 and b'noindex' in b14)

s15, h15, b15 = get('https://jmail.cn/update/revoke.json')
chk('revoke.json gen4 未动', sha(b15) == REVOKE, sha(b15)[:16])

for f in ['Jmail-0.8.13.exe', 'Jmail-0.8.13-cn-arm64.apk', 'Jmail-0.8.13-cn-armv7.apk', 'Jmail-0.8.13-harmony-signed.hap']:
    try:
        st, hh, bb = get('https://jmail.cn/api/download/token.php?f=' + f)
        j = json.loads(bb)
        chk('token.php ' + f, st == 200 and j.get('ok') is True and isinstance(j.get('t'), str) and len(j.get('t', '')) > 0, 'ok=' + str(j.get('ok')) + ' expires_in=' + str(j.get('expires_in')))
    except Exception as e:
        chk('token.php ' + f, False, str(e))

print(f'S7-ONLINE-RESULT: ok={ok} bad={bad}')
