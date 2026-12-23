# build-core-ohos.ps1 —— 交叉编译 Rust core 为鸿蒙 NAPI .so（docs/06 §4.1）
#
# 为什么需要它：`build-harmony.ps1` 只跑 hvigor 打包 `harmony/entry/libs/` 下**已有**的 .so，
# **不编译 Rust core**。core 代码改了（如 R-20261213-001）却不重跑本脚本，HAP 会变成
# "壳是新的、core 是旧的"——2026-12-14 实证：0.8.7 HAP 内 .so 与 jniLibs 同源但都不含 R-001 文案。
#
# 步骤：cargo build --release --target aarch64-unknown-linux-ohos → 落位 harmony/entry/libs/arm64-v8a/
#       → 复核（1）字节数（2）strings 命中给定关键字（默认 R-001 文案）
#
# 用法：powershell -NoProfile -ExecutionPolicy Bypass -File scripts\build-core-ohos.ps1 [-CheckString <关键字>] [-DryRun]
# 退出码：0 成功；1 编译失败；2 落位缺失；3 关键字未命中（判据不通过）

param(
    [string]$RepoRoot,
    [string]$CheckString = '含所有账户',
    [string[]]$ExtraCheckStrings = @('免费版规则总数上限'),
    [switch]$DryRun,
    [int]$MinFreeGB = 8,
    [int]$Jobs = 1   # 默认 -j1：内存紧张时避免并发 rustc 抢内存（项目协调 04:42 批）
)

$ErrorActionPreference = 'Stop'
$ScriptRoot = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
if (-not $RepoRoot) { $RepoRoot = (Resolve-Path (Join-Path $ScriptRoot '..')).Path }

# ── 资源判据（2026-12-14 立：不只数进程，看可用内存）──
$os = Get-CimInstance Win32_OperatingSystem
$freeGB = [math]::Round($os.FreePhysicalMemory / 1MB, 2)
$rustcN = (Get-CimInstance Win32_Process -Filter "Name='rustc.exe' OR Name='cargo.exe'" -ErrorAction SilentlyContinue | Measure-Object).Count
$linkN = (Get-CimInstance Win32_Process -Filter "Name='link.exe'" -ErrorAction SilentlyContinue | Measure-Object).Count
Write-Host ("[判据] freeGB={0} rustc/cargo={1} link={2}（门槛 free ≥ {3}GB）" -f $freeGB, $rustcN, $linkN, $MinFreeGB)
if ($freeGB -lt $MinFreeGB) {
    Write-Host ("[阻断] 可用内存 {0}GB < {1}GB 门槛——不启动交叉编译（避免与其它项目构建抢内存）" -f $freeGB, $MinFreeGB) -ForegroundColor Yellow
    exit 4
}

$crateDir = Join-Path $RepoRoot 'harmony\rust\jmail-core-ohos'
$libsDir = Join-Path $RepoRoot 'harmony\entry\libs\arm64-v8a'
$soName = 'libjmail_core_ohos.so'
$soPath = Join-Path $libsDir $soName
if (-not (Test-Path $crateDir)) { Write-Host "[错误] 缺 crate 目录 $crateDir"; exit 2 }

