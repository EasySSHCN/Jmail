# m1w20-anim.ps1 - Animated WebP real-interaction frame capture (XDownload-style demo)
# Preconditions: desktop idle >= 120s (abort otherwise). Frames captured via PrintWindow
# during scripted UIA/PostMessage operations (open mail, switch folder, switch theme).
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
public class AnimWin {
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hwnd, IntPtr hdc, uint flags);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hwnd, int cmd);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hwnd, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr wparam, IntPtr lparam);
  [DllImport("user32.dll")] public static extern bool ScreenToClient(IntPtr hwnd, ref POINT p);
  [DllImport("user32.dll")] public static extern bool GetLastInputInfo(ref LASTINPUTINFO plii);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L; public int T; public int R; public int B; }
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X; public int Y; }
  [StructLayout(LayoutKind.Sequential)] public struct LASTINPUTINFO { public uint cbSize; public uint dwTime; }
  public static uint IdleSeconds() {
    LASTINPUTINFO li = new LASTINPUTINFO(); li.cbSize = (uint)Marshal.SizeOf(li);
    if (!GetLastInputInfo(ref li)) return uint.MaxValue;
    uint delta = (uint)Environment.TickCount - li.dwTime;
    return delta / 1000;
  }
}
public class AnimEnum {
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

function Test-Idle {
  param([uint32]$MinSeconds)
  $idle = [AnimWin]::IdleSeconds()
  Write-Host "IDLE: $idle s (need >= $MinSeconds)"
  return ($idle -ge $MinSeconds)
}

function Save-Frame {
  param([IntPtr]$Hwnd, [string]$Path)
  $r = New-Object 'AnimWin+RECT'
  [void][AnimWin]::GetWindowRect($Hwnd, [ref]$r)
  $w = $r.R - $r.L; $h = $r.B - $r.T
  $bmp = New-Object System.Drawing.Bitmap($w, $h)
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $hdc = $g.GetHdc()
  [void][AnimWin]::PrintWindow($Hwnd, $hdc, 2)
  $g.ReleaseHdc($hdc); $g.Dispose()
  $bmp.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png)
  $bmp.Dispose()
  Write-Host "FRAME: $Path ${w}x${h}"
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

function Invoke-UiButton {
  param($Element, [string]$Label)
  ($Element.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)).Invoke()
  Write-Host "UIA_INVOKE: $Label"
  Start-Sleep -Milliseconds 900
}

function Invoke-BackgroundClick {
  param([IntPtr]$TopHwnd, [double]$ScreenX, [double]$ScreenY)
  $child = [IntPtr]::Zero
  $hits = [AnimEnum]::Find($TopHwnd, 'Chrome_RenderWidgetHostHWND')
  if ($hits.Count -gt 0) { $child = $hits[0] }
  if ($child -eq [IntPtr]::Zero) {
    $hits = [AnimEnum]::Find($TopHwnd, 'Chrome_WidgetWin_1')
    if ($hits.Count -gt 0) { $child = $hits[$hits.Count - 1] }
  }
  if ($child -eq [IntPtr]::Zero) { throw "chromium child hwnd not found" }
  $pt = New-Object 'AnimWin+POINT'
  $pt.X = [int]$ScreenX; $pt.Y = [int]$ScreenY
  [void][AnimWin]::ScreenToClient($child, [ref]$pt)
  $lp = [IntPtr](($pt.Y -shl 16) -bor ($pt.X -band 0xFFFF))
  [void][AnimWin]::PostMessage($child, 0x0201, [IntPtr]0x0001, $lp)
  Start-Sleep -Milliseconds 60
  [void][AnimWin]::PostMessage($child, 0x0202, [IntPtr]::Zero, $lp)
  Write-Host "BG_CLICK: $([int]$ScreenX),$([int]$ScreenY)"
}

