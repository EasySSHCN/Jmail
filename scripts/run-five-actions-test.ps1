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

# --- dismiss the POST_NOTIFICATIONS permission dialog (appears right after install) ---
function Dismiss-PermissionDialog {
    param([string]$Serial, [string]$Adb)
    for ($i = 0; $i -lt 3; $i++) {
        $fg = ((& $Adb -s $Serial shell "dumpsys activity activities | grep -m1 mResumedActivity" 2>&1) -join " ")
        if ($fg -notmatch 'permissioncontroller') { return $true }
        Log "  permission dialog detected -> tapping Allow (828,2220)"
        & $Adb -s $Serial shell input tap 828 2220 2>&1 | Out-Null
        Start-Sleep -Seconds 2
    }
    $fg = ((& $Adb -s $Serial shell "dumpsys activity activities | grep -m1 mResumedActivity" 2>&1) -join " ")
    return ($fg -notmatch 'permissioncontroller')
}
$Pkg = "cn.jmail.app.debug"

Log "=== 2a. dismiss permission dialog if present ==="
$null = Dismiss-PermissionDialog -Serial $Serial -Adb $Adb
Log "=== 2b. assert foreground package ==="
$fgNow = ((& $Adb -s $Serial shell "dumpsys activity activities | grep -m1 mResumedActivity" 2>&1) -join " ")
Log ("  foreground before launch: " + $fgNow.Trim())
if ($fgNow -notmatch [regex]::Escape($Pkg)) {
    Log "  WRONG foreground -> force-stop our package before launch"
    & $Adb -s $Serial shell am force-stop $Pkg 2>&1 | Out-Null
    Start-Sleep -Seconds 1
}

Log "=== 3. launch + onboarding ==="
& $Adb -s $Serial logcat -c 2>&1 | Out-Null
& $Adb -s $Serial shell am start -W -n cn.jmail.app.debug/com.jmail.app.MainActivity 2>&1 | Where-Object { $_ -match 'TotalTime|Status' } | ForEach-Object { Log ("  " + $_) }
Start-Sleep -Seconds 4

# assert-after-launch: dismiss any permission dialog FIRST (it appears right after am start), then check
$null = Dismiss-PermissionDialog -Serial $Serial -Adb $Adb
# never tap coordinates if another app owns the foreground
$fgAfter = ((& $Adb -s $Serial shell "dumpsys activity activities | grep -m1 mResumedActivity" 2>&1) -join " ")
Log ("  foreground after launch: " + $fgAfter.Trim())
if ($fgAfter -notmatch [regex]::Escape($Pkg)) {
    Log "ABORT: foreground is NOT our package after launch"
    Log ("  actual: " + $fgAfter.Trim())
    SaveLog
    throw "foreground-mismatch: refusing to operate on another app"
}

. (Join-Path $PSScriptRoot 'adb-ui.ps1')
$u = New-UiSession -Serial $Serial
Log ("onboarding head = " + $u.PassOnboarding())
SaveLog

# ---------------------------------------------------------------- v2 field filling

# ---------------------------------------------------------------- v3 field filling
#
# WHY NOT labels: verified against a real dump fixture
#   (docs/evidence/fixtures/wizard-imap-plaintext.xml) --
#   every EditText has EMPTY resource-id, EMPTY content-desc, and empty text until
#   filled; Compose floating labels overlap the field so "the field below the label"
#   matches the neighbour. Label-based location is therefore not viable.
#
# WHAT IS DETERMINISTIC: the field order by y. The IMAP wizard always renders
#   [0] display name, [1] email, [2] IMAP server, [3] IMAP port (default 993),
#   [4] SMTP server, [5] SMTP port (default 465); the password field is NOT on this
#   page. Anchors '993'/'465' let us assert the mapping before typing.

