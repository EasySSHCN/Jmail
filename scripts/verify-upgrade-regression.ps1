<#
.SYNOPSIS
  Jmail 跨版本应用内升级回归（Windows 测试机 发布闸门必过项，项目协调 2026-12-18 19:41 评审结论）。

.DESCRIPTION
  每版发布前，Windows 测试机 用 N-1 / N-2 已发布 exe 的安装态跑应用内升级：
  安装旧版 -> 注入真 latest.json 或生产私钥签名的 mock 清单 -> 应用内检查更新 -> 下载
  -> 校验 -> 替换 -> 自动拉起新版 -> 读版本串 -> 旧版清理；失败路径回滚另跑一轮。
  本脚本默认只做静态校验并输出计划，不启动/不修改设备；在 Windows 测试机 验证窗加 -Execute 才执行。
  证据目录输出 result.txt / result.json；输出逐项 PASS/FAIL/UNVERIFIED 与最终 RESULT。
  退出码：0=PASS，1=FAIL，2=UNVERIFIED（计划模式/证据不足）。

  参数 / 步骤：
    1) 安装旧版：-OldExePath 复制为 <InstallDir>\Jmail.exe（旧版已发布件，SHA256+FileVersion 双核）。
    2) 清单：-MockManifestPath（签名 mock）或 -UpdateUrl（真实 latest.json）；通过 JMAIL_UPDATE_URL 注入。
    3) 触发：-TriggerMode Manual（窗口操作员在 UI 点击，脚本轮询日志）或 Script（-TriggerScript 钩子）。
    4) 失败回滚：-FailureCase ShaMismatch 或 SwapVerifyMismatch；-ExpectLegacyRollback 表示
       已知旧 updater 基线的预期失败（记 KNOWN-DEBT：自动升级失败 + 回滚 PASS，不是自动升级成功）。
  触发钩子契约：powershell -File <TriggerScript> -Action CheckUpdate|InstallUpdate
    -InstallDir <dir> -DataDir <dir> -TargetVersion <v> -OldVersion <v> -LogPath <update.log>，返回 0。

  判据红线：SHA256 为主判据；PE 版本只由本脚本（独立进程）或独立路径副本读取。
  本脚本不以"旧进程对自身原路径的 PE 版本"作为通过条件。

.PARAMETER TargetVersion
  待发布版本（如 0.8.17）。

.PARAMETER OldVersion
  已发布基线版本（如 0.8.16）。

.PARAMETER OldExePath
  已发布旧版 exe 路径（releases/v<OldVersion>/Jmail-<OldVersion>.exe 或官网同 SHA 件）。

.PARAMETER OldSha256
  可选：旧版已发布 SHA256（与旧 exe 实际 SHA 比对）。

.PARAMETER NewExePath
  待发布新版 exe 路径（用于版本/哈希静态校验与升级后 SHA 比对）。

.PARAMETER NewSha256
  可选：新版已发布 SHA256（与 NewExePath 实际 SHA 比对）。

.PARAMETER PayloadExePath
  清单 URL 实际提供的载荷路径；默认=NewExePath。SwapVerifyMismatch 时可传旧 exe 以模拟 PE 版本不符。

.PARAMETER MockManifestPath
  生产私钥签名的 mock latest.json 本地路径；不传则使用 -UpdateUrl 的真实清单。

.PARAMETER UpdateUrl
  注入 JMAIL_UPDATE_URL 的清单 URL（默认 https://jmail.cn/update/latest.json）。

.PARAMETER InstallDir
  Windows 测试机 上的安装目录（Jmail.exe 所在目录；data 默认在其下 data\）。

.PARAMETER DataDir
  数据目录；默认 <InstallDir>\data。

.PARAMETER BackupDir
  升级前备份目录；默认 <InstallDir 上级>\jmail-upgrade-backup-<时间>。

.PARAMETER EvidenceDir
  证据输出目录；默认 Jmail\evidence\chd-<TargetVersion>-upgrade-regression-<yyyyMMdd>\<OldVersion>[-rollback-<case>][-legacy]。

.PARAMETER FailureCase
  None | ShaMismatch | SwapVerifyMismatch。前两者需签名 mock 清单。

.PARAMETER ExpectLegacyRollback
  基线内置 updater 早于修复（如 0.8.15/0.8.16 -> 0.8.17）：预期自动升级失败并回滚；
  完整回滚证据记 PASS（KNOWN-DEBT），不得写成自动升级成功。

.PARAMETER TriggerMode
  Manual | Script。

.PARAMETER TriggerScript
  UI 自动化钩子脚本路径（TriggerMode=Script 时必填）。

.PARAMETER UiVersionTextFile
  UI 版本串文本文件（操作员/自动化在设置或关于页读到的版本串写入此文件）；
  不传或未生成则退回 UIA 扫描 Jmail 窗口文本。

.PARAMETER UiWaitSec
  等待 UiVersionTextFile 出现的秒数（默认 120）。

.PARAMETER MinisignExe
  可选：minisign.exe 路径（对 mock 清单本地验签）。

.PARAMETER MinisignPubKeyPath
  可选：minisign 公钥路径；与 MinisignExe 同时给出时做本地验签。

.PARAMETER TimeoutSec
  等待日志/进程的超时秒数（默认 600）。

.PARAMETER PollSec
  轮询间隔秒数（默认 2）。

.PARAMETER Execute
  在 Windows 测试机 上真正执行（缺省仅静态校验 + 输出计划，不动设备）。

.PARAMETER SkipUpdateUrlCheck
  跳过执行前的清单 URL 可达性/一致性检查（调试用；结果会记 UNVERIFIED）。

.PARAMETER TeardownAfter
  结束（无论成败）后停止 Jmail 进程并尝试用备份还原安装目录/数据。

.NOTES
  仅 Windows 测试机 验证窗使用；不得在本机运行被测 exe（工作区 AGENTS 红线）。
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$TargetVersion,
    [Parameter(Mandatory = $true)][string]$OldVersion,
    [Parameter(Mandatory = $true)][string]$OldExePath,
    [string]$OldSha256 = '',
    [string]$NewExePath = '',
    [string]$NewSha256 = '',
    [string]$PayloadExePath = '',
    [string]$MockManifestPath = '',
    [string]$UpdateUrl = 'https://jmail.cn/update/latest.json',
    [string]$InstallDir = '',
    [string]$DataDir = '',
    [string]$BackupDir = '',
    [string]$EvidenceDir = '',
    [ValidateSet('None', 'ShaMismatch', 'SwapVerifyMismatch')][string]$FailureCase = 'None',
    [switch]$ExpectLegacyRollback,
    [ValidateSet('Manual', 'Script')][string]$TriggerMode = 'Manual',
    [string]$TriggerScript = '',
    [string]$UiVersionTextFile = '',
    [int]$UiWaitSec = 120,
    [string]$MinisignExe = '',
    [string]$MinisignPubKeyPath = '',
    [int]$TimeoutSec = 600,
    [int]$PollSec = 2,
    [switch]$Execute,
    [switch]$SkipUpdateUrlCheck,
    [switch]$TeardownAfter
)

$ErrorActionPreference = 'Stop'
$ScriptRoot = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
$RepoRoot = Split-Path -Parent $ScriptRoot
$script:Results = New-Object System.Collections.ArrayList
$script:LogPath = ''
$script:DeferLogPath = ''
$script:InstalledExe = ''
$script:OldSha = ''
$script:NewSha = ''
$script:PayloadSha = ''
$script:ManifestObj = $null
$script:ManifestUrl = ''
$script:ManifestSha = ''
$script:HadDb = $false
$script:OldPid = 0
$script:StaticOk = $false
$script:RollbackOk = $false
$script:RunStartUtc = [DateTime]::UtcNow
$script:PrevUpdateUrl = $env:JMAIL_UPDATE_URL
$script:PrevJmailData = $env:JmailData

