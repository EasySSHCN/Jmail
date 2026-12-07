# Jmail 版本一致性校验（红线 5 / docs/08 §3-5、§4.2）
# 版本号唯一来源：windows/src-tauri/tauri.conf.json
# 比对：core/Cargo.toml（[workspace.package] version 优先，回退 [package] version）、android/app/build.gradle.kts versionName、harmony/AppScope/app.json5 versionName
# 退出码：0=一致 PASS；1=不一致（输出待同步清单）；2=文件缺失（警告降级，不误报）
# 兼容：Windows PowerShell 5.1 与 pwsh 7 双解释器（docs/08 §8）
param(
    [string]$RepoRoot,
    [switch]$Help
)

$ScriptRoot = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
if (-not $RepoRoot) { $RepoRoot = (Resolve-Path (Join-Path $ScriptRoot '..')).Path }

if ($Help) {
    Write-Host "用法：verify-version-sync.ps1 [-RepoRoot <仓库根>] [-Help]"
    Write-Host "校验四处版本号一致性；不一致 exit 1；文件缺失警告降级 exit 2。"
    exit 0
}

$ErrorActionPreference = 'Stop'

# ---------- 解析函数（全部纯文本/正则，PS5.1 兼容，无第三方依赖） ----------

function Get-TauriVersion {
    param([string]$Path)
    $raw = [System.IO.File]::ReadAllText($Path, [System.Text.Encoding]::UTF8)
    $cfg = $raw | ConvertFrom-Json
    if (-not $cfg.version) { return $null }
    return ([string]$cfg.version).Trim()
}

# Cargo.toml：优先取 [workspace.package] 段 version，不存在时回退 [package] 段 version
# R-20261204-031：core/Cargo.toml 为 cargo workspace 根（version 声明在 [workspace.package]）；
# 兼容传统单包形态（version 在 [package]）；两段并存时以 [workspace.package] 为准（非行序优先）。
function Get-CargoVersion {
    param([string]$Path)
    $lines = [System.IO.File]::ReadAllLines($Path, [System.Text.Encoding]::UTF8)
    $wsVersion = $null     # [workspace.package] version（优先）
    $pkgVersion = $null    # [package] version（回退）
    $section = ''
    foreach ($line in $lines) {
        $t = $line.Trim()
        if ($t -match '^\[(.+)\]$') {
            $section = $Matches[1]
            continue
        }
        if ($t -match '^version\s*=\s*"([^"]+)"') {
            if ($section -eq 'workspace.package' -and -not $wsVersion) { $wsVersion = $Matches[1].Trim() }
            elseif ($section -eq 'package' -and -not $pkgVersion)      { $pkgVersion = $Matches[1].Trim() }
        }
    }
    if ($wsVersion) { return $wsVersion }
    return $pkgVersion
}

# build.gradle（groovy）与 build.gradle.kts（kotlin DSL）：取第一个 versionName，兼容有无 '=' 分隔
function Get-GradleVersionName {
    param([string]$Path)
    $lines = [System.IO.File]::ReadAllLines($Path, [System.Text.Encoding]::UTF8)
    foreach ($line in $lines) {
        if ($line -match 'versionName\s*=?\s*"([^"]+)"') {
            return $Matches[1].Trim()
        }
    }
    return $null
}

# app.json5：versionName 键名可带可不带引号，值支持单双引号
function Get-Json5VersionName {
    param([string]$Path)
    $lines = [System.IO.File]::ReadAllLines($Path, [System.Text.Encoding]::UTF8)
    foreach ($line in $lines) {
        if ($line -match '"?versionName"?\s*:\s*["'']([^"'']+)["'']') {
            return $Matches[1].Trim()
        }
    }
    return $null
}

# ---------- 采集 ----------

$missingFiles = @()     # 缺失文件 → 降级 exit 2
$mismatchItems = @()    # 版本不一致 → exit 1
$okItems = @()

