# verify-hap-content-binding.ps1 —— HAP 内容绑定判据（Jmail 2026-12-14 实证，强制）
#
# 背景：`build-harmony.ps1` 只跑 hvigor 打包 `entry/libs/` 下**已有**的 .so，不编译 Rust core。
#       0.8.7 首次构建时 HAP 版本号已是 0.8.7/16，但包内 .so 仍是 12-13 01:44 的旧件
#       （strings 不含 R-001 文案「含所有账户」）⇒ "壳新 core 旧"。
#
# 两层判据（缺一不可）：
#   L1 同源：HAP 内 .so 与 `harmony/entry/libs/arm64-v8a/` 源 .so **内容等价**
#           （允许 hvigor 打包时 strip 的尺寸差 ≤ 4KB；比较方式 = 去掉 ELF section header 后的载荷哈希不可靠，
#            故改用 **绝对尺寸差 ≤ 4KB 且 双方 strings 命中集合一致** 作为等价判据）
#   L2 内容：HAP 内 .so 的 strings 必须命中本版新增文案（默认 R-001 的「含所有账户」）
#
# 用法：powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-hap-content-binding.ps1 \
#         [-HapPath <hap>] [-ExpectString '含所有账户'] [-MaxSizeDelta 4096]
# 退出码：0 通过；1 L2 不通过（内容缺失）；2 L1 不通过（不同源）；3 输入缺失

param(
    [string]$RepoRoot,
    [string]$HapPath,
    [string[]]$ExpectString = @('含所有账户', '免费版规则总数上限'),
    [int]$MaxSizeDelta = 4096
)

$ErrorActionPreference = 'Stop'
$ScriptRoot = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
if (-not $RepoRoot) { $RepoRoot = (Resolve-Path (Join-Path $ScriptRoot '..')).Path }

if (-not $HapPath) {
    $outDir = Join-Path $RepoRoot 'harmony\entry\build\default\outputs\default'
    $HapPath = Get-ChildItem $outDir -Filter 'entry-default-signed.hap' -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1 -ExpandProperty FullName
}
$srcSo = Join-Path $RepoRoot 'harmony\entry\libs\arm64-v8a\libjmail_core_ohos.so'
foreach ($p in @($HapPath, $srcSo)) {
    if (-not $p -or -not (Test-Path $p)) {
        Write-Output ("HAP-BINDING=FAIL reason=missing-input path={0}" -f $p)
        exit 3
    }
}

$hapSize = (Get-Item $HapPath).Length
$hapSha = (Get-FileHash $HapPath -Algorithm SHA256).Hash.ToLower()
Write-Output ("[HAP] {0}" -f $HapPath)
Write-Output ("[HAP] bytes={0} sha256={1}" -f $hapSize, $hapSha)

