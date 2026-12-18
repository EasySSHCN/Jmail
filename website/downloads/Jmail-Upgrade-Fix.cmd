@echo off
setlocal EnableExtensions
title Jmail Upgrade Fix
set "JMAIL_SELF=%~f0"
set "JMAIL_FIX_ARG=%~1"
set "JMAIL_FIX_EXIT=0"
where powershell.exe >nul 2>nul
if errorlevel 1 (
  echo [ERROR] Windows PowerShell 5.1 was not found. This helper needs powershell.exe.
  set "JMAIL_FIX_EXIT=9"
  goto :done
)
powershell.exe -NoLogo -NoProfile -ExecutionPolicy Bypass -Command "$ErrorActionPreference='Stop'; try { $t=[System.IO.File]::ReadAllText($env:JMAIL_SELF,[System.Text.Encoding]::UTF8); $m='#__JMAIL_PS_'+'BEGIN__'; $i=$t.IndexOf($m); if($i -lt 0){ throw 'payload marker not found' }; Invoke-Expression $t.Substring($i) } catch { Write-Host ('[ERROR] ' + $_.Exception.Message); exit 90 }"
set "JMAIL_FIX_EXIT=%ERRORLEVEL%"
:done
echo.
if not "%JMAIL_FIX_NOPAUSE%"=="1" pause
endlocal & exit /b %JMAIL_FIX_EXIT%
#__JMAIL_PS_BEGIN__
# ============================================================
# Jmail 升级修复助手（旧用户一次性救生包）· Windows PowerShell 5.1+
#
# 适用：0.8.15 / 0.8.16（内置升级校验缺陷，自动升级 0.8.17 会校验失败并回滚）
# 作用：关闭 Jmail -> 备份 Jmail.exe -> 取得 0.8.17（官网下载或离线放置）
#       -> SHA-256 + PE 版本双校验 -> 替换 -> 启动并验证；失败从备份回滚。
# 纪律：
#   - 只操作安装目录下的 Jmail.exe / 备份 / 临时新件；不改动 data 目录与邮件数据。
#   - 任何待替换文件必须先过 SHA-256 + 文件版本双校验（校验在独立临时副本上读取，
#     规避"旧进程读自身路径版本"的已知误判，见 docs/incident-0.8.14-0.8.16-upgrade-20261218.md）。
#   - 不擅自结束进程：关闭/强杀都要用户确认（非交互模式下不杀，直接报错）。
#   - 幂等：已是目标版本时不做任何修改，直接成功返回。
#   - 临时文件在结束时全部清理；备份 Jmail.exe.bak-<时间戳> 保留供回滚/复核。
# 退出码：0 成功/已是最新；1 失败（含已回滚）；2 用户取消；3 配置/参数不可用。
# ============================================================
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

# ===== 发布配置（0.8.17 发布时替换，唯一改点）=====
# 发布时把下面 $TARGET_SHA256 的占位串替换为 0.8.17 实际 exe 的 64 位小写 SHA-256。
# 占位状态下脚本拒绝执行任何修改（见 Get-ReleaseConfigError），避免误用。
$TARGET_VERSION = '0.8.17'
$TARGET_URL     = 'https://jmail.cn/downloads/Jmail-0.8.17.exe'
$TARGET_SHA256  = 'ed3092c4cbe54f14a30957161d0e4bc5af6a4ba1c6e73b836ad5a316bf55fa4d'

$script:FixNonInteractive = ($env:JMAIL_FIX_NONINTERACTIVE -eq '1')

# ------------------------------------------------------------
# 基础工具
# ------------------------------------------------------------
function Write-Ok   { param([string]$Msg) Write-Host ("[完成] " + $Msg) -ForegroundColor Green }
function Write-Info { param([string]$Msg) Write-Host ("[信息] " + $Msg) -ForegroundColor Cyan }
function Write-Warn { param([string]$Msg) Write-Host ("[警告] " + $Msg) -ForegroundColor Yellow }
function Write-Err  { param([string]$Msg) Write-Host ("[错误] " + $Msg) -ForegroundColor Red }

function Test-Sha256Format {
    param([string]$Text)
    if ($null -eq $Text) { return $false }
    return ($Text -match '^[0-9a-fA-F]{64}$')
}

function Get-Sha256Hex {
    param([Parameter(Mandatory = $true)][string]$Path)
    $sha = [System.Security.Cryptography.SHA256]::Create()
    $fs = $null
    try {
        $fs = [System.IO.File]::Open($Path, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, [System.IO.FileShare]::ReadWrite)
        $bytes = $sha.ComputeHash($fs)
        return (([System.BitConverter]::ToString($bytes)) -replace '-', '').ToLowerInvariant()
    } finally {
        if ($fs) { $fs.Dispose() }
        $sha.Dispose()
    }
}

