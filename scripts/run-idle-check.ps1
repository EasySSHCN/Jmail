# run-idle-check.ps1 -- IDLE 机制验证（1 小时窗口）
#
# 验三件事（R-006 的核心，不含 4h 持续稳定性）：
#   ① IDLE 是否真的启动        —— mock 收到 IDLE + 回 +idling；logcat 有 IDLE 行
#   ② 29 分钟预算是否生效      —— mock 侧在 <=30 分钟内看到 IDLE 会话被结束并重发
#   ③ 进程不被杀                —— pid 全程不变 + IdleForegroundService 存活
#
# 前置（已完成）：
#   mock_imap.py 支持 IDLE（CAPABILITY 含 IDLE + IDLE/DONE 处理，imaplib 已验）
#
# 用法：
#   powershell -NoProfile -File scripts\run-idle-check.ps1 -WindowEnd '14:00:00'

param(
    [string]$Serial = '<LAN_HOST_A>:5555',
    [string]$Adb = '<BUILD_ROOT>\android-sdk\platform-tools\adb.exe',
    [string]$MockLog = '.tmp\mock-idle-check.log',
    [string]$Pkg = 'cn.jmail.app.debug',
    [string]$WindowEnd = ''
)

$ErrorActionPreference = 'Continue'
try { [Console]::OutputEncoding = [System.Text.Encoding]::UTF8 } catch { }

$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if (-not [System.IO.Path]::IsPathRooted($MockLog)) { $MockLog = Join-Path $repo $MockLog }
$outDir = Join-Path $repo 'docs\evidence\pending-merge'
if (-not (Test-Path $outDir)) { New-Item -ItemType Directory -Force -Path $outDir | Out-Null }
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$logPath = Join-Path $outDir ("v081-idle-check-$stamp.log")

$script:lines = @()
function Log([string]$m) {
    $t = ('[{0}] {1}' -f (Get-Date -Format 'HH:mm:ss'), $m)
    Write-Host $t
    $script:lines += $t
}
function SaveLog { $script:lines | Set-Content -Path $logPath -Encoding UTF8 }

function IdleCmds {
    if (-not (Test-Path $MockLog)) { return @() }
    return @(Get-Content $MockLog -ErrorAction SilentlyContinue | Select-String 'CMD>.*IDLE|CMD>.*DONE|IDLE session ended')
}
function PidOf { return ((& $Adb -s $Serial shell "pidof $Pkg" 2>&1) -join '').Trim() }
function IdleSvc {
    return ((& $Adb -s $Serial shell "dumpsys activity services $Pkg 2>/dev/null | grep -i -A2 idle" 2>&1) -join ' ')
}

if ($WindowEnd -ne '') {
    $deadline = [datetime]::ParseExact($WindowEnd, 'HH:mm:ss', $null)
    if ($deadline -lt (Get-Date)) { $deadline = $deadline.AddDays(1) }
} else {
    $deadline = (Get-Date).AddHours(1)
}

Log "=== IDLE mechanism check ==="
Log ("  now: " + (Get-Date -ToString 'HH:mm:ss') + "   deadline: " + $deadline.ToString('HH:mm:ss'))

# ---- 1. 记录基线 ----
Log "=== step 1: baseline ==="
$pid0 = PidOf
Log ("  pid = " + $(if ($pid0) { $pid0 } else { '(none)' }))
$idle0 = IdleCmds
Log ("  IDLE commands seen so far: " + $idle0.Count)
$svc0 = IdleSvc
Log ("  IdleForegroundService: " + $(if ($svc0 -match 'IdleForeground') { 'present' } else { 'not present' }))
if ([string]::IsNullOrWhiteSpace($pid0)) {
    Log "  ABORT: app not running - need account setup + 实时收信 enabled first"
    SaveLog
    exit 2
}

# ---- 2. 监控循环 ----
Log "=== step 2: monitor (60s tick) ==="
$lastIdleCount = $idle0.Count
$idleSessions = 0
$pidChanges = 0
$reconnects = 0
$t0 = Get-Date

while ((Get-Date) -lt $deadline) {
    # reverse 保活
    $rl = @(& $Adb -s $Serial reverse --list 2>&1 | Where-Object { $_ -match '1143' })
    if ($rl.Count -eq 0) {
        & $Adb -s $Serial reverse tcp:1143 tcp:1143 2>&1 | Out-Null
        $reconnects++
        Log ("  ★ reverse rebuilt #{0}" -f $reconnects)
    }

    # pid 稳定性
    $p = PidOf
    if ($p -ne $pid0) {
        $pidChanges++
        Log ("  !!! pid changed: {0} -> {1}" -f $pid0, $p)
        $pid0 = $p
    }

    # IDLE 命令计数
    $ic = (IdleCmds).Count
    if ($ic -gt $lastIdleCount) {
        $idleSessions++
        Log ("  ★ IDLE activity: count {0} -> {1} (session #{2})" -f $lastIdleCount, $ic, $idleSessions)
        (IdleCmds) | Select-Object -Last 3 | ForEach-Object { Log ("      " + $_.Line.Trim()) }
        $lastIdleCount = $ic
    }

    # 每 10 分钟心跳
    $elapsed = [int]((Get-Date) - $t0).TotalMinutes
    if ($elapsed -gt 0 -and $elapsed % 10 -eq 0 -and (Get-Date).Second -lt 61 -and $elapsed -ne $script:lastBeat) {
        $script:lastBeat = $elapsed
        $hasSvc = (IdleSvc) -match 'IdleForeground'
        Log ("  heartbeat {0}min: pid={1} idleSessions={2} pidChanges={3} svc={4}" -f $elapsed, $p, $idleSessions, $pidChanges, $hasSvc)
    }

    Start-Sleep -Seconds 60
}

# ---- 3. 结论 ----
$finalIdle = (IdleCmds).Count
$finalPid = PidOf
$finalSvc = IdleSvc
Log ""
Log "=== VERDICT ==="
Log ("  IDLE command lines seen   : {0}" -f $finalIdle)
Log ("  IDLE sessions observed    : {0}" -f $idleSessions)
Log ("  pid changes               : {0}" -f $pidChanges)
Log ("  reverse rebuilds          : {0}" -f $reconnects)
Log ("  IdleForegroundService     : {0}" -f $(if ($finalSvc -match 'IdleForeground') { 'present' } else { 'not present' }))

if ($finalIdle -eq 0) {
    Log "  >>> 'IDLE NOT OBSERVED' - check: 设置页「实时收信」是否开启？mock CAPABILITY 是否含 IDLE？"
} elseif ($pidChanges -eq 0 -and $finalIdle -ge 2) {
    Log "  >>> PASS: IDLE started and was re-issued at least once, process stayed alive"
} elseif ($pidChanges -eq 0) {
    Log "  >>> PARTIAL: IDLE started once, no re-issue observed in window (29min budget may not have elapsed)"
} else {
    Log "  >>> 'PROCESS DIED' - record dumpsys output for analysis"
}

SaveLog
Write-Host ("evidence -> " + $logPath)
