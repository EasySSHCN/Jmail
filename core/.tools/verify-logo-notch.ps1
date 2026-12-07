# verify-logo-notch.ps1 —— 线上 LOGO 缺口形态验证（对比 preview/LOGO1.png 无缺口版）
$ErrorActionPreference = 'Continue'
Add-Type -AssemblyName System.Drawing
$tmp = "$env:TEMP\logo-notch"
New-Item -ItemType Directory -Path $tmp -Force | Out-Null

# ① 下载线上两版
foreach ($n in 'logo-light.png', 'logo-dark.png') {
  Invoke-WebRequest -Uri "https://jmail.cn/assets/$n" -OutFile "$tmp\$n" -TimeoutSec 15 -UseBasicParsing
}

# ② 基准：preview/LOGO1.png（无缺口正确版）
$base1 = 'B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\design\logo\preview\LOGO1.png'
$base2 = 'B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\design\logo\preview\LOGO2.png'

# 缺口检测函数：顶缘扫描——沿顶部 5% 高度横扫，统计不透明像素的 x 范围；
# 无缺口版顶缘不透明像素连续覆盖全宽（圆角除外）；有缺口版顶缘中央存在透明段。
function Test-TopNotch([System.Drawing.Bitmap]$img, [string]$label) {
  $h = $img.Height; $w = $img.Width
  $scanY = [int]($h * 0.04)          # 顶缘 4% 高度扫描线
  $gaps = [System.Collections.Generic.List[int]]::new()
  $inGap = $false; $gapStart = 0
  for ($x = 0; $x -lt $w; $x++) {
    $p = $img.GetPixel($x, $scanY)
    $transparent = ($p.A -lt 40)
    if ($transparent -and -not $inGap) { $inGap = $true; $gapStart = $x }
    elseif (-not $transparent -and $inGap) {
      $inGap = $false
      if (($x - $gapStart) -gt ($w * 0.03)) { $gaps.Add($gapStart); $gaps.Add($x) }  # 忽略圆角小间隙
    }
  }
  if ($inGap -and (($w - $gapStart) -gt ($w * 0.03))) { $gaps.Add($gapStart); $gaps.Add($w) }
  # 中央区（30%~70% 宽）是否有透明段 = 中央缺口特征
  $centerGap = $false
  foreach ($g in $gaps) { }
  for ($x = [int]($w * 0.30); $x -lt [int]($w * 0.70); $x++) {
    $p = $img.GetPixel($x, $scanY)
    if ($p.A -lt 40) { $centerGap = $true; break }
  }
  Write-Output ("  $label : 扫描线 y=$scanY 大间隙对=" + ($gaps.Count / 2) + " 中央缺口=" + $centerGap + " → " + $(if ($centerGap) { '⚠ 有缺口（M 切口形态）' } else { '✓ 无缺口（规整圆角方）' }))
}

Write-Output '=== 基准 preview 正确版 ==='
$b1 = [System.Drawing.Bitmap]::FromFile($base1)
Test-TopNotch $b1 'preview/LOGO1.png (红板白J 无缺口基准)'
$b1.Dispose()
$b2 = [System.Drawing.Bitmap]::FromFile($base2)
Test-TopNotch $b2 'preview/LOGO2.png (白板红J 无缺口基准)'
$b2.Dispose()

Write-Output '=== 线上版 ==='
foreach ($n in 'logo-light.png', 'logo-dark.png') {
  $img = [System.Drawing.Bitmap]::FromFile("$tmp\$n")
  Test-TopNotch $img "$n (线上)"
  $img.Dispose()
}

# ③ 侧面校验：线上版与 preview 版缩放到同尺寸后逐像素差异率（缩放抗锯齿容差 12%）
Write-Output '=== 同尺寸差异率（线上 vs preview 基准，≤12% 视为同源）==='
function Compare-Scaled([System.Drawing.Bitmap]$online, [System.Drawing.Bitmap]$base, [string]$label) {
  $sz = 64
  $o = [System.Drawing.Bitmap]::new($online, $sz, $sz)
  $b = [System.Drawing.Bitmap]::new($base, $sz, $sz)
  $diff = 0; $tot = 0
  for ($y = 0; $y -lt $sz; $y++) { for ($x = 0; $x -lt $sz; $x++) {
    $po = $o.GetPixel($x, $y); $pb = $b.GetPixel($x, $y)
    $d = [math]::Abs($po.R - $pb.R) + [math]::Abs($po.G - $pb.G) + [math]::Abs($po.B - $pb.B)
    $tot++
    if ($d -gt 90) { $diff++ }
  }}
  Write-Output ("  $label : 差异像素 " + [math]::Round($diff * 100 / $tot, 1) + "%")
  $o.Dispose(); $b.Dispose()
}
$ol = [System.Drawing.Bitmap]::FromFile("$tmp\logo-light.png")
$b1 = [System.Drawing.Bitmap]::FromFile($base1)
Compare-Scaled $ol $b1 'logo-light vs LOGO1'
$ol.Dispose(); $b1.Dispose()
$od = [System.Drawing.Bitmap]::FromFile("$tmp\logo-dark.png")
$b2 = [System.Drawing.Bitmap]::FromFile($base2)
Compare-Scaled $od $b2 'logo-dark vs LOGO2'
$od.Dispose(); $b2.Dispose()
