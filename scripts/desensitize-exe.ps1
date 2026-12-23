# desensitize-exe.ps1 — 产物层脱敏（等长字节替换）
# 背景：vendored OpenSSL 把构建期 OPENSSLDIR/ENGINESDIR/MODULESDIR 烧进 libcrypto；
#       Rust panic location 会把 cargo registry 绝对路径写进二进制。这些字符串在
#       release(strip=true) 后依旧存在，只能做产物层等长替换（W41 配方，2026-12-11 重建）。
# 纪律：替换必须**等长**（不改变 PE 布局/节偏移）；复扫必须 0 命中；不改源码。
# 用法：powershell -File scripts\desensitize-exe.ps1 -ExePath <path> [-RepoRoot <path>]
param(
    [Parameter(Mandatory = $true)][string]$ExePath,
    [string]$RepoRoot
)
$ErrorActionPreference = 'Stop'
$ScriptRoot = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
if (-not $RepoRoot) { $RepoRoot = (Resolve-Path (Join-Path $ScriptRoot '..')).Path }
if (-not (Test-Path $ExePath)) { throw "exe 不存在: $ExePath" }

# 规则表：old → new 必须等长（脚本会断言）
$rules = @(
    @{ old = '<USERPROFILE>/<USER>';                                        new = '<USERPROFILE>/buildr' },
    @{ old = '<USERPROFILE>/<USER>';                                        new = '<USERPROFILE>/buildr' },
    @{ old = '<BUILD_ROOT>\.cargo';                                          new = 'C:\buil\cargo' },
    @{ old = '<BUILD_ROOT>\android-sdk';                                     new = 'C:\build\sdk000000' },
    @{ old = '<USER>';                                                 new = 'user00' }
    # R-20260812 补：工作区路径段（脚本自身规则集原本未覆盖，v0.8.2 发布时实测 11 处残留）
    @{ old = '<WORKSPACE_ROOT>';                                       new = 'localfixture-000' }
    @{ old = '<WORKSPACE>';                                      new = 'sandbox-project00' }
)
foreach ($r in $rules) {
    if ($r.old.Length -ne $r.new.Length) { throw "规则长度不等长：'$($r.old)'($($r.old.Length)) → '$($r.new)'($($r.new.Length))" }
}

$bytes = [System.IO.File]::ReadAllBytes($ExePath)
$ascii = [System.Text.Encoding]::GetEncoding('latin1').GetString($bytes)
$applied = @{}
foreach ($r in $rules) {
    $n = ([regex]::Matches($ascii, [regex]::Escape($r.old))).Count
    if ($n -gt 0) {
        $ascii = $ascii.Replace($r.old, $r.new)
        $applied[$r.old] = $n
    }
}
$outBytes = [System.Text.Encoding]::GetEncoding('latin1').GetBytes($ascii)
if ($outBytes.Length -ne $bytes.Length) { throw "替换后长度变化（$($bytes.Length) → $($outBytes.Length)），已中止" }
[System.IO.File]::WriteAllBytes($ExePath, $outBytes)

Write-Output "== 替换明细 =="
if ($applied.Count -eq 0) { Write-Output "  （无命中，已是脱敏态）" }
foreach ($k in $applied.Keys) { Write-Output ("  {0,-60} x{1}" -f $k, $applied[$k]) }

# 复扫：任何残留敏感串都算失败
$rescan = [System.Text.Encoding]::GetEncoding('latin1').GetString([System.IO.File]::ReadAllBytes($ExePath))
$bad = @()
foreach ($needle in @('<USER>', 'B:\Users', '<BUILD_ROOT>')) {
    $c = ([regex]::Matches($rescan, [regex]::Escape($needle))).Count
    if ($c -gt 0) { $bad += "$needle x$c" }
}
if ($bad.Count -gt 0) { throw ("脱敏后仍有残留: " + ($bad -join '; ')) }
$sha = (Get-FileHash $ExePath -Algorithm SHA256).Hash.ToLower()
Write-Output "== 复扫通过（0 残留） =="
Write-Output ("sha256 = " + $sha + "  size = " + $outBytes.Length)
exit 0
