# verify-close-behavior.ps1 —— 行为验证：主窗关闭行为三态偏好（2026-12-17 项目负责人）
#
# 两道闸门（缺一不算通过）：
#   ① 类型检查：windows/src 下 npx tsc --noEmit + 桩自身 tsc
#   ② 行为验证：把 src/store.ts 复制为 src/_store.verify_close.ts（仅重写 api/event
#      两个外部 import 到桩），esbuild 打包 verify/run_close_behavior.ts → node 执行；
#      断言：迁移默认=每次询问 / 三态读取 / 三态动作映射 / 偏好写读闭环 /
#      对话框记忆与设置页同步 / 其他字段保存不覆盖 closeBehavior
#
# 用法：powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-close-behavior.ps1

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$ui = Join-Path $root 'windows\src'
$src = Join-Path $ui 'src'
$vd = Join-Path $ui 'verify'
$stage = Join-Path $src '_store.verify_close.ts'

# ── ① 类型检查先行 ────────────────────────────────────────────────────────────
Push-Location $ui
& npx tsc --noEmit
$tscRc = $LASTEXITCODE
Pop-Location
Write-Output ("TSC-EXIT={0}" -f $tscRc)
if ($tscRc -ne 0) {
    Write-Output ("CLOSE-BEHAVIOR-VERIFY=FAIL(tsc={0})" -f $tscRc)
    exit 4
}

# ── ①-b 桩自身类型检查（形状对齐真实门面）────────────────────────────────────
Push-Location $ui
& npx tsc --noEmit --skipLibCheck --moduleResolution bundler --module esnext --target es2021 verify/close_stub.ts
$stubRc = $LASTEXITCODE
Pop-Location
Write-Output ("STUB-TSC-EXIT={0}" -f $stubRc)
if ($stubRc -ne 0) {
    Write-Output ("CLOSE-BEHAVIOR-VERIFY=FAIL(stub-tsc={0})" -f $stubRc)
    exit 5
}

# ── ② 行为验证 ────────────────────────────────────────────────────────────────
$t = [IO.File]::ReadAllText((Join-Path $src 'store.ts'), (New-Object Text.UTF8Encoding($false)))
$t = $t.Replace('from "./api/client"', 'from "../verify/close_stub"').Replace('from "@tauri-apps/api/event"', 'from "../verify/stub_event"')
[IO.File]::WriteAllText($stage, $t, (New-Object Text.UTF8Encoding($false)))

$esb = Get-ChildItem -Path (Join-Path $ui 'node_modules\.pnpm') -Recurse -Filter 'esbuild.exe' -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $esb) {
    Remove-Item $stage -Force -ErrorAction SilentlyContinue
    Write-Error 'esbuild not found (expected windows/src/node_modules/.pnpm/@esbuild+*/node_modules/@esbuild/*/esbuild.exe)'
    exit 2
}
$bundle = Join-Path $env:TEMP 'jmail-verify-close-behavior.mjs'
& $esb.FullName (Join-Path $vd 'run_close_behavior.ts') --bundle --platform=node --format=esm "--outfile=$bundle" --log-level=warning
if ($LASTEXITCODE -ne 0) {
    Remove-Item $stage -Force -ErrorAction SilentlyContinue
    Write-Error ("esbuild failed: {0}" -f $LASTEXITCODE)
    exit 3
}
node $bundle
$rc = $LASTEXITCODE
Remove-Item $stage -Force -ErrorAction SilentlyContinue
if ($rc -eq 0) { Write-Output 'CLOSE-BEHAVIOR-VERIFY=PASS' } else { Write-Output 'CLOSE-BEHAVIOR-VERIFY=FAIL' }
exit $rc
