# verify-agents-size.ps1 —— 规范文件体积门禁（项目协调 2026-12-14 阈值：60000 预警 / 65536 失效）
#
# 背景（三处真实事故）：
#   ① 工作区 AGENTS.md 65,430B 逼近上限 → 系统**完全不加载**该文件（全会话失去规范）
#   ② Jmail/AGENTS.md 150,818B → 被**静默截断**到 65,158B，约 85KB 规范从未被读到
#      （比①更隐蔽：文件在、前半有效、后半消失，而读它的代理不知道）
#   ③ 拆分后问题消失（Jmail 23,448B / 余量 42,088B）
#
# 判据：
#   ≥ 65,536B  ⇒ FAIL（系统上限，超了就是失效或被截断）
#   ≥ 60,000B  ⇒ WARN（预警线，离失效只剩 5.5KB）
#   <  60,000B ⇒ PASS
#
# 扫描范围：项目内所有 `AGENTS*.md`（含 docs/ 下的分册），**排除备份/归档目录**
# 用法：powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-agents-size.ps1 [-RepoRoot <path>]
# 退出码：0 全 PASS（可能有 WARN）；1 有 FAIL；2 参数/路径错

param(
    [string]$RepoRoot,
    [int]$WarnBytes = 60000,
    [int]$FailBytes = 65536,
    # 备份件按命名排除（AGENTS-full-*.md 是「拆分前全文备份」，按红线必须保留但不应参与体积门禁）
    [string[]]$ExcludeDirs = @('backup', 'release-backup', 'releases', 'node_modules', '.git', 'docs\evidence')
    ,[string[]]$ExcludeNames = @('AGENTS-full-*.md')
)

$ErrorActionPreference = 'Stop'
$ScriptRoot = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
if (-not $RepoRoot) { $RepoRoot = (Resolve-Path (Join-Path $ScriptRoot '..')).Path }
if (-not (Test-Path $RepoRoot)) {
    Write-Output ("AGENTS-SIZE=FAIL reason=bad-repo-root path={0}" -f $RepoRoot)
    exit 2
}

$files = Get-ChildItem -Path $RepoRoot -Recurse -Filter 'AGENTS*.md' -File -ErrorAction SilentlyContinue | Where-Object {
    foreach ($n in $ExcludeNames) { if ($_.Name -like $n) { return $false } }
    $rel = $_.FullName.Substring($RepoRoot.Length).TrimStart('\')
    $skip = $false
    foreach ($d in $ExcludeDirs) { if ($rel -like "$d*") { $skip = $true; break } }
    -not $skip
}

if (-not $files) {
    Write-Output 'AGENTS-SIZE=PASS (no AGENTS*.md found)'
    exit 0
}

$fail = 0; $warn = 0
foreach ($f in ($files | Sort-Object Length -Descending)) {
    $rel = $f.FullName.Substring($RepoRoot.Length).TrimStart('\')
    $len = $f.Length
    if ($len -ge $FailBytes) {
        $fail++
        Write-Output ("AGENTS-SIZE  FAIL  {0,9:N0}B   {1}   ← 超系统上限 {2:N0}B，会被截断/不加载" -f $len, $rel, $FailBytes)
    } elseif ($len -ge $WarnBytes) {
        $warn++
        Write-Output ("AGENTS-SIZE  WARN  {0,9:N0}B   {1}   ← 距上限仅 {2:N0}B" -f $len, $rel, ($FailBytes - $len))
    } else {
        Write-Output ("AGENTS-SIZE  PASS  {0,9:N0}B   {1}" -f $len, $rel)
    }
}

Write-Output ("AGENTS-SIZE-STATS files={0} fail={1} warn={2} warnAt={3} failAt={4}" -f $files.Count, $fail, $warn, $WarnBytes, $FailBytes)
if ($fail -gt 0) { Write-Output 'AGENTS-SIZE=FAIL'; exit 1 }
Write-Output 'AGENTS-SIZE=PASS'
exit 0
