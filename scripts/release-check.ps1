# release-check.ps1 — 每日巡检：待处理 ≥ 阈值 → 写 release-request.json 触发发布周期（docs/08 §7.1/§7.2/§8）
# 用法：powershell -File scripts\release-check.ps1 [-Threshold 5] [-RepoRoot <path>]
# 退出码：0 正常（含未达阈值干跑）；1 参数/池错误；2 版本源缺失（不写标志文件）。
param(
    [int]$Threshold = 5,
    [string]$RepoRoot
)

$ErrorActionPreference = 'Stop'

# $PSScriptRoot 不可用于参数默认值（docs/08 §8.2）
$ScriptRoot = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
if (-not $RepoRoot) { $RepoRoot = (Resolve-Path (Join-Path $ScriptRoot '..')).Path }

$PoolDir      = Join-Path $RepoRoot 'reqpool'
$PoolFile     = Join-Path $PoolDir 'requirements-pool.json'
$FlagFile     = Join-Path $PoolDir 'release-request.json'
$LogFile      = Join-Path $PoolDir 'release-check.log'
$VersionSrc   = Join-Path $RepoRoot 'windows\src-tauri\tauri.conf.json'
$NotifyScript = Join-Path $ScriptRoot 'notify-email.ps1'
$UtcNow       = Get-Date -Format 'yyyy-MM-ddTHH:mm:ssK'   # 日期自拼 ISO8601（docs/08 §8.4）

$Utf8Bom   = New-Object System.Text.UTF8Encoding($true)
$Utf8NoBom = New-Object System.Text.UTF8Encoding($false)

function Write-CheckLog {
    param([string]$Message)
    $line = "[$UtcNow] $Message"
    if (-not (Test-Path $LogFile)) {
        [System.IO.File]::WriteAllText($LogFile, "$line`r`n", $Utf8Bom)
    } else {
        [System.IO.File]::AppendAllText($LogFile, "$line`r`n", $Utf8NoBom)
    }
    Write-Output $line
}

if ($Threshold -lt 1) { Write-CheckLog "[FAIL] Threshold 非法: $Threshold"; exit 1 }

if (-not (Test-Path $PoolFile)) { Write-CheckLog "[FAIL] 机器池不存在: $PoolFile（先经 pool-add.ps1 登记条目自建）"; exit 1 }

try   { $pool = Get-Content -Path $PoolFile -Raw -Encoding UTF8 | ConvertFrom-Json }
catch { Write-CheckLog "[FAIL] 机器池 JSON 解析失败: $($_.Exception.Message)"; exit 1 }

$items = @($pool.items)

# ── 防过期护栏：待处理类条目却带 releaseVersion → 排除 + 告警（docs/08 §6.1/§7.1）──
$stale = @($items | Where-Object { ($_.status -in @('待开发','已开发未发布')) -and ($null -ne $_.PSObject.Properties['releaseVersion']) })
foreach ($s in $stale) {
    Write-CheckLog "[WARN] 防过期护栏：条目 $($s.id) status=$($s.status) 却携带 releaseVersion=$($s.releaseVersion)，已排除计数并告警（疑似状态未回写即发布）"
}

# ── 待处理计数：status ∈ {待开发, 已开发未发布}；记录 仅入池不计数（docs/08 §3 红线 3）──
$staleIds = @($stale | ForEach-Object { $_.id })
$pending = @($items | Where-Object {
    ($_.status -in @('待开发','已开发未发布')) -and ($staleIds -notcontains $_.id)
})
$pendingIds = @($pending | ForEach-Object { $_.id })

Write-CheckLog "[SCAN] 池共 $($items.Count) 条｜待处理 $($pending.Count) 条（阈值 $Threshold）｜防过期排除 $($stale.Count) 条"
if ($pendingIds.Count -gt 0) { Write-CheckLog "[SCAN] 待处理清单: $($pendingIds -join ', ')" }

