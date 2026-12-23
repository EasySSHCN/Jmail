# deploy-admin-btn.ps1 - four-step deploy for R-20261209-018 (admin button/modal fix)
# Usage:  powershell -File scripts\deploy-admin-btn.ps1 -KeyPath <path-to-<DEPLOY_KEY_NAME>-key> [-Host_ <DEPLOY_USER>@<DEPLOY_HOST>] [-Webroot <WEBROOT>]
# Steps: 1) remote backup  2) scp to /tmp + atomic mv  3) chown www:www + chmod 644  4) sha256 both sides + live checks
param(
    [Parameter(Mandatory = $true)][string]$KeyPath,
    [string]$Host_ = "<DEPLOY_USER>@<DEPLOY_HOST>",
    [string]$Webroot = "<WEBROOT>"
)
$ErrorActionPreference = "Stop"
$sshArgs = @("-i", $KeyPath, "-o", "BatchMode=yes", "-o", "ConnectTimeout=10", $Host_)
$files = @("admin.html", "ab-admin-events.js", "stats-admin.js", "visit-admin.js")
$src = Join-Path $PSScriptRoot "..\website"
$stamp = Get-Date -Format "yyyyMMddHHmmss"
$bak = "<DEPLOY_HOME>/bak-jmail-admbtn-$stamp"

function Ssh([string]$cmd) {
    Write-Output ">>> ssh $cmd"
    & ssh @sshArgs $cmd
    if ($LASTEXITCODE -ne 0) { throw "ssh step failed: $cmd" }
}
function Scp([string]$local, [string]$remote) {
    & scp -i $KeyPath -o BatchMode=yes -o ConnectTimeout=10 $local "${Host_}:$remote"
    if ($LASTEXITCODE -ne 0) { throw "scp failed: $local" }
}

Write-Output "== step 0: preflight =="
Ssh "echo SSH-OK && test -d $Webroot && echo WEBROOT-OK"
foreach ($f in $files) {
    if (-not (Test-Path (Join-Path $src $f))) { throw "local file missing: $f" }
}

Write-Output "== step 1: remote backup $bak =="
Ssh "mkdir -p $bak && cd $Webroot && cp --parents $($files -join ' ') $bak/ && ls -l $bak/$Webroot"

Write-Output "== step 2: upload to /tmp + atomic mv =="
foreach ($f in $files) {
    $tmpRemote = "/tmp/admbtn-$stamp-$f"
    Scp (Join-Path $src $f) $tmpRemote
}
Ssh ("cd /tmp && " + (($files | ForEach-Object { "mv -f admbtn-$stamp-$_ $Webroot/$_" }) -join " && "))

Write-Output "== step 3: chown www:www + chmod 644 =="
Ssh ("cd $Webroot && chown www:www $($files -join ' ') && chmod 644 $($files -join ' ')")

Write-Output "== step 4: sha256 both sides =="
$localHashes = foreach ($f in $files) {
    $h = (Get-FileHash (Join-Path $src $f) -Algorithm SHA256).Hash.ToLower()
    "$h  $f"
}
$remoteHashes = (& ssh @sshArgs "cd $Webroot && sha256sum $($files -join ' ')")
Write-Output "--- local ---"; $localHashes
Write-Output "--- remote ---"; $remoteHashes
$mismatch = 0
foreach ($f in $files) {
    $lh = ((Get-FileHash (Join-Path $src $f) -Algorithm SHA256).Hash.ToLower())
    $rh = ($remoteHashes | Where-Object { $_ -match [regex]::Escape($f) }) -replace '\s.*$', ''
    if ($lh -ne $rh) { Write-Output "MISMATCH: $f local=$lh remote=$rh"; $mismatch++ }
}
if ($mismatch -gt 0) { throw "$mismatch file(s) sha256 mismatch" }

Write-Output "== step 5: live checks =="
Ssh "curl -sk -o /dev/null -w 'admin.html %{http_code}\n' https://127.0.0.1/admin.html --resolve jmail.cn:443:127.0.0.1 || true"
$liveAdmin = (& ssh @sshArgs "curl -sk https://127.0.0.1/admin.html --resolve jmail.cn:443:127.0.0.1 | grep -o 'width: 860px; max-width: 92vw' | head -1")
Write-Output "live modal 860 marker: $liveAdmin"
$liveVisit = (& ssh @sshArgs "curl -sk https://127.0.0.1/visit-admin.js?v=20261209j | grep -c 'modal-box.vst-wide' || true")
Write-Output "live visit compound selector count: $liveVisit"
$liveAb = (& ssh @sshArgs "curl -sk https://127.0.0.1/ab-admin-events.js?v=20261209h | grep -c 'adm-btn danger' || true")
Write-Output "live ab adm-btn danger count: $liveAb"

Write-Output "== DONE: deployed with backup $bak =="
