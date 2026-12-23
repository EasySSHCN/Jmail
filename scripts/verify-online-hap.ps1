# verify-online-hap.ps1 —— 线上产物再扫（发布第 6 步：替换后从线上再验一次）
#
# 背景（项目协调 2026-12-14 要求）：本地文件绿了不等于线上那份绿 ——
#   上传可能截断、CDN 可能是旧副本、URL 可能指错文件。
#   而"用户拿到的"是线上下载的那份，所以**必须下载回来重扫**。
#
# 判据（对线上下载的 HAP 实测，不看本地）：
#   L1 字节数 == 期望值
#   L2 sha256 == 期望值
#   L3 解包后 .so 的构建路径残留 == 0（含对照词有效）
#   L4 module.json 的 buildMode != debug
#
# 用法：
#   powershell -File scripts\verify-online-hap.ps1 -Url <hap-url> [-ExpectSha <sha>] [-ExpectSize <n>]
# 退出码：0 PASS / 1 哈希或尺寸不符 / 2 路径残留 / 3 debug 构建 / 4 对照失效 / 5 下载失败

param(
    [Parameter(Mandatory = $true)][string]$Url,
    [string]$ExpectSha,
    [long]$ExpectSize = 0,
    [string]$WorkDir
)

$ErrorActionPreference = 'Stop'
if (-not $WorkDir) { $WorkDir = Join-Path ([IO.Path]::GetTempPath()) ("online-hap-" + [Guid]::NewGuid().ToString('N').Substring(0, 8)) }
New-Item -ItemType Directory -Force -Path $WorkDir | Out-Null
$hap = Join-Path $WorkDir 'dl.hap'

Write-Output ("[1] 下载 {0}" -f $Url)
try {
    $sw = [Diagnostics.Stopwatch]::StartNew()
    Invoke-WebRequest -Uri $Url -OutFile $hap -UseBasicParsing -TimeoutSec 600
    $sw.Stop()
} catch {
    Write-Output ("ONLINE-HAP=FAIL reason=download-error {0}" -f $_.Exception.Message)
    exit 5
}

$size = (Get-Item $hap).Length
$sha = (Get-FileHash $hap -Algorithm SHA256).Hash.ToLower()
Write-Output ("[2] 下载完成 bytes={0:N0} 用时={1:N1}s" -f $size, $sw.Elapsed.TotalSeconds)
Write-Output ("[2] sha256={0}" -f $sha)

if ($ExpectSize -gt 0 -and $size -ne $ExpectSize) {
    Write-Output ("ONLINE-HAP=FAIL reason=size-mismatch expect={0} actual={1}" -f $ExpectSize, $size)
    exit 1
}
if ($ExpectSha -and $sha -ne $ExpectSha.ToLower()) {
    Write-Output ("ONLINE-HAP=FAIL reason=sha-mismatch expect={0}" -f $ExpectSha)
    exit 1
}

# ── 解包重扫 ──
$x = Join-Path $WorkDir 'x'
Copy-Item $hap (Join-Path $WorkDir 'a.zip') -Force
Expand-Archive (Join-Path $WorkDir 'a.zip') -DestinationPath $x -Force

$innerSo = Join-Path $x 'libs\arm64-v8a\libjmail_core_ohos.so'
if (-not (Test-Path $innerSo)) {
    Write-Output 'ONLINE-HAP=FAIL reason=no-so-in-hap'
    exit 1
}
$soBytes = [IO.File]::ReadAllBytes($innerSo)
$soText = [Text.Encoding]::UTF8.GetString($soBytes)
$forbidden = @('\<USER>', '<WORKSPACE_ROOT>', '<WORKSPACE>', 'B:\Users', 'B:/Users', '<BUILD_ROOT>', '<BUILD_ROOT>', '\.cargo', '/.cargo')
$leak = 0
$detail = @()
foreach ($f in $forbidden) {
    $n = ([regex]::Matches($soText, [regex]::Escape($f))).Count
    if ($n -gt 0) { $leak += $n; $detail += ("$f=$n") }
}
Write-Output ("[3] 线上 .so 路径残留 = {0}（{1}）" -f $leak, (($detail -join ' / ') -replace '^$', 'none'))

$ctrl = ([regex]::Matches($soText, [regex]::Escape('napi_register_module_v1'))).Count
Write-Output ("[3-对照] 控制词 napi_register_module_v1 = {0}（需 >0）" -f $ctrl)
if ($ctrl -le 0) {
    Write-Output 'ONLINE-HAP=FAIL reason=criteria-invalid'
    exit 4
}
if ($leak -gt 0) {
    Write-Output 'ONLINE-HAP=FAIL reason=path-leak（线上那份仍带构建路径）'
    exit 2
}

$modPath = Join-Path $x 'module.json'
if (Test-Path $modPath) {
    $m = Get-Content $modPath -Raw -Encoding UTF8 | ConvertFrom-Json
    $bm = [string]$m.app.buildMode
    $dg = [string]$m.app.debug
    Write-Output ("[4] buildMode={0} debug={1} versionName={2}" -f $bm, $dg, $m.app.versionName)
    if (($bm -eq 'debug') -or ($dg -eq 'true')) {
        Write-Output 'ONLINE-HAP=FAIL reason=buildmode-debug'
        exit 3
    }
}

Write-Output ("ONLINE-HAP-STATS bytes={0} sha={1} leak={2} control={3}" -f $size, $sha.Substring(0, 16), $leak, $ctrl)
Write-Output 'ONLINE-HAP=PASS'
exit 0
