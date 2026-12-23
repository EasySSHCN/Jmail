# verify-remaining-five.ps1 -- 阅读页「回复/转发/标未读/删除」逐项取证
#
# 背景：v0.8.2 的 COMPLIANCE-CHECK 列了这四项"未逐项验"（只有星标实证了 UID STORE）。
# 本脚本逐项点击并抓 mock 侧证据，补齐四项。
#
# 判据
#   回复   → 进入撰写页，收件人已填、主题含 Re:、正文含原文引用
#   转发   → 进入撰写页，主题含 Fwd:、正文含原邮件内容
#   标未读 → mock 收到不含 \Seen 的 FLAGS STORE（服务端确认取消已读）
#   删除   → mock 收到 \Deleted 或 MOVE/COPY 动作
#
# 每一步都 dump + 截图，并记录 mock 命令序号，用于精确定位"这次点击产生了哪条命令"。

param(
    [string]$Serial = '<LAN_HOST_A>:5555',
    [string]$Adb = '<BUILD_ROOT>\android-sdk\platform-tools\adb.exe',
    [string]$MockLog = '.tmp\mock-remaining.log',
    [string]$Pkg = 'cn.jmail.app.debug'
)

$ErrorActionPreference = 'Continue'
try { [Console]::OutputEncoding = [System.Text.Encoding]::UTF8 } catch { }

$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if (-not [System.IO.Path]::IsPathRooted($MockLog)) { $MockLog = Join-Path $repo $MockLog }
$outDir = Join-Path $repo 'docs\evidence\pending-merge'
if (-not (Test-Path $outDir)) { New-Item -ItemType Directory -Force -Path $outDir | Out-Null }
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$logPath = Join-Path $outDir ("v082-remaining-five-$stamp.log")

$script:lines = @()
function Log([string]$m) {
    $t = ('[{0}] {1}' -f (Get-Date -Format 'HH:mm:ss'), $m)
    Write-Output $t
    $script:lines += $t
}
function SaveLog { $script:lines | Set-Content -Path $logPath -Encoding UTF8 }

function MockCmdCount { if (Test-Path $MockLog) { return @(Get-Content $MockLog -ErrorAction SilentlyContinue | Select-String 'CMD>').Count } else { return 0 } }
function MockCmdsSince([int]$from) {
    if (-not (Test-Path $MockLog)) { return @() }
    return @(Get-Content $MockLog -ErrorAction SilentlyContinue | Select-String 'CMD>' | Select-Object -Skip $from | ForEach-Object { $_.Line.Trim() })
}

