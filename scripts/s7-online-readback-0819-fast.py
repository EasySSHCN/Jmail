#!/usr/bin/env python3
"""0.8.19 S7 线上回读（多连接 Range 分片加速版，同判据）
jmail.cn 单连接下载限速，改用 16 路 Range 并行取回内存校验 sha。
判据：清单/产物/页面/hero/救生包/令牌/红线全判据。"""
import json, urllib.request, hashlib, os, threading, re

REPO = r"B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail"

def lsha(p):
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()

def get(url, head=False):
    req = urllib.request.Request(url, headers={'User-Agent': 'release-0819', 'Cache-Control': 'no-cache'}, method='HEAD' if head else 'GET')
    r = urllib.request.urlopen(req, timeout=120)
    return r.status, dict(r.headers), (b'' if head else r.read())

def get_parallel(url, size, n=16):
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
                req = urllib.request.Request(url, headers={'User-Agent': 'release-0819', 'Range': f'bytes={a}-{b}', 'Cache-Control': 'no-cache'})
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

EXE = lsha(os.path.join(REPO, 'releases', 'v0.8.19', 'Jmail-0.8.19.exe'))
APK64 = lsha(os.path.join(REPO, 'releases', 'v0.8.19', 'Jmail-0.8.19-cn-arm64.apk'))
APKV7 = lsha(os.path.join(REPO, 'releases', 'v0.8.19', 'Jmail-0.8.19-cn-armv7.apk'))
HAP = lsha(os.path.join(REPO, 'releases', 'v0.8.19-harmony', 'Jmail-0.8.19-harmony-signed.hap'))
CMD_FILE = os.path.join(REPO, 'website', 'downloads', 'Jmail-Upgrade-Fix.cmd')
CMD = lsha(CMD_FILE)
CMD_SIZE = os.path.getsize(CMD_FILE)
LATEST = lsha(os.path.join(REPO, 'website', 'update', 'latest.json'))
LATEST_H = lsha(os.path.join(REPO, 'website', 'update', 'latest-harmony.json'))
HAP_SIZE = os.path.getsize(os.path.join(REPO, 'releases', 'v0.8.19-harmony', 'Jmail-0.8.19-harmony-signed.hap'))
EXE_SIZE = os.path.getsize(os.path.join(REPO, 'releases', 'v0.8.19', 'Jmail-0.8.19.exe'))
APK64_SIZE = os.path.getsize(os.path.join(REPO, 'releases', 'v0.8.19', 'Jmail-0.8.19-cn-arm64.apk'))
APKV7_SIZE = os.path.getsize(os.path.join(REPO, 'releases', 'v0.8.19', 'Jmail-0.8.19-cn-armv7.apk'))
MB = [f"{v / (1024 * 1024):.1f}MB" for v in (EXE_SIZE, APK64_SIZE, APKV7_SIZE, HAP_SIZE)]
REVOKE = 'b16c0a785f2f2992c2193660002224d4b5f1e6d16b0d01816926317501369968'
m_local = json.loads(open(os.path.join(REPO, 'website', 'update', 'latest.json'), 'r', encoding='utf-8').read())
RELEASE_DATE = m_local['pub_date']
dl_local = open(os.path.join(REPO, 'website', 'download.html'), 'r', encoding='utf-8').read()
mstamp = re.search(r'i18n\.js\?v=([0-9a-z]+)', dl_local)
STAMP = mstamp.group(1) if mstamp else '?'
print('EXPECT DATE=', RELEASE_DATE, 'STAMP=', STAMP, 'CMD_SHA=', CMD, 'MB=', MB)

s, h, b = get('https://jmail.cn/update/latest.json'); m = json.loads(b)
chk('latest.json 200+sha', s == 200 and sha(b) == LATEST, sha(b)[:16])
chk('latest.json version=0.8.19', m.get('version') == '0.8.19')
chk('latest.json sha256 field', m.get('sha256') == EXE)
chk('latest.json url', m.get('url') == 'https://jmail.cn/downloads/Jmail-0.8.19.exe')
chk('latest.json CR-free', b'\r' not in b)
chk('latest.json signature present', isinstance(m.get('signature'), str) and 'trusted comment' in m.get('signature', ''))
cc = h.get('Cache-Control', '') or h.get('cache-control', '')
chk('latest.json Cache-Control no-cache', 'no-cache' in cc and 'must-revalidate' in cc, cc)
notes = m.get('notes', '')
chk('latest.json notes 360 + 救生包 + 0.8.15/0.8.16 + 0.8.18 + 0.8.19', ('360' in notes) and ('救生' in notes) and ('0.8.15' in notes) and ('0.8.16' in notes) and ('0.8.18' in notes) and ('0.8.19' in notes))

