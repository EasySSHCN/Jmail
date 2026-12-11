# run-five-actions-test.ps1 -- one-shot real-device test for read-view actions (v2)
#
# v2 changes (the whole point of v2):
#   v1 filled wizard fields by EditText INDEX. Three attempts died because the layout
#   changes when the debug "plain fixture" switch is toggled (7 -> 6 EditTexts) and when
#   the page scrolls, so index and hardcoded y are both unreliable.
#
#   v2 locates each field by its LABEL TEXT:
#     1. dump, find the TextView whose text is e.g. "邮箱地址"
#     2. take its bounds, then pick the EditText whose top is 0..260px below the label's
#        bottom and whose x-range overlaps the label's
#     3. fill it, then DUMP AGAIN and verify the field's text equals what we typed
#     4. if verification fails, retry once (re-dump, re-locate)
#
# Preconditions (all verified before requesting a window):
#   - android/app/build/outputs/apk/cn/debug/app-cn-arm64-v8a-debug.apk exists
#   - scripts/mock_imap.py running on 127.0.0.1:<ImapPort>
#   - scripts/adb-ui.ps1 present
#
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File scripts\run-five-actions-test.ps1

param(
    [string]$Serial = '192.168.200.161:5555',
    [string]$Adb = 'B:\dev\android-sdk\platform-tools\adb.exe',
    [int]$ImapPort = 1143,
    [string]$Email = 'test@test.com',
    [string]$Pass = 'test123',
    [switch]$KeepInstalled
)

$ErrorActionPreference = 'Continue'
try { [Console]::OutputEncoding = [System.Text.Encoding]::UTF8 } catch { }

$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$evid = Join-Path $repo 'docs\evidence\pending-merge'
if (-not (Test-Path $evid)) { New-Item -ItemType Directory -Force -Path $evid | Out-Null }
$logPath = Join-Path $evid ('v081-five-actions-' + (Get-Date -Format 'yyyyMMdd-HHmmss') + '.log')
$script:lines = @()

function Log([string]$m) {
    $line = ('[{0}] {1}' -f (Get-Date -Format 'HH:mm:ss'), $m)
    Write-Host $line
    $script:lines += $line
}
function SaveLog() { $script:lines | Set-Content -Path $logPath -Encoding UTF8 }
function Sh([string]$cmd) { return (& $Adb -s $Serial shell $cmd 2>&1) }

Log "=== 0. preflight ==="
$apk = Join-Path $repo 'android\app\build\outputs\apk\cn\debug\app-cn-arm64-v8a-debug.apk'
if (-not (Test-Path $apk)) { Log "FATAL: debug apk missing"; SaveLog; exit 1 }
Log ("debug apk = {0:N0}B" -f (Get-Item $apk).Length)
$mockUp = (Test-NetConnection -ComputerName 127.0.0.1 -Port $ImapPort -InformationLevel Quiet -WarningAction SilentlyContinue)
Log ("mock imap 127.0.0.1:{0} reachable = {1}" -f $ImapPort, $mockUp)
if (-not $mockUp) { Log "FATAL: mock imap not listening"; SaveLog; exit 1 }

Log "=== 1. single-package rule: uninstall all jmail, install debug ==="
foreach ($p in @(Sh "pm list packages | grep -i jmail" | Where-Object { $_ -match '^package:' })) {
    $name = ($p -replace '^package:', '').Trim()
    Log ("uninstall {0}" -f $name)
    & $Adb -s $Serial uninstall $name 2>&1 | ForEach-Object { Log ("  " + $_) }
}
& $Adb -s $Serial install -r $apk 2>&1 | ForEach-Object { Log ("  " + $_) }
Log ("packages now = " + (@(Sh "pm list packages | grep -i jmail" | Where-Object { $_ -match '^package:' }) -join ','))

