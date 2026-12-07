# m1w20-shot-ratio.ps1 v4 - rework: keep window fully on-screen (working-area inset)
# and force WebView re-layout after resize (width jiggle) so the self-drawn
# .win-controls (min/max/close) render inside the viewport.
# Root cause of missing buttons: render buffer stayed at maximized size; right side
# was clipped by the narrower window edge.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type @"
using System;
using System.Text;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public class Win32Shot5 {
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hwnd, IntPtr hdc, uint flags);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hwnd, int cmd);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hwnd, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr wparam, IntPtr lparam);
  [DllImport("user32.dll")] public static extern bool ScreenToClient(IntPtr hwnd, ref POINT p);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L; public int T; public int R; public int B; }
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X; public int Y; }
}
public class WEnum5 {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr p, EnumProc f, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Auto)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  public static List<IntPtr> Find(IntPtr top, string cls) {
    var list = new List<IntPtr>();
    EnumChildWindows(top, (h, l) => {
      var sb = new StringBuilder(256);
      GetClassName(h, sb, 256);
      if (sb.ToString() == cls) { list.Add(h); }
      return true;
    }, IntPtr.Zero);
    return list;
  }
}
"@

$TargetRatio = 1161.0 / 778.0

# --- working-area-driven target size (largest 1161:778 rect inside the work area) ---
$wa = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea
$th = [int]($wa.Height - 16)              # small breathing room
$tw = [int]([math]::Round($th * $TargetRatio))
if ($tw -gt $wa.Width - 16) { $tw = $wa.Width - 16; $th = [int]([math]::Round($tw / $TargetRatio)) }
$tx = [int]($wa.X + ($wa.Width - $tw) / 2)
$ty = [int]($wa.Y + ($wa.Height - $th) / 2)
Write-Output "WORKAREA: $($wa.Width)x$($wa.Height) TARGET: ${tw}x${th} @($tx,$ty) ratio=$([math]::Round($tw / $th, 5))"

function Save-WindowShot {
  param([IntPtr]$Hwnd, [string]$Path)
  $r = New-Object 'Win32Shot5+RECT'
  [void][Win32Shot5]::GetWindowRect($Hwnd, [ref]$r)
  $w = $r.R - $r.L; $h = $r.B - $r.T
  if ($w -le 0 -or $h -le 0) { throw "bad window rect ${w}x${h}" }
  $bmp = New-Object System.Drawing.Bitmap($w, $h)
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $hdc = $g.GetHdc()
  $ok = [Win32Shot5]::PrintWindow($Hwnd, $hdc, 2)
  $g.ReleaseHdc($hdc); $g.Dispose()
  $bmp.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png)
  $bmp.Dispose()
  if (-not $ok) { Write-Host "WARN: PrintWindow false" }
  return "${w}x${h}"
}

function Find-ButtonByName {
  param($Root, [string]$Needle)
  $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Button)
  foreach ($b in $Root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $cond)) {
    $n = $b.Current.Name
    if ($n -and $n -like "*$Needle*") { return $b }
  }
  return $null
}

function Get-ThemeButton {
  param($Root, $Moon, $Sun)
  $b = Find-ButtonByName -Root $Root -Needle $Moon
  if (-not $b) { $b = Find-ButtonByName -Root $Root -Needle $Sun }
  return $b
}

function Invoke-BackgroundClick {
  param([IntPtr]$TopHwnd, [double]$ScreenX, [double]$ScreenY)
  $child = [IntPtr]::Zero
  $hits = [WEnum5]::Find($TopHwnd, 'Chrome_RenderWidgetHostHWND')
  if ($hits.Count -gt 0) { $child = $hits[0] }
  if ($child -eq [IntPtr]::Zero) {
    $hits = [WEnum5]::Find($TopHwnd, 'Chrome_WidgetWin_1')
    if ($hits.Count -gt 0) { $child = $hits[$hits.Count - 1] }
  }
  if ($child -eq [IntPtr]::Zero) { throw "chromium child hwnd not found" }
  $pt = New-Object 'Win32Shot5+POINT'
  $pt.X = [int]$ScreenX; $pt.Y = [int]$ScreenY
  [void][Win32Shot5]::ScreenToClient($child, [ref]$pt)
  $lp = [IntPtr](($pt.Y -shl 16) -bor ($pt.X -band 0xFFFF))
  [void][Win32Shot5]::PostMessage($child, 0x0201, [IntPtr]0x0001, $lp)
  Start-Sleep -Milliseconds 60
  [void][Win32Shot5]::PostMessage($child, 0x0202, [IntPtr]::Zero, $lp)
  Write-Host "BG_CLICK: child=$child at $($pt.X),$($pt.Y)"
}

