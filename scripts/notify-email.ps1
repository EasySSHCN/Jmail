# Jmail 版本通知邮件（docs/08 §7.3-6）
# 环境变量：SMTP_HOST / SMTP_PORT / SMTP_USER / SMTP_PASS / NOTIFY_TO
# 任一缺失 → 日志记录"跳过，不发"，exit 0（通知缺失不阻断发布主链，但留痕）。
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
    Write-Host "环境变量：SMTP_HOST SMTP_PORT SMTP_USER SMTP_PASS NOTIFY_TO（多收件人分号分隔）；任一缺失即跳过。"
    exit 0
}

$required = @('SMTP_HOST', 'SMTP_PORT', 'SMTP_USER', 'SMTP_PASS', 'NOTIFY_TO')
$missing = @()
foreach ($k in $required) {
    $val = [System.Environment]::GetEnvironmentVariable($k)
    if (-not $val) { $missing += $k }
}
if ($missing.Count -gt 0) {
    Write-Host ("[跳过] 通知邮件未发送：环境变量缺失 {0}（占位符纪律：凭据只走环境变量/CI 机密，docs/08 §4.3）。" -f ($missing -join ', ')) -ForegroundColor Yellow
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

$to = ($env:NOTIFY_TO -split ';') | ForEach-Object { $_.Trim() } | Where-Object { $_ }

Write-Host ("[邮件] SMTP={0}:{1} 发件人={2} 收件人={3}" -f $env:SMTP_HOST, $env:SMTP_PORT, $env:SMTP_USER, ($to -join ', '))
if ($DryRun) {
    Write-Host "[DryRun] 校验通过，未实际发送。"
    exit 0
}

# .NET SmtpClient：PS5.1 / pwsh 7 双兼容（Send-MailMessage 在 pwsh7 已弃用告警）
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
    Write-Host "[完成] 通知邮件已发送。"
    exit 0
} catch {
    Write-Host ("[失败] 邮件发送异常：{0}（留日志并汇报，发布主链不受影响，docs/08 §7.3-7）" -f $_.Exception.Message) -ForegroundColor Red
    exit 1
}