Log "=== 2. adb reverse ==="
& $Adb -s $Serial reverse ("tcp:{0}" -f $ImapPort) ("tcp:{0}" -f $ImapPort) 2>&1 | Out-Null
(& $Adb -s $Serial reverse --list 2>&1) | ForEach-Object { Log ("  " + $_) }

Log "=== 3. launch + onboarding ==="
& $Adb -s $Serial logcat -c 2>&1 | Out-Null
& $Adb -s $Serial shell am start -W -n cn.jmail.app.debug/com.jmail.app.MainActivity 2>&1 | Where-Object { $_ -match 'TotalTime|Status' } | ForEach-Object { Log ("  " + $_) }
Start-Sleep -Seconds 4

. (Join-Path $PSScriptRoot 'adb-ui.ps1')
$u = New-UiSession -Serial $Serial
Log ("onboarding head = " + $u.PassOnboarding())
SaveLog

# ---------------------------------------------------------------- v2 field filling

function Get-LabelBounds($x, [string]$label) {
    $n = $x.SelectNodes("//node[@text=`"$label`"]") | Select-Object -First 1
    if (-not $n) { return $null }
    $b = [regex]::Matches($n.bounds, '\d+') | ForEach-Object { [int]$_.Value }
    if ($b.Count -lt 4) { return $null }
    return @{ node = $n; b = $b }
}

function Find-FieldBelow($x, $labelB, [int]$maxGap = 260) {
    $eds = @($x.SelectNodes('//node[@class="android.widget.EditText"]'))
    $best = $null
    $bestGap = [int]::MaxValue
    foreach ($e in $eds) {
        $eb = [regex]::Matches($e.bounds, '\d+') | ForEach-Object { [int]$_.Value }
        if ($eb.Count -lt 4) { continue }
        # EditText top must sit at/after label bottom, within maxGap
        $gap = $eb[1] - $labelB[3]
        if ($gap -lt -80) { continue }          # allow label sitting almost on top of the field
        if ($gap -gt $maxGap) { continue }
        # x ranges must overlap
        $overlap = ([Math]::Min($eb[2], $labelB[2]) - [Math]::Max($eb[0], $labelB[0]))
        if ($overlap -le 0) { continue }
        if ($gap -lt $bestGap) { $bestGap = $gap; $best = @{ node = $e; b = $eb } }
    }
    return $best
}

function Resolve-LabelText($x, [string]$label) {
    # exact match first, then "contains" fallback (wizard labels vary: 密码 vs 密码（应用专用密码）)
    $n = $x.SelectNodes("//node[@text=`"$label`"]") | Select-Object -First 1
    if ($n) { return $label }
    $cand = @($x.SelectNodes('//node[@class="android.widget.TextView" and @text!=""]') | Where-Object { $_.text -like "*$label*" })
    if ($cand.Count -gt 0) { return $cand[0].text }
    return $null
}