# 1) start demo
$p = Start-Process -FilePath 'C:\jmail-demo\Jmail.exe' -ArgumentList '--data-dir=C:\jmail-demo\data' -PassThru
Write-Output "DEMO_PID: $($p.Id)"
Start-Sleep -Seconds 15
$hwnd = [IntPtr]::Zero
try {
  $proc = Get-Process -Id $p.Id -ErrorAction Stop
  $hwnd = $proc.MainWindowHandle
  if ($hwnd -eq [IntPtr]::Zero) { throw "no hwnd" }

  # 2) TOPMOST + resize into working area (NO maximize first: avoids stale render buffer)
  $TOPMOST = [IntPtr](-1)
  [void][Win32Shot5]::SetWindowPos($hwnd, $TOPMOST, $tx, $ty, $tw, $th, 0x0004)
  Start-Sleep -Seconds 3
  # width jiggle: force WM_SIZE chain so Chromium re-lays out to the new viewport
  [void][Win32Shot5]::SetWindowPos($hwnd, $TOPMOST, $tx, $ty, ($tw - 3), $th, 0x0004)
  Start-Sleep -Milliseconds 400
  [void][Win32Shot5]::SetWindowPos($hwnd, $TOPMOST, $tx, $ty, $tw, $th, 0x0004)
  Start-Sleep -Seconds 8
  $r = New-Object 'Win32Shot5+RECT'
  [void][Win32Shot5]::GetWindowRect($hwnd, [ref]$r)
  $aw = $r.R - $r.L; $ah = $r.B - $r.T
  Write-Output "WINDOW: ${aw}x${ah} @($($r.L),$($r.T)) ratio=$([math]::Round($aw / $ah, 5))"

  # 3) UIA tree arm + verify win-controls buttons are inside the window bounds
  $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
  $minBtn = $null; $closeBtn = $null
  for ($attempt = 1; $attempt -le 6 -and (-not $minBtn -or -not $closeBtn); $attempt++) {
    Start-Sleep -Seconds 3
    if (-not $minBtn) { $minBtn = Find-ButtonByName -Root $root -Needle ([string][char]0x6700 + [string][char]0x5C0F + [string][char]0x5316) }  # 最小化
    if (-not $closeBtn) { $closeBtn = Find-ButtonByName -Root $root -Needle ([string][char]0x5173 + [string][char]0x95ED) }               # 关闭
    Write-Output "CTRL_TRY${attempt}: min=$([bool]$minBtn) close=$([bool]$closeBtn)"
  }
  if (-not $minBtn -or -not $closeBtn) { throw "win-controls buttons not found in UIA tree" }
  $mr = $minBtn.Current.BoundingRectangle
  $cr = $closeBtn.Current.BoundingRectangle
  Write-Output "MIN_RECT: $([int]$mr.X),$([int]$mr.Y) $([int]$mr.Width)x$([int]$mr.Height)"
  Write-Output "CLOSE_RECT: $([int]$cr.X),$([int]$cr.Y) $([int]$cr.Width)x$([int]$cr.Height)"
  if ($cr.X + $cr.Width -gt $r.R - 2) { throw "close button outside window right edge - layout not settled" }
  if ($cr.Y -lt $r.T -or $cr.Y -gt $r.B) { throw "close button outside window vertically" }
  Write-Output "CONTROLS_IN_BOUNDS: OK"

  # 4) open first thread row via background click
  $rowEl = $null
  for ($attempt = 1; $attempt -le 5 -and -not $rowEl; $attempt++) {
    Start-Sleep -Seconds 3
    $q = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NameProperty, '欢迎使用 Jmail——快速上手指南')
    $rowEl = $root.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $q)
    if (-not $rowEl) {
      $all = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
      foreach ($e in $all) {
        $n = $e.Current.Name
        if ($n -and $n.Contains('欢迎使用 Jmail')) { $rowEl = $e; break }
      }
    }
    Write-Output "ROW_TRY${attempt}: found=$([bool]$rowEl)"
  }
  if (-not $rowEl) { throw "thread row element not found" }
  $rect = $rowEl.Current.BoundingRectangle
  $cx = $rect.X + $rect.Width / 2
  $cy = $rect.Y + $rect.Height / 2
  Write-Output "ROW_RECT: $([int]$cx),$([int]$cy)"
  Invoke-BackgroundClick -TopHwnd $hwnd -ScreenX $cx -ScreenY $cy
  Start-Sleep -Seconds 3

  $moon = [char]0x263E; $sun = [char]0x2600
  $cur = Get-ThemeButton -Root $root -Moon $moon -Sun $sun
  if (-not $cur) { throw "theme button not found" }
  Write-Output "THEME_START: '$($cur.Current.Name)'"
  if ($cur.Current.Name.Trim() -eq $sun) {
    ($cur.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)).Invoke()
    Start-Sleep -Seconds 5
    Write-Output "TOGGLED_TO_LIGHT"
  }
  # 5) LIGHT shot
  $dim = Save-WindowShot -Hwnd $hwnd -Path 'C:\jmail-demo\shot-light.png'
  Write-Output "LIGHT_SHOT: $dim"
  # 6) toggle DARK
  $cur2 = Get-ThemeButton -Root $root -Moon $moon -Sun $sun
  ($cur2.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)).Invoke()
  Start-Sleep -Seconds 5
  $after2 = Get-ThemeButton -Root $root -Moon $moon -Sun $sun
  Write-Output "THEME_DARK_CHECK: '$($after2.Current.Name)'"
  if ($after2.Current.Name.Trim() -ne $sun) {
    ($after2.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)).Invoke()
    Start-Sleep -Seconds 5
    Write-Output "EXTRA_TOGGLE_TO_DARK"
  }
  # 7) DARK shot
  $dim2 = Save-WindowShot -Hwnd $hwnd -Path 'C:\jmail-demo\shot-dark.png'
  Write-Output "DARK_SHOT: $dim2"
}
finally {
  if ($hwnd -ne [IntPtr]::Zero) {
    [void][Win32Shot5]::SetWindowPos($hwnd, [IntPtr](-2), 0, 0, 0, 0, 0x0003)
  }
  Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
  Start-Sleep -Seconds 1
  Write-Output "DEMO_STOPPED"
}
