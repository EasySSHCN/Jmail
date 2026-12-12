# =============================================================================
# verify-revoke-single-source.ps1
#
# 静态断言：`revoke.json` 的 `entries` 构造（sha256(码) 前 16 hex 的字符截断）
# 在本工作区**只有一个权威写入点** —— website-vip/api/vip-shared.php。
#
# 背景（2026-12-13）：改造前有两个生成点，各写一套截断逻辑：
#   ① website-vip/admin/api/revoke/build.php      （PHP，内联 substr($full, 0, 16)）
#   ② tools/jmail-vip-signer/src/main.rs          （Rust，.chars().take(16)）
# 同 schema 两套实现违反「同一事实只能有一个写入点」。收归后权威点定为 PHP，
# Rust 侧保留但必须带「离线兜底」标注 —— 本脚本就是这条纪律的机器判据。
#
# 判据（全部为静态文本检查，不需要两边都跑起来）
#   1) 「entries 构造点」定义 = 同一文件里既**构建 entries 列表**（`$entries[] =` /
#      `let entries` / `entries.push(`）又出现**截断到 16**（substr(...,0,16) /
#      .take(16) / slice(...,16) / [..16]）的每一处；
#   2) 其中落在 `website-vip\api\vip-shared.php` 的必须**恰好 1 处**（权威点）；
#   3) 其余任何一处，其**前 10 行内**必须出现字面量「离线兜底」，否则判违规；
#   4) 三条件同时满足才 PASS。
#
# 输出（机器判据看这两行 + 退出码）
#   REVOKE-SINGLE-SOURCE=PASS|FAIL
#   REVOKE-SINGLE-SOURCE-SELFTEST=PASS|FAIL   （仅 -SelfTest）
# 退出码 0 = PASS / 1 = FAIL（正反自测不过也非零）
#
# 自测（-SelfTest）：在 %TEMP% 造五个临时树，三假两真，答案必须全对：
#   A 两个写入点（无标注）            → 期望 FAIL
#   B 只有权威点                      → 期望 PASS
#   C 权威点被删、只剩第二点          → 期望 FAIL
#   D 权威点 + 带「离线兜底」的 Rust   → 期望 PASS
#   E 权威点 + 无标注的 Rust          → 期望 FAIL
#
# 输出流说明：**机器标记用 Write-Output（stdout 管道）**，人读明细用 [Console]::WriteLine
# （PS 5.1 里 Write-Host 走信息流，`2>&1` 抓不到；这里两类输出各走各的道，互不污染）。
#
# 兼容：Windows PowerShell 5.1；本文件含中文，必须 **UTF-8 with BOM**（无 BOM 会按 GBK 解码炸掉）
# =============================================================================

[CmdletBinding()]
param(
    [switch]$SelfTest,
    [string]$Root = ''
)

$ErrorActionPreference = 'Stop'

# ── 判据正则（单引号字符串，避免 PowerShell 插值）─────────────────────────────
$script:TruncPatterns = @(
    'substr\s*\([^;\r\n]*?,\s*0\s*,\s*16\s*\)',   # PHP substr($full, 0, 16)
    '\.take\s*\(\s*16\s*\)',                     # Rust .chars().take(16)
    'substring\s*\([^;\r\n]*?,\s*0\s*,\s*16\s*\)',
    'slice\s*\([^;\r\n]*?0\s*,\s*16\s*\)',
    '\[\s*0?\s*\.\.\s*16\s*\]'
)
$script:BuilderPatterns = @(
    '\$entries\s*\[\s*\]\s*=',    # PHP 追加
    '\blet\s+entries\b',          # Rust 绑定
    '\bentries\s*\.\s*push\s*\('  # JS/TS 追加
)
$script:FallbackMarker = '离线兜底'
$script:MarkerLookback = 10
$script:AuthSuffix = 'website-vip\api\vip-shared.php'
# 锚点窗口：只在「entries 构造语句」附近找截断，避免把无关的 16 字符截断算进来
# （例：signer `keygen` 里 `let fp16 = &fp[..16]` 是公钥指纹，与吊销清单无关）
$script:AnchorBefore = 8
$script:AnchorAfter = 8

function Say {
    param([string]$Text = '')
    [Console]::WriteLine($Text)
}

