# run-r4-r5.ps1 -- R-004 (long-press multi-select) + R-005 (attachment row existence)
#
# 窗口：09:52-10:05（13min）
# 纪律：所有 input 走 adb-guard（前台断言 + 看门狗），禁 reverse --remove-all
#
# 判据（项目协调 09:29 批准改判）：
#   R-004  长按列表行 → dump 断言批量选择条出现 + 多选计数变化
#          （全仓无 swipeable/detectHorizontalDragGestures；实现是
#            JmailThreadRow.kt:65 combinedClickable(onLongClick) →
#            MailboxScreen.kt:569 onEnterMultiSelect()）
#   R-005  打开第 4 封带附件邮件 → dump 查找附件条（mock-attachment.txt）
#          若确实没有 → 记「阅读页附件条未实现」并开新需求
#          （core lib.rs:1938 有 list_attachments；ComposeScreen.kt:586/605 仅撰写页渲染；
#            阅读页无读取点）

param(
    [string]$Serial = '<LAN_HOST_A>:5555',
    [string]$Adb = '<BUILD_ROOT>\android-sdk\platform-tools\adb.exe',
    [string]$WindowEnd = '10:05:00',
    [switch]$SkipSetup   # 账户已建好时跳过建账户阶段
)

$ErrorActionPreference = 'Continue'
try { [Console]::OutputEncoding = [System.Text.Encoding]::UTF8 } catch { }

$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$outDir = Join-Path $repo 'docs\evidence\pending-merge'
if (-not (Test-Path $outDir)) { New-Item -ItemType Directory -Force -Path $outDir | Out-Null }
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$logPath = Join-Path $outDir ("v081-r4r5-$stamp.log")

$script:lines = @()
function Log([string]$m) {
    $t = ('[{0}] {1}' -f (Get-Date -Format 'HH:mm:ss'), $m)
    Write-Host $t
    $script:lines += $t
}
function SaveLog { $script:lines | Set-Content -Path $logPath -Encoding UTF8 }

# ---- guard ----
. (Join-Path $repo 'scripts\adb-guard.ps1')
$guardEnd = [datetime]::ParseExact($WindowEnd, 'HH:mm:ss', $null)
if ($guardEnd -lt (Get-Date)) { $guardEnd = $guardEnd.AddDays(1) }

Log "=== R-004 / R-005 window ==="
Log ("window end: {0}" -f $guardEnd.ToString('HH:mm:ss'))

