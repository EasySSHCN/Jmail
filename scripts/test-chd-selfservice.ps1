#requires -Version 5.1
<#
.SYNOPSIS
  Windows 测试机 自助预检脚本的静态/无连接单测（PowerShell 5.1 parse + -NoConnect/-SimulateInput）。

.DESCRIPTION
  本测试绝不连接 Windows 测试机、不启动 mstsc、不改任何远端状态；仅用 Jmail/evidence/chd-selfservice-20261220
  下的模拟快照验证解析与退出码。
#>
[CmdletBinding()]
param()

$ErrorActionPreference = 'Continue'
try {
    $utf8 = New-Object System.Text.UTF8Encoding($false)
    [Console]::OutputEncoding = $utf8
    $OutputEncoding = $utf8
} catch { }

$scriptDir = $PSScriptRoot
$jmailRoot = Split-Path -Parent $scriptDir
$fixtureDir = Join-Path $jmailRoot 'evidence\chd-selfservice-20261220'
$scriptFiles = @(
    (Join-Path $scriptDir 'chd-common.ps1'),
    (Join-Path $scriptDir 'chd-<会话>.ps1'),
    (Join-Path $scriptDir 'chd-360-baseline.ps1'),
    (Join-Path $scriptDir 'chd-window-preflight.ps1')
)

$results = @()
function Add-Result([string]$Name, [bool]$Pass, [string]$Detail) {
    $script:results += [pscustomobject]@{ Name = $Name; Pass = $Pass; Detail = $Detail }
}
function Invoke-Case {
    param([string]$ScriptPath, [string[]]$Arguments)
    $out = & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $ScriptPath @Arguments 2>&1
    $rc = $LASTEXITCODE
    $lines = @($out | ForEach-Object { "$_" })
    return [pscustomobject]@{ ExitCode = $rc; Lines = $lines; Text = ($lines -join "`n") }
}

Write-Output '=== 1) PowerShell 5.1 parse + UTF-8 BOM ==='
foreach ($f in $scriptFiles) {
    $tokens = $null
    $errors = $null
    [void][System.Management.Automation.Language.Parser]::ParseFile($f, [ref]$tokens, [ref]$errors)
    $bytes = [IO.File]::ReadAllBytes($f)
    $bom = ($bytes.Length -ge 3 -and $bytes[0] -eq 0xEF -and $bytes[1] -eq 0xBB -and $bytes[2] -eq 0xBF)
    $ok = ($errors.Count -eq 0 -and $bom)
    Add-Result ("PARSE " + (Split-Path -Leaf $f)) $ok ("errors=" + $errors.Count + " bom=" + $bom)
    Write-Output ((Split-Path -Leaf $f) + " parse_errors=" + $errors.Count + " bom=" + $bom)
}

Write-Output '=== 2) python helper syntax ==='
$helper = Join-Path $scriptDir 'chd-ssh-exec.py'
$py = & python -c "import sys; compile(open(sys.argv[1], encoding='utf-8').read(), sys.argv[1], 'exec'); print('PY_COMPILE_OK')" $helper 2>&1
$pyOk = (($py -join "`n") -match 'PY_COMPILE_OK')
Add-Result 'PY_COMPILE chd-ssh-exec.py' $pyOk (($py -join ' '))
Write-Output ("chd-ssh-exec.py " + ($py -join ' '))

Write-Output '=== 3) -NoConnect 模拟用例 ==='
$cases = @(
    @{ Name = 'session active (zh) -> PASS/0'; File = 'chd-<会话>.ps1'; Sim = 'sim-active-clean.txt'; Args = @('-NoConnect','-SimulateInput'); ExpectExit = 0; Contains = @('RDP_VERDICT=PASS','RDP_SESSION=rdp-tcp#11','CONNECT=SKIPPED') },
    @{ Name = 'session no rdp -> NEED_LAUNCH/2'; File = 'chd-<会话>.ps1'; Sim = 'sim-no-rdp-blocked360.txt'; Args = @('-NoConnect','-SimulateInput'); ExpectExit = 2; Contains = @('RDP_VERDICT=NEED_LAUNCH','AUTO_RDP=SKIPPED') },
    @{ Name = '360 clean baseline -> 0'; File = 'chd-360-baseline.ps1'; Sim = 'sim-active-clean.txt'; Args = @('-NoConnect','-SimulateInput'); ExpectExit = 0; Contains = @('VERDICT=CLEAN_BASELINE','PRESENT_360TRAY=false','PRESENT_360SD=false','ZHUDONGFANGYU_RUNNING=true','ZHUDONGFANGYU_SESSIONS=0') },
    @{ Name = '360 present -> BLOCKED/3'; File = 'chd-360-baseline.ps1'; Sim = 'sim-active-blocked360.txt'; Args = @('-NoConnect','-SimulateInput'); ExpectExit = 3; Contains = @('VERDICT=BLOCKED:ANTIVIRUS_PRESENT','BLOCKED:ANTIVIRUS_PRESENT','PRESENT_360TRAY=true','WARNING=') },
    @{ Name = 'preflight clean -> PASS/0'; File = 'chd-window-preflight.ps1'; Sim = 'sim-active-clean.txt'; Args = @('-NoConnect','-SimulateInput'); ExpectExit = 0; Contains = @('RESULT=PASS','ANTIVIRUS_PRESENT=false','JMAIL_COUNT=0','WEBVIEW2_COUNT=0','MAIN_DATA_DB_MATCH=true','MAIN_DATA_SECRETS_MATCH=true','AUTO_RDP=SKIPPED') },
    @{ Name = 'preflight 360 -> 3'; File = 'chd-window-preflight.ps1'; Sim = 'sim-active-blocked360.txt'; Args = @('-NoConnect','-SimulateInput'); ExpectExit = 3; Contains = @('RESULT=BLOCKED:ANTIVIRUS_PRESENT','ANTIVIRUS_VERDICT=BLOCKED:ANTIVIRUS_PRESENT','EXIT_CODE=3') },
    @{ Name = 'preflight no rdp -> 2'; File = 'chd-window-preflight.ps1'; Sim = 'sim-no-rdp-blocked360.txt'; Args = @('-NoConnect','-SimulateInput'); ExpectExit = 2; Contains = @('RESULT=BLOCKED:RDP_SESSION_REQUIRED','EXIT_CODE=2') },
    @{ Name = 'preflight process present -> 4'; File = 'chd-window-preflight.ps1'; Sim = 'sim-active-other.txt'; Args = @('-NoConnect','-SimulateInput'); ExpectExit = 4; Contains = @('RESULT=BLOCKED:PROCESS_PRESENT','JMAIL_COUNT=1','WEBVIEW2_COUNT=1','MAIN_DATA_DB_MATCH=false','EXIT_CODE=4') },
    @{ Name = 'preflight main data drift -> 4'; File = 'chd-window-preflight.ps1'; Sim = 'sim-active-drift.txt'; Args = @('-NoConnect','-SimulateInput'); ExpectExit = 4; Contains = @('RESULT=BLOCKED:MAIN_DATA_DRIFT','MAIN_DATA_DB_MATCH=false','EXIT_CODE=4') },
    @{ Name = 'preflight English Active -> 0'; File = 'chd-window-preflight.ps1'; Sim = 'sim-active-en.txt'; Args = @('-NoConnect','-SimulateInput'); ExpectExit = 0; Contains = @('RESULT=PASS','RDP_SESSION_ID=3','RDP_STATE=ACTIVE') },
    @{ Name = 'session no input -> 4'; File = 'chd-<会话>.ps1'; Sim = ''; Args = @('-NoConnect'); ExpectExit = 4; Contains = @('RDP_VERDICT=UNKNOWN','ERROR=NO_CONNECT_AND_NO_SIMULATE_INPUT') }
)
foreach ($c in $cases) {
    $simFile = $c.Sim
    $scriptPath = Join-Path $scriptDir $c.File
    $a = @($c.Args)
    if ($simFile) { $a += (Join-Path $fixtureDir $simFile) }
    $r = Invoke-Case -ScriptPath $scriptPath -Arguments $a
    $ok = ($r.ExitCode -eq $c.ExpectExit)
    $missing = @()
    foreach ($needle in $c.Contains) {
        if ($r.Text.IndexOf($needle) -lt 0) { $missing += $needle; $ok = $false }
    }
    $detail = "exit=" + $r.ExitCode + " expect=" + $c.ExpectExit
    if ($missing.Count -gt 0) { $detail += " missing=" + ($missing -join ',') }
    Add-Result $c.Name $ok $detail
    Write-Output ("[" + ($(if ($ok) { 'PASS' } else { 'FAIL' })) + "] " + $c.Name + " (" + $detail + ")")
}