function Get-PeVersionInfo {
    param([Parameter(Mandatory = $true)][string]$Path)
    $vi = [System.Diagnostics.FileVersionInfo]::GetVersionInfo($Path)
    return [pscustomobject]@{
        FileVersion    = (([string]$vi.FileVersion) -replace '\s+', '')
        FileVersionRaw = (([string]$vi.FileVersionRaw) -replace '\s+', '')
        ProductVersion = (([string]$vi.ProductVersion) -replace '\s+', '')
    }
}

function Test-PeVersionMatch {
    param($Info, [string]$Version)
    if ($null -eq $Info) { return $false }
    $fv = (([string]$Info.FileVersion) -replace '\s+', '')
    $raw = (([string]$Info.FileVersionRaw) -replace '\s+', '')
    return (($fv -eq $Version) -and ($raw -eq ($Version + '.0')))
}

# 在独立临时副本上读取 PE 版本（不复用已成映像的旧进程/旧文件读数）
function Get-PeVersionFromCopy {
    param([Parameter(Mandatory = $true)][string]$Path, [Parameter(Mandatory = $true)][string]$WorkDir)
    $copy = Join-Path $WorkDir ('vercheck-' + [guid]::NewGuid().ToString('N') + '.exe')
    try {
        Copy-Item -LiteralPath $Path -Destination $copy -Force -ErrorAction Stop
        return Get-PeVersionInfo -Path $copy
    } finally {
        if (Test-Path -LiteralPath $copy) { Remove-Item -LiteralPath $copy -Force -ErrorAction SilentlyContinue }
    }
}

function Get-ReleaseConfigError {
    param([string]$Sha, [string]$Version, [string]$Url)
    if (-not ($Version -match '^\d+\.\d+\.\d+$')) { return ("目标版本号格式非法：'$Version'") }
    if (-not ($Url -match '^https://jmail\.cn/downloads/[A-Za-z0-9._-]+\.exe$')) {
        return ("目标下载地址非法：'$Url'（仅允许 https://jmail.cn/downloads/ 下的 .exe，且必须与官网发布地址一致）")
    }
    if (-not (Test-Sha256Format $Sha)) {
        return ("救生包尚未绑定 $Version 的发布 SHA-256（当前占位值：$Sha）。请在发布时用真实 sha256 替换后重新生成/重新下载救生包；或直接手动下载 $Version 覆盖 Jmail.exe。")
    }
    return ''
}

function Assert-ReleaseConfig {
    $err = Get-ReleaseConfigError -Sha $TARGET_SHA256 -Version $TARGET_VERSION -Url $TARGET_URL
    if ($err -ne '') { throw $err }
}

function Get-FreeBackupPath {
    param([string]$ExePath, [string]$Timestamp)
    $base = $ExePath + '.bak-' + $Timestamp
    if (-not (Test-Path -LiteralPath $base)) { return $base }
    for ($n = 2; $n -lt 1000; $n++) {
        $cand = $base + '-' + $n
        if (-not (Test-Path -LiteralPath $cand)) { return $cand }
    }
    throw ("无法生成备份文件名（$base 及后缀已存在）")
}

