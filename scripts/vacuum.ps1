# vacuum.ps1 — Jmail 数据库瘦身维护（R-20261204-008 收尾包装脚本；W15 归位 scripts/）
#
# 用法:
#   .\vacuum.ps1                          # 自动探测数据目录（exe 旁 data\ 优先）
#   .\vacuum.ps1 -DataDir "D:\path\data"  # 显式数据目录（含 jmail.db + secrets.enc）
#   .\vacuum.ps1 -SkipRunCheck            # 跳过应用运行检查（勿在生产库使用）
#
# 流程: 运行检查（Jmail 进程持库会锁 VACUUM）→ cargo run --release -p jmail-api
#       --bin vacuum -- <jmail.db> → 输出前后 page_count/freelist JSON 统计。
# 依赖: Rust 工具链（core/ workspace）；SQLCipher 密钥经 DPAPI 同机同用户解出
#       （bin/vacuum.rs 内部处理，本脚本零密钥触碰——真实库快照机密纪律）。
# 纪律: PS 5.1 兼容（UTF-8 BOM / $PSScriptRoot 不用于参数默认值 / ConvertTo-Json
#       显式 -Depth 10）；占位符纪律（无真实凭据）。

param(
    [string]$DataDir = "",
    [switch]$SkipRunCheck
)

$ErrorActionPreference = "Stop"

# ── 1) 数据目录探测（脚本体内解析，PS 5.1 纪律）────────────────────────────
if ([string]::IsNullOrWhiteSpace($DataDir)) {
    $candidates = @(
        (Join-Path $PSScriptRoot "..\windows\src-tauri\target\release\data"),
        (Join-Path $PSScriptRoot "..\windows\src-tauri\data"),
        (Join-Path $PSScriptRoot "..\windows\src-tauri\target\debug\data")
    )
    foreach ($c in $candidates) {
        if (Test-Path (Join-Path $c "jmail.db")) {
            $DataDir = (Resolve-Path $c).Path
            break
        }
    }
}
if ([string]::IsNullOrWhiteSpace($DataDir)) {
    Write-Error "未找到数据目录（jmail.db）——用 -DataDir 显式指定 Jmail 数据根"
    exit 2
}
$DbPath = Join-Path $DataDir "jmail.db"
if (-not (Test-Path $DbPath)) {
    Write-Error "jmail.db 不存在: $DbPath"
    exit 2
}
if (-not (Test-Path (Join-Path $DataDir "secrets.enc"))) {
    Write-Error "secrets.enc 不在同目录（须在 Jmail data 根执行——bin/vacuum DPAPI 解键依赖）: $DataDir"
    exit 2
}

Write-Host "=== Jmail 数据库瘦身（vacuum）==="
Write-Host "数据目录: $DataDir"
Write-Host "库文件  : $DbPath"

# ── 2) 应用运行检查（库被占用 → VACUUM 失败/损坏风险）──────────────────────
if (-not $SkipRunCheck) {
    $running = Get-Process -Name "Jmail" -ErrorAction SilentlyContinue
    if ($running) {
        Write-Error "Jmail 正在运行（PID $($running.Id -join ',')）——库被占用，请先退出应用再执行瘦身"
        exit 2
    }
}

# ── 3) 执行 vacuum bin（core workspace release 档）────────────────────────
$CoreDir = Resolve-Path (Join-Path $PSScriptRoot "..\core")
Write-Host "执行: cargo run --release -p jmail-api --bin vacuum -- $DbPath"
Push-Location $CoreDir
try {
    $output = & cargo run --release -p jmail-api --bin vacuum -- $DbPath 2>&1
    $code = $LASTEXITCODE
}
finally {
    Pop-Location
}

if ($code -ne 0) {
    $output | ForEach-Object { Write-Host "$_" }
    Write-Error "vacuum 退出码 $code（见上方输出；DPAPI 解键需在创建该库的 Windows 用户上下文执行）"
    exit $code
}

# ── 4) 统计 JSON 摘要（stdout 单行 JSON；stderr 日志直通）─────────────────
$jsonLine = $output | Where-Object { $_ -like '{"before"*' } | Select-Object -First 1
Write-Host "=== VACUUM 完成 ==="
if ($jsonLine) {
    try {
        $stat = $jsonLine | ConvertFrom-Json
        $stat | ConvertTo-Json -Depth 10 | Write-Host
        $beforeMB = [math]::Round($stat.before.page_count * $stat.before.page_size / 1MB, 2)
        $afterMB = [math]::Round($stat.after.page_count * $stat.after.page_size / 1MB, 2)
        Write-Host ("库大小: {0} MB -> {1} MB（freelist {2} -> {3} 页）" -f $beforeMB, $afterMB, $stat.before.freelist_count, $stat.after.freelist_count)
    }
    catch {
        Write-Host $jsonLine
    }
}
else {
    $output | ForEach-Object { Write-Host "$_" }
}
exit 0
