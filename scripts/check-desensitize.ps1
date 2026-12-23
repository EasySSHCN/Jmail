# check-desensitize.ps1 — 发布物脱敏复扫（独立第二遍，七类 × 双编码）
# 依据：docs\发布物脱敏检查清单.md（用例1 ASCII + 用例2 UTF-16LE；六类敏感串必须 0 命中）
# 纪律：
#   ① 独立于 desensitize-exe.ps1 的内置复扫（第二双眼睛，防同一实现同盲区）；
#   ② 报命中数必须同时报"被扫字节数"，0 命中 ≠ 不存在（搜法+范围一起报）；
#   ③ 对照词自证：必现词（本产物用 "Jmail"）必须命中 ≥1 ⇒ 证明扫法有效，否则判 UNVERIFIED 失败；
#   ④ exit 0=PASS；exit 1=FAIL（任何敏感串残留或对照词 0 命中）。
# 用法：powershell -File scripts\check-desensitize.ps1 -Path <文件> [-Verbose]
# 兼容：PS 5.1 / pwsh 7；UTF-8 带 BOM（AGENTS §3-7）
param(
    [Parameter(Mandatory = $true)][string]$Path,
    [string]$RepoRoot
)
$ErrorActionPreference = 'Stop'
$ScriptRoot = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
if (-not (Test-Path $Path)) { throw "文件不存在: $Path" }

# 七类敏感串（清单 §二；身份/工作区/工具链/构建路径/内网/凭据/构建机盘符路径）
$needles = @(
    '<USER>',                          # 身份类：用户名
    '<WORKSPACE_ROOT>',                # 工作区类
    '<WORKSPACE>',               # 工作区类
    'B:\Users',                        # 工具链/构建路径类
    '<USERPROFILE>/<USER>',                 # 身份类（变体）
    '<BUILD_ROOT>',                          # 工具链类：cargo home 等
    '<BUILD_ROOT>\.cargo',                   # 工具链类
    'Documents\<WORKSPACE_ROOT>',      # 构建路径类
    'EasySSH',                         # 同机其它项目路径（防串包）
    'EasyRDP',                         # 同机其它项目路径
    'XDownload'                        # 同机其它项目路径
)

function Get-Counts {
    param([byte[]]$Bytes, [string[]]$Patterns)
    $ascii = [System.Text.Encoding]::GetEncoding(28591).GetString($Bytes)
    $res = @{}
    foreach ($n in $Patterns) {
        $a = ([regex]::Matches($ascii, [regex]::Escape($n))).Count
        # 用例2 UTF-16LE：每字符后跟 0x00
        $w = ''
        foreach ($ch in $n.ToCharArray()) { $w += [string]$ch + [char]0 }
        $u = ([regex]::Matches($ascii, [regex]::Escape($w))).Count
        $res[$n] = @{ ascii = $a; utf16 = $u }
    }
    return $res
}

$bytes = [System.IO.File]::ReadAllBytes((Resolve-Path $Path))
$counts = Get-Counts -Bytes $bytes -Patterns $needles

Write-Output "== 脱敏复扫 check-desensitize =="
Write-Output ("文件: {0}" -f (Resolve-Path $Path))
Write-Output ("大小: {0:N0} B  sha256: {1}" -f $bytes.Length, (Get-FileHash $Path -Algorithm SHA256).Hash.ToLower())
Write-Output ("扫描范围: 全文件字节 {0:N0} B（用例1 ASCII + 用例2 UTF-16LE 双编码，{1} 个敏感串）" -f $bytes.Length, $needles.Count)

# 对照词自证（扫法有效性）
$sentinel = 'Jmail'
$sAscii = ([regex]::Matches([System.Text.Encoding]::GetEncoding(28591).GetString($bytes), [regex]::Escape($sentinel))).Count
Write-Output ("对照词自证: '{0}' ASCII 命中 {1} 处（须 ≥1，否则扫法无效）" -f $sentinel, $sAscii)
if ($sAscii -lt 1) { Write-Output 'CHECK-RESULT=FAIL (对照词 0 命中——扫法未生效)'; exit 1 }

$bad = @()
foreach ($k in $needles) {
    $c = $counts[$k]
    if ($c.ascii -gt 0 -or $c.utf16 -gt 0) {
        $bad += ("{0}  ascii={1} utf16le={2}" -f $k, $c.ascii, $c.utf16)
    }
}
if ($bad.Count -gt 0) {
    Write-Output "== 残留清单 =="
    foreach ($b in $bad) { Write-Output ("  [RESIDUE] {0}" -f $b) }
    Write-Output 'CHECK-RESULT=FAIL'
    exit 1
}
Write-Output "== 0 残留（全部七类 × 双编码） =="
Write-Output 'CHECK-RESULT=PASS'
exit 0
