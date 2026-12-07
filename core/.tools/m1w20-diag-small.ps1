# diag: small-window layout + UIA names dump
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class WDiag {
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hwnd, IntPtr hdc, uint flags);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hwnd, int cmd);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hwnd, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L; public int T; public int R; public int B; }
}
"@
$p = Start-Process -FilePath 'C:\jmail-demo\Jmail.exe' -ArgumentList '--data-dir=C:\jmail-demo\data' -PassThru
Start-Sleep -Seconds 15
$proc = Get-Process -Id $p.Id
$hwnd = $proc.MainWindowHandle
[void][WDiag]::ShowWindow($hwnd, 1)
Start-Sleep -Seconds 1
[void][WDiag]::SetWindowPos($hwnd, [IntPtr]::Zero, 10, 10, 2113, 1416, 0x0004)
Start-Sleep -Seconds 3
$r = New-Object 'WDiag+RECT'
[void][WDiag]::GetWindowRect($hwnd, [ref]$r)
$w = $r.R - $r.L; $h = $r.B - $r.T
$bmp = New-Object System.Drawing.Bitmap($w, $h)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$hdc = $g.GetHdc()
[void][WDiag]::PrintWindow($hwnd, $hdc, 2)
$g.ReleaseHdc($hdc); $g.Dispose()
$bmp.Save('C:\jmail-demo\debug-small.png', [System.Drawing.Imaging.ImageFormat]::Png)
$bmp.Dispose()
Write-Output "SHOT: ${w}x${h}"
$root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
$all = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
$i = 0
foreach ($e in $all) {
  $n = $e.Current.Name
  if ($n -and $n.Length -gt 0) {
    Write-Output ("UIA[" + $e.Current.ControlType.ProgrammaticName + "] " + $n.Substring(0, [math]::Min(60, $n.Length)))
    $i++
    if ($i -ge 40) { break }
  }
}
Write-Output "TOTAL_NAMED: $i"
Stop-Process -Id $p.Id -Force
Write-Output "STOPPED"