# ── 参数默认值（脚本体内解析，兼容 PS 5.1）────────────────────────────────
if (-not $InstallDir) { $InstallDir = Join-Path $env:USERPROFILE 'Jmail-upgrade-test' }
if (-not $DataDir) { $DataDir = Join-Path $InstallDir 'data' }
$dateTag = (Get-Date).ToString('yyyyMMdd')
if (-not $EvidenceDir) {
    $baseEv = Join-Path (Join-Path $RepoRoot 'evidence') ('chd-' + $TargetVersion + '-upgrade-regression-' + $dateTag)
    $sub = $OldVersion
    if ($FailureCase -ne 'None') { $sub = $sub + '-rollback-' + $FailureCase }
    if ($ExpectLegacyRollback) { $sub = $sub + '-legacy' }
    $EvidenceDir = Join-Path $baseEv $sub
}
if (-not $BackupDir) {
    $parent = Split-Path -Parent $InstallDir
    if (-not $parent) { $parent = $env:USERPROFILE }
    $BackupDir = Join-Path $parent ('jmail-upgrade-backup-' + (Get-Date).ToString('yyyyMMdd-HHmmss'))
}
$script:LogPath = Join-Path $DataDir 'updater\update.log'
$script:DeferLogPath = Join-Path $InstallDir 'defer-upgrade.log'
$script:InstalledExe = Join-Path $InstallDir 'Jmail.exe'

# ── 通用工具 ─────────────────────────────────────────────────────────────
function Add-Check {
    param([string]$Name, [string]$Status, [string]$Detail = '')
    $clean = ($Detail -replace '[\r\n]+', ' ').Trim()
    if ($clean.Length -gt 900) { $clean = $clean.Substring(0, 900) + '...' }
    [void]$script:Results.Add([pscustomobject]@{ name = $Name; status = $Status; detail = $clean })
    Write-Output ('CHECK name={0} status={1} detail={2}' -f $Name, $Status, $clean)
}

function Add-Note {
    param([string]$Text)
    Write-Output ('NOTE ' + $Text)
}

function Read-SharedLines {
    param([string]$Path)
    if ([string]::IsNullOrWhiteSpace($Path) -or -not (Test-Path -LiteralPath $Path)) { return @() }
    $fs = $null
    $sr = $null
    try {
        $fs = [System.IO.File]::Open($Path, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, [System.IO.FileShare]::ReadWrite)
        $sr = New-Object System.IO.StreamReader($fs, [System.Text.Encoding]::UTF8, $true)
        $text = $sr.ReadToEnd()
        return @($text -split "`r?`n")
    } catch {
        return @()
    } finally {
        if ($sr) { $sr.Close() }
        if ($fs) { $fs.Dispose() }
    }
}

function Get-NewLogLines {
    param([string]$Path, [int]$FromCount)
    $lines = Read-SharedLines $Path
    if ($lines.Count -le $FromCount) { return @() }
    return @($lines[$FromCount..($lines.Count - 1)])
}

function Wait-NewLogMatch {
    param([string]$Path, [int]$FromCount, [string]$Pattern, [int]$Timeout, [int]$Poll)
    $deadline = (Get-Date).AddSeconds($Timeout)
    while ($true) {
        $lines = Read-SharedLines $Path
        if ($lines.Count -gt $FromCount) {
            for ($i = $FromCount; $i -lt $lines.Count; $i++) {
                if ($lines[$i] -match $Pattern) { return $lines[$i] }
            }
        }
        if ((Get-Date) -ge $deadline) { return $null }
        Start-Sleep -Seconds $Poll
    }
}

function Get-Sha256 {
    param([string]$Path)
    if ([string]::IsNullOrWhiteSpace($Path) -or -not (Test-Path -LiteralPath $Path)) { return '' }
    try { return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant() } catch { return '' }
}

function Get-PeVersion {
    param([string]$Path)
    if ([string]::IsNullOrWhiteSpace($Path) -or -not (Test-Path -LiteralPath $Path)) { return '' }
    try {
        $vi = (Get-Item -LiteralPath $Path).VersionInfo
        $v = [string]$vi.FileVersion
        if ([string]::IsNullOrWhiteSpace($v)) { $v = [string]$vi.FileVersionRaw }
        if ($v -match '^(\d+\.\d+\.\d+)') { return $Matches[1] }
        return $v.Trim()
    } catch { return '' }
}

function ConvertTo-Ver {
    param([string]$V)
    if ($V -match '^v?(\d+)\.(\d+)\.(\d+)') {
        return [version]('{0}.{1}.{2}' -f $Matches[1], $Matches[2], $Matches[3])
    }
    return $null
}

function Get-JmailProcesses {
    $list = @()
    try {
        $list = @(Get-CimInstance -ClassName Win32_Process -Filter "Name = 'Jmail.exe'" -ErrorAction Stop | ForEach-Object {
            [pscustomobject]@{
                ProcessId = [int]$_.ProcessId
                ExecutablePath = [string]$_.ExecutablePath
                CommandLine = [string]$_.CommandLine
                CreationDate = $_.CreationDate
            }
        })
    } catch {
        try {
            $list = @(Get-Process -Name Jmail -ErrorAction Stop | ForEach-Object {
                [pscustomobject]@{ ProcessId = [int]$_.Id; ExecutablePath = ''; CommandLine = ''; CreationDate = $null }
            })
        } catch { $list = @() }
    }
    return $list
}

function Wait-MainWindow {
    param([int]$ProcessId, [int]$Timeout)
    $deadline = (Get-Date).AddSeconds($Timeout)
    while ((Get-Date) -lt $deadline) {
        try {
            $p = Get-Process -Id $ProcessId -ErrorAction Stop
            if ($p.MainWindowHandle -ne [IntPtr]::Zero) { return $true }
        } catch { return $false }
        Start-Sleep -Milliseconds 500
    }
    return $false
}

function Wait-NewProcess {
    param([string]$ExePath, [int]$OldPid, [int]$Timeout, [int]$Poll)
    $norm = ''
    try { $norm = [System.IO.Path]::GetFullPath($ExePath) } catch { $norm = $ExePath }
    $deadline = (Get-Date).AddSeconds($Timeout)
    while ($true) {
        foreach ($p in @(Get-JmailProcesses)) {
            if ($p.ProcessId -eq $OldPid) { continue }
            $ep = $p.ExecutablePath
            if ($ep) {
                $epNorm = ''
                try { $epNorm = [System.IO.Path]::GetFullPath($ep) } catch { $epNorm = $ep }
                if ($epNorm -ieq $norm) { return $p }
            }
        }
        if ((Get-Date) -ge $deadline) { return $null }
        Start-Sleep -Seconds $Poll
    }
}

function Wait-ProcessExit {
    param([int]$ProcessId, [int]$Timeout)
    $deadline = (Get-Date).AddSeconds($Timeout)
    while ((Get-Date) -lt $deadline) {
        if (-not (Get-Process -Id $ProcessId -ErrorAction SilentlyContinue)) { return $true }
        Start-Sleep -Milliseconds 500
    }
    return (-not (Get-Process -Id $ProcessId -ErrorAction SilentlyContinue))
}

function Get-JmailUiTexts {
    param([int[]]$Pids)
    $texts = New-Object System.Collections.ArrayList
    try {
        Add-Type -AssemblyName UIAutomationClient -ErrorAction Stop
        Add-Type -AssemblyName UIAutomationTypes -ErrorAction Stop
        $root = [System.Windows.Automation.AutomationElement]::RootElement
        $wins = $root.FindAll([System.Windows.Automation.TreeScope]::Children, [System.Windows.Automation.Condition]::TrueCondition)
        foreach ($w in $wins) {
            try {
                if ($Pids -notcontains [int]$w.Current.ProcessId) { continue }
                if ($w.Current.Name) { [void]$texts.Add([string]$w.Current.Name) }
                $desc = $w.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
                foreach ($e in $desc) {
                    try {
                        if ($e.Current.Name) { [void]$texts.Add([string]$e.Current.Name) }
                        try {
                            $vp = $e.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern)
                            if ($vp.Current.Value) { [void]$texts.Add([string]$vp.Current.Value) }
                        } catch { }
                    } catch { }
                }
            } catch { }
        }
    } catch { }
    return @($texts)
}

