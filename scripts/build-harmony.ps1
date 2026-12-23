# Jmail HarmonyOS 构建脚本（docs/08 §4.1、docs/06）
# 步骤：探测 DevEco hvigor（DEVECO_SDK_HOME → DevEco 安装目录 → 工程内 hvigorw → PATH）
#       → hvigor assembleHap → 收集 .hap 产物
# 探测不到 → 明确报错并给出安装/配置指引（不静默失败）。
# 兼容：Windows PowerShell 5.1 与 pwsh 7 双解释器（docs/08 §8）
param(
    [string]$RepoRoot,
    [string]$HvigorPath,     # 显式指定 hvigorw 路径（bat/js），跳过自动探测
    [ValidateSet('release','debug')][string]$BuildMode = 'release',   # 2026-12-14：默认 release（debug 构建不适用于官网分发）
    [switch]$DryRun,
    [switch]$Help
)

$ScriptRoot = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
if (-not $RepoRoot) { $RepoRoot = (Resolve-Path (Join-Path $ScriptRoot '..')).Path }

if ($Help) {
    Write-Host "用法：build-harmony.ps1 [-RepoRoot <仓库根>] [-HvigorPath <hvigorw 路径>] [-BuildMode release|debug] [-DryRun] [-Help]"
    Write-Host "  默认 -BuildMode release（debug 构建的 HAP 带 buildMode=debug/debug=true，不适用于官网正式分发）。"
    Write-Host "产物：harmony\entry\build\default\outputs\default\*.hap（AGC 签名在 CI，docs/08 §4.3）。"
    exit 0
}

$ErrorActionPreference = 'Stop'
$harmonyDir = Join-Path $RepoRoot 'harmony'
if (-not (Test-Path $harmonyDir)) {
    Write-Host "[错误] 缺少工程目录：$harmonyDir（鸿蒙工程未就绪）。" -ForegroundColor Red
    exit 1
}

# ---------- hvigor 探测 ----------
$candidates = @()

if ($HvigorPath) { $candidates += $HvigorPath }

# 1) 环境变量 DEVECO_SDK_HOME（确认 SDK）及其兄弟安装目录
$devecoSdkHome = $env:DEVECO_SDK_HOME
if ($devecoSdkHome) {
    Write-Host ("[探测] DEVECO_SDK_HOME = {0}" -f $devecoSdkHome)
    # DevEco Studio 默认装在 SDK 目录上一级或同级 tools 下
    $sdkParent = Split-Path -Parent $devecoSdkHome
    $candidates += @(
        (Join-Path $sdkParent 'tools\hvigor\bin\hvigorw.bat'),
        (Join-Path $sdkParent 'tools\hvigor\bin\hvigorw.js')
    )
} else {
    Write-Host "[探测] 环境变量 DEVECO_SDK_HOME 未设置（建议设置后重试）。" -ForegroundColor Yellow
}

# 2) DevEco Studio 常见安装目录
$devEcoRoots = @(
    'C:\Program Files\Huawei\DevEco Studio',
    "$env:ProgramFiles\Huawei\DevEco Studio",
    "${env:ProgramFiles(x86)}\Huawei\DevEco Studio",
    'D:\Huawei\DevEco Studio',
    'C:\Huawei\DevEco Studio'
)
foreach ($r in $devEcoRoots) {
    if ($r) {
        $candidates += @(
            (Join-Path $r 'tools\hvigor\bin\hvigorw.bat'),
            (Join-Path $r 'tools\command-line-tools\bin\hvigorw.bat'),
            (Join-Path $r 'tools\node\node.exe')   # 标记位：配套 node，用于跑 hvigorw.js
        )
    }
}

# 3) 工程内 wrapper（DevEco 新建工程自带 hvigorw）
$candidates += @(
    (Join-Path $harmonyDir 'hvigorw.bat'),
    (Join-Path $harmonyDir 'hvigorw.js')
)

