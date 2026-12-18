#Requires -Version 5.1
<#
.SYNOPSIS
    Jmail 升级修复助手（0.8.15/0.8.16 → 0.8.17 一次性救生包）静态校验 + 自检。
.DESCRIPTION
    不运行被测 Jmail.exe、不联网、不改动任何真实安装。检查项：
      1) .cmd 存在 / 前缀纯 ASCII / CRLF 换行 / PS 负载标记唯一
      2) 内嵌 PowerShell 负载语法 parser 0 错
      3) 提取负载 -SelfTest（纯函数自检：SHA 格式/PE 版本匹配/备份名/发布配置占位 fail-closed 等）
      4) 发布配置占位状态（-RequireReleaseSha 时，占位 SHA 判 FAIL）
      5) 真实已发布 exe 的静态 PE 版本读取（releases\v0.8.16\Jmail-0.8.16.exe，只读不运行）
      6) token 白名单（token.php / file.php 同口径含 Jmail-Upgrade-Fix*.cmd）+ php -l
      7) node --check（i18n.js / dl-token.js）+ download 页面静态检查（HTML 配平 / 救生包入口 / 三语键）
.PARAMETER RequireReleaseSha
    发布闸门模式：要求 $TARGET_SHA256 已替换为 64 位 hex（占位符判 FAIL）。
.PARAMETER HelperPath
    可选：校验指定的 .cmd 副本（默认 website\downloads\Jmail-Upgrade-Fix.cmd）。
.NOTES
    退出码：0 PASS；1 FAIL。证据输出可直接 tee 到 evidence 文件。
#>
param([switch]$RequireReleaseSha, [string]$HelperPath = '')

$ErrorActionPreference = 'Stop'
$ScriptRoot = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
$RepoRoot = (Resolve-Path (Join-Path $ScriptRoot '..')).Path
$Helper = if ($HelperPath -ne '') { (Resolve-Path -LiteralPath $HelperPath).Path } else { Join-Path $RepoRoot 'website\downloads\Jmail-Upgrade-Fix.cmd' }
$script:Fails = 0

function Emit {
    param([string]$Line)
    Write-Output $Line
}

function Check {
    param([string]$Name, [bool]$Ok, [string]$Detail = '')
    if ($Detail -ne '') { $Name = $Name + ' (' + $Detail + ')' }
    if ($Ok) {
        Emit ('[PASS] ' + $Name)
    } else {
        $script:Fails++
        Emit ('[FAIL] ' + $Name)
    }
}

Emit ('VERIFY-UPGRADE-FIX repo=' + $RepoRoot)

# ---------- 1) .cmd 文件与封装 ----------
Check 'helper 存在' (Test-Path -LiteralPath $Helper -PathType Leaf) $Helper
if (-not (Test-Path -LiteralPath $Helper)) {
    Emit 'UPGRADE-FIX-VERIFY: FAIL fails=1'
    exit 1
}
$bytes = [System.IO.File]::ReadAllBytes($Helper)
$text = [System.IO.File]::ReadAllText($Helper, (New-Object System.Text.UTF8Encoding($false)))
$marker = '#__JMAIL_PS_BEGIN__'
$markerIdx = $text.IndexOf($marker)
$markerCount = ([regex]::Matches($text, [regex]::Escape($marker))).Count
Check 'PS 负载标记唯一' ($markerCount -eq 1) ("count=$markerCount")
Check 'PS 负载标记存在' ($markerIdx -gt 0)
$prefixText = if ($markerIdx -gt 0) { $text.Substring(0, $markerIdx) } else { '' }
$nonAscii = 0
foreach ($ch in $prefixText.ToCharArray()) { if ([int]$ch -gt 127) { $nonAscii++ } }
Check '.cmd 前缀（批处理启动器）纯 ASCII' ($nonAscii -eq 0) ("nonAscii=$nonAscii")
$crlf = ([regex]::Matches($text, "`r`n")).Count
$lf = ([regex]::Matches($text, "`n")).Count
Check '行尾统一 CRLF（batch 解析必需）' ($crlf -eq $lf -and $lf -gt 0) ("crlf=$crlf lf=$lf")
$hasLauncherBits = $text.StartsWith('@echo off') -and ($text.Contains('powershell.exe -NoLogo -NoProfile -ExecutionPolicy Bypass')) -and ($text.Contains('endlocal & exit /b %JMAIL_FIX_EXIT%'))
Check '启动器含 @echo off / powershell Bypass / exit code 透传' $hasLauncherBits

# ---------- 2) 内嵌负载语法 parse ----------
$payload = if ($markerIdx -ge 0) { $text.Substring($markerIdx) } else { '' }
$tokens = $null
$parseErrors = $null
[void][System.Management.Automation.Language.Parser]::ParseInput($payload, [ref]$tokens, [ref]$parseErrors)
Check '内嵌 PowerShell 负载 parser 0 错' ($null -ne $parseErrors -and $parseErrors.Count -eq 0) ("errors=$(@($parseErrors).Count)")

