# build-ico.ps1 - pack rebuild PNGs into multi-size icon.ico + replace icons dir
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$iconsDir = 'B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\windows\src-tauri\icons'

# 1) replace standard pngs
foreach ($sz in 16, 24, 32, 48, 64, 128, 256, 512) {
  Copy-Item "$iconsDir\rebuild-$sz.png" "$iconsDir\$sz.png" -Force -ErrorAction SilentlyContinue
}
Copy-Item "$iconsDir\rebuild-128.png" "$iconsDir\128x128.png" -Force
Copy-Item "$iconsDir\rebuild-256.png" "$iconsDir\128x128@2x.png" -Force
Copy-Item "$iconsDir\rebuild-512.png" "$iconsDir\icon.png" -Force
# square logo variants (tauri msix)
foreach ($sz in 30, 44, 71, 89, 107, 142, 150, 284, 310) {
  $src = [System.Drawing.Bitmap]::FromFile("$iconsDir\rebuild-256.png")
  $bmp = New-Object System.Drawing.Bitmap($sz, $sz)
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
  $g.DrawImage($src, (New-Object System.Drawing.Rectangle(0, 0, $sz, $sz)))
  $g.Dispose(); $src.Dispose()
  $bmp.Save("$iconsDir\Square${sz}x${sz}Logo.png", [System.Drawing.Imaging.ImageFormat]::Png)
  $bmp.Dispose()
}
$src2 = [System.Drawing.Bitmap]::FromFile("$iconsDir\rebuild-50.png")
if (-not $src2) {
  # 50 not generated, resize from 48
  $src48 = [System.Drawing.Bitmap]::FromFile("$iconsDir\rebuild-48.png")
  $bmp50 = New-Object System.Drawing.Bitmap(50, 50)
  $g50 = [System.Drawing.Graphics]::FromImage($bmp50)
  $g50.InterpolationMode = 'HighQualityBicubic'
  $g50.DrawImage($src48, (New-Object System.Drawing.Rectangle(0, 0, 50, 50)))
  $g50.Dispose(); $src48.Dispose()
  $bmp50.Save("$iconsDir\StoreLogo.png", [System.Drawing.Imaging.ImageFormat]::Png)
  $bmp50.Dispose()
}
Write-Output 'icons replaced'

# 2) build multi-size icon.ico via ICO binary format (PIL-free pure powershell)
# ICO header: 6 bytes (reserved=0, type=1, count=N), then N*16-byte entries, then image data
$sizes = @(16, 32, 48, 256)
$images = @()
foreach ($sz in $sizes) {
  $srcF = "$iconsDir\rebuild-$sz.png"
  $ms = New-Object System.IO.MemoryStream
  [System.Drawing.Bitmap]::FromFile($srcF).Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
  $images += ,@($ms.ToArray(), $sz)
  $ms.Dispose()
}

$count = $images.Count
$headerSize = 6 + $count * 16
$dataOffset = $headerSize
$entries = New-Object System.Collections.Generic.List[byte]
$imageBlobs = New-Object System.Collections.Generic.List[byte[]]

foreach ($img in $images) {
  $png = $img[0]; $sz = $img[1]
  $entry = New-Object byte[] 16
  $entry[0] = if ($sz -ge 256) { 0 } else { $sz }
  $entry[1] = if ($sz -ge 256) { 0 } else { $sz }
  $entry[2] = 0; $entry[3] = 0
  $entry[4] = 1; $entry[5] = 0
  $bytes = [BitConverter]::GetBytes([uint16]$png.Length)
  $entry[6] = $bytes[0]; $entry[7] = $bytes[1]
  $off = [BitConverter]::GetBytes([uint32]0)  # placeholder, fix offsets after
  $entry[8] = $off[0]; $entry[9] = $off[1]; $entry[10] = $off[2]; $entry[11] = $off[3]
  $entries.Add([byte[]]$entry)
  $imageBlobs.Add([byte[]]$png)
}

# compute offsets
$dataStart = 6 + $count * 16
$offsets = @()
$cur = $dataStart
foreach ($png in $imageBlobs) { $offsets += $cur; $cur += $png.Length }

# rebuild entries with correct offsets
$icoStream = New-Object System.IO.MemoryStream
$bw = New-Object System.IO.BinaryWriter($icoStream)
$bw.Write([uint16]0); $bw.Write([uint16]1); $bw.Write([uint16]$count)
for ($i = 0; $i -lt $count; $i++) {
  $sz = $sizes[$i]
  $bw.Write([byte]$(if ($sz -ge 256) { 0 } else { $sz }))
  $bw.Write([byte]$(if ($sz -ge 256) { 0 } else { $sz }))
  $bw.Write([byte]0); $bw.Write([byte]0)
  $bw.Write([uint16]1); $bw.Write([uint16]32)
  $off = [BitConverter]::GetBytes([uint32]$offsets[$i])
  $bw.Write($off)
  $bw.Write([uint32]$imageBlobs[$i].Length)
}
foreach ($png in $imageBlobs) { $bw.Write($png) }
$bw.Flush()

$icoPath = "$iconsDir\icon.ico"
[System.IO.File]::WriteAllBytes($icoPath, $icoStream.ToArray())
Write-Output ("icon.ico written: " + $icoStream.Length + " B")
$bw.Dispose(); $icoStream.Dispose()
Write-Output 'ico build done'
