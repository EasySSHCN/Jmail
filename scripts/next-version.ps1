# next-version.ps1 — 读取版本号唯一来源，计算下一版本号（不落盘）
# 规范：Jmail/docs/08-engineering-release.md §7.1 / §8（UTF-8 BOM + PS5.1/pwsh 双兼容）
# 用法：powershell -File scripts\next-version.ps1 [-RepoRoot <path>]
# 输出：stdout 输出 nextVersion（如 0.1.1）；版本源缺失时 stderr 报错并 exit 2。
param(
    [string]$RepoRoot
)

$ErrorActionPreference = 'Stop'

# $PSScriptRoot 不可用于参数默认值（docs/08 §8.2），脚本体内解析
$ScriptRoot = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
if (-not $RepoRoot) { $RepoRoot = (Resolve-Path (Join-Path $ScriptRoot '..')).Path }

$VersionSource = Join-Path $RepoRoot 'windows\src-tauri\tauri.conf.json'

if (-not (Test-Path $VersionSource)) {
    # 显式 stderr + exit 2（避免 Write-Error 被 ErrorActionPreference=Stop 覆盖退出码）
    [Console]::Error.WriteLine("[next-version] 版本源缺失: $VersionSource")
    exit 2
}

$conf = Get-Content -Path $VersionSource -Raw -Encoding UTF8 | ConvertFrom-Json
$current = [string]$conf.version

if (-not $current -or $current -notmatch '^\d+\.\d+\.\d+$') {
    [Console]::Error.WriteLine("[next-version] 版本源 version 字段缺失或格式非法: '$current'")
    exit 2
}

$parts = $current.Split('.')
$major = [int]$parts[0]
$minor = [int]$parts[1]
$patch = [int]$parts[2]

# patch+1；patch 满 10 进位；minor 满 10 进位（docs/08 §7.1）
$patch = $patch + 1
if ($patch -ge 10) { $patch = 0; $minor = $minor + 1 }
if ($minor -ge 10) { $minor = 0; $major = $major + 1 }

$nextVersion = "$major.$minor.$patch"
Write-Output $nextVersion
exit 0