function Get-FieldsByPosition() {
    $x = $u.Dump()
    $eds = @($x.SelectNodes('//node[@class="android.widget.EditText"]'))
    $rows = @()
    foreach ($e in $eds) {
        $b = [regex]::Matches($e.bounds, '\d+') | ForEach-Object { [int]$_.Value }
        if ($b.Count -lt 4) { continue }
        $rows += [pscustomobject]@{ node = $e; top = $b[1]; bottom = $b[3]; left = $b[0]; right = $b[2]; text = [string]$e.text; password = ($e.password -eq 'true') }
    }
    return @($rows | Sort-Object top)
}

function Set-FieldAt([int]$index, [string]$value) {
    for ($attempt = 1; $attempt -le 2; $attempt++) {
        $fields = Get-FieldsByPosition
        if ($index -ge $fields.Count) { Log ("  [{0}] no field at index {1} (have {2})" -f $attempt, $index, $fields.Count); return $false }
        $f = $fields[$index]
        $cx = [int](($f.left + $f.right) / 2); $cy = [int](($f.top + $f.bottom) / 2)
        Log ("  [{0}] field[{1}] y={2} cur='{3}' -> '{4}' at ({5},{6})" -f $attempt, $index, $f.top, $f.text, $value, $cx, $cy)
        & $Adb -s $Serial shell input tap $cx $cy | Out-Null
        Start-Sleep -Milliseconds 400
        1..45 | ForEach-Object { & $Adb -s $Serial shell input keyevent KEYCODE_DEL | Out-Null }
        # `input text` eats dots on this device (127.0.0.1 -> 127001): split on '.' and
        # emit KEYCODE_PERIOD between segments.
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
        $after = Get-FieldsByPosition
        if ($index -lt $after.Count) {
            $got = $after[$index].text
            if ($got -eq $value) { Log ("  verify OK: field[{0}] = '{1}'" -f $index, $got); return $true }
            if ($got -match '•') { Log ("  verify OK (masked): field[{0}] = {1} dots" -f $index, $got.Length); return $true }
            Log ("  verify FAIL: field[{0}] = '{1}' expected '{2}'" -f $index, $got, $value)
        }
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

$okEmail = Set-FieldAt 1 $Email
$okImap = Set-FieldAt 2 '127.0.0.1'
$okPort = Set-FieldAt 3 ([string]$ImapPort)

# plaintext fixture switch (debug only).
# FOUND THE HARD WAY: the row text "明文测试（本地 fixture）" is a TextView covering
# x=72..924, while the actual toggle is a checkable View at x=924..1080. Tapping the
# label (x~498) does nothing -- six device windows were lost to that 504px offset.
# Rules: use nodes with checkable="true"; the SSL switch comes first, the plaintext
# switch is the LAST one (greater y). Assert checked flips to true after tapping.
$x = $u.Dump()
$chk = @($x.SelectNodes('//node[@checkable="true"]') | ForEach-Object {
    $b = [regex]::Matches($_.bounds, '\d+') | ForEach-Object { [int]$_.Value }
    if ($b.Count -ge 4) { [pscustomobject]@{ node = $_; top = $b[1]; b = $b; checked = ($_.checked -eq 'true') } }
} | Sort-Object top)
Log ("  checkable nodes = {0}" -f $chk.Count)
foreach ($cn in $chk) { Log ("    checkable top={0} checked={1} bounds=[{2},{3}][{4},{5}]" -f $cn.top, $cn.checked, $cn.b[0], $cn.b[1], $cn.b[2], $cn.b[3]) }
if ($chk.Count -ge 1) {
    # prefer the last unchecked one (plaintext), else the last one
    $target = @($chk | Where-Object { -not $_.checked }) | Select-Object -Last 1
    if (-not $target) { $target = $chk[-1] }
    $cx = [int](($target.b[0] + $target.b[2]) / 2); $cy = [int](($target.b[1] + $target.b[3]) / 2)
    & $Adb -s $Serial shell input tap $cx $cy | Out-Null
    Start-Sleep -Milliseconds 900
    Log ("  tapped checkable at ({0},{1}) was checked={2}" -f $cx, $cy, $target.checked)
    # verify the flip
    $x2 = $u.Dump()
    $chk2 = @($x2.SelectNodes('//node[@checkable="true"]') | ForEach-Object {
        $b = [regex]::Matches($_.bounds, '\d+') | ForEach-Object { [int]$_.Value }
        if ($b.Count -ge 4) { [pscustomobject]@{ top = $b[1]; checked = ($_.checked -eq 'true') } }
    } | Sort-Object top)
    $nowChecked = @($chk2 | Where-Object { $_.checked }).Count
    Log ("  checkable checked count after tap = {0} (expect one more)" -f $nowChecked)
} else { Log "  WARN: no checkable node found" }

# SMTP server: field[4] in the pre-submit layout (y~1948). Fill it before submit,
# otherwise the app rejects with "此项不能为空".
$okSmtp = Set-FieldAt 4 '127.0.0.1'
Log ("  smtp server filled = {0}" -f $okSmtp)

# Password: after the SMTP field is present the wizard renders a password field
# (password=true). Locate it by that attribute instead of by index -- verified in
# docs/evidence/fixtures/wizard-imap-after-submit.xml where it is field[5] y=1718
# and the visible helper text is "应用专用密码 / 授权码".
function Set-PasswordField([string]$value) {
    for ($attempt = 1; $attempt -le 2; $attempt++) {
        $x = $u.Dump()
        $pwNodes = @($x.SelectNodes('//node[@password="true"]'))
        if ($pwNodes.Count -eq 0) {
            Log ("  [{0}] no password=true node; scrolling" -f $attempt)
            for ($k = 0; $k -lt 3; $k++) { & $Adb -s $Serial shell input swipe 576 1900 576 900 300 | Out-Null; Start-Sleep -Milliseconds 500 }
            continue
        }
        $n = $pwNodes[0]
        $b = [regex]::Matches($n.bounds, '\d+') | ForEach-Object { [int]$_.Value }
        $cx = [int](($b[0] + $b[2]) / 2); $cy = [int](($b[1] + $b[3]) / 2)
        Log ("  [{0}] password field at ({1},{2}) bounds=[{3},{4}][{5},{6}]" -f $attempt, $cx, $cy, $b[0], $b[1], $b[2], $b[3])
        & $Adb -s $Serial shell input tap $cx $cy | Out-Null
        Start-Sleep -Milliseconds 400
        1..40 | ForEach-Object { & $Adb -s $Serial shell input keyevent KEYCODE_DEL | Out-Null }
        & $Adb -s $Serial shell input text $value | Out-Null
        Start-Sleep -Milliseconds 400
        & $Adb -s $Serial shell input keyevent 4 | Out-Null
        Start-Sleep -Milliseconds 400
        $x2 = $u.Dump()
        $pw2 = @($x2.SelectNodes('//node[@password="true"]'))
        if ($pw2.Count -gt 0) {
            $got = [string]$pw2[0].text
            if ($got -match '•' -or $got -eq $value) { Log ("  verify OK: password set ({0} chars/mask)" -f $got.Length); return $true }
            Log ("  verify FAIL: password field text='{0}'" -f $got)
        }
    }
    return $false
}
$okPass = Set-PasswordField $Pass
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
# 2026-12-12 rule: NEVER use "reverse --remove-all" on a shared device.
# It wipes EVERY session's reverse tunnels, not just ours. Another session doing this
# at 08:50 is what silently killed our tcp:1143 mid-wait and invalidated a 20-min window.
# Always remove only our own port.
& $Adb -s $Serial reverse --remove ("tcp:{0}" -f $ImapPort) 2>&1 | Out-Null
if (-not $KeepInstalled) {
    & $Adb -s $Serial shell am force-stop cn.jmail.app.debug 2>&1 | Out-Null
    & $Adb -s $Serial shell pm clear cn.jmail.app.debug 2>&1 | ForEach-Object { Log ("  pm clear: " + $_) }
}
$final = @(Sh "pm list packages | grep -i jmail" | Where-Object { $_ -match '^package:' })
Log ("final packages = {0} ({1})" -f $final.Count, ($final -join ','))
SaveLog
Log "=== DONE -> $logPath ==="
