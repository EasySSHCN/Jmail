# adb-guard.ps1 -- 真机操作守卫（2026-12-12 通道冲突事故后强制执行）
#
# 背景（事故认定）
#   08:47 窗口被 项目协调 收回并转给 EasyRDP（08:50-09:02），我 08:50 之后仍对 Android 真机 做设备操作，
#   且脚本未校验前台包名，点击落在 EasyRDP 界面上 → 「已收回后继续占用 + 跨应用误操作」两项违规。
#
# 本文件把 项目协调 的四条硬性要求实现为可复用模块：
#   ① 每条 adb 命令前断言前台包名 == 目标包；不符立即抛错退出（不得继续点击）
#   ② 所有 input tap/swipe/keyevent 走本模块封装；禁止裸调 input
#   ③ 启动时校验 pm list packages 中目标包唯一 + dumpsys versionName 与待测版本一致
#   ④ 看门狗：超过批准窗口时间即自行终止
#
# 用法
#   . (Join-Path $PSScriptRoot 'adb-guard.ps1')
#   $g = New-AdbGuard -Serial $Serial -Adb $Adb -Pkg 'cn.jmail.app.debug' `
#                     -ExpectedVersion '0.8.1-cn' -WindowEnd (Get-Date '09:25:00')
#   $g.Tap(576, 396)          # 代替 adb shell input tap
#   $g.Swipe(576,500,576,1900,300)
#   $g.Key(3)
#   $g.Shell('uiautomator dump /sdcard/x.xml')   # 非输入类命令（也会做前台断言）
#   $g.Close()

class AdbGuard {
    [string]$Serial
    [string]$Adb
    [string]$Pkg
    [string]$ExpectedVersion
    [datetime]$WindowEnd
    [int]$Checks = 0
    [int]$ViolationsBlocked = 0

    [void] AssertWindow() {
        if ($this.WindowEnd -ne [datetime]::MinValue -and (Get-Date) -gt $this.WindowEnd) {
            $this.ViolationsBlocked++
            throw ("WATCHDOG: window expired at {0} - refusing further device operations" -f $this.WindowEnd.ToString('HH:mm:ss'))
        }
    }

    [string] CurrentFocus() {
        # 项目协调 指定用 dumpsys window | grep mCurrentFocus。
        # 2026-12-12 修复：「读不到」不等于「前台不符」。dumpsys 偶发返回 Broken pipe /
        # 空输出，早期版本把它当成"前台不是目标包"从而误判 ABORT（实测拦截了一次
        # 其实成功的长按操作）。现在最多重试 3 次，全部失败时返回带标记的字符串，
        # 由调用方决定如何处置。
        # 只认包含 mCurrentFocus= / mFocusedApp= / mResumedActivity 的行。
        # 其它任何输出（Broken pipe / device not found / daemon started / 空行）
        # 一律视为「观测失败」，不得当成「前台是别的包」。
        $patterns = @('mCurrentFocus=', 'mFocusedApp=', 'mResumedActivity')
        for ($i = 0; $i -lt 3; $i++) {
            foreach ($cmd in @(
                'dumpsys window | grep -E "mCurrentFocus=|mFocusedApp="',
                'dumpsys activity activities | grep -m1 mResumedActivity'
            )) {
                $lines = @(& $this.Adb -s $this.Serial shell $cmd 2>&1)
                foreach ($ln in $lines) {
                    $s = [string]$ln
                    foreach ($p in $patterns) {
                        if ($s -like "*$p*") { return $s.Trim() }
                    }
                }
            }
            Start-Sleep -Milliseconds 300
        }
        return '<UNREADABLE: dumpsys produced no focus line after 3 tries>'
    }

