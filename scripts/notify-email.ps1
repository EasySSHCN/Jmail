# Jmail 版本通知邮件（docs/08 §7.3-6）—— v2 委托 API 通道（项目协调 2026-12-21 10:35）
# 变更：原 SMTP 环境变量制因本机未配 SMTP_* 长期跳过；现默认委托工作区统一 API 发件通道
#   EasySSH\scripts\notify-email.ps1（HTTP 邮件网关，DPAPI 加密 mail-api.cred，机密禁外泄禁入库），
#   与 XDownload/每日简报同源。SMTP_* 环境变量全在位时仍走本地 SMTP（向后兼容），否则委托 API。
# 任一通道失败 → 写 outbox 待发（绝不静默丢失）；通知缺失不阻断发布主链，但留痕。
# 兼容：Windows PowerShell 5.1 与 pwsh 7 双解释器（docs/08 §8）
param(
    [string]$Subject,
    [string]$Body,
    [string]$BodyFile,       # 从文件读正文（UTF-8）
    [switch]$DryRun,
    [switch]$Help
)

$ScriptRoot = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }

if ($Help) {
    Write-Host "用法：notify-email.ps1 -Subject '主题' [-Body '正文' | -BodyFile <文件>] [-DryRun] [-Help]"
    Write-Host "通道：①SMTP_* 环境变量全在位→本地 SMTP；②否则委托 EasySSH\scripts\notify-email.ps1（API 网关 + outbox 兜底）。"
    exit 0
}

if (-not $Subject) {
    Write-Host "[错误] 缺少 -Subject。" -ForegroundColor Red
    exit 1
}
if (-not $Body -and $BodyFile) {
    if (Test-Path $BodyFile) {
        $Body = [System.IO.File]::ReadAllText($BodyFile, [System.Text.Encoding]::UTF8)
    } else {
        Write-Host ("[错误] BodyFile 不存在：{0}" -f $BodyFile) -ForegroundColor Red
        exit 1
    }
}
if (-not $Body) {
    Write-Host "[错误] 缺少正文（-Body 或 -BodyFile）。" -ForegroundColor Red
    exit 1
}

$required = @('SMTP_HOST', 'SMTP_PORT', 'SMTP_USER', 'SMTP_PASS', 'NOTIFY_TO')
$smtpReady = $true
foreach ($k in $required) {
    if (-not [System.Environment]::GetEnvironmentVariable($k)) { $smtpReady = $false; break }
}

if ($DryRun) {
    Write-Host ("[DryRun] 通道判定：SMTP={0}（True=本地 SMTP / False=委托 API 网关）；未实际发送。" -f $smtpReady)
    exit 0
}

if ($smtpReady) {
    $to = ($env:NOTIFY_TO -split ';') | ForEach-Object { $_.Trim() } | Where-Object { $_ }
    Write-Host ("[邮件] SMTP={0}:{1} 发件人={2} 收件人={3}" -f $env:SMTP_HOST, $env:SMTP_PORT, $env:SMTP_USER, ($to -join ', '))
    try {
        $smtp = New-Object System.Net.Mail.SmtpClient
        $smtp.Host = $env:SMTP_HOST
        $smtp.Port = [int]$env:SMTP_PORT
        $smtp.EnableSsl = $true
        $smtp.Credentials = New-Object System.Net.NetworkCredential($env:SMTP_USER, $env:SMTP_PASS)
        $msg = New-Object System.Net.Mail.MailMessage
        $msg.From = $env:SMTP_USER
        foreach ($t in $to) { $msg.To.Add($t) }
        $msg.Subject = $Subject
        $msg.Body = $Body
        $msg.BodyEncoding = [System.Text.Encoding]::UTF8
        $msg.SubjectEncoding = [System.Text.Encoding]::UTF8
        $smtp.Send($msg)
        $msg.Dispose()
        $smtp.Dispose()
        Write-Host "[完成] 通知邮件已发送（本地 SMTP）。"
        exit 0
    } catch {
        Write-Host ("[降级] 本地 SMTP 异常：{0}，转委托 API 网关。" -f $_.Exception.Message) -ForegroundColor Yellow
    }
}

# 委托统一 API 通道（EasySSH 脚本自带 mail-api.cred DPAPI 凭据 + outbox 兜底）
$apiScript = Join-Path (Split-Path -Parent (Split-Path -Parent $ScriptRoot)) 'EasySSH\scripts\notify-email.ps1'
if (-not (Test-Path $apiScript)) {
    $apiScript = '<USERPROFILE>/<USER>\Documents\<WORKSPACE_ROOT>\<WORKSPACE>\EasySSH\scripts\notify-email.ps1'
}
if (-not (Test-Path $apiScript)) {
    Write-Host "[跳过] API 发件脚本不存在：$apiScript（留痕，发布主链不受影响）。" -ForegroundColor Yellow
    exit 0
}

$apiArgs = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $apiScript, '-Subject', $Subject)
if ($BodyFile) { $apiArgs += @('-TextFile', $BodyFile) } else { $apiArgs += @('-Text', $Body) }
$out = & powershell.exe @apiArgs 2>&1
$code = $LASTEXITCODE
$out | ForEach-Object { Write-Host $_ }
if ($code -eq 0) {
    Write-Host "[完成] 通知邮件已发送（API 网关）。"
    exit 0
}
Write-Host "[失败] API 网关发送异常 exit=$code（EasySSH 脚本已写 outbox 待发，-FlushOutbox 可补发；发布主链不受影响）。" -ForegroundColor Red
exit 1