# ---------- 3) 负载 -SelfTest（纯函数，不接触 Jmail.exe） ----------
$tmpPs1 = Join-Path $env:TEMP ('jmail-upgrade-fix-selftest-' + [guid]::NewGuid().ToString('N') + '.ps1')
try {
    [System.IO.File]::WriteAllText($tmpPs1, $payload, (New-Object System.Text.UTF8Encoding($true)))
    $oldSelf = $env:JMAIL_FIX_SELFTEST
    $env:JMAIL_FIX_SELFTEST = '1'
    $selfOut = @(& powershell.exe -NoLogo -NoProfile -ExecutionPolicy Bypass -File $tmpPs1 -SelfTest 2>&1 | ForEach-Object { $_.ToString() })
    $selfExit = $LASTEXITCODE
    if ($null -eq $oldSelf) { Remove-Item Env:JMAIL_FIX_SELFTEST -ErrorAction SilentlyContinue } else { $env:JMAIL_FIX_SELFTEST = $oldSelf }
    foreach ($line in $selfOut) { Emit ('  ' + $line) }
    $selfSummary = ($selfOut | Where-Object { $_ -match '^UPGRADE-FIX-SELFTEST:' } | Select-Object -Last 1)
    Check '负载 -SelfTest 退出码 0' ($selfExit -eq 0) ("exit=$selfExit")
    Check '负载 -SelfTest 汇总 FAIL=0' ($selfSummary -match 'FAIL=0') ("$selfSummary")
} finally {
    if (Test-Path -LiteralPath $tmpPs1) { Remove-Item -LiteralPath $tmpPs1 -Force -ErrorAction SilentlyContinue }
}

# ---------- 4) 发布配置 ----------
function Get-ConfigLiteral {
    param([string]$Name)
    $m = [regex]::Match($payload, '\$' + $Name + '\s*=\s*''([^'']*)''')
    if ($m.Success) { return $m.Groups[1].Value }
    return $null
}
$cfgVersion = Get-ConfigLiteral 'TARGET_VERSION'
$cfgUrl = Get-ConfigLiteral 'TARGET_URL'
$cfgSha = Get-ConfigLiteral 'TARGET_SHA256'
Emit ("  config version='{0}' url='{1}' sha='{2}'" -f $cfgVersion, $cfgUrl, $cfgSha)
Check 'TARGET_VERSION 格式' ($cfgVersion -match '^\d+\.\d+\.\d+$')
Check 'TARGET_URL 为 jmail.cn/downloads 下 exe' ($cfgUrl -match '^https://jmail\.cn/downloads/[A-Za-z0-9._-]+\.exe$')
$shaIsRelease = ($cfgSha -match '^[0-9a-fA-F]{64}$')
$shaIsPlaceholder = ($cfgSha -eq '__JMAIL_0817_SHA256__')
Check 'TARGET_SHA256 为 64 位 hex 或约定占位符' ($shaIsRelease -or $shaIsPlaceholder) ("state=" + $(if ($shaIsRelease) { 'RELEASE-SHA' } else { 'PLACEHOLDER' }))
if ($RequireReleaseSha) {
    Check '发布闸门：TARGET_SHA256 已替换为真实发布值' $shaIsRelease
} else {
    Emit ("  NOTE 发布闸门模式（-RequireReleaseSha）未开；当前 SHA 状态=" + $(if ($shaIsRelease) { 'RELEASE-SHA' } else { 'PLACEHOLDER（必须发布时替换）' }))
}

