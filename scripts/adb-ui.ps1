# adb-ui.ps1 -- reusable Android UI automation helpers (dot-source me)
#
# WHY THIS EXISTS
#   On 2026-12-12 the Jmail Android 真机 window failed to get past the system notification
#   permission dialog: "tap Allow" was issued 6 times with no effect. Root cause was
#   NOT the app. The tap helper climbed to the nearest *clickable ancestor* and tapped
#   its center -- but the target itself was already clickable:
#
#       ALLOW   android.widget.Button         clickable=true  bounds=[589,2184][1068,2256]
#       parent3 android.widget.RelativeLayout clickable=true  bounds=[0,667][1152,2256]  <- tapped this
#
#   Tapping the RelativeLayout center (576,1461) landed on the dialog's empty area.
#
# CORRECT RULE (implemented below, in this order):
#   1. if the target node itself is clickable=true  -> tap its own bounds center
#   2. else if a clickable ancestor exists          -> tap the NEAREST one
#   3. else                                         -> report not-tappable (do not guess)
#
# USAGE
#   . "$PSScriptRoot\adb-ui.ps1"
#   $u = New-UiSession -Serial '<LAN_HOST_A>:5555'
#   $u.Screen()                 # -> string[] of visible texts
#   $u.TapText('允许')          # -> $true/$false  (honours the rule above)
#   $u.Dump()                   # -> [xml] of the current hierarchy
#   $u.WaitText('同意并继续', 5) # -> waits up to 5s for the text to appear

param()

class UiSession {
    [string]$Adb
    [string]$Serial
    [string]$Tmp
    [string]$LastDumpPath

    UiSession([string]$adb, [string]$serial, [string]$tmp) {
        $this.Adb = $adb
        $this.Serial = $serial
        $this.Tmp = $tmp
        $this.LastDumpPath = Join-Path $tmp 'ui.xml'
    }

    [xml] Dump() {
        & $this.Adb -s $this.Serial shell uiautomator dump /sdcard/ui.xml 2>&1 | Out-Null
        & $this.Adb -s $this.Serial pull /sdcard/ui.xml $this.LastDumpPath 2>&1 | Out-Null
        if (-not (Test-Path $this.LastDumpPath)) { return $null }
        return [xml](Get-Content $this.LastDumpPath -Raw -Encoding UTF8)
    }

    [string[]] Screen() {
        $x = $this.Dump()
        if (-not $x) { return @() }
        return @($x.SelectNodes('//node[@text!=""]') | ForEach-Object { $_.text })
    }

    [int[]] BoundsOf($node) {
        $m = [regex]::Matches($node.bounds, '\d+') | ForEach-Object { [int]$_.Value }
        return $m
    }

    # THE FIX: target-clickable first, then nearest clickable ancestor, else give up.
    [object] ResolveTappable($node) {
        if ($node.clickable -eq 'true' -and $node.enabled -ne 'false') {
            return @{ node = $node; source = 'self' }
        }
        $p = $node.ParentNode
        $hops = 0
        while ($p -and $p.Name -eq 'node' -and $hops -lt 8) {
            if ($p.clickable -eq 'true' -and $p.enabled -ne 'false') {
                return @{ node = $p; source = ('ancestor+' + ($hops + 1)) }
            }
            $p = $p.ParentNode
            $hops++
        }
        return $null
    }

    [bool] TapText([string]$text, [int]$settleMs = 800) {
        $x = $this.Dump()
        if (-not $x) { return $false }
        $n = $x.SelectNodes("//node[@text=`"$text`"]") | Select-Object -First 1
        if (-not $n) { return $false }
        $r = $this.ResolveTappable($n)
        if (-not $r) { Write-Host ("  [adb-ui] '{0}' not tappable (no clickable self/ancestor)" -f $text); return $false }
        $b = $this.BoundsOf($r.node)
        if ($b.Count -lt 4) { return $false }
        $cx = [int](($b[0] + $b[2]) / 2)
        $cy = [int](($b[1] + $b[3]) / 2)
        Write-Host ("  [adb-ui] tap '{0}' via {1} at ({2},{3}) bounds=[{4},{5}][{6},{7}]" -f $text, $r.source, $cx, $cy, $b[0], $b[1], $b[2], $b[3])
        & $this.Adb -s $this.Serial shell input tap $cx $cy | Out-Null
        Start-Sleep -Milliseconds $settleMs
        return $true
    }

    [bool] TapDesc([string]$desc, [int]$settleMs = 800) {
        $x = $this.Dump()
        if (-not $x) { return $false }
        $n = $x.SelectNodes("//node[@content-desc=`"$desc`"]") | Select-Object -First 1
        if (-not $n) { return $false }
        $r = $this.ResolveTappable($n)
        if (-not $r) { return $false }
        $b = $this.BoundsOf($r.node)
        if ($b.Count -lt 4) { return $false }
        $cx = [int](($b[0] + $b[2]) / 2)
        $cy = [int](($b[1] + $b[3]) / 2)
        Write-Host ("  [adb-ui] tap desc='{0}' via {1} at ({2},{3})" -f $desc, $r.source, $cx, $cy)
        & $this.Adb -s $this.Serial shell input tap $cx $cy | Out-Null
        Start-Sleep -Milliseconds $settleMs
        return $true
    }

    [bool] WaitText([string]$text, [int]$timeoutSec = 6) {
        $deadline = (Get-Date).AddSeconds($timeoutSec)
        while ((Get-Date) -lt $deadline) {
            $s = $this.Screen()
            if ($s -contains $text) { return $true }
            Start-Sleep -Milliseconds 500
        }
        return $false
    }

    # Advance through well-known onboarding screens until none of the given texts remain.
    [string] PassOnboarding() {
        $guard = 0
        while ($guard -lt 8) {
            $guard++
            $s = $this.Screen()
            $head = ($s | Select-Object -First 1)
            Write-Host ("  [adb-ui] screen: {0}" -f $head)
            if ($s -contains '允许') { if ($this.TapText('允许', 1200)) { continue } }
            if ($s -contains '禁止') { if ($this.TapText('禁止', 1200)) { continue } }
            if ($s -contains '同意并继续') { if ($this.TapText('同意并继续', 1200)) { continue } }
            if ($s -contains '稍后') { if ($this.TapText('稍后', 1200)) { continue } }
            return $head
        }
        return 'guard-exceeded'
    }
}

function New-UiSession {
    param(
        [Parameter(Mandatory = $true)][string]$Serial,
        [string]$Adb = '<BUILD_ROOT>\android-sdk\platform-tools\adb.exe',
        [string]$Tmp = '.tmp'
    )
    if (-not (Test-Path $Tmp)) { New-Item -ItemType Directory -Force -Path $Tmp | Out-Null }
    return [UiSession]::new($Adb, $Serial, (Resolve-Path $Tmp).Path)
}
