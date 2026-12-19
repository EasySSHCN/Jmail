# verify-splitter-layout.ps1 -- splitter drag adjacent-only reallocation verification (2026-12-19)
#   1) type check: npx tsc --noEmit (windows/src) + stub tsc
#   2) behavior: stage store.ts as _store.verify_split.ts (api/event imports -> verify stubs),
#      bundle verify/run_splitter.ts with esbuild, run under node.
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-splitter-layout.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$ui = Join-Path $root 'windows\src'
$src = Join-Path $ui 'src'
$vd = Join-Path $ui 'verify'
$stage = Join-Path $src '_store.verify_split.ts'

Push-Location $ui
& npx tsc --noEmit
$tscRc = $LASTEXITCODE
Pop-Location
Write-Output ("TSC-EXIT={0}" -f $tscRc)
if ($tscRc -ne 0) {
    Write-Output ("SPLITTER-VERIFY=FAIL(tsc={0})" -f $tscRc)
    exit 4
}

Push-Location $ui
& npx tsc --noEmit --skipLibCheck --moduleResolution bundler --module esnext --target es2021 verify/close_stub.ts
$stubRc = $LASTEXITCODE
Pop-Location
Write-Output ("STUB-TSC-EXIT={0}" -f $stubRc)
if ($stubRc -ne 0) {
    Write-Output ("SPLITTER-VERIFY=FAIL(stub-tsc={0})" -f $stubRc)
    exit 5
}

$t = [IO.File]::ReadAllText((Join-Path $src 'store.ts'), (New-Object Text.UTF8Encoding($false)))
$t = $t.Replace('from "./api/client"', 'from "../verify/close_stub"').Replace('from "@tauri-apps/api/event"', 'from "../verify/stub_event"')
[IO.File]::WriteAllText($stage, $t, (New-Object Text.UTF8Encoding($false)))

try {
    $esb = Get-ChildItem -Path (Join-Path $ui 'node_modules\.pnpm') -Recurse -Filter 'esbuild.exe' -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $esb) {
        Write-Error 'esbuild not found (expected windows/src/node_modules/.pnpm/@esbuild+*/node_modules/@esbuild/*/esbuild.exe)'
        exit 2
    }
    $bundle = Join-Path $env:TEMP 'jmail-verify-splitter.mjs'
    & $esb.FullName (Join-Path $vd 'run_splitter.ts') --bundle --platform=node --format=esm "--outfile=$bundle" --log-level=warning
    if ($LASTEXITCODE -ne 0) {
        Write-Error ("esbuild failed: {0}" -f $LASTEXITCODE)
        exit 3
    }
    node $bundle
    $rc = $LASTEXITCODE
} finally {
    Remove-Item $stage -Force -ErrorAction SilentlyContinue
}
if ($rc -eq 0) { Write-Output 'SPLITTER-VERIFY=PASS' } else { Write-Output 'SPLITTER-VERIFY=FAIL' }
exit $rc
