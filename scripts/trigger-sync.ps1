# trigger-sync.ps1 -- reliably trigger a sync on the Jmail list screen, then judge by mock round count
#
# WHY THIS EXISTS
#   2026-12-12 window 12: eight `adb shell input swipe` gestures over y=500->1900 and y=250->2000
#   did NOT trigger PullToRefreshBox -> no second full_sync -> mock `CMD> A0001` stayed at 1.
#   Code check confirms the wiring is correct:
#       MailboxScreen.kt:178  PullToRefreshBox(
#       MailboxScreen.kt:180      onRefresh = { repo.syncNow() },
#   so the failure is in HOW we synthesize the gesture, not in the app.
#
#   `input swipe` emits a synthetic DOWN -> (few MOVEs) -> UP. Compose's PullToRefresh uses
#   nestedScroll with a drag threshold, which is sensitive to intermediate samples. This script
#   tries several strategies in order and stops at the first one that actually moves the counter.
#
# JUDGE (no app internals involved)
#   mock prints `CMD> A0001 CAPABILITY` once per full_sync. So:
#       count before == N, after == N+1  -> sync triggered
#       count unchanged                  -> gesture did not trigger (try next strategy)
#
# USAGE
#   powershell -NoProfile -File scripts\trigger-sync.ps1 -Serial 192.168.200.161:5555 `
#              -MockLog .tmp\mock-w12.log
#
#   The script does NOT create an account; run it while the list already shows >0 messages
#   (otherwise there is nothing to pull on top of).

param(
    [string]$Serial = '192.168.200.161:5555',
    [string]$Adb = 'B:\dev\android-sdk\platform-tools\adb.exe',
    [string]$MockLog = '.tmp\mock-imap.log',
    [int]$WaitAfterMs = 6000
)

$ErrorActionPreference = 'Continue'
try { [Console]::OutputEncoding = [System.Text.Encoding]::UTF8 } catch { }

$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if (-not [System.IO.Path]::IsPathRooted($MockLog)) { $MockLog = Join-Path $repo $MockLog }

function A0001 {
    if (-not (Test-Path $MockLog)) { return -1 }
    return @(Get-Content $MockLog -ErrorAction SilentlyContinue | Select-String 'CMD> A0001').Count
}

function SyncRounds {
    if (-not (Test-Path $MockLog)) { return @() }
    return @(Get-Content $MockLog -ErrorAction SilentlyContinue | Select-String 'CMD> A0001')
}

function Log([string]$m) { Write-Host ("[{0}] {1}" -f (Get-Date -Format 'HH:mm:ss'), $m) }

# --- make sure we are on the list screen, scrolled to the very top ---
Log "=== ensure list screen at top ==="
1..5 | ForEach-Object {
    & $Adb -s $Serial shell input swipe 576 400 576 1800 200 | Out-Null
    Start-Sleep -Milliseconds 150
}
Start-Sleep -Milliseconds 500

$before = A0001
Log ("baseline A0001 = {0}" -f $before)

# --- strategy 0: KEYCODE_F5 (app binds Key.F5 -> repo.syncNow(), JmailApp.kt:358-359) ---
# This is the most reliable trigger: no gesture synthesis, no waiting for WorkManager.
Log "=== strategy 0: keyevent F5 (app has Key.F5 -> syncNow binding) ==="
& $Adb -s $Serial shell input keyevent 131 | Out-Null
Start-Sleep -Milliseconds $WaitAfterMs
$after0 = A0001
Log ("after strategy 0: A0001 = {0} (delta {1})" -f $after0, ($after0 - $before))
if ($after0 -gt $before) { Log "TRIGGERED by strategy 0 (F5 key)" }

# --- strategy 1: motionevent sequence (real intermediate samples) ---
Log "=== strategy 1: input motionevent (DOWN -> MOVE x5 -> UP) ==="
& $Adb -s $Serial shell input motionevent DOWN 576 400 | Out-Null
Start-Sleep -Milliseconds 80
foreach ($y in 520, 700, 900, 1100, 1300) {
    & $Adb -s $Serial shell input motionevent MOVE 576 $y | Out-Null
    Start-Sleep -Milliseconds 80
}
& $Adb -s $Serial shell input motionevent UP 576 1400 | Out-Null
Start-Sleep -Milliseconds $WaitAfterMs
$after1 = A0001
Log ("after strategy 1: A0001 = {0} (delta {1})" -f $after1, ($after1 - $before))
if ($after1 -gt $before) { Log "TRIGGERED by strategy 1 (motionevent)"; }

