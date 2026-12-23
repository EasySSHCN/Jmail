# verify-reader-images.ps1 -- behavior verification for reader remote-image UI conditions
# (项目负责人 0.8.18 feedback; target 0.8.19).
#
# Gates:
#   1) tsc --noEmit (windows/src)
#   2) esbuild bundles verify/run_reader_remote_images.ts -> node executes assertions:
#      - plain-text / no-remote-image mail must NOT show image button or banner
#      - HTML with <img data-jurl> remote image MUST show button + human-readable banner
#      - zh / zh-TW / en texts must not expose clause number (07 / §13)
#      - unused imagesNone key removed
#
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-reader-images.ps1

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$ui = Join-Path $root 'windows\src'
$vd = Join-Path $ui 'verify'

Push-Location $ui
& npx tsc --noEmit
$tscRc = $LASTEXITCODE
Pop-Location
Write-Output ("TSC-EXIT={0}" -f $tscRc)
if ($tscRc -ne 0) {
    Write-Output ("READER-IMAGES-VERIFY=FAIL(tsc={0})" -f $tscRc)
    exit 4
}

$esb = Get-ChildItem -Path (Join-Path $ui 'node_modules\.pnpm') -Recurse -Filter 'esbuild.exe' -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $esb) {
    Write-Error 'esbuild not found (expected windows/src/node_modules/.pnpm/@esbuild+*/node_modules/@esbuild/*/esbuild.exe)'
    exit 2
}
$bundle = Join-Path $env:TEMP 'jmail-verify-reader-images.mjs'
& $esb.FullName (Join-Path $vd 'run_reader_remote_images.ts') --bundle --platform=node --format=esm "--outfile=$bundle" --log-level=warning
if ($LASTEXITCODE -ne 0) {
    Write-Error ("esbuild failed: {0}" -f $LASTEXITCODE)
    exit 3
}
node $bundle
$rc = $LASTEXITCODE
if ($rc -eq 0) { Write-Output 'READER-IMAGES-VERIFY=PASS' } else { Write-Output 'READER-IMAGES-VERIFY=FAIL' }
exit $rc