function Find-RowAndClick {
  param([IntPtr]$Hwnd, $Root, [string]$Needle, [switch]$SidebarScope)
  $all = $Root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
  $rowEl = $null
  $r = New-Object 'AnimWin+RECT'
  [void][AnimWin]::GetWindowRect($Hwnd, [ref]$r)
  $winW = $r.R - $r.L
  foreach ($e in $all) {
    $n = $e.Current.Name
    if (-not $n -or -not $n.Contains($Needle)) { continue }
    $rect = $e.Current.BoundingRectangle
    if ($SidebarScope) {
      # sidebar folder rows: narrow elements inside the left pane
      if ($rect.Width -le 0 -or $rect.Width -gt 400 -or $rect.X -gt $r.L + 450) { continue }
    }
    $rowEl = $e; break
  }
  if (-not $rowEl) { throw "element not found: $Needle" }
  $rect = $rowEl.Current.BoundingRectangle
  Invoke-BackgroundClick -TopHwnd $Hwnd -ScreenX ($rect.X + $rect.Width / 2) -ScreenY ($rect.Y + $rect.Height / 2)
}

# ── 0) desktop idle gate ────────────────────────────────────────
if (-not (Test-Idle 120)) { Write-Output "ANIM_SKIPPED_IDLE"; exit 0 }

