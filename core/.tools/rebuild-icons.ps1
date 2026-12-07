# rebuild-icons.ps1 - regenerate all exe icons from smooth logo-plate assets (no dashed border)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

$srcLight = 'B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\windows\src\src\assets\logo-plate-light.png'
$srcDark  = 'B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\windows\src\src\assets\logo-plate-dark.png'
$iconsDir = 'B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\windows\src-tauri\icons'

# taskbar/app icon uses LIGHT plate (red square white J) - matches YG-approved software look
$src = [System.Drawing.Bitmap]::FromFile($srcLight)
Write-Output ("source: $($src.Width)x$($src.Height) smooth plate")

# high-quality resample to each size (Lanczos)
$sizes = @(16, 24, 32, 48, 64, 128, 256, 512)
foreach ($sz in $sizes) {
  $bmp = New-Object System.Drawing.Bitmap($sz, $sz)
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
  $g.SmoothingMode = 'HighQuality'
  $g.PixelOffsetMode = 'HighQuality'
  $rect = New-Object System.Drawing.Rectangle(0, 0, $sz, $sz)
  $g.DrawImage($src, $rect)
  $g.Dispose()
  $out = Join-Path $iconsDir "rebuild-$sz.png"
  $bmp.Save($out, [System.Drawing.Imaging.ImageFormat]::Png)
  $bmp.Dispose()
  Write-Output ("  rebuild-$sz.png saved")
}
$src.Dispose()
Write-Output 'sizes done'