function Set-FieldByLabel([string]$label, [string]$value) {
    for ($attempt = 1; $attempt -le 2; $attempt++) {
        $x = $u.Dump()
        $lb = Get-LabelBounds $x $label
        if (-not $lb) { Log ("  [{0}] label '{1}' not found" -f $attempt, $label); return $false }
        $f = Find-FieldBelow $x $lb.b
        if (-not $f) { Log ("  [{0}] no EditText under label '{1}'" -f $attempt, $label); return $false }
        $cx = [int](($f.b[0] + $f.b[2]) / 2)
        $cy = [int](($f.b[1] + $f.b[3]) / 2)
        Log ("  [{0}] '{1}' -> field at ({2},{3}) bounds=[{4},{5}][{6},{7}]" -f $attempt, $label, $cx, $cy, $f.b[0], $f.b[1], $f.b[2], $f.b[3])
        & $Adb -s $Serial shell input tap $cx $cy | Out-Null
        Start-Sleep -Milliseconds 400
        1..45 | ForEach-Object { & $Adb -s $Serial shell input keyevent KEYCODE_DEL | Out-Null }
# `input text` eats dots on this device (127.0.0.1 -> 127001). Split on '.'
        # and emit KEYCODE_PERIOD (56) between segments instead.
        if ($value -match '\.') {
            $segs = $value -split '\.'
            for ($si = 0; $si -lt $segs.Count; $si++) {
                if ($segs[$si] -ne '') { & $Adb -s $Serial shell input text $segs[$si] | Out-Null }
                if ($si -lt ($segs.Count - 1)) { & $Adb -s $Serial shell input keyevent 56 | Out-Null }
            }
        } else {
            & $Adb -s $Serial shell input text $value | Out-Null
        }
        Start-Sleep -Milliseconds 400
        & $Adb -s $Serial shell input keyevent 4 | Out-Null
        Start-Sleep -Milliseconds 400
        # verify by re-reading the same labelled field
        $x2 = $u.Dump()
        $real2 = Resolve-LabelText $x2 $label`r`n        if (-not $real2) { $real2 = $real }`r`n        $lb2 = Get-LabelBounds $x2 $real2
        if (-not $lb2) { Log "  verify: label gone"; continue }
        $f2 = Find-FieldBelow $x2 $lb2.b
        if (-not $f2) { Log "  verify: field gone"; continue }
        $got = [string]$f2.node.text
        if ($got -eq $value) { Log ("  verify OK: '{0}' = '{1}'" -f $label, $got); return $true }
        if ($got -match '•') { Log ("  verify OK (masked): '{0}' has {1} dots" -f $label, $got.Length); return $true }
        Log ("  verify FAIL: '{0}' = '{1}' expected '{2}' (retry)" -f $label, $got, $value)
    }
    return $false
}

Log "=== 4. add account (label-driven filling) ==="
$s = $u.Screen()
if ($s -contains '添加账户') { $u.TapText('添加账户', 1200) | Out-Null; Start-Sleep -Seconds 2; $s = $u.Screen() }
if ($s -contains '添加账户') { $u.TapText('添加账户', 1200) | Out-Null; Start-Sleep -Seconds 2 }
$s = $u.Screen()
Log ("wizard: " + (($s | Select-Object -First 5) -join ' / '))
if ($s -contains 'IMAP') { $u.TapText('IMAP', 900) | Out-Null; Start-Sleep -Seconds 1 }

# list all labels + edittexts for the record (helps if it fails again)
$x0 = $u.Dump()
Log "--- current labels ---"
@($x0.SelectNodes('//node[@class="android.widget.TextView" and @text!=""]')) | ForEach-Object {
    $b = [regex]::Matches($_.bounds, '\d+') | ForEach-Object { [int]$_.Value }
    Log ("  label '{0}' y={1}" -f $_.text, $b[1])
}
Log "--- current edittexts ---"
@($x0.SelectNodes('//node[@class="android.widget.EditText"]')) | ForEach-Object -Begin { $i = 0 } -Process {
    $b = [regex]::Matches($_.bounds, '\d+') | ForEach-Object { [int]$_.Value }
    Log ("  edit[{0}] y={1} text='{2}'" -f $i, $b[1], $_.text); $i++
}

$okEmail = Set-FieldByLabel '邮箱地址' $Email
$okImap = Set-FieldByLabel 'IMAP 服务器' '127.0.0.1'
$okPort = Set-FieldByLabel 'IMAP 服务器 · Port' ([string]$ImapPort)

# plaintext fixture switch (debug only): find by text, else first Switch
$x = $u.Dump()
$sw = $x.SelectNodes('//node[@text="明文测试（本地 fixture）"]')
if (-not $sw -or $sw.Count -eq 0) { $sw = @($x.SelectNodes('//node[@class="android.widget.Switch"]')) }
if ($sw -and @($sw).Count -gt 0) {
    $n = @($sw)[0]
    $b = [regex]::Matches($n.bounds, '\d+') | ForEach-Object { [int]$_.Value }
    if ($b.Count -ge 4) {
        & $Adb -s $Serial shell input tap ([int](($b[0] + $b[2]) / 2)) ([int](($b[1] + $b[3]) / 2)) | Out-Null
        Start-Sleep -Milliseconds 800
        Log ("  plaintext switch tapped (class={0})" -f $n.class)
    }
} else { Log "  WARN: plaintext switch not found" }

