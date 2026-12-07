# m1w20-shots-uia.ps1 - Jmail demo light/dark screenshots via PrintWindow + UIA theme toggle
# R-20261204-055. UIA InvokePattern clicks the TopBar theme button (no mouse, no foreground steal).
# Flow: find running demo -> maximize -> LIGHT shot -> UIA invoke theme button -> DARK shot -> kill demo
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class Win32Shot {
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hwnd, IntPtr hdc, uint flags);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hwnd, int cmd);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out RECT r);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L; public int T; public int R; public int B; }
}
"@

function Save-WindowShot {
  param([IntPtr]$Hwnd, [string]$Path)
  $r = New-Object 'Win32Shot+RECT'
  [void][Win32Shot]::GetWindowRect($Hwnd, [ref]$r)
  $w = $r.R - $r.L; $h = $r.B - $r.T
  if ($w -le 0 -or $h -le 0) { throw "bad window rect ${w}x${h}" }
  $bmp = New-Object System.Drawing.Bitmap($w, $h)
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $hdc = $g.GetHdc()
  $ok = [Win32Shot]::PrintWindow($Hwnd, $hdc, 2)   # PW_RENDERFULLCONTENT
  $g.ReleaseHdc($hdc); $g.Dispose()
  $bmp.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png)
  $bmp.Dispose()
  if (-not $ok) { Write-Output "WARN: PrintWindow returned false" }
  return "${w}x${h}"
}

# 1) find running demo instance by exe path
$demo = Get-Process -Name Jmail -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq 'C:\jmail-demo\Jmail.exe' } | Select-Object -First 1
if (-not $demo) { throw "demo instance (C:\jmail-demo\Jmail.exe) not running" }
Write-Output "DEMO_PID: $($demo.Id)"
$hwnd = $demo.MainWindowHandle
if ($hwnd -eq [IntPtr]::Zero) { throw "no main window handle" }
Write-Output "HWND: $hwnd"

# 2) maximize + settle
[void][Win32Shot]::ShowWindow($hwnd, 3)   # SW_MAXIMIZE
Start-Sleep -Seconds 3

# 3) LIGHT shot
$dim = Save-WindowShot -Hwnd $hwnd -Path 'C:\jmail-demo\shot-light.png'
Write-Output "LIGHT_SHOT: $dim"

# 4) UIA: find theme button (top bar, text glyph moon/sun) and invoke
$root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
$cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Button)
$moon = [char]0x263E   # DARK MOON
$sun  = [char]0x2600   # BLACK SUN

# WebView2 builds its UIA tree lazily on first WM_GETOBJECT; first query arms it,
# later queries see content. Retry up to 5 times with delay.
$target = $null
$names = @()
for ($attempt = 1; $attempt -le 5 -and -not $target; $attempt++) {
  Start-Sleep -Seconds 4
  $buttons = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $cond)
  $names = @()
  foreach ($b in $buttons) {
    $n = $b.Current.Name
    if (-not [string]::IsNullOrEmpty($n)) { $names += $n }
    if (-not $target -and ($n -match [regex]::Escape($moon) -or $n -match [regex]::Escape($sun))) { $target = $b }
  }
  Write-Output "UIA_TRY${attempt}: buttons=$($buttons.Count)"
}
Write-Output ("UIA_BUTTONS: " + ($names -join ' | '))
if (-not $target) { throw "theme button not found in UIA tree" }
Write-Output "UIA_TARGET: '$($target.Current.Name)'"
$inv = $target.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
$inv.Invoke()
Start-Sleep -Seconds 5   # react re-render + theme apply

# verify toggle happened: button glyph should flip
$target2 = $null
foreach ($b in $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $cond)) {
  $n = $b.Current.Name
  if (-not $target2 -and ($n -match [regex]::Escape($moon) -or $n -match [regex]::Escape($sun))) { $target2 = $b; break }
}
if ($target2) { Write-Output "UIA_AFTER: '$($target2.Current.Name)'" }

# 5) DARK shot
$dim2 = Save-WindowShot -Hwnd $hwnd -Path 'C:\jmail-demo\shot-dark.png'
Write-Output "DARK_SHOT: $dim2"

# 6) stop demo by pid
Stop-Process -Id $demo.Id -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 1
Write-Output "DEMO_STOPPED"
