# verify-push-readiness.ps1 —— 推前四项判据（把"记得手动跑"变成"脚本/钩子执行"）
#
# 四项判据（任一不过 → 非零退出；pre-push 钩子据此阻断推送）：
#   ① 文本层：仓库内不含本环境 LAN 地址段与真实激活码长串（模式由片段拼接，避免脚本自匹配）
#   ② 二进制层：按字节扫被跟踪文件（**默认全树**，实测 1077 文件/6s；-ChangedOnly 可退回变更范围）
#   ③ 索引清单：列出被跟踪的二进制/编译产物，并对 scripts/push-readiness-allowlist.txt 校验"为什么在"
#   ④ 版本核对：tauri.conf.json / core/Cargo.toml / build.gradle.kts / AppScope/app.json5
#                四处必须等于 -ExpectedVersion（缺省取 tauri.conf.json 的值 ⇒ 自证四处一致）
#
# 机读标记（末两行）：PUSH-READINESS-ITEMS=<n>/4 、PUSH-READINESS=PASS|FAIL(...)
#
# 用法：powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-push-readiness.ps1 -ExpectedVersion 0.8.5
#       可选：-ChangedOnly（只扫变更范围）  -RepoRoot <path>  -InternalIpPattern/-CodePattern 覆盖默认

param(
    [string]$RepoRoot = '',
    [string]$ExpectedVersion = '',
    [switch]$ChangedOnly,
    [string]$InternalIpPattern = ('192\.' + '168\.200\.'),
    [string]$CodePattern = ('JMAIL' + 'VIP1\.[A-Za-z0-9_-]{60,}\.[A-Za-z0-9_-]{60,}')
)

$ErrorActionPreference = 'Stop'
# git 输出 UTF-8；PS 5.1 默认按 ANSI 解码会把中文路径弄坏（Test-Path 报 Illegal characters）
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false)
$OutputEncoding = New-Object System.Text.UTF8Encoding($false)

if ([string]::IsNullOrWhiteSpace($RepoRoot)) {
    $ScriptRoot = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
    $RepoRoot = (Resolve-Path (Join-Path $ScriptRoot '..')).Path
}
Set-Location $RepoRoot
$fails = @()
$passed = 0
$chkScope = 'changed'; if (-not $ChangedOnly) { $chkScope = 'full' }
Write-Output ("PUSH-READINESS-CHECKS=text(+bytes),bytes(scope={0}),index(allowlist+baseline),version(4files)" -f $chkScope)
# 检测器必须排除自身（否则脚本里的模式常量会把 0 命中变成 1 命中）
$selfExcl = @(':(exclude)scripts/verify-push-readiness.ps1')

# ── ⓪ tokens 单一来源（§3.5/③；三端抄录一致性，纯比对不改文件）──────────────
$tokScript = Join-Path $RepoRoot 'scripts\verify-tokens-sync.ps1'
if (Test-Path $tokScript) {
    $tokOut = & powershell -NoProfile -ExecutionPolicy Bypass -File $tokScript 2>&1
    $tokRc = $LASTEXITCODE
    $tokLine = ($tokOut | Where-Object { $_ -like 'TOKENS-SYNC=*' } | Select-Object -First 1)
    if ($tokRc -eq 0) {
        Write-Output "[0/4] TOKENS    : PASS  ($tokLine)"
    } else {
        Write-Output ("[0/4] TOKENS    : FAIL  ({0})" -f $tokLine)
        $fails += 'tokens'
    }
}

# ── ① 文本层 ───────────────────────────────────────────────────────────────
$ipHits = @(git grep --cached -I -c -E $InternalIpPattern -- . $selfExcl 2>$null)
$codeHits = @(git grep --cached -I -c -E $CodePattern -- . $selfExcl 2>$null)
if (($ipHits.Count -eq 0) -and ($codeHits.Count -eq 0)) {
    Write-Output "[1/4] TEXT      : PASS  (LAN 地址段 0 文件 / 真实激活码 0 文件；范围=索引内全部文本文件 --cached)"
    $passed++
} else {
    Write-Output ("[1/4] TEXT      : FAIL  LAN 地址段 {0} 文件 / 真实激活码 {1} 文件" -f $ipHits.Count, $codeHits.Count)
    foreach ($h in ($ipHits | Select-Object -First 5)) { Write-Output "        ip: $h" }
    foreach ($h in ($codeHits | Select-Object -First 5)) { Write-Output "        code: $h" }
    $fails += 'text'
}

# ── ② 二进制层（按字节扫）─────────────────────────────────────────────────
if (-not $ChangedOnly) {
    $targets = @(git ls-files)
} else {
    $targets = @(@(git diff --cached --name-only) + @(git diff --name-only)) | Where-Object { $_ } | Sort-Object -Unique
}
if (-not $targets -or @($targets).Count -eq 0) { $targets = @(git ls-files) }
$byteHits = @()
foreach ($f in $targets) {
    if ([string]::IsNullOrWhiteSpace($f)) { continue }
    $p = Join-Path $RepoRoot $f
    try { if (-not (Test-Path -LiteralPath $p)) { continue } } catch { continue }
    $len = (Get-Item -LiteralPath $p).Length
    if ($len -gt 64MB) { continue }
    $bytes = [System.IO.File]::ReadAllBytes($p)
    if ($bytes.Length -eq 0) { continue }
    $s = [System.Text.Encoding]::GetEncoding(28591).GetString($bytes)
    if ($s -match $InternalIpPattern) { $byteHits += $f }
}
$scanScope = "全树 $(@($targets).Count) 文件（默认）"
if ($ChangedOnly) { $scanScope = "变更范围 $(@($targets).Count) 文件（-ChangedOnly）" }
if ($byteHits.Count -eq 0) {
    Write-Output ("[2/4] BYTES     : PASS  （{0} 按字节扫，LAN 地址段 0 命中）" -f $scanScope)
    $passed++
} else {
    Write-Output ("[2/4] BYTES     : FAIL  （{0} 命中 {1}）：{2}" -f $scanScope, $byteHits.Count, ($byteHits -join ', '))
    $fails += 'bytes'
}

