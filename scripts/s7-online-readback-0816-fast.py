#!/usr/bin/env python3
"""0.8.16 S7 线上回读（多连接 Range 分片加速版，同判据）
jmail.cn 单连接下载限速，改用 16 路 Range 并行取回内存校验 sha。
判据：清单/产物/页面/令牌/红线全判据。"""
import json, urllib.request, hashlib, os, threading

REPO = r"B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail"

def lsha(p):
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()

def get(url, head=False):
    req = urllib.request.Request(url, headers={'User-Agent': 'release-0816', 'Cache-Control': 'no-cache'}, method='HEAD' if head else 'GET')
    r = urllib.request.urlopen(req, timeout=120)
    return r.status, dict(r.headers), (b'' if head else r.read())

def get_parallel(url, size, n=16):
    """Range 分片并行下载，返回完整 bytes。"""
    parts = [None] * n
    errs = []
    step = (size + n - 1) // n
    def worker(i):
        a = i * step
        b = min(size - 1, a + step - 1)
        if a > b:
            parts[i] = b''
            return
        e2 = None
        for attempt in range(4):
            try:
                req = urllib.request.Request(url, headers={'User-Agent': 'release-0816', 'Range': f'bytes={a}-{b}', 'Cache-Control': 'no-cache'})
                r = urllib.request.urlopen(req, timeout=300)
                data = r.read()
                if len(data) != (b - a + 1):
                    raise IOError(f"short read {len(data)} != {b-a+1}")
                parts[i] = data
                return
            except Exception as e:
                e2 = e
        errs.append(e2)
    ts = [threading.Thread(target=worker, args=(i,)) for i in range(n)]
    for t in ts: t.start()
    for t in ts: t.join()
    if errs:
        raise errs[0]
    allb = b''.join(parts)
    assert len(allb) == size, (len(allb), size)
    return allb

def sha(b):
    return hashlib.sha256(b).hexdigest()

ok = 0; bad = 0
def chk(label, cond, extra=''):
    global ok, bad
    print(('PASS' if cond else 'FAIL'), label, extra)
    if cond: ok += 1
    else: bad += 1

EXE = lsha(os.path.join(REPO, 'releases', 'v0.8.16', 'Jmail-0.8.16.exe'))
APK64 = lsha(os.path.join(REPO, 'releases', 'v0.8.16', 'Jmail-0.8.16-cn-arm64.apk'))
APKV7 = lsha(os.path.join(REPO, 'releases', 'v0.8.16', 'Jmail-0.8.16-cn-armv7.apk'))
HAP = lsha(os.path.join(REPO, 'releases', 'v0.8.16-harmony', 'Jmail-0.8.16-harmony-signed.hap'))
LATEST = lsha(os.path.join(REPO, 'website', 'update', 'latest.json'))
LATEST_H = lsha(os.path.join(REPO, 'website', 'update', 'latest-harmony.json'))
HAP_SIZE = os.path.getsize(os.path.join(REPO, 'releases', 'v0.8.16-harmony', 'Jmail-0.8.16-harmony-signed.hap'))
EXE_SIZE = os.path.getsize(os.path.join(REPO, 'releases', 'v0.8.16', 'Jmail-0.8.16.exe'))
APK64_SIZE = os.path.getsize(os.path.join(REPO, 'releases', 'v0.8.16', 'Jmail-0.8.16-cn-arm64.apk'))
APKV7_SIZE = os.path.getsize(os.path.join(REPO, 'releases', 'v0.8.16', 'Jmail-0.8.16-cn-armv7.apk'))
REVOKE = 'b16c0a785f2f2992c2193660002224d4b5f1e6d16b0d01816926317501369968'

s, h, b = get('https://jmail.cn/update/latest.json'); m = json.loads(b)
chk('latest.json 200+sha', s == 200 and sha(b) == LATEST, sha(b)[:16])
chk('latest.json version=0.8.16', m.get('version') == '0.8.16')
chk('latest.json sha256 field', m.get('sha256') == EXE)
chk('latest.json url', m.get('url') == 'https://jmail.cn/downloads/Jmail-0.8.16.exe')
chk('latest.json CR-free', b'\r' not in b)
chk('latest.json signature present', isinstance(m.get('signature'), str) and 'trusted comment' in m.get('signature', ''))
cc = h.get('Cache-Control', '') or h.get('cache-control', '')
chk('latest.json Cache-Control no-cache', 'no-cache' in cc and 'must-revalidate' in cc, cc)

for name, hx, sz in [('Jmail-0.8.16.exe', EXE, EXE_SIZE), ('Jmail-0.8.16-cn-arm64.apk', APK64, APK64_SIZE), ('Jmail-0.8.16-cn-armv7.apk', APKV7, APKV7_SIZE), ('Jmail-0.8.16-harmony-signed.hap', HAP, HAP_SIZE)]:
    url = 'https://jmail.cn/downloads/' + name
    hs, hhh, _ = get(url, head=True)
    clen = hhh.get('Content-Length') or hhh.get('content-length')
    chk(name + ' HEAD 200+size', hs == 200 and str(clen) == str(sz), 'CL=' + str(clen))
    bb = get_parallel(url, sz, 16)
    chk(name + ' GET(16xRange) 200+sha', sha(bb) == hx, str(len(bb)) + 'B')

