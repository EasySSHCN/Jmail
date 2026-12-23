# verify-move-chain.ps1 —— P0 2026-12-22（R-20261222-001）移动链三路径回归
#
# 闸门：
#   ① npx tsc --noEmit（真实 src 类型检查，同批跑——防桩失真假绿铁律）
#   ② 桩自身 tsc（move_ctx_stub.ts：函数类型全部 typeof realApi.*，形状对齐真实门面）
#   ③ 静态：App.tsx 渲染门含 moveAskThreadId 放行 + ThreadList 右键菜单透传
#      thread.threadId（防测试表达式与源码漂移）
#   ④ 行为：store.ts 复制为 src/_store.verify_move_ctx.ts（仅替换 api/event import）
#      → esbuild 打包 verify/run_move_ctx.ts → node 执行
#      （①单封右键转移到未打开态 ②多选转移所选 ③拖拽批量）
#
# 用法：powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-move-chain.ps1
param()

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$ui = Join-Path $root 'windows\src'
$src = Join-Path $ui 'src'
$vd = Join-Path $ui 'verify'
$stage = Join-Path $src '_store.verify_move_ctx.ts'

# ── ① 类型检查先行 ────────────────────────────────────────────────────────────
Push-Location $ui
& npx tsc --noEmit
$tscRc = $LASTEXITCODE
Pop-Location
Write-Output ("TSC-EXIT={0}" -f $tscRc)
if ($tscRc -ne 0) {
    Write-Output ("MOVE-CHAIN-VERIFY=FAIL(tsc={0})" -f $tscRc)
    exit 4
}

# ── ② 桩自身类型检查（形状对齐真实门面）──────────────────────────────────────
Push-Location $ui
& npx tsc --noEmit --skipLibCheck --moduleResolution bundler --module esnext --target es2021 verify/move_ctx_stub.ts
$stubRc = $LASTEXITCODE
Pop-Location
Write-Output ("STUB-TSC-EXIT={0}" -f $stubRc)
if ($stubRc -ne 0) {
    Write-Output ("MOVE-CHAIN-VERIFY=FAIL(stub-tsc={0})" -f $stubRc)
    exit 5
}

# ── ③ 静态接线检查（渲染门 + 菜单透传，防测试表达式漂移）─────────────────────
$app = [IO.File]::ReadAllText((Join-Path $src 'App.tsx'), (New-Object Text.UTF8Encoding($false)))
$gateOk = $app.Contains('s.moveAsk && (s.message || s.multiSelectedIds.length > 0 || s.moveAskThreadId != null)')
Write-Output ("GATE-STATIC={0}" -f $(if ($gateOk) { 'PASS' } else { 'FAIL' }))

$tlist = [IO.File]::ReadAllText((Join-Path $src 'components\ThreadList.tsx'), (New-Object Text.UTF8Encoding($false)))
$menuOk = $tlist.Contains('s.setMoveAsk(true, "move", thread.threadId)') -and $tlist.Contains('s.setMoveAsk(true, "copy", thread.threadId)')
Write-Output ("MENU-STATIC={0}" -f $(if ($menuOk) { 'PASS' } else { 'FAIL' }))

$store = [IO.File]::ReadAllText((Join-Path $src 'store.ts'), (New-Object Text.UTF8Encoding($false)))
$prioOk = $store.Contains('moveAskThreadId') -and $store.Contains('ctxTarget')
Write-Output ("PRIORITY-STATIC={0}" -f $(if ($prioOk) { 'PASS' } else { 'FAIL' }))

if (-not ($gateOk -and $menuOk -and $prioOk)) {
    Write-Output 'MOVE-CHAIN-VERIFY=FAIL(static)'
    exit 6
}

# ── ④ 行为验证 ────────────────────────────────────────────────────────────────
$t = [IO.File]::ReadAllText((Join-Path $src 'store.ts'), (New-Object Text.UTF8Encoding($false)))
$t = $t.Replace('from "./api/client"', 'from "../verify/move_ctx_stub"').Replace('from "@tauri-apps/api/event"', 'from "../verify/stub_event"')
[IO.File]::WriteAllText($stage, $t, (New-Object Text.UTF8Encoding($false)))

$esb = Get-ChildItem -Path (Join-Path $ui 'node_modules\.pnpm') -Recurse -Filter 'esbuild.exe' -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $esb) {
    Remove-Item $stage -Force -ErrorAction SilentlyContinue
    Write-Error 'esbuild not found'
    exit 2
}
$bundle = Join-Path $env:TEMP 'jmail-verify-move-chain.mjs'
& $esb.FullName (Join-Path $vd 'run_move_ctx.ts') --bundle --platform=node --format=esm "--outfile=$bundle" --log-level=warning
if ($LASTEXITCODE -ne 0) {
    Remove-Item $stage -Force -ErrorAction SilentlyContinue
    Write-Error ("esbuild failed: {0}" -f $LASTEXITCODE)
    exit 3
}
node $bundle
$rc = $LASTEXITCODE
Remove-Item $stage -Force -ErrorAction SilentlyContinue
if ($rc -eq 0) { Write-Output 'MOVE-CHAIN-VERIFY=PASS' } else { Write-Output 'MOVE-CHAIN-VERIFY=FAIL' }
exit $rc