# ── 1) start demo + layout ─────────────────────────────────────
New-Item -ItemType Directory -Force -Path 'C:\jmail-demo\frames\light', 'C:\jmail-demo\frames\dark' | Out-Null
$p = Start-Process -FilePath 'C:\jmail-demo\Jmail.exe' -ArgumentList '--data-dir=C:\jmail-demo\data' -PassThru
Write-Output "DEMO_PID: $($p.Id)"
Start-Sleep -Seconds 15
$hwnd = [IntPtr]::Zero
$ok = $false
try {
  $proc = Get-Process -Id $p.Id
  $hwnd = $proc.MainWindowHandle
  if ($hwnd -eq [IntPtr]::Zero) { throw "no hwnd" }
  # W20 v196 (YG): window exactly 1161x778 physical pixels, centered on screen.
  $wa = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea
  $tw = 1161; $th = 778
  if ($tw -gt $wa.Width - 8 -or $th -gt $wa.Height - 8) { throw "screen smaller than 1161x778" }
  $tx = [int]($wa.X + ($wa.Width - $tw) / 2); $ty = [int]($wa.Y + ($wa.Height - $th) / 2)
  $TOPMOST = [IntPtr](-1)
  [void][AnimWin]::SetWindowPos($hwnd, $TOPMOST, $tx, $ty, $tw, $th, 0x0004)
  Start-Sleep -Seconds 3
  [void][AnimWin]::SetWindowPos($hwnd, $TOPMOST, $tx, $ty, ($tw - 3), $th, 0x0004)
  Start-Sleep -Milliseconds 400
  [void][AnimWin]::SetWindowPos($hwnd, $TOPMOST, $tx, $ty, $tw, $th, 0x0004)
  Start-Sleep -Seconds 8
  Write-Output "WINDOW: ${tw}x${th} @($tx,$ty)"
  $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)

  # win-controls in-bounds check (close button must sit inside the 1161-wide window)
  $closeBtn = $null
  for ($i = 1; $i -le 5 -and -not $closeBtn; $i++) {
    Start-Sleep -Seconds 3
    $closeBtn = Find-ButtonByName -Root $root -Needle ([string][char]0x5173 + [string][char]0x95ED)  # 关闭
  }
  if (-not $closeBtn) { throw "close button not found in UIA tree" }
  $r2 = New-Object 'AnimWin+RECT'
  [void][AnimWin]::GetWindowRect($hwnd, [ref]$r2)
  $cr = $closeBtn.Current.BoundingRectangle
  Write-Output "CLOSE_RECT: $([int]$cr.X),$([int]$cr.Y) size=$([int]$cr.Width)x$([int]$cr.Height) WIN_RIGHT=$($r2.R)"
  if ($cr.X + $cr.Width -gt $r2.R - 2) { throw "CONTROLS_OUT_OF_BOUNDS: layout wider than 1161 window" }
  Write-Output "CONTROLS_IN_BOUNDS: OK"

  # UIA arm + mail row (retry)
  $rowEl = $null
  for ($i = 1; $i -le 5 -and -not $rowEl; $i++) {
    Start-Sleep -Seconds 3
    $q = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NameProperty, '欢迎使用 Jmail——快速上手指南')
    $rowEl = $root.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $q)
    if (-not $rowEl) {
      $all = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
      foreach ($e in $all) { $n = $e.Current.Name; if ($n -and $n.Contains('欢迎使用 Jmail')) { $rowEl = $e; break } }
    }
  }
  if (-not $rowEl) { throw "row not found" }

  $moon = [char]0x263E; $sun = [char]0x2600

  # ── capture plan: LIGHT sequence, then DARK sequence (same ops) ──
  $themes = @(
    @{ Dir = 'C:\jmail-demo\frames\light'; Name = 'light' },
    @{ Dir = 'C:\jmail-demo\frames\dark';  Name = 'dark' }
  )
  foreach ($t in $themes) {
    if (-not (Test-Idle 30)) { throw "ABORT: desktop no longer idle during $($t.Name) capture" }
    # ensure theme matches
    $tb = Find-ButtonByName -Root $root -Needle $moon
    if (-not $tb) { $tb = Find-ButtonByName -Root $root -Needle $sun }
    $isDark = ($tb.Current.Name.Trim() -eq $sun)
    $wantDark = ($t.Name -eq 'dark')
    if ($isDark -ne $wantDark) {
      ($tb.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)).Invoke()
      Start-Sleep -Seconds 2
      Write-Host "THEME_SET: $($t.Name)"
    }
    # reset to inbox (sidebar click)
    Find-RowAndClick -Hwnd $hwnd -Root $root -Needle ([string][char]0x6536 + [string][char]0x4EF6 + [string][char]0x7BB1) -SidebarScope
    Start-Sleep -Milliseconds 900
    Save-Frame -Hwnd $hwnd -Path (Join-Path $t.Dir 'f01.png')
    # open first mail
    Find-RowAndClick -Hwnd $hwnd -Root $root -Needle '欢迎使用 Jmail'
    Start-Sleep -Milliseconds 900
    Save-Frame -Hwnd $hwnd -Path (Join-Path $t.Dir 'f02.png')
    # open third mail (meeting invite)
    Find-RowAndClick -Hwnd $hwnd -Root $root -Needle '会议邀请'
    Start-Sleep -Milliseconds 900
    Save-Frame -Hwnd $hwnd -Path (Join-Path $t.Dir 'f03.png')
    # open second mail (product weekly)
    Find-RowAndClick -Hwnd $hwnd -Root $root -Needle '产品周报'
    Start-Sleep -Milliseconds 900
    Save-Frame -Hwnd $hwnd -Path (Join-Path $t.Dir 'f04.png')
    # switch to Drafts folder (empty list demo)
    Find-RowAndClick -Hwnd $hwnd -Root $root -Needle ([string][char]0x8349 + [string][char]0x7A3F + [string][char]0x7BB1) -SidebarScope
    Start-Sleep -Milliseconds 900
    Save-Frame -Hwnd $hwnd -Path (Join-Path $t.Dir 'f05.png')
    # back to inbox
    Find-RowAndClick -Hwnd $hwnd -Root $root -Needle ([string][char]0x6536 + [string][char]0x4EF6 + [string][char]0x7BB1) -SidebarScope
    Start-Sleep -Milliseconds 900
    Save-Frame -Hwnd $hwnd -Path (Join-Path $t.Dir 'f06.png')
    # reopen first mail for final state
    Find-RowAndClick -Hwnd $hwnd -Root $root -Needle '欢迎使用 Jmail'
    Start-Sleep -Milliseconds 900
    Save-Frame -Hwnd $hwnd -Path (Join-Path $t.Dir 'f07.png')
    Write-Host "SEQ_DONE: $($t.Name)"
  }
  $ok = $true
}
finally {
  if ($hwnd -ne [IntPtr]::Zero) {
    [void][AnimWin]::SetWindowPos($hwnd, [IntPtr](-2), 0, 0, 0, 0, 0x0003)
  }
  Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
  Start-Sleep -Seconds 1
  Write-Output "DEMO_STOPPED CAPTURE_OK=$ok"
}