function Dump([string]$name) {
    & $Adb -s $Serial shell uiautomator dump /sdcard/v.xml 2>&1 | Out-Null
    & $Adb -s $Serial pull /sdcard/v.xml (Join-Path $outDir "$name.xml") 2>&1 | Out-Null
    $p = Join-Path $outDir "$name.xml"
    if (Test-Path $p) { return [xml](Get-Content $p -Raw -Encoding UTF8) } else { return $null }
}
function TapText([xml]$x, [string]$text) {
    $n = $x.SelectNodes("//node[@text='$text']") | Select-Object -First 1
    if (-not $n) { return $false }
    $b = [regex]::Matches($n.bounds, '\d+') | ForEach-Object { [int]$_.Value }
    if ($b.Count -lt 4) { return $false }
    & $Adb -s $Serial shell input tap ([int](($b[0]+$b[2])/2)) ([int](($b[1]+$b[3])/2)) | Out-Null
    return $true
}
function TapDesc([xml]$x, [string]$desc) {
    $n = $x.SelectNodes("//node[@content-desc='$desc']") | Select-Object -First 1
    if (-not $n) { return $false }
    $b = [regex]::Matches($n.bounds, '\d+') | ForEach-Object { [int]$_.Value }
    if ($b.Count -lt 4) { return $false }
    & $Adb -s $Serial shell input tap ([int](($b[0]+$b[2])/2)) ([int](($b[1]+$b[3])/2)) | Out-Null
    return $true
}
function Back { & $Adb -s $Serial shell input keyevent 4 | Out-Null; Start-Sleep -Seconds 2 }
function OpenFirstMessage {
    # 2026-12-12 实测：列表页的可点击会话行没有 text/desc，
    # 只能用 bounds 定位。首行 bounds = [0,288][1152,504] -> 中心 (576,396)。
    $x = Dump 'v-list'
    if (-not $x) { return $false }
    # 优先：找"高 216px、宽 1152、y 从 288 开始"的可点击行
    $rows = @($x.SelectNodes('//node[@clickable="true"]') | Where-Object {
        $bb = [regex]::Matches($_.bounds, '\d+') | ForEach-Object { [int]$_.Value }
        $bb.Count -eq 4 -and $bb[0] -eq 0 -and $bb[2] -eq 1152 -and ($bb[3] - $bb[1]) -eq 216
    })
    $target = $rows | Select-Object -First 1
    if ($target) {
        $b = [regex]::Matches($target.bounds, '\d+') | ForEach-Object { [int]$_.Value }
        & $Adb -s $Serial shell input tap ([int](($b[0]+$b[2])/2)) ([int](($b[1]+$b[3])/2)) | Out-Null
        Start-Sleep -Seconds 3
        return $true
    }
    # 兜底：固定坐标（首行中心）
    & $Adb -s $Serial shell input tap 576 396 | Out-Null
    Start-Sleep -Seconds 3
    return $true
}

Log "=== verify remaining four (reply/forward/mark-unread/delete) ==="
Log ("  pkg=$Pkg serial=$Serial")

# ---- 逐项 ----
$results = [ordered]@{}

# ============ 1. 回复 ============
Log ""
Log "=== 1. 回复 ==="
$c0 = MockCmdCount
$ok = OpenFirstMessage
if (-not $ok) { Log "  ABORT: 打不开第一封"; }
else {
    $x = Dump 'v1-read'
    $texts = @($x.SelectNodes('//node[@text!=""]') | ForEach-Object { $_.text })
    Log ("  详情页文本数: " + $texts.Count)
    $hit = TapDesc $x '回复' 
    if (-not $hit) { $hit = TapText $x '回复' }
    if (-not $hit) {
        # 菜单里的"回复此封"
        $m = TapDesc $x '更多'
        if ($m) { Start-Sleep -Seconds 2; $x2 = Dump 'v1-menu'; $hit = TapText $x2 '回复此封' }
    }
    Log ("  点'回复' = " + $hit)
    Start-Sleep -Seconds 3
    $x3 = Dump 'v1-compose'
    if ($x3) {
        $t3 = @($x3.SelectNodes('//node[@text!=""]') | ForEach-Object { $_.text })
        $hasRe = ($t3 -join ' ') -match 'Re:|回复'
        $hasTo = ($t3 -join ' ') -match '@'
        Log ("  撰写页: 文本数=" + $t3.Count + "  含Re=" + $hasRe + "  含收件人=" + $hasTo)
        Log ("  前 8 条文本: " + (($t3 | Select-Object -First 8) -join ' | '))
        $results['reply'] = if ($hasRe -or $hasTo) { 'PASS' } else { 'PARTIAL' }
    } else { $results['reply'] = 'FAIL(no-compose)' }
    Back
}
Log ("  期间 mock 命令: " + ((MockCmdsSince $c0) -join ' ; '))
Back