function Remove-FixTempDirSafe {
    param([string]$Dir)
    if ([string]::IsNullOrWhiteSpace($Dir)) { return }
    try {
        $full = [System.IO.Path]::GetFullPath($Dir)
        $tempRoot = [System.IO.Path]::GetFullPath($env:TEMP).TrimEnd('\') + '\'
        $leaf = Split-Path -Leaf $full
        if ($full.StartsWith($tempRoot, [System.StringComparison]::OrdinalIgnoreCase) -and ($leaf -like 'jmail-upgrade-fix-*')) {
            if (Test-Path -LiteralPath $full) { Remove-Item -LiteralPath $full -Recurse -Force -ErrorAction SilentlyContinue }
        }
    } catch { }
}

function New-FixTempDir {
    $name = 'jmail-upgrade-fix-' + (Get-Date -Format 'yyyyMMdd-HHmmss') + '-' + [guid]::NewGuid().ToString('N').Substring(0, 8)
    $p = Join-Path $env:TEMP $name
    New-Item -ItemType Directory -Path $p -Force | Out-Null
    return $p
}

# ------------------------------------------------------------
# 路径 / 进程
# ------------------------------------------------------------
function Resolve-JmailExePath {
    param([string]$PathText)
    if ([string]::IsNullOrWhiteSpace($PathText)) { return $null }
    $p = $PathText.Trim()
    if ($p.Length -ge 2 -and $p.StartsWith('"') -and $p.EndsWith('"')) { $p = $p.Substring(1, $p.Length - 2) }
    try { $p = [Environment]::ExpandEnvironmentVariables($p) } catch { }
    try {
        if (Test-Path -LiteralPath $p -PathType Container) { $p = Join-Path $p 'Jmail.exe' }
        if (Test-Path -LiteralPath $p -PathType Leaf) {
            $item = Get-Item -LiteralPath $p
            if ($item.Name -ieq 'Jmail.exe') { return $item.FullName }
        }
    } catch { }
    return $null
}

function Get-JmailExeCandidates {
    $list = New-Object System.Collections.Generic.List[string]
    $add = {
        param([string]$Raw)
        $r = Resolve-JmailExePath $Raw
        if ($r) {
            foreach ($e in $list) { if ($e -ieq $r) { return } }
            $list.Add($r)
        }
    }
    # 1) 拖拽到 .cmd 上的参数 / 环境变量
    & $add $env:JMAIL_FIX_ARG
    & $add $env:JMAIL_FIX_EXE
    # 2) 助手自身所在目录（下载即用：把助手放在 Jmail.exe 同目录）
    if (-not [string]::IsNullOrWhiteSpace($env:JMAIL_SELF)) {
        $selfDir = Split-Path -Parent $env:JMAIL_SELF
        if ($selfDir) { & $add (Join-Path $selfDir 'Jmail.exe') }
    }
    # 3) 正在运行的 Jmail
    try {
        foreach ($pr in @(Get-Process -Name 'Jmail' -ErrorAction SilentlyContinue)) {
            try { if ($pr.Path) { & $add $pr.Path } } catch { }
        }
    } catch { }
    # 4) 常见位置
    $dirs = New-Object System.Collections.Generic.List[string]
    if ($env:USERPROFILE) {
        $dirs.Add((Join-Path $env:USERPROFILE 'Desktop'))
        $dirs.Add((Join-Path $env:USERPROFILE 'Downloads'))
        $dirs.Add((Join-Path $env:USERPROFILE 'Jmail'))
        $dirs.Add($env:USERPROFILE)
    }
    if ($env:LOCALAPPDATA) { $dirs.Add((Join-Path $env:LOCALAPPDATA 'Programs\Jmail')) }
    if ($env:ProgramFiles) { $dirs.Add((Join-Path $env:ProgramFiles 'Jmail')) }
    if (${env:ProgramFiles(x86)}) { $dirs.Add((Join-Path ${env:ProgramFiles(x86)} 'Jmail')) }
    $dirs.Add('C:\Jmail')
    foreach ($d in $dirs) {
        if (-not [string]::IsNullOrWhiteSpace($d)) { & $add (Join-Path $d 'Jmail.exe') }
    }
    return $list
}

function Select-JmailExe {
    param([System.Collections.Generic.List[string]]$Candidates)
    if ($Candidates.Count -eq 1) { return $Candidates[0] }
    if ($Candidates.Count -gt 1) {
        Write-Host '发现多个 Jmail.exe：'
        for ($i = 0; $i -lt $Candidates.Count; $i++) { Write-Host ("  [{0}] {1}" -f ($i + 1), $Candidates[$i]) }
        if ($script:FixNonInteractive) { throw '发现多个 Jmail.exe，无法自动选择；请把要修复的 Jmail.exe 拖到助手文件上重试。' }
        while ($true) {
            $ans = (Read-Host '请输入编号，或直接输入/拖入 Jmail.exe 的完整路径（Q 退出）').Trim()
            if ($ans -ieq 'q') { return $null }
            if ($ans -match '^\d+$') {
                $n = [int]$ans
                if ($n -ge 1 -and $n -le $Candidates.Count) { return $Candidates[$n - 1] }
            }
            $r = Resolve-JmailExePath $ans
            if ($r) { return $r }
            Write-Host '输入无效，请重试。'
        }
    }
    if ($script:FixNonInteractive) { throw '未找到 Jmail.exe；请把助手放到 Jmail.exe 同目录，或把 Jmail.exe 拖到助手文件上重试。' }
    while ($true) {
        Write-Host '未自动找到 Jmail.exe。'
        $ans = (Read-Host '请把 Jmail.exe 拖入本窗口（或粘贴完整路径）后回车（Q 退出）').Trim()
        if ($ans -ieq 'q') { return $null }
        $r = Resolve-JmailExePath $ans
        if ($r) { return $r }
        Write-Host '路径无效或不是 Jmail.exe，请重试。'
    }
}

function Read-YesNo {
    param([string]$Prompt, [bool]$DefaultYes = $true)
    $hint = '[Y/n]'
    if (-not $DefaultYes) { $hint = '[y/N]' }
    while ($true) {
        $ans = Read-Host ("{0} {1}" -f $Prompt, $hint)
        if ($null -eq $ans) { return $DefaultYes }
        $t = $ans.Trim().ToLowerInvariant()
        if ($t -eq '') { return $DefaultYes }
        if ($t -eq 'y' -or $t -eq 'yes') { return $true }
        if ($t -eq 'n' -or $t -eq 'no') { return $false }
        Write-Host '请输入 Y 或 N（直接回车 = 默认值）。'
    }
}

function Get-JmailProcesses {
    return @(Get-Process -Name 'Jmail' -ErrorAction SilentlyContinue)
}

function Close-JmailGracefully {
    param([object[]]$Procs)
    foreach ($pr in $Procs) {
        try { if ($pr.MainWindowHandle -ne [IntPtr]::Zero) { [void]$pr.CloseMainWindow() } } catch { }
    }
    $deadline = (Get-Date).AddSeconds(10)
    while ((Get-Date) -lt $deadline) {
        if ((Get-JmailProcesses).Count -eq 0) { return $true }
        Start-Sleep -Milliseconds 500
    }
    return ((Get-JmailProcesses).Count -eq 0)
}

# ------------------------------------------------------------
# 回滚
# ------------------------------------------------------------
function Invoke-Rollback {
    param([string]$Reason)
    $st = $script:FixState
    Write-Warn ("开始回滚：" + $Reason)
    if ($st.NewProcess) {
        try { if (-not $st.NewProcess.HasExited) { Stop-Process -Id $st.NewProcess.Id -Force -ErrorAction SilentlyContinue } } catch { }
        Start-Sleep -Milliseconds 800
    }
    if ([string]::IsNullOrWhiteSpace($st.Backup) -or -not (Test-Path -LiteralPath $st.Backup -PathType Leaf)) {
        Write-Err ("回滚失败：找不到备份文件（{0}）。请手动检查 {1}。" -f $st.Backup, $st.ExePath)
        return $false
    }
    $restored = $false
    for ($attempt = 1; $attempt -le 5; $attempt++) {
        try {
            Copy-Item -LiteralPath $st.Backup -Destination $st.ExePath -Force -ErrorAction Stop
            if ((Get-Sha256Hex $st.ExePath) -eq $st.OldSha) { $restored = $true; break }
        } catch { }
        Start-Sleep -Milliseconds 800
    }
    if (-not $restored) {
        Write-Err ("回滚失败：无法把备份写回 {0}。请先关闭 Jmail，然后手动把备份文件 {1} 复制为 Jmail.exe。" -f $st.ExePath, $st.Backup)
        return $false
    }
    Write-Ok ("已回滚：Jmail.exe 已恢复为修复前版本（SHA-256 与备份一致）。")
    Write-Host ("  备份文件保留在：{0}" -f $st.Backup)
    Write-Host '  请手动启动 Jmail 确认可正常使用；如仍异常，请携带上述信息到官网反馈页反馈。'
    return $true
}

# ------------------------------------------------------------
# 安装包取得与校验
# ------------------------------------------------------------
function Assert-PackageFile {
    param([string]$Path, [string]$TargetSha, [string]$TargetVersion, [string]$WorkDir)
    $h = Get-Sha256Hex $Path
    if ($h -ne $TargetSha) {
        throw ("SHA-256 校验失败：文件 {0} 的实际 SHA-256 为 {1}，期望 {2}。已中止，未修改 Jmail.exe。" -f $Path, $h, $TargetSha)
    }
    $vi = Get-PeVersionFromCopy -Path $Path -WorkDir $WorkDir
    if (-not (Test-PeVersionMatch $vi $TargetVersion)) {
        throw ("PE 版本校验失败：文件 {0} 的文件版本为 {1}（Raw {2}），期望 {3}。已中止，未修改 Jmail.exe。" -f $Path, $vi.FileVersion, $vi.FileVersionRaw, $TargetVersion)
    }
    return $true
}

function Get-TargetPackage {
    param([string]$InstallDir, [string]$TargetSha, [string]$TargetVersion, [string]$WorkDir)
    $uri = [System.Uri]$TARGET_URL
    $fileName = [System.IO.Path]::GetFileName($uri.AbsolutePath)

    # 1) 离线包：助手同目录 / Jmail.exe 同目录 / 当前目录 / 用户下载目录
    $dirs = New-Object System.Collections.Generic.List[string]
    if (-not [string]::IsNullOrWhiteSpace($env:JMAIL_SELF)) { $dirs.Add((Split-Path -Parent $env:JMAIL_SELF)) }
    if (-not [string]::IsNullOrWhiteSpace($InstallDir)) { $dirs.Add($InstallDir) }
    try { $dirs.Add((Get-Location).Path) } catch { }
    if ($env:USERPROFILE) { $dirs.Add((Join-Path $env:USERPROFILE 'Downloads')) }
    $seen = @{}
    foreach ($d in $dirs) {
        if ([string]::IsNullOrWhiteSpace($d)) { continue }
        $key = $d.TrimEnd('\').ToLowerInvariant()
        if ($seen.ContainsKey($key)) { continue }
        $seen[$key] = $true
        $cand = Join-Path $d $fileName
        if (Test-Path -LiteralPath $cand -PathType Leaf) {
            Write-Info ("发现离线安装包：" + $cand)
            [void](Assert-PackageFile -Path $cand -TargetSha $TargetSha -TargetVersion $TargetVersion -WorkDir $WorkDir)
            $copy = Join-Path $WorkDir 'target-verified.exe'
            Copy-Item -LiteralPath $cand -Destination $copy -Force -ErrorAction Stop
            if ((Get-Sha256Hex $copy) -ne $TargetSha) { throw '离线包复制到临时目录后哈希不一致，已中止。' }
            return $copy
        }
    }

    # 2) 官网下载（HTTPS；2 次尝试）
    Write-Info ("未找到离线安装包 {0}，正在从官网下载：{1}" -f $fileName, $TARGET_URL)
    Write-Host '  （安装包约 20MB，请稍候…）'
    try { [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12 } catch { }
    $dl = Join-Path $WorkDir 'target-download.exe'
    $lastError = $null
    for ($attempt = 1; $attempt -le 2; $attempt++) {
        try {
            if (Test-Path -LiteralPath $dl) { Remove-Item -LiteralPath $dl -Force -ErrorAction SilentlyContinue }
            Invoke-WebRequest -Uri $TARGET_URL -OutFile $dl -UseBasicParsing -TimeoutSec 300 -ErrorAction Stop
            $lastError = $null
            break
        } catch {
            $lastError = $_
            if ($attempt -lt 2) {
                Write-Warn ("下载失败（第 {0} 次）：{1}；2 秒后重试…" -f $attempt, $lastError.Exception.Message)
                Start-Sleep -Seconds 2
            }
        }
    }
    if ($null -ne $lastError) {
        throw ("下载失败：{0}。请检查网络后重试；也可手动下载 {1} 放到助手同目录后重新运行（离线模式）。" -f $lastError.Exception.Message, $fileName)
    }
    if (-not (Test-Path -LiteralPath $dl -PathType Leaf)) { throw '下载完成但未找到临时文件，请重试。' }
    [void](Assert-PackageFile -Path $dl -TargetSha $TargetSha -TargetVersion $TargetVersion -WorkDir $WorkDir)
    return $dl
}

function Install-NewExe {
    param([string]$Stage, [string]$ExePath, [string]$TargetSha)
    $lastErr = $null
    # 同目录原子替换（失败重试 3 次，应对杀软/索引器短暂占用）
    for ($attempt = 1; $attempt -le 3; $attempt++) {
        try {
            [System.IO.File]::Replace($Stage, $ExePath, $null, $true)
            return $true
        } catch {
            $lastErr = $_
            try { if ((Get-Sha256Hex $ExePath) -eq $TargetSha) { return $true } } catch { }
            Start-Sleep -Milliseconds 700
        }
    }
    # 退化路径：直接覆盖（部分文件系统不支持 ReplaceFile）
    try {
        Copy-Item -LiteralPath $Stage -Destination $ExePath -Force -ErrorAction Stop
        if ((Get-Sha256Hex $ExePath) -eq $TargetSha) { return $true }
        $lastErr = New-Object System.Exception('覆盖后哈希与目标不一致')
    } catch {
        $lastErr = $_
    }
    $script:FixLastReplaceError = $lastErr
    return $false
}

# ------------------------------------------------------------
# 主流程
# ------------------------------------------------------------
function Invoke-JmailUpgradeFix {
    Write-Host ''
    Write-Host '============================================================' -ForegroundColor Cyan
    Write-Host '  Jmail 升级修复助手（旧用户一次性救生包）' -ForegroundColor Cyan
    Write-Host '============================================================' -ForegroundColor Cyan
    Write-Host ("  目标版本：v{0}" -f $TARGET_VERSION)
    Write-Host ''

    Assert-ReleaseConfig
    $targetSha = $TARGET_SHA256.ToLowerInvariant()

    $script:FixState = [pscustomobject]@{
        ExePath    = ''
        InstallDir = ''
        Backup     = ''
        OldSha     = ''
        TempDir    = ''
        Stage      = ''
        NewProcess = $null
        Replaced   = $false
    }
    $st = $script:FixState

    $exe = Select-JmailExe -Candidates (Get-JmailExeCandidates)
    if ($null -eq $exe) { Write-Host '已取消，未做任何修改。'; return 2 }
    $exe = [System.IO.Path]::GetFullPath($exe)
    $installDir = Split-Path -Parent $exe
    $st.ExePath = $exe
    $st.InstallDir = $installDir
    Write-Host ("Jmail 位置：{0}" -f $exe)

    # ---- 幂等：已是目标版本 ----
    try { $curSha = Get-Sha256Hex $exe } catch { throw ("无法读取 Jmail.exe 进行校验：{0}" -f $_.Exception.Message) }
    if ($curSha -eq $targetSha) {
        $workCheck = New-FixTempDir
        try {
            $curInfo = Get-PeVersionFromCopy -Path $exe -WorkDir $workCheck
        } finally {
            Remove-FixTempDirSafe $workCheck
        }
        if (Test-PeVersionMatch $curInfo $TARGET_VERSION) {
            Write-Ok ("当前 Jmail 已是 v{0}（SHA-256 一致），无需重复修复。" -f $TARGET_VERSION)
            $running = Get-JmailProcesses
            if ($running.Count -eq 0) {
                if (-not $script:FixNonInteractive) {
                    $startIt = Read-YesNo '是否现在启动 Jmail？' $true
                    if ($startIt) {
                        try {
                            Start-Process -FilePath $exe -WorkingDirectory $installDir | Out-Null
                            Write-Ok '已启动 Jmail。'
                        } catch {
                            Write-Warn ("启动失败：{0}" -f $_.Exception.Message)
                        }
                    }
                }
            } else {
                Write-Host 'Jmail 正在运行。'
            }
            return 0
        }
        throw ("当前 Jmail.exe 的 SHA-256 与 {0} 发布值一致，但 PE 版本为 {1}（与期望不符）。请从官网重新下载安装包后重试。" -f $TARGET_VERSION, $curInfo.FileVersion)
    }

    Write-Host ("当前 Jmail SHA-256：{0}" -f $curSha)
    Write-Host ("将升级到：v{0}" -f $TARGET_VERSION)
    Write-Host '流程：关闭 Jmail -> 备份 -> 下载/离线校验 -> 替换 -> 启动验证；失败自动从备份回滚。'
    if (-not $script:FixNonInteractive) {
        $go = Read-YesNo '确认继续？' $true
        if (-not $go) { Write-Host '已取消，未做任何修改。'; return 2 }
    }

    # ---- 1. 确认/关闭 Jmail ----
    $running = Get-JmailProcesses
    if ($running.Count -gt 0) {
        $pids = ($running | ForEach-Object { $_.Id }) -join ', '
        Write-Info ("检测到 Jmail 正在运行（PID：{0}）。" -f $pids)
        if ($script:FixNonInteractive) { throw 'Jmail 正在运行；请先退出 Jmail 后重试。未做任何修改。' }
        $yes = Read-YesNo '升级前需要退出 Jmail（不会删除邮件数据）。是否现在关闭 Jmail？' $true
        if (-not $yes) { Write-Host '已取消，未做任何修改。请先手动退出 Jmail 后重试。'; return 2 }
        Write-Host '正在请求 Jmail 正常退出（若设置为「关闭到托盘」，请右键托盘图标选择退出）…'
        $closed = Close-JmailGracefully -Procs $running
        if (-not $closed) {
            $left = Get-JmailProcesses
            if ($left.Count -gt 0) {
                $lpids = ($left | ForEach-Object { $_.Id }) -join ', '
                Write-Warn ("Jmail 尚未退出（PID：{0}）。" -f $lpids)
                if ($script:FixNonInteractive) { throw '强制结束需要用户确认；非交互模式下已中止。未做任何修改。' }
                $kill = Read-YesNo '是否强制结束 Jmail 进程？强制结束可能丢失尚未保存的草稿或发送中的邮件。' $false
                if (-not $kill) { Write-Host '已取消，未做任何修改。请手动退出 Jmail 后重试。'; return 2 }
                foreach ($pr in $left) {
                    try { Stop-Process -Id $pr.Id -Force -ErrorAction Stop } catch { Write-Warn ("无法结束 PID {0}：{1}" -f $pr.Id, $_.Exception.Message) }
                }
                Start-Sleep -Milliseconds 1200
                $left2 = Get-JmailProcesses
                if ($left2.Count -gt 0) {
                    $lp2 = ($left2 | ForEach-Object { $_.Id }) -join ', '
                    throw ("仍有 Jmail 进程未退出（PID：{0}），请手动退出后重试。未做任何修改。" -f $lp2)
                }
            }
        }
        Write-Ok 'Jmail 已退出。'
        Start-Sleep -Milliseconds 500
    } else {
        Write-Host '未检测到 Jmail 正在运行。'
    }

    # ---- 2. 备份 ----
    $curSha = Get-Sha256Hex $exe   # 重新读取，确保备份对应关闭后的原件
    $ts = Get-Date -Format 'yyyyMMdd-HHmmss'
    $backup = Get-FreeBackupPath -ExePath $exe -Timestamp $ts
    try {
        Copy-Item -LiteralPath $exe -Destination $backup -Force -ErrorAction Stop
    } catch {
        throw ("备份失败（未做任何修改）：{0}" -f $_.Exception.Message)
    }
    try { $backupSha = Get-Sha256Hex $backup } catch { $backupSha = '' }
    if ($backupSha -ne $curSha) {
        try { Remove-Item -LiteralPath $backup -Force -ErrorAction SilentlyContinue } catch { }
        throw '备份文件校验失败（哈希与原件不一致），已中止，未修改 Jmail.exe。'
    }
    $st.Backup = $backup
    $st.OldSha = $curSha
    Write-Ok ("已备份原 Jmail.exe -> {0}" -f $backup)

    # ---- 3. 取得并校验 0.8.17 ----
    $st.TempDir = New-FixTempDir
    try {
        $pkg = Get-TargetPackage -InstallDir $installDir -TargetSha $targetSha -TargetVersion $TARGET_VERSION -WorkDir $st.TempDir
        Write-Ok ("安装包校验通过（SHA-256 + PE 版本 v{0}）。" -f $TARGET_VERSION)

        # ---- 4. 暂存到安装目录并替换 ----
        $st.Stage = Join-Path $installDir ('Jmail.exe.new-' + $ts)
        try {
            Copy-Item -LiteralPath $pkg -Destination $st.Stage -Force -ErrorAction Stop
        } catch {
            throw ("无法把新版写入安装目录（权限不足或磁盘问题）：{0}。Jmail.exe 未改动。" -f $_.Exception.Message)
        }
        if ((Get-Sha256Hex $st.Stage) -ne $targetSha) {
            throw '写入安装目录的暂存文件哈希不一致（磁盘写入异常），已中止，Jmail.exe 未改动。'
        }

        $script:FixLastReplaceError = $null
        $replaced = Install-NewExe -Stage $st.Stage -ExePath $exe -TargetSha $targetSha
        if (-not $replaced) {
            $after = $null
            try { $after = Get-Sha256Hex $exe } catch { }
            if ($after -eq $curSha) {
                $errText = '未知错误'
                if ($script:FixLastReplaceError) { $errText = $script:FixLastReplaceError.Exception.Message }
                Write-Err ("替换失败：{0}" -f $errText)
                Write-Host ("原 Jmail.exe 未被改动。备份文件保留在：{0}" -f $backup)
                Write-Host '提示：请确认 Jmail 已完全退出；若安装目录位于 Program Files 下，请右键本助手选择「以管理员身份运行」。'
                return 1
            }
            $r = Invoke-Rollback -Reason ("替换阶段状态异常（当前 SHA-256：{0}）" -f $after)
            if (-not $r) { Write-Err '请按上面的提示手动恢复。' }
            return 1
        }
        $st.Replaced = $true

        # ---- 5. 替换后校验（独立路径副本读版本） ----
        $newSha = Get-Sha256Hex $exe
        if ($newSha -ne $targetSha) {
            $r = Invoke-Rollback -Reason ("替换后 SHA-256 不一致（实际 {0}）" -f $newSha)
            return 1
        }
        $newInfo = Get-PeVersionFromCopy -Path $exe -WorkDir $st.TempDir
        if (-not (Test-PeVersionMatch $newInfo $TARGET_VERSION)) {
            $r = Invoke-Rollback -Reason ("替换后 PE 版本不一致（实际 {0}）" -f $newInfo.FileVersion)
            return 1
        }
        Write-Ok ("替换后校验通过（SHA-256 + PE 版本 v{0}）。" -f $TARGET_VERSION)

        # ---- 6. 启动并验证进程/版本 ----
        Write-Host '正在启动新版 Jmail…'
        try {
            $newProc = Start-Process -FilePath $exe -WorkingDirectory $installDir -PassThru -ErrorAction Stop
        } catch {
            $r = Invoke-Rollback -Reason ("启动新版失败：{0}" -f $_.Exception.Message)
            return 1
        }
        $st.NewProcess = $newProc
        Start-Sleep -Seconds 5

        $alive = $false
        $pathOk = $false
        $liveId = $newProc.Id
        try {
            $live = Get-Process -Id $newProc.Id -ErrorAction Stop
            if (-not $live.HasExited) {
                $alive = $true
                try {
                    $livePath = [System.IO.Path]::GetFullPath($live.Path)
                    if ($livePath -ieq [System.IO.Path]::GetFullPath($exe)) { $pathOk = $true }
                } catch { }
            }
        } catch { }

        if (-not $alive) {
            $r = Invoke-Rollback -Reason '新版本启动后 5 秒内退出（判定启动失败）'
            return 1
        }
        if (-not $pathOk) {
            $r = Invoke-Rollback -Reason '新启动的进程可执行路径与安装路径不一致'
            return 1
        }
        $finalSha = Get-Sha256Hex $exe
        $finalInfo = Get-PeVersionFromCopy -Path $exe -WorkDir $st.TempDir
        if (($finalSha -ne $targetSha) -or (-not (Test-PeVersionMatch $finalInfo $TARGET_VERSION))) {
            $r = Invoke-Rollback -Reason '启动后磁盘文件校验不一致'
            return 1
        }

        Write-Host ''
        Write-Ok ("升级完成：Jmail 已升级到 v{0}，新进程 PID={1} 正在运行。" -f $TARGET_VERSION, $liveId)
        Write-Host ("  安装位置：{0}" -f $exe)
        Write-Host ("  SHA-256：{0}" -f $targetSha)
        Write-Host ("  旧版备份：{0}（确认新版使用正常后可自行删除）" -f $backup)
        Write-Host '  邮件数据（data 目录）未做任何改动。'
        return 0
    } finally {
        if ($st.Stage -and (Test-Path -LiteralPath $st.Stage)) { Remove-Item -LiteralPath $st.Stage -Force -ErrorAction SilentlyContinue }
        Remove-FixTempDirSafe $st.TempDir
    }
}

# ------------------------------------------------------------
# 自检（不接触 Jmail.exe / 不联网）：powershell -File <提取出的ps1> -SelfTest 或 env JMAIL_FIX_SELFTEST=1
# ------------------------------------------------------------
function Invoke-SelfTest {
    $script:SelfPass = 0
    $script:SelfFail = 0
    function Add-Check {
        param([string]$Name, [bool]$Ok)
        if ($Ok) { $script:SelfPass++; Write-Host ("[PASS] " + $Name) }
        else { $script:SelfFail++; Write-Host ("[FAIL] " + $Name) }
    }
    $validSha = '0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef'
    Add-Check 'SHA 格式：64 位小写 hex 通过' (Test-Sha256Format $validSha)
    Add-Check 'SHA 格式：大写 hex 通过（随后转小写使用）' (Test-Sha256Format $validSha.ToUpperInvariant())
    Add-Check 'SHA 格式：占位符/短串拒绝' (-not (Test-Sha256Format '__PLACEHOLDER_SHA__'))
    Add-Check 'SHA 格式：非 hex 64 位拒绝' (-not (Test-Sha256Format ('z' * 64)))
    Add-Check 'PE 版本：0.8.17 匹配' (Test-PeVersionMatch ([pscustomobject]@{ FileVersion = '0.8.17'; FileVersionRaw = '0.8.17.0' }) '0.8.17')
    Add-Check 'PE 版本：0.8.16 不匹配 0.8.17' (-not (Test-PeVersionMatch ([pscustomobject]@{ FileVersion = '0.8.16'; FileVersionRaw = '0.8.16.0' }) '0.8.17'))
    Add-Check 'PE 版本：Raw 不一致不匹配' (-not (Test-PeVersionMatch ([pscustomobject]@{ FileVersion = '0.8.17'; FileVersionRaw = '0.8.17.1' }) '0.8.17'))

    $cfgErrPlaceholder = Get-ReleaseConfigError -Sha '__PLACEHOLDER_SHA__' -Version '0.8.17' -Url 'https://jmail.cn/downloads/Jmail-0.8.17.exe'
    Add-Check '发布配置：占位 SHA 被拒绝（fail-closed）' ($cfgErrPlaceholder -ne '')
    $cfgErrOk = Get-ReleaseConfigError -Sha $validSha -Version '0.8.17' -Url 'https://jmail.cn/downloads/Jmail-0.8.17.exe'
    Add-Check '发布配置：合法 SHA/版本/官网 URL 通过' ($cfgErrOk -eq '')
    $cfgErrUrl = Get-ReleaseConfigError -Sha $validSha -Version '0.8.17' -Url 'https://evil.example/Jmail-0.8.17.exe'
    Add-Check '发布配置：非 jmail.cn 下载地址被拒绝' ($cfgErrUrl -ne '')

    $tmp = New-FixTempDir
    try {
        $abc = Join-Path $tmp 'abc.bin'
        [System.IO.File]::WriteAllBytes($abc, [System.Text.Encoding]::ASCII.GetBytes('abc'))
        Add-Check 'SHA-256 计算：abc 已知向量' ((Get-Sha256Hex $abc) -eq 'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad')
        $fakeExe = Join-Path $tmp 'Jmail.exe'
        [System.IO.File]::WriteAllBytes($fakeExe, [byte[]](1, 2, 3))
        $b1 = Get-FreeBackupPath -ExePath $fakeExe -Timestamp '20261218-120000'
        Add-Check '备份名：Jmail.exe.bak-<ts>' ($b1 -eq ($fakeExe + '.bak-20261218-120000'))
        [System.IO.File]::WriteAllBytes($b1, [byte[]](9))
        $b2 = Get-FreeBackupPath -ExePath $fakeExe -Timestamp '20261218-120000'
        Add-Check '备份名：已存在时自动加 -2 后缀' ($b2 -eq ($fakeExe + '.bak-20261218-120000-2'))
    } finally {
        Remove-FixTempDirSafe $tmp
    }
    Write-Host ("UPGRADE-FIX-SELFTEST: PASS={0} FAIL={1}" -f $script:SelfPass, $script:SelfFail)
    if ($script:SelfFail -eq 0) { return 0 }
    return 1
}

# ------------------------------------------------------------
# 入口
# ------------------------------------------------------------
if (($env:JMAIL_FIX_SELFTEST -eq '1') -or ($args -contains '-SelfTest')) {
    $stCode = 1
    try { $stCode = Invoke-SelfTest } catch { Write-Err ("自检异常：{0}" -f $_.Exception.Message); $stCode = 1 }
    exit $stCode
}

$exitCode = 1
try {
    $exitCode = Invoke-JmailUpgradeFix
} catch {
    Write-Err $_.Exception.Message
    $exitCode = 1
} finally {
    if ($script:FixState) {
        if ($script:FixState.Stage -and (Test-Path -LiteralPath $script:FixState.Stage)) {
            Remove-Item -LiteralPath $script:FixState.Stage -Force -ErrorAction SilentlyContinue
        }
        Remove-FixTempDirSafe $script:FixState.TempDir
    }
}
exit $exitCode
