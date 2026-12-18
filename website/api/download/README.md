# api/download/ —— 下载直链 URL token 隐藏机制

移植自 EasySSH 官网 `api/download/`（签名 token → 校验链 → 流式输出真实文件，绝不 302）。
LB 2026-12-14 指令：状态栏不得暴露真实文件 URL。

## 端点

| 文件 | 作用 |
|---|---|
| `token.php` | 签发：`GET ?f=<basename>` → `{ok, t, expires_in}`；token = `<32hex id>.<hmac_sha256(id, secret)>`（97 字符） |
| `file.php` | 中转流式下载：`GET ?t=<token>` → 校验链通过后直接流式输出真实文件 |

## 校验链（file.php）

token 签名（HMAC-SHA256，hash_equals）→ 会话存在 → **当日有效**（expires_at=本地当日 23:59:59.999，相对 EasySSH 的 10 分钟滑动窗口简化）→ IP 绑定 `loose24`（同 /24 放行）→ 并发上限 16/token → 文件白名单二次确认（glob 口径）→ 文件存在。
通过后：`application/octet-stream` + `Content-Disposition: attachment` + `Accept-Ranges: bytes` / **Range 206 断点续传** / 64KB chunk 流式输出；传输期间不再校验。成功请求（含 206）写 `data/download-log.json`（保留 5000 条）。

token.php：同 IP 限频 60 次/小时（复用 `api/feedback/common.php` 的 `fb_ip_rate_ok`）；同 file+同网段当日活跃会话直接复用 token（防刷）。

## 白名单

`downloads/` 下实际存在的 `Jmail-*.exe` / `Jmail-*.apk` / `Jmail-*.hap` / `SHA256SUMS` + 旧用户升级救生包 `Jmail-Upgrade-Fix*.cmd`（2026-12-18 增，`token.php` 与 `file.php` 两处同口径；救生包为 `.cmd`，不匹配 exe/apk/hap 任何一条旧 glob，故必须显式纳入）。动态 glob 扫描，与 SHA256SUMS 口径一致（救生包不在 SHA256SUMS 内）。白名单外一律 403，`basename()` 防路径穿越。

## 部署说明

1. **PHP**：站点已有 PHP-FPM（api/feedback、api/visit、api/stats 均在用）；`api/download/` 同级，nginx 无需新增 location——与 EasySSH 同构，`.php` 由既有 fastcgi 规则处理。
2. **data 目录**：`<webroot 之外>/data/`（`dirname(__DIR__, 3) . '/data'`，即 `/www/wwwroot/data/`，HTTP 不可直接访问）。目录与 secret 由 token.php **首次调用自动生成**（0600 权限，64 hex）；也可部署时服务器侧预生成。
3. **secret 不入仓**：`data/download-secret.txt` 在 webroot 外，git 仓库不含；换 secret 即全部旧 token 失效。
4. **前端**：`download.html` 点击下载链接时 JS fetch token → 跳 `file.php?t=…`；token 签发失败**降级回直链**（fail-open，有意保留）。Gitee/GitHub 镜像链接不受影响。
5. 若要更严：`IP_BIND_MODE` 改 `'strict'`（token.php 与 file.php 两处一致改）。

## 自验

本机无 PHP 运行时，未跑 `php -l`；已用 Python 做括号/引号配平粗校 + 人工审读（两文件结构与 EasySSH 原版逐段对照，仅有效期逻辑与白名单口径替换）。上线后建议：`php -l token.php file.php` + `curl 'https://jmail.cn/api/download/token.php?f=Jmail-0.8.9.exe'` 应返回 `{"ok":true,"t":"...","expires_in":...}`。
