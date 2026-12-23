# pool-add.ps1 — 机器池唯一写入口（技能 Rule 1/2/5，docs/08 §6.1/§7.1/§8）
# 用法：powershell -File scripts\pool-add.ps1 -ItemFile <条目JSON路径>
# 流程：全部校验 → 池不存在则自建 → 追加 → ConvertFrom-Json 读回复核 → 写日志 → 源文件归档 pending-items/done/
# 校验不过：条目不入池，写日志，exit 1。
param(
    [Parameter(Mandatory = $true)]
    [string]$ItemFile
)

$ErrorActionPreference = 'Stop'

# $PSScriptRoot 不可用于参数默认值（docs/08 §8.2）
$ScriptRoot = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
$RepoRoot   = (Resolve-Path (Join-Path $ScriptRoot '..')).Path
$PoolDir    = Join-Path $RepoRoot 'reqpool'
$PoolFile   = Join-Path $PoolDir 'requirements-pool.json'
$DoneDir    = Join-Path $PoolDir 'pending-items\done'
$LogFile    = Join-Path $PoolDir 'pool-add.log'
$UtcNow     = Get-Date -Format 'yyyy-MM-ddTHH:mm:ssK'   # 日期自拼 ISO8601，统一 UTC 存储（docs/08 §8.4）

$Utf8Bom    = New-Object System.Text.UTF8Encoding($true)     # 写 JSON/日志带 BOM
$Utf8NoBom  = New-Object System.Text.UTF8Encoding($false)    # 日志追加用

function Write-PoolLog {
    param([string]$Message)
    $line = "[$UtcNow] $Message"
    if (-not (Test-Path $LogFile)) {
        [System.IO.File]::WriteAllText($LogFile, "$line`r`n", $Utf8Bom)
    } else {
        [System.IO.File]::AppendAllText($LogFile, "$line`r`n", $Utf8NoBom)
    }
    Write-Output $line
}

function Fail {
    param([string]$Reason)
    Write-PoolLog "[FAIL] 登记 $ItemFile 未入池：$Reason"
    Write-Error "[pool-add] 校验失败：$Reason"
    exit 1
}

if (-not (Test-Path $ItemFile)) { Fail "条目文件不存在: $ItemFile" }
if (-not (Test-Path $DoneDir))  { New-Item -ItemType Directory -Path $DoneDir -Force | Out-Null }

# ── 读条目 ──────────────────────────────────────────────
try {
    $item = Get-Content -Path $ItemFile -Raw -Encoding UTF8 | ConvertFrom-Json
} catch {
    Fail "条目 JSON 解析失败: $($_.Exception.Message)"
}

# ── §6.1 校验 1：id 格式 R-<yyyymmdd>-<nnn> ─────────────
if (-not $item.id -or $item.id -notmatch '^R-\d{8}-\d{3}$') { Fail "id 格式非法: '$($item.id)'（要求 R-<yyyymmdd>-<nnn>）" }

# ── 校验 2：必填字段 ────────────────────────────────────
foreach ($f in @('id','type','title','source','sourceRef','detail','createdAt','statusHistory','status')) {
    $v = $item.$f
    if ($null -eq $v -or ($f -ne 'statusHistory' -and [string]::IsNullOrWhiteSpace([string]$v))) {
        Fail "必填字段缺失或为空: $f"
    }
}
if (-not ($item.statusHistory -is [array]) -or $item.statusHistory.Count -lt 1) {
    Fail "statusHistory 必须为数组且至少一条留痕"
}

# ── 校验 3：source 取值 S1|S2|S3|S4（docs/08 §6.2，无来源不登记）──
if ($item.source -notin @('S1','S2','S3','S4')) { Fail "source 非法: '$($item.source)'（要求 S1|S2|S3|S4）" }

# ── 校验 4：status 字典 ─────────────────────────────────
$ValidStatus = @('记录','待开发','已开发未发布','完成发布','暂缓','已关闭')
if ($item.status -notin $ValidStatus) { Fail "status 非法: '$($item.status)'（字典：$($ValidStatus -join '/')）" }

