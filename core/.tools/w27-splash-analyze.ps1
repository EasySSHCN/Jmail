# w27-splash-analyze.ps1 - splash frames white ratio analysis (sampling grid 4px)
param([string]$Dir = 'C:\jmail-selftest\evidence\v5\splash')
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$results = @()
foreach ($f in (Get-ChildItem $Dir -Filter 'frame-*.png' | Sort-Object Name)) {
  $bmp = New-Object System.Drawing.Bitmap($f.FullName)
  $w = $bmp.Width; $h = $bmp.Height
  $white = 0; $total = 0
  for ($y = 0; $y -lt $h; $y += 4) {
    for ($x = 0; $x -lt $w; $x += 4) {
      $c = $bmp.GetPixel($x, $y)
      $total++
      if ($c.R -ge 245 -and $c.G -ge 245 -and $c.B -ge 245) { $white++ }
    }
  }
  $ratio = if ($total -gt 0) { [math]::Round($white / $total, 4) } else { 1 }
  $results += [pscustomobject]@{ frame = $f.Name; ratio = $ratio }
  $bmp.Dispose()
}
$max = ($results | Measure-Object -Property ratio -Maximum).Maximum
$min = ($results | Measure-Object -Property ratio -Minimum).Minimum
$out = [pscustomobject]@{ frames = $results.Count; maxWhiteRatio = $max; minWhiteRatio = $min; detail = $results }
$out | ConvertTo-Json -Depth 4 | Set-Content 'C:\jmail-selftest\evidence\v5\d6-splash-analysis.json' -Encoding UTF8
"maxWhite=$max minWhite=$min frames=$($results.Count)"