$targets = @(
    @{ Key = '唯一来源 tauri.conf.json version';      Rel = 'windows\src-tauri\tauri.conf.json' }
    @{ Key = 'core/Cargo.toml version（workspace.package 优先）'; Rel = 'core\Cargo.toml' }
    @{ Key = 'android/app/build.gradle.kts versionName';     Rel = 'android\app\build.gradle.kts' }
    @{ Key = 'harmony/AppScope/app.json5 versionName'; Rel = 'harmony\AppScope\app.json5' }
)

$versions = @{}
foreach ($t in $targets) {
    $p = Join-Path $RepoRoot $t.Rel
    if (-not (Test-Path $p)) {
        Write-Host ("[警告] 文件缺失（降级不误报）：{0} —— {1}" -f $t.Key, $t.Rel)
        $missingFiles += $t.Rel
        continue
    }
    $v = $null
    try {
        switch -Wildcard ($t.Rel) {
            '*tauri.conf.json' { $v = Get-TauriVersion      -Path $p }
            '*Cargo.toml'      { $v = Get-CargoVersion      -Path $p }
            '*build.gradle*'   { $v = Get-GradleVersionName -Path $p }
            '*app.json5'       { $v = Get-Json5VersionName  -Path $p }
        }
    } catch {
        Write-Host ("[警告] 解析失败（按缺失降级）：{0} —— {1}" -f $t.Rel, $_.Exception.Message)
        $missingFiles += $t.Rel
        continue
    }
    if (-not $v) {
        Write-Host ("[警告] 未解析到版本号（按缺失降级）：{0} —— {1}" -f $t.Key, $t.Rel)
        $missingFiles += $t.Rel
        continue
    }
    $versions[$t.Rel] = $v
}

# ---------- 判定 ----------

$baseRel = $targets[0].Rel
$baseVersion = $null
if ($versions.ContainsKey($baseRel)) { $baseVersion = $versions[$baseRel] }

foreach ($t in $targets | Select-Object -Skip 1) {
    $rel = $t.Rel
    if (-not $versions.ContainsKey($rel)) { continue }   # 缺失已记
    if ($baseVersion -and $versions[$rel] -eq $baseVersion) {
        $okItems += ("{0} = {1}" -f $rel, $versions[$rel])
    } else {
        $mismatchItems += [PSCustomObject]@{
            File    = $rel
            Expect  = $baseVersion
            Actual  = $versions[$rel]
        }
    }
}

# ---------- 输出 ----------

$stamp = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ss') + 'Z'
Write-Host ("[{0}] verify-version-sync 仓库根：{1}" -f $stamp, $RepoRoot)

if ($mismatchItems.Count -gt 0) {
    Write-Host "[失败] 版本不一致，待同步清单（唯一来源：windows/src-tauri/tauri.conf.json）：" -ForegroundColor Red
    foreach ($m in $mismatchItems) {
        Write-Host ("  - {0}：期望 {1}，实际 {2}" -f $m.File, $m.Expect, $m.Actual) -ForegroundColor Red
    }
    Write-Host "处置：先同步再构建（docs/08 §0-2、AGENTS.md 红线 5）。"
    exit 1
}

if ($missingFiles.Count -gt 0) {
    Write-Host "[降级] 存在缺失文件，无法完成全量校验（不误报为 PASS）：" -ForegroundColor Yellow
    foreach ($f in $missingFiles) { Write-Host ("  - 缺失/未解析：{0}" -f $f) -ForegroundColor Yellow }
    Write-Host "说明：骨架未就绪时为预期行为；CI 硬门禁阶段缺失即阻断（ci-windows 先行）。"
    exit 2
}

if ($baseVersion) {
    Write-Host ("[PASS] 四处版本一致：{0}" -f $baseVersion) -ForegroundColor Green
    foreach ($ok in $okItems) { Write-Host ("  - {0}" -f $ok) }
    exit 0
}

# 兜底：唯一来源与全部比对件均缺失（理论上已被上面 exit 2 覆盖）
Write-Host "[降级] 未采集到任何版本号。" -ForegroundColor Yellow
exit 2
