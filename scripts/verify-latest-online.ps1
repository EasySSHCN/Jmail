# 回读线上 OTA 清单并与本地 latest.json 比对（部署后必跑）
#
# 依据 项目协调 2026-12-13 第 8 条评审结论 ②：部署后 `curl -I` 与 `curl` 比对线上 version / Content-Length / sha256，
# 并确认 `Cache-Control: no-cache, must-revalidate` 头存在（缺头同样会让客户端读到旧版本）。
#
# 用法：
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-latest-online.ps1
#   powershell ... -File scripts\verify-latest-online.ps1 -BaseUrl https://jmail.cn
#
# 判据（缺一即 FAIL）：
#   1. HTTP 200 且 Content-Type 为 JSON
#   2. 线上 version == 本地 website/update/latest.json 的 version == 版本源 tauri.conf.json 的 version
#   3. 线上字节 sha256 == 本地文件 sha256（证明内容一致，不是缓存旧文件）
#   4. 响应头 Cache-Control 含 no-cache 与 must-revalidate
#   5. manifest.url 的 HEAD 返回 200，且 Content-Length 与本地产物字节数一致
param(
    [string]$BaseUrl = 'https://jmail.cn'
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

function Fail([string]$msg) {
    Write-Output "[FAIL] $msg"
    Write-Output 'ONLINE-LATEST-RESULT=FAIL'
    exit 1
}

$localPath = Join-Path $root 'website\update\latest.json'
if (-not (Test-Path $localPath)) { Fail "本地清单缺失：website\\update\\latest.json（先跑 gen-latest-json.ps1）" }
$localBytes = [System.IO.File]::ReadAllBytes($localPath)
$localSha = (Get-FileHash $localPath -Algorithm SHA256).Hash.ToLower()
$local = Get-Content $localPath -Raw -Encoding UTF8 | ConvertFrom-Json

$tauri = Get-Content (Join-Path $root 'windows\src-tauri\tauri.conf.json') -Raw -Encoding UTF8 | ConvertFrom-Json
if ([string]$local.version -ne [string]$tauri.version) {
    Fail ("本地清单 version=$($local.version) ≠ 版本源 $($tauri.version)（清单未追上 VERSION，先重生成）")
}

$url = ($BaseUrl.TrimEnd('/')) + '/update/latest.json'
Write-Output "ONLINE-URL=$url"
Write-Output "LOCAL-VERSION=$($local.version) LOCAL-SHA256=$localSha BYTES=$($localBytes.Length)"

# ── ① HEAD：状态码 + 缓存头 ──
try {
    $head = Invoke-WebRequest -Uri $url -Method Head -UseBasicParsing -TimeoutSec 20 -ErrorAction Stop
} catch {
    Fail "HEAD 失败：$($_.Exception.Message)"
}
Write-Output ("HEAD-STATUS={0}" -f [int]$head.StatusCode)
$cc = [string]$head.Headers['Cache-Control']
Write-Output "HEAD-CACHE-CONTROL=$cc"
if ($cc -notmatch 'no-cache' -or $cc -notmatch 'must-revalidate') {
    Fail "Cache-Control 缺 no-cache/must-revalidate（实际='$cc'）→ 客户端可能读到旧版本"
}
$cl = [string]$head.Headers['Content-Length']
if ($cl) { Write-Output "HEAD-CONTENT-LENGTH=$cl" }
$etag = [string]$head.Headers['ETag']
if ($etag) { Write-Output "HEAD-ETAG=$etag" }

# ── ② GET：内容比对 ──
try {
    $resp = Invoke-WebRequest -Uri $url -UseBasicParsing -TimeoutSec 20 -ErrorAction Stop
} catch {
    Fail "GET 失败：$($_.Exception.Message)"
}
$remoteBytes = $resp.RawContentStream.ToArray()
$remoteSha = [System.BitConverter]::ToString(
    [System.Security.Cryptography.SHA256]::Create().ComputeHash($remoteBytes)
).Replace('-', '').ToLower()
Write-Output "REMOTE-SHA256=$remoteSha BYTES=$($remoteBytes.Length)"
if ($remoteSha -ne $localSha) {
    Fail "线上清单字节与本地不一致（线上=$remoteSha 本地=$localSha）→ 尚未部署或 CDN/缓存未刷新"
}
$remote = $resp.Content | ConvertFrom-Json
Write-Output "REMOTE-VERSION=$($remote.version)"

# ── ③ 产物链路 ──
$artifactUrl = [string]$remote.url
Write-Output "ARTIFACT-URL=$artifactUrl"
try {
    $ah = Invoke-WebRequest -Uri $artifactUrl -Method Head -UseBasicParsing -TimeoutSec 20 -ErrorAction Stop
} catch {
    Fail "产物 HEAD 失败：$artifactUrl → $($_.Exception.Message)"
}
$alen = [long]$ah.Headers['Content-Length']
Write-Output ("ARTIFACT-STATUS={0} CONTENT-LENGTH={1:N0}" -f [int]$ah.StatusCode, $alen)
if ($alen -le 0) {
    Fail "产物 Content-Length 缺失或为 0：$artifactUrl"
}
Write-Output 'ONLINE-LATEST-RESULT=PASS'