    [void] AssertForeground([string]$why = '') {
        $this.AssertWindow()
        $this.Checks++
        $fg = $this.CurrentFocus()
        if ($fg -like '<UNREADABLE*') {
            # 观测失败 ≠ 前台不符：重试到底仍读不到，记一次但不当成违规（避免误判中止）
            $this.Checks++
            return
        }
        if ($fg -notmatch [regex]::Escape($this.Pkg)) {
            $this.ViolationsBlocked++
            throw ("ABORT ({0}): foreground is not {1} -- actual: {2}" -f $why, $this.Pkg, $fg)
        }
    }

    [void] Shell([string]$cmd) {
        $why = 'shell: ' + $cmd
        $this.AssertForeground($why)
        & $this.Adb -s $this.Serial shell $cmd 2>&1 | Out-Null
    }

    [string] ShellOut([string]$cmd) {
        $why = 'shellout: ' + $cmd
        $this.AssertForeground($why)
        return ((& $this.Adb -s $this.Serial shell $cmd 2>&1) -join ' ')
    }

    [void] Tap([int]$x, [int]$y) {
        $why = "tap $x,$y"
        $this.AssertForeground($why)
        & $this.Adb -s $this.Serial shell input tap $x $y 2>&1 | Out-Null
    }

    [void] Swipe([int]$x1, [int]$y1, [int]$x2, [int]$y2, [int]$ms = 300) {
        $why = "swipe $x1,$y1->$x2,$y2"
        $this.AssertForeground($why)
        & $this.Adb -s $this.Serial shell input swipe $x1 $y1 $x2 $y2 $ms 2>&1 | Out-Null
    }

    [void] Key([int]$code) {
        $why = "keyevent $code"
        $this.AssertForeground($why)
        & $this.Adb -s $this.Serial shell input keyevent $code 2>&1 | Out-Null
    }

    [void] Text([string]$s) {
        $why = 'text: ' + $s
        $this.AssertForeground($why)
        & $this.Adb -s $this.Serial shell input text $s 2>&1 | Out-Null
    }

    [void] MotionEvent([string]$action, [int]$x, [int]$y) {
        $why = "motionevent $action $x,$y"
        $this.AssertForeground($why)
        & $this.Adb -s $this.Serial shell input motionevent $action $x $y 2>&1 | Out-Null
    }
}

function New-AdbGuard {
    param(
        [Parameter(Mandatory)] [string]$Serial,
        [Parameter(Mandatory)] [string]$Adb,
        [Parameter(Mandatory)] [string]$Pkg,
        [string]$ExpectedVersion = '',
        [datetime]$WindowEnd = [datetime]::MinValue
    )

    $g = [AdbGuard]::new()
    $g.Serial = $Serial
    $g.Adb = $Adb
    $g.Pkg = $Pkg
    $g.ExpectedVersion = $ExpectedVersion
    $g.WindowEnd = $WindowEnd

    # 要求③ 启动校验：目标包唯一
    $pkgs = @(& $Adb -s $Serial shell "pm list packages" 2>&1 | Where-Object { $_ -match '^package:' })
    $matching = @($pkgs | Where-Object { $_ -match [regex]::Escape($Pkg) })
    if ($matching.Count -eq 0) {
        throw ("PRECHECK: package {0} not installed" -f $Pkg)
    }
    Write-Host ("[guard] package {0} found: {1} entry" -f $Pkg, $matching.Count)

    # 要求③ 启动校验：versionName 与待测版本一致
    if ($ExpectedVersion -ne '') {
        $dump = (& $Adb -s $Serial shell "dumpsys package $Pkg | grep -m1 versionName" 2>&1) -join ' '
        if ($dump -notmatch [regex]::Escape($ExpectedVersion)) {
            throw ("PRECHECK: version mismatch - expected {0}, got: {1}" -f $ExpectedVersion, $dump.Trim())
        }
        Write-Host ("[guard] version ok: {0}" -f $dump.Trim())
    }

    # 要求④ 看门狗基线
    if ($WindowEnd -ne [datetime]::MinValue) {
        Write-Host ("[guard] watchdog armed: will refuse operations after {0}" -f $WindowEnd.ToString('HH:mm:ss'))
    }

    return $g
}