for name, hx, sz in [('Jmail-0.8.19.exe', EXE, EXE_SIZE), ('Jmail-0.8.19-cn-arm64.apk', APK64, APK64_SIZE), ('Jmail-0.8.19-cn-armv7.apk', APKV7, APKV7_SIZE), ('Jmail-0.8.19-harmony-signed.hap', HAP, HAP_SIZE)]:
    url = 'https://jmail.cn/downloads/' + name
    hs, hhh, _ = get(url, head=True)
    clen = hhh.get('Content-Length') or hhh.get('content-length')
    chk(name + ' HEAD 200+size', hs == 200 and str(clen) == str(sz), 'CL=' + str(clen))
    bb = get_parallel(url, sz, 16)
    chk(name + ' GET(16xRange) 200+sha', sha(bb) == hx, str(len(bb)) + 'B')

s6, h6, b6 = get('https://jmail.cn/update/latest-harmony.json'); mh = json.loads(b6)
chk('latest-harmony sha', sha(b6) == LATEST_H, sha(b6)[:16])
chk('latest-harmony 0.8.19/vc32', mh.get('version') == '0.8.19' and str(mh.get('versionCode')) == '32')
chk('latest-harmony hap sha/size/file', mh.get('sha256') == HAP and str(mh.get('size')) == str(HAP_SIZE) and mh.get('file') == 'Jmail-0.8.19-harmony-signed.hap')

s7, h7, b7 = get('https://jmail.cn/downloads/SHA256SUMS')
chk('SHA256SUMS 0.8.19 四行', b7.count(b'Jmail-0.8.19') == 4, str(b7.count(b'Jmail-0.8.19')))
for hx, nm in [(EXE, 'Jmail-0.8.19.exe'), (APK64, 'Jmail-0.8.19-cn-arm64.apk'), (APKV7, 'Jmail-0.8.19-cn-armv7.apk'), (HAP, 'Jmail-0.8.19-harmony-signed.hap')]:
    chk('SHA256SUMS line ' + nm, (hx + '  ' + nm).encode() in b7)

s8, h8, b8 = get('https://jmail.cn/download.html')
t8 = b8.decode('utf-8', 'replace')
chk('download.html v0.8.19', b'0.8.19' in b8 and ('v0.8.19（三端对齐版）· ' + RELEASE_DATE).encode() in b8)
chk('download.html 救生包入口 id=upgrade-fix（0.8.17 保持）', b'id="upgrade-fix"' in b8 and b'data-dl-file="Jmail-Upgrade-Fix.cmd"' in b8 and b'Jmail-0.8.17.exe' in b8)
chk('download.html 救生包 360 提示', '360' in t8 and 'HEUR/QVM' in t8)
for f in ['Jmail-0.8.19.exe', 'Jmail-0.8.19-cn-arm64.apk', 'Jmail-0.8.19-cn-armv7.apk', 'Jmail-0.8.19-harmony-signed.hap']:
    chk('download.html data-dl-file ' + f, ('data-dl-file="' + f + '"').encode() in b8)
for hx in [EXE, APK64, APKV7, HAP]:
    chk('download.html sha ' + hx[:8], hx.encode() in b8)
chk('download.html 三平台通栏行 3 行', t8.count('class="dl-prow"') == 3 and 'dl-platform-rows' in t8)
chk('download.html 旧三列已移除', 'dl-platform-cards' not in t8)
for v in ['v0.8.19', 'v0.8.18', 'v0.8.17']:
    chk('download.html history ' + v, ('<strong>' + v + '</strong>') in t8)
chk('download.html history 3 版（无 0.8.16/0.8.15 行）', '<strong>v0.8.16</strong>' not in t8 and '<strong>v0.8.15</strong>' not in t8)
chk('download.html 0.8.19 体积', all(x in t8 for x in MB))
chk('download.html no placeholder', '待回填' not in t8 and '__JMAIL_0819' not in t8)
chk('download.html i18n stamp ' + STAMP, ('i18n.js?v=' + STAMP).encode() in b8)

