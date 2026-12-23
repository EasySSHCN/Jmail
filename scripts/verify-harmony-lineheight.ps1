# Jmail Harmony lineHeight 静态护栏（R-20261221-002）
# 规则：harmony/**/*.ets 中 `.lineHeight(<裸数字>)` 参数若为 ≤3 的裸数字字面量即违规
#       —— ArkUI lineHeight 是 fp 绝对值，不是倍率；裸 1.5/1.6 会让多行正文叠画成"乱码块"。
#       合法写法：fp 绝对值字面量（>3，如 21/26）或常量/资源引用（BODY_LINE_HEIGHT、$r(...)、乘算表达式）。
# 输出：逐条违规（文件:行号:内容）；PASS exit 0 / FAIL exit 1。
# 自检（扫法有效性对照词）：
#   ① 全仓至少命中 1 处 `.lineHeight(`（0 命中 = 正则失效，判 FAIL）；
#   ② ReadPanes.ets 必须含 `BODY_LINE_HEIGHT: number = 26`（修复常量在场）。
# 兼容：Windows PowerShell 5.1 与 pwsh 7（docs/08 §8；脚本 UTF-8 带 BOM）。
param(
    [string]$RepoRoot,
    [switch]$Help
)

$ScriptRoot = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
if (-not $RepoRoot) { $RepoRoot = (Resolve-Path (Join-Path $ScriptRoot '..')).Path }

if ($Help) {
    Write-Host "用法：verify-harmony-lineheight.ps1 [-RepoRoot <仓库根>] [-Help]"
    Write-Host "扫描 harmony/**/*.ets 禁止 .lineHeight(裸数字<=3) 倍率字面量；违规 exit 1。"
    exit 0
}

$ErrorActionPreference = 'Stop'

# 阈值：ArkUI 常用正文字号 12~24fp，行高绝对值必然 >3；≤3 的裸数字只可能是误写的倍率。
$MaxAllowedLiteral = 3
$SkipDirs = '\\node_modules\\|\\oh_modules\\|\\build\\|\\.hvigor\\|\\.git\\|\\outputs\\'

$harmonyDir = Join-Path $RepoRoot 'harmony'
if (-not (Test-Path $harmonyDir)) {
    Write-Host "[FAIL] harmony 目录不存在：$harmonyDir"
    exit 1
}

$files = Get-ChildItem -Path $harmonyDir -Recurse -Filter '*.ets' -File |
    Where-Object { $_.FullName -notmatch $SkipDirs } |
    Sort-Object FullName

if ($files.Count -eq 0) {
    Write-Host "[FAIL] 未找到任何 .ets 文件（扫描范围失效）：$harmonyDir"
    exit 1
}

$violations = New-Object System.Collections.Generic.List[string]
$totalLineHeightCalls = 0

foreach ($f in $files) {
    $lines = [System.IO.File]::ReadAllLines($f.FullName, [System.Text.Encoding]::UTF8)
    for ($i = 0; $i -lt $lines.Count; $i++) {
        $line = $lines[$i]
        $t = $line.Trim()
        # 跳过纯注释行（// 开头 / 块注释 /* * 开头）
        if ($t.StartsWith('//') -or $t.StartsWith('/*') -or $t.StartsWith('*')) { continue }
        if ($line -match '\.lineHeight\(\s*([0-9]+(?:\.[0-9]+)?)\s*\)') {
            $totalLineHeightCalls++
            $val = [double]$Matches[1]
            if ($val -gt 0 -and $val -le $MaxAllowedLiteral) {
                $rel = $f.FullName.Substring($RepoRoot.Length).TrimStart('\', '/')
                $violations.Add(("{0}:{1}: .lineHeight({2}) —— 疑似倍率字面量，须改为 fp 绝对值或常量" -f $rel, ($i + 1), $Matches[1]))
            }
        }
    }
}

# 自检①：扫法有效性——全仓必须存在 .lineHeight( 调用
if ($totalLineHeightCalls -eq 0) {
    Write-Host "[FAIL] 对照词未命中：全仓 0 处 .lineHeight( 调用，扫描正则可能失效（0 命中≠不存在）"
    exit 1
}

# 自检②：修复常量在场（ReadPanes.ets BODY_LINE_HEIGHT = 26）
$readPanes = Join-Path $harmonyDir 'entry\src\main\ets\components\ReadPanes.ets'
if (-not (Test-Path $readPanes)) {
    Write-Host "[FAIL] ReadPanes.ets 缺失：$readPanes"
    exit 1
}
$rpRaw = [System.IO.File]::ReadAllText($readPanes, [System.Text.Encoding]::UTF8)
if ($rpRaw -notmatch 'BODY_LINE_HEIGHT:\s*number\s*=\s*26') {
    Write-Host "[FAIL] 对照词未命中：ReadPanes.ets 缺少 'BODY_LINE_HEIGHT: number = 26'（修复常量被移除或改值）"
    exit 1
}

$scanned = $files.Count
if ($violations.Count -gt 0) {
    Write-Host ("VERIFY-HARMLINEHEIGHT FAIL files={0} lineHeightCalls={1} violations={2}" -f $scanned, $totalLineHeightCalls, $violations.Count)
    foreach ($v in $violations) { Write-Host ("  " + $v) }
    exit 1
}

Write-Host ("VERIFY-HARMLINEHEIGHT PASS files={0} lineHeightCalls={1} violations=0 (threshold: bare literal <= {2})" -f $scanned, $totalLineHeightCalls, $MaxAllowedLiteral)
exit 0
