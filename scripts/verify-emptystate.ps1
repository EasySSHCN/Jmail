# verify-emptystate.ps1 —— ThreadList 空态副文案条件切换（fix-emptystate-copy）验证
#
# 两道闸门（缺一不算通过）：
#   ① 类型检查：windows/src 下 npx tsc --noEmit + 单测文件自身类型检查（stub 用 satisfies AccountIndexEntry）
#   ② 行为验证：esbuild 打包 verify/run_emptystate.ts → node 执行：
#      无账号 → list.emptyHint 原文案；有账号 → list.emptyFolderHint 新文案（zh / zh-TW / en）。
#
# 用法：powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-emptystate.ps1

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$ws = Join-Path $root 'windows\src'
$vd = Join-Path $ws 'verify'

# ── ① 类型检查先行 ────────────────────────────────────────────────────────────
Push-Location $ws
& npx tsc --noEmit
$tscRc = $LASTEXITCODE
Pop-Location
Write-Output ("TSC-EXIT={0}" -f $tscRc)
if ($tscRc -ne 0) {
    Write-Output ("EMPTYSTATE-VERIFY=FAIL(tsc={0})" -f $tscRc)
    exit 4
}

# ①-b 单测文件自身类型检查（tsconfig 不含 verify/）
Push-Location $ws
& npx tsc --noEmit --skipLibCheck --moduleResolution bundler --module esnext --target es2021 --strict --esModuleInterop --jsx react-jsx verify/run_emptystate.ts
$testRc = $LASTEXITCODE
Pop-Location
Write-Output ("TEST-TSC-EXIT={0}" -f $testRc)
if ($testRc -ne 0) {
    Write-Output ("EMPTYSTATE-VERIFY=FAIL(test-tsc={0})" -f $testRc)
    exit 5
}

# ── ② 行为验证 ────────────────────────────────────────────────────────────────
$esb = Get-ChildItem -Path (Join-Path $ws 'node_modules\.pnpm') -Recurse -Filter 'esbuild.exe' -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $esb) {
    Write-Error 'esbuild not found (expected windows/src/node_modules/.pnpm/@esbuild+*/node_modules/@esbuild/*/esbuild.exe)'
    exit 2
}
$bundle = Join-Path $env:TEMP 'jmail-verify-emptystate.mjs'
& $esb.FullName (Join-Path $vd 'run_emptystate.ts') --bundle --platform=node --format=esm "--outfile=$bundle" --log-level=warning
if ($LASTEXITCODE -ne 0) {
    Write-Error ("esbuild failed: {0}" -f $LASTEXITCODE)
    exit 3
}
node $bundle
$rc = $LASTEXITCODE
if ($rc -eq 0) { Write-Output 'EMPTYSTATE-VERIFY=PASS' } else { Write-Output 'EMPTYSTATE-VERIFY=FAIL' }
exit $rc