# ── 校验 5：记录 仅入池不触发，禁带 releaseVersion（防过期护栏）──
if ($item.status -eq '记录' -and $null -ne $item.PSObject.Properties['releaseVersion']) {
    Fail "status=记录 禁止携带 releaseVersion"
}

# ── 校验 6：已开发未发布 补录条目 detail 必须含【开发状态】与【剩余工作】（技能 Rule 4）──
if ($item.status -eq '已开发未发布') {
    if ($item.detail -notmatch '【开发状态】') { Fail "已开发未发布 条目 detail 缺【开发状态】（改了哪些文件、验证结论）" }
    if ($item.detail -notmatch '【剩余工作】') { Fail "已开发未发布 条目 detail 缺【剩余工作】" }
}

# ── 校验 7：statusHistory 首条与 status/createdAt 一致 ──
$h0 = $item.statusHistory[0]
if ($h0.status -ne $item.status) { Fail "statusHistory 首条 status '$($h0.status)' 与条目 status '$($item.status)' 不一致" }
if ($h0.at -ne $item.createdAt)  { Fail "statusHistory 首条 at '$($h0.at)' 与条目 createdAt '$($item.createdAt)' 不一致" }

# ── 读池（不存在则自建，docs/08 §6.1 / 任务书）──────────
if (-not (Test-Path $PoolFile)) {
    $pool = [ordered]@{
        version   = 1
        createdAt = $UtcNow
        items     = @()
    }
    New-Item -ItemType Directory -Path $PoolDir -Force | Out-Null
    Write-PoolLog "[INIT] 机器池不存在，已自建: $PoolFile"
} else {
    try {
        $pool = Get-Content -Path $PoolFile -Raw -Encoding UTF8 | ConvertFrom-Json
    } catch {
        Fail "机器池 JSON 解析失败（疑似手工改坏，禁手工编辑）: $($_.Exception.Message)"
    }
    if (-not $pool.items) { $pool | Add-Member -NotePropertyName items -NotePropertyValue @() }
}

# ── 校验 8：id 唯一 ─────────────────────────────────────
$existing = @($pool.items | Where-Object { $_.id -eq $item.id })
if ($existing.Count -gt 0) { Fail "id 已存在于池中: $($item.id)" }

# ── 追加 → 写池（ConvertTo-Json 显式 -Depth 10，WriteAllText 保 BOM）──
$itemsList = New-Object System.Collections.Generic.List[object]
foreach ($it in @($pool.items)) { $itemsList.Add($it) }
$itemsList.Add($item)
$pool.items = $itemsList.ToArray()

$json = $pool | ConvertTo-Json -Depth 10
[System.IO.File]::WriteAllText($PoolFile, $json, $Utf8NoBom)   # AGENTS 硬规则：池 JSON 一律无 BOM（.ps1 才带 BOM）

# ── 读回复核（ConvertFrom-Json）─────────────────────────
try {
    $verify = Get-Content -Path $PoolFile -Raw -Encoding UTF8 | ConvertFrom-Json
    $hit = @($verify.items | Where-Object { $_.id -eq $item.id })
    if ($hit.Count -ne 1) { throw "读回后池中 id=$($item.id) 条目数=$($hit.Count)，应为 1" }
    if ($hit[0].status -ne $item.status) { throw "读回后 status 不一致: '$($hit[0].status)'" }
    $count = @($verify.items).Count
} catch {
    Fail "写后读回复核失败: $($_.Exception.Message)"
}

# ── 源文件归档 pending-items/done/ ──────────────────────
$srcItem  = Get-Item -Path $ItemFile
$destFile = Join-Path $DoneDir $srcItem.Name
if (Test-Path $destFile) { Fail "归档目标已存在同名文件: $destFile" }
Move-Item -Path $srcItem.FullName -Destination $destFile -Force

Write-PoolLog "[OK] 已登记 $($item.id)（status=$($item.status), source=$($item.source)）→ 池共 $count 条 → 源文件归档 done/"
Write-Output "✅ 已登记 id=$($item.id) status=$($item.status)｜池中条目总数：$count｜源文件已归档：$destFile"
exit 0
