# deps-parse.ps1 v2 —— Cargo.lock 解析（修正段头/键匹配优先级）
$ErrorActionPreference = 'Stop'
$lock = 'B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\core\Cargo.lock'
$out = 'B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\core\.tools\deps-from-lock.txt'

$t = [System.IO.File]::ReadAllText($lock, [System.Text.Encoding]::UTF8)
$pkgs = @()
$cur = $null
foreach ($line in ($t -split "`r?`n")) {
  if ($line -match '^\[\[package\]\]') {
    if (($null -ne $cur) -and ($cur.ContainsKey('name'))) { $pkgs += $cur }
    $cur = @{ 'name' = [string]::Empty; 'version' = [string]::Empty }
    continue
  }
  if ($null -eq $cur) { continue }
  if ($line -match '^name = "(.+)"\s*$') { $cur['name'] = $Matches[1]; continue }
  if ($line -match '^version = "(.+)"\s*$') { $cur['version'] = $Matches[1]; continue }
}
if (($null -ne $cur) -and ($cur.ContainsKey('name')) -and ($cur['name'] -ne [string]::Empty)) { $pkgs += $cur }

Write-Output ("lock 内包总数: " + $pkgs.Count)
$third = $pkgs | Where-Object { $_.name -notmatch '^jmail-' } | Sort-Object name
Write-Output ("第三方依赖: " + $third.Count + " 个")
$internal = $pkgs | Where-Object { $_.name -match '^jmail-' }
Write-Output ("jmail 内部包: " + $internal.Count + " 个（" + (($internal | ForEach-Object { $_.name + '@' + $_.version }) -join ', ') + "）")

$rows = @()
foreach ($d in $third) {
  $rows += ('{0} = "{1}"' -f $d.name, $d.version)
}
$rows | Set-Content $out -Encoding UTF8
Write-Output ("已存: " + $out)
Write-Output "--- 第三方清单（全部）---"
$rows
