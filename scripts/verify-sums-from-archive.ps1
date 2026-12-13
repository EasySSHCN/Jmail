# verify-sums-from-archive.ps1 —— 证明 website/downloads/SHA256SUMS 不是孤儿清单
#
# 作用：逐行读 website\downloads\SHA256SUMS，把每个文件名映射到 releases\v<ver>\ 下的归档件，
#       对归档件实测 sha256，与清单值比对。任一不符/缺失 → 非零退出。
# 为什么需要：发布物二进制**不入库**（MIRROR_BIN_OUT_MARK），清单入库；若无法从归档复算，
#       清单就成了"没有物证的字符串"。本脚本就是那份物证的生成者。
#
# 用法：powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-sums-from-archive.ps1
# 机读标记（末行）：SUMS-ARCHIVE-RESULT=PASS|FAIL / SUMS-ARCHIVE-COVERAGE=<命中>/<总行>

param(
    [string]$SumsPath = '',
    [string]$ArchiveDir = ''
)

$ErrorActionPreference = 'Stop'
$ScriptRoot = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
$RepoRoot = (Resolve-Path (Join-Path $ScriptRoot '..')).Path
if ([string]::IsNullOrWhiteSpace($SumsPath)) { $SumsPath = Join-Path $RepoRoot 'website\downloads\SHA256SUMS' }
if ([string]::IsNullOrWhiteSpace($ArchiveDir)) { $ArchiveDir = Join-Path $RepoRoot 'releases' }

Write-Output "SUMS-FILE=$SumsPath"
Write-Output "ARCHIVE-DIR=$ArchiveDir"
if (-not (Test-Path $SumsPath)) { Write-Output '[FAIL] 清单不存在'; Write-Output 'SUMS-ARCHIVE-RESULT=FAIL'; exit 1 }
if (-not (Test-Path $ArchiveDir)) { Write-Output '[FAIL] 归档目录不存在'; Write-Output 'SUMS-ARCHIVE-RESULT=FAIL'; exit 1 }

$lines = @(Get-Content $SumsPath -Encoding UTF8 | Where-Object { $_.Trim() -ne '' })
$total = $lines.Count
$ok = 0
$bad = @()
$missing = @()

foreach ($line in $lines) {
    # 期望格式：<64 hex>  <filename>
    $m = [regex]::Match($line.Trim(), '^([0-9a-fA-F]{64})\s+(\S+)$')
    if (-not $m.Success) { $bad += "格式非法: $line"; continue }
    $expect = $m.Groups[1].Value.ToLower()
    $name = $m.Groups[2].Value

    # 文件名形如 Jmail-<ver>[-...].<ext> → 归档目录 releases\v<ver>\
    $vm = [regex]::Match($name, '^Jmail-(\d+\.\d+\.\d+)')
    if (-not $vm.Success) { $bad += "无法解析版本: $name"; continue }
    $ver = $vm.Groups[1].Value
    $candidate = Join-Path (Join-Path $ArchiveDir ("v" + $ver)) $name

    if (-not (Test-Path $candidate)) { $missing += "$name（期望在 releases\v$ver\）"; continue }
    $actual = (Get-FileHash $candidate -Algorithm SHA256).Hash.ToLower()
    if ($actual -eq $expect) { $ok++ } else { $bad += ("{0} 不符：清单 {1}…{2} vs 归档 {3}…{4}" -f $name, $expect.Substring(0,8), $expect.Substring(56,8), $actual.Substring(0,8), $actual.Substring(56,8)) }
}

Write-Output ("清单行数={0} 归档命中且一致={1} 不符={2} 归档缺失={3}" -f $total, $ok, @($bad).Count, @($missing).Count)
foreach ($b in $bad) { Write-Output "[FAIL] $b" }
foreach ($f in $missing) { Write-Output "[MISSING] $f" }

$coverage = "{0}/{1}" -f $ok, $total
Write-Output "SUMS-ARCHIVE-COVERAGE=$coverage"
if ((@($bad).Count -eq 0) -and (@($missing).Count -eq 0)) {
    Write-Output 'SUMS-ARCHIVE-RESULT=PASS'
    exit 0
}
Write-Output 'SUMS-ARCHIVE-RESULT=FAIL'
exit 1
