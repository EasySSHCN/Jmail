# Jmail ohos NAPI cross build for x86_64 (DevEco emulator ABI) - variant of build-ohos.ps1
# Differences vs arm64 recipe:
#   1. OPENSSL_DIR -> .tools/openssl-install-x64 (x86_64 prebuild, NOT the aarch64 one)
#   2. cc-rs env keys: CC_x86_64_unknown_linux_ohos / CFLAGS_x86_64_unknown_linux_ohos ...
#   3. CFLAGS target triple: --target=x86_64-linux-ohos (sysroot/musl identical)
#   4. cargo --target x86_64-unknown-linux-ohos; product -> entry/libs/x86_64/
# Usage: pwsh -File build-ohos-x64.ps1 [-BuildProfile release|debug] [-SkipCopy]
param(
    [string]$BuildProfile = 'release',
    [switch]$SkipCopy
)
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$ndk = 'C:\Program Files\Huawei\DevEco Studio\sdk\default\openharmony'
$tools = Join-Path $here '.tools'
$gitPerl = Join-Path $tools 'msys64\usr\bin\perl.exe'

if (-not (Test-Path "$ndk\native\llvm\bin\clang.exe")) { throw "DevEco NDK clang not found: $ndk" }
if (-not (Test-Path $gitPerl)) { throw "git msys perl not found: $gitPerl" }
$opensslX64 = Join-Path $tools 'openssl-install-x64'
if (-not (Test-Path "$opensslX64\lib\libssl.a")) { throw "openssl x64 prebuild missing: run build-openssl-x64.ps1 first" }

# perl chain (same as arm64; openssl C parts here are prebuilt so mostly unused, keep for safety)
$env:PERL5LIB = '/locale-libs'
$env:OPENSSL_SRC_PERL = $gitPerl
$env:PERL = $gitPerl
$env:OHOS_NDK_HOME = $ndk
$env:PATH = (Join-Path $tools 'msys64\usr\bin') + ';C:\Program Files\Git\usr\bin;C:\Program Files\Git\bin;' + $env:PATH

function Get-ShortPath([string]$p) {
    $fso = New-Object -ComObject Scripting.FileSystemObject
    return $fso.GetFolder($p).ShortPath
}
$sysroot = Get-ShortPath (Join-Path $ndk 'native\sysroot')
$llvmBin = Get-ShortPath (Join-Path $ndk 'native\llvm\bin')
$env:CC_x86_64_unknown_linux_ohos = Join-Path $llvmBin 'clang.exe'
$env:CXX_x86_64_unknown_linux_ohos = Join-Path $llvmBin 'clang++.exe'
$env:AR_x86_64_unknown_linux_ohos = Join-Path $llvmBin 'llvm-ar.exe'
$env:CFLAGS_x86_64_unknown_linux_ohos = "--target=x86_64-linux-ohos --sysroot=$sysroot -D__MUSL__"
$env:CXXFLAGS_x86_64_unknown_linux_ohos = "--target=x86_64-linux-ohos --sysroot=$sysroot -D__MUSL__"
$env:OPENSSL_NO_VENDOR = '1'
$env:OPENSSL_DIR = $opensslX64
$env:OPENSSL_STATIC = '1'

Push-Location $here
try {
    Write-Host "==> cargo build --$BuildProfile --target x86_64-unknown-linux-ohos -p jmail-core-ohos"
    $prevEap = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    & cargo build --$BuildProfile --target x86_64-unknown-linux-ohos -p jmail-core-ohos 2>&1 | ForEach-Object { "$_" }
    $cargoExit = $LASTEXITCODE
    $ErrorActionPreference = $prevEap
    if ($cargoExit -ne 0) { throw "cargo build exit=$cargoExit" }
} finally {
    Pop-Location
}

$so = Join-Path $here "target\x86_64-unknown-linux-ohos\$BuildProfile\libjmail_core_ohos.so"
if (-not (Test-Path $so)) { throw "product missing: $so" }
$soInfo = Get-Item $so
Write-Host ("==> so built: {0}  ({1:N0} bytes)" -f $so, $soInfo.Length)

if (-not $SkipCopy) {
    $destDir = Join-Path (Split-Path -Parent $here) 'entry\libs\x86_64'
    New-Item -ItemType Directory -Force -Path $destDir | Out-Null
    $dest = Join-Path $destDir 'libjmail_core_ohos.so'
    Copy-Item $so $dest -Force
    $h = Get-FileHash $dest -Algorithm SHA256
    Write-Host ("==> placed: {0}" -f $dest)
    Write-Host ("==> SHA256: {0}" -f $h.Hash)
    # verify EM arch of the placed so
    $readobj = 'C:\Program Files\Huawei\DevEco Studio\sdk\default\openharmony\native\llvm\bin\llvm-readobj.exe'
    & $readobj --file-headers $dest | Select-String 'Machine' | ForEach-Object { "==> arch: $($_.Line.Trim())" }
}
Write-Host 'BUILD OK'
