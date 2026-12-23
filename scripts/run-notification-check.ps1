# run-notification-check.ps1 -- 通知项取证（等待式）
#
# 窗口：10:28-10:45（17min）
# 判据（项目协调 09:30 写死）：
#   ① adb reverse 保活（20s 自检 + 掉线重建 + **重置计时 T0**）
#   ② 点星标触发 → 等 WorkManager（<=16min，mock `CMD> A0001` 计数 +1 即触发）
#   ③ `dumpsys notification --noredact | grep -i jmail` 出现**通知条目**（标题/正文/时间任一）
#      → 落盘原文 + 截图通知栏
#   ④ **区分两件事**：App 进程存活 != 通知出现；未出现即写"未取证"
#
# 关键前置（代码级）：
#   NotifyHelper.newMail() 内部第一行是 `if (!allowed(context, accountId)) return`
#   allowed() 检查通知总开关 + 账号静音；而 notificationsGranted 来自 POST_NOTIFICATIONS。
#   所以**必须先点掉权限弹窗的「允许」**，否则通知永远发不出来，与本窗判据无关。

param(
    [string]$Serial = '<LAN_HOST_A>:5555',
    [string]$Adb = '<BUILD_ROOT>\android-sdk\platform-tools\adb.exe',
    [string]$MockLog = '.tmp\mock-notif.log',
    [string]$Pkg = 'cn.jmail.app.debug',
    [string]$WindowEnd = ''    # 窗口结束时间 HH:mm:ss；为空则用 16 分钟固定预算
)

$ErrorActionPreference = 'Continue'
try { [Console]::OutputEncoding = [System.Text.Encoding]::UTF8 } catch { }

$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if (-not [System.IO.Path]::IsPathRooted($MockLog)) { $MockLog = Join-Path $repo $MockLog }
$outDir = Join-Path $repo 'docs\evidence\pending-merge'
if (-not (Test-Path $outDir)) { New-Item -ItemType Directory -Force -Path $outDir | Out-Null }
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$logPath = Join-Path $outDir ("v081-notification-$stamp.log")

$script:lines = @()
function Log([string]$m) {
    $t = ('[{0}] {1}' -f (Get-Date -Format 'HH:mm:ss'), $m)
    Write-Host $t
    $script:lines += $t
}
function SaveLog { $script:lines | Set-Content -Path $logPath -Encoding UTF8 }

function SyncRounds {
    if (-not (Test-Path $MockLog)) { return 0 }
    return @(Get-Content $MockLog -ErrorAction SilentlyContinue | Select-String 'CMD> A0001').Count
}

function NotifDump {
    return ((& $Adb -s $Serial shell "dumpsys notification --noredact 2>/dev/null | grep -i -A3 'jmail'" 2>&1) -join "`n")
}

function AnyJmailNotif {
    $d = NotifDump
    return (-not [string]::IsNullOrWhiteSpace($d)) -and ($d -match 'jmail')
}

Log "=== notification check window ==="

# ---- 0. 通知权限必须已授予 ----
Log "=== step 0: verify POST_NOTIFICATIONS granted ==="
$perm = (& $Adb -s $Serial shell "dumpsys package $Pkg | grep -A2 POST_NOTIFICATIONS" 2>&1) -join ' '
Log ("  dumpsys: " + $perm.Trim())
# 项目协调 建议的第二重确认：appops（更直接反映"允许"是否真的生效）
$appops = (& $Adb -s $Serial shell "appops get $Pkg POST_NOTIFICATION" 2>&1) -join ' '
Log ("  appops : " + $appops.Trim())
$granted = ($perm -match 'granted=true') -or ($appops -match 'allow')
Log ("  granted = $granted")
if (-not $granted) {
    Log "  !!! POST_NOTIFICATIONS not granted - notifications CANNOT be delivered."
    Log "  !!! Fix: launch app, dismiss the permission dialog with Allow, then re-run."
    Log "  (proceeding anyway to record the state, but the verdict will be inconclusive)"
}

# ---- 1. baseline ----
$base = SyncRounds
Log ("=== step 1: baseline A0001 = {0} ===" -f $base)
$notifBefore = NotifDump
Log ("  jmail notifications before: " + $(if ([string]::IsNullOrWhiteSpace($notifBefore)) { "none" } else { "present" }))

# ---- 2. 切后台，保活等待 ----
Log "=== step 2: go background and wait for WorkManager (<=16min) ==="
& $Adb -s $Serial shell input keyevent 3 2>&1 | Out-Null
Start-Sleep -Seconds 1
$fg = ((& $Adb -s $Serial shell "dumpsys window | grep -E 'mCurrentFocus=|mFocusedApp='" 2>&1) -join ' ')
Log ("  foreground: " + $fg.Trim())

