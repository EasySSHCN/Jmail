# Build the standalone NAPI symbol-scope probe so (x64 emulator evidence line).
#
# Source: jmail-core-ohos/probe.c compiled standalone with -DPROBE_STANDALONE=1.
# Result: entry/libs/x86_64/libjmail_probe.so -- pure C, zero HARD NAPI UND
# (all NAPI externs weak, guarded at runtime), so it dlopens with RTLD_NOW on
# the emulator even when the app namespace cannot resolve napi_* symbols.
# Triggered from EntryAbility.onWindowStageCreate via dynamic import
# (catchable on failure; does not break future arm64 builds that do not ship
# this so -- arm64 products stay untouched per task boundary).
param(
    [string]$OutDir = ''
)
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$ndk = 'C:\Program Files\Huawei\DevEco Studio\sdk\default\openharmony'
$clang = Join-Path $ndk 'native\llvm\bin\clang.exe'
$sysroot = Join-Path $ndk 'native\sysroot'
if (-not (Test-Path $clang)) { throw "clang not found: $clang" }
if (-not $OutDir) { $OutDir = Join-Path (Split-Path -Parent $here) 'entry\libs\x86_64' }
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$src = Join-Path $here 'jmail-core-ohos\probe.c'
$out = Join-Path $OutDir 'libjmail_probe.so'

& $clang --target=x86_64-linux-ohos --sysroot=$sysroot -D__MUSL__ `
    -DPROBE_STANDALONE=1 -O2 -fPIC -shared -Wno-format $src -o $out `
    '-lhilog_ndk.z'
if ($LASTEXITCODE -ne 0) { throw "clang probe so exit=$LASTEXITCODE" }
if (-not (Test-Path $out)) { throw "probe so missing: $out" }

$h = Get-FileHash $out -Algorithm SHA256
Write-Host ("==> probe so: {0}  ({1:N0} bytes)" -f $out, (Get-Item $out).Length)
Write-Host ("==> SHA256: {0}" -f $h.Hash)
$readobj = Join-Path $ndk 'native\llvm\bin\llvm-readobj.exe'
& $readobj --file-headers $out | Select-String 'Machine' | ForEach-Object { "==> arch: $($_.Line.Trim())" }
$nm = Join-Path $ndk 'native\llvm\bin\llvm-nm.exe'
& $nm -D $out | Select-String 'T ' | ForEach-Object { "==> export: $($_.Line.Trim())" }
& $nm -D $out | Select-String ' U | w ' | ForEach-Object { "==> und: $($_.Line.Trim())" }
Write-Host 'PROBE SO BUILD OK'