# ── ③ 索引清单 ─────────────────────────────────────────────────────────────
$allowFile = Join-Path $RepoRoot 'scripts\push-readiness-allowlist.txt'
$binaries = @(git ls-files | Select-String -Pattern '(^|/)__pycache__/|\.(pyc|pyo|apk|exe|hap|dll|so)$' | ForEach-Object { $_.Line })
$allow = @()
if (Test-Path $allowFile) {
    $allow = @(Get-Content $allowFile -Encoding UTF8 | ForEach-Object { ($_ -split '#')[0].Trim() } | Where-Object { $_ -ne '' })
}
# 白名单基线自检：声明个数 vs 实际条目数（"数字写在那里，变了就会被看见"）
$baselineOk = $true
$baselineDeclared = $null
$rawAllow = @()
if (Test-Path $allowFile) { $rawAllow = @(Get-Content $allowFile -Encoding UTF8) }
foreach ($l in $rawAllow) {
    $mm = [regex]::Match($l, '白名单基线[：:]\s*(\d+)\s*个')
    if ($mm.Success) { $baselineDeclared = [int]$mm.Groups[1].Value; break }
}
if ($null -eq $baselineDeclared) {
    Write-Output "        FAIL  基线行缺失：allowlist 无「白名单基线：N 个」行 ⇒ 基线检查未启用（视为未检查，不可放行）"
    $fails += 'baseline-absent'
    $baselineOk = $false
} elseif ($baselineDeclared -ne $allow.Count) {
    Write-Output ("        FAIL  白名单基线不符：声明 {0} 个，实际 {1} 个（新增条目须同时改基线行数字）" -f $baselineDeclared, $allow.Count)
    $fails += 'allowlist-baseline'
    $baselineOk = $false
}
$unlisted = @()
foreach ($b in $binaries) { if (-not ($allow | Where-Object { $b -like $_ })) { $unlisted += $b } }
Write-Output ("[3/4] INDEX     : 被跟踪二进制/编译产物 {0} 个" -f $binaries.Count)
foreach ($b in $binaries) { Write-Output "        - $b" }
if (($unlisted.Count -eq 0) -and $baselineOk) {
    Write-Output "        PASS  （全部在 scripts/push-readiness-allowlist.txt 内且写明理由）"
    $passed++
} else {
    Write-Output ("        FAIL  白名单外 {0} 个：{1}" -f $unlisted.Count, ($unlisted -join ', '))
    $fails += 'index'
}

# ── ④ 版本核对 ─────────────────────────────────────────────────────────────
function Get-VersionFrom($path, $pattern) {
    if (-not (Test-Path $path)) { return $null }
    $m = Select-String -Path $path -Pattern $pattern | Select-Object -First 1
    if (-not $m) { return $null }
    $mm = [regex]::Match($m.Line, '"([0-9]+\.[0-9]+\.[0-9]+)"')
    if ($mm.Success) { return $mm.Groups[1].Value }
    return $null
}
$vTauri = Get-VersionFrom (Join-Path $RepoRoot 'windows\src-tauri\tauri.conf.json') '"version"\s*:'
$vCargo = Get-VersionFrom (Join-Path $RepoRoot 'core\Cargo.toml') '^\s*version\s*='
$vGradle = Get-VersionFrom (Join-Path $RepoRoot 'android\app\build.gradle.kts') 'versionName\s*='
$vHarmony = Get-VersionFrom (Join-Path $RepoRoot 'harmony\AppScope\app.json5') '"versionName"\s*:'
if ([string]::IsNullOrWhiteSpace($ExpectedVersion)) { $ExpectedVersion = [string]$vTauri }
$versions = [ordered]@{ 'tauri.conf.json' = $vTauri; 'core/Cargo.toml' = $vCargo; 'build.gradle.kts' = $vGradle; 'AppScope/app.json5' = $vHarmony }
$badVer = @()
foreach ($k in $versions.Keys) { if ([string]$versions[$k] -ne $ExpectedVersion) { $badVer += ("{0}={1}" -f $k, $versions[$k]) } }
if (($badVer.Count -eq 0) -and -not [string]::IsNullOrWhiteSpace($ExpectedVersion)) {
    Write-Output ("[4/4] VERSION   : PASS  （四处均 {0}）" -f $ExpectedVersion)
    $passed++
} else {
    Write-Output ("[4/4] VERSION   : FAIL  期望 {0}，不符：{1}" -f $ExpectedVersion, ($badVer -join '; '))
    $fails += 'version'
}

Write-Output ("PUSH-READINESS-ITEMS={0}/4" -f $passed)
Write-Output ("PUSH-READINESS-CHECKS-END=text(+bytes),bytes(scope={0}),index(allowlist+baseline),version(4files)" -f $chkScope)
if ($fails.Count -eq 0) { Write-Output 'PUSH-READINESS=PASS'; exit 0 }
Write-Output ("PUSH-READINESS=FAIL ({0})" -f ($fails -join ','))
exit 1
