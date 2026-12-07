#Requires -Version 5.1
<#
.SYNOPSIS
    Jmail 官网部署脚本：将 website/ 上传至 jmail.cn（或 jmail.vip 备选）服务器 FTP。

.DESCRIPTION
    占位符纪律：FTP 凭据只从环境变量读取（JMAIL_FTP_HOST / JMAIL_FTP_USER / JMAIL_FTP_PASS），
    凭据永不写入任何文件；无凭据时自动进入 DryRun 模式列出将上传的文件清单。
    部署四步对齐 website/DEPLOY-UPDATE.md：①备份（远端现有 latest.json rename 为 .bak-<ts>）
    → ②上传（先包后清单；清单经 latest.json.new 临时名 + rename 原子替换）
    → ③权限（SITE CHMOD 尝试 + 面板确认提示）→ ④校验清单输出（门禁命令模板）。
    上传通道优先 WinSCP .NET assembly（FTPS + 原子 rename + 密码内存传递）；
    环境无 WinSCP 时 fallback 系统 ftp.exe 基础版（限制见 .NOTES）。

.PARAMETER UpdateOnly
    只上传 update/latest.json（清单是切换开关——热切换/回滚场景）。

.PARAMETER DryRun
    强制演练模式：只列出将上传的清单与远端目录对照，不做任何上传。

.PARAMETER RemoteRoot
    远端根目录；默认读环境变量 JMAIL_FTP_REMOTE_ROOT，再兜底 /www/wwwroot/jmail.cn。

.PARAMETER PackagePath
    更新包本地路径；默认探测 ..\releases\v0.1.1\Jmail.exe。存在时按「先包后清单」上传。

.PARAMETER PackageRemoteDir
    包体远端目录；默认 update/0.1.1（与 latest.json 的 url 路径同构）。

.PARAMETER FtpPlain
    WinSCP 通道禁用 FTPS（仅调试用；生产保持 FTPS Explicit）。

.EXAMPLE
    .\push-website.ps1                # 无凭据=DryRun 清单对照；有凭据=全量部署
    .\push-website.ps1 -UpdateOnly    # 只更新升级清单 latest.json

.EXAMPLE
    $env:JMAIL_FTP_HOST='<FTP_HOST>'; $env:JMAIL_FTP_USER='<FTP_USER>'; $env:JMAIL_FTP_PASS='<FTP_PASS>'
    .\push-website.ps1                # 凭据就位（仅当前会话注入，勿 setx 持久化）后真实部署

.NOTES
    ftp.exe fallback 限制（无 WinSCP 时）：
    ① 明文传输，无 TLS 加密（密码与文件内容均明文过网）；
    ② -s 脚本模式遇错继续执行，无严格门禁（失败步骤需人工复核输出）；
    ③ 密码在 ftp 的 Password: 交互提示中手工键入——命令文件不含密码，零落盘；
    ④ 权限步仅尝试 quote SITE CHMOD，不支持的服务器需面板手工确认 644；
    ⑤ 无远端文件列表自动校验，门禁 curl/sha256 比对需按输出模板手工执行。
    优先安装 WinSCP（免费）以获得 FTPS + 原子替换 + 密码内存传递的完整通道。
#>
[CmdletBinding()]
param(
    [switch]$UpdateOnly,
    [switch]$DryRun,
    [string]$RemoteRoot = '',
    [string]$PackagePath = '',
    [string]$PackageRemoteDir = 'update/0.1.1',
    [switch]$FtpPlain
)

$ErrorActionPreference = 'Stop'

# ---- 路径解析（$PSScriptRoot 脚本体内解析——AGENTS.md §3-7 红线）----
$scriptDir = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
$siteDir = (Resolve-Path -LiteralPath (Join-Path $scriptDir '..\website')).Path
$latestLocal = Join-Path $siteDir 'update\latest.json'
if (-not (Test-Path -LiteralPath $latestLocal)) { throw "latest.json 缺失：$latestLocal" }
$latestObj = Get-Content -LiteralPath $latestLocal -Raw -Encoding UTF8 | ConvertFrom-Json
$pkgVer = $latestObj.version

$relCandidate = Join-Path $scriptDir '..\releases\v0.1.1'
if (-not $PackagePath -and (Test-Path -LiteralPath (Join-Path $relCandidate 'Jmail.exe'))) {
    $PackagePath = Join-Path $relCandidate 'Jmail.exe'
}
if ($PackagePath -and -not (Test-Path -LiteralPath $PackagePath)) {
    Write-Warning "指定更新包不存在，忽略：$PackagePath"; $PackagePath = ''
}

if (-not $RemoteRoot) { $RemoteRoot = $env:JMAIL_FTP_REMOTE_ROOT }
if (-not $RemoteRoot) { $RemoteRoot = '/www/wwwroot/jmail.cn' }
$RemoteRoot = $RemoteRoot.TrimEnd('/')

