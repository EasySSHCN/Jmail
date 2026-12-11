# deploy-v081.ps1 -- Jmail v0.8.1 website deployment (one command once credentials are set)
#
# Prereq: set 4 env vars (credentials MUST NOT be committed):
#   $env:JMAIL_FTP_HOST        = '<FTP_HOST>'
#   $env:JMAIL_FTP_USER        = '<FTP_USER>'
#   $env:JMAIL_FTP_PASS        = '<FTP_PASS>'
#   $env:JMAIL_FTP_REMOTE_ROOT = '/www/wwwroot/jmail.cn'   # optional, this is the default
#
# Usage:
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\deploy-v081.ps1
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\deploy-v081.ps1 -DryRun
#
# Four fixed steps (website/DEPLOY-UPDATE.md 0.3): backup -> upload -> perms -> verify (curl gate + sha256)

param(
    [switch]$DryRun,
    [string]$Version = '0.8.1'
)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$fail = 0
function Log([string]$m) { Write-Host ("[{0}] {1}" -f (Get-Date -Format 'HH:mm:ss'), $m) }
function Fail([string]$m) { Write-Host ("[{0}] [FAIL] {1}" -f (Get-Date -Format 'HH:mm:ss'), $m) -ForegroundColor Red; $script:fail++ }
function Ok([string]$m) { Write-Host ("[{0}] [ok]   {1}" -f (Get-Date -Format 'HH:mm:ss'), $m) -ForegroundColor Green }
function Warn([string]$m) { Write-Host ("[{0}] [warn] {1}" -f (Get-Date -Format 'HH:mm:ss'), $m) -ForegroundColor Yellow }

Log "=== Step 0: preflight ==="

$ftpHost = $env:JMAIL_FTP_HOST
$ftpUser = $env:JMAIL_FTP_USER
$ftpPass = $env:JMAIL_FTP_PASS
$root    = $env:JMAIL_FTP_REMOTE_ROOT
if (-not $root) { $root = '/www/wwwroot/jmail.cn' }

foreach ($c in @(@{n='JMAIL_FTP_HOST';v=$ftpHost}, @{n='JMAIL_FTP_USER';v=$ftpUser}, @{n='JMAIL_FTP_PASS';v=$ftpPass})) {
    if (-not $c.v) {
        if ($DryRun) { Warn ("credential missing: {0} (ignored in DryRun, required for real deploy)" -f $c.n) }
        else { Fail ("credential missing: {0}" -f $c.n) }
    } else { Ok ("{0} set (len {1})" -f $c.n, $c.v.Length) }
}
if ($fail -gt 0) { Fail "credentials incomplete, abort (use env vars, never commit them)"; exit 1 }
Ok ("remote root = {0}" -f $root)

$files = @(
    @{ local = 'website/update/latest.json';   remote = 'update/latest.json' },
    @{ local = 'website/downloads/SHA256SUMS'; remote = 'downloads/SHA256SUMS' },
    @{ local = 'website/download.html';        remote = 'download.html' },
    @{ local = 'website/changelog.html';       remote = 'changelog.html' }
)
$artifacts = @(
    @{ local = "releases/v$Version/Jmail-$Version.exe";                remote = "downloads/Jmail-$Version.exe" },
    @{ local = "releases/v$Version/Jmail-$Version-cn-arm64.apk";       remote = "downloads/Jmail-$Version-cn-arm64.apk" },
    @{ local = "releases/v$Version/Jmail-$Version-cn-armv7.apk";       remote = "downloads/Jmail-$Version-cn-armv7.apk" },
    @{ local = "releases/v$Version/Jmail-$Version-harmony-signed.hap"; remote = "downloads/Jmail-$Version-harmony-signed.hap" },
    @{ local = "releases/v$Version/SHA256SUMS.txt";                    remote = "downloads/SHA256SUMS.txt" }
)

foreach ($f in $files) {
    $p = Join-Path $repo $f.local
    if (-not (Test-Path $p)) { Fail ("missing file: {0}" -f $f.local) } else { Ok ("{0}  {1}B" -f $f.local, (Get-Item $p).Length) }
}
foreach ($a in $artifacts) {
    $p = Join-Path $repo $a.local
    if (-not (Test-Path $p)) { Fail ("missing artifact: {0}" -f $a.local) } else { Ok ("{0}  {1:N0}B" -f $a.local, (Get-Item $p).Length) }
}