# ── OHOS C 工具链（zstd-sys 等 cc-rs crate 需要；2026-12-14 实证：不设则 "failed to find tool cc"）──
$ohosNative = Join-Path (Split-Path -Parent (Split-Path -Parent $env:DEVECO_SDK_HOME)) 'default\openharmony\native'
if (-not (Test-Path $ohosNative)) { $ohosNative = 'C:\Program Files\Huawei\DevEco Studio\sdk\default\openharmony\native' }
$ohosClang = Join-Path $ohosNative 'llvm\bin\aarch64-unknown-linux-ohos-clang.bat'
if (-not (Test-Path $ohosClang)) { $ohosClang = Join-Path $ohosNative 'llvm\bin\aarch64-unknown-linux-ohos-clang' }
$ohosClangExe = Join-Path $ohosNative 'llvm\bin\clang.exe'
$ohosAr = Join-Path $ohosNative 'llvm\bin\llvm-ar.exe'
$sysroot = Join-Path $ohosNative 'sysroot'
if (Test-Path $ohosClangExe) {
    $env:CC_aarch64_unknown_linux_ohos = $ohosClangExe
    $env:AR_aarch64_unknown_linux_ohos = $ohosAr
    # 空格陷阱（2026-12-14 实证）：cc-rs 按空白拆分 CFLAGS，"C:\Program Files\..." 会被切成
    # "C:\Program" + "Files\Huawei\DevEco" ⇒ clang 报 no such file。必须用 8.3 短路径。
    $fso = New-Object -ComObject Scripting.FileSystemObject
    $sysrootShort = $fso.GetFolder($sysroot).ShortPath
    $env:CFLAGS_aarch64_unknown_linux_ohos = "--target=aarch64-linux-ohos --sysroot=$sysrootShort -D__MUSL__"
    Write-Host ("[工具链] sysroot(8.3)={0}" -f $sysrootShort)
    Write-Host ("[工具链] CC={0} AR={1} sysroot={2}" -f $ohosClangExe, $ohosAr, $sysroot)
}
# ── OpenSSL vendored 的两条绕法（2026-12-14 实证：直接编会 "Command 'perl' not found"）──
# 优先 A：复用同目标（aarch64-linux-ohos）已编好的 OpenSSL 静态库，跳过 vendored 编译（最快）
# 回退 B：把 Git 自带 perl 加进 PATH，让 vendored 编译能跑（无需安装任何东西）
# 2026-12-14 项目协调 评审结论：不复用 %TEMP%（会被 EasyRDP ohos-deps 重写、也可能被磁盘清理）；
# 正确做法 = 先复制进项目 third_party\openssl-ohos-arm64\（10.4MB / 140 文件），OPENSSL_DIR 指向项目内副本。
# %TEMP% 只作为"首次导入来源"，导入后仅在 third_party 缺失时才回退读取。
$vendoredOpenssl = Join-Path $RepoRoot 'third_party\openssl-ohos-arm64'
$tempOpenssl = Join-Path $env:TEMP 'easyrdp-ohos-poc\openssl-ohos\install'
if (-not (Test-Path (Join-Path $vendoredOpenssl 'lib\libcrypto.a'))) {
    if (Test-Path (Join-Path $tempOpenssl 'lib\libcrypto.a')) {
        Write-Host ("[OpenSSL] third_party 缺失 → 从 %TEMP% 首次导入：{0}" -f $tempOpenssl) -ForegroundColor Yellow
        New-Item -ItemType Directory -Force -Path $vendoredOpenssl | Out-Null
        Copy-Item "$tempOpenssl\*" $vendoredOpenssl -Recurse -Force
    }
}
$reusableOpenssl = $vendoredOpenssl
# 稳定性判据（2026-12-14 实证）：该目录是 EasyRDP ohos-deps 的构建目标，会被反复重建；
# 只有"两个 .a 存在且 mtime 静止 ≥5 分钟"才复用，否则走 perl+vendored，绝不链半成品。
$reuseStable = $false
$cryptoA = Join-Path $reusableOpenssl 'lib\libcrypto.a'
$sslA = Join-Path $reusableOpenssl 'lib\libssl.a'
if ((Test-Path $cryptoA) -and (Test-Path $sslA)) {
    $ageMin = ((Get-Date) - (Get-Item $cryptoA).LastWriteTime).TotalMinutes
    $ageMin2 = ((Get-Date) - (Get-Item $sslA).LastWriteTime).TotalMinutes
    $minAge = [math]::Min($ageMin, $ageMin2)
    Write-Host ("[OpenSSL] 复用资产 mtime 静止 {0:N1} 分钟（门槛 ≥5 分钟）" -f $minAge)
    if ($minAge -ge 5) { $reuseStable = $true } else { Write-Host '[OpenSSL] 资产刚被改写，不复用（避免链半成品）' -ForegroundColor Yellow }
}
if ($reuseStable) {
    $env:OPENSSL_DIR = $reusableOpenssl
    $env:OPENSSL_STATIC = '1'
    # 关键：openssl-sys 默认优先 vendored bootstrap；必须显式关闭，才会使用 OPENSSL_DIR
    # （2026-12-14 实证：只设 OPENSSL_DIR 仍会走 vendored → "perl not found"）
    $env:OPENSSL_NO_VENDOR = '1'
    $env:OPENSSL_LIB_DIR = Join-Path $reusableOpenssl 'lib'
    $env:OPENSSL_INCLUDE_DIR = Join-Path $reusableOpenssl 'include'
    Write-Host ("[OpenSSL] 复用已编静态库：{0}（aarch64-linux-ohos；来源=EasyRDP 2026-12-14，跨项目同目标复用）" -f $reusableOpenssl)
} else {
    $gitPerl = 'C:\Program Files\Git\usr\bin'
    if (Test-Path (Join-Path $gitPerl 'perl.exe')) {
        $env:PATH = "$gitPerl;$env:PATH"
        Write-Host ("[OpenSSL] 复用库缺失 → 走 vendored 编译；已把 Git 自带 perl 加进 PATH：{0}" -f (Join-Path $gitPerl 'perl.exe'))
    } else {
        Write-Host '[OpenSSL] 警告：既无复用库、也无 perl —— vendored 编译会失败' -ForegroundColor Yellow
    }
}
# ── 脱敏：显式设 CARGO_TARGET_*_RUSTFLAGS（不依赖 .cargo/config.toml 的搜索位置）──
# 理由（项目协调 2026-12-14 提醒 + Jmail 实测）：`.cargo/config.toml` 只从 cargo **当前工作目录向上**搜索，
#   若 cargo 从别的目录启动 ⇒ 读不到那份 config ⇒ remap **静默不生效**（不报错，产物里路径还在）。
# 这里把 remap 直接放进环境变量，与 config.toml 双保险；sysroot 用 8.3 短路径以免 RUSTFLAGS 空格切分。
$rustflagsParts = @(
    '-C', 'link-arg=--target=aarch64-linux-ohos',
    '-C', ("link-arg=--sysroot={0}" -f $sysrootShort),
    '-C', 'link-arg=-D__MUSL__',
    '--remap-path-prefix=<BUILD_ROOT>=dev',
    '--remap-path-prefix=<BUILD_ROOT>=dev',
    '--remap-path-prefix=<BUILD_ROOT>/.cargo=cargo',
    '--remap-path-prefix=<BUILD_ROOT>\.cargo=cargo',
    '--remap-path-prefix=<USERPROFILE>/<USER>=~',
    '--remap-path-prefix=<USERPROFILE>/<USER>=~',
    ('--remap-path-prefix=<USERPROFILE>/<USER>/Documents/<WORKSPACE_ROOT>/<WORKSPACE>=workspace'),
    ('--remap-path-prefix=<USERPROFILE>/<USER>\Documents\<WORKSPACE_ROOT>\<WORKSPACE>=workspace'),
    ('--remap-path-prefix=<USERPROFILE>/<USER>/Documents/<WORKSPACE_ROOT>/<WORKSPACE>/Jmail=Jmail'),
    ('--remap-path-prefix=<USERPROFILE>/<USER>\Documents\<WORKSPACE_ROOT>\<WORKSPACE>\Jmail=Jmail')
)
$env:CARGO_TARGET_AARCH64_UNKNOWN_LINUX_OHOS_RUSTFLAGS = ($rustflagsParts -join ' ')
Write-Host ("[脱敏] CARGO_TARGET_AARCH64_UNKNOWN_LINUX_OHOS_RUSTFLAGS 已设（{0} 项，含 {1} 条 remap；顺序宽→窄）" -f $rustflagsParts.Count, (($rustflagsParts | Where-Object { $_ -like '--remap*' }).Count))
Write-Host "=== cargo build --release --target aarch64-unknown-linux-ohos ==="
if ($DryRun) { Write-Host '[DryRun] 跳过实际编译。'; exit 0 }