function Get-RemoteManifestText {
    param([string]$Url)
    [System.Net.ServicePointManager]::SecurityProtocol = [System.Net.SecurityProtocolType]::Tls12
    $resp = Invoke-WebRequest -Uri $Url -UseBasicParsing -TimeoutSec 30
    if ($resp.Content -is [byte[]]) { return [System.Text.Encoding]::UTF8.GetString($resp.Content) }
    return [string]$resp.Content
}

function Invoke-Trigger {
    param([string]$Action)
    if ($TriggerMode -eq 'Script') {
        if ([string]::IsNullOrWhiteSpace($TriggerScript) -or -not (Test-Path -LiteralPath $TriggerScript)) {
            Add-Check ('trigger.' + $Action) 'FAIL' ('TriggerScript missing: ' + $TriggerScript)
            return $false
        }
        $targs = @(
            '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $TriggerScript,
            '-Action', $Action,
            '-InstallDir', $InstallDir,
            '-DataDir', $DataDir,
            '-TargetVersion', $TargetVersion,
            '-OldVersion', $OldVersion,
            '-LogPath', $script:LogPath
        )
        $tOut = & powershell.exe @targs 2>&1
        $rc = $LASTEXITCODE
        foreach ($l in @($tOut)) { Write-Output ('TRIGGER-OUT ' + [string]$l) }
        if ($rc -ne 0) {
            Add-Check ('trigger.' + $Action) 'FAIL' ('TriggerScript exit=' + $rc)
            return $false
        }
        Add-Check ('trigger.' + $Action) 'PASS' ('TriggerScript exit=0')
        return $true
    }
    if ($Action -eq 'CheckUpdate') {
        Write-Output ('MANUAL: 请在 Windows 测试机 交互会话的 Jmail 中打开 设置 -> 检查更新；看到 v' + $TargetVersion + ' 提示/横幅后先不要点升级。脚本等待 CHECK_OK。')
    } else {
        Write-Output ('MANUAL: 请在 Jmail 更新横幅/弹窗点击 升级/立即更新（目标 v' + $TargetVersion + '）。脚本等待 DOWNLOAD_OK / SHA_OK / SWAP 日志。')
    }
    return $true
}

# ── 静态校验 ─────────────────────────────────────────────────────────────
function Invoke-StaticChecks {
    $ok = $true
    $tv = ConvertTo-Ver $TargetVersion
    $ov = ConvertTo-Ver $OldVersion
    if (-not $tv -or -not $ov) {
        Add-Check 'param.version-format' 'FAIL' ('TargetVersion=' + $TargetVersion + ' OldVersion=' + $OldVersion)
        $ok = $false
    } else {
        if ($tv -le $ov) {
            Add-Check 'param.version-order' 'FAIL' ('TargetVersion=' + $TargetVersion + ' must be > OldVersion=' + $OldVersion)
            $ok = $false
        } else {
            Add-Check 'param.version-order' 'PASS' ('TargetVersion=' + $TargetVersion + ' > OldVersion=' + $OldVersion)
        }
    }

    if (-not (Test-Path -LiteralPath $OldExePath)) {
        Add-Check 'old-exe.exists' 'FAIL' ('path=' + $OldExePath)
        $ok = $false
    } else {
        $oldSha = Get-Sha256 $OldExePath
        $oldVer = Get-PeVersion $OldExePath
        $script:OldSha = $oldSha
        if ($oldVer -eq $OldVersion) {
            Add-Check 'old-exe.version' 'PASS' ('FileVersion=' + $oldVer + ' expected=' + $OldVersion)
        } else {
            Add-Check 'old-exe.version' 'FAIL' ('FileVersion=' + $oldVer + ' expected=' + $OldVersion + ' path=' + $OldExePath)
            $ok = $false
        }
        if ($OldSha256) {
            if ($oldSha -eq $OldSha256.ToLowerInvariant()) {
                Add-Check 'old-exe.sha256' 'PASS' ('sha256=' + $oldSha)
            } else {
                Add-Check 'old-exe.sha256' 'FAIL' ('actual=' + $oldSha + ' expected=' + $OldSha256)
                $ok = $false
            }
        } else {
            Add-Check 'old-exe.sha256' 'PASS' ('sha256=' + $oldSha + ' (未提供 -OldSha256，记录实际值)')
        }
    }

    $payloadPath = if ($PayloadExePath) { $PayloadExePath } else { $NewExePath }
    $newPath = $NewExePath
    if (-not $payloadPath) {
        Add-Check 'payload-exe.exists' 'FAIL' '需提供 -NewExePath 或 -PayloadExePath'
        $ok = $false
    } elseif (-not (Test-Path -LiteralPath $payloadPath)) {
        Add-Check 'payload-exe.exists' 'FAIL' ('path=' + $payloadPath)
        $ok = $false
    } else {
        $payloadSha = Get-Sha256 $payloadPath
        $payloadVer = Get-PeVersion $payloadPath
        $script:PayloadSha = $payloadSha
        Add-Check 'payload-exe.identity' 'PASS' ('path=' + $payloadPath + ' sha256=' + $payloadSha + ' FileVersion=' + $payloadVer)
    }

    if ($newPath -and (Test-Path -LiteralPath $newPath)) {
        $newSha = Get-Sha256 $newPath
        $newVer = Get-PeVersion $newPath
        $script:NewSha = $newSha
        if ($FailureCase -eq 'SwapVerifyMismatch') {
            Add-Check 'new-exe.identity' 'PASS' ('path=' + $newPath + ' sha256=' + $newSha + ' FileVersion=' + $newVer + ' (SwapVerifyMismatch 场景不要求=TargetVersion)')
        } else {
            if ($newVer -eq $TargetVersion) {
                Add-Check 'new-exe.version' 'PASS' ('FileVersion=' + $newVer + ' expected=' + $TargetVersion)
            } else {
                Add-Check 'new-exe.version' 'FAIL' ('FileVersion=' + $newVer + ' expected=' + $TargetVersion + ' path=' + $newPath)
                $ok = $false
            }
            if ($NewSha256) {
                if ($newSha -eq $NewSha256.ToLowerInvariant()) {
                    Add-Check 'new-exe.sha256' 'PASS' ('sha256=' + $newSha)
                } else {
                    Add-Check 'new-exe.sha256' 'FAIL' ('actual=' + $newSha + ' expected=' + $NewSha256)
                    $ok = $false
                }
            }
        }
    } elseif ($FailureCase -ne 'SwapVerifyMismatch') {
        Add-Check 'new-exe.exists' 'FAIL' ('需提供 -NewExePath（待发布新版 exe）：' + $NewExePath)
        $ok = $false
    }

    if ($FailureCase -ne 'None' -and -not $MockManifestPath) {
        Add-Check 'manifest.injection' 'FAIL' ('FailureCase=' + $FailureCase + ' 需要 -MockManifestPath 签名 mock 清单')
        $ok = $false
    }

    if ($MockManifestPath) {
        if (-not (Test-Path -LiteralPath $MockManifestPath)) {
            Add-Check 'manifest.exists' 'FAIL' ('path=' + $MockManifestPath)
            $ok = $false
        } else {
            $m = $null
            try { $m = [System.IO.File]::ReadAllText($MockManifestPath, [System.Text.Encoding]::UTF8) | ConvertFrom-Json } catch { $m = $null }
            if (-not $m) {
                Add-Check 'manifest.parse' 'FAIL' ('无法解析 JSON: ' + $MockManifestPath)
                $ok = $false
            } else {
                $script:ManifestObj = $m
                $script:ManifestUrl = [string]$m.url
                $script:ManifestSha = ([string]$m.sha256).ToLowerInvariant()
                $mVer = [string]$m.version
                $mSha = ([string]$m.sha256).ToLowerInvariant()
                $mUrl = [string]$m.url
                $mSig = [string]$m.signature
                $mMin = [string]$m.min_version
                $mDate = [string]$m.pub_date
                if ($mVer -eq $TargetVersion) { Add-Check 'manifest.version' 'PASS' ('version=' + $mVer) } else { Add-Check 'manifest.version' 'FAIL' ('version=' + $mVer + ' expected=' + $TargetVersion); $ok = $false }
                if ($mUrl -match '^https://(jmail\.cn|jmail\.vip)/') { Add-Check 'manifest.url-whitelist' 'PASS' ($mUrl) } else { Add-Check 'manifest.url-whitelist' 'FAIL' ('url 不在 https://jmail.cn 或 https://jmail.vip: ' + $mUrl); $ok = $false }
                if (-not [string]::IsNullOrWhiteSpace($mSig)) { Add-Check 'manifest.signature-present' 'PASS' ('signature length=' + $mSig.Length) } else { Add-Check 'manifest.signature-present' 'FAIL' 'signature 为空'; $ok = $false }
                if (-not [string]::IsNullOrWhiteSpace($mMin)) { Add-Check 'manifest.min-version' 'PASS' ('min_version=' + $mMin) } else { Add-Check 'manifest.min-version' 'FAIL' 'min_version 为空'; $ok = $false }
                if (-not [string]::IsNullOrWhiteSpace($mDate)) { Add-Check 'manifest.pub-date' 'PASS' ('pub_date=' + $mDate) } else { Add-Check 'manifest.pub-date' 'FAIL' 'pub_date 为空'; $ok = $false }

                if ($FailureCase -eq 'ShaMismatch') {
                    if ($mSha -ne $script:PayloadSha) {
                        Add-Check 'manifest.sha-vs-payload' 'PASS' ('shamismatch 预期：manifest=' + $mSha + ' payload=' + $script:PayloadSha)
                    } else {
                        Add-Check 'manifest.sha-vs-payload' 'FAIL' 'ShaMismatch 场景要求 manifest.sha256 != payload sha256'
                        $ok = $false
                    }
                } else {
                    if ($mSha -eq $script:PayloadSha) {
                        Add-Check 'manifest.sha-vs-payload' 'PASS' ('sha256=' + $mSha)
                    } else {
                        Add-Check 'manifest.sha-vs-payload' 'FAIL' ('manifest=' + $mSha + ' payload=' + $script:PayloadSha)
                        $ok = $false
                    }
                }

                if ($FailureCase -eq 'SwapVerifyMismatch') {
                    $payloadVer = Get-PeVersion $payloadPath
                    if ($payloadVer -ne $TargetVersion) {
                        Add-Check 'payload.version-mismatch' 'PASS' ('SwapVerifyMismatch 预期：payload FileVersion=' + $payloadVer + ' != ' + $TargetVersion)
                    } else {
                        Add-Check 'payload.version-mismatch' 'FAIL' ('SwapVerifyMismatch 要求载荷 PE 版本 != TargetVersion，实际=' + $payloadVer)
                        $ok = $false
                    }
                } elseif ($FailureCase -eq 'None' -and $newPath) {
                    if ($script:NewSha -and $script:NewSha -ne $mSha) {
                        Add-Check 'manifest.sha-vs-new-exe' 'FAIL' ('manifest=' + $mSha + ' new=' + $script:NewSha)
                        $ok = $false
                    } elseif ($script:NewSha) {
                        Add-Check 'manifest.sha-vs-new-exe' 'PASS' ('sha256=' + $mSha)
                    }
                }

                if ($MinisignExe -and $MinisignPubKeyPath) {
                    if ((Test-Path -LiteralPath $MinisignExe) -and (Test-Path -LiteralPath $MinisignPubKeyPath)) {
                        $sigRes = Test-MinisignSignature -M $m
                        if ($sigRes -eq 'PASS') { Add-Check 'manifest.minisign' 'PASS' 'minisign -V exit=0' } else { Add-Check 'manifest.minisign' 'FAIL' $sigRes; $ok = $false }
                    } else {
                        Add-Check 'manifest.minisign' 'FAIL' ('minisign 或公钥不存在: ' + $MinisignExe + ' / ' + $MinisignPubKeyPath)
                        $ok = $false
                    }
                } else {
                    Add-Note 'manifest.minisign skipped locally (no -MinisignExe/-MinisignPubKeyPath); 应用侧 VERIFY_MANIFEST_OK 日志是闸门证据'
                }
            }
        }
    } else {
        Add-Check 'manifest.source' 'PASS' ('real latest.json: ' + $UpdateUrl + '（执行时拉取核对）')
    }

    $script:StaticOk = $ok
}

