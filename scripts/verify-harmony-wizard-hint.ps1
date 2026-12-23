# verify-harmony-wizard-hint.ps1 —— R-20261221-009 hint 化回归断言（静态源级，0.8.22 批次）
# + R-20261223-004 加密选择器断言（0.8.23 批次：明文可选 / 默认 SSL / QQ163 不受影响）
#
# 判据（AccountWizardPane.ets）：
#   ① applyPreset：preset 'other' → imapPort 置**空串**（初始值空，placeholder 作 hint）
#   ② 端口 hint 常量在位：PORT_HINT_TLS '993'（SSL/TLS 档 hint 占位口径，R-20261223-004 起动态化）
#   ③ QQ / 163 预填 993 不变（PRESETS 预填语义，防误伤其它预设）
#   ④ inputValid 端口校验 Number > 0（防 Number('')===0 空端口入库）
#   ⑤ 对照词自检：PRESETS ≥3 项（扫法有效性），imapPort 初始值 '993' 默认预填不变
#   ⑥~⑬ R-20261223-004：加密选择器（SEC_TLS/SEC_NONE 常量、securityRow×2 接线、
#      buildConfig 透传、明文端口 hint 143/25、默认 'tls' 不变、预设重置、i18n 键齐）
#
# 用法：powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-harmony-wizard-hint.ps1
# 退出码：0 PASS；1 FAIL。
param()

$ErrorActionPreference = 'Stop'
$ScriptRoot = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
$root = (Resolve-Path (Join-Path $ScriptRoot '..')).Path
$target = Join-Path $root 'harmony\entry\src\main\ets\components\AccountWizardPane.ets'
$resDirs = @('base', 'en_US', 'zh_TW', 'ko_KR')

if (-not (Test-Path $target)) {
    Write-Output "[FAIL] 文件不存在：$target"
    exit 1
}

# 剔注释后匹配（防注释形状蒙混假绿；`https://` 的 `//` 放行）
$code = [System.IO.File]::ReadAllText($target, [System.Text.Encoding]::UTF8)
$code = [regex]::Replace($code, '/\*[\s\S]*?\*/', '')
$code = [regex]::Replace($code, '(?m)(?<!:)//[^\r\n]*', '')