# --- strategy 2: long slow swipe from the very top ---
if ($after0 -le $before -and $after1 -le $before) {
    Log "=== strategy 2: input swipe y=300 -> 2100, 1200ms ==="
    & $Adb -s $Serial shell input swipe 576 300 576 2100 1200 | Out-Null
    Start-Sleep -Milliseconds $WaitAfterMs
    $after2 = A0001
    Log ("after strategy 2: A0001 = {0} (delta {1})" -f $after2, ($after2 - $before))
    if ($after2 -gt $before) { Log "TRIGGERED by strategy 2 (slow long swipe)"; }
} else { $after2 = $after1 }

# --- strategy 3: fling (fast) ---
if ($after0 -le $before -and $after2 -le $before) {
    Log "=== strategy 3: input swipe y=600 -> 2000, 100ms (fling) ==="
    & $Adb -s $Serial shell input swipe 576 600 576 2000 100 | Out-Null
    Start-Sleep -Milliseconds $WaitAfterMs
    $after3 = A0001
    Log ("after strategy 3: A0001 = {0} (delta {1})" -f $after3, ($after3 - $before))
    if ($after3 -gt $before) { Log "TRIGGERED by strategy 3 (fling)"; }
} else { $after3 = $after2 }

# --- strategy 4: tap the sync chip if it happens to be visible (Failed state only) ---
if ($after0 -le $before -and $after3 -le $before) {
    Log "=== strategy 4: look for a tappable sync chip ==="
    & $Adb -s $Serial shell uiautomator dump /sdcard/sync.xml 2>&1 | Out-Null
    & $Adb -s $Serial pull /sdcard/sync.xml (Join-Path $repo '.tmp\sync.xml') 2>&1 | Out-Null
    $dump = Join-Path $repo '.tmp\sync.xml'
    if (Test-Path $dump) {
        try {
            $x = [xml](Get-Content $dump -Raw -Encoding UTF8)
            $chip = @($x.SelectNodes('//node[contains(@text,"同步") or contains(@text,"重试")]'))
            if ($chip.Count -gt 0) {
                $n = $chip[0]
                $p = $n.ParentNode
                while ($p -and $p.Name -eq 'node' -and $p.clickable -ne 'true') { $p = $p.ParentNode }
                $b = if ($p -and $p.clickable -eq 'true') { $p.bounds } else { $n.bounds }
                $m = [regex]::Matches($b, '\d+') | ForEach-Object { [int]$_.Value }
                & $Adb -s $Serial shell input tap ([int](($m[0]+$m[2])/2)) ([int](($m[1]+$m[3])/2)) | Out-Null
                Log ("  tapped chip '" + $n.text + "' at bounds " + $b)
                Start-Sleep -Milliseconds $WaitAfterMs
            } else { Log "  no sync/retry chip visible (expected: chip only renders in Syncing/Failed)" }
        } catch { Log "  dump parse failed" }
    }
    $after4 = A0001
    Log ("after strategy 4: A0001 = {0} (delta {1})" -f $after4, ($after4 - $before))
} else { $after4 = $after3 }

# --- report ---
Log ""
Log "=== RESULT ==="
Log ("  baseline A0001        = {0}" -f $before)
Log ("  final    A0001        = {0}" -f $after4)
if ($after4 -gt $before) {
    Log "  VERDICT: sync TRIGGERED (round count increased)"
    Log "  next: check whether that round produced 'UID STORE'"
    $store = @(Get-Content $MockLog | Select-String 'UID STORE')
    Log ("  UID STORE hits = {0}" -f $store.Count)
    if ($store.Count -gt 0) { $store | Select-Object -Last 3 | ForEach-Object { Log ("    " + $_.Line.Trim()) } }
    else { Log "  -> no UID STORE: build the probe debug APK to see folder/uidvalidity" }
} else {
    Log "  VERDICT: no strategy triggered a sync."
    Log "  Meaning: PullToRefreshBox does not respond to synthetic input on this build."
    Log "  Alternatives: (a) trigger via WorkManager/periodic sync, (b) 重启 App 触发首同步,"
    Log "                (c) 用 monkey/UiAutomator2 的真实手势注入"
}
Log ""
Log "  A0001 timestamps:"
SyncRounds | ForEach-Object { Log ("    " + $_.Line.Trim()) }
