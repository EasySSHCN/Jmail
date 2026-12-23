# m1w20-shot-open.ps1 - open first mail via UIA rect + background PostMessage click (no foreground steal)
# Then: LIGHT shot -> UIA theme toggle -> DARK shot -> kill demo.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type @"
using System;
using System.Text;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public class Win32Shot2 {
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hwnd, IntPtr hdc, uint flags);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hwnd, int cmd);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out RECT r);
  [DllImport("user32.dll", CharSet=CharSet.Auto)] public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr wparam, IntPtr lparam);
  [DllImport("user32.dll")] public static extern bool ScreenToClient(IntPtr hwnd, ref POINT p);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L; public int T; public int R; public int B; }
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X; public int Y; }
}

public class WEnum2 {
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

function Save-WindowShot {
  param([IntPtr]$Hwnd, [string]$Path)
  $r = New-Object 'Win32Shot2+RECT'
  [void][Win32Shot2]::GetWindowRect($Hwnd, [ref]$r)
  $w = $r.R - $r.L; $h = $r.B - $r.T
  if ($w -le 0 -or $h -le 0) { throw "bad window rect ${w}x${h}" }
  $bmp = New-Object System.Drawing.Bitmap($w, $h)
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $hdc = $g.GetHdc()
  $ok = [Win32Shot2]::PrintWindow($Hwnd, $hdc, 2)
  $g.ReleaseHdc($hdc); $g.Dispose()
  $bmp.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png)
  $bmp.Dispose()
  if (-not $ok) { Write-Output "WARN: PrintWindow false" }
  return "${w}x${h}"
}

function Find-ButtonByName {
  param($Root, [string]$Glyph)
  $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Button)
  foreach ($b in $Root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $cond)) {
    $n = $b.Current.Name
    if ($n -and $n -match [regex]::Escape($Glyph)) { return $b }
  }
  return $null
}

function Invoke-BackgroundClick {
  param([IntPtr]$TopHwnd, [double]$ScreenX, [double]$ScreenY)
  # locate the Chromium render child hwnd by full-descendant enumeration
  # (Chrome_RenderWidgetHostHWND nests under Chrome_WidgetWin_1, not a direct child)
  $child = [IntPtr]::Zero
  $hits = [WEnum2]::Find($TopHwnd, 'Chrome_RenderWidgetHostHWND')
  if ($hits.Count -gt 0) { $child = $hits[0] }
  if ($child -eq [IntPtr]::Zero) {
    $hits = [WEnum2]::Find($TopHwnd, 'Chrome_WidgetWin_1')
    if ($hits.Count -gt 0) { $child = $hits[$hits.Count - 1] }
  }
  if ($child -eq [IntPtr]::Zero) { throw "chromium child hwnd not found" }
  $pt = New-Object 'Win32Shot2+POINT'
  $pt.X = [int]$ScreenX; $pt.Y = [int]$ScreenY
  [void][Win32Shot2]::ScreenToClient($child, [ref]$pt)
  $lp = [IntPtr](($pt.Y -shl 16) -bor ($pt.X -band 0xFFFF))
  $WM_LBUTTONDOWN = 0x0201; $WM_LBUTTONUP = 0x0202; $MK_LBUTTON = 0x0001
  [void][Win32Shot2]::PostMessage($child, $WM_LBUTTONDOWN, [IntPtr]$MK_LBUTTON, $lp)
  Start-Sleep -Milliseconds 60
  [void][Win32Shot2]::PostMessage($child, $WM_LBUTTONUP, [IntPtr]::Zero, $lp)
  return "child=$child at $($pt.X),$($pt.Y)"
}

# 1) start demo
$p = Start-Process -FilePath 'C:\jmail-demo\Jmail.exe' -ArgumentList '--data-dir=C:\jmail-demo\data' -PassThru
Write-Output "DEMO_PID: $($p.Id)"
Start-Sleep -Seconds 15
try {
  $proc = Get-Process -Id $p.Id -ErrorAction Stop
  $hwnd = $proc.MainWindowHandle
  if ($hwnd -eq [IntPtr]::Zero) { throw "no hwnd" }
  [void][Win32Shot2]::ShowWindow($hwnd, 3)   # maximize
  Start-Sleep -Seconds 3

  # 2) UIA: find the first thread row element (welcome mail subject) with lazy-tree retry
  $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
  $rowEl = $null
  for ($attempt = 1; $attempt -le 5 -and -not $rowEl; $attempt++) {
    Start-Sleep -Seconds 3
    $q = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NameProperty, '欢迎使用 Jmail——快速上手指南')
    $rowEl = $root.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $q)
    if (-not $rowEl) {
      # fallback: substring search across any element name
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
  $clickInfo = Invoke-BackgroundClick -TopHwnd $hwnd -ScreenX $cx -ScreenY $cy
  Write-Output "BG_CLICK: $clickInfo"
  Start-Sleep -Seconds 3

  # 3) LIGHT shot (with open reading pane)
  $dim = Save-WindowShot -Hwnd $hwnd -Path 'C:\jmail-demo\shot-light.png'
  Write-Output "LIGHT_SHOT: $dim"

  # 4) UIA theme toggle x2: persisted localStorage (App.tsx L219) may start us dark,
  #    so first toggle to LIGHT, shoot light, then toggle to DARK and shoot dark.
  function Get-ThemeButton {
    param($Root, $Moon, $Sun)
    $b = Find-ButtonByName -Root $Root -Glyph $Moon
    if (-not $b) { $b = Find-ButtonByName -Root $Root -Glyph $Sun }
    return $b
  }
  $moon = [char]0x263E; $sun = [char]0x2600
  $cur = Get-ThemeButton -Root $root -Moon $moon -Sun $sun
  if (-not $cur) { throw "theme button not found" }
  Write-Output "THEME_BEFORE: '$($cur.Current.Name)'"
  # toggle #1 -> (whatever persisted) flips; verify resulting glyph to know state
  ($cur.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)).Invoke()
  Start-Sleep -Seconds 5
  $after1 = Get-ThemeButton -Root $root -Moon $moon -Sun $sun
  Write-Output "THEME_AFTER_TOGGLE1: '$($after1.Current.Name)'"
  # ensure LIGHT state: sun glyph means dark -> toggle again
  if ($after1.Current.Name.Trim() -eq $sun) {
    ($after1.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)).Invoke()
    Start-Sleep -Seconds 5
    Write-Output "EXTRA_TOGGLE_TO_LIGHT"
  }
  $dimL = Save-WindowShot -Hwnd $hwnd -Path 'C:\jmail-demo\shot-light.png'
  Write-Output "LIGHT_SHOT_REAL: $dimL"
  # toggle #2 -> DARK
  $cur2 = Get-ThemeButton -Root $root -Moon $moon -Sun $sun
  ($cur2.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)).Invoke()
  Start-Sleep -Seconds 5
  $after2 = Get-ThemeButton -Root $root -Moon $moon -Sun $sun
  Write-Output "THEME_AFTER_TOGGLE2: '$($after2.Current.Name)'"
  if ($after2.Current.Name.Trim() -ne $sun) {
    # still not dark (moon means light) -> toggle once more
    ($after2.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)).Invoke()
    Start-Sleep -Seconds 5
    Write-Output "EXTRA_TOGGLE_TO_DARK"
  }

  # 5) DARK shot
  $dim2 = Save-WindowShot -Hwnd $hwnd -Path 'C:\jmail-demo\shot-dark.png'
  Write-Output "DARK_SHOT: $dim2"
}
finally {
  Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
  Start-Sleep -Seconds 1
  Write-Output "DEMO_STOPPED"
}
