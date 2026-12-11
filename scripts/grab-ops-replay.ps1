# grab-ops-replay.ps1 -- capture the sync_op replay signal for Jmail
#
# WHY
#   Window 10 proved the write path is *mechanically* complete:
#     - setFlag enqueues a sync_op        (jmail-api/src/lib.rs:2997)
#     - full_sync calls replay_pending_ops (jmail-sync/src/engine.rs:413)
#   yet two full sync rounds produced no `UID STORE` on the mock. So the replay
#   either (a) succeeded but the mock mishandled it, (b) was rejected by the
#   folder/uidvalidity guards (engine.rs:975 / :987), or (c) never saw the op
#   because pending_sync_ops() returned nothing.
#
#   The three states are distinguishable from ONE signal: the OpsReplayed event
#   emitted at engine.rs:417-421:
#        "sync_op 回放：成功 {done} / 失败 {failed} / 退避 {retried}"
#   plus the UI sync chip text (dual-signal requirement).
#
# USAGE
#   1. clear logcat buffer FIRST   (otherwise old lines mask the target)
#   2. perform the star action in the app
#   3. run this script -> writes a full log to docs/evidence/pending-merge/
#
#   powershell -NoProfile -File scripts\grab-ops-replay.ps1 -Serial 192.168.200.161:5555

param(
    [string]$Serial = '192.168.200.161:5555',
    [string]$Adb = 'B:\dev\android-sdk\platform-tools\adb.exe'
)

$ErrorActionPreference = 'Continue'
try { [Console]::OutputEncoding = [System.Text.Encoding]::UTF8 } catch { }

$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$outDir = Join-Path $repo 'docs\evidence\pending-merge'
if (-not (Test-Path $outDir)) { New-Item -ItemType Directory -Force -Path $outDir | Out-Null }
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$logPath = Join-Path $outDir ("v081-ops-replay-$stamp.log")

function Log([string]$m) {
    $line = ('[{0}] {1}' -f (Get-Date -Format 'HH:mm:ss'), $m)
    Write-Host $line
    $script:lines += $line
}
$script:lines = @()

Log "=== step 1: clear logcat buffer (LEAD requirement) ==="
& $Adb -s $Serial logcat -c 2>&1 | Out-Null
Start-Sleep -Milliseconds 500
$afterClear = @(& $Adb -s $Serial logcat -d 2>&1)
Log ("buffer after clear = {0} lines (expect ~0)" -f $afterClear.Count)

Log "=== step 2: wait for the operator to star a message ==="
Log "  (perform: open first mail -> more -> star -> back -> pull-to-refresh)"
Log "  capturing for 40s..."

$deadline = (Get-Date).AddSeconds(40)
$all = New-Object System.Collections.Generic.List[string]
while ((Get-Date) -lt $deadline) {
    $chunk = & $Adb -s $Serial logcat -d 2>&1
    if ($chunk) { $all.AddRange([string[]]$chunk) }
    Start-Sleep -Seconds 3
}

Log ("captured {0} logcat lines" -f $all.Count)

Log "=== step 3: extract the signals ==="
$patterns = @(
    'sync_op 回放',
    'OpsReplayed',
    'sync_op',
    'UID STORE',
    'store_flags',
    'JmailDebug',
    'pending_sync_ops',
    'Flags',
    'Flag'
)
$hits = @()
foreach ($p in $patterns) {
    $m = @($all | Select-String -Pattern ([regex]::Escape($p)) -SimpleMatch:$false)
    Log ("  pattern '{0}' -> {1} hit(s)" -f $p, $m.Count)
    if ($m.Count -gt 0) {
        $m | Select-Object -First 5 | ForEach-Object { Log ("    " + $_.Line.Trim()) }
        $hits += $m
    }
}

Log "=== step 4: UI sync chip text (dual-signal) ==="
& $Adb -s $Serial shell uiautomator dump /sdcard/ops.xml 2>&1 | Out-Null
& $Adb -s $Serial pull /sdcard/ops.xml (Join-Path $repo '.tmp\ops.xml') 2>&1 | Out-Null
$dumpPath = Join-Path $repo '.tmp\ops.xml'
if (Test-Path $dumpPath) {
    try {
        $x = [xml](Get-Content $dumpPath -Raw -Encoding UTF8)
        $texts = @($x.SelectNodes('//node[@text!=""]') | ForEach-Object { $_.text })
        Log ("  visible texts = {0}" -f $texts.Count)
        $chip = $texts | Where-Object { $_ -match '回放|上推|同步|成功|失败' }
        if ($chip) { $chip | ForEach-Object { Log ("  CHIP> " + $_) } } else { Log "  (no sync chip text visible)" }
    } catch { Log ("  dump parse failed: " + $_.Exception.Message) }
} else { Log "  dump missing" }

Log "=== step 5: verdict ==="
$replay = @($all | Select-String -Pattern '回放|OpsReplayed')
if ($replay.Count -eq 0) {
    Log "  VERDICT: NO OpsReplayed event -> pending_sync_ops() returned nothing -> enqueue likely not committed -> R-008 (defect)"
} else {
    $txt = ($replay | ForEach-Object { $_.Line }) -join ' '
    if ($txt -match '失败\s*([1-9])') {
        Log "  VERDICT: replay reported FAILURE -> folder/uidvalidity guard rejected it (engine.rs:975/:987) -> R-008 (defect)"
    } elseif ($txt -match '成功\s*([1-9])') {
        Log "  VERDICT: replay reported SUCCESS -> mock mishandled UID STORE (mock-side issue, not app)"
    } else {
        Log "  VERDICT: event present but counts unclear -> inspect raw log below"
    }
}

$script:lines | Set-Content -Path $logPath -Encoding UTF8
Write-Host ""
Write-Host ("evidence -> " + $logPath)
Write-Host ("raw logcat -> " + ($logPath -replace '\.log$', '-raw.txt'))
($all -join "`r`n") | Set-Content -Path ($logPath -replace '\.log$', '-raw.txt') -Encoding UTF8