function Test-MinisignSignature {
    param($M)
    $tmpDir = Join-Path $env:TEMP ('jmail-upgrade-sig-' + [guid]::NewGuid().ToString('N'))
    try {
        [void](New-Item -ItemType Directory -Path $tmpDir -Force)
        $canon = ([string]$M.url + "`n" + [string]$M.sha256 + "`n" + [string]$M.version + "`n" + [string]$M.pub_date)
        $canonPath = Join-Path $tmpDir 'canon.txt'
        $sigPath = Join-Path $tmpDir 'sig.txt'
        $utf8 = New-Object System.Text.UTF8Encoding $false
        [System.IO.File]::WriteAllText($canonPath, $canon, $utf8)
        [System.IO.File]::WriteAllText($sigPath, ([string]$M.signature + "`n"), $utf8)
        $o = & $MinisignExe -V -p $MinisignPubKeyPath -m $canonPath -x $sigPath 2>&1
        $rc = $LASTEXITCODE
        if ($rc -eq 0) { return 'PASS' }
        return ('minisign exit=' + $rc + ' output=' + (@($o) -join ' '))
    } catch {
        return ('minisign exception: ' + $_.Exception.Message)
    } finally {
        if (Test-Path -LiteralPath $tmpDir) { Remove-Item -LiteralPath $tmpDir -Recurse -Force -ErrorAction SilentlyContinue }
    }
}

# ── 回滚态核验 ───────────────────────────────────────────────────────────
function Test-RollbackState {
    param([string]$InstalledExe, [string]$OldSha, [string]$OldVer, [int]$OldPid, [string]$LogPath, [int]$LogBase, [string]$DataDir)
    $ok = $true
    Start-Sleep -Seconds 2
    $sha = Get-Sha256 $InstalledExe
    $ver = Get-PeVersion $InstalledExe
    if ($sha -eq $OldSha -and $ver -eq $OldVer) {
        Add-Check 'rollback.target-restored' 'PASS' ('sha256=' + $sha + ' FileVersion=' + $ver)
    } else {
        Add-Check 'rollback.target-restored' 'FAIL' ('sha256=' + $sha + ' FileVersion=' + $ver + ' expected sha256=' + $OldSha + ' version=' + $OldVer)
        $ok = $false
    }
    $procs = @(Get-JmailProcesses)
    $newProcs = @($procs | Where-Object { $_.ProcessId -ne $OldPid })
    if ($newProcs.Count -eq 0) {
        Add-Check 'rollback.no-new-process' 'PASS' ('jmail pids=' + ((@($procs | ForEach-Object { $_.ProcessId })) -join ','))
    } else {
        Add-Check 'rollback.no-new-process' 'FAIL' ('unexpected new pids=' + ((@($newProcs | ForEach-Object { $_.ProcessId })) -join ','))
        $ok = $false
    }
    $oldAlive = $false
    foreach ($p in $procs) { if ($p.ProcessId -eq $OldPid) { $oldAlive = $true } }
    if ($oldAlive) {
        Add-Check 'rollback.old-process-alive' 'PASS' ('pid=' + $OldPid)
    } else {
        Add-Check 'rollback.old-process-alive' 'FAIL' ('old pid=' + $OldPid + ' exited')
        $ok = $false
    }
    $newLines = Get-NewLogLines $LogPath $LogBase
    $bad = @($newLines | Where-Object { $_ -match '\[(UPGRADED_BOOT|COMPLETE_OK)\]' })
    if ($bad.Count -eq 0) {
        Add-Check 'rollback.no-success-markers' 'PASS' 'no UPGRADED_BOOT/COMPLETE_OK'
    } else {
        Add-Check 'rollback.no-success-markers' 'FAIL' (@($bad) -join ' | ')
        $ok = $false
    }
    $oldFile = Join-Path (Split-Path -Parent $InstalledExe) 'jmail.old.exe'
    if (Test-Path -LiteralPath $oldFile) {
        Add-Check 'rollback.no-old-left' 'FAIL' ('jmail.old.exe present: ' + $oldFile)
        $ok = $false
    } else {
        Add-Check 'rollback.no-old-left' 'PASS' 'jmail.old.exe absent'
    }
    $payload = Join-Path $DataDir 'update\jmail.new.exe'
    $part = Join-Path $DataDir 'update\jmail.new.exe.part'
    if ((Test-Path -LiteralPath $payload) -or (Test-Path -LiteralPath $part)) {
        Add-Check 'rollback.payload-cleaned' 'FAIL' ('payload still present: ' + $payload)
        $ok = $false
    } else {
        Add-Check 'rollback.payload-cleaned' 'PASS' 'jmail.new.exe / .part absent'
    }
    $script:RollbackOk = $ok
}

