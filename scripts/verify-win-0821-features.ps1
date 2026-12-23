# verify-win-0821-features.ps1 -- Jmail Windows 0.8.21 three UI features verification
#   1) main type check: npx tsc --noEmit (windows/src)
#   2) stub + runner standalone type check (stub shapes aligned with real store/types)
#   3) behavior: stage store.ts as src/_store.verify_0821ui.ts (api/event imports -> verify stubs),
#      bundle verify/run_0821_features.ts with esbuild, run under node:
#      font-weight CSS rules + unread class condition; vipBadge tokens + WCAG contrast +
#      tokens.ts DOM injection + store.refreshVipState; threadSelection pure functions +
#      drag payload JSON; Sidebar/ThreadList wiring; i18n 3-language keys; store multiSelect.
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-win-0821-features.ps1
# ASCII-only on purpose (PS 5.1 safe without BOM).
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$ui = Join-Path $root 'windows\src'
$src = Join-Path $ui 'src'
$vd = Join-Path $ui 'verify'
$stage = Join-Path $src '_store.verify_0821ui.ts'

# -- 1) main type check ------------------------------------------------------
Push-Location $ui
& npx tsc --noEmit
$tscRc = $LASTEXITCODE
Pop-Location
Write-Output ("TSC-EXIT={0}" -f $tscRc)
if ($tscRc -ne 0) {
    Write-Output ("UI-0821-VERIFY=FAIL(tsc={0})" -f $tscRc)
    exit 4
}

# -- 2) stage store.ts (api/event imports -> stubs) --------------------------
$t = [IO.File]::ReadAllText((Join-Path $src 'store.ts'), (New-Object Text.UTF8Encoding($false)))
$t = $t.Replace('from "./api/client"', 'from "../verify/ui_0821_stub"').Replace('from "@tauri-apps/api/event"', 'from "../verify/ui_0821_stub"')
[IO.File]::WriteAllText($stage, $t, (New-Object Text.UTF8Encoding($false)))

$rc = 1
try {
    # -- 2b) stub + runner standalone type check -----------------------------
    Push-Location $ui
    & npx tsc --noEmit --skipLibCheck --moduleResolution bundler --module esnext --target es2021 --jsx react-jsx --resolveJsonModule --esModuleInterop --strict --noUnusedLocals --noUnusedParameters verify/ui_0821_stub.ts verify/run_0821_features.ts
    $stubRc = $LASTEXITCODE
    Pop-Location
    Write-Output ("STUB-TSC-EXIT={0}" -f $stubRc)
    if ($stubRc -ne 0) {
        Write-Output ("UI-0821-VERIFY=FAIL(stub-tsc={0})" -f $stubRc)
        exit 5
    }

    # -- 3) behavior verification -------------------------------------------
    $esb = Get-ChildItem -Path (Join-Path $ui 'node_modules\.pnpm') -Recurse -Filter 'esbuild.exe' -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $esb) {
        Write-Error 'esbuild not found (expected windows/src/node_modules/.pnpm/@esbuild+*/node_modules/@esbuild/*/esbuild.exe)'
        exit 2
    }
    $bundle = Join-Path $env:TEMP 'jmail-verify-win-0821-features.mjs'
    & $esb.FullName (Join-Path $vd 'run_0821_features.ts') --bundle --platform=node --format=esm "--outfile=$bundle" --log-level=warning
    if ($LASTEXITCODE -ne 0) {
        Write-Output ("UI-0821-VERIFY=FAIL(esbuild={0})" -f $LASTEXITCODE)
        exit 3
    }
    node $bundle $root
    $rc = $LASTEXITCODE
} finally {
    Remove-Item $stage -Force -ErrorAction SilentlyContinue
}
if ($rc -eq 0) { Write-Output 'UI-0821-VERIFY=PASS' } else { Write-Output 'UI-0821-VERIFY=FAIL' }
exit $rc
