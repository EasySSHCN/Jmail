# verify-junk-trash.ps1 —— 行为验证：已删除视图「标记垃圾」
#
# 两道闸门（缺一不算通过）：
#   ① 类型检查：windows/src 下 npx tsc --noEmit（能抓"访问不存在的属性"，桩失真时行为验证会假绿）
#   ② 行为验证：把 src/store.ts 复制为 src/_store.verify.ts（仅重写两个外部 import 到桩），
#      esbuild 打包 verify/run.ts → node 执行；断言见 run.ts：
#      ①a 不报错 ①b 移到垃圾夹 ①c 清 DELETED 位 ②收件箱回归 ③真无可移仍报错
#
# 用法：powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-junk-trash.ps1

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
    Write-Output ("JUNK-TRASH-VERIFY=FAIL(tsc={0})" -f $tscRc)
    exit 4
}

# ── ①-b 桩自身的类型检查（复审建议 1：verify/ 不在主 tsconfig，桩形状失真只能靠这道闸门拦住）
Push-Location (Join-Path $root 'windows\src')
& npx tsc --noEmit --skipLibCheck --moduleResolution bundler --module esnext --target es2021 verify/stub.ts
$stubRc = $LASTEXITCODE
Pop-Location
Write-Output ("STUB-TSC-EXIT={0}" -f $stubRc)
if ($stubRc -ne 0) {
    Write-Output ("JUNK-TRASH-VERIFY=FAIL(stub-tsc={0})" -f $stubRc)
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
$bundle = Join-Path $env:TEMP 'jmail-verify-junk-trash.mjs'
& $esb.FullName (Join-Path $vd 'run.ts') --bundle --platform=node --format=esm "--outfile=$bundle" --log-level=warning
if ($LASTEXITCODE -ne 0) {
    Remove-Item $stage -Force -ErrorAction SilentlyContinue
    Write-Error ("esbuild failed: {0}" -f $LASTEXITCODE)
    exit 3
}
node $bundle
$rc = $LASTEXITCODE
Remove-Item $stage -Force -ErrorAction SilentlyContinue
if ($rc -eq 0) { Write-Output 'JUNK-TRASH-VERIFY=PASS' } else { Write-Output 'JUNK-TRASH-VERIFY=FAIL' }
exit $rc
