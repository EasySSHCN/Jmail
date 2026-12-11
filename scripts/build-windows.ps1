# Jmail Windows 构建脚本（docs/08 §4.2、docs/04 §2/§3）
# 步骤：前端依赖安装（pnpm 优先 / npm 回退）→ npx tauri build（单 exe，bundle.targets=["none"]）
#       → core 单测（cargo test --workspace）→ 产物收集 → Get-FileHash SHA256SUMS
# 签名纪律：本地构建不签名，签名只在 CI（docs/04 §7.2）。
# 兼容：Windows PowerShell 5.1 与 pwsh 7 双解释器（docs/08 §8）
param(
    [string]$RepoRoot,
    [string]$OutputDir,      # 默认 <RepoRoot>\dist\windows
    [switch]$SkipTests,      # 跳过 core 单测（CI 分离跑时用）
    [switch]$DryRun,         # 只打印将执行的命令，不实际构建
    [switch]$Help
)

$ScriptRoot = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
if (-not $RepoRoot) { $RepoRoot = (Resolve-Path (Join-Path $ScriptRoot '..')).Path }

if ($Help) {
    Write-Host "用法：build-windows.ps1 [-RepoRoot <仓库根>] [-OutputDir <产物目录>] [-SkipTests] [-DryRun] [-Help]"
    Write-Host "产物：dist\windows\Jmail.exe + SHA256SUMS；本地构建不签名（签名在 CI，docs/04 §7.2）。"
    exit 0
}

$ErrorActionPreference = 'Stop'
$windowsDir = Join-Path $RepoRoot 'windows'
if (-not (Test-Path (Join-Path $windowsDir 'src\package.json'))) {
    Write-Host "[错误] 缺少 $windowsDir\package.json —— Tauri2 壳工程未就绪（并行 agent 建树中）。" -ForegroundColor Red
    Write-Host "指引：等待 windows/ 脚手架就绪后重试；本脚本不代建工程文件。"
    exit 1
}
$confPath = Join-Path $RepoRoot 'windows\src-tauri\tauri.conf.json'
if (-not (Test-Path $confPath)) {
    Write-Host "[错误] 缺少版本号唯一来源 $confPath 。" -ForegroundColor Red
    exit 1
}

if (-not $OutputDir) { $OutputDir = Join-Path $RepoRoot 'dist\windows' }

function Invoke-Step {
    param([string]$Title, [scriptblock]$Body)
    Write-Host ""
    Write-Host ("=== {0} ===" -f $Title)
    & $Body
    if ($LASTEXITCODE -ne 0 -and $LASTEXITCODE -ne $null) {
        Write-Host ("[错误] 步骤失败（exit {0}）：{1}" -f $LASTEXITCODE, $Title) -ForegroundColor Red
        exit $LASTEXITCODE
    }
}

# ---------- 1. 前端依赖 ----------
$pkgMgr = $null
if (Get-Command pnpm -ErrorAction SilentlyContinue) {
    $pkgMgr = 'pnpm install'
} elseif (Get-Command npm -ErrorAction SilentlyContinue) {
    $pkgMgr = 'npm install'
    Write-Host "[提示] 未检测到 pnpm，回退 npm（02 §2.2 首选 pnpm，建议安装）。" -ForegroundColor Yellow
} else {
    Write-Host "[错误] 未检测到 pnpm/npm，请先安装 Node.js 与包管理器。" -ForegroundColor Red
    exit 1
}

Invoke-Step '1/4 前端依赖安装' -Body {
    Push-Location (Join-Path $windowsDir "src")
    try {
        Write-Host ("> {0}（工作目录 windows\src\）" -f $pkgMgr)
        if ($DryRun) { Write-Host "[DryRun] 跳过实际安装。" } else { Invoke-Expression $pkgMgr }
    } finally { Pop-Location }
}

# ---------- 2/5. 前端构建（tsc && vite build → src\dist）——beforeBuildCommand 为空，必须先显式构建前端（W35 出包链路纪律） ----------
Invoke-Step '2/5 前端构建（tsc && vite build）' -Body {
    Push-Location (Join-Path $windowsDir "src")
    try {
        Write-Host "> pnpm run build（工作目录 windows\src，产物 src\dist）"
        if ($DryRun) { Write-Host "[DryRun] 跳过实际构建。" } else { pnpm run build }
    } finally { Pop-Location }
}