# ---------- 5) 真实已发布 exe 的静态 PE 版本（只读，不运行） ----------
$oldExe = Join-Path $RepoRoot 'releases\v0.8.16\Jmail-0.8.16.exe'
if ((Test-Path -LiteralPath $oldExe -PathType Leaf) -and $payload.Length -gt 0) {
    try {
        $defsEnd = $payload.LastIndexOf('# 入口')
        Check '负载入口分段标记存在（静态函数切片）' ($defsEnd -gt 0)
        if ($defsEnd -gt 0) {
            $defs = $payload.Substring(0, $defsEnd)
            Invoke-Expression $defs
            $tmpDir = New-FixTempDir
            try {
                $vi = Get-PeVersionFromCopy -Path $oldExe -WorkDir $tmpDir
            } finally {
                Remove-FixTempDirSafe $tmpDir
            }
            Emit ("  static-pe 0.8.16 exe: FileVersion={0} Raw={1}" -f $vi.FileVersion, $vi.FileVersionRaw)
            Check '静态 PE 读取：0.8.16 已发布件 FileVersion=0.8.16' ($vi.FileVersion -eq '0.8.16')
            Check '静态 PE 匹配：0.8.16 匹配自身' (Test-PeVersionMatch $vi '0.8.16')
            Check '静态 PE 匹配：0.8.16 不匹配 0.8.17' (-not (Test-PeVersionMatch $vi '0.8.17'))

            # ---------- 5b) 路径解析 / 替换逻辑 fixture（仅临时目录里的假文件，不涉及真实 Jmail.exe） ----------
            $fx = New-FixTempDir
            try {
                $fakeExe = Join-Path $fx 'Jmail.exe'
                [System.IO.File]::WriteAllBytes($fakeExe, [byte[]](1, 2, 3, 4))
                Check 'Resolve-JmailExePath: 文件路径' ((Resolve-JmailExePath $fakeExe) -ieq $fakeExe)
                Check 'Resolve-JmailExePath: 目录路径补 Jmail.exe' ((Resolve-JmailExePath $fx) -ieq $fakeExe)
                $other = Join-Path $fx 'notjmail.exe'
                [System.IO.File]::WriteAllBytes($other, [byte[]](1))
                Check 'Resolve-JmailExePath: 非 Jmail.exe 拒绝' ($null -eq (Resolve-JmailExePath $other))

                $dest = Join-Path $fx 'install\Jmail.exe'
                New-Item -ItemType Directory -Path (Split-Path -Parent $dest) -Force | Out-Null
                [System.IO.File]::WriteAllBytes($dest, [System.Text.Encoding]::ASCII.GetBytes('OLD'))
                $stage = Join-Path (Split-Path -Parent $dest) 'Jmail.exe.new-test'
                [System.IO.File]::WriteAllBytes($stage, [System.Text.Encoding]::ASCII.GetBytes('NEW-BUILD-0.8.17'))
                $wantSha = Get-Sha256Hex $stage
                $okReplace = Install-NewExe -Stage $stage -ExePath $dest -TargetSha $wantSha
                Check 'Install-NewExe fixture: 同目录替换成功且哈希一致' ($okReplace -and ((Get-Sha256Hex $dest) -eq $wantSha))
            } finally {
                Remove-FixTempDirSafe $fx
            }
        }
    } catch {
        Check '静态 PE 版本读取' $false $_.Exception.Message
    }
} else {
    Emit '  NOTE 未找到 releases\v0.8.16\Jmail-0.8.16.exe，跳过静态 PE 版本读取'
}

# ---------- 6) token 白名单（PHP 双文件同口径）+ php -l ----------
$tokenPhp = Join-Path $RepoRoot 'website\api\download\token.php'
$filePhp = Join-Path $RepoRoot 'website\api\download\file.php'
$tokenText = [System.IO.File]::ReadAllText($tokenPhp, [System.Text.Encoding]::UTF8)
$fileText = [System.IO.File]::ReadAllText($filePhp, [System.Text.Encoding]::UTF8)
$globLiteral = "Jmail-Upgrade-Fix*.cmd"
$codeGlob = "@glob(DL_DOWNLOADS . '/Jmail-Upgrade-Fix*.cmd')"
Check 'token.php 白名单含救生包 glob（代码 1 处）' (([regex]::Matches($tokenText, [regex]::Escape($codeGlob))).Count -eq 1 -and $tokenText.Contains($globLiteral))
Check 'file.php 白名单含救生包 glob（代码 1 处）' (([regex]::Matches($fileText, [regex]::Escape($codeGlob))).Count -eq 1 -and $fileText.Contains($globLiteral))
$phpCmd = Get-Command php -ErrorAction SilentlyContinue
if ($phpCmd) {
    foreach ($pair in @(@('token.php', $tokenPhp), @('file.php', $filePhp))) {
        $lintOut = @(& php -l $pair[1] 2>&1 | ForEach-Object { $_.ToString() })
        $lintExit = $LASTEXITCODE
        foreach ($line in $lintOut) { Emit ('  ' + $line) }
        Check ("php -l " + $pair[0]) ($lintExit -eq 0) ("exit=$lintExit")
    }
} else {
    Emit '  NOTE 未找到 php，跳过 php -l'
}

# ---------- 7) JS 语法 + 页面静态检查 ----------
$nodeCmd = Get-Command node -ErrorAction SilentlyContinue
if ($nodeCmd) {
    foreach ($js in @('website\assets\i18n.js', 'website\assets\dl-token.js')) {
        $p = Join-Path $RepoRoot $js
        $out = @(& node --check $p 2>&1 | ForEach-Object { $_.ToString() })
        $code = $LASTEXITCODE
        Check ("node --check " + $js) ($code -eq 0) ("exit=$code")
        if ($code -ne 0) { foreach ($line in $out) { Emit ('  ' + $line) } }
    }
    $checker = Join-Path $RepoRoot 'scripts\check-website-download.mjs'
    $out2 = @(& node $checker 2>&1 | ForEach-Object { $_.ToString() })
    $code2 = $LASTEXITCODE
    foreach ($line in $out2) { Emit ('  ' + $line) }
    Check 'download.html 静态检查（配平/入口/三语/token 放行）' ($code2 -eq 0 -and (($out2 -join "`n") -match 'DOWNLOAD-PAGE-CHECK: PASS')) ("exit=$code2")
} else {
    Check 'node 可用' $false '未找到 node'
}

# ---------- 汇总 ----------
if ($script:Fails -eq 0) {
    Emit 'UPGRADE-FIX-VERIFY: PASS fails=0'
    exit 0
}
Emit ("UPGRADE-FIX-VERIFY: FAIL fails={0}" -f $script:Fails)
exit 1