Write-Output '=== 4) WinCred P/Invoke 本地自检（虚拟目标，写后即删，不连接 Windows 测试机）==='
try {
    . (Join-Path $scriptDir 'chd-common.ps1')
    $typeOk = Initialize-ChdCredType
    $tgt = 'TERMSRV/chd-selftest-' + [Guid]::NewGuid().ToString('N')
    $w = $false
    $d = $false
    if ($typeOk) {
        $w = [ChdCredNative]::WriteSessionCredential($tgt, 'selftest', 'not-a-real-secret')
        $d = [ChdCredNative]::DeleteCredential($tgt)
    }
    $ok = ($typeOk -and $w -and $d)
    Add-Result 'WinCred P/Invoke selftest' $ok ("type=" + $typeOk + " write=" + $w + " delete=" + $d)
    Write-Output ("[WinCred] type=" + $typeOk + " write=" + $w + " delete=" + $d)
} catch {
    Add-Result 'WinCred P/Invoke selftest' $false ("error=" + $_.Exception.Message)
    Write-Output ("[WinCred] ERROR " + $_.Exception.Message)
}

Write-Output '=== 5) 负向源码静态检查（密码不打印/不落盘）==='
$leakPatterns = @(
    'Write-(Host|Output|Verbose|Debug)[^\r\n]*(\$env:EASYRDP_TEST_WIN_PWD|\$Password)',
    '(Add-Content|Set-Content|Out-File|WriteAllText)[^\r\n]*\$env:EASYRDP_TEST_WIN_PWD',
    '(Write-Host|Write-Output)[^\r\n]*\$env:EASYRDP_TEST_WIN_PWD'
)
$leakHit = @()
foreach ($f in @($scriptFiles + @($helper))) {
    $content = Get-Content -LiteralPath $f -Raw -Encoding UTF8
    foreach ($pat in $leakPatterns) {
        if ($content -match $pat) { $leakHit += ((Split-Path -Leaf $f) + ':' + $pat) }
    }
}
$mstscArgLeak = $false
$commonText = Get-Content -LiteralPath (Join-Path $scriptDir 'chd-common.ps1') -Raw -Encoding UTF8
if ($commonText -match "Start-Process[^\r\n]*mstsc[^\r\n]*pass") { $mstscArgLeak = $true }
$okLeak = ($leakHit.Count -eq 0 -and -not $mstscArgLeak)
Add-Result 'no password print/file/mstsc-arg' $okLeak ("hits=" + ($leakHit -join ';'))
Write-Output ("[LEAK-STATIC] hits=" + $leakHit.Count + " mstsc_arg_pass=" + $mstscArgLeak)

Write-Output '=== SUMMARY ==='
$fail = @($results | Where-Object { -not $_.Pass })
Write-Output ("TOTAL=" + $results.Count + " PASS=" + ($results.Count - $fail.Count) + " FAIL=" + $fail.Count + " NO_CONNECT=true")
if ($fail.Count -gt 0) {
    foreach ($x in $fail) { Write-Output ("FAILED: " + $x.Name + " :: " + $x.Detail) }
    exit 1
}
exit 0