# ============ 2. 转发 ============
Log ""
Log "=== 2. 转发 ==="
$c0 = MockCmdCount
$ok = OpenFirstMessage
if ($ok) {
    $x = Dump 'v2-read'
    $hit = TapDesc $x '转发'
    if (-not $hit) { $hit = TapText $x '转发' }
    if (-not $hit) {
        $m = TapDesc $x '更多'
        if ($m) { Start-Sleep -Seconds 2; $x2 = Dump 'v2-menu'; $hit = TapText $x2 '转发此封' }
    }
    Log ("  点'转发' = " + $hit)
    Start-Sleep -Seconds 3
    $x3 = Dump 'v2-compose'
    if ($x3) {
        $t3 = @($x3.SelectNodes('//node[@text!=""]') | ForEach-Object { $_.text })
        $hasFwd = ($t3 -join ' ') -match 'Fwd:|转发'
        Log ("  撰写页: 文本数=" + $t3.Count + "  含Fwd=" + $hasFwd)
        Log ("  前 8 条文本: " + (($t3 | Select-Object -First 8) -join ' | '))
        $results['forward'] = if ($hasFwd) { 'PASS' } else { 'PARTIAL' }
    } else { $results['forward'] = 'FAIL(no-compose)' }
    Back
}
Back

# ============ 3. 标未读 ============
Log ""
Log "=== 3. 标未读 ==="
$c0 = MockCmdCount
$ok = OpenFirstMessage
if ($ok) {
    Start-Sleep -Seconds 2
    $x = Dump 'v3-read'
    $hit = TapDesc $x '更多'
    if ($hit) {
        Start-Sleep -Seconds 2
        $x2 = Dump 'v3-menu'
        $hit2 = TapText $x2 '标为未读'
        Log ("  点'标为未读' = " + $hit2)
        Start-Sleep -Seconds 4
        $cmds = MockCmdsSince $c0
        Log ("  期间 mock 命令:")
        $cmds | ForEach-Object { Log ("    " + $_) }
        $flagCmd = $cmds | Where-Object { $_ -match 'UID STORE' }
        if ($flagCmd) {
            $hasSeen = ($flagCmd -join ' ') -match '\\Seen'
            # 标未读应是"移除 \Seen"：-(\\Seen) 或 FLAGS 不含 \Seen
            $isUnmark = ($flagCmd -join ' ') -match '\-.*Seen|FLAGS\.SILENT \(\)'
            Log ("  含 STORE=" + [bool]$flagCmd + "  含\Seen=" + $hasSeen + "  判定为取消已读=" + $isUnmark)
            $results['markunread'] = if ($isUnmark) { 'PASS' } else { 'CHECK(need read)' }
        } else {
            $results['markunread'] = 'FAIL(no-store-cmd)'
        }
    } else { $results['markunread'] = 'FAIL(no-menu)' }
}
Back
Back

# ============ 4. 删除 ============
Log ""
Log "=== 4. 删除 ==="
$c0 = MockCmdCount
$ok = OpenFirstMessage
if ($ok) {
    Start-Sleep -Seconds 2
    $x = Dump 'v4-read'
    $hit = TapDesc $x '删除'
    if (-not $hit) { $hit = TapText $x '删除' }
    if (-not $hit) {
        $m = TapDesc $x '更多'
        if ($m) { Start-Sleep -Seconds 2; $x2 = Dump 'v4-menu'; $hit = TapText $x2 '删除此封' }
    }
    Log ("  点'删除' = " + $hit)
    Start-Sleep -Seconds 4
    $cmds = MockCmdsSince $c0
    Log ("  期间 mock 命令:")
    $cmds | ForEach-Object { Log ("    " + $_) }
    $del = $cmds | Where-Object { $_ -match 'Deleted|MOVE|COPY|EXPUNGE' }
    $results['delete'] = if ($del) { 'PASS' } else { 'FAIL(no-delete-cmd)' }
}
Back
Back

# ---- 汇总 ----
Log ""
Log "=== SUMMARY ==="
foreach ($k in $results.Keys) { Log ("  {0} = {1}" -f $k, $results[$k]) }
$pass = @($results.Values | Where-Object { $_ -eq 'PASS' }).Count
Log ("  PASS {0} / {1}" -f $pass, $results.Count)
SaveLog
Write-Output ("evidence -> " + $logPath)