# ---- 上传清单组装（website/ 全目录；排除内部部署文档 *.md 不公开上传）----
$excludes = @('DEPLOY-UPDATE.md')
$allFiles = Get-ChildItem -LiteralPath $siteDir -Recurse -File |
    Where-Object { $excludes -notcontains $_.Name } |
    ForEach-Object {
        $rel = $_.FullName.Substring($siteDir.Length).Replace('\', '/').TrimStart('/')
        [pscustomobject]@{ Rel = $rel; Local = $_.FullName; Remote = "$RemoteRoot/$rel"; Size = $_.Length }
    }
if ($UpdateOnly) {
    $uploadList = @($allFiles | Where-Object { $_.Rel -eq 'update/latest.json' })
} else {
    $uploadList = @($allFiles)
}
if ($uploadList.Count -eq 0) { throw '上传清单为空（-UpdateOnly 未找到 update/latest.json？）' }

# ---- 更新包（先包后清单：包体先落位，清单最后原子替换）----
$pkg = $null
if ($PackagePath) {
    $pkg = [pscustomobject]@{
        Local  = (Resolve-Path -LiteralPath $PackagePath).Path
        Remote = "$RemoteRoot/$PackageRemoteDir/Jmail-$pkgVer.exe"
    }
}

$ts = Get-Date -Format 'yyyyMMddHHmmss'   # ISO8601 自拼（AGENTS.md §3-7）

# ---- 凭据探测（环境变量唯一来源，永不落盘）----
$cred = @{
    Host = $env:JMAIL_FTP_HOST
    User = $env:JMAIL_FTP_USER
    Pass = $env:JMAIL_FTP_PASS
}
$hasCred = $cred.Host -and $cred.User -and $cred.Pass

# ============ DryRun 模式（无凭据 或 -DryRun 强制） ============
if ($DryRun -or -not $hasCred) {
    $mode = if ($DryRun) { '强制 -DryRun' } else { '凭据缺失（JMAIL_FTP_HOST/USER/PASS 未齐）自动进入' }
    Write-Host ''
    Write-Host "=== DryRun · $mode ===" -ForegroundColor Cyan
    Write-Host "远端根：$RemoteRoot    模式：$(if ($UpdateOnly) { 'UpdateOnly（仅清单）' } else { '全量 website/' })"
    Write-Host ''
    Write-Host '远端目录结构对照（website/ → 服务器）：' -ForegroundColor Yellow
    Write-Host "  $RemoteRoot/"
    $dirs = @('') + ($uploadList | ForEach-Object {
        $i = $_.Rel.LastIndexOf('/'); if ($i -gt 0) { $_.Rel.Substring(0, $i) }
    } | Sort-Object -Unique)
    foreach ($d in $dirs) { Write-Host ("    {0}/" -f $d) }
    if ($pkg) { Write-Host ("    {0}/   （更新包目录，与 latest.json url 同构）" -f $PackageRemoteDir) }
    Write-Host ''
    Write-Host "将上传 $($uploadList.Count) 个文件：" -ForegroundColor Yellow
    if ($pkg) {
        $pkgSize = (Get-Item -LiteralPath $pkg.Local).Length
        Write-Host ("  [包·先传]  {0,-24} {1,10:N0} B  ->  {2}" -f ('releases Jmail.exe'), $pkgSize, $pkg.Remote)
    }
    foreach ($u in $uploadList) {
        Write-Host ("  {0} {1,-28} {2,10:N0} B  ->  {3}" -f $(if ($u.Rel -eq 'update/latest.json') { '[清单]' } else { '      ' }), $u.Rel, $u.Size, $u.Remote)
    }
    if ($UpdateOnly -and $pkg) { Write-Host '  （-UpdateOnly 模式不传包体；首次发布请先全量或手工传包）' -ForegroundColor DarkYellow }
    Write-Host ''
    Write-Host '凭据注入（仅当前会话，禁 setx 持久化——占位符纪律）：' -ForegroundColor Yellow
    Write-Host '  $env:JMAIL_FTP_HOST="<FTP_HOST>"; $env:JMAIL_FTP_USER="<FTP_USER>"; $env:JMAIL_FTP_PASS="<FTP_PASS>"'
    Write-Host '  然后重跑本脚本执行真实部署（四步对齐 website/DEPLOY-UPDATE.md）。'
    Write-Host '  签名提醒：signature 为空清单上线后客户端按「无签名即拒绝」处理——正式发布需 CI minisign 签名（DEPLOY-UPDATE.md §3）。'
    return
}

# ============ 真实部署 ============
# ---- WinSCP .NET assembly 探测 ----
$winscpDll = @(
    'C:\Program Files (x86)\WinSCP\WinSCPnet.dll',
    'C:\Program Files\WinSCP\WinSCPnet.dll',
    $env:WINSCP_NET_DLL
) | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1

function Expand-DirList([string[]]$rels) {
    $out = New-Object System.Collections.Generic.List[string]
    foreach ($r in $rels) {
        $acc = ''
        foreach ($seg in ($r -split '/' | Where-Object { $_ })) {
            $acc = if ($acc) { "$acc/$seg" } else { $seg }
            $out.Add($acc)
        }
    }
    @($out | Sort-Object -Unique)
}

if ($winscpDll) {
    Write-Host "`n=== 部署通道：WinSCP .NET assembly（FTPS）===" -ForegroundColor Cyan
    Add-Type -Path $winscpDll
    $so = New-Object WinSCP.SessionOptions
    $so.Protocol = [WinSCP.Protocol]::Ftp
    $so.HostName = $cred.Host
    $so.UserName = $cred.User
    $so.Password = $cred.Pass
    if ($FtpPlain) {
        $so.FtpSecure = $false
        Write-Warning 'FtpPlain 已启用：凭据与文件明文传输，仅限调试，生产禁用。'
    } else {
        $so.FtpSecure = $true
        $so.GiveUpSecurityAndAcceptAnyTlsHostCertificate = $true   # 首连免指纹；生产可固定指纹替换此行
    }
    $session = New-Object WinSCP.Session
    try {
        $session.Open($so)

        # ① 备份：远端现有 latest.json rename 为 .bak-<ts>（rename=服务器端原子操作，备份+腾位二合一）
        $bakRemote = "$RemoteRoot/update/latest.json.bak-$ts"
        if ($session.FileExists("$RemoteRoot/update/latest.json")) {
            $session.MoveFile("$RemoteRoot/update/latest.json", $bakRemote)
            Write-Host "[①备份] 远端清单已保留：$bakRemote"
        } else {
            Write-Host '[①备份] 远端暂无清单，跳过'
        }

        # ② 上传：先包后清单
        $dirs = Expand-DirList @(($uploadList | ForEach-Object {
            $i = $_.Rel.LastIndexOf('/'); if ($i -gt 0) { $_.Rel.Substring(0, $i) }
        }) + $(if ($pkg) { @($PackageRemoteDir) } else { @() }))
        foreach ($d in $dirs) { try { $session.CreateDirectory("$RemoteRoot/$d") | Out-Null } catch { } }

        if ($pkg) {
            $r = $session.PutFiles($pkg.Local, $pkg.Remote); $r.Check()
            Write-Host "[②包] $($pkg.Remote)  上传完成"
        }
        foreach ($u in $uploadList) {
            if ($u.Rel -eq 'update/latest.json') { continue }   # 清单最后原子替换
            $r = $session.PutFiles($u.Local, $u.Remote); $r.Check()
            Write-Host "[②传] $($u.Rel)"
        }
        $latestNew = "$RemoteRoot/update/latest.json.new"
        try { $session.RemoveFiles($latestNew) | Out-Null } catch { }
        $session.PutFiles($latestLocal, $latestNew).Check()
        $session.MoveFile($latestNew, "$RemoteRoot/update/latest.json")   # 原子替换
        Write-Host '[②清单] latest.json 临时名上传 + rename 原子替换完成'

        # ③ 权限（FTP 无 chown；SITE CHMOD 尝试 + 面板提示）
        $chmodTargets = @()
        if ($pkg) { $chmodTargets += $pkg.Remote }
        $chmodTargets += "$RemoteRoot/update/latest.json"
        foreach ($t in $chmodTargets) {
            try {
                $chmod = $session.ExecuteCommand("SITE CHMOD 644 $($t.Substring($RemoteRoot.Length))")
                $chmod.Check()
                Write-Host "[③权限] SITE CHMOD 644 成功：$($t.Substring($RemoteRoot.Length))"
            } catch {
                Write-Warning "[③权限] SITE CHMOD 失败（服务器可能不支持）——请面板确认 644：$t"
            }
        }
        Write-Host '[③权限] 属主 www:www 无法经 FTP 设置——请在面板确认或联系服务器管理员（DEPLOY-UPDATE.md 第 3 步）。'

        # ④ 校验清单输出
        Write-Host "`n=== ④ 校验清单输出 ===" -ForegroundColor Cyan
        $lst = $session.ListDirectory("$RemoteRoot/update")
        Write-Host '远端 update/ 目录：'
        foreach ($f in $lst.Files) { Write-Host ("    {0,-40} {1,12:N0} B  {2}" -f $f.Name, $f.Length, $f.LastWriteTime) }
        Write-Host ''
        Write-Host '门禁命令（对齐 DEPLOY-UPDATE.md 第 4 步，逐条执行确认）：'
        Write-Host '  ① 版本一致性：curl -fsS https://jmail.cn/update/latest.json   # version 应为 0.1.1'
        if ($pkg) {
            Write-Host "  ② 包哈希三线一致：Get-FileHash '$($pkg.Local)' -Algorithm SHA256   # 应= latest.json sha256"
            Write-Host "     curl -fsS 'https://jmail.cn/update/$PackageRemoteDir/Jmail-$pkgVer.exe' -o `$env:TEMP\pkg-check.exe; Get-FileHash `$env:TEMP\pkg-check.exe -Algorithm SHA256"
        }
        Write-Host '  ③ minisign 验签：signature 为空清单在 CI 接管前上线，客户端按无签名拒绝——正式发布必须 CI 签名后重传清单。'
    } finally {
        $session.Dispose()
    }
} else {
    # ---- ftp.exe fallback（基础版，限制见 .NOTES）----
    Write-Warning '未检测到 WinSCP（WinSCPnet.dll）——fallback 系统 ftp.exe 基础版。'
    Write-Warning '限制：明文传输无 TLS / -s 脚本遇错继续无门禁 / SITE CHMOD 依赖服务器支持 / 密码手工键入。'
    Write-Host '执行中 ftp 会提示 Password: ——请手工键入密码（命令文件不含密码，零落盘）。' -ForegroundColor Yellow

    $tmpCmd = Join-Path $env:TEMP "jmail-ftp-$ts.txt"
    $lines = New-Object System.Collections.Generic.List[string]
    $lines.Add('open ' + $cred.Host)
    $lines.Add('user ' + $cred.User)                 # 触发 Password: 交互提示
    $lines.Add('binary')
    $lines.Add('cd ' + $RemoteRoot)
    $dirs = Expand-DirList @(($uploadList | ForEach-Object {
        $i = $_.Rel.LastIndexOf('/'); if ($i -gt 0) { $_.Rel.Substring(0, $i) }
    }) + $(if ($pkg) { @($PackageRemoteDir) } else { @() }))
    foreach ($d in $dirs) { $lines.Add('mkd ' + $d) }   # 已存在的目录 mkd 报错继续（fallback 限制②）
    $lines.Add('rename update/latest.json update/latest.json.bak-' + $ts)   # 远端无清单时此行报错可忽略
    if ($pkg) { $lines.Add('put "' + $pkg.Local + '" ' + $PackageRemoteDir + '/Jmail-' + $pkgVer + '.exe') }
    foreach ($u in $uploadList) {
        if ($u.Rel -eq 'update/latest.json') { continue }
        $lines.Add('put "' + $u.Local + '" ' + $u.Rel)
    }
    $lines.Add('put "' + $latestLocal + '" update/latest.json.new')
    $lines.Add('rename update/latest.json.new update/latest.json')          # 原子替换（RNTO）
    $lines.Add('quote SITE CHMOD 644 update/latest.json')                    # 失败继续，面板兜底
    if ($pkg) { $lines.Add('quote SITE CHMOD 644 ' + $PackageRemoteDir + '/Jmail-' + $pkgVer + '.exe') }
    $lines.Add('quit')
    $lines | Out-File -LiteralPath $tmpCmd -Encoding ascii                   # 纯 ASCII 命令文件（无凭据）
    try {
        Write-Host "ftp 命令文件：$tmpCmd（若交互提示失效，可手工 ftp 登录后逐行粘贴该文件内容）"
        & ftp.exe '-n' '-v' '-i' "-s:$tmpCmd"
        Write-Host ''
        Write-Host '=== 校验清单（ftp.exe 基础版无自动校验——手工执行门禁）===' -ForegroundColor Cyan
        Write-Host '  ① 版本一致性：curl -fsS https://jmail.cn/update/latest.json   # version 应为 0.1.1'
        Write-Host '  ② 远端清单可见：浏览器打开 https://jmail.cn/update/latest.json'
        if ($pkg) {
            Write-Host "  ③ 包哈希比对：Get-FileHash '$($pkg.Local)' -Algorithm SHA256   # 应= latest.json sha256"
        }
        Write-Host '  ④ 权限复核：面板确认 update/ 全部文件 644、目录 755。'
        Write-Host '  ⑤ 备份确认：远端 update/latest.json.bak-' $ts ' 存在即为回滚点（恢复=rename 回 latest.json）。'
    } finally {
        Remove-Item -LiteralPath $tmpCmd -Force -ErrorAction SilentlyContinue
    }
}

Write-Host ''
Write-Host '部署脚本执行完毕。本地链路验证见 scripts/test-updater-local.ps1 与 docs/m1-w18-updater-deploy-report.md。' -ForegroundColor Green