if ($WindowEnd -ne '') {
    $deadline = [datetime]::ParseExact($WindowEnd, 'HH:mm:ss', $null)
    if ($deadline -lt (Get-Date)) { $deadline = $deadline.AddDays(1) }
} else {
    $deadline = (Get-Date).AddMinutes(16)
}
Log ("  deadline: " + $deadline.ToString('HH:mm:ss') + "  now: " + (Get-Date).ToString('HH:mm:ss'))
$t0 = Get-Date
$reconnects = 0
$fired = $false
$lastNotifCheck = Get-Date

while ((Get-Date) -lt $deadline) {
    # 20s 保活：reverse 掉了立即重建并重置计时
    $rl = @(& $Adb -s $Serial reverse --list 2>&1 | Where-Object { $_ -match '1143' })
    if ($rl.Count -eq 0) {
        & $Adb -s $Serial reverse tcp:1143 tcp:1143 2>&1 | Out-Null
        $reconnects++
        $t0 = Get-Date
        Log ("  ★ reverse dropped -> rebuilt #{0}, timer reset T0={1}" -f $reconnects, $t0.ToString('HH:mm:ss'))
    }

    $n = SyncRounds
    $elapsed = [int]((Get-Date) - $t0).TotalMinutes
    if ($n -gt $base) {
        Log ("  ★ SYNC TRIGGERED: A0001 {0} -> {1} at {2} (waited {3}min)" -f $base, $n, (Get-Date -Format 'HH:mm:ss'), $elapsed)
        $fired = $true
        break
    }

    # 每 2 分钟查一次通知
    if (((Get-Date) - $lastNotifCheck).TotalMinutes -ge 2) {
        $has = AnyJmailNotif
        Log ("  heartbeat: A0001={0} elapsed={1}min rev=OK notif={2}" -f $n, $elapsed, $has)
        $lastNotifCheck = Get-Date
    }

    Start-Sleep -Seconds 20
}

# ---- 3. 触发后抓通知（多抓几次，通知可能延迟） ----
Log "=== step 3: capture notifications ==="
$captured = $false
$rawNotif = ''
for ($i = 0; $i -lt 6; $i++) {
    Start-Sleep -Seconds 5
    $d = NotifDump
    if (-not [string]::IsNullOrWhiteSpace($d) -and $d -match 'jmail') {
        $captured = $true
        $rawNotif = $d
        Log ("  attempt {0}: jmail notification FOUND" -f ($i + 1))
        break
    }
    Log ("  attempt {0}: not found yet" -f ($i + 1))
}

if ($captured) {
    Log "  --- notification dump ---"
    $rawNotif -split "`n" | Select-Object -First 30 | ForEach-Object { Log ("    " + $_.Trim()) }
    $rawNotif | Set-Content (Join-Path $outDir 'notification-dump.txt') -Encoding UTF8
    # 通知栏截图
    & $Adb -s $Serial shell cmd statusbar expand-notifications 2>&1 | Out-Null
    Start-Sleep -Seconds 2
    & $Adb -s $Serial shell screencap -p /sdcard/notif.png 2>&1 | Out-Null
    & $Adb -s $Serial pull /sdcard/notif.png (Join-Path $outDir 'notification-shade.png') 2>&1 | Out-Null
    & $Adb -s $Serial shell cmd statusbar collapse 2>&1 | Out-Null
    Log "  saved: notification-dump.txt + notification-shade.png"
} else {
    Log "  no jmail notification captured in 6 attempts (30s)"
}

# ---- 4. 结论 ----
$notifAfter = NotifDump
$hasAfter = (-not [string]::IsNullOrWhiteSpace($notifAfter)) -and ($notifAfter -match 'jmail')
$finalRounds = SyncRounds

Log ""
Log "=== VERDICT ==="
Log ("  A0001 baseline -> final : {0} -> {1}" -f $base, $finalRounds)
Log ("  WorkManager fired       : {0}" -f $fired)
Log ("  jmail notification      : {0}" -f $hasAfter)
Log ("  reverse reconnects      : {0}" -f $reconnects)

if ($fired -and $hasAfter) {
    Log "  >>> PASS: background sync triggered AND new-mail notification delivered"
} elseif ($fired -and -not $hasAfter) {
    Log "  >>> 'SYNC BUT NO NOTIFICATION' - valuable finding: sync ran, notification did not appear."
    Log "      Check: POST_NOTIFICATIONS granted? NotifyHelper.allowed() muted? account muted?"
} elseif (-not $fired) {
    Log "  >>> 'WORKMANAGER NOT OBSERVED' - window too short or period not elapsed. NOT a defect claim."
}

SaveLog
Write-Host ""
Write-Host ("evidence -> " + $logPath)