# ── 未达阈值不触发（干跑判据，08 §7.1：先判阈值，再涉版本源）──
if ($pending.Count -lt $Threshold) {
    Write-CheckLog "[SKIP] 未达阈值不触发（待处理 $($pending.Count) < $Threshold）"
    exit 0
}

# ── 版本源缺失：写日志"版本源缺失"并 exit 2，不写标志文件（任务书硬规则）──
if (-not (Test-Path $VersionSrc)) {
    Write-CheckLog "[FAIL] 版本源缺失: $VersionSrc（无法计算 nextVersion，未写标志文件）"
    exit 2
}

# ── 未处理标志文件存在则跳过（避免重复触发；发布周期完成后删除）──
if (Test-Path $FlagFile) {
    try {
        $old = Get-Content -Path $FlagFile -Raw -Encoding UTF8 | ConvertFrom-Json
    } catch { $old = $null }
    if ($old -and $old.status -eq 'requested') {
        Write-CheckLog "[SKIP] 已存在未处理标志 $FlagFile（status=requested），跳过重复触发"
        exit 0
    }
    # voided/其他状态 → 归档后继续
    $archived = Join-Path $PoolDir ("release-request.archived-{0}.json" -f (Get-Date -Format 'yyyyMMddHHmmss'))
    Move-Item -Path $FlagFile -Destination $archived -Force
    Write-CheckLog "[INFO] 旧标志（status=$($old.status)）已归档: $archived"
}

# ── 调 next-version.ps1 计算下一版本（不落盘）───────────
$currentVersion = (Get-Content -Path $VersionSrc -Raw -Encoding UTF8 | ConvertFrom-Json).version
$nextOutput = & powershell -NoProfile -ExecutionPolicy Bypass -File $ScriptRoot\next-version.ps1 -RepoRoot $RepoRoot
$nextCode   = $LASTEXITCODE
if ($nextCode -ne 0) {
    Write-CheckLog "[FAIL] next-version.ps1 退出码 $nextCode，未写标志文件"
    exit $nextCode
}
$nextVersion = ([string]$nextOutput | Select-Object -Last 1).Trim()
Write-CheckLog "[VER] currentVersion=$currentVersion → nextVersion=$nextVersion"

# ── 写 release-request.json（ConvertTo-Json -Depth 10 + WriteAllText BOM）──
$request = [ordered]@{
    createdAt      = $UtcNow
    currentVersion = $currentVersion
    nextVersion    = $nextVersion
    pendingIds     = $pendingIds
    status         = 'requested'
}
$reqJson = $request | ConvertTo-Json -Depth 10
if (-not (Test-Path $PoolDir)) { New-Item -ItemType Directory -Path $PoolDir -Force | Out-Null }
[System.IO.File]::WriteAllText($FlagFile, $reqJson, $Utf8Bom)
Write-CheckLog "[TRIGGER] 已写标志 $FlagFile（pendingIds=$($pendingIds -join ', ')）→ 待发布会话执行 docs/08 §7.3 七步"

# ── 尝试邮件通知：notify-email.ps1 不存在则日志跳过 ─────
if (Test-Path $NotifyScript) {
    try {
        & powershell -NoProfile -ExecutionPolicy Bypass -File $NotifyScript -Subject "[Jmail] 发布请求待处理：$currentVersion → $nextVersion" -Body "待处理条目 $($pending.Count) 条：$($pendingIds -join ', ')" 2>&1 | ForEach-Object { Write-CheckLog "[NOTIFY] $_" }
        Write-CheckLog "[NOTIFY] 邮件通知脚本已调用"
    } catch {
        Write-CheckLog "[NOTIFY] 邮件通知失败（结果保留日志）: $($_.Exception.Message)"
    }
} else {
    Write-CheckLog "[NOTIFY] notify-email.ps1 不存在，跳过邮件通知"
}

exit 0
