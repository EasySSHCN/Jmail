# deploy-v081.ps1 -- Jmail v0.8.1 website deployment
#
# Two modes:
#   -LocalSim <dir>   simulate the full 4 steps against a LOCAL directory (no credentials needed)
#   (default)         real deploy via scripts/push-website.ps1 (needs FTP env vars)
#
# Real-deploy prereq (credentials MUST NOT be committed; read from env only):
#   $env:JMAIL_FTP_HOST / JMAIL_FTP_USER / JMAIL_FTP_PASS
#   $env:JMAIL_FTP_REMOTE_ROOT  (optional, default /www/wwwroot/jmail.cn)
#
# Acceptance contract (LEAD-defined): the script MUST end by printing exactly three lines
#     线上 version=?
#     线上 sha256=?
#     与本地一致=True/False
# and if the verdict is False it MUST exit 1.

param(
    [string]$LocalSim = '',      # e.g. .tmp/local-ftp-sim  -> simulate upload into this dir
    [switch]$DryRun,             # preflight only, no upload
    [string]$Version = '0.8.1'
)

$ErrorActionPreference = 'Stop'
# force UTF-8 console output so the three-line verdict is readable in any shell
try { [Console]::OutputEncoding = [System.Text.Encoding]::UTF8 } catch { }
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$fail = 0
function Log([string]$m)  { Write-Host ("[{0}] {1}" -f (Get-Date -Format 'HH:mm:ss'), $m) }
function Fail([string]$m) { Write-Host ("[{0}] [FAIL] {1}" -f (Get-Date -Format 'HH:mm:ss'), $m) -ForegroundColor Red; $script:fail++ }
function Ok([string]$m)   { Write-Host ("[{0}] [ok]   {1}" -f (Get-Date -Format 'HH:mm:ss'), $m) -ForegroundColor Green }
function Warn([string]$m) { Write-Host ("[{0}] [warn] {1}" -f (Get-Date -Format 'HH:mm:ss'), $m) -ForegroundColor Yellow }

function PrintVerdict([string]$onlineVersion, [string]$onlineSha, [string]$localSha) {
    $same = ($onlineSha -ne '' -and $localSha -ne '' -and $onlineSha -eq $localSha)
    Write-Host ""
    Write-Host ("线上 version={0}" -f $onlineVersion)
    Write-Host ("线上 sha256={0}" -f $onlineSha)
    Write-Host ("与本地一致={0}" -f $(if ($same) { 'True' } else { 'False' }))
    return $same
}

# ---------- preflight ----------
Log "=== Step 0: preflight ==="

$ftpHost = $env:JMAIL_FTP_HOST
$ftpUser = $env:JMAIL_FTP_USER
$ftpPass = $env:JMAIL_FTP_PASS
$root    = $env:JMAIL_FTP_REMOTE_ROOT
if (-not $root) { $root = '/www/wwwroot/jmail.cn' }

$needCred = (-not $LocalSim) -and (-not $DryRun)
if ($needCred) {
    $missing = @()
    foreach ($c in @(@{n='JMAIL_FTP_HOST';v=$ftpHost}, @{n='JMAIL_FTP_USER';v=$ftpUser}, @{n='JMAIL_FTP_PASS';v=$ftpPass})) {
        if (-not $c.v) { $missing += $c.n } else { Ok ("{0} set (len {1})" -f $c.n, $c.v.Length) }
    }
    if ($missing.Count -gt 0) {
        Fail ("credentials missing: {0}" -f ($missing -join ', '))
        Fail "abort (set env vars; never commit credentials)"
        exit 1
    }
    Ok ("remote root = {0}" -f $root)
} else {
    if ($LocalSim) { Ok ("LocalSim mode, target dir = {0}" -f $LocalSim) }
    else { Warn "DryRun mode (preflight only, nothing uploaded)" }
}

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
Ok ("SHA256SUMS entries = {0}" -f @(Get-Content $sumsPath -Encoding UTF8 | Where-Object { $_ -match '\S' }).Count)

if ($fail -gt 0) { Fail ("preflight failed with {0} issue(s), abort" -f $fail); exit 1 }

$localSha = if ($lj) { $lj.sha256 } else { '' }

if ($DryRun) {
    Log "=== DryRun: preflight green, nothing uploaded ==="
    $onlineNow = curl.exe -s --max-time 20 'https://jmail.cn/update/latest.json'
    $ov = '?'; $os = ''
    if ($onlineNow) {
        try { $oj = ($onlineNow -join '') | ConvertFrom-Json; $ov = $oj.version; $os = $oj.sha256 } catch { }
    }
    $same = PrintVerdict $ov $os $localSha
    if (-not $same) { exit 1 } else { exit 0 }
}