function Get-RevokeSites {
    <#
      扫一棵树，返回所有「entries 构造点」。
      对象字段：Path / RelativePath / Line / Text / IsAuthoritative / Marked
    #>
    param([string]$TreeRoot)

    $sites = New-Object System.Collections.ArrayList
    $files = @()
    $phpDir = Join-Path $TreeRoot 'website-vip'
    $rsDir = Join-Path $TreeRoot 'tools\jmail-vip-signer\src'
    if (Test-Path -LiteralPath $phpDir) {
        $files += @(Get-ChildItem -LiteralPath $phpDir -Recurse -File -Filter '*.php' -ErrorAction SilentlyContinue)
    }
    if (Test-Path -LiteralPath $rsDir) {
        $files += @(Get-ChildItem -LiteralPath $rsDir -Recurse -File -Filter '*.rs' -ErrorAction SilentlyContinue)
    }
    if ($files.Count -eq 0) {
        $files = @(Get-ChildItem -LiteralPath $TreeRoot -Recurse -File -ErrorAction SilentlyContinue |
            Where-Object { $_.Extension -eq '.php' -or $_.Extension -eq '.rs' })
    }

    foreach ($f in $files) {
        $lines = @(Get-Content -LiteralPath $f.FullName -Encoding UTF8 -ErrorAction SilentlyContinue)
        if ($lines.Count -eq 0) { continue }

        # ① 找「entries 构造语句」锚点（追加 / 绑定），再在锚点窗口内找「截断到 16」
        #    两步绑定是刻意的：单看截断会把公钥指纹之类的 16 字符截断误判成本清单的写入点
        $rel = $f.FullName
        if ($rel.StartsWith($TreeRoot, [System.StringComparison]::OrdinalIgnoreCase)) {
            $rel = $rel.Substring($TreeRoot.Length).TrimStart('\', '/')
        }
        $isAuth = $rel.ToLower().EndsWith($script:AuthSuffix.ToLower())
        $seen = @{}

        for ($i = 0; $i -lt $lines.Count; $i++) {
            $isAnchor = $false
            foreach ($bp in $script:BuilderPatterns) {
                if ($lines[$i] -match $bp) { $isAnchor = $true; break }
            }
            if (-not $isAnchor) { continue }

            $from = [Math]::Max(0, $i - $script:AnchorBefore)
            $to = [Math]::Min($lines.Count - 1, $i + $script:AnchorAfter)

            for ($j = $from; $j -le $to; $j++) {
                $hit = $false
                foreach ($tp in $script:TruncPatterns) {
                    if ($lines[$j] -match $tp) { $hit = $true; break }
                }
                if (-not $hit) { continue }
                if ($seen.ContainsKey($j)) { continue }
                $seen[$j] = $true

                # ② 标注窗口：本行及前 N 行内是否写了「离线兜底」
                $mFrom = [Math]::Max(0, $j - $script:MarkerLookback)
                $marked = $false
                for ($k = $mFrom; $k -le $j; $k++) {
                    if ($lines[$k].Contains($script:FallbackMarker)) { $marked = $true; break }
                }

                $null = $sites.Add([pscustomobject]@{
                    Path            = $f.FullName
                    RelativePath    = $rel
                    Line            = $j + 1
                    AnchorLine      = $i + 1
                    Text            = $lines[$j].Trim()
                    IsAuthoritative = $isAuth
                    Marked          = $marked
                })
            }
        }
    }
    return $sites
}

function Test-RevokeSingleSource {
    <#
      返回 hashtable：Ok / Sites / Reason / Auth / Unmarked
    #>
    param([string]$TreeRoot)

    $res = @{ Ok = $false; Sites = @(); Reason = ''; Auth = 0; Unmarked = 0 }
    if (-not (Test-Path -LiteralPath $TreeRoot)) {
        $res.Reason = ('根目录不存在：{0}' -f $TreeRoot)
        return $res
    }
    $sites = @(Get-RevokeSites -TreeRoot $TreeRoot)
    $res.Sites = $sites

    $auth = @($sites | Where-Object { $_.IsAuthoritative })
    $other = @($sites | Where-Object { -not $_.IsAuthoritative })
    $unmarked = @($other | Where-Object { -not $_.Marked })
    $res.Auth = $auth.Count
    $res.Unmarked = $unmarked.Count

    if ($auth.Count -ne 1) {
        $res.Reason = ('权威写入点（{0}）必须恰好 1 处，实际 {1} 处' -f $script:AuthSuffix, $auth.Count)
        return $res
    }
    if ($unmarked.Count -gt 0) {
        $d = @()
        foreach ($u in $unmarked) { $d += ('{0}:{1}' -f $u.RelativePath, $u.Line) }
        $res.Reason = ('存在未标注「离线兜底」的第二写入点：{0}' -f ($d -join ', '))
        return $res
    }
    $res.Ok = $true
    $res.Reason = ('权威点 1 处 + 标注过的兜底点 {0} 处' -f $other.Count)
    return $res
}

function Show-Sites {
    param($Sites)
    foreach ($s in $Sites) {
        $role = 'VIOLATION'
        if ($s.IsAuthoritative) { $role = 'auth' }
        elseif ($s.Marked) { $role = 'fallback' }
        Say ('    site {0}:{1}  role={2}  {3}' -f $s.RelativePath, $s.Line, $role, $s.Text)
    }
}

function Invoke-Check {
    <# 只返回 bool（明细走 Console，避免被赋值捕获） #>
    param([string]$TreeRoot, [string]$Label)
    $r = Test-RevokeSingleSource -TreeRoot $TreeRoot
    $tag = 'FAIL'
    if ($r.Ok) { $tag = 'PASS' }
    Say ('  {0}: {1}  （{2}）' -f $Label, $tag, $r.Reason)
    Show-Sites -Sites $r.Sites
    return [bool]$r.Ok
}

# ─────────────────────────────────────────────────────── 自测（正反五条）
if ($SelfTest) {
    Say '=== REVOKE-SINGLE-SOURCE 自测（造临时树，正反各若干）==='
    $base = Join-Path $env:TEMP ('vip-revoke-selftest-' + [Guid]::NewGuid().ToString('N').Substring(0, 8))
    $ok = $true
    try {
        # 权威点内容（模拟 vip-shared.php 的真实写法）
        $authBody = @'
<?php
function vip_revoke_entries(PDO $pdo): array {
    $entries = [];
    foreach ($rows as $r) {
        $full = hash('sha256', $r['code']);
        $hex16 = strtolower(substr($full, 0, 16));
        $entries[] = $hex16;
    }
    return $entries;
}
'@
        # 第二写入点（模拟改造前 build.php 的内联写法，且**不带**标注）
        $dupBody = @'
<?php
foreach ($rows as $r) {
    $full = hash('sha256', $r['code']);
    $entries[] = strtolower(substr($full, 0, 16));
}
'@
        # Rust 兜底点：带标注
        $rustMarked = @'
fn cmd_revoke() {
    // 离线兜底：权威生成点是 PHP 后台
    let entries: Vec<String> = hashes.iter().map(|h| h.chars().take(16).collect::<String>()).collect();
}
'@
        # Rust 兜底点：不带标注
        $rustBare = @'
fn cmd_revoke() {
    let entries: Vec<String> = hashes.iter().map(|h| h.chars().take(16).collect::<String>()).collect();
}
'@
        $utf8NoBom = New-Object System.Text.UTF8Encoding($false)

        # ---- A：两个写入点（无标注）→ 期望 FAIL
        $a = Join-Path $base 'case-a'
        $null = New-Item -ItemType Directory -Path (Join-Path $a 'website-vip\api') -Force
        $null = New-Item -ItemType Directory -Path (Join-Path $a 'website-vip\admin\api\revoke') -Force
        [IO.File]::WriteAllText((Join-Path $a 'website-vip\api\vip-shared.php'), $authBody, $utf8NoBom)
        [IO.File]::WriteAllText((Join-Path $a 'website-vip\admin\api\revoke\build.php'), $dupBody, $utf8NoBom)
        $gotA = Invoke-Check -TreeRoot $a -Label 'A 两个写入点（无标注）'

        # ---- B：只有权威点 → 期望 PASS
        $b = Join-Path $base 'case-b'
        $null = New-Item -ItemType Directory -Path (Join-Path $b 'website-vip\api') -Force
        [IO.File]::WriteAllText((Join-Path $b 'website-vip\api\vip-shared.php'), $authBody, $utf8NoBom)
        $gotB = Invoke-Check -TreeRoot $b -Label 'B 仅权威点'

        # ---- C：权威点被删、只剩无标注第二点 → 期望 FAIL
        $c = Join-Path $base 'case-c'
        $null = New-Item -ItemType Directory -Path (Join-Path $c 'website-vip\admin') -Force
        $null = New-Item -ItemType Directory -Path (Join-Path $c 'website-vip\api') -Force
        [IO.File]::WriteAllText((Join-Path $c 'website-vip\api\vip-shared.php'), "<?php`nfunction nothing() { return 1; }`n", $utf8NoBom)
        [IO.File]::WriteAllText((Join-Path $c 'website-vip\admin\dup.php'), $dupBody, $utf8NoBom)
        $gotC = Invoke-Check -TreeRoot $c -Label 'C 权威点缺失'

        # ---- D：权威点 + 带标注的 Rust 兜底 → 期望 PASS
        $d = Join-Path $base 'case-d'
        $null = New-Item -ItemType Directory -Path (Join-Path $d 'website-vip\api') -Force
        $null = New-Item -ItemType Directory -Path (Join-Path $d 'tools\jmail-vip-signer\src') -Force
        [IO.File]::WriteAllText((Join-Path $d 'website-vip\api\vip-shared.php'), $authBody, $utf8NoBom)
        [IO.File]::WriteAllText((Join-Path $d 'tools\jmail-vip-signer\src\main.rs'), $rustMarked, $utf8NoBom)
        $gotD = Invoke-Check -TreeRoot $d -Label 'D 权威点 + 标注过的 Rust 兜底'

        # ---- E：权威点 + 无标注 Rust → 期望 FAIL
        $e = Join-Path $base 'case-e'
        $null = New-Item -ItemType Directory -Path (Join-Path $e 'website-vip\api') -Force
        $null = New-Item -ItemType Directory -Path (Join-Path $e 'tools\jmail-vip-signer\src') -Force
        [IO.File]::WriteAllText((Join-Path $e 'website-vip\api\vip-shared.php'), $authBody, $utf8NoBom)
        [IO.File]::WriteAllText((Join-Path $e 'tools\jmail-vip-signer\src\main.rs'), $rustBare, $utf8NoBom)
        $gotE = Invoke-Check -TreeRoot $e -Label 'E 权威点 + 无标注 Rust'

        if ($gotA) { $ok = $false; Say '  !! 用例 A 应 FAIL 却 PASS —— 判据无判别力（漏拦）' }
        if (-not $gotB) { $ok = $false; Say '  !! 用例 B 应 PASS 却 FAIL —— 判据过严（误拦）' }
        if ($gotC) { $ok = $false; Say '  !! 用例 C 应 FAIL 却 PASS —— 权威点被删也能过' }
        if (-not $gotD) { $ok = $false; Say '  !! 用例 D 应 PASS 却 FAIL —— 标注放行逻辑不生效' }
        if ($gotE) { $ok = $false; Say '  !! 用例 E 应 FAIL 却 PASS —— 标注检查不生效' }
    }
    finally {
        if (Test-Path -LiteralPath $base) { Remove-Item -LiteralPath $base -Recurse -Force -ErrorAction SilentlyContinue }
    }
    if ($ok) {
        Write-Output 'REVOKE-SINGLE-SOURCE-SELFTEST=PASS'
        exit 0
    }
    Write-Output 'REVOKE-SINGLE-SOURCE-SELFTEST=FAIL'
    exit 1
}

# ─────────────────────────────────────────────────────── 真实树检查
if ([string]::IsNullOrWhiteSpace($Root)) {
    $Root = Split-Path -Parent $PSScriptRoot
}
$Root = (Resolve-Path -LiteralPath $Root).Path

Say '=== REVOKE-SINGLE-SOURCE 静态断言 ==='
Say ('  root = {0}' -f $Root)
Say ('  权威写入点 = {0}' -f $script:AuthSuffix)

$r = Test-RevokeSingleSource -TreeRoot $Root
Show-Sites -Sites $r.Sites
Say ('  判定：{0}' -f $r.Reason)

if ($r.Ok) {
    Write-Output 'REVOKE-SINGLE-SOURCE=PASS'
    exit 0
}
Write-Output 'REVOKE-SINGLE-SOURCE=FAIL'
exit 1
