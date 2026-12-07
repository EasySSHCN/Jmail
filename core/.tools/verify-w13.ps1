# verify-w13.ps1 —— W13 终版校验（图标形态 + 前端 ref 修复编译产物）
$ErrorActionPreference = 'Continue'
$exe = 'B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\windows\src-tauri\target\release\Jmail.exe'

Add-Type -AssemblyName System.Drawing
$ico = [System.Drawing.Icon]::ExtractAssociatedIcon($exe)
$bmp = $ico.ToBitmap()
$red = 0; $total = 0
for ($y = 0; $y -lt $bmp.Height; $y++) {
  for ($x = 0; $x -lt $bmp.Width; $x++) {
    $p = $bmp.GetPixel($x, $y); $total++
    if ($p.A -ge 50 -and $p.R -gt 150 -and $p.G -lt 130) { $red++ }
  }
}
Write-Output ("任务栏图标红占比: " + [math]::Round($red * 100 / $total, 1) + "%（红板白 J 判定线 >45%）")
$bmp.Dispose(); $ico.Dispose()

$distDir = 'B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\windows\src\dist\assets'
$joined = ''
Get-ChildItem $distDir -Filter '*.js' | ForEach-Object {
  $joined += [System.IO.File]::ReadAllText($_.FullName, [System.Text.Encoding]::UTF8)
}
$refHit = [regex]::Matches($joined, 'list-scroll').Count
Write-Output ("dist JS 中 list-scroll 出现: " + $refHit + " 次")
$sha = (Get-FileHash $exe -Algorithm SHA256).Hash
Write-Output ("exe SHA256: " + $sha)
Write-Output ("exe 大小: " + [math]::Round((Get-Item $exe).Length / 1MB, 2) + " MB")