$checks = @(
    @{ Id = 'WZ1'; Name = "applyPreset: 'other' 端口置空串（hint 初始值口径）"
       Pattern = "imapPort\s*=\s*\(\s*p\.id\s*===\s*'other'\s*\?\s*''\s*:\s*p\.imapPort\.toString\(\)\s*\)"; Min = 1 },
    @{ Id = 'WZ2'; Name = "端口 hint TLS 档常量 '993' 在位（hint 占位，R-20261223-004 起动态）"
       Pattern = "PORT_HINT_TLS:\s*string\s*=\s*'993'"; Min = 1 },
    @{ Id = 'WZ3'; Name = "QQ 预填 993 不变"
       Pattern = "(?s)PresetItem\('qq',.{0,160}993"; Min = 1 },
    @{ Id = 'WZ4'; Name = "163 预填 993 不变"
       Pattern = "(?s)PresetItem\('163',.{0,160}993"; Min = 1 },
    @{ Id = 'WZ5'; Name = "inputValid: Number(imapPort) > 0（防 0 端口入库）"
       Pattern = "Number\(\s*this\.imapPort\s*\)\s*>\s*0"; Min = 1 },
    @{ Id = 'WZ6'; Name = "inputValid: Number(smtpPort) > 0（对称防线）"
       Pattern = "Number\(\s*this\.smtpPort\s*\)\s*>\s*0"; Min = 1 },
    @{ Id = 'WZ7'; Name = "默认预填 993 不变（imapPort: string = '993'）"
       Pattern = "imapPort:\s*string\s*=\s*'993'"; Min = 1 },
    @{ Id = 'WZ8'; Name = "对照词：PRESETS >=3 项（扫法有效性）"
       Pattern = 'new\s+PresetItem\('; Min = 3 },
    # ── R-20261223-004 加密选择器 ──
    @{ Id = 'SEC1'; Name = "SEC_TLS 常量 'tls' 在位"
       Pattern = "SEC_TLS:\s*string\s*=\s*'tls'"; Min = 1 },
    @{ Id = 'SEC2'; Name = "SEC_NONE 常量 'none' 在位（明文可选）"
       Pattern = "SEC_NONE:\s*string\s*=\s*'none'"; Min = 1 },
    @{ Id = 'SEC3'; Name = "默认 SSL/TLS 不改现行为（imapSecurity/smtpSecurity 初始 'tls'）"
       Pattern = "imapSecurity:\s*string\s*=\s*SEC_TLS[\s\S]{0,120}smtpSecurity:\s*string\s*=\s*SEC_TLS"; Min = 1 },
    @{ Id = 'SEC4'; Name = "securityRow IMAP 接线（wizard_imap_security）"
       Pattern = "securityRow\(.{0,40}wizard_imap_security.{0,30}'imap'"; Min = 1 },
    @{ Id = 'SEC5'; Name = "securityRow SMTP 接线（wizard_smtp_security）"
       Pattern = "securityRow\(.{0,40}wizard_smtp_security.{0,30}'smtp'"; Min = 1 },
    @{ Id = 'SEC6'; Name = "buildConfig 透传 imapSecurity/smtpSecurity 表单值"
       Pattern = "imapSecurity:\s*this\.imapSecurity[\s\S]{0,200}smtpSecurity:\s*this\.smtpSecurity"; Min = 1 },
    @{ Id = 'SEC7'; Name = "明文端口 hint 建议（143/25）"
       Pattern = "PORT_HINT_NONE_IMAP:\s*string\s*=\s*'143'[\s\S]{0,80}PORT_HINT_NONE_SMTP:\s*string\s*=\s*'25'"; Min = 1 },
    @{ Id = 'SEC8'; Name = "预设切回默认 SSL/TLS（QQ/163 不受影响）"
       Pattern = "this\.imapSecurity\s*=\s*SEC_TLS[\s\S]{0,40}this\.smtpSecurity\s*=\s*SEC_TLS"; Min = 1 },
    # ── SMTP 端口 hint 化同口径（P0 C3 取证链：other 空初值 + placeholder；QQ163 预填 465 不变）──
    @{ Id = 'SPT1'; Name = "applyPreset: 'other' smtpPort 置空串（hint 初始值口径）"
       Pattern = "smtpPort\s*=\s*\(\s*p\.id\s*===\s*'other'\s*\?\s*''\s*:\s*p\.smtpPort\.toString\(\)\s*\)"; Min = 1 },
    @{ Id = 'SPT2'; Name = "SMTP hint TLS 档常量 '465' 在位（portHint 对齐）"
       Pattern = "PORT_HINT_SMTP_TLS:\s*string\s*=\s*'465'"; Min = 1 },
    @{ Id = 'SPT3'; Name = "portHint smtp 分支返回 PORT_HINT_SMTP_TLS/PORT_HINT_NONE_SMTP（不再误用 993）"
       Pattern = "smtpSecurity\s*===\s*SEC_NONE\s*\?\s*PORT_HINT_NONE_SMTP\s*:\s*PORT_HINT_SMTP_TLS"; Min = 1 },
    @{ Id = 'SPT4'; Name = "QQ smtp 预填 465 不变"
       Pattern = "(?s)PresetItem\('qq',.{0,220}465"; Min = 1 },
    @{ Id = 'SPT5'; Name = "163 smtp 预填 465 不变"
       Pattern = "(?s)PresetItem\('163',.{0,220}465"; Min = 1 },
    @{ Id = 'SPT6'; Name = "SMTP 端口 placeholder 接线（wizard_smtp_port + portHint('smtp')）"
       Pattern = "wizard_smtp_port.{0,200}portHint\('smtp'\)"; Min = 1 }
)

$fail = 0
foreach ($c in $checks) {
    $hits = ([regex]::Matches($code, $c.Pattern)).Count
    $ok = $hits -ge $c.Min
    $tag = if ($ok) { 'PASS' } else { 'FAIL'; }
    if (-not $ok) { $fail++ }
    Write-Output ("{0,-4}  {1,-4} {2}  hits={3}" -f $tag, $c.Id, $c.Name, $hits)
}

# i18n 四语键齐（SEC9）
foreach ($d in $resDirs) {
    $resFile = Join-Path $root "harmony\entry\src\main\resources\$d\element\string.json"
    $resCode = if (Test-Path $resFile) { [System.IO.File]::ReadAllText($resFile, [System.Text.Encoding]::UTF8) } else { '' }
    $missing = @('wizard_imap_security', 'wizard_smtp_security', 'wizard_sec_tls', 'wizard_sec_none') |
        Where-Object { $resCode -notmatch [regex]::Escape("`"name`": `"$_`"") }
    if (-not (Test-Path $resFile) -or $missing.Count -gt 0) {
        $fail++
        Write-Output ("FAIL  SEC9  i18n 键齐（{0}）  缺：{1}" -f $d, ($missing -join ', '))
    } else {
        Write-Output ("PASS  SEC9  i18n 键齐（{0}）  4/4" -f $d)
    }
}

if ($fail -gt 0) {
    Write-Output ("HARMONY-WIZARD-HINT=FAIL（{0} 项未过）" -f $fail)
    exit 1
}
Write-Output 'HARMONY-WIZARD-HINT=PASS'
exit 0