Push-Location $crateDir
& cargo build --release --target aarch64-unknown-linux-ohos -j $Jobs
$rc = $LASTEXITCODE
Pop-Location
if ($rc -ne 0) { Write-Host ("[错误] cargo 编译失败 rc={0}" -f $rc) -ForegroundColor Red; exit 1 }

# 产物可能在 crate/target 或 workspace target
# 2026-12-14 实证：crate 在 harmony\rust\jmail-core-ohos，target 落在 harmony\rust\target（workspace 根），
# 不在 crate 本地 —— 前三个候选全落空。用 cargo metadata 的 target_directory 最稳。
$metaJson = (& cargo metadata --format-version 1 --no-deps 2>$null) -join ""
$targetDir = $null
if ($metaJson) {
    try { $targetDir = ($metaJson | ConvertFrom-Json).target_directory } catch { }
}
$candidates = @()
if ($targetDir) { $candidates += (Join-Path $targetDir "aarch64-unknown-linux-ohos\release\$soName") }
$candidates += @(
    (Join-Path $RepoRoot "harmony\rust\target\aarch64-unknown-linux-ohos\release\$soName"),
    (Join-Path $crateDir "target\aarch64-unknown-linux-ohos\release\$soName"),
    (Join-Path $RepoRoot "target\aarch64-unknown-linux-ohos\release\$soName")
)
$built = $candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $built) {
    Write-Host ("[错误] 未找到编译产物，候选：" + ($candidates -join ' | ')) -ForegroundColor Red
    exit 2
}
Write-Host ("[产物] {0}  {1:N0} 字节" -f $built, (Get-Item $built).Length)

if (-not (Test-Path $libsDir)) { New-Item -ItemType Directory -Force -Path $libsDir | Out-Null }
Copy-Item $built $soPath -Force
Write-Host ("[落位] {0}  {1:N0} 字节  sha256={2}" -f $soPath, (Get-Item $soPath).Length, (Get-FileHash $soPath -Algorithm SHA256).Hash.ToLower())

# ── 内容判据：strings 必须命中（旧件会 0 命中 → 这就是今天抓到的假绿隐患）──
$bytes = [System.IO.File]::ReadAllBytes($soPath)
$text = [System.Text.Encoding]::UTF8.GetString($bytes)
$missing = @()
foreach ($pat in (@($CheckString) + $ExtraCheckStrings)) {
    $n = ([regex]::Matches($text, [regex]::Escape($pat))).Count
    Write-Host ("[复核] '{0}' 命中 {1} 次" -f $pat, $n)
    if ($n -eq 0) { $missing += $pat }
}
if ($missing.Count -gt 0) {
    Write-Host ("[失败] 关键字未命中：" + ($missing -join ', ') + " —— .so 可能未包含本次改动") -ForegroundColor Red
    exit 3
}
Write-Host 'CORE-OHOS-BUILD=PASS' -ForegroundColor Green
exit 0