# ── 证据写入 ─────────────────────────────────────────────────────────────
function Write-EvidenceFiles {
    param([string]$AdditionalDetail = '')
    if (-not $Execute) { return }
    try {
        if (-not (Test-Path -LiteralPath $EvidenceDir)) { [void](New-Item -ItemType Directory -Path $EvidenceDir -Force) }
        if (Test-Path -LiteralPath $script:LogPath) { Copy-Item -LiteralPath $script:LogPath -Destination (Join-Path $EvidenceDir 'update.log') -Force -ErrorAction SilentlyContinue }
        if (Test-Path -LiteralPath $script:DeferLogPath) { Copy-Item -LiteralPath $script:DeferLogPath -Destination (Join-Path $EvidenceDir 'defer-upgrade.log') -Force -ErrorAction SilentlyContinue }
        $deferPs1 = Join-Path $InstallDir 'defer-upgrade.ps1'
        if (Test-Path -LiteralPath $deferPs1) { Copy-Item -LiteralPath $deferPs1 -Destination (Join-Path $EvidenceDir 'defer-upgrade.ps1') -Force -ErrorAction SilentlyContinue }
        $lines = New-Object System.Collections.ArrayList
        foreach ($r in $script:Results) { [void]$lines.Add(('CHECK name={0} status={1} detail={2}' -f $r.name, $r.status, $r.detail)) }
        if ($AdditionalDetail) { [void]$lines.Add('NOTE ' + $AdditionalDetail) }
        $utf8 = New-Object System.Text.UTF8Encoding $true
        [System.IO.File]::WriteAllText((Join-Path $EvidenceDir 'result.txt'), (($lines -join "`r`n") + "`r`n"), $utf8)
        $obj = [pscustomobject]@{
            targetVersion = $TargetVersion
            oldVersion = $OldVersion
            failureCase = $FailureCase
            expectLegacyRollback = [bool]$ExpectLegacyRollback
            execute = [bool]$Execute
            overall = (Get-OverallStatus)
            timestampUtc = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
            installDir = $InstallDir
            dataDir = $DataDir
            oldExeSha256 = $script:OldSha
            newExeSha256 = $script:NewSha
            payloadSha256 = $script:PayloadSha
            manifestUrl = $script:ManifestUrl
            checks = @($script:Results)
        }
        [System.IO.File]::WriteAllText((Join-Path $EvidenceDir 'result.json'), ($obj | ConvertTo-Json -Depth 10), $utf8)
    } catch {
        Add-Note ('evidence write failed: ' + $_.Exception.Message)
    }
}

function Get-OverallStatus {
    $overall = 'PASS'
    foreach ($r in $script:Results) { if ($r.status -eq 'FAIL') { $overall = 'FAIL'; break } }
    if ($overall -ne 'FAIL') {
        foreach ($r in $script:Results) { if ($r.status -eq 'UNVERIFIED') { $overall = 'UNVERIFIED'; break } }
    }
    return $overall
}

# ── 计划模式 ─────────────────────────────────────────────────────────────
function Add-PlanChecks {
    $stages = @('install-old', 'check-update', 'download', 'verify-sha', 'swap-verify', 'relaunch', 'post-version', 'cleanup-old', 'evidence')
    if ($FailureCase -ne 'None' -or $ExpectLegacyRollback) {
        $stages = @('install-old', 'check-update', 'download', 'verify-sha', 'swap-failure', 'rollback-target', 'rollback-no-new-process', 'rollback-old-process', 'evidence')
    }
    foreach ($s in $stages) {
        Add-Check $s 'UNVERIFIED' 'plan mode (-Execute not set; nothing was run on this machine)'
    }
}