s6, h6, b6 = get('https://jmail.cn/update/latest-harmony.json'); mh = json.loads(b6)
chk('latest-harmony sha', sha(b6) == LATEST_H, sha(b6)[:16])
chk('latest-harmony 0.8.16/vc29', mh.get('version') == '0.8.16' and str(mh.get('versionCode')) == '29')
chk('latest-harmony hap sha/size/file', mh.get('sha256') == HAP and str(mh.get('size')) == str(HAP_SIZE) and mh.get('file') == 'Jmail-0.8.16-harmony-signed.hap')

s7, h7, b7 = get('https://jmail.cn/downloads/SHA256SUMS')
chk('SHA256SUMS 0.8.16 四行', b7.count(b'Jmail-0.8.16') == 4, str(b7.count(b'Jmail-0.8.16')))
for hx, nm in [(EXE, 'Jmail-0.8.16.exe'), (APK64, 'Jmail-0.8.16-cn-arm64.apk'), (APKV7, 'Jmail-0.8.16-cn-armv7.apk'), (HAP, 'Jmail-0.8.16-harmony-signed.hap')]:
    chk('SHA256SUMS line ' + nm, (hx + '  ' + nm).encode() in b7)

s8, h8, b8 = get('https://jmail.cn/download.html')
chk('download.html v0.8.16', b'0.8.16' in b8)
for f in ['Jmail-0.8.16.exe', 'Jmail-0.8.16-cn-arm64.apk', 'Jmail-0.8.16-cn-armv7.apk', 'Jmail-0.8.16-harmony-signed.hap']:
    chk('download.html data-dl-file ' + f, ('data-dl-file="' + f + '"').encode() in b8)
for hx in [EXE, APK64, APKV7, HAP]:
    chk('download.html sha ' + hx[:8], hx.encode() in b8)
chk('download.html no placeholder', '待回填' not in b8.decode('utf-8', 'replace') and '发布后公示（0.8.16' not in b8.decode('utf-8', 'replace'))
chk('download.html i18n stamp 20261218a', b'i18n.js?v=20261218a' in b8)

s9, h9, b9 = get('https://jmail.cn/changelog.html')
chk('changelog.html v0.8.16+latest', b'v0.8.16' in b9 and b'cl-tag latest' in b9)
chk('changelog.html shas', all(hx.encode() in b9 for hx in [EXE, APK64, APKV7, HAP]))
chk('changelog.html 0.8.16 keywords', all(x.encode() in b9 for x in ['关闭窗口', '新邮件通知', '单实例', '文件夹树']))

s10, h10, b10 = get('https://jmail.cn/index.html')
chk('index.html 0.8.16', s10 == 200 and b'0.8.16' in b10 and b'"softwareVersion": "0.8.16"' in b10)
chk('index.html 0.8.16 note + 2026-12-18', '新邮件通知'.encode() in b10 and b'2026-12-18' in b10)

s12, h12, b12 = get('https://jmail.cn/assets/i18n.js')
chk('assets/i18n.js 0.8.16 + 2026-12-18 + note', s12 == 200 and b'0.8.16' in b12 and b'2026-12-18' in b12 and '新邮件通知'.encode() in b12)

s13, h13, b13 = get('https://jmail.cn/privacy.html')
chk('privacy.html v1.1 title', '隐私政策 · Jmail（v1.1）'.encode() in b13 and 'Jmail 隐私政策 v1.1'.encode() in b13)
chk('privacy.html archive link', b'/privacy/v1.0/' in b13)
s14, h14, b14 = get('https://jmail.cn/privacy/v1.0/index.html')
chk('privacy/v1.0/index.html 200+noindex', s14 == 200 and b'noindex' in b14)

s15, h15, b15 = get('https://jmail.cn/update/revoke.json')
chk('revoke.json gen4 未动', sha(b15) == REVOKE, sha(b15)[:16])

for f in ['Jmail-0.8.16.exe', 'Jmail-0.8.16-cn-arm64.apk', 'Jmail-0.8.16-cn-armv7.apk', 'Jmail-0.8.16-harmony-signed.hap']:
    try:
        st, hh, bb = get('https://jmail.cn/api/download/token.php?f=' + f)
        j = json.loads(bb)
        chk('token.php ' + f, st == 200 and j.get('ok') is True and isinstance(j.get('t'), str) and len(j.get('t', '')) > 0, 'ok=' + str(j.get('ok')) + ' expires_in=' + str(j.get('expires_in')))
    except Exception as e:
        chk('token.php ' + f, False, str(e))

print(f'S7-ONLINE-RESULT: ok={ok} bad={bad}')
