#!/usr/bin/env python3
# inject-htmlcache.py —— jmail.cn.conf 注入 HTML no-cache（server_name 行后插片段）
import sys

CONF = '/www/server/panel/vhost/nginx/jmail.cn.conf'
SNIPPET = '/tmp/html-nocache.snippet'

lines = open(CONF, encoding='utf-8').read().splitlines(keepends=True)
snip = open(SNIPPET, encoding='utf-8').read().splitlines()

if any('html$' in l for l in lines):
    print('SKIP: html location 已存在')
    sys.exit(0)

out = []
inserted = False
for l in lines:
    out.append(l)
    if not inserted and 'server_name' in l and 'listen' not in l:
        for s in snip:
            out.append('    ' + s + '\n')
        inserted = True

if not inserted:
    print('FAIL: server_name 行未找到')
    sys.exit(1)

open(CONF, 'w', encoding='utf-8').writelines(out)
print('injected OK')
