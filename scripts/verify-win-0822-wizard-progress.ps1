# verify-win-0822-wizard-progress.ps1 -- Jmail Windows 0.8.22 R-20261221-001 (wizard first-sync progress bar) verification
#   1) main type check: npx tsc --noEmit (windows/src)
#   2) runner standalone type check (pure-fn + source-level assertions)
#   3) behavior: bundle verify/run_0822_wizard_progress.ts with esbuild, run under node
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-win-0822-wizard-progress.ps1
# ASCII-only on purpose (PS 5.1 safe without BOM).
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$ui = Join-Path $root 'windows\src'
$vd = Join-Path $ui 'verify'

# -- 1) main type check ------------------------------------------------------
Push-Location $ui
& npx tsc --noEmit
$tscRc = $LASTEXITCODE
Pop-Location
Write-Output ("TSC-EXIT={0}" -f $tscRc)
if ($tscRc -ne 0) {
    Write-Output ("WIZARD-PROGRESS-VERIFY=FAIL(tsc={0})" -f $tscRc)
    exit 4
}

# -- 2) runner standalone type check -----------------------------------------
Push-Location $ui
& npx tsc --noEmit --skipLibCheck --moduleResolution bundler --module esnext --target es2021 --strict --esModuleInterop verify/run_0822_wizard_progress.ts
$stubRc = $LASTEXITCODE
Pop-Location
Write-Output ("RUNNER-TSC-EXIT={0}" -f $stubRc)
if ($stubRc -ne 0) {
    Write-Output ("WIZARD-PROGRESS-VERIFY=FAIL(runner-tsc={0})" -f $stubRc)
    exit 5
}

# -- 3) behavior verification ------------------------------------------------
$esb = Get-ChildItem -Path (Join-Path $ui 'node_modules\.pnpm') -Recurse -Filter 'esbuild.exe' -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $esb) {
    Write-Error 'esbuild not found (expected windows/src/node_modules/.pnpm/@esbuild+*/node_modules/@esbuild/*/esbuild.exe)'
    exit 2
}
$bundle = Join-Path $env:TEMP 'jmail-verify-0822-wizard-progress.mjs'
& $esb.FullName (Join-Path $vd 'run_0822_wizard_progress.ts') --bundle --platform=node --format=esm "--outfile=$bundle" --log-level=warning
if ($LASTEXITCODE -ne 0) {
    Write-Output ("WIZARD-PROGRESS-VERIFY=FAIL(esbuild={0})" -f $LASTEXITCODE)
    exit 3
}
node $bundle $root
$rc = $LASTEXITCODE

if ($rc -eq 0) { Write-Output 'WIZARD-PROGRESS-VERIFY=PASS' } else { Write-Output 'WIZARD-PROGRESS-VERIFY=FAIL' }
exit $rc
