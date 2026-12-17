#!/usr/bin/env python3
"""0.8.15 S7 线上回读（jmail.cn）：清单/产物/页面/令牌/红线全判据（期望值取本地实发文件哈希）"""
import json, urllib.request, hashlib, os

REPO = r"B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail"

def lsha(p):
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()

def get(url, head=False):
    req = urllib.request.Request(url, headers={'User-Agent': 'release-0815', 'Cache-Control': 'no-cache'}, method='HEAD' if head else 'GET')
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

EXE = lsha(os.path.join(REPO, 'releases', 'v0.8.15', 'Jmail-0.8.15.exe'))
APK64 = lsha(os.path.join(REPO, 'releases', 'v0.8.15', 'Jmail-0.8.15-cn-arm64.apk'))
APKV7 = lsha(os.path.join(REPO, 'releases', 'v0.8.15', 'Jmail-0.8.15-cn-armv7.apk'))
HAP = lsha(os.path.join(REPO, 'releases', 'v0.8.15-harmony', 'Jmail-0.8.15-harmony-signed.hap'))
LATEST = lsha(os.path.join(REPO, 'website', 'update', 'latest.json'))
LATEST_H = lsha(os.path.join(REPO, 'website', 'update', 'latest-harmony.json'))
HAP_SIZE = os.path.getsize(os.path.join(REPO, 'releases', 'v0.8.15-harmony', 'Jmail-0.8.15-harmony-signed.hap'))
REVOKE = 'b16c0a785f2f2992c2193660002224d4b5f1e6d16b0d01816926317501369968'

s, h, b = get('https://jmail.cn/update/latest.json'); m = json.loads(b)
chk('latest.json 200+sha', s == 200 and sha(b) == LATEST, sha(b)[:16])
chk('latest.json version=0.8.15', m.get('version') == '0.8.15')
chk('latest.json sha256 field', m.get('sha256') == EXE)
chk('latest.json url', m.get('url') == 'https://jmail.cn/downloads/Jmail-0.8.15.exe')
chk('latest.json CR-free', b'\r' not in b)
chk('latest.json signature present', isinstance(m.get('signature'), str) and 'trusted comment' in m.get('signature', ''))
cc = h.get('Cache-Control', '') or h.get('cache-control', '')
chk('latest.json Cache-Control no-cache', 'no-cache' in cc and 'must-revalidate' in cc, cc)

for name, hx in [('Jmail-0.8.15.exe', EXE), ('Jmail-0.8.15-cn-arm64.apk', APK64), ('Jmail-0.8.15-cn-armv7.apk', APKV7), ('Jmail-0.8.15-harmony-signed.hap', HAP)]:
    st, hh, bb = get('https://jmail.cn/downloads/' + name)
    chk(name + ' GET 200+sha', st == 200 and sha(bb) == hx, str(len(bb)) + 'B')
    hs, hhh, _ = get('https://jmail.cn/downloads/' + name, head=True)
    clen = hhh.get('Content-Length') or hhh.get('content-length')
    chk(name + ' HEAD 200+size', hs == 200 and str(clen) == str(len(bb)), 'CL=' + str(clen))

s6, h6, b6 = get('https://jmail.cn/update/latest-harmony.json'); mh = json.loads(b6)
chk('latest-harmony sha', sha(b6) == LATEST_H, sha(b6)[:16])
chk('latest-harmony 0.8.15/vc28', mh.get('version') == '0.8.15' and str(mh.get('versionCode')) == '28')
chk('latest-harmony hap sha/size/file', mh.get('sha256') == HAP and str(mh.get('size')) == str(HAP_SIZE) and mh.get('file') == 'Jmail-0.8.15-harmony-signed.hap')

