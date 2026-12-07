# w27-shot.ps1 — Jmail demo 后台 PrintWindow 截图（复用 m1w20 配方）
# 用法: w27-shot.ps1 -Path <png 路径> [-Maximize]
param([string]$Path = 'C:\jmail-selftest\evidence\v5\shot.png', [switch]$Maximize)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class Win32ShotW27 {
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hwnd, IntPtr hdc, uint flags);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hwnd, int cmd);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out RECT r);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L; public int T; public int R; public int B; }
}
"@
$demo = Get-Process -Name Jmail -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq 'C:\jmail-demo\Jmail.exe' } | Select-Object -First 1
if (-not $demo) { throw 'demo instance not running' }
$hwnd = $demo.MainWindowHandle
if ($hwnd -eq [IntPtr]::Zero) { throw 'no main window handle' }
if ($Maximize) { [void][Win32ShotW27]::ShowWindow($hwnd, 3); Start-Sleep -Seconds 2 }
$r = New-Object 'Win32ShotW27+RECT'
[void][Win32ShotW27]::GetWindowRect($hwnd, [ref]$r)
$w = $r.R - $r.L; $h = $r.B - $r.T
if ($w -le 0 -or $h -le 0) { throw "bad rect ${w}x${h}" }
$bmp = New-Object System.Drawing.Bitmap($w, $h)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$hdc = $g.GetHdc()
$ok = [Win32ShotW27]::PrintWindow($hwnd, $hdc, 2)
$g.ReleaseHdc($hdc); $g.Dispose()
$dir = Split-Path $Path -Parent
if (-not (Test-Path $dir)) { New-Item -ItemType Directory -Force -Path $dir | Out-Null }
$bmp.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png)
$bmp.Dispose()
"SHOT: $Path ${w}x${h} ok=$ok pid=$($demo.Id)"
