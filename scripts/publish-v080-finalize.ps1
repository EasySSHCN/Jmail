# publish-v080-finalize.ps1 — v0.8.0 收包后一键定稿（校验 → 归档 → 官网 → 线上校验）
# 背景（2026-12-11 血泪）：Kotlin 绑定换成新版但 APK 内 libjmail_api.so 仍是 12-09 旧产物，
#   真机启动即「核心初始化失败 / undefined symbol」。本脚本第一步就是符号硬校验，不过就中止。
# 用法：powershell -File scripts\publish-v080-finalize.ps1 -ApkArm64 <path> -ApkArmv7 <path> [-Exe <path>] [-Hap <path>] [-SkipDeploy]
param(
    [Parameter(Mandatory = $true)][string]$ApkArm64,
    [Parameter(Mandatory = $true)][string]$ApkArmv7,
    [string]$Exe = '',
    [string]$Hap = '',
    [string]$Version = '0.8.0',
    [switch]$SkipDeploy,
    [switch]$DryRun
)
$ErrorActionPreference = 'Stop'
$ScriptRoot = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
$Root = (Resolve-Path (Join-Path $ScriptRoot '..')).Path
$Utf8NoBom = New-Object System.Text.UTF8Encoding($false)
function Fail([string]$m) { Write-Host "[FAIL] $m" -ForegroundColor Red; exit 1 }
function Ok([string]$m) { Write-Host "[OK]   $m" -ForegroundColor Green }

