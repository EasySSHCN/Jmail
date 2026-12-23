# verify-foldermap.ps1 —— R-20261216-004 文件夹映射修复行为验证
#
# 两道闸门（缺一不算通过）：
#   ① 类型检查：windows/src 下 npx tsc --noEmit + verify/stub.ts 形状检查
#   ② 行为验证：把 src/store.ts 复制为 src/_store.verify.ts（仅重写外部 import 到桩），
#      esbuild 打包 verify/run_foldermap.ts → node 执行：
#      A mUTF-7 显示解码；B selectAccount 无 inbox 回退精确 INBOX；
#      C syncAccount 失败 finally 刷新 folders+threads；
#      D syncAllAccounts 失败 finally 刷新 folders+threads。
#
# 用法：powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-foldermap.ps1

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$src = Join-Path $root 'windows\src\src'
$vd = Join-Path $root 'windows\src\verify'
$stage = Join-Path $src '_store.verify.ts'

# ── ① 类型检查先行 ────────────────────────────────────────────────────────────
Push-Location (Join-Path $root 'windows\src')
& npx tsc --noEmit
$tscRc = $LASTEXITCODE
Pop-Location
Write-Output ("TSC-EXIT={0}" -f $tscRc)
if ($tscRc -ne 0) {
    Write-Output ("FOLDERMAP-VERIFY=FAIL(tsc={0})" -f $tscRc)
    exit 4
}

# ── ①-b 桩自身的类型检查 ─────────────────────────────────────────────────────
Push-Location (Join-Path $root 'windows\src')
& npx tsc --noEmit --skipLibCheck --moduleResolution bundler --module esnext --target es2021 verify/stub.ts
$stubRc = $LASTEXITCODE
Pop-Location
Write-Output ("STUB-TSC-EXIT={0}" -f $stubRc)
if ($stubRc -ne 0) {
    Write-Output ("FOLDERMAP-VERIFY=FAIL(stub-tsc={0})" -f $stubRc)
    exit 5
}

# ── ② 行为验证 ────────────────────────────────────────────────────────────────
$t = [IO.File]::ReadAllText((Join-Path $src 'store.ts'), (New-Object Text.UTF8Encoding($false)))
$t = $t.Replace('from "./api/client"', 'from "../verify/stub"').Replace('from "@tauri-apps/api/event"', 'from "../verify/stub_event"')
[IO.File]::WriteAllText($stage, $t, (New-Object Text.UTF8Encoding($false)))

$esb = Get-ChildItem -Path (Join-Path $root 'windows\src\node_modules\.pnpm') -Recurse -Filter 'esbuild.exe' -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $esb) {
    Remove-Item $stage -Force -ErrorAction SilentlyContinue
    Write-Error 'esbuild not found (expected windows/src/node_modules/.pnpm/@esbuild+*/node_modules/@esbuild/*/esbuild.exe)'
    exit 2
}
$bundle = Join-Path $env:TEMP 'jmail-verify-foldermap.mjs'
& $esb.FullName (Join-Path $vd 'run_foldermap.ts') --bundle --platform=node --format=esm "--outfile=$bundle" --log-level=warning
if ($LASTEXITCODE -ne 0) {
    Remove-Item $stage -Force -ErrorAction SilentlyContinue
    Write-Error ("esbuild failed: {0}" -f $LASTEXITCODE)
    exit 3
}
node $bundle
$rc = $LASTEXITCODE
Remove-Item $stage -Force -ErrorAction SilentlyContinue
if ($rc -eq 0) { Write-Output 'FOLDERMAP-VERIFY=PASS' } else { Write-Output 'FOLDERMAP-VERIFY=FAIL' }
exit $rc
