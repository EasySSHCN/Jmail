# verify-junk-trash.ps1 —— 行为验证：已删除视图「标记垃圾」
# 机制：把 windows/src/src/store.ts 复制为 windows/src/verify/_store.verify.ts，重写两处外部
#        import（api/client → stub、@tauri-apps/api/event → stub_event），再用 esbuild 打包
#        verify/run.ts 并 node 执行。断言在 run.ts 内（①不报错 ②移到垃圾夹 ③清 DELETED 位
#        ④收件箱回归 ⑤真无可移时仍报错）。
# 用法：powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-junk-trash.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$src = Join-Path $root 'windows\src\src'
$vd  = Join-Path $root 'windows\src\verify'
$stage = Join-Path $src '_store.verify.ts'
$t = [IO.File]::ReadAllText((Join-Path $src 'store.ts'), (New-Object Text.UTF8Encoding($false)))
$t = $t.Replace('from "./api/client"', 'from "../verify/stub"').Replace('from "@tauri-apps/api/event"', 'from "../verify/stub_event"')
[IO.File]::WriteAllText($stage, $t, (New-Object Text.UTF8Encoding($false)))
$esb = Get-ChildItem -Path (Join-Path $root 'windows\src\node_modules\.pnpm') -Recurse -Filter 'esbuild.exe' -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $esb) { Write-Error 'esbuild not found (expected under windows/src/node_modules/.pnpm/@esbuild+*/node_modules/@esbuild/*/esbuild.exe)'; exit 2 }
$bundle = Join-Path $env:TEMP 'jmail-verify-junk-trash.mjs'
& $esb.FullName (Join-Path $vd 'run.ts') --bundle --platform=node --format=esm "--outfile=$bundle" --log-level=warning
if ($LASTEXITCODE -ne 0) { Write-Error "esbuild failed: $LASTEXITCODE"; exit 3 }
node $bundle
$rc = $LASTEXITCODE
Remove-Item $stage -Force -ErrorAction SilentlyContinue
if ($rc -eq 0) { Write-Output 'JUNK-TRASH-VERIFY=PASS' } else { Write-Output 'JUNK-TRASH-VERIFY=FAIL' }
exit $rc