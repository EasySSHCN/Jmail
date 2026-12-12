<#
.SYNOPSIS
  Jmail VIP 发布门禁（方案 §9.3 第 6 步的机器判定器）。

.DESCRIPTION
  只做「可在任意时刻复算」的静态断言，不跑编译（编译由调用方另跑）。
  设计纪律：
    1. 机器判据用**显式标记**输出（VIP-GATE: <id> PASS|FAIL <detail>），不匹配自然语言；
    2. 输出一律 Write-Output（走 stdout），便于父脚本/CI 用 *>&1 或管道捕获；
    3. 每条断言都必须能区分「有」与「没有」——计数类判据同时打印**分子**；
    4. `-SelfTest` 跑正反两个用例（应放行的过、应拦住的拦住），否则门禁本身不可信。

.PARAMETER Root
  仓库根（含 core/、windows/、website-vip/、tools/）。默认取本脚本上一级的上一级。

.PARAMETER AllowPlaceholder
  开发期允许公钥仍为占位符（正式发版**不得**带此开关）。

.PARAMETER SelfTest
  对门禁做正反自测（在临时目录构造 fixture，不碰真实仓库）。

.EXAMPLE
  pwsh -File scripts\verify-vip-gate.ps1
  输出末行 VIP-GATE-RESULT=PASS 且退出码 0 才可发版。

.NOTES
  * 本文件含中文，必须 UTF-8 **with BOM**（项目红线 §3-7）。
#>
[CmdletBinding()]
param(
    [string]$Root = "",
    [switch]$AllowPlaceholder,
    [switch]$SelfTest
)

$ErrorActionPreference = 'Stop'
$script:Results = New-Object System.Collections.ArrayList

function Add-Gate {
    param([string]$Id, [bool]$Pass, [string]$Detail)
    $tag = if ($Pass) { 'PASS' } else { 'FAIL' }
    [void]$script:Results.Add([pscustomobject]@{ Id = $Id; Pass = $Pass; Detail = $Detail })
    Write-Output ("VIP-GATE: {0,-22} {1} {2}" -f $Id, $tag, $Detail)
}

function Get-MatchCount {
    param([string]$Pattern, [string]$File)
    if (-not (Test-Path -LiteralPath $File)) { return -1 }
    return @(Select-String -LiteralPath $File -Pattern $Pattern -AllMatches -ErrorAction SilentlyContinue).Count
}

# ────────────────────────────────────────────── 门禁本体（对 $Root 生效）

