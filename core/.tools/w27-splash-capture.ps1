# w27-splash-capture.ps1 — Jmail 启动 splash 连拍（PrintWindow 250ms 间隔，检测白帧）
param([string]$Dir = 'C:\jmail-selftest\evidence\v5\splash', [int]$Frames = 40)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class Win32SplashW27 {
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hwnd, IntPtr hdc, uint flags);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out RECT r);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L; public int T; public int R; public int B; }
}
"@
New-Item -ItemType Directory -Force -Path $Dir | Out-Null
# 等进程出现
$demo = $null
for ($i = 0; $i -lt 100 -and -not $demo; $i++) {
  Start-Sleep -Milliseconds 100
  $demo = Get-Process -Name Jmail -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq 'C:\jmail-demo\Jmail.exe' } | Select-Object -First 1
}
if (-not $demo) { throw 'Jmail process not found' }
"PID: $($demo.Id)"
$sw = [System.Diagnostics.Stopwatch]::StartNew()
for ($i = 1; $i -le $Frames; $i++) {
  $demo.Refresh()
  $hwnd = $demo.MainWindowHandle
  if ($hwnd -eq [IntPtr]::Zero) { Start-Sleep -Milliseconds 250; continue }
  $r = New-Object 'Win32SplashW27+RECT'
  [void][Win32SplashW27]::GetWindowRect($hwnd, [ref]$r)
  $w = $r.R - $r.L; $h = $r.B - $r.T
  if ($w -le 0 -or $h -le 0) { Start-Sleep -Milliseconds 250; continue }
  $bmp = New-Object System.Drawing.Bitmap($w, $h)
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $hdc = $g.GetHdc()
  $ok = [Win32SplashW27]::PrintWindow($hwnd, $hdc, 2)
  $g.ReleaseHdc($hdc); $g.Dispose()
  $bmp.Save("$Dir\frame-$i.png", [System.Drawing.Imaging.ImageFormat]::Png)
  $bmp.Dispose()
  Start-Sleep -Milliseconds 250
}
"CAPTURED: $((Get-ChildItem $Dir -Filter 'frame-*.png').Count) frames"
