# deploy-v082-ssh.ps1 -- Jmail website deploy over fleet SSH (no FTP)
# Why: v0.8.1 never reached the site because FTP creds were missing. This path uses
#      the fleet key (root@<host>) and performs the 4-step discipline:
#        1) backup the files being replaced into /root/bak-jmail-v<ver>-<ts>
#        2) upload staged files to /tmp/<tag> then move into place (atomic for latest.json)
#        3) chown www:www + chmod 644
#        4) read back sha256 of every deployed file and print verdicts
# ASCII-only on purpose: no BOM requirement under PowerShell 5.1.
#
# Usage:
#   powershell -File scripts\deploy-v082-ssh.ps1 -StageDir <dir> -Version 0.8.2 \
#       -Key 'P:\Program Files (x86)\EasySSH\keys\fleet-master-id_rsa' -Host root@198.2.231.95
#   add -VerifyOnly to only read back hashes of what is already deployed.
param(
    [string]$StageDir,
    [string]$Version = '0.8.2',
    [string]$Key = 'P:\Program Files (x86)\EasySSH\keys\fleet-master-id_rsa',
    [string]$HostName = 'root@198.2.231.95',
    [string]$WebRoot = '/www/wwwroot/jmail.cn',
    [switch]$VerifyOnly
)
$ErrorActionPreference = 'Stop'
function Log([string]$m) { Write-Output ("[" + (Get-Date -Format 'HH:mm:ss') + "] " + $m) }

if (-not $Key -or -not (Test-Path $Key)) { throw "key not found: $Key" }
$sshOpts = @('-i', $Key, '-o', 'StrictHostKeyChecking=no', '-o', 'ConnectTimeout=20')

$tag = 'jmv' + ($Version -replace '\.', '') + '-' + (Get-Date -Format 'yyyyMMddHHmmss')

# ---- file list (relative to WebRoot, forward slashes) ----
$files = @(
    'update/latest.json',
    'downloads/SHA256SUMS',
    'download.html', 'changelog.html', 'index.html',
    'security.html', 'compare.html', 'manual.html', 'docs.html', 'features.html', 'contributing.html',
    'assets/site.js', 'assets/i18n.js'
)
$payloads = @(
    "Jmail-$Version.exe",
    "Jmail-$Version-cn-arm64.apk",
    "Jmail-$Version-cn-armv7.apk",
    "Jmail-$Version-harmony-signed.hap",
    "Jmail-0.8.1.exe",
    "Jmail-0.8.1-cn-arm64.apk",
    "Jmail-0.8.1-cn-armv7.apk",
    "Jmail-0.8.1-harmony-signed.hap"
)
foreach ($p in $payloads) { $files += "downloads/$p" }

if (-not $VerifyOnly) {
    if (-not $StageDir -or -not (Test-Path $StageDir)) { throw "StageDir missing: $StageDir" }
    Log "stage = $StageDir"
    foreach ($f in $files) {
        $local = Join-Path $StageDir ($f -replace '/', '\')
        if (-not (Test-Path $local)) { throw "staged file missing: $f ($local)" }
    }
    Log ("staged files ok: " + $files.Count)

    # ---- step 1-4 remote script (base64 to avoid quoting hell) ----
    $remote = @"
set -e
ROOT=$WebRoot
BAK=/root/bak-jmail-v$Version-\$(date +%Y%m%d%H%M%S)
mkdir -p \$BAK
for f in $($files -join ' '); do
  if [ -f "\$ROOT/\$f" ]; then mkdir -p "\$BAK/\$(dirname "\$f")"; cp -a "\$ROOT/\$f" "\$BAK/\$f"; fi
done
echo "[1/4] backup done: \$BAK"

for f in $($files -join ' '); do
  d=\$(dirname "\$f")
  mkdir -p "\$ROOT/\$d"
  cp -f "/tmp/$tag/\$f" "/tmp/$tag/\$f.new"
  if [ "\$f" = "update/latest.json" ] || [ "\$f" = "downloads/SHA256SUMS" ]; then
    mv -f "/tmp/$tag/\$f.new" "\$ROOT/\$f"
  else
    mv -f "/tmp/$tag/\$f.new" "\$ROOT/\$f"
  fi
done
echo "[2/4] files placed"

chown -R www:www "\$ROOT/downloads" "\$ROOT/update" "\$ROOT/assets"
chown www:www \$ROOT/*.html
chmod 644 \$ROOT/*.html "\$ROOT/update/latest.json" "\$ROOT/downloads/"* "\$ROOT/assets/site.js" "\$ROOT/assets/i18n.js"
echo "[3/4] perms www:www/644"

echo "[4/4] server readback"
cd \$ROOT
sha256sum $($files -join ' ')
stat -c '%n size=%s Change=%z' update/latest.json
grep -o '"version"[^,]*' update/latest.json || true
echo "BAK=\$BAK"
"@

    Log "uploading stage -> /tmp/$tag"
    & scp @sshOpts -r $StageDir "$HostName`:/tmp/$tag" 2>&1 | Out-String | Write-Output
    if ($LASTEXITCODE -ne 0) { throw "scp failed ($LASTEXITCODE)" }

    $b64 = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($remote))
    Log "running remote steps"
    $out = & ssh @sshOpts $HostName "echo $b64 | base64 -d | bash" 2>&1
    $out | Write-Output
    if ($LASTEXITCODE -ne 0) { throw "remote deploy failed ($LASTEXITCODE)" }
} else {
    Log "verify-only mode"
    $out = & ssh @sshOpts $HostName ("cd $WebRoot && sha256sum " + ($files -join ' ')) 2>&1
    $out | Write-Output
}

# ---- local vs remote hash comparison (deploy gate) ----
$localMap = @{}
if ($StageDir -and (Test-Path $StageDir)) {
    foreach ($f in $files) {
        $local = Join-Path $StageDir ($f -replace '/', '\')
        if (Test-Path $local) { $localMap[$f] = (Get-FileHash $local -Algorithm SHA256).Hash.ToLowerInvariant() }
    }
}
$remoteOut = & ssh @sshOpts $HostName ("cd $WebRoot && sha256sum " + ($files -join ' ')) 2>&1
$remoteMap = @{}
foreach ($line in $remoteOut) {
    if ($line -match '^([0-9a-fA-F]{64})\s+(.+)$') { $remoteMap[$Matches[2].Trim()] = $Matches[1].ToLowerInvariant() }
}
$bad = 0
foreach ($f in $files) {
    $l = $localMap[$f]; $r = $remoteMap[$f]
    $verdict = if ($l -and $r -and ($l -eq $r)) { 'MATCH' } elseif (-not $l) { 'LOCAL-MISSING' } elseif (-not $r) { 'REMOTE-MISSING' } else { 'DIFF' }
    if ($verdict -ne 'MATCH') { $bad++ }
    Write-Output ("{0,-46} {1}  local={2} remote={3}" -f $f, $verdict, $(if($l){$l.Substring(0,12)}else{'-'}), $(if($r){$r.Substring(0,12)}else{'-'}))
}
if ($bad -gt 0) { Write-Output "[FAIL] hash mismatches: $bad"; exit 1 }
Write-Output "[PASS] local/remote sha256 all equal ($($files.Count) files)"
exit 0