function Invoke-Gate {
    param([string]$RepoRoot, [bool]$AllowPh)

    $vipRs    = Join-Path $RepoRoot 'core\crates\jmail-api\src\vip.rs'
    $licLib   = Join-Path $RepoRoot 'core\crates\jmail-license\src\lib.rs'
    $cfgPhp   = Join-Path $RepoRoot 'website-vip\api\config.php'
    $storeTs  = Join-Path $RepoRoot 'windows\src\src\store.ts'
    $wizard   = Join-Path $RepoRoot 'windows\src\src\components\AccountWizard.tsx'
    $signer   = Join-Path $RepoRoot 'tools\jmail-vip-signer\src\main.rs'

    # G1 公钥占位符清零（发版硬门禁）
    # ⚠ 判据修正（2026-12-13 实证）：方案 §9.3 写的是「grep -c PLACEHOLDER vip.rs == 0」，
    #    但**不可字面执行** —— 检测占位符的那个分支、它的错误文案与单测本身都必须写出这个词。
    #    真正要判的是「常量值里有没有占位符」，所以这里直接解析常量值，而不是数文件里出现几次。
    $ph = Get-MatchCount 'PLACEHOLDER' $vipRs   # 仅作参考信息，不参与判定
    $keyVal = ''
    if (Test-Path -LiteralPath $vipRs) {
        $m = Select-String -LiteralPath $vipRs -Pattern 'PRODUCT_VIP_PUBLIC_KEY_B64\s*:\s*&str\s*=\s*"([^"]*)"'
        if ($m -and $m.Matches.Count -gt 0) { $keyVal = $m.Matches[0].Groups[1].Value }
    }
    if ($AllowPh) {
        Add-Gate 'G1-PUBKEY-NOT-PLACEHOLDER' $true ("常量值长度={0}（本次允许占位，仅开发期；文件内 PLACEHOLDER 字样={1} 处，仅供参考）" -f $keyVal.Length, $ph)
    } else {
        $okG1 = ($keyVal.Length -gt 0) -and (-not $keyVal.Contains('PLACEHOLDER')) -and ($keyVal.Length -eq 43)
        Add-Gate 'G1-PUBKEY-NOT-PLACEHOLDER' $okG1 ("常量值长度={0}（应为 43）含PLACEHOLDER={1}；文件内字样={2} 处(参考)" -f $keyVal.Length, $keyVal.Contains('PLACEHOLDER'), $ph)
    }

    # G2 私钥不入仓（方案 §7.1）
    $priv = Get-MatchCount 'BEGIN (PRIVATE|ENCRYPTED) KEY' $vipRs
    $privLic = Get-MatchCount 'BEGIN (PRIVATE|ENCRYPTED) KEY' $licLib
    $privSigner = Get-MatchCount 'BEGIN (PRIVATE|ENCRYPTED) KEY' $signer
    $privAll = @($priv, $privLic, $privSigner | Where-Object { $_ -gt 0 }).Count
    Add-Gate 'G2-NO-PRIVATE-KEY-IN-SRC' ($privAll -eq 0) ("源码内 PEM 私钥块={0}（vip.rs={1}, license={2}, signer={3}）" -f $privAll, $priv, $privLic, $privSigner)

    # G3 私钥/密钥目录未被 git 跟踪
    $gitDir = Join-Path $RepoRoot '.git'
    if (Test-Path -LiteralPath $gitDir) {
        $tracked = @()
        try {
            $tracked = @(git -C $RepoRoot ls-files 2>$null | Where-Object { $_ -match '(?i)(\.pk8|\.pk8\.enc|\.age$|jmail-keys/|\.db-wal$|\.db-shm$)' })
        } catch { $tracked = @('<git ls-files 失败>') }
        Add-Gate 'G3-NO-KEY-FILES-TRACKED' ($tracked.Count -eq 0) ("被跟踪的密钥/库文件={0}{1}" -f $tracked.Count, $(if ($tracked.Count -gt 0) { ' → ' + ($tracked -join ', ') } else { '' }))
    } else {
        Add-Gate 'G3-NO-KEY-FILES-TRACKED' $false "非 git 工作树，无法判定（不可当作通过）"
    }

    # G4 双前缀：JMAILVIP1 是主前缀，JMAILPRO1 只作兼容存在
    $v1 = Get-MatchCount 'JMAILVIP1' $licLib
    $v0 = Get-MatchCount 'JMAILPRO1' $licLib
    Add-Gate 'G4-DUAL-PREFIX' (($v1 -gt 0) -and ($v0 -gt 0)) ("license/lib.rs 中 JMAILVIP1={0} JMAILPRO1={1}（同公钥同 payload，双接受）" -f $v1, $v0)

    # G5 tier 白名单含 vip 与 pro
    $tiersOk = $false; $tierDetail = 'license/lib.rs 不可读'
    if (Test-Path -LiteralPath $licLib) {
        $hasVip = (Select-String -LiteralPath $licLib -Pattern 'ACCEPTED_TIERS' -Quiet)
        $line = @(Select-String -LiteralPath $licLib -Pattern 'ACCEPTED_TIERS\s*:\s*\[&\s*str;\s*2\]\s*=\s*\[[^\]]*\]')
        if ($hasVip -and $line.Count -gt 0) {
            $txt = $line[0].Line
            $tiersOk = ($txt -match '"vip"') -and ($txt -match '"pro"')
            $tierDetail = "ACCEPTED_TIERS = " + $txt.Trim()
        }
    }
    Add-Gate 'G5-TIER-WHITELIST' $tiersOk $tierDetail

    # G6 users.vip_level 默认 free（注册≠会员）
    # 判据容错：PHP 源码里写在单引号字符串内，实际形态是 DEFAULT \'free\'（**两端引号都被转义**），
    # 因此刻意不匹配收尾引号，只用 .{0,3} 吃掉任意转义符（2026-12-13 两次实证：写死无转义/只吃前转义都会假 FAIL）。
    $dfltVip  = Get-MatchCount "vip_level TEXT NOT NULL DEFAULT .{0,3}'vip" $cfgPhp
    $dfltFree = Get-MatchCount "vip_level TEXT NOT NULL DEFAULT .{0,3}'free" $cfgPhp
    Add-Gate 'G6-VIP-LEVEL-DEFAULT-FREE' (($dfltFree -gt 0) -and ($dfltVip -eq 0)) ("config.php: DEFAULT 'free'={0} DEFAULT 'vip'={1}" -f $dfltFree, $dfltVip)

    # G7 Windows UI 改接 core 真值（不得再用本地常量判上限）
    $effLimit = Get-MatchCount 'effectiveLimit' $storeTs
    $wizHard  = Get-MatchCount 'FREE_ACCOUNT_LIMIT' $wizard
    Add-Gate 'G7-UI-READS-EFFECTIVE-LIMIT' (($effLimit -gt 0) -and ($wizHard -eq 0)) ("store.ts effectiveLimit={0}；AccountWizard 残留 FREE_ACCOUNT_LIMIT={1}" -f $effLimit, $wizHard)

    # G8 签发器 CLI 存在且带 keygen/sign/batch 三个子命令
    $signerOk = $false; $signerDetail = 'main.rs 不可读'
    if (Test-Path -LiteralPath $signer) {
        $k = (Select-String -LiteralPath $signer -Pattern '"keygen"\s*=>' -Quiet)
        $s = (Select-String -LiteralPath $signer -Pattern '"sign"\s*=>' -Quiet)
        $b = (Select-String -LiteralPath $signer -Pattern '"batch"\s*=>' -Quiet)
        $signerOk = $k -and $s -and $b
        $signerDetail = "keygen=$k sign=$s batch=$b"
    }
    Add-Gate 'G8-SIGNER-COMMANDS' $signerOk $signerDetail
}

# ────────────────────────────────────────────── 入口

if ($SelfTest) {
    $okAll = $true

    # 反向用例：占位公钥 + 默认 vip（转义形态） → G1、G6 都必须 FAIL
    Write-Output '--- SELFTEST: 反向用例（占位公钥 + DEFAULT vip 必须 FAIL）---'
    $tmp1 = Join-Path ([System.IO.Path]::GetTempPath()) ("vipgate-bad-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
    New-Item -ItemType Directory -Path (Join-Path $tmp1 'core\crates\jmail-api\src') -Force | Out-Null
    New-Item -ItemType Directory -Path (Join-Path $tmp1 'website-vip\api') -Force | Out-Null
    Set-Content -LiteralPath (Join-Path $tmp1 'core\crates\jmail-api\src\vip.rs') -Value 'pub const PRODUCT_VIP_PUBLIC_KEY_B64: &str = "PLACEHOLDER_REPLACE_WITH_REAL_PUBLIC_KEY";' -Encoding UTF8
    Set-Content -LiteralPath (Join-Path $tmp1 'website-vip\api\config.php') -Value "        vip_level TEXT NOT NULL DEFAULT \'vip\'," -Encoding UTF8
    $script:Results = New-Object System.Collections.ArrayList
    Invoke-Gate -RepoRoot $tmp1 -AllowPh $false
    $negG1 = @($script:Results | Where-Object { $_.Id -eq 'G1-PUBKEY-NOT-PLACEHOLDER' -and -not $_.Pass }).Count
    $negG6 = @($script:Results | Where-Object { $_.Id -eq 'G6-VIP-LEVEL-DEFAULT-FREE' -and -not $_.Pass }).Count
    Write-Output ("SELFTEST-NEGATIVE: G1 拦={0} G6 拦={1} → {2}" -f $negG1, $negG6, $(if (($negG1 -eq 1) -and ($negG6 -eq 1)) { 'OK' } else { 'BROKEN' }))
    if (($negG1 -ne 1) -or ($negG6 -ne 1)) { $okAll = $false }
    Remove-Item -Recurse -Force $tmp1 -ErrorAction SilentlyContinue

    # 正向用例：真实公钥形态 + 默认 free（转义形态） → G1、G6 都必须 PASS
    Write-Output '--- SELFTEST: 正向用例（真实公钥形态 + DEFAULT free 必须放行）---'
    $tmp2 = Join-Path ([System.IO.Path]::GetTempPath()) ("vipgate-good-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
    New-Item -ItemType Directory -Path (Join-Path $tmp2 'core\crates\jmail-api\src') -Force | Out-Null
    New-Item -ItemType Directory -Path (Join-Path $tmp2 'website-vip\api') -Force | Out-Null
    Set-Content -LiteralPath (Join-Path $tmp2 'core\crates\jmail-api\src\vip.rs') -Value 'pub const PRODUCT_VIP_PUBLIC_KEY_B64: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";' -Encoding UTF8
    Set-Content -LiteralPath (Join-Path $tmp2 'website-vip\api\config.php') -Value "        vip_level TEXT NOT NULL DEFAULT \'free\'," -Encoding UTF8
    $script:Results = New-Object System.Collections.ArrayList
    Invoke-Gate -RepoRoot $tmp2 -AllowPh $false
    $posG1 = @($script:Results | Where-Object { $_.Id -eq 'G1-PUBKEY-NOT-PLACEHOLDER' -and $_.Pass }).Count
    $posG6 = @($script:Results | Where-Object { $_.Id -eq 'G6-VIP-LEVEL-DEFAULT-FREE' -and $_.Pass }).Count
    Write-Output ("SELFTEST-POSITIVE: G1 放行={0} G6 放行={1} → {2}" -f $posG1, $posG6, $(if (($posG1 -eq 1) -and ($posG6 -eq 1)) { 'OK' } else { 'BROKEN' }))
    if (($posG1 -ne 1) -or ($posG6 -ne 1)) { $okAll = $false }
    Remove-Item -Recurse -Force $tmp2 -ErrorAction SilentlyContinue

    if ($okAll) { Write-Output 'VIP-GATE-SELFTEST=PASS'; exit 0 }
    Write-Output 'VIP-GATE-SELFTEST=FAIL'; exit 1
}

if ([string]::IsNullOrWhiteSpace($Root)) {
    $here = $PSScriptRoot
    if ([string]::IsNullOrWhiteSpace($here)) { $here = Split-Path -Parent $MyInvocation.MyCommand.Definition }
    $Root = Split-Path -Parent $here
}
$Root = (Resolve-Path -LiteralPath $Root).Path
Write-Output "VIP-GATE root=$Root allowPlaceholder=$($AllowPlaceholder.IsPresent)"

Invoke-Gate -RepoRoot $Root -AllowPh $AllowPlaceholder.IsPresent

$failed = @($script:Results | Where-Object { -not $_.Pass })
Write-Output ("VIP-GATE summary: total={0} passed={1} failed={2}" -f $script:Results.Count, ($script:Results.Count - $failed.Count), $failed.Count)
if ($failed.Count -eq 0) {
    Write-Output 'VIP-GATE-RESULT=PASS'
    exit 0
}
Write-Output ('VIP-GATE-RESULT=FAIL failed=' + (($failed | ForEach-Object { $_.Id }) -join ','))
exit 1