# ---------- 3/5. tauri build（CLI 在 windows\src\node_modules，就近解析；向上发现 src-tauri；frontendDist=../src/dist） ----------
Invoke-Step '3/5 npx tauri build' -Body {
    Push-Location (Join-Path $windowsDir "src-tauri")
    try {
        Write-Host "> tauri.cmd build（从 src-tauri 跑 + CLI 绝对路径指向 src\node_modules——CLI 不向上搜父目录，两陷阱都绕开）"
        if ($DryRun) { Write-Host "[DryRun] 跳过实际构建。" } else { & (Join-Path $windowsDir "src\node_modules\.bin\tauri.cmd") build }
    } finally { Pop-Location }
}

# ---------- 3. core 单测 ----------
if (-not $SkipTests) {
    Invoke-Step '4/5 core 单测（cargo test --workspace）' -Body {
        $coreDir = Join-Path $RepoRoot 'core'
        if (-not (Test-Path (Join-Path $coreDir 'Cargo.toml'))) {
            Write-Host "[警告] core\Cargo.toml 缺失，跳过单测（骨架未就绪，不阻断本地冒烟）。" -ForegroundColor Yellow
            $global:LASTEXITCODE = 0
            return
        }
        Push-Location $coreDir
        try {
            Write-Host "> cargo test --workspace"
            if ($DryRun) { Write-Host "[DryRun] 跳过实际测试。" } else { cargo test --workspace }
        } finally { Pop-Location }
    }
} else {
    Write-Host "=== 3/4 单测已跳过（-SkipTests） ==="
}

# ---------- 4. 产物收集 + SHA256SUMS ----------
Invoke-Step '5/5 产物收集 + SHA256SUMS' -Body {
    $exe = Join-Path $RepoRoot 'windows\src-tauri\target\release\Jmail.exe'
    if (-not $DryRun) {
        if (-not (Test-Path $exe)) {
            Write-Host ("[错误] 产物不存在：{0}（检查 tauri build 日志与 productName）" -f $exe) -ForegroundColor Red
            exit 1
        }
    }
    New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null
    if (-not $DryRun) {
        $outExe = Join-Path $OutputDir 'Jmail.exe'
        Copy-Item $exe -Destination $outExe -Force
        # 产物层脱敏（等长替换）：vendored OpenSSL 的 OPENSSLDIR/ENGINESDIR/MODULESDIR 与
        # Rust panic location 会把构建期绝对路径烧进 exe，strip 也去不掉，只能在产物层抹平。
        $desens = Join-Path $ScriptRoot 'desensitize-exe.ps1'
        if (Test-Path $desens) {
            & $desens -ExePath $outExe -RepoRoot $RepoRoot
            if ($LASTEXITCODE -ne 0) { Write-Host '[错误] 产物脱敏未通过（发布强制门禁，docs/08 §7.3）' -ForegroundColor Red; exit 1 }
        } else {
            Write-Host '[错误] 缺少 scripts/desensitize-exe.ps1（发布强制脱敏门禁）' -ForegroundColor Red
            exit 1
        }
        $sums = Get-ChildItem $OutputDir -File | Where-Object { $_.Name -ne 'SHA256SUMS' } |
            Get-FileHash -Algorithm SHA256 |
            ForEach-Object { "{0}  {1}" -f $_.Hash.ToLowerInvariant(), (Split-Path -Leaf $_.Path) }
        $sumsText = ($sums -join "`r`n") + "`r`n"
        [System.IO.File]::WriteAllText((Join-Path $OutputDir 'SHA256SUMS'), $sumsText, (New-Object System.Text.UTF8Encoding $true))
        Write-Host ("[完成] 产物与校验和已就绪：{0}" -f $OutputDir)
        Get-ChildItem $OutputDir -File | ForEach-Object { Write-Host ("  - {0}（{1:N0} 字节）" -f $_.Name, $_.Length) }
    } else {
        Write-Host ("[DryRun] 将收集 {0} → {1} 并生成 SHA256SUMS。" -f $exe, $OutputDir)
    }
    $global:LASTEXITCODE = 0
}

Write-Host ""
Write-Host "[完成] build-windows 全流程结束。签名提醒：本地不签名，EV 签名只在 CI（docs/04 §7.2）。"
exit 0
