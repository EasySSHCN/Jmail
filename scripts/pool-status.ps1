# pool-status.ps1 — 机器池状态流转唯一入口（登记后生命周期：待开发→已开发未发布→完成发布/暂缓/拒绝）
# 用法：powershell -File scripts\pool-status.ps1 -Id R-20261209-017 -Status 暂缓 -Note "定性更正……"
# 流程：校验 id 存在 → 校验状态合法 → 备份池 → 更新 status + statusHistory 追加 → 复核 → 日志
# PS 5.1 兼容：UTF-8 BOM 池文件；日期自拼 ISO8601（docs/08 §8）
param(
    [Parameter(Mandatory = $true)][string]$Id,
    [Parameter(Mandatory = $true)][string]$Status,
    [Parameter(Mandatory = $true)][string]$Note,
    [string]$By = 'maintainer'
)
$ErrorActionPreference = 'Stop'
$ScriptRoot = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
$RepoRoot   = (Resolve-Path (Join-Path $ScriptRoot '..')).Path
$PoolFile   = Join-Path $RepoRoot 'reqpool\requirements-pool.json'
$LogFile    = Join-Path $RepoRoot 'reqpool\pool-status.log'
$UtcNow     = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssK')
$Utf8Bom    = New-Object System.Text.UTF8Encoding($true)

$valid = @('待开发', '已开发未发布', '完成发布', '暂缓', '拒绝', '已关闭', '记录')
if ($valid -notcontains $Status) { Write-Error "非法状态: '$Status'（允许: $($valid -join '/')）"; exit 1 }
if (-not (Test-Path $PoolFile)) { Write-Error "池不存在: $PoolFile"; exit 1 }

# 备份（防并发/误写可回滚）
$bakDir = Join-Path $RepoRoot 'reqpool\backup'
New-Item -ItemType Directory -Force -Path $bakDir | Out-Null
Copy-Item $PoolFile (Join-Path $bakDir ("requirements-pool-{0}.json" -f (Get-Date -Format 'yyyyMMdd-HHmmss'))) -Force

$pool = Get-Content $PoolFile -Raw -Encoding UTF8 | ConvertFrom-Json
$item = $pool.items | Where-Object { $_.id -eq $Id } | Select-Object -First 1
if (-not $item) { Write-Error "id 不存在: $Id"; exit 1 }
$old = [string]$item.status
if ($old -eq $Status) { Write-Host "[跳过] $Id 已是 $Status"; exit 0 }

$item.status = $Status
$hist = @([ordered]@{
    at = $UtcNow; from = $old; to = $Status; by = $By; status = $Status; note = $Note
})
if ($null -eq $item.statusHistory) { $item.statusHistory = $hist } else { $item.statusHistory = @($item.statusHistory) + $hist }

$json = $pool | ConvertTo-Json -Depth 10
[System.IO.File]::WriteAllText($PoolFile, $json, $Utf8Bom)

# 复核
$check = Get-Content $PoolFile -Raw -Encoding UTF8 | ConvertFrom-Json
$again = $check.items | Where-Object { $_.id -eq $Id } | Select-Object -First 1
if ([string]$again.status -ne $Status) { Write-Error "复核失败：回读 status=$($again.status)"; exit 1 }

$line = "[$UtcNow] [OK] $Id : $old → $Status（by $By）$Note"
if (Test-Path $LogFile) { [System.IO.File]::AppendAllText($LogFile, "$line`r`n", (New-Object System.Text.UTF8Encoding($false))) } else { [System.IO.File]::WriteAllText($LogFile, "$line`r`n", $Utf8Bom) }
Write-Host "[OK] $Id : $old → $Status（池 $($check.items.Count) 条，备份已留 reqpool/backup/）"