$ljPath = Join-Path $repo 'website/update/latest.json'
$lj = $null
try {
    $lj = Get-Content $ljPath -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($lj.version -ne $Version) { Fail ("latest.json version={0}, expected {1}" -f $lj.version, $Version) }
    else { Ok ("latest.json version = {0}" -f $lj.version) }
    $exePath = Join-Path $repo ("releases/v{0}/Jmail-{0}.exe" -f $Version)
    if (Test-Path $exePath) {
        $real = (Get-FileHash $exePath).Hash.ToLower()
        if ($real -ne $lj.sha256) { Fail ("latest.json sha256 mismatch: json={0} exe={1}" -f $lj.sha256.Substring(0,16), $real.Substring(0,16)) }
        else { Ok ("latest.json sha256 matches release exe ({0})" -f $real.Substring(0,16)) }
    }
} catch { Fail ("latest.json parse failed: {0}" -f $_.Exception.Message) }

$sumsPath = Join-Path $repo 'website/downloads/SHA256SUMS'
$bytes = [System.IO.File]::ReadAllBytes($sumsPath)
if (($bytes -join ',') -match '13,10') { Fail "SHA256SUMS contains CRLF, must be LF" } else { Ok "SHA256SUMS line endings = LF" }

$sumLines = @(Get-Content $sumsPath -Encoding UTF8 | Where-Object { $_ -match '\S' })
Ok ("SHA256SUMS contains {0} entries" -f $sumLines.Count)

if ($fail -gt 0) { Fail ("preflight failed with {0} issue(s), abort" -f $fail); exit 1 }

if ($DryRun) {
    Log "=== DryRun: preflight all green, nothing uploaded ==="
    Log "=== curl gate preview (current ONLINE state, before deploy) ==="
    if ($lj) {
        Write-Host ("  expected: version={0}  sha256={1}" -f $lj.version, $lj.sha256.Substring(0,16))
    }
    $onlineNow = curl.exe -s --max-time 20 'https://jmail.cn/update/latest.json'
    if ($onlineNow) {
        try {
            $oj = ($onlineNow -join '') | ConvertFrom-Json
            Write-Host ("  online  : version={0}  sha256={1}" -f $oj.version, $oj.sha256.Substring(0,16))
            if ($oj.version -eq $Version) { Write-Host "  verdict : ALREADY DEPLOYED" } else { Write-Host "  verdict : NOT DEPLOYED YET (expected before upload)" }
        } catch { Write-Host "  online  : parse failed" }
    } else { Write-Host "  online  : empty response" }
    exit 0
}

Log "=== Step 1: local backup ==="
$backupDir = Join-Path $repo ('.tmp\deploy-backup-' + (Get-Date -Format 'yyyyMMdd-HHmmss'))
New-Item -ItemType Directory -Force -Path $backupDir | Out-Null
foreach ($f in ($files + $artifacts)) {
    $src = Join-Path $repo $f.local
    if (Test-Path $src) { Copy-Item $src $backupDir -Force -ErrorAction SilentlyContinue }
}
Ok ("backup -> {0} ({1} files)" -f $backupDir, (Get-ChildItem $backupDir -File).Count)

Log "=== Step 2: upload ==="
$pushScript = Join-Path $PSScriptRoot 'push-website.ps1'
if (-not (Test-Path $pushScript)) { Fail "missing scripts/push-website.ps1"; exit 1 }
& powershell -NoProfile -ExecutionPolicy Bypass -File $pushScript -UpdateOnly -RemoteRoot $root 2>&1 | ForEach-Object { "  $_" }
if ($LASTEXITCODE -ne 0) { Fail ("push-website.ps1 exited {0}" -f $LASTEXITCODE); exit 1 }
Ok "upload finished"

Log "=== Step 3: verify (curl gate + sha256) ==="
Start-Sleep -Seconds 3
$online = curl.exe -s --max-time 20 'https://jmail.cn/update/latest.json'
if (-not $online) { Fail "online latest.json empty"; exit 1 }
try {
    $oj = ($online -join '') | ConvertFrom-Json
    if ($oj.version -eq $Version) { Ok ("online version = {0}" -f $oj.version) } else { Fail ("online version = {0}, expected {1}" -f $oj.version, $Version) }
    if ($lj -and $oj.sha256 -eq $lj.sha256) { Ok "online sha256 matches local" } elseif ($lj) { Fail ("online sha256={0} != local {1}" -f $oj.sha256.Substring(0,16), $lj.sha256.Substring(0,16)) }
} catch { Fail ("online latest.json parse failed: {0}" -f $_.Exception.Message) }

$onlinePage = (curl.exe -s --max-time 20 'https://jmail.cn/download.html') -join ''
if ($onlinePage -match [regex]::Escape($Version)) { Ok ("online download.html contains {0}" -f $Version) } else { Fail ("online download.html missing {0}" -f $Version) }

Log ""
if ($fail -eq 0) { Log "DEPLOY OK - online readback all consistent"; exit 0 }
else { Fail ("post-deploy verify failed with {0} issue(s) -- STOP. Rollback from {1}" -f $fail, $backupDir); exit 1 }