$okPass = Set-FieldByLabel '密码' $Pass
Log ("fields: email={0} imap={1} port={2} pass={3}" -f $okEmail, $okImap, $okPort, $okPass)
SaveLog

Log "=== 5. submit + sync ==="
$x = $u.Dump()
$b = $x.SelectNodes('//node[@text="添加并同步"]') | Select-Object -First 1
if (-not $b) {
    Log "  submit not visible -> scrolling to bottom"
    for ($k = 0; $k -lt 3; $k++) { & $Adb -s $Serial shell input swipe 576 1900 576 900 300 | Out-Null; Start-Sleep -Milliseconds 500 }
    $x = $u.Dump()
    $b = $x.SelectNodes('//node[@text="添加并同步"]') | Select-Object -First 1
    if ($b) { Log "  submit found after scroll" } else { Log "  submit still not found after scroll" }
}
if ($b) {
    $bb = [regex]::Matches($b.bounds, '\d+') | ForEach-Object { [int]$_.Value }
    & $Adb -s $Serial shell input tap ([int](($bb[0] + $bb[2]) / 2)) ([int](($bb[1] + $bb[3]) / 2)) | Out-Null
    Log "  tapped 添加并同步"
} else { Log "  WARN: submit not found" }
Start-Sleep -Seconds 10

Log ("after submit: " + (($u.Screen() | Select-Object -First 10) -join ' / '))
$mockLog = Join-Path $repo '.tmp\mock-imap.log'
if (Test-Path $mockLog) {
    Log "--- mock imap log ---"
    (Get-Content $mockLog -Tail 25 -ErrorAction SilentlyContinue) | ForEach-Object { Log ("  " + $_) }
}
SaveLog

Log "=== 6. read-view actions ==="
$s = $u.Screen()
$hasMail = ($s -join ' ') -match 'Mock Mail'
Log ("mailbox has mock messages = {0}" -f $hasMail)
if ($hasMail) {
    $first = $s | Where-Object { $_ -match 'Mock Mail' } | Select-Object -First 1
    $u.TapText($first, 1500) | Out-Null
    Start-Sleep -Seconds 2
    $detail = $u.Screen()
    Log ("detail: " + (($detail | Select-Object -First 8) -join ' / '))
    foreach ($label in @('星标', '标星', '收藏')) {
        if ($detail -contains $label) { $u.TapText($label, 1200) | Out-Null; Log ("  tapped {0}" -f $label); break }
    }
    Start-Sleep -Seconds 1
    if (Test-Path $mockLog) {
        Log "--- STORE evidence ---"
        (Get-Content $mockLog -Tail 30 | Where-Object { $_ -match 'STORE|flags' }) | ForEach-Object { Log ("  " + $_) }
    }
} else { Log "  no mock messages -> actions not verifiable" }
SaveLog

Log "=== 7. crash ==="
$crash = @(Sh "logcat -b crash -d -t 30" | Where-Object { $_ -match 'jmail' })
Log ("crash lines = {0}" -f $crash.Count)

Log "=== 8. cleanup ==="
& $Adb -s $Serial reverse --remove-all 2>&1 | Out-Null
if (-not $KeepInstalled) {
    & $Adb -s $Serial shell am force-stop cn.jmail.app.debug 2>&1 | Out-Null
    & $Adb -s $Serial shell pm clear cn.jmail.app.debug 2>&1 | ForEach-Object { Log ("  pm clear: " + $_) }
}
$final = @(Sh "pm list packages | grep -i jmail" | Where-Object { $_ -match '^package:' })
Log ("final packages = {0} ({1})" -f $final.Count, ($final -join ','))
SaveLog
Log "=== DONE -> $logPath ==="