# ---------- Step 1: backup ----------
Log "=== Step 1: backup ==="
$backupDir = Join-Path $repo ('.tmp\deploy-backup-' + (Get-Date -Format 'yyyyMMdd-HHmmss'))
New-Item -ItemType Directory -Force -Path $backupDir | Out-Null
foreach ($f in ($files + $artifacts)) {
    $src = Join-Path $repo $f.local
    if (Test-Path $src) { Copy-Item $src $backupDir -Force -ErrorAction SilentlyContinue }
}
Ok ("backup -> {0} ({1} files)" -f $backupDir, (Get-ChildItem $backupDir -File).Count)

# ---------- Step 2: upload (real FTP or LocalSim copy) ----------
Log "=== Step 2: upload ==="
if ($LocalSim) {
    $simRoot = Join-Path $repo $LocalSim
    foreach ($d in @('update','downloads')) { New-Item -ItemType Directory -Force -Path (Join-Path $simRoot $d) | Out-Null }
    foreach ($f in ($files + $artifacts)) {
        $src = Join-Path $repo $f.local
        $dst = Join-Path $simRoot ($f.remote -replace '/','\')
        $dstDir = Split-Path $dst -Parent
        if (-not (Test-Path $dstDir)) { New-Item -ItemType Directory -Force -Path $dstDir | Out-Null }
        Copy-Item $src $dst -Force
    }
    Ok ("LocalSim: uploaded {0} files into {1}" -f (($files.Count) + ($artifacts.Count)), $simRoot)
} else {
    $pushScript = Join-Path $PSScriptRoot 'push-website.ps1'
    if (-not (Test-Path $pushScript)) { Fail "missing scripts/push-website.ps1"; exit 1 }
    & powershell -NoProfile -ExecutionPolicy Bypass -File $pushScript -UpdateOnly -RemoteRoot $root 2>&1 | ForEach-Object { "  $_" }
    if ($LASTEXITCODE -ne 0) { Fail ("push-website.ps1 exited {0}" -f $LASTEXITCODE); exit 1 }
    Ok "upload finished"
}

# ---------- Step 3: perms ----------
Log "=== Step 3: permissions ==="
if ($LocalSim) { Ok "LocalSim: permissions step skipped (no remote ownership)" }
else {
    # real deploy: push-website.ps1 handles chown/chmod per DEPLOY-UPDATE.md 0.3; record intent
    Ok "permissions handled by push-website.ps1 (chown www:www, chmod 644)"
}

# ---------- Step 4: verify ----------
Log "=== Step 4: verify (gate) ==="
Start-Sleep -Seconds 1
$ov = '?'; $os = ''
if ($LocalSim) {
    $simRoot = Join-Path $repo $LocalSim
    $simLj = Join-Path $simRoot 'update\latest.json'
    if (Test-Path $simLj) {
        $sj = Get-Content $simLj -Raw -Encoding UTF8 | ConvertFrom-Json
        $ov = $sj.version; $os = $sj.sha256
        Ok ("readback from {0}: version={1}" -f $simLj, $ov)
        $simPage = Join-Path $simRoot 'download.html'
        if ((Test-Path $simPage) -and ((Get-Content $simPage -Raw -Encoding UTF8) -match [regex]::Escape($Version))) { Ok ("download.html contains {0}" -f $Version) } else { Fail "download.html missing version string" }
    } else { Fail "LocalSim readback: latest.json not found at target" }
} else {
    $online = curl.exe -s --max-time 20 'https://jmail.cn/update/latest.json'
    if (-not $online) { Fail "online latest.json empty" }
    else {
        try {
            $oj = ($online -join '') | ConvertFrom-Json
            $ov = $oj.version; $os = $oj.sha256
            $hdr = curl.exe -s -I --max-time 20 'https://jmail.cn/update/latest.json' 2>&1 | Where-Object { $_ -match 'Last-Modified' }
            if ($hdr) { Ok ("online Last-Modified: {0}" -f ($hdr -join '').Trim()) }
        } catch { Fail ("online latest.json parse failed: {0}" -f $_.Exception.Message) }
    }
    $onlinePage = (curl.exe -s --max-time 20 'https://jmail.cn/download.html') -join ''
    if ($onlinePage -match [regex]::Escape($Version)) { Ok ("online download.html contains {0}" -f $Version) } else { Fail ("online download.html missing {0}" -f $Version) }
}

$same = PrintVerdict $ov $os $localSha
if ($same -and $fail -eq 0) { Log "DEPLOY OK"; exit 0 }
Fail ("post-deploy verify failed ({0} issue(s)) -- STOP; rollback backup at {1}" -f $fail, $backupDir)
exit 1
