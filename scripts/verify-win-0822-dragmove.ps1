# verify-win-0822-dragmove.ps1 -- Jmail Windows 0.8.22 R-20261220-006 (drag-to-folder + multi-select + batch move) verification
#   Part A (runs here, no GUI):
#     1) main type check: npx tsc --noEmit (windows/src)
#     2) stub + runner standalone type check (stub shapes aligned with real store/types)
#     3) behavior: stage store.ts as src/_store.verify_0822.ts (api/event imports -> verify stubs),
#        bundle verify/run_0822_dragmove.ts with esbuild, run under node:
#        - divider-handle vs row-drag hit discrimination (pure fn anchored to real layoutSplit geometry
#          + source-level checks: dragBoundary preventDefault/stopPropagation, draggable=true, z-index)
#        - multi-select selection sets (Ctrl toggle / Shift range / drag-id resolution, R-038 reuse)
#        - drag payload JSON roundtrip + legacy fallback
#        - batch move request construction: single api.moveMessages IPC, subject-expand + lastMessageId
#          fallback, target folder passthrough, partial-fail selection retention, whole-fail path
#        - Sidebar drop wiring: canDropOnFolder + direct moveThreadsTo (no confirm dialog)
#   Part B (Windows 测试机 real-operation window only, NOT executed here; 21:41 rule):
#     four-step criteria printed at the end for the Windows 测试机 operator:
#     B1 drag row(s) onto target folder row -> drop-hover highlight, no confirm dialog
#     B2 drop -> move succeeds locally (rows leave source list, toast shown)
#     B3 open target folder -> moved threads present (local result)
#     B4 remote check: IMAP-side MOVE/COPY+DELETE took effect on the server for the same messages
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-win-0822-dragmove.ps1
# ASCII-only on purpose (PS 5.1 safe without BOM).
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$ui = Join-Path $root 'windows\src'
$src = Join-Path $ui 'src'
$vd = Join-Path $ui 'verify'
$stage = Join-Path $src '_store.verify_0822.ts'

# -- 1) main type check ------------------------------------------------------
Push-Location $ui
& npx tsc --noEmit
$tscRc = $LASTEXITCODE
Pop-Location
Write-Output ("TSC-EXIT={0}" -f $tscRc)
if ($tscRc -ne 0) {
    Write-Output ("UI-0822-VERIFY=FAIL(tsc={0})" -f $tscRc)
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
    & npx tsc --noEmit --skipLibCheck --moduleResolution bundler --module esnext --target es2021 --jsx react-jsx --resolveJsonModule --esModuleInterop --strict --noUnusedLocals --noUnusedParameters verify/ui_0821_stub.ts verify/run_0822_dragmove.ts
    $stubRc = $LASTEXITCODE
    Pop-Location
    Write-Output ("STUB-TSC-EXIT={0}" -f $stubRc)
    if ($stubRc -ne 0) {
        Write-Output ("UI-0822-VERIFY=FAIL(stub-tsc={0})" -f $stubRc)
        exit 5
    }

    # -- 3) behavior verification -------------------------------------------
    $esb = Get-ChildItem -Path (Join-Path $ui 'node_modules\.pnpm') -Recurse -Filter 'esbuild.exe' -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $esb) {
        Write-Error 'esbuild not found (expected windows/src/node_modules/.pnpm/@esbuild+*/node_modules/@esbuild/*/esbuild.exe)'
        exit 2
    }
    $bundle = Join-Path $env:TEMP 'jmail-verify-win-0822-dragmove.mjs'
    & $esb.FullName (Join-Path $vd 'run_0822_dragmove.ts') --bundle --platform=node --format=esm "--outfile=$bundle" --log-level=warning
    if ($LASTEXITCODE -ne 0) {
        Write-Output ("UI-0822-VERIFY=FAIL(esbuild={0})" -f $LASTEXITCODE)
        exit 3
    }
    node $bundle $root
    $rc = $LASTEXITCODE
} finally {
    Remove-Item $stage -Force -ErrorAction SilentlyContinue
}

# -- Part B: Windows 测试机 real-operation criteria (printed, never executed here) -----
Write-Output ''
Write-Output 'Windows 测试机 REAL-OP CRITERIA (batch Windows 测试机 window only; do NOT run the Windows exe on this PC):'
Write-Output '  B1 drag thread row(s) (plain=single; multi-select via Ctrl/Shift, drag any selected row moves ALL) onto a target folder row'
Write-Output '     -> target row shows drop-hover highlight (or drop-forbidden + hint text for container/cross-account/same-folder/no-remote)'
Write-Output '  B2 release -> NO confirm dialog; move applies at once (rows leave source list, toast reports result)'
Write-Output '  B3 click target folder -> moved threads listed there (local DB result)'
Write-Output '  B4 remote effect: server-side IMAP shows messages moved out of source folder and present in target folder (sync convergence)'
Write-Output '  Esc during drag cancels (dragend visual cleanup); column-resize divider drag must NOT start a row drag (hit-band +-3px)'
if ($rc -eq 0) { Write-Output 'UI-0822-VERIFY=PASS' } else { Write-Output 'UI-0822-VERIFY=FAIL' }
exit $rc
