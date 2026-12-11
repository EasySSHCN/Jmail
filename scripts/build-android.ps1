# Jmail Android 构建脚本（docs/08 §4.1、docs/05）
# 步骤：探测 gradlew → :app:assembleCnRelease + :app:assembleGlobalRelease（cn/global 双 flavor）
#       → 汇总 per-ABI APK 产物清单（splits abi 由 android 工程侧声明）
# 兼容：Windows PowerShell 5.1 与 pwsh 7 双解释器（docs/08 §8）
param(
    [string]$RepoRoot,
    [string]$Flavors = 'cn,global',   # 逗号分隔的 flavor 列表
    [switch]$DryRun,
    [switch]$SkipMatrix,              # 仅限本地排障：跳过功能矩阵门禁（发布链不得使用）
    [switch]$Help
)

$ScriptRoot = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
if (-not $RepoRoot) { $RepoRoot = (Resolve-Path (Join-Path $ScriptRoot '..')).Path }

if ($Help) {
    Write-Host "用法：build-android.ps1 [-RepoRoot <仓库根>] [-Flavors cn,global] [-DryRun] [-SkipMatrix] [-Help]"
    Write-Host "产物：android\app\build\outputs\apk\<flavor>\release\*.apk（含 per-ABI splits）。"
    Write-Host "门禁：构建成功后强制跑 scripts\verify-mobile-matrix.ps1 -Scope android（A*/C* 代码形态断言 + per-ABI ≤30MB/无 universal），失败即 exit 1。"
    Write-Host "  -SkipMatrix 仅限本地排障使用；CI 与发布链不得指定。"
    exit 0
}

$ErrorActionPreference = 'Stop'
$androidDir = Join-Path $RepoRoot 'android'
$gradlew = Join-Path $androidDir 'gradlew.bat'

if (-not (Test-Path $gradlew)) {
    Write-Host "[错误] 未找到 Gradle wrapper：$gradlew" -ForegroundColor Red
    Write-Host "指引：① 由脚手架生成 android/ 工程后自带 gradlew.bat；② 或在 android\ 下执行 `gradle wrapper --gradle-version <版本占位>` 生成；③ CI 使用 ubuntu runner 时调用 ./gradlew（ci-android.yml）。"
    exit 1
}

$buildGradle = Join-Path $androidDir 'app\build.gradle'
$buildGradleKts = Join-Path $androidDir 'app\build.gradle.kts'
$gradleFile = if (Test-Path $buildGradle) { $buildGradle } elseif (Test-Path $buildGradleKts) { $buildGradleKts } else { $null }
if (-not $gradleFile) {
    Write-Host "[错误] 未找到 app 模块构建脚本（build.gradle / build.gradle.kts）。" -ForegroundColor Red
    exit 1
}

# flavor 声明存在性探测（仅提示，不阻断——flavor 由工程侧声明）
$gradleText = [System.IO.File]::ReadAllText($gradleFile, [System.Text.Encoding]::UTF8)
if ($gradleText -notmatch 'productFlavors' -and $gradleText -notmatch 'flavorDimensions') {
    Write-Host "[警告] $gradleFile 未声明 productFlavors/flavorDimensions —— cn/global 双 flavor 由 android 工程侧落地（docs/05）；当前任务将按普通 assembleRelease 执行。" -ForegroundColor Yellow
}
if ($gradleText -notmatch 'splits\s*\{') {
    Write-Host "[提示] 未检测到 abi splits 配置：per-ABI APK 由工程侧 splits { abi { ... } } 声明（docs/05）；缺失时仅出 universal APK。" -ForegroundColor Yellow
}

# 组装 gradle 任务
$flavorList = $Flavors.Split(',') | ForEach-Object { $_.Trim() } | Where-Object { $_ }
$tasks = @()
foreach ($f in $flavorList) {
    $cap = $f.Substring(0, 1).ToUpperInvariant() + $f.Substring(1)
    $tasks += (':app:assemble{0}Release' -f $cap)
}
if (-not $tasks) { $tasks = @(':app:assembleRelease') }

Write-Host ""
Write-Host ("=== gradlew {0} ===" -f ($tasks -join ' '))
Push-Location $androidDir
try {
    Write-Host ("> {0} {1}" -f $gradlew, ($tasks -join ' '))
    if ($DryRun) {
        Write-Host "[DryRun] 跳过实际构建。"
        $global:LASTEXITCODE = 0
    } else {
        & $gradlew @tasks
    }
} finally { Pop-Location }
if (-not $DryRun -and $LASTEXITCODE -ne 0) {
    Write-Host ("[错误] gradle 构建失败（exit {0}）。" -f $LASTEXITCODE) -ForegroundColor Red
    exit $LASTEXITCODE
}

# ---------- 产物汇总 ----------
Write-Host ""
Write-Host "=== APK 产物清单（per-ABI） ==="
$outRoot = Join-Path $androidDir 'app\build\outputs\apk'
if (Test-Path $outRoot) {
    $apks = Get-ChildItem $outRoot -Recurse -Filter *.apk -ErrorAction SilentlyContinue
    if ($apks) {
        foreach ($a in $apks) {
            $h = Get-FileHash -Algorithm SHA256 -Path $a.FullName
            Write-Host ("  - {0}（{1:N0} 字节，SHA256 {2}...）" -f $a.FullName.Substring($RepoRoot.Length + 1), $a.Length, $h.Hash.Substring(0, 16).ToLowerInvariant())
        }
    } else {
        Write-Host "  （无 APK 产出——确认 flavor 名称与 assemble 任务）"
    }
} else {
    Write-Host "  （outputs\apk 目录不存在——DryRun 或构建未执行）"
}

# ---------- 功能矩阵门禁（scripts/verify-mobile-matrix.ps1，失败即 fail-closed） ----------
# 2026-12-11 门禁真实化：矩阵脚本此前全仓无调用方（只有自身注释声称「发布流程第 4 步调用」），
# 功能断言根本不进门禁。此处接进 Android 构建出口——构建成功 ≠ 可发布，矩阵必须同时 PASS。
Write-Host ""
if ($SkipMatrix) {
    Write-Host "[跳过] -SkipMatrix：未执行功能矩阵门禁（仅限本地排障，发布/CI 不得跳过）。" -ForegroundColor Yellow
} else {
    $matrixScript = Join-Path $ScriptRoot 'verify-mobile-matrix.ps1'
    if (-not (Test-Path $matrixScript)) {
        Write-Host ("[错误] 功能矩阵门禁脚本缺失：{0}" -f $matrixScript) -ForegroundColor Red
        exit 1
    }
    Write-Host "=== 功能矩阵门禁（-Scope android：A*/C*/H09 NAPI + per-ABI 体积与结构） ==="
    & $matrixScript -RepoRoot $RepoRoot -Scope android
    $matrixExit = $LASTEXITCODE
    if ($matrixExit -ne 0) {
        Write-Host ("[错误] 功能矩阵门禁未通过（exit {0}）：本次产物不得进入发布链。" -f $matrixExit) -ForegroundColor Red
        exit 1
    }
    Write-Host "[门禁] 功能矩阵 PASS。"
}

Write-Host ""
Write-Host "[完成] build-android 结束。商店签名：Play App Signing 托管（AAB），国内商店用上架 APK（docs/08 §4.3）。"
exit 0