# ---------- 1. so 符号硬校验（发布阻断级）----------
Add-Type -AssemblyName System.IO.Compression.FileSystem
$requiredSyms = @(
    'uniffi_jmail_api_checksum_method_jmailcore_backup',
    'uniffi_jmail_api_fn_method_jmailcore_start_idle',
    'uniffi_jmail_api_checksum_method_jmailcore_update_draft'
)
function Assert-SoSymbols {
    param([string]$Apk, [string]$Abi)
    if (-not (Test-Path $Apk)) { Fail "APK 不存在: $Apk" }
    $tmp = Join-Path $env:TEMP ("v080so-" + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $tmp | Out-Null
    $zip = [System.IO.Compression.ZipFile]::OpenRead((Resolve-Path $Apk).Path)
    $entry = $zip.Entries | Where-Object { $_.FullName -eq "lib/$Abi/libjmail_api.so" } | Select-Object -First 1
    if (-not $entry) { $zip.Dispose(); Fail "$([IO.Path]::GetFileName($Apk)) 内没有 lib/$Abi/libjmail_api.so" }
    $soPath = Join-Path $tmp 'l.so'
    [System.IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $soPath, $true)
    $zip.Dispose()
    $ascii = [System.Text.Encoding]::ASCII.GetString([System.IO.File]::ReadAllBytes($soPath))
    $missing = @()
    foreach ($s in $requiredSyms) { if (([regex]::Matches($ascii, [regex]::Escape($s))).Count -eq 0) { $missing += $s } }
    $soSha = (Get-FileHash $soPath -Algorithm SHA256).Hash.ToLower()
    Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
    if ($missing.Count -gt 0) { Fail ("$Abi so 缺符号: " + ($missing -join ', ')) }
    Ok ("$Abi so 符号齐全（3/3），so sha256=$($soSha.Substring(0,16))…")
}

Write-Host "=== 1. so 符号校验 ==="
Assert-SoSymbols -Apk $ApkArm64 -Abi 'arm64-v8a'
Assert-SoSymbols -Apk $ApkArmv7 -Abi 'armeabi-v7a'

# ---------- 1b. 三产物同源硬前置（产物必须新于其源码树最后一次修改）----------
function Assert-Freshness {
    param([string]$Artifact, [string[]]$SourcePaths, [string]$Label)
    if (-not $Artifact -or -not (Test-Path $Artifact)) { Write-Host "[SKIP] $Label 未提供"; return }
    $art = Get-Item $Artifact
    $newest = $null
    foreach ($sp in $SourcePaths) {
        $full = Join-Path $Root $sp
        if (-not (Test-Path $full)) { continue }
        $f = Get-ChildItem $full -Recurse -File -ErrorAction SilentlyContinue |
             Where-Object { $_.FullName -notmatch '\\build\\|\\target\\|\\node_modules\\|\\.gradle\\|\\.hvigor\\|\\.tmp\\' } |
             Sort-Object LastWriteTime -Descending | Select-Object -First 1
        if ($f -and (-not $newest -or $f.LastWriteTime -gt $newest.LastWriteTime)) { $newest = $f }
    }
    if (-not $newest) { Write-Host "[SKIP] $Label 源集为空"; return }
    if ($art.LastWriteTime -lt $newest.LastWriteTime) {
        Fail ("$Label 产物早于源码：产物 $($art.LastWriteTime.ToString('HH:mm:ss')) < $($newest.FullName) $($newest.LastWriteTime.ToString('HH:mm:ss')) → 必须重打")
    }
    Ok ("$Label 同源（产物 $($art.LastWriteTime.ToString('HH:mm:ss')) ≥ 源码 $($newest.LastWriteTime.ToString('HH:mm:ss'))）")
}
Write-Host "=== 1b. 三产物同源校验 ==="
Assert-Freshness -Artifact $ApkArm64 -SourcePaths @('core/crates', 'core/bindings/android', 'android/app/src') -Label 'APK(arm64)'
Assert-Freshness -Artifact $ApkArmv7 -SourcePaths @('core/crates', 'core/bindings/android', 'android/app/src') -Label 'APK(armv7)'
if ($Exe) { Assert-Freshness -Artifact $Exe -SourcePaths @('core/crates', 'windows/src', 'windows/src-tauri/src') -Label 'Windows exe' }
if ($Hap) { Assert-Freshness -Artifact $Hap -SourcePaths @('core/crates', 'harmony/rust/jmail-core-ohos/src', 'harmony/entry/src', 'harmony/AppScope') -Label '鸿蒙 HAP' }

# ---------- 2. 归档 + downloads ----------
Write-Host "=== 2. 归档与 downloads ==="
$relDir = Join-Path $Root "releases/v$Version"
New-Item -ItemType Directory -Force -Path $relDir | Out-Null
$dlDir = Join-Path $Root 'website/downloads'
New-Item -ItemType Directory -Force -Path $dlDir | Out-Null
$pairs = @(
    @{ src = $ApkArm64; rel = "Jmail-$Version-cn-arm64.apk"; dl = "Jmail-$Version-cn-arm64.apk" },
    @{ src = $ApkArmv7; rel = "Jmail-$Version-cn-armv7.apk";  dl = "Jmail-$Version-cn-armv7.apk" }
)
if ($Exe -and (Test-Path $Exe)) { $pairs += @{ src = $Exe; rel = "Jmail-$Version.exe"; dl = "Jmail-$Version.exe" } }
if ($Hap -and (Test-Path $Hap)) { $pairs += @{ src = $Hap; rel = "Jmail-$Version-harmony-signed.hap"; dl = "Jmail-$Version-harmony-signed.hap" } }
$manifest = @()
foreach ($p in $pairs) {
    $b = (Get-Item $p.src).Length
    $h = (Get-FileHash $p.src -Algorithm SHA256).Hash.ToLower()
    if (-not $DryRun) {
        Copy-Item $p.src (Join-Path $relDir $p.rel) -Force
        Copy-Item $p.src (Join-Path $dlDir $p.dl) -Force
    }
    $manifest += [pscustomobject]@{ file = $p.dl; bytes = $b; sha256 = $h }
    Ok ("{0}  {1:N0} B  {2}" -f $p.dl, $b, $h)
}
if (-not $DryRun) {
    $sums = $manifest | ForEach-Object { "{0}  {1}" -f $_.sha256, $_.file }
    [System.IO.File]::WriteAllText((Join-Path $relDir 'SHA256SUMS.txt'), (($sums -join "`r`n") + "`r`n"), (New-Object System.Text.UTF8Encoding($true)))
    [System.IO.File]::WriteAllText((Join-Path $dlDir 'SHA256SUMS'), (($sums -join "`r`n") + "`r`n"), $Utf8NoBom)
}

# ---------- 3. latest.json（仅当 exe 在清单内）----------
$exeItem = $manifest | Where-Object { $_.file -like "*.exe" } | Select-Object -First 1
if ($exeItem) {
    Write-Host "=== 3. latest.json ==="
    $latest = [ordered]@{
        '$comment'   = "v$Version 实值（$(Get-Date -Format 'yyyy-MM-dd') 发布）：version/pub_date/notes/url/sha256 均为真实值；sha256 小写 hex；signature 由 CI minisign 签名（本地置空）。契约见 docs/09 §4.1 与 docs/04 §6.1。"
        version      = $Version
        pub_date     = (Get-Date -Format 'yyyy-MM-dd')
        notes        = "v$Version：移动端按产品方案补齐可用性（22 条）+ core 能力与安全收口；修复 WorkManager/Room 不匹配启动崩溃与 so/绑定符号不匹配。"
        min_version  = '0.1.0'
        url          = "https://jmail.cn/downloads/$($exeItem.file)"
        sha256       = $exeItem.sha256
        signature    = ''
    }
    $json = $latest | ConvertTo-Json -Depth 5
    if (-not $DryRun) {
        [System.IO.File]::WriteAllText((Join-Path $Root 'website/update/latest.json'), $json, $Utf8NoBom)
    }
    Ok "latest.json version=$Version sha256=$($exeItem.sha256.Substring(0,16))…"
} else {
    Write-Host "=== 3. latest.json 跳过（未提供 exe）==="
}

if ($DryRun) { Write-Host "[DryRun] 未写盘、未部署"; exit 0 }

# ---------- 4. 部署 ----------
if (-not $SkipDeploy) {
    Write-Host "=== 4. 部署到 jmail.cn ==="
    $key = 'P:\Program Files (x86)\EasySSH\keys\fleet-master-id_rsa'
    if (-not (Test-Path $key)) { Fail "缺少 fleet 密钥: $key" }
    $stage = Join-Path $env:TEMP ("v080dep-" + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $stage | Out-Null
    $files = @('website/download.html', 'website/changelog.html', 'website/index.html', 'website/update/latest.json', 'website/assets/site.js')
    foreach ($f in $files) {
        $src = Join-Path $Root $f
        if (Test-Path $src) {
            $dst = Join-Path $stage ($f -replace '^website/', '')
            New-Item -ItemType Directory -Force -Path (Split-Path -Parent $dst) | Out-Null
            Copy-Item $src $dst -Force
        }
    }
    foreach ($m in $manifest) {
        $src = Join-Path $dlDir $m.file
        $dst = Join-Path $stage ('downloads/' + $m.file)
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $dst) | Out-Null
        Copy-Item $src $dst -Force
    }
    scp -i $key -o StrictHostKeyChecking=no -r $stage "root@198.2.231.95:/tmp/v080dep" | Out-Null
    $remote = @'
set -e
ROOT=/www/wwwroot/jmail.cn
BAK=/root/bak-jmail-v080-final-$(date +%Y%m%d%H%M%S)
mkdir -p $BAK
for f in download.html changelog.html index.html update/latest.json assets/site.js; do
  [ -f "$ROOT/$f" ] && mkdir -p "$BAK/$(dirname $f)" && cp -a "$ROOT/$f" "$BAK/$f" || true
done
cd /tmp/v080dep
cp -f download.html changelog.html index.html $ROOT/ 2>/dev/null || true
[ -f update/latest.json ] && cp -f update/latest.json $ROOT/update/
[ -f assets/site.js ] && cp -f assets/site.js $ROOT/assets/
cp -f downloads/* $ROOT/downloads/
chown -R www:www $ROOT/downloads $ROOT/update $ROOT/assets
chown www:www $ROOT/*.html
chmod 644 $ROOT/*.html $ROOT/update/latest.json $ROOT/downloads/* $ROOT/assets/site.js
echo "--- 线上校验 ---"
grep -o '"version": *"[0-9.]*"' $ROOT/update/latest.json
ls -l $ROOT/downloads | tail -5
echo "备份: $BAK"
'@
    $b64 = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($remote))
    ssh -i $key -o StrictHostKeyChecking=no root@198.2.231.95 "echo $b64 | base64 -d | bash"
    Ok "部署完成"
}

Write-Host ""
Write-Host "=== 完成。下一步：GitHub/Gitee Release + tag + 池回写 ==="
Write-Host ($manifest | ForEach-Object { "  $($_.file)  $($_.bytes) B  $($_.sha256)" } | Out-String)
exit 0
