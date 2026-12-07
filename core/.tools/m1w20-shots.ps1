# m1w20-shots.ps1 - Jmail demo instance light/dark screenshots (PrintWindow, zero foreground steal)
# R-20261204-055. Usage: pwsh -File m1w20-shots.ps1
# Flow: start demo (webview2 CDP port 9223) -> wait -> maximize -> light shot
#       -> CDP click theme button (real setTheme path) -> dark shot -> kill demo
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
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

$demoExe = 'C:\jmail-demo\Jmail.exe'
$outLight = 'C:\jmail-demo\shot-light.png'
$outDark  = 'C:\jmail-demo\shot-dark.png'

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

function Send-Cdp {
  param([System.Net.WebSockets.WebSocket]$Ws, [int]$Id, [string]$Expr)
  $msg = @{ id = $Id; method = 'Runtime.evaluate'; params = @{ expression = $Expr; returnByValue = $true; awaitPromise = $false } } | ConvertTo-Json -Depth 6 -Compress
  $bytes = [System.Text.Encoding]::UTF8.GetBytes($msg)
  $seg = [ArraySegment[byte]]::new($bytes)
  $Ws.SendAsync($seg, [System.Net.WebSockets.WebSocketMessageType]::Text, $true, [TimeSpan]::FromSeconds(15)).GetAwaiter().GetResult() | Out-Null
  $buf = New-Object byte[] 2097152
  $ms = New-Object System.IO.MemoryStream
  while ($true) {
    $seg2 = [ArraySegment[byte]]::new($buf)
    $res = $Ws.ReceiveAsync($seg2, [TimeSpan]::FromSeconds(15)).GetAwaiter().GetResult()
    $ms.Write($buf, 0, $res.Count)
    if ($res.EndOfMessage) { break }
  }
  return [System.Text.Encoding]::UTF8.GetString($ms.ToArray())
}

# 1) start demo with CDP port
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--remote-debugging-port=9223'
$p = Start-Process -FilePath $demoExe -ArgumentList '--data-dir=C:\jmail-demo\data' -PassThru
Write-Output "DEMO_PID: $($p.Id)"
Start-Sleep -Seconds 15

try {
  $proc = Get-Process -Id $p.Id -ErrorAction Stop
  $hwnd = $proc.MainWindowHandle
  if ($hwnd -eq [IntPtr]::Zero) { throw "no main window handle for pid $($p.Id)" }
  Write-Output "HWND: $hwnd TITLE: '$($proc.MainWindowTitle)'"

  # 2) maximize + settle
  [void][Win32Shot]::ShowWindow($hwnd, 3)   # SW_MAXIMIZE
  Start-Sleep -Seconds 3

  # 3) light shot
  $dim = Save-WindowShot -Hwnd $hwnd -Path $outLight
  Write-Output "LIGHT_SHOT: $outLight $dim"

  # 4) CDP: click theme button (real setTheme path; store.ts never reads localStorage on boot)
  $targets = Invoke-RestMethod -Uri 'http://127.0.0.1:9223/json' -TimeoutSec 10
  $page = $targets | Where-Object { $_.type -eq 'page' -and $_.webSocketDebuggerUrl } | Select-Object -First 1
  if (-not $page) { throw "no CDP page target" }
  Write-Output "CDP_TARGET: $($page.url)"
  $ws = [System.Net.WebSockets.ClientWebSocket]::new()
  $ws.ConnectAsync([Uri]$page.webSocketDebuggerUrl, [Threading.CancellationToken]::None).GetAwaiter().GetResult()

  $clickExpr = "(() => { const b = Array.from(document.querySelectorAll('button')).find(x => { const t = (x.textContent || '').trim(); return t === '\u263e' || t === '\u2600'; }); if (b) { b.click(); return 'CLICKED'; } return 'NOT_FOUND'; })()"
  $r1 = Send-Cdp -Ws $ws -Id 1 -Expr $clickExpr
  Write-Output "CDP_CLICK: $r1"
  Start-Sleep -Seconds 1
  $r2 = Send-Cdp -Ws $ws -Id 2 -Expr "document.documentElement.dataset.theme || 'unset'"
  Write-Output "CDP_THEME: $r2"
  Start-Sleep -Seconds 4   # let react re-render + fonts settle

  # 5) dark shot
  $dim2 = Save-WindowShot -Hwnd $hwnd -Path $outDark
  Write-Output "DARK_SHOT: $outDark $dim2"
  $ws.Dispose()
}
finally {
  Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
  Start-Sleep -Seconds 1
  Write-Output "DEMO_STOPPED"
}
