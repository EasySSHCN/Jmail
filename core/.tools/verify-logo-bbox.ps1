# verify-logo-bbox.ps1 —— 包围盒法缺口重测（修正画布留白误判）
$ErrorActionPreference = 'Continue'
Add-Type -AssemblyName System.Drawing

function Test-NotchBBox([string]$path, [string]$label) {
  $img = [System.Drawing.Bitmap]::FromFile($path)
  $h = $img.Height; $w = $img.Width
  # ① 不透明像素包围盒
  $minX = $w; $maxX = 0; $minY = $h; $maxY = 0
  for ($y = 0; $y -lt $h; $y++) { for ($x = 0; $x -lt $w; $x++) {
    if ($img.GetPixel($x, $y).A -ge 40) {
      if ($x -lt $minX) { $minX = $x }
      if ($x -gt $maxX) { $maxX = $x }
      if ($y -lt $minY) { $minY = $y }
      if ($y -gt $maxY) { $maxY = $y }
    }
  }}
  $bw = $maxX - $minX + 1; $bh = $maxY - $minY + 1
  # ② 板顶扫描线 = 包围盒顶 + 3% 盒高（避开圆角弧线起点）
  $scanY = $minY + [int]($bh * 0.03)
  # ③ 板宽中央 25%~75% 找透明段（缺口特征）
  $centerGapStart = -1; $centerGapLen = 0
  $x0 = $minX + [int]($bw * 0.25); $x1 = $minX + [int]($bw * 0.75)
  for ($x = $x0; $x -le $x1; $x++) {
    $p = $img.GetPixel($x, $scanY)
    if ($p.A -lt 40) {
      if ($centerGapStart -lt 0) { $centerGapStart = $x }
      $centerGapLen++
    }
  }
  $verdict = if ($centerGapLen -gt ($bw * 0.05)) { "⚠ 有中央缺口（缺口宽 $centerGapLen px，起 x=$centerGapStart）" } else { "✓ 无中央缺口（板顶连续）" }
  Write-Output ("  $label : 画布 ${w}x${h} 包围盒(${bw}x${bh} @${minX},${minY}) 扫描y=$scanY → " + $verdict)
  $img.Dispose()
}

Write-Output '=== 基准 ==='
Test-NotchBBox 'B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\design\logo\preview\LOGO1.png' 'preview/LOGO1.png'
Test-NotchBBox 'B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\design\logo\preview\LOGO2.png' 'preview/LOGO2.png'
Write-Output '=== 线上版 ==='
$tmp = "$env:TEMP\logo-notch"
Test-NotchBBox "$tmp\logo-light.png" '线上 logo-light.png'
Test-NotchBBox "$tmp\logo-dark.png" '线上 logo-dark.png'
Write-Output '=== 软件端 ==='
Test-NotchBBox 'B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\windows\src\src\assets\logo-plate-light.png' '软件端 logo-plate-light.png'
Test-NotchBBox 'B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\windows\src\src\assets\logo-plate-dark.png' '软件端 logo-plate-dark.png'
Test-NotchBBox 'B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\windows\src-tauri\icons\128x128.png' '壳 icons/128x128.png'