# ── 执行模式 ─────────────────────────────────────────────────────────────
function Invoke-ExecuteMain {
    $InstallDir = [System.IO.Path]::GetFullPath($InstallDir)
    $DataDir = [System.IO.Path]::GetFullPath($DataDir)
    $EvidenceDir = [System.IO.Path]::GetFullPath($EvidenceDir)
    $BackupDir = [System.IO.Path]::GetFullPath($BackupDir)
    $installedExe = Join-Path $InstallDir 'Jmail.exe'
    $script:InstalledExe = $installedExe

    if (-not [Environment]::UserInteractive) {
        Add-Check 'preflight.interactive' 'FAIL' 'non-interactive session; run inside Windows 测试机 S2 interactive session (scheduled task/agent)'
        return
    }
    Add-Check 'preflight.interactive' 'PASS' 'UserInteractive=True'

    $existing = @(Get-JmailProcesses)
    if ($existing.Count -gt 0) {
        Add-Check 'preflight.process-clear' 'FAIL' ('Jmail.exe still running pids=' + ((@($existing | ForEach-Object { $_.ProcessId })) -join ','))
        return
    }
    Add-Check 'preflight.process-clear' 'PASS' 'no Jmail.exe'

    $stale = @(
        (Join-Path $InstallDir 'jmail.old.exe'),
        (Join-Path $DataDir 'update\jmail.new.exe'),
        (Join-Path $DataDir 'update\jmail.new.exe.part')
    )
    $staleFound = @($stale | Where-Object { Test-Path -LiteralPath $_ })
    if ($staleFound.Count -gt 0) {
        Add-Check 'preflight.stale-clean' 'FAIL' ('stale files present: ' + ($staleFound -join '; '))
        return
    }
    Add-Check 'preflight.stale-clean' 'PASS' 'no jmail.old.exe / jmail.new.exe / .part'

    # 清单 URL 可达性/一致性（执行前）
    if (-not $SkipUpdateUrlCheck) {
        $remoteM = $null
        try {
            $rtxt = Get-RemoteManifestText -Url $UpdateUrl
            $remoteM = $rtxt | ConvertFrom-Json
        } catch {
            Add-Check 'update-url.reachable' 'FAIL' ('fetch failed: ' + $_.Exception.Message)
            return
        }
        if ($script:ManifestObj) {
            $localM = $script:ManifestObj
            if (([string]$remoteM.version -eq [string]$localM.version) -and (([string]$remoteM.sha256).ToLowerInvariant() -eq ([string]$localM.sha256).ToLowerInvariant()) -and ([string]$remoteM.url -eq [string]$localM.url)) {
                Add-Check 'update-url.serves-manifest' 'PASS' ('url=' + $UpdateUrl + ' version=' + $remoteM.version + ' sha256=' + $remoteM.sha256)
            } else {
                Add-Check 'update-url.serves-manifest' 'FAIL' ('remote version=' + $remoteM.version + ' sha=' + $remoteM.sha256 + ' url=' + $remoteM.url + '; local mock=' + $MockManifestPath)
                return
            }
        } else {
            $script:ManifestObj = $remoteM
            $script:ManifestUrl = [string]$remoteM.url
            $script:ManifestSha = ([string]$remoteM.sha256).ToLowerInvariant()
            if ([string]$remoteM.url -notmatch '^https://(jmail\.cn|jmail\.vip)/') {
                Add-Check 'update-url.url-whitelist' 'FAIL' ('url 不在 https://jmail.cn 或 https://jmail.vip: ' + [string]$remoteM.url)
                return
            }
            if ([string]::IsNullOrWhiteSpace([string]$remoteM.signature)) {
                Add-Check 'update-url.signature-present' 'FAIL' 'manifest signature 为空'
                return
            }
            if ([string]$remoteM.version -ne $TargetVersion) {
                Add-Check 'update-url.version' 'FAIL' ('remote version=' + $remoteM.version + ' expected=' + $TargetVersion)
                return
            }
            if ($FailureCase -ne 'None') {
                Add-Check 'update-url.failure-injection' 'FAIL' 'FailureCase 需要签名 mock 清单（真实 latest.json 不做注入）'
                return
            }
            if ($script:ManifestSha -ne $script:PayloadSha) {
                Add-Check 'update-url.sha' 'FAIL' ('remote sha=' + $script:ManifestSha + ' payload=' + $script:PayloadSha)
                return
            }
            Add-Check 'update-url.sha' 'PASS' ('version=' + $remoteM.version + ' sha256=' + $script:ManifestSha)
        }
    } else {
        Add-Check 'update-url.reachable' 'UNVERIFIED' 'skipped by -SkipUpdateUrlCheck'
    }

    # 备份 + 安装旧版
    [void](New-Item -ItemType Directory -Path $BackupDir -Force)
    if (Test-Path -LiteralPath (Join-Path $InstallDir 'Jmail.exe')) {
        Copy-Item -LiteralPath (Join-Path $InstallDir 'Jmail.exe') -Destination (Join-Path $BackupDir 'Jmail.exe') -Force
    }
    if (Test-Path -LiteralPath $DataDir) {
        $bakData = Join-Path $BackupDir 'data'
        [void](New-Item -ItemType Directory -Path $bakData -Force)
        $rout = & robocopy.exe $DataDir $bakData /E /XD webview2 /NFL /NDL /NJH /NJS /NP 2>&1
        $rc = $LASTEXITCODE
        if ($rc -ge 8) {
            Add-Check 'backup.data' 'FAIL' ('robocopy exit=' + $rc)
            return
        }
    }
    $script:HadDb = Test-Path -LiteralPath (Join-Path $DataDir 'jmail.db')
    Add-Check 'backup' 'PASS' ('backupDir=' + $BackupDir + ' hadDb=' + $script:HadDb)

    [void](New-Item -ItemType Directory -Path $InstallDir -Force)
    [void](New-Item -ItemType Directory -Path $DataDir -Force)
    Copy-Item -LiteralPath $OldExePath -Destination $installedExe -Force
    $installedSha = Get-Sha256 $installedExe
    $installedVer = Get-PeVersion $installedExe
    if ($installedSha -ne $script:OldSha -or $installedVer -ne $OldVersion) {
        Add-Check 'install-old' 'FAIL' ('installed sha256=' + $installedSha + ' version=' + $installedVer + ' expected sha=' + $script:OldSha + ' version=' + $OldVersion)
        return
    }
    Add-Check 'install-old' 'PASS' ('path=' + $installedExe + ' sha256=' + $installedSha + ' FileVersion=' + $installedVer)

    if (-not (Test-Path -LiteralPath $EvidenceDir)) { [void](New-Item -ItemType Directory -Path $EvidenceDir -Force) }
    $utf8Bom = New-Object System.Text.UTF8Encoding $true
    $beforeText = "before`noldVersion=$OldVersion`noldExeSha=$script:OldSha`ninstalledSha=$installedSha`ninstalledVersion=$installedVer`ntargetVersion=$TargetVersion`nmanifestSha=$script:ManifestSha`nmanifestUrl=$script:ManifestUrl`nupdateUrl=$UpdateUrl`nfailureCase=$FailureCase`nexpectLegacyRollback=$ExpectLegacyRollback`ntimeUtc=$((Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ'))`n"
    [System.IO.File]::WriteAllText((Join-Path $EvidenceDir 'before.txt'), $beforeText, $utf8Bom)

    # 启动旧版（环境注入清单 URL 与数据目录）
    $env:JMAIL_UPDATE_URL = $UpdateUrl
    $env:JmailData = $DataDir
    $oldProc = Start-Process -FilePath $installedExe -WorkingDirectory $InstallDir -PassThru
    $oldPid = [int]$oldProc.Id
    $script:OldPid = $oldPid
    if (-not (Wait-MainWindow -ProcessId $oldPid -Timeout 90)) {
        Add-Check 'launch-old' 'FAIL' ('no main window within 90s pid=' + $oldPid)
        return
    }
    Add-Check 'launch-old' 'PASS' ('pid=' + $oldPid + ' FileVersion=' + $installedVer)
    Start-Sleep -Seconds 2
    $logBase = (Read-SharedLines $script:LogPath).Count

    # ① 检查更新
    if (-not (Invoke-Trigger -Action 'CheckUpdate')) { return }
    $checkPat = '\[CHECK_OK\].*version=' + [regex]::Escape($TargetVersion) + '(\s|$)'
    $checkLine = Wait-NewLogMatch -Path $script:LogPath -FromCount $logBase -Pattern $checkPat -Timeout $TimeoutSec -Poll $PollSec
    if (-not $checkLine) {
        $newLines = Get-NewLogLines $script:LogPath $logBase
        Add-Check 'check-update' 'FAIL' ('no CHECK_OK version=' + $TargetVersion + '; last=' + ((@($newLines | Select-Object -Last 5)) -join ' | '))
        return
    }
    Add-Check 'check-update' 'PASS' $checkLine

    # ② 应用内升级
    $installBase = (Read-SharedLines $script:LogPath).Count
    if (-not (Invoke-Trigger -Action 'InstallUpdate')) { return }
    Add-Note ('waiting upgrade markers; log=' + $script:LogPath + ' baseLine=' + $installBase + ' timeoutSec=' + $TimeoutSec)

    if ($FailureCase -eq 'ShaMismatch') {
        $m = Wait-NewLogMatch -Path $script:LogPath -FromCount $installBase -Pattern '\[SHA_MISMATCH\]' -Timeout $TimeoutSec -Poll $PollSec
        if (-not $m) { Add-Check 'rollback.sha-mismatch' 'FAIL' 'no SHA_MISMATCH within timeout'; return }
        Add-Check 'rollback.sha-mismatch' 'PASS' $m
        Test-RollbackState -InstalledExe $installedExe -OldSha $script:OldSha -OldVer $OldVersion -OldPid $oldPid -LogPath $script:LogPath -LogBase $installBase -DataDir $DataDir
        return
    }

    if ($FailureCase -eq 'SwapVerifyMismatch') {
        $m1 = Wait-NewLogMatch -Path $script:LogPath -FromCount $installBase -Pattern '\[SWAP_VERIFY_FAILED\]' -Timeout $TimeoutSec -Poll $PollSec
        if (-not $m1) { Add-Check 'rollback.swap-verify' 'FAIL' 'no SWAP_VERIFY_FAILED within timeout'; return }
        Add-Check 'rollback.swap-verify' 'PASS' $m1
        $m2 = Wait-NewLogMatch -Path $script:LogPath -FromCount $installBase -Pattern '\[SWAP_ROLLED_BACK\].*status=ok' -Timeout 60 -Poll $PollSec
        if (-not $m2) { Add-Check 'rollback.rolled-back' 'FAIL' 'no SWAP_ROLLED_BACK status=ok'; return }
        Add-Check 'rollback.rolled-back' 'PASS' $m2
        $m3 = Wait-NewLogMatch -Path $script:LogPath -FromCount $installBase -Pattern '\[SWAP_FAILED\]' -Timeout 60 -Poll $PollSec
        if (-not $m3) { Add-Check 'rollback.swap-failed' 'FAIL' 'no SWAP_FAILED'; return }
        Add-Check 'rollback.swap-failed' 'PASS' $m3
        Test-RollbackState -InstalledExe $installedExe -OldSha $script:OldSha -OldVer $OldVersion -OldPid $oldPid -LogPath $script:LogPath -LogBase $installBase -DataDir $DataDir
        return
    }

    if ($ExpectLegacyRollback) {
        $m = Wait-NewLogMatch -Path $script:LogPath -FromCount $installBase -Pattern '\[(SWAP_VERIFY_FAILED|SHA_MISMATCH)\]' -Timeout $TimeoutSec -Poll $PollSec
        if (-not $m) {
            $s = Wait-NewLogMatch -Path $script:LogPath -FromCount $installBase -Pattern '\[(COMPLETE_OK|UPGRADED_BOOT)\]' -Timeout 5 -Poll 1
            if ($s) {
                Add-Check 'legacy.expected-fail' 'FAIL' ('unexpected success marker (re-run without -ExpectLegacyRollback): ' + $s)
            } else {
                Add-Check 'legacy.expected-fail' 'FAIL' 'no failure marker (SWAP_VERIFY_FAILED/SHA_MISMATCH) within timeout'
            }
            return
        }
        Add-Check 'legacy.failure-observed' 'PASS' ('KNOWN-DEBT: auto-upgrade failed as expected: ' + $m)
        if ($m -match 'SWAP_VERIFY_FAILED') {
            $m2 = Wait-NewLogMatch -Path $script:LogPath -FromCount $installBase -Pattern '\[SWAP_ROLLED_BACK\].*status=ok' -Timeout 60 -Poll $PollSec
            if (-not $m2) { Add-Check 'rollback.rolled-back' 'FAIL' 'no SWAP_ROLLED_BACK status=ok'; return }
            Add-Check 'rollback.rolled-back' 'PASS' $m2
            $m3 = Wait-NewLogMatch -Path $script:LogPath -FromCount $installBase -Pattern '\[SWAP_FAILED\]' -Timeout 60 -Poll $PollSec
            if (-not $m3) { Add-Check 'rollback.swap-failed' 'FAIL' 'no SWAP_FAILED'; return }
            Add-Check 'rollback.swap-failed' 'PASS' $m3
        }
        Test-RollbackState -InstalledExe $installedExe -OldSha $script:OldSha -OldVer $OldVersion -OldPid $oldPid -LogPath $script:LogPath -LogBase $installBase -DataDir $DataDir
        return
    }

    # 正常成功链
    $dl = Wait-NewLogMatch -Path $script:LogPath -FromCount $installBase -Pattern '\[(DOWNLOAD_OK|DOWNLOAD_FAILED|SHA_MISMATCH|VERIFY_MANIFEST_FAILED|CHECK_FAILED)\]' -Timeout $TimeoutSec -Poll $PollSec
    if (-not $dl) { Add-Check 'download' 'FAIL' 'no download marker within timeout'; return }
    if ($dl -notmatch 'DOWNLOAD_OK') { Add-Check 'download' 'FAIL' $dl; return }
    Add-Check 'download' 'PASS' $dl
    $shaLine = Wait-NewLogMatch -Path $script:LogPath -FromCount $installBase -Pattern '\[(SHA_OK|SHA_MISMATCH)\]' -Timeout $TimeoutSec -Poll $PollSec
    if (-not $shaLine -or $shaLine -notmatch 'SHA_OK') { Add-Check 'verify-sha' 'FAIL' ([string]$shaLine); return }
    Add-Check 'verify-sha' 'PASS' $shaLine
    $term = Wait-NewLogMatch -Path $script:LogPath -FromCount $installBase -Pattern '\[(COMPLETE_OK|SWAP_DEFERRED|SWAP_FAILED|SWAP_VERIFY_FAILED|SWAP_LAUNCH_FAILED)\]' -Timeout $TimeoutSec -Poll $PollSec
    if (-not $term) { Add-Check 'swap' 'FAIL' 'no swap terminal marker within timeout'; return }
    if ($term -match 'COMPLETE_OK') {
        Add-Check 'swap' 'PASS' $term
    } elseif ($term -match 'SWAP_DEFERRED') {
        Add-Check 'swap' 'PASS' ($term + ' (deferred; result from defer-upgrade.log)')
        $dm = Wait-NewLogMatch -Path $script:DeferLogPath -FromCount 0 -Pattern 'defer-upgrade end result=(ok|failed)' -Timeout $TimeoutSec -Poll $PollSec
        if (-not $dm -or $dm -notmatch 'result=ok') { Add-Check 'deferred.result' 'FAIL' ([string]$dm); return }
        Add-Check 'deferred.result' 'PASS' $dm
    } else {
        Add-Check 'swap' 'FAIL' $term
        return
    }

    $bootPat = '\[UPGRADED_BOOT\].*version=' + [regex]::Escape($TargetVersion) + '\s+actual=' + [regex]::Escape($TargetVersion)
    $boot = Wait-NewLogMatch -Path $script:LogPath -FromCount $installBase -Pattern $bootPat -Timeout 120 -Poll $PollSec
    if (-not $boot) { Add-Check 'relaunch.upgraded-boot' 'FAIL' ('no UPGRADED_BOOT version=' + $TargetVersion + ' actual=' + $TargetVersion); return }
    Add-Check 'relaunch.upgraded-boot' 'PASS' $boot

    $newProc = Wait-NewProcess -ExePath $installedExe -OldPid $oldPid -Timeout 60 -Poll $PollSec
    if (-not $newProc) { Add-Check 'relaunch.process' 'FAIL' 'no new Jmail.exe from install dir'; return }
    Add-Check 'relaunch.process' 'PASS' ('pid=' + $newProc.ProcessId + ' path=' + $newProc.ExecutablePath)

    $afterSha = Get-Sha256 $installedExe
    $afterVer = Get-PeVersion $installedExe
    if ($script:ManifestSha -and $afterSha -eq $script:ManifestSha) {
        Add-Check 'post.sha256' 'PASS' ('sha256=' + $afterSha + ' == manifest.sha256 (independent process)')
    } else {
        Add-Check 'post.sha256' 'FAIL' ('actual=' + $afterSha + ' manifest=' + $script:ManifestSha + ' (independent process)')
    }
    if ($afterVer -eq $TargetVersion) {
        Add-Check 'post.pe-version' 'PASS' ('FileVersion=' + $afterVer + ' (read by this PowerShell process, not old process self-path)')
    } else {
        Add-Check 'post.pe-version' 'FAIL' ('actual=' + $afterVer + ' expected=' + $TargetVersion)
    }
    if ($script:NewSha -and $afterSha -eq $script:NewSha) {
        Add-Check 'post.equals-new-exe' 'PASS' ('sha256=' + $afterSha)
    } elseif ($script:NewSha) {
        Add-Check 'post.equals-new-exe' 'FAIL' ('actual=' + $afterSha + ' new=' + $script:NewSha)
    }

    if (Wait-ProcessExit -ProcessId $oldPid -Timeout 30) {
        Add-Check 'post.old-process-exit' 'PASS' ('old pid=' + $oldPid + ' exited')
    } else {
        Add-Check 'post.old-process-exit' 'FAIL' ('old pid=' + $oldPid + ' still alive after 30s')
    }

    # 旧版清理
    $oldExe = Join-Path $InstallDir 'jmail.old.exe'
    $cleanLine = Wait-NewLogMatch -Path $script:LogPath -FromCount $installBase -Pattern '\[OLD_CLEANED\]' -Timeout 60 -Poll $PollSec
    if ($cleanLine -and -not (Test-Path -LiteralPath $oldExe)) {
        Add-Check 'cleanup.old-exe' 'PASS' $cleanLine
    } else {
        Add-Check 'cleanup.old-exe' 'FAIL' ('line=' + [string]$cleanLine + ' oldExists=' + (Test-Path -LiteralPath $oldExe))
    }
    $payloadFile = Join-Path $DataDir 'update\jmail.new.exe'
    $partFile = Join-Path $DataDir 'update\jmail.new.exe.part'
    if ((Test-Path -LiteralPath $payloadFile) -or (Test-Path -LiteralPath $partFile)) {
        Add-Check 'cleanup.payload' 'FAIL' ('payload still present: ' + $payloadFile)
    } else {
        Add-Check 'cleanup.payload' 'PASS' 'jmail.new.exe / .part absent'
    }
    $dbPath = Join-Path $DataDir 'jmail.db'
    if ($script:HadDb) {
        if (Test-Path -LiteralPath $dbPath) { Add-Check 'post.data-db' 'PASS' ('jmail.db preserved: ' + $dbPath) } else { Add-Check 'post.data-db' 'FAIL' 'pre-existing jmail.db missing after upgrade' }
    } else {
        Add-Check 'post.data-db' 'PASS' 'no pre-existing jmail.db (fresh state)'
    }

    # UI 版本串（设置/关于截图或 UIA 文本）
    $uiText = ''
    $uiSource = ''
    if ($UiVersionTextFile) {
        $deadline = (Get-Date).AddSeconds($UiWaitSec)
        $fresh = $false
        while (-not $fresh -and (Get-Date) -lt $deadline) {
            if (Test-Path -LiteralPath $UiVersionTextFile) {
                try {
                    $fi = Get-Item -LiteralPath $UiVersionTextFile -ErrorAction Stop
                    if ($fi.LastWriteTimeUtc -ge $script:RunStartUtc) { $fresh = $true; break }
                } catch { }
            }
            Write-Output ('WAIT-UI-VERSION: 请打开 Jmail 设置/关于页，将看到的版本串写入 ' + $UiVersionTextFile)
            Start-Sleep -Seconds $PollSec
        }
        if ($fresh) {
            $uiText = [System.IO.File]::ReadAllText($UiVersionTextFile, [System.Text.Encoding]::UTF8)
            $uiSource = 'textfile:' + $UiVersionTextFile
        } else {
            $uiSource = 'textfile-missing-or-stale:' + $UiVersionTextFile
        }
    }
    if (-not $uiText) {
        $pids = @(Get-JmailProcesses | ForEach-Object { $_.ProcessId })
        $texts = @(Get-JmailUiTexts -Pids $pids)
        $uiSource = 'uia'
        $uiRegex = '(?i)(?<![0-9.])v?' + [regex]::Escape($TargetVersion) + '(\.0)?(?![0-9.])'
        foreach ($t in $texts) {
            if ([string]$t -match $uiRegex) { $uiText = [string]$t; break }
        }
    }
    if ($uiText -match [regex]::Escape($TargetVersion)) {
        Add-Check 'post.ui-version' 'PASS' ('observed=' + $uiText + ' source=' + $uiSource)
    } else {
        Add-Check 'post.ui-version' 'UNVERIFIED' ('no UI version string observed; source=' + $uiSource + '; 打开 设置/关于 并传 -UiVersionTextFile，或补 UIA/截图证据')
    }

    $afterText = "after`ninstalledSha=$afterSha`ninstalledVersion=$afterVer`nnewPid=$($newProc.ProcessId)`nuiVersionSource=$uiSource`nuiVersionText=$uiText`noldProcessExited=$((Wait-ProcessExit -ProcessId $oldPid -Timeout 1))`noldExeExists=$((Test-Path -LiteralPath $oldExe))`npayloadExists=$((Test-Path -LiteralPath $payloadFile))`nnewExeSha=$script:NewSha`nnewExeVersion=$TargetVersion`ntimeUtc=$((Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ'))`n"
    [System.IO.File]::WriteAllText((Join-Path $EvidenceDir 'after.txt'), $afterText, $utf8Bom)
}

