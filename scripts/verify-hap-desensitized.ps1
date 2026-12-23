# verify-hap-desensitized.ps1 —— HAP/SO 脱敏门禁（第 3 层：构建路径与凭据残留）
#
# 背景（独立审核 2026-12-14 判 FAIL）：
#   libjmail_core_ohos.so 含 <USER>=21 / <WORKSPACE_ROOT>=21 / <WORKSPACE>=21 /
#   B:\Users=21 / <BUILD_ROOT>=404 / .cargo=404，**全部落在 .rodata**（Rust core::panic::Location
#   的 file!() 常量）⇒ 运行时 panic 会引用 ⇒ 路径进日志/崩溃上报，且随公开下载泄露。
#   而 buildMode=debug 同时被查出（HAP 不适合官网分发）。
#
# 判据（三层，缺一不算过）：
#   L1 结构：HAP 是 zip、含 module.json、含 libs 下的 .so
#   L2 脱敏：.so 与 HAP 全部条目对「本机路径前缀 + 用户名 + 工作区名 + cargo home」**0 命中**
#   L2-对照：同一套扫法对「必须存在的词」（如 napi_register_module_v1）必须 >0
#            —— 否则判据本身失效（UTF-8 解码失败会假绿）
#   L3 构建模式：module.json 的 buildMode != debug 且 debug != true（正式分发要求）
#
# 用法：
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-hap-desensitized.ps1 `
#       [-HapPath <hap>] [-SoPath <so>] [-AllowDebug]
# 退出码：0 PASS / 1 脱敏失败(路径残留) / 2 构建模式是 debug / 3 输入缺失或结构坏 / 4 对照失效

param(
    [string]$HapPath,
    [string]$SoPath,
    [switch]$AllowDebug,
    [string[]]$ExtraForbidden = @(),
    [string[]]$RequirePresent = @('napi_register_module_v1')
)

$ErrorActionPreference = 'Stop'
$ScriptRoot = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
$repo = (Resolve-Path (Join-Path $ScriptRoot '..')).Path

if (-not $HapPath) {
    $HapPath = Get-ChildItem (Join-Path $repo 'harmony\entry\build\default\outputs\default') -Filter '*.hap' -File -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1 -ExpandProperty FullName
}
if (-not $SoPath) {
    $SoPath = Join-Path $repo 'harmony\entry\libs\arm64-v8a\libjmail_core_ohos.so'
}

if (-not $HapPath -or -not (Test-Path $HapPath)) {
    Write-Output "HAP-DESENS=FAIL reason=hap-missing path=$HapPath"
    exit 3
}

$outputs = New-Object System.Collections.Generic.List[string]
$fails = New-Object System.Collections.Generic.List[string]

# ── 禁用词：本机构建路径前缀（含正/反斜杠两种，因 Windows 上 rustc 记录用反斜杠）──
$forbidden = @(
    '\<USER>',
    '<WORKSPACE_ROOT>',
    '<WORKSPACE>',
    'B:\Users',
    'B:/Users',
    '<BUILD_ROOT>',
    '<BUILD_ROOT>',
    '\.cargo',
    '/.cargo'
) + $ExtraForbidden

# ── L1 结构 ──
$hapItem = Get-Item $HapPath
$hapSha = (Get-FileHash $HapPath -Algorithm SHA256).Hash.ToLower()
$outputs.Add(("[HAP] {0}" -f $hapItem.FullName))
$outputs.Add(("[HAP] bytes={0:N0} sha256={1}" -f $hapItem.Length, $hapSha))

$tmp = Join-Path ([IO.Path]::GetTempPath()) ("hapdesens-" + [Guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory -Force -Path $tmp | Out-Null
try {
    $zipCopy = Join-Path $tmp 'a.zip'
    Copy-Item $HapPath $zipCopy -Force
    Expand-Archive -Path $zipCopy -DestinationPath (Join-Path $tmp 'x') -Force
    $modPath = Join-Path $tmp 'x\module.json'
    if (-not (Test-Path $modPath)) {
        Write-Output 'HAP-DESENS=FAIL reason=module-json-missing'
        exit 3
    }
    $mod = Get-Content $modPath -Raw -Encoding UTF8 | ConvertFrom-Json

    # ── L2 脱敏：逐个文本可读的字节流扫（.so 单独再扫一次二进制）──
    $totalHits = 0
    function Scan-Text([string]$label, [string]$text) {
        $script:totalHits = $script:totalHits
        $hits = @{}
        foreach ($f in $forbidden) {
            $n = ([regex]::Matches($text, [regex]::Escape($f))).Count
            if ($n -gt 0) { $hits[$f] = $n; $script:totalHits += $n }
        }
        if ($hits.Count -gt 0) {
            $summary = ($hits.GetEnumerator() | Sort-Object Value -Descending | ForEach-Object { "$($_.Key)=$($_.Value)" }) -join ' / '
            $outputs.Add(("  LEAK  {0,-46} {1}" -f $label, $summary))
            $script:fails.Add("leak:$label")
        }
        return $hits.Count
    }

    # 控制词对照（证明扫法有效）—— 必须在 $text_so 已赋值之后
    $soBytes = [IO.File]::ReadAllBytes($SoPath)
    $text_so = [Text.Encoding]::UTF8.GetString($soBytes)
    $soSha = (Get-FileHash $SoPath -Algorithm SHA256).Hash.ToLower()
    $outputs.Add(("[SO ] {0}" -f $SoPath))
    $outputs.Add(("[SO ] bytes={0:N0} sha256={1}" -f $soBytes.Length, $soSha))

    $soLeaks = Scan-Text '.so' $text_so

    # HAP 内每个条目扫一遍（只看能当文本解的）
    $xdir = Join-Path $tmp 'x'
    foreach ($f in Get-ChildItem $xdir -Recurse -File) {
        $rel = $f.FullName.Substring($xdir.Length).TrimStart('\')
        $bytes = [IO.File]::ReadAllBytes($f.FullName)
        if ($bytes.Length -eq 0) { continue }
        $t = [Text.Encoding]::UTF8.GetString($bytes)
        Scan-Text $rel $t | Out-Null
    }

    # L2-对照：控制词必须命中，否则判据本身失效
    $ctrl = 0
    foreach ($k in $RequirePresent) {
        $ctrl += ([regex]::Matches($text_so, [regex]::Escape($k))).Count
    }
    $outputs.Add(("[L2-对照] .so 控制词命中 = {0}（需 >0，否则判据失效）" -f $ctrl))
    if ($ctrl -le 0) {
        Write-Output ($outputs -join "`n")
        Write-Output 'HAP-DESENS=FAIL reason=criteria-invalid（控制词 0 命中，扫法可能失真）'
        exit 4
    }

    # ── L3 构建模式 ──
    $bm = [string]$mod.app.buildMode
    $dbg = [string]$mod.app.debug
    $outputs.Add(("[L3] buildMode={0} debug={1} versionName={2}" -f $bm, $dbg, $mod.app.versionName))
    $debugIsBad = (-not $AllowDebug) -and (($bm -eq 'debug') -or ($dbg -eq 'true'))
    if ($debugIsBad) { $fails.Add('buildMode-debug') }

    Write-Output ($outputs -join "`n")
    Write-Output ("HAP-DESENS-STATS leakGroups={0} control={1} buildMode={2}" -f $fails.Count, $ctrl, $bm)

    if ($totalHits -gt 0) {
        Write-Output ("HAP-DESENS=FAIL reason=path-leak hits={0}" -f $totalHits)
        exit 1
    }
    if ($debugIsBad) {
        Write-Output 'HAP-DESENS=FAIL reason=buildmode-debug（正式分发需 release）'
        exit 2
    }
    Write-Output 'HAP-DESENS=PASS'
    exit 0
}
finally {
    Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue
}