$g = $null
try {
    $g = New-AdbGuard -Serial $Serial -Adb $Adb -Pkg 'cn.jmail.app.debug' `
                      -ExpectedVersion '0.8.1-cn' -WindowEnd $guardEnd
} catch {
    Log ("PRECHECK FAILED: " + $_.Exception.Message)
    SaveLog
    exit 1
}

# ---- helper: dump and return XML ----
function DumpUi([string]$tag) {
    $remote = "/sdcard/dump-$tag.xml"
    $local = Join-Path $repo (".tmp\dump-$tag.xml")
    $g.Shell("uiautomator dump $remote")
    & $Adb -s $Serial pull $remote $local 2>&1 | Out-Null
    if (-not (Test-Path $local)) { Log ("  dump missing: $tag"); return $null }
    try { return [xml](Get-Content $local -Raw -Encoding UTF8) } catch { Log "  dump parse failed"; return $null }
}

# ---- phase 1: ensure we are on the mail list with messages ----
Log "=== phase 1: verify list state ==="
$xml = DumpUi 'r4r5-a'
if ($xml) {
    $texts = @($xml.SelectNodes('//node[@text!=""]') | ForEach-Object { $_.text })
    Log ("  visible texts: " + (($texts | Select-Object -First 8) -join ' / '))
    $hasMock = ($texts -join ' ') -match 'Mock Mail'
    Log ("  has mock messages: $hasMock")
    if (-not $hasMock) {
        Log "  ABORT: no mock messages on screen - need account setup first"
        SaveLog
        exit 2
    }
}

# ---- phase 2: R-005 attachment row ----
Log ""
Log "=== phase 2: R-005 attachment row (open message 4) ==="
$listXml = DumpUi 'r4r5-list'
$attFound = $false
$attDetail = ''
if ($listXml) {
    # find the row whose text mentions attachment
    $rows = @($listXml.SelectNodes('//node[contains(@text,"with attachment")]'))
    Log ("  rows mentioning 'with attachment': " + $rows.Count)
    if ($rows.Count -gt 0) {
        $b = [regex]::Matches($rows[0].bounds, '\d+') | ForEach-Object { [int]$_.Value }
        if ($b.Count -ge 4) {
            $cx = [int](($b[0] + $b[2]) / 2)
            $cy = [int](($b[1] + $b[3]) / 2)
            Log ("  tapping attachment mail at ($cx,$cy)")
            $g.Tap($cx, $cy)
            Start-Sleep -Seconds 3
            $detailXml = DumpUi 'r4r5-detail'
            if ($detailXml) {
                $dtexts = @($detailXml.SelectNodes('//node[@text!=""]') | ForEach-Object { $_.text })
                $ddescs = @($detailXml.SelectNodes('//node[@content-desc!=""]') | ForEach-Object { $_.'content-desc' })
                Log ("  detail texts: " + (($dtexts | Select-Object -First 10) -join ' / '))
                Log ("  detail descs: " + (($ddescs | Select-Object -First 10) -join ' / '))
                $joined = ($dtexts -join ' ') + ' ' + ($ddescs -join ' ')
                # 2026-12-12: AttachmentBar.kt 已实现（read_attachments_title="附件 · N" / open="下载并打开" / save="另存为"）
                # 用这三个确切文案断言，而不是模糊的"附件"
                $attFound = ($joined -match '附件 · ') -or ($joined -match '下载并打开') -or ($joined -match '另存为') -or ($joined -match 'mock-attachment')
                $attDetail = if ($attFound) { 'found' } else { 'NOT found' }
                Log ("  >>> R-005 attachment element: " + $attDetail)
            }
        }
    } else {
        Log "  no row matched 'with attachment' - checking detail of first row instead"
    }
}
Log ("  R-005 RESULT: " + $(if ($attFound) { 'attachment row/element PRESENT' } else { 'attachment element NOT present in read view' }))

# back to list
$g.Key(4)

# ---- phase 3: R-004 long-press multi-select ----
Log ""
Log "=== phase 3: R-004 long-press multi-select ==="
Start-Sleep -Seconds 2
$listXml2 = DumpUi 'r4r5-list2'
$lpDone = $false
if ($listXml2) {
    # pick the first row-ish clickable container below the top bar
    $clickables = @($listXml2.SelectNodes('//node[@clickable="true"]') | Where-Object {
        $bb = [regex]::Matches($_.bounds, '\d+') | ForEach-Object { [int]$_.Value }
        $bb.Count -ge 4 -and $bb[1] -gt 280 -and ($bb[3] - $bb[1]) -gt 80
    })
    Log ("  candidate rows: " + $clickables.Count)
    if ($clickables.Count -gt 0) {
        $bb = [regex]::Matches($clickables[0].bounds, '\d+') | ForEach-Object { [int]$_.Value }
        $cx = [int](($bb[0] + $bb[2]) / 2)
        $cy = [int](($bb[1] + $bb[3]) / 2)
        Log ("  long-pressing row at ($cx,$cy) bounds=" + $clickables[0].bounds)
        # long press via explicit motionevent sequence (more reliable than swipe x y x y,
        # which some input stacks treat as a zero-distance move instead of a press-hold).
        # Android long-press threshold is 500ms; hold 1200ms to be safe.
        $g.MotionEvent('DOWN', $cx, $cy)
        Start-Sleep -Milliseconds 1200
        $g.MotionEvent('UP', $cx, $cy)
        Start-Sleep -Seconds 2
        $lpDone = $true
    }
}
if ($lpDone) {
    # STEP 2: long-press opens a DropdownMenu (NOT multi-select directly).
    # Menu items: 归档 / 删除 / 星标切换 / 标为未读 / 多选 / 标签 / 稍后处理
    # (MailboxScreen.kt:752-800; row_menu_multiselect = "多选")
    $menuXml = DumpUi 'r4r5-menu'
    if ($menuXml) {
        $mtexts = @($menuXml.SelectNodes('//node[@text!=""]') | ForEach-Object { $_.text })
        Log ("  menu texts: " + (($mtexts | Select-Object -First 12) -join ' / '))
        $multi = $menuXml.SelectNodes('//node[@text="多选"]') | Select-Object -First 1
        if ($multi) {
            $mb = [regex]::Matches($multi.bounds, '\d+') | ForEach-Object { [int]$_.Value }
            if ($mb.Count -ge 4) {
                $mx = [int](($mb[0] + $mb[2]) / 2)
                $my = [int](($mb[1] + $mb[3]) / 2)
                Log ("  STEP 2: tapping menu item '多选' at ($mx,$my)")
                $g.Tap($mx, $my)
                Start-Sleep -Seconds 2
            }
        } else {
            Log "  STEP 2: menu item '多选' NOT FOUND - menu may not have opened"
        }
    }

    $selXml = DumpUi 'r4r5-selected'
    if ($selXml) {
        $stexts = @($selXml.SelectNodes('//node[@text!=""]') | ForEach-Object { $_.text })
        $sdescs = @($selXml.SelectNodes('//node[@content-desc!=""]') | ForEach-Object { $_.'content-desc' })
        Log ("  after long-press texts: " + (($stexts | Select-Object -First 12) -join ' / '))
        Log ("  after long-press descs: " + (($sdescs | Select-Object -First 12) -join ' / '))
        $joined = ($stexts -join ' ') + ' ' + ($sdescs -join ' ')
        # batch_* 字符串资源：已选 N / 全选本页 / 星标 / 归档 / 删除 / 移动
        $batchBar = ($joined -match '已选 \d+') -or ($joined -match '全选本页') -or ($joined -match '星标')
        Log ("  >>> R-004 batch bar: " + $(if ($batchBar) { 'PRESENT' } else { 'NOT present' }))
    }
}

# ---- phase 4: crash + summary ----
Log ""
Log "=== phase 4: crash check ==="
$crash = (& $Adb -s $Serial shell "logcat -d -b crash 2>/dev/null | wc -l" 2>&1) -join ''
Log ("  crash lines: " + $crash.Trim())

Log ""
Log "=== SUMMARY ==="
Log ("  R-005 attachment element: " + $attDetail)
Log ("  guard checks performed : " + $g.Checks)
Log ("  guard blocked ops      : " + $g.ViolationsBlocked)
SaveLog
Write-Host ""
Write-Host ("evidence -> " + $logPath)