function Restore-Backup {
    param([string]$InstallDir, [string]$DataDir, [string]$BackupDir)
    $installedNorm = ''
    try { $installedNorm = [System.IO.Path]::GetFullPath((Join-Path $InstallDir 'Jmail.exe')) } catch { }
    foreach ($p in @(Get-JmailProcesses)) {
        $pNorm = ''
        try { if ($p.ExecutablePath) { $pNorm = [System.IO.Path]::GetFullPath($p.ExecutablePath) } } catch { }
        if ($installedNorm -and $pNorm -ieq $installedNorm) {
            try { Stop-Process -Id $p.ProcessId -Force -ErrorAction SilentlyContinue } catch { }
        }
    }
    Start-Sleep -Seconds 1
    $bakExe = Join-Path $BackupDir 'Jmail.exe'
    if (Test-Path -LiteralPath $bakExe) { Copy-Item -LiteralPath $bakExe -Destination (Join-Path $InstallDir 'Jmail.exe') -Force }
    $bakData = Join-Path $BackupDir 'data'
    if (Test-Path -LiteralPath $bakData) {
        $rout = & robocopy.exe $bakData $DataDir /MIR /XD webview2 /NFL /NDL /NJH /NJS /NP 2>&1
        $rc = $LASTEXITCODE
        if ($rc -ge 8) { Add-Check 'teardown.restore-data' 'FAIL' ('robocopy exit=' + $rc) } else { Add-Check 'teardown.restore-data' 'PASS' ('restored from ' + $bakData) }
    }
}