# PATH 兜底
$onPath = Get-Command hvigorw.bat -ErrorAction SilentlyContinue
if ($onPath) { $candidates += $onPath.Source }
$onPathJs = Get-Command hvigor -ErrorAction SilentlyContinue
if ($onPathJs) { $candidates += $onPathJs.Source }

$hvigor = $null
foreach ($c in $candidates) {
    if ($c -and (Test-Path $c)) {
        if ($c -notmatch 'node\.exe$') { $hvigor = $c; break }
    }
}

if (-not $hvigor) {
    Write-Host "[错误] 探测不到 DevEco hvigor（hvigorw）。已尝试顺序：" -ForegroundColor Red
    Write-Host "  1) 环境变量 DEVECO_SDK_HOME（当前：$(if ($devecoSdkHome) { $devecoSdkHome } else { '<未设置>' })）"
    Write-Host "  2) DevEco Studio 常见安装目录（C:\Program Files\Huawei\DevEco Studio 等）"
    Write-Host "  3) 工程内 hvigorw.bat / hvigorw.js（$harmonyDir）"
    Write-Host "  4) PATH 中的 hvigorw"
    Write-Host "指引：① 安装 DevEco Studio（含 command-line tools）；② 或设置 DEVECO_SDK_HOME；"
    Write-Host "      ③ 或用 -HvigorPath 显式指定 hvigorw 路径；④ CI 用 ubuntu + ohos-sdk runner（ci-harmony.yml）。"
    exit 1
}
Write-Host ("[探测] 使用 hvigorw：{0}" -f $hvigor)

# ---------- 构建 ----------
Write-Host ""
Write-Host "=== hvigor assembleHap ==="
Push-Location $harmonyDir
try {
    if ($hvigor -match '\.js$') {
        $node = $null
        foreach ($c in $candidates) { if ($c -match 'node\.exe$' -and (Test-Path $c)) { $node = $c; break } }
        if (-not $node) { $node = 'node' }
        Write-Host ("> {0} {1} assembleHap -p product=default -p buildMode={2}" -f $node, $hvigor, $BuildMode)
        if ($DryRun) {
            Write-Host ("[DryRun] 跳过实际构建。将执行：node hvigorw.js assembleHap -p product=default -p buildMode={0}" -f $BuildMode)
        } else {
            & $node $hvigor assembleHap -p product=default -p buildMode=$BuildMode
        }
    } else {
        Write-Host ("> {0} assembleHap -p product=default -p buildMode={1}" -f $hvigor, $BuildMode)
        if ($DryRun) {
            Write-Host ("[DryRun] 跳过实际构建。将执行：hvigor assembleHap -p product=default -p buildMode={0}" -f $BuildMode)
        } else {
            & $hvigor assembleHap -p product=default -p buildMode=$BuildMode
        }
    }
} finally { Pop-Location }
if (-not $DryRun -and $LASTEXITCODE -ne 0) {
    Write-Host ("[错误] hvigor assembleHap 失败（exit {0}）。" -f $LASTEXITCODE) -ForegroundColor Red
    exit $LASTEXITCODE
}

# ---------- 产物收集 ----------
Write-Host ""
Write-Host "=== HAP 产物清单 ==="
$outRoot = Join-Path $harmonyDir 'entry\build\default\outputs\default'
if (Test-Path $outRoot) {
    $haps = Get-ChildItem $outRoot -Filter *.hap -ErrorAction SilentlyContinue
    if ($haps) {
        foreach ($h in $haps) {
            $hash = Get-FileHash -Algorithm SHA256 -Path $h.FullName
            Write-Host ("  - {0}（{1:N0} 字节，SHA256 {2}...）" -f $h.Name, $h.Length, $hash.Hash.Substring(0, 16).ToLowerInvariant())
        }
    } else { Write-Host "  （无 .hap 产出——确认 module/product 配置）" }
} else { Write-Host "  （outputs 目录不存在——DryRun 或构建未执行）" }

Write-Host ""
Write-Host "[完成] build-harmony 结束。AGC 签名仅在 CI 发布流水线（release.yml，docs/08 §4.3）。"
exit 0
