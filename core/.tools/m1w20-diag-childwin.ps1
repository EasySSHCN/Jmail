# diag child window classes of demo instance (one-shot)
$ErrorActionPreference = 'Stop'
$p = Start-Process -FilePath 'C:\jmail-demo\Jmail.exe' -ArgumentList '--data-dir=C:\jmail-demo\data' -PassThru
Start-Sleep -Seconds 12
$proc = Get-Process -Id $p.Id
$hwnd = $proc.MainWindowHandle
Write-Output "TOP: $hwnd"
Add-Type @"
using System;
using System.Text;
using System.Runtime.InteropServices;
using System.Collections.Generic;
public class WEnum {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr p, EnumProc f, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Auto)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L; public int T; public int R; public int B; }
  public static List<string> Dump(IntPtr top) {
    var list = new List<string>();
    EnumChildWindows(top, (h, l) => {
      var sb = new StringBuilder(256);
      GetClassName(h, sb, 256);
      RECT r; GetWindowRect(h, out r);
      list.Add(h + " cls=" + sb.ToString() + " rect=" + r.L + "," + r.T + "," + r.R + "," + r.B);
      return true;
    }, IntPtr.Zero);
    return list;
  }
}
"@
[WEnum]::Dump($hwnd) | ForEach-Object { Write-Output $_ }
Stop-Process -Id $p.Id -Force
Write-Output "STOPPED"