# ── 主流程 ───────────────────────────────────────────────────────────────
$overall = 'UNVERIFIED'
try {
    Invoke-StaticChecks
    $staticOk = $script:StaticOk
    if (-not $Execute) {
        Add-Note ('PLAN ONLY: -Execute not set; staticOk=' + $staticOk + '; installDir=' + $InstallDir + '; evidenceDir=' + $EvidenceDir)
        Add-PlanChecks
        if ($ExpectLegacyRollback) { Add-Note 'PLAN: ExpectLegacyRollback=known-debt (auto-upgrade expected to FAIL + rollback; not an auto-upgrade PASS)' }
        if ($FailureCase -ne 'None') { Add-Note ('PLAN: FailureCase=' + $FailureCase) }
        Add-Note 'Windows 测试机 验证窗示例：powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-upgrade-regression.ps1 -TargetVersion 0.8.17 -OldVersion 0.8.16 -OldExePath releases\v0.8.16\Jmail-0.8.16.exe -NewExePath <new exe> -MockManifestPath <signed latest.json> -UpdateUrl <https url> -InstallDir <Windows 测试机 install dir> -Execute'
    } else {
        if (-not $staticOk) {
            Add-Note 'static checks failed; abort before touching device'
        } else {
            Invoke-ExecuteMain
        }
    }
} catch {
    Add-Check 'unexpected-exception' 'FAIL' ($_.Exception.Message + ' @ ' + $_.ScriptStackTrace)
} finally {
    if ($Execute -and $TeardownAfter) {
        try { Restore-Backup -InstallDir $InstallDir -DataDir $DataDir -BackupDir $BackupDir } catch { Add-Check 'teardown.exception' 'FAIL' $_.Exception.Message }
    }
    if ($null -eq $script:PrevUpdateUrl) { Remove-Item Env:\JMAIL_UPDATE_URL -ErrorAction SilentlyContinue } else { $env:JMAIL_UPDATE_URL = $script:PrevUpdateUrl }
    if ($null -eq $script:PrevJmailData) { Remove-Item Env:\JmailData -ErrorAction SilentlyContinue } else { $env:JmailData = $script:PrevJmailData }
}

$overall = Get-OverallStatus
Write-Output ('UPGRADE-REGRESSION RESULT={0} TargetVersion={1} OldVersion={2} FailureCase={3} ExpectLegacyRollback={4} Execute={5}' -f $overall, $TargetVersion, $OldVersion, $FailureCase, [bool]$ExpectLegacyRollback, [bool]$Execute)
if ($overall -eq 'PASS' -and $ExpectLegacyRollback) {
    Write-Output 'NOTE KNOWN-DEBT: auto-upgrade FAILED as expected and clean rollback was verified; this is NOT an auto-upgrade success PASS'
}
if ($Execute) {
    Write-Output ('EVIDENCE dir=' + $EvidenceDir)
    Write-EvidenceFiles
} else {
    Write-Output 'EVIDENCE not written (plan mode; nothing was run on this machine)'
}
if ($overall -eq 'PASS') { exit 0 } elseif ($overall -eq 'FAIL') { exit 1 } else { exit 2 }
