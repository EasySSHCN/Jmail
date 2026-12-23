# verify-batch-move.ps1 —— Windows 0.8.21（R-20261220-006）批量 move store 行为验证
#
# 闸门：
#   ① npx tsc --noEmit（真实 src 类型检查）
#   ② 桩自身 tsc（batch_move_stub.ts：函数类型全部 typeof realApi.*，形状对齐真实门面）
#   ③ 静态：useHotkeys Esc 优先级顺序（弹窗 > 拖拽取消 > 清多选 > 设置返回 > 关详情）
#      + client/commands/main 的 move_messages 接线存在
#   ④ 行为：store.ts 复制为 src/_store.verify_batch_move.ts（仅替换 api/event import）
#      → esbuild 打包 verify/run_batch_move.ts → node 执行（全成/部分失败/整批失败/
#      详情只成功集关闭/选中保留与 prune/搜索·切夹·切账号清选/toggleMultiSelectAt）
#
# 用法：powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-batch-move.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$ui = Join-Path $root 'windows\src'
$src = Join-Path $ui 'src'
$vd = Join-Path $ui 'verify'
$stage = Join-Path $src '_store.verify_batch_move.ts'

# ── ① 类型检查先行 ────────────────────────────────────────────────────────────
Push-Location $ui
& npx tsc --noEmit
$tscRc = $LASTEXITCODE
Pop-Location
Write-Output ("TSC-EXIT={0}" -f $tscRc)
if ($tscRc -ne 0) {
    Write-Output ("BATCH-MOVE-VERIFY=FAIL(tsc={0})" -f $tscRc)
    exit 4
}

# ── ② 桩自身类型检查（形状对齐真实门面）──────────────────────────────────────
Push-Location $ui
& npx tsc --noEmit --skipLibCheck --moduleResolution bundler --module esnext --target es2021 verify/batch_move_stub.ts
$stubRc = $LASTEXITCODE
Pop-Location
Write-Output ("STUB-TSC-EXIT={0}" -f $stubRc)
if ($stubRc -ne 0) {
    Write-Output ("BATCH-MOVE-VERIFY=FAIL(stub-tsc={0})" -f $stubRc)
    exit 5
}

# ── ③ 静态接线/优先级检查 ─────────────────────────────────────────────────────
$hot = [IO.File]::ReadAllText((Join-Path $src 'hooks\useHotkeys.ts'), (New-Object Text.UTF8Encoding($false)))
$escAt = $hot.IndexOf('if (key === "Escape")')
$hotOk = $false
if ($escAt -ge 0) {
    $block = $hot.Substring($escAt)
    $iPopup = $block.IndexOf('st.composeOpen || st.wizardOpen')
    $iDrag = $block.IndexOf('.thread-row.dragging')
    $iMulti = $block.IndexOf('st.multiSelectedIds.length > 0')
    $iSettings = $block.IndexOf('st.view === "settings"')
    $iClose = $block.IndexOf('st.closeMessage()')
    $hotOk = ($iPopup -ge 0 -and $iDrag -gt $iPopup -and $iMulti -gt $iDrag -and $iSettings -gt $iMulti -and $iClose -gt $iSettings)
    if (-not $hotOk) { Write-Output ("ESC-ORDER-FAIL popup={0} drag={1} multi={2} settings={3} close={4}" -f $iPopup,$iDrag,$iMulti,$iSettings,$iClose) }
}
Write-Output ("ESC-PRIORITY={0}" -f $(if ($hotOk) { 'PASS' } else { 'FAIL' }))

$client = [IO.File]::ReadAllText((Join-Path $src 'api\client.ts'), (New-Object Text.UTF8Encoding($false)))
$wiringOk = $true
if ($client.IndexOf('invoke("move_messages"') -lt 0) { $wiringOk = $false; Write-Output 'WIRING-FAIL client.moveMessages' }
$cmd = [IO.File]::ReadAllText((Join-Path $root 'windows\src-tauri\src\commands.rs'), (New-Object Text.UTF8Encoding($false)))
if ($cmd.IndexOf('pub async fn move_messages') -lt 0) { $wiringOk = $false; Write-Output 'WIRING-FAIL commands.move_messages' }
$main = [IO.File]::ReadAllText((Join-Path $root 'windows\src-tauri\src\main.rs'), (New-Object Text.UTF8Encoding($false)))
if ($main.IndexOf('commands::move_messages') -lt 0) { $wiringOk = $false; Write-Output 'WIRING-FAIL main registration' }
Write-Output ("WIRING={0}" -f $(if ($wiringOk) { 'PASS' } else { 'FAIL' }))
if (-not ($hotOk -and $wiringOk)) {
    Write-Output 'BATCH-MOVE-VERIFY=FAIL(static)'
    exit 6
}

# ── ④ 行为验证 ────────────────────────────────────────────────────────────────
$t = [IO.File]::ReadAllText((Join-Path $src 'store.ts'), (New-Object Text.UTF8Encoding($false)))
$t = $t.Replace('from "./api/client"', 'from "../verify/batch_move_stub"').Replace('from "@tauri-apps/api/event"', 'from "../verify/stub_event"')
[IO.File]::WriteAllText($stage, $t, (New-Object Text.UTF8Encoding($false)))

$esb = Get-ChildItem -Path (Join-Path $ui 'node_modules\.pnpm') -Recurse -Filter 'esbuild.exe' -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $esb) {
    Remove-Item $stage -Force -ErrorAction SilentlyContinue
    Write-Error 'esbuild not found (expected windows/src/node_modules/.pnpm/@esbuild+*/node_modules/@esbuild/*/esbuild.exe)'
    exit 2
}
$bundle = Join-Path $env:TEMP 'jmail-verify-batch-move.mjs'
& $esb.FullName (Join-Path $vd 'run_batch_move.ts') --bundle --platform=node --format=esm "--outfile=$bundle" --log-level=warning
if ($LASTEXITCODE -ne 0) {
    Remove-Item $stage -Force -ErrorAction SilentlyContinue
    Write-Error ("esbuild failed: {0}" -f $LASTEXITCODE)
    exit 3
}
node $bundle
$rc = $LASTEXITCODE
Remove-Item $stage -Force -ErrorAction SilentlyContinue
if ($rc -eq 0) { Write-Output 'BATCH-MOVE-VERIFY=PASS' } else { Write-Output 'BATCH-MOVE-VERIFY=FAIL' }
exit $rc