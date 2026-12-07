# verify-splash-v3.ps1 - quick check: does 7A0DA640 build contain splash fix? (launch demo, burst-capture splash period)
$ErrorActionPreference = 'Continue'
Add-Type -AssemblyName System.Drawing
Add-Type -Namespace W32 -Name UInput -MemberDefinition @"
[DllImport("user32.dll")] public static extern bool GetLastInputInfo(ref LASTINPUTINFO plii);
public struct LASTINPUTINFO { public uint cbSize; public uint dwTime; }
"@
function Get-IdleSeconds {
  $lii = New-Object W32.UInput+LASTINPUTINFO
  $lii.cbSize = [System.Runtime.InteropServices.Marshal]::SizeOf($lii)
  [W32.UInput]::GetLastInputInfo([ref]$lii) | Out-Null
  return [int](([System.Environment]::TickCount - $lii.dwTime) / 1000)
}

# gate: wait for idle >= 110s
Write-Output '=== waiting idle >=110s ==='
$deadline = (Get-Date).AddMinutes(8)
while ((Get-Date) -lt $deadline) {
  $idle = Get-IdleSeconds
  Write-Output ("idle={0}s" -f $idle)
  if ($idle -ge 110) { break }
  Start-Sleep -Seconds 12
}
if ($idle -lt 110) { Write-Output 'SKIP_IDLE'; exit 1 }

# launch demo instance fresh (kill old first)
Get-Process -Name 'Jmail' -ErrorAction SilentlyContinue | Where-Object { $_.Path -like 'C:\jmail-demo*' } | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep 1
$t0 = [System.Diagnostics.Stopwatch]::StartNew()
Start-Process -FilePath 'C:\jmail-demo\Jmail.exe' -ArgumentList '--data-dir=C:\jmail-demo\data' -WorkingDirectory 'C:\jmail-demo'

# burst capture every 400ms for 8s
$outDir = 'C:\jmail-selftest\evidence\splash-v3'
New-Item -ItemType Directory -Path $outDir -Force | Out-Null
$frames = @()
while ($t0.Elapsed.TotalSeconds -lt 8) {
  $n = 'C:\jmail-selftest\evidence\splash-v3\f{0:d2}.png' -f [int]($t0.Elapsed.TotalMilliseconds / 400)
  Add-Type -AssemblyName System.Windows.Forms
  $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $bmp = New-Object System.Drawing.Bitmap($b.Width, $b.Height)
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen(0, 0, 0, 0, $b.Size)
  $g.Dispose()
  $bmp.Save($n, [System.Drawing.Imaging.ImageFormat]::Png)
  $bmp.Dispose()
  $frames += $n
  Start-Sleep -Milliseconds 380
}
Write-Output ("frames captured: " + $frames.Count)

# analyze: white ratio per frame (sample grid)
Write-Output '=== per-frame white ratio ==='
foreach ($f in $frames) {
  $img = [System.Drawing.Bitmap]::FromFile($f)
  $white = 0; $tot = 0
  for ($y = 0; $y -lt $img.Height; $y += 12) { for ($x = 0; $x -lt $img.Width; $x += 12) {
    $p = $img.GetPixel($x, $y); $tot++
    if ($p.R -gt 240 -and $p.G -gt 240 -and $p.B -gt 240) { $white++ }
  }}
  $pct = [math]::Round($white * 100 / $tot, 1)
  Write-Output ("  " + (Split-Path $f -Leaf) + " white=" + $pct + "%")
  $img.Dispose()
}
Write-Output 'DONE (frames kept for read_image inspection)'