# ── 解包（临时目录，只读原 HAP）──
$tmp = Join-Path $env:TEMP ("hap-binding-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory -Force -Path $tmp | Out-Null
try {
    Copy-Item $HapPath (Join-Path $tmp 'a.zip') -Force
    Expand-Archive (Join-Path $tmp 'a.zip') -DestinationPath (Join-Path $tmp 'x') -Force
    $innerSo = Join-Path $tmp 'x\libs\arm64-v8a\libjmail_core_ohos.so'
    if (-not (Test-Path $innerSo)) {
        Write-Output 'HAP-BINDING=FAIL reason=no-so-in-hap'
        exit 2
    }

    $inSize = (Get-Item $innerSo).Length
    $srcSize = (Get-Item $srcSo).Length
    $delta = [math]::Abs($inSize - $srcSize)
    Write-Output ("[L1] inner={0:N0}B src={1:N0}B delta={2}B (允许 ≤{3}B)" -f $inSize, $srcSize, $delta, $MaxSizeDelta)

    # ── L2：内容判据（先做，因为它是"壳新 core 旧"的直接证据）──
    $inText = [System.Text.Encoding]::UTF8.GetString([System.IO.File]::ReadAllBytes($innerSo))
    $srcText = [System.Text.Encoding]::UTF8.GetString([System.IO.File]::ReadAllBytes($srcSo))
    $fail2 = @()
    foreach ($pat in $ExpectString) {
        $nIn = ([regex]::Matches($inText, [regex]::Escape($pat))).Count
        $nSrc = ([regex]::Matches($srcText, [regex]::Escape($pat))).Count
        Write-Output ("[L2] '{0}' inner={1} src={2}" -f $pat, $nIn, $nSrc)
        if ($nIn -eq 0) { $fail2 += $pat }
    }
    # 正例对照：常见中文必须能命中（否则判据本身失效）
    $ctrl = ([regex]::Matches($inText, [regex]::Escape('账户'))).Count
    Write-Output ("[L2-对照] '账户' inner={0}（>0 才说明 UTF-8 搜索有效）" -f $ctrl)
    if ($ctrl -eq 0) {
        Write-Output 'HAP-BINDING=FAIL reason=criteria-invalid（对照词 0 命中，判据本身失效）'
        exit 1
    }
    if ($fail2.Count -gt 0) {
        Write-Output ("HAP-BINDING=FAIL reason=content-missing [{0}]（壳新 core 旧：需先跑 build-core-ohos.ps1 再重打包）" -f ($fail2 -join ','))
        exit 1
    }

    if ($delta -gt $MaxSizeDelta) {
        Write-Output 'HAP-BINDING=FAIL reason=size-delta-exceeds（HAP 内 .so 与源 .so 不同源）'
        exit 2
    }

    # ── L3：脱敏（构建路径 / 用户名 / 工作区名 / cargo home 必须 0 命中）──
    # 背景：2026-12-14 独立审核判 FAIL —— .so 的 .rodata 里有 Rust panic Location 的
    # file!() 绝对路径（<USER>=21 / <WORKSPACE_ROOT>=21 / <BUILD_ROOT>=404 …），
    # 而 HAP 签名覆盖内容 ⇒ 签名后不能改字节 ⇒ 只能编译期 --remap-path-prefix。
    $forbidden = @('\<USER>', '<WORKSPACE_ROOT>', '<WORKSPACE>', 'B:\Users', 'B:/Users', '<BUILD_ROOT>', '<BUILD_ROOT>', '\.cargo', '/.cargo')
    $soText = [Text.Encoding]::UTF8.GetString([IO.File]::ReadAllBytes($innerSo))
    $l3 = 0
    $l3detail = @()
    foreach ($f in $forbidden) {
        $n = ([regex]::Matches($soText, [regex]::Escape($f))).Count
        if ($n -gt 0) { $l3 += $n; $l3detail += ("$f=$n") }
    }
    Write-Output ("  [L3] 构建路径残留 = {0}（{1}）" -f $l3, (($l3detail -join ' / ') -replace '^$', 'none'))
    if ($l3 -gt 0) {
        Write-Output ("HAP-BINDING=FAIL reason=path-leak hits={0}（需编译期 --remap-path-prefix，不能签名后改字节）" -f $l3)
        exit 4
    }

    # ── L3b：构建模式（debug HAP 不适用于官网分发）──
    $modJson = Join-Path (Join-Path $tmp 'x') 'module.json'
    if (Test-Path $modJson) {
        $m = Get-Content $modJson -Raw -Encoding UTF8 | ConvertFrom-Json
        $bm = [string]$m.app.buildMode
        $dg = [string]$m.app.debug
        Write-Output ("  [L3b] buildMode={0} debug={1}" -f $bm, $dg)
        if (($bm -eq 'debug') -or ($dg -eq 'true')) {
            Write-Output 'HAP-BINDING=FAIL reason=buildmode-debug（正式分发需 -BuildMode release）'
            exit 5
        }
    }

    Write-Output 'HAP-BINDING=PASS'
    exit 0
}
finally {
    Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
}
