# pool-status-update.ps1 — 机器池状态回写工具（R-20261210 补建；红线 3 口径：写入经受控脚本 + 备份 + 读回校验）
# 注意（踩坑沉淀）：PowerShell 变量名大小写不敏感——参数 $UpdatesFile 与解析结果 $updList 必须不同名，
#   早期版本误用 $Updates/$updates 致解析结果覆盖参数（ReadAllText 收到数组报"路径非法"）。
# 用法：powershell -File scripts\pool-status-update.ps1 -UpdatesFile <updates.json>
#   updates.json: 数组 [{id,status,note,releaseVersion?}]
# 流程：备份 → 逐条（id 存在校验/幂等跳过）→ statusHistory 追加 → 落盘（UTF-8 BOM）→ 读回校验 → 日志
param(
    [Parameter(Mandatory = $true)][string]$UpdatesFile
)
$ErrorActionPreference = 'Stop'
$ScriptRoot = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
$RepoRoot = (Resolve-Path (Join-Path $ScriptRoot '..')).Path
$PoolDir = Join-Path $RepoRoot 'reqpool'
$PoolFile = Join-Path $PoolDir 'requirements-pool.json'
$BackupDir = Join-Path $PoolDir 'backup'
$LogFile = Join-Path $PoolDir 'pool-status-update.log'
$UtcNow = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssK')
$Utf8Bom = New-Object System.Text.UTF8Encoding($true)
$Utf8NoBom = New-Object System.Text.UTF8Encoding($false)

function Write-Log([string]$m) {
    $line = "[$UtcNow] $m"
    if (-not (Test-Path $LogFile)) { [System.IO.File]::WriteAllText($LogFile, "$line`r`n", $Utf8Bom) }
    else { [System.IO.File]::AppendAllText($LogFile, "$line`r`n", $Utf8NoBom) }
    Write-Output $line
}
function Fail([string]$r) { Write-Log "[FAIL] $r"; exit 1 }
$LegalStatus = @('待开发','已开发未发布','完成发布','已关闭','暂缓','记录','待复测')

if (-not (Test-Path $PoolFile)) { Fail "池文件不存在: $PoolFile" }
if (-not (Test-Path $UpdatesFile)) { Fail "更新文件不存在: $UpdatesFile" }
if (-not (Test-Path $BackupDir)) { New-Item -ItemType Directory -Path $BackupDir -Force | Out-Null }

$stamp = Get-Date -Format 'yyyyMMddHHmmss'
Copy-Item $PoolFile (Join-Path $BackupDir "requirements-pool-$stamp.json") -Force
Write-Log "备份完成: reqpool/backup/requirements-pool-$stamp.json"

$poolRaw = [System.IO.File]::ReadAllText($PoolFile, [System.Text.Encoding]::UTF8)
$poolObj = $poolRaw | ConvertFrom-Json
$updRaw = [System.IO.File]::ReadAllText($UpdatesFile, [System.Text.Encoding]::UTF8)
$updList = $updRaw | ConvertFrom-Json
$updCount = @($updList).Count
Write-Log "updates 解析条数: $updCount"
if ($updCount -eq 0) { Fail "更新文件解析为空" }

$applied = 0; $skipped = 0; $idx = 0
foreach ($entry in @($updList)) {
    $idx++
    if ($null -eq $entry) { Write-Log "[WARN] 跳过空元素 idx=$idx"; continue }
    $uid = [string]$entry.id
    $ust = [string]$entry.status
    if ($LegalStatus -notcontains $ust) { Fail "非法状态: $ust (id=$uid)" }
    if ([string]::IsNullOrWhiteSpace($uid) -or [string]::IsNullOrWhiteSpace($ust)) {
        Write-Log ("[WARN] 跳过缺字段元素 idx={0}" -f $idx)
        continue
    }
    $it = $poolObj.items | Where-Object { $_.id -eq $uid } | Select-Object -First 1
    if (-not $it) { Fail "id 不存在: $uid" }
    $lastNote = if ($it.statusHistory -and @($it.statusHistory).Count) { [string](@($it.statusHistory)[-1].note) } else { '' }
    if ($it.status -eq $ust -and $lastNote -eq [string]$entry.note) { $skipped++; Write-Log "[SKIP] $uid 幂等（状态与注记一致）"; continue }
    $hist = @()
    if ($it.statusHistory) { $hist = @($it.statusHistory) }
    $hist += [pscustomobject]@{ status = $ust; at = $UtcNow; note = [string]$entry.note }
    $it.statusHistory = $hist
    $it.status = $ust
    if ($entry.releaseVersion) { $it | Add-Member -Force -NotePropertyName releaseVersion -NotePropertyValue ([string]$entry.releaseVersion) }
    $applied++
    Write-Log "[OK] $uid -> $ust $($entry.releaseVersion)"
}

if ($applied -eq 0) { Write-Log "无变更（应用 0 条），跳过落盘"; exit 0 }
$text = $poolObj | ConvertTo-Json -Depth 10
[System.IO.File]::WriteAllText($PoolFile, $text, $Utf8NoBom)   # AGENTS 硬规则：池 JSON 一律无 BOM

$reObj = [System.IO.File]::ReadAllText($PoolFile, [System.Text.Encoding]::UTF8) | ConvertFrom-Json
$bad = 0
foreach ($entry in @($updList)) {
    if ($null -eq $entry -or [string]::IsNullOrWhiteSpace([string]$entry.id)) { continue }
    $it = $reObj.items | Where-Object { $_.id -eq ([string]$entry.id) } | Select-Object -First 1
    if (-not $it -or $it.status -ne [string]$entry.status) { $bad++; Write-Log "[VERIFY-FAIL] $($entry.id) 复读状态不符" }
}
if ($bad -gt 0) { Fail "读回校验失败 $bad 条" }
Write-Log "完成：应用 $applied / 幂等跳过 $skipped / 读回校验 PASS / 池总条数 $(@($reObj.items).Count)"