s9, h9, b9 = get('https://jmail.cn/changelog.html')
t9 = b9.decode('utf-8', 'replace')
chk('changelog.html v0.8.19+latest', b'v0.8.19' in b9 and 'cl-ver">v0.8.19'.encode() in b9 and b'cl-tag latest' in b9)
chk('changelog.html shas', all(hx.encode() in b9 for hx in [EXE, APK64, APKV7, HAP]))
chk('changelog.html 0.8.19 keywords', all(x in t9 for x in ['R-20261219-005', '0.8.18', '360', 'HEUR/QVM', '分隔栏']))

s10, h10, b10 = get('https://jmail.cn/index.html')
t10 = b10.decode('utf-8', 'replace')
chk('index.html 0.8.19', s10 == 200 and b'0.8.19' in b10 and b'"softwareVersion": "0.8.19"' in b10)
chk('index.html 0.8.19 note + date', 'R-20261219-005'.encode() in b10 and RELEASE_DATE.encode() in b10 and '救生'.encode() in b10 and b'an.v0819.note' in b10)
chk('index.html hero 切换在位', b'data-hero-shot' in b10 and b'hero-home-light' in b10 and b'hero-home' in b10)

s12, h12, b12 = get('https://jmail.cn/assets/i18n.js')
chk('assets/i18n.js 0.8.19 + date + note', s12 == 200 and b'0.8.19' in b12 and RELEASE_DATE.encode() in b12 and b'an.v0819.note' in b12 and b'R-20261219-005' in b12)

s12b, h12b, b12b = get('https://jmail.cn/assets/dl-token.js')
chk('assets/dl-token.js cmd allowed (unchanged)', b'(exe|apk|hap|cmd)' in b12b)

# hero 8 assets
for theme in ['light', 'dark']:
    for scale in ['1x', '2x']:
        for ext in ['webp', 'gif']:
            nm = f'hero-home-{theme}@{scale}.{ext}'
            p = os.path.join(REPO, 'website', 'assets', nm)
            hs, hhh, bb = get('https://jmail.cn/assets/' + nm)
            chk('hero asset ' + nm, hs == 200 and sha(bb) == lsha(p), str(len(bb)) + 'B')

s13, h13, b13 = get('https://jmail.cn/privacy.html')
chk('privacy.html v1.1 title', '隐私政策 · Jmail（v1.1）'.encode() in b13 and 'Jmail 隐私政策 v1.1'.encode() in b13)
chk('privacy.html archive link', b'/privacy/v1.0/' in b13)
s14, h14, b14 = get('https://jmail.cn/privacy/v1.0/index.html')
chk('privacy/v1.0/index.html 200+noindex', s14 == 200 and b'noindex' in b14)

s15, h15, b15 = get('https://jmail.cn/update/revoke.json')
chk('revoke.json gen4 未动', sha(b15) == REVOKE, sha(b15)[:16])

for f in ['Jmail-0.8.19.exe', 'Jmail-0.8.19-cn-arm64.apk', 'Jmail-0.8.19-cn-armv7.apk', 'Jmail-0.8.19-harmony-signed.hap', 'Jmail-Upgrade-Fix.cmd']:
    try:
        st, hh, bb = get('https://jmail.cn/api/download/token.php?f=' + f)
        j = json.loads(bb)
        chk('token.php ' + f, st == 200 and j.get('ok') is True and isinstance(j.get('t'), str) and len(j.get('t', '')) > 0, 'ok=' + str(j.get('ok')) + ' expires_in=' + str(j.get('expires_in')))
    except Exception as e:
        chk('token.php ' + f, False, str(e))

# 救生包 token→file.php 实际下载 sha 校验
try:
    st, hh, bb = get('https://jmail.cn/api/download/token.php?f=Jmail-Upgrade-Fix.cmd')
    j = json.loads(bb)
    st2, h2, b2 = get('https://jmail.cn/api/download/file.php?t=' + j.get('t', ''))
    chk('救生包 token→file.php 200+sha', st2 == 200 and sha(b2) == CMD and len(b2) == CMD_SIZE, str(len(b2)) + 'B ' + sha(b2)[:16])
except Exception as e:
    chk('救生包 token→file.php 200+sha', False, str(e))

print(f'S7-ONLINE-RESULT: ok={ok} bad={bad}')
