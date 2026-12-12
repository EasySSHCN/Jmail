# Jmail ohos NAPI cross-target check (T1 acceptance: cargo check for ohos target).
# Same env recipe as build-ohos.ps1 (NDK linker + cc-rs vars + openssl prebuilt), but `check`
# only (no link, no copy to entry/libs).
# Usage: pwsh -File check-ohos.ps1
param(
    [string]$Target = 'aarch64-unknown-linux-ohos'
)
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$ndk = 'C:\Program Files\Huawei\DevEco Studio\sdk\default\openharmony'
$tools = Join-Path $here '.tools'

if (-not (Test-Path "$ndk\native\llvm\bin\clang.exe")) { throw "DevEco NDK clang missing: $ndk" }

$env:OHOS_NDK_HOME = $ndk
$env:OPENSSL_NO_VENDOR = '1'
$env:OPENSSL_DIR = Join-Path $tools 'openssl-install'
$env:OPENSSL_STATIC = '1'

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

Push-Location $here
try {
    Write-Output "==> cargo check --target $Target -p jmail-core-ohos"
    $prevEap = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    & cargo check --target $Target -p jmail-core-ohos 2>&1 | ForEach-Object { "$_" }
    $code = $LASTEXITCODE
    $ErrorActionPreference = $prevEap
    Write-Output "==> cargo check exit=$code"
    if ($code -ne 0) { throw "cargo check exit=$code" }
} finally {
    Pop-Location
}
Write-Output 'CHECK OK'
