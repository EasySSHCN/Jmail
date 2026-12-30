# Jmail 鸿蒙 NAPI 交叉编译脚本（开发阶段 开发阶段）
# 配方（四坑全修）：
#   ① M0 链接器配方（.cargo/config.toml）+ OHOS_NDK_HOME
#   ② cc-rs 显式 CC/AR/CFLAGS（按 target；8.3 短路径消空格）
#   ③ 便携 Strawberry Perl 5.40.5.1（.tools/perl，模块树已拷 .tools/perl-locale）
#   ④ openssl-src linux-aarch64 目标拒 MSWin32 perl → OPENSSL_SRC_PERL/PERL 切 git msys perl
#      + PERL5LIB（msys 风格 /b/... 冒号分隔）注入 Strawberry 纯 Perl 模块（Locale/ExtUtils/IPC/Text/Pod/Params）
# 用法：pwsh -File build-ohos.ps1 [-BuildProfile release|debug] [-SkipCopy]
# 产物：harmony/entry/libs/arm64-v8a/libjmail_core_ohos.so
param(
    [string]$BuildProfile = 'release',
    [switch]$SkipCopy
)
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$ndk = 'C:\Program Files\Huawei\DevEco Studio\sdk\default\openharmony'
$tools = Join-Path $here '.tools'
$perlHome = Join-Path $tools 'perl'
$gitPerl = Join-Path $tools 'msys64\usr\bin\perl.exe'

# ── 前置检查 ──
if (-not (Test-Path "$ndk\native\llvm\bin\clang.exe")) { throw "DevEco NDK clang 未找到: $ndk" }
if (-not (Test-Path $gitPerl)) { throw "git msys perl 未找到: $gitPerl" }
$modsDir = Join-Path $tools 'perl-locale'
if (-not (Test-Path (Join-Path $modsDir 'Locale\Maketext.pm'))) { throw "perl 模块补链目录缺失: $modsDir" }

# ── 环境变量（C 构建链发现通道）──
# msys 风格 PERL5LIB（冒号分隔）：Strawberry 纯 Perl 模块树 → git msys perl 可用（版本无关纯模块）
$env:PERL5LIB = '/locale-libs'  # msys root 相对路径（git fork runtime cygdrive 前缀为 /cygdrive，/b 形式无效）
$env:OPENSSL_SRC_PERL = $gitPerl
$env:PERL = $gitPerl
$env:OHOS_NDK_HOME = $ndk
$env:PATH = (Join-Path $tools 'msys64\usr\bin') + ';C:\Program Files\Git\usr\bin;C:\Program Files\Git\bin;' + $env:PATH

# ── cc-rs 显式编译器（8.3 短路径消空格）──
function Get-ShortPath([string]$p) {
    $fso = New-Object -ComObject Scripting.FileSystemObject
    return $fso.GetFolder($p).ShortPath
}
$sysroot = Get-ShortPath (Join-Path $ndk 'native\sysroot')
$llvmBin = Get-ShortPath (Join-Path $ndk 'native\llvm\bin')
$env:CC_aarch64_unknown_linux_ohos = Join-Path $llvmBin 'clang.exe'
$env:CXX_aarch64_unknown_linux_ohos = Join-Path $llvmBin 'clang++.exe'
$env:AR_aarch64_unknown_linux_ohos = Join-Path $llvmBin 'llvm-ar.exe'
$env:CFLAGS_aarch64_unknown_linux_ohos = "--target=aarch64-linux-ohos --sysroot=$sysroot -D__MUSL__"
$env:CXXFLAGS_aarch64_unknown_linux_ohos = "--target=aarch64-linux-ohos --sysroot=$sysroot -D__MUSL__"
$env:OPENSSL_NO_VENDOR = '1'   # vendored 旁路：openssl-src make 阶段 Windows host 路径形态冲突 → 手工 msys 预构建
$env:OPENSSL_DIR = Join-Path $tools 'openssl-install'  # 预构建产物（libcrypto.a/libssl.a + 144 头，clang 15 linux-aarch64 + ohos sysroot）
$env:OPENSSL_STATIC = '1'

# ── 编译 ──
Push-Location $here
try {
    Write-Host "==> cargo build --$BuildProfile --target aarch64-unknown-linux-ohos -p jmail-core-ohos"
    # PS 5.1：EAP=Stop 会把原生程序 stderr 进度行当 terminating error —— cargo 段局部降级
    $prevEap = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    & cargo build --$BuildProfile --target aarch64-unknown-linux-ohos -p jmail-core-ohos 2>&1 | ForEach-Object { "$_" }
    $cargoExit = $LASTEXITCODE
    $ErrorActionPreference = $prevEap
    if ($cargoExit -ne 0) { throw "cargo build exit=$cargoExit" }
} finally {
    Pop-Location
}

$so = Join-Path $here "target\aarch64-unknown-linux-ohos\$BuildProfile\libjmail_core_ohos.so"
if (-not (Test-Path $so)) { throw "产物缺失: $so" }
$soInfo = Get-Item $so
Write-Host ("==> so 产出: {0}  ({1:N0} bytes)" -f $so, $soInfo.Length)

if (-not $SkipCopy) {
    $destDir = Join-Path (Split-Path -Parent $here) 'entry\libs\arm64-v8a'
    New-Item -ItemType Directory -Force -Path $destDir | Out-Null
    $dest = Join-Path $destDir 'libjmail_core_ohos.so'
    Copy-Item $so $dest -Force
    $h = Get-FileHash $dest -Algorithm SHA256
    Write-Host ("==> 落位: {0}" -f $dest)
    Write-Host ("==> SHA256: {0}" -f $h.Hash)
}
Write-Host 'BUILD OK'