s7, h7, b7 = get('https://jmail.cn/downloads/SHA256SUMS')
chk('SHA256SUMS 0.8.15 四行', b7.count(b'Jmail-0.8.15') == 4, str(b7.count(b'Jmail-0.8.15')))
for hx, nm in [(EXE, 'Jmail-0.8.15.exe'), (APK64, 'Jmail-0.8.15-cn-arm64.apk'), (APKV7, 'Jmail-0.8.15-cn-armv7.apk'), (HAP, 'Jmail-0.8.15-harmony-signed.hap')]:
    chk('SHA256SUMS line ' + nm, (hx + '  ' + nm).encode() in b7)

s8, h8, b8 = get('https://jmail.cn/download.html')
chk('download.html v0.8.15', b'0.8.15' in b8)
for f in ['Jmail-0.8.15.exe', 'Jmail-0.8.15-cn-arm64.apk', 'Jmail-0.8.15-cn-armv7.apk', 'Jmail-0.8.15-harmony-signed.hap']:
    chk('download.html data-dl-file ' + f, ('data-dl-file="' + f + '"').encode() in b8)
for hx in [EXE, APK64, APKV7, HAP]:
    chk('download.html sha ' + hx[:8], hx.encode() in b8)
chk('download.html no placeholder', '待回填' not in b8.decode('utf-8', 'replace') and '发布后公示（0.8.15' not in b8.decode('utf-8', 'replace'))
chk('download.html i18n stamp 20261217c', b'i18n.js?v=20261217c' in b8)

s9, h9, b9 = get('https://jmail.cn/changelog.html')
chk('changelog.html v0.8.15+latest', b'v0.8.15' in b9 and b'cl-tag latest' in b9)
chk('changelog.html base64 + shas', all(hx.encode() in b9 for hx in [EXE, APK64, APKV7, HAP]) and 'base64'.encode() in b9)
chk('changelog.html 0.8.15 keywords', ('进度条'.encode() in b9) and ('自动检查'.encode() in b9) and ('假成功'.encode() in b9))

s10, h10, b10 = get('https://jmail.cn/index.html')
chk('index.html 0.8.15', s10 == 200 and b'0.8.15' in b10 and b'"softwareVersion": "0.8.15"' in b10)
chk('index.html base64 note + 2026-12-17', 'base64'.encode() in b10 and b'2026-12-17' in b10)

s12, h12, b12 = get('https://jmail.cn/assets/i18n.js')
chk('assets/i18n.js 0.8.15 + 2026-12-17 + base64', s12 == 200 and b'0.8.15' in b12 and b'2026-12-17' in b12 and 'base64'.encode() in b12)

s13, h13, b13 = get('https://jmail.cn/privacy.html')
chk('privacy.html v1.1 title', '隐私政策 · Jmail（v1.1）'.encode() in b13 and 'Jmail 隐私政策 v1.1'.encode() in b13)
chk('privacy.html archive link', b'/privacy/v1.0/' in b13)
s14, h14, b14 = get('https://jmail.cn/privacy/v1.0/index.html')
chk('privacy/v1.0/index.html 200+noindex', s14 == 200 and b'noindex' in b14)

s15, h15, b15 = get('https://jmail.cn/update/revoke.json')
chk('revoke.json gen4 未动', sha(b15) == REVOKE, sha(b15)[:16])

for f in ['Jmail-0.8.15.exe', 'Jmail-0.8.15-cn-arm64.apk', 'Jmail-0.8.15-cn-armv7.apk', 'Jmail-0.8.15-harmony-signed.hap']:
    try:
        st, hh, bb = get('https://jmail.cn/api/download/token.php?f=' + f)
        j = json.loads(bb)
        chk('token.php ' + f, st == 200 and j.get('ok') is True and isinstance(j.get('t'), str) and len(j.get('t', '')) > 0, 'ok=' + str(j.get('ok')) + ' expires_in=' + str(j.get('expires_in')))
    except Exception as e:
        chk('token.php ' + f, False, str(e))

print(f'S7-ONLINE-RESULT: ok={ok} bad={bad}')
