# OpenSSL x86_64 prebuild for ohos emulator (equivalent of arm64 recipe, target swapped)
# Output: .tools/openssl-install-x64/lib/{libcrypto.a,libssl.a} + include/openssl
# Recipe: msys perl + PERL5LIB=/locale-libs (msys64\locale-libs module tree)
#         NDK clang --target=x86_64-linux-ohos --sysroot=<native\sysroot> -D__MUSL__
#         Configure linux-x86_64, no-shared static PIC, llvm-ar/llvm-ranlib
#         msys64 make (unix Makefile) -> make install_sw
param(
    [int]$Jobs = 8
)
$ErrorActionPreference = 'Stop'
$tools = Split-Path -Parent $MyInvocation.MyCommand.Path
$ndk = 'C:\Program Files\Huawei\DevEco Studio\sdk\default\openharmony'
# full source: openssl-src crate vendor tree (cfg-test is a TRUNCATED experiment tree - missing crypto/evp/*.c)
$src = '<USERPROFILE>/<USER>\.cargo\registry\src\index.crates.io-1949cf8c6b5b557f\openssl-src-300.6.1+3.6.3\openssl'
$srcX64 = Join-Path $tools 'openssl-src-x64'
$install = Join-Path $tools 'openssl-install-x64'
$perl = Join-Path $tools 'msys64\usr\bin\perl.exe'
$make = Join-Path $tools 'msys64\usr\bin\make.exe'
$llvmBin = 'C:\Program Files\Huawei\DevEco Studio\sdk\default\openharmony\native\llvm\bin'

# short path (8.3) to kill spaces, then normalize to FORWARD slashes:
# Makefile recipes run under msys /bin/sh, which eats backslashes -> use C:/PROGRA~1/... form
function Get-SlashPath([string]$p) {
    $fso = New-Object -ComObject Scripting.FileSystemObject
    return ($fso.GetFolder($p).ShortPath -replace '\\', '/')
}
$sysroot = Get-SlashPath (Join-Path $ndk 'native\sysroot')
$llvmBinS = Get-SlashPath (Join-Path $ndk 'native\llvm\bin')
$installS = ($install -replace '\\', '/')  # <USERPROFILE>/... no spaces

# 0) fresh copy of source tree (keep cfg-test untouched)
if (Test-Path $srcX64) { Remove-Item $srcX64 -Recurse -Force }
Copy-Item $src $srcX64 -Recurse
Get-ChildItem $srcX64 -Recurse -File | Where-Object { $_.Attributes -band [IO.FileAttributes]::ReadOnly } | ForEach-Object { $_.Attributes = $_.Attributes -band (-bnot [IO.FileAttributes]::ReadOnly) }

# 1) environment
$env:PERL5LIB = '/locale-libs'
$env:OPENSSL_SRC_PERL = $perl
$env:PERL = $perl
$env:PATH = (Join-Path $tools 'msys64\usr\bin') + ';C:\Program Files\Git\usr\bin;C:\Program Files\Git\bin;' + $env:PATH

# 2) Configure linux-x86_64
# PERL must be an msys-visible path for /bin/sh recipes: /usr/bin/perl.exe (msys64 root)
$clang = "$llvmBinS/clang.exe"
$ar = "$llvmBinS/llvm-ar.exe"
$ranlib = "$llvmBinS/llvm-ranlib.exe"
$cflags = "--target=x86_64-linux-ohos --sysroot=$sysroot -D__MUSL__ -O2 -fPIC -I" + ($srcX64 -replace "\\", "/") + "/include"
Write-Host "==> Configure linux-x86_64 (sysroot=$sysroot)"
Push-Location $srcX64
try {
    & $perl ./Configure linux-x86_64 `
        "--prefix=$installS" `
        "--openssldir=$installS/ssl" `
        no-shared no-module no-tests no-comp no-zlib no-zlib-dynamic `
        --libdir=lib no-ssl3 no-md2 no-rc5 no-weak-ssl-ciphers no-camellia no-idea no-seed `
        "CC=$clang" "CFLAGS=$cflags" "AR=$ar" "RANLIB=$ranlib" `
        PERL=/usr/bin/perl.exe
    if ($LASTEXITCODE -ne 0) { throw "Configure exit=$LASTEXITCODE" }

    # 3) make build_sw + install_sw (fallback install_dev: lib+include is all we need)
    Write-Host "==> make -j$Jobs build_sw"
    & $make "-j$Jobs" build_sw
    if ($LASTEXITCODE -ne 0) { throw "make build_sw exit=$LASTEXITCODE" }
    Write-Host "==> make install_sw"
    & $make install_sw
    if ($LASTEXITCODE -ne 0) {
        Write-Host "!! install_sw failed ($LASTEXITCODE), fallback to install_dev"
        & $make install_dev
        if ($LASTEXITCODE -ne 0) { throw "make install_dev exit=$LASTEXITCODE" }
    }
} finally {
    Pop-Location
}

# 4) verify output arch
foreach ($lib in 'libcrypto.a','libssl.a') {
    $p = Join-Path $install "lib\$lib"
    if (-not (Test-Path $p)) { throw "missing: $p" }
    & (Join-Path $llvmBin 'llvm-readobj.exe') --file-headers $p | Select-String 'Machine|Class' | ForEach-Object { "  $lib :: $($_.Line.Trim())" }
}
Write-Host 'OPENSSL-X64 BUILD OK'
