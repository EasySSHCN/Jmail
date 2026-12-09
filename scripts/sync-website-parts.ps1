# sync-website-parts.ps1 — 页头/页脚模板同步（website/parts/ → 全部页面）
# 用法: powershell -NoProfile -ExecutionPolicy Bypass -File scripts\sync-website-parts.ps1
# 规则: 以 parts\header.html / parts\footer.html 为唯一权威，替换各页面 <header>/<footer> 整块；
#       页头按各页 <body data-page="X"> 注入 aria-current="page" 到对应 data-nav="X" 项。
#       admin.html 为独立后台页，不参与同步。保留各页原 BOM 状态。
$ErrorActionPreference = 'Stop'
$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$siteDir = Join-Path (Split-Path -Parent $scriptDir) 'website'
$partsDir = Join-Path $siteDir 'parts'
$headerTpl = [System.IO.File]::ReadAllText((Join-Path $partsDir 'header.html'), (New-Object System.Text.UTF8Encoding($false)))
$footerTpl = [System.IO.File]::ReadAllText((Join-Path $partsDir 'footer.html'), (New-Object System.Text.UTF8Encoding($false)))
$headerTpl = $headerTpl.Replace('$', '$$')
$footerTpl = $footerTpl.Replace('$', '$$')
$rxHeader = [regex]'(?s)<header class="site-header">.*?</header>'
$rxFooter = [regex]'(?s)<footer class="site-footer">.*?</footer>'
$changed = 0
$skipped = @()
Get-ChildItem -LiteralPath $siteDir -Filter '*.html' | Where-Object { $_.Name -ne 'admin.html' } | ForEach-Object {
    $raw = [System.IO.File]::ReadAllBytes($_.FullName)
    $hasBom = ($raw.Length -ge 3 -and $raw[0] -eq 0xEF -and $raw[1] -eq 0xBB -and $raw[2] -eq 0xBF)
    $enc = New-Object System.Text.UTF8Encoding($hasBom)
    $text = $enc.GetString($raw)
    if ($text.Length -gt 0 -and $text[0] -eq [char]0xFEFF) { $text = $text.Substring(1) }
    $m = [regex]::Match($text, 'data-page="([^"]+)"')
    $dp = ''
    if ($m.Success) { $dp = $m.Groups[1].Value }
    $h = $headerTpl
    if ($dp -ne '' -and $h.Contains('data-nav="' + $dp + '"')) {
        $h = $h.Replace('data-nav="' + $dp + '"', 'data-nav="' + $dp + '" aria-current="page"')
    }
    $t2 = $rxHeader.Replace($text, $h, 1)
    $t2 = $rxFooter.Replace($t2, $footerTpl, 1)
    if ($t2 -ne $text) {
        [System.IO.File]::WriteAllText($_.FullName, $t2, $enc)
        $script:changed++
        Write-Output ("SYNC " + $_.Name + " dp=" + $dp)
    } else {
        $script:skipped += $_.Name
    }
}
Write-Output ("CHANGED=" + $changed + " SKIPPED=" + ($skipped -join ','))
