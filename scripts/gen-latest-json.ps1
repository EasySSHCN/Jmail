# 生成 website/update/latest.json（OTA 升级清单）——单一生成点
#
# 依据（项目协调 2026-12-13 第 8 条评审结论）：
#   1. 清单**必须由版本源派生并一次写全**，不允许"产物已 0.8.5、清单还是 0.8.2"（DoCert 今早同族错误）；
#   2. 生成后**内置交叉校验**：latest.json.version ≠ VERSION → [FAIL] 非零退出；
#   3. signature 为空属合规（"密钥不存在时置空 + 警告，绝不伪造"），但必须显式打印警告；
#   4. 部署后用 `scripts\verify-latest-online.ps1` 回读线上 version/Content-Length/sha256/Cache-Control。
#
# 版本源（红线 5）：`windows/src-tauri/tauri.conf.json`，并与 `core/Cargo.toml`、`android/app/build.gradle.kts`、
# `harmony/AppScope/app.json5` 四处一致性校验。
#
# 用法：
#   pwsh -File scripts\gen-latest-json.ps1
#   pwsh -File scripts\gen-latest-json.ps1 -Version 0.8.5 -Notes "……" -Signature "<minisig>"
#
# 产物：website/update/latest.json（UTF-8 无 BOM）
param(
    [string]$Version,
    [string]$ArtifactPath,
    [string]$Url,
    [string]$Notes,
    [string]$Signature = $env:JMAIL_OTA_SIGNATURE,
    [string]$MinVersion = '0.1.0',
    [switch]$Check
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

function Fail([string]$msg) {
    Write-Output "[FAIL] $msg"
    Write-Output 'LATEST-JSON-RESULT=FAIL'
    exit 1
}

# ── ① 四处版本一致性 ─────────────────────────────────────────────
$tauriPath = Join-Path $root 'windows\src-tauri\tauri.conf.json'
$tauri = Get-Content $tauriPath -Raw -Encoding UTF8 | ConvertFrom-Json
$vTauri = [string]$tauri.version

$cargoToml = Get-Content (Join-Path $root 'core\Cargo.toml') -Raw -Encoding UTF8
$mCargo = [regex]::Match($cargoToml, '(?m)^version\s*=\s*"([^"]+)"')
if (-not $mCargo.Success) { Fail 'core/Cargo.toml 未找到顶层 version' }
$vCargo = $mCargo.Groups[1].Value

$gradle = Get-Content (Join-Path $root 'android\app\build.gradle.kts') -Raw -Encoding UTF8
$mGradle = [regex]::Match($gradle, 'versionName\s*=\s*"([^"]+)"')
if (-not $mGradle.Success) { Fail 'build.gradle.kts 未找到 versionName' }
$vGradle = $mGradle.Groups[1].Value

$appJson5 = Get-Content (Join-Path $root 'harmony\AppScope\app.json5') -Raw -Encoding UTF8
$mHarmony = [regex]::Match($appJson5, '"versionName"\s*:\s*"([^"]+)"')
if (-not $mHarmony.Success) { Fail 'app.json5 未找到 versionName' }
$vHarmony = $mHarmony.Groups[1].Value

if (-not ($vTauri -eq $vCargo -and $vTauri -eq $vGradle -and $vTauri -eq $vHarmony)) {
    Fail ("四处版本不一致：tauri=$vTauri cargo=$vCargo gradle=$vGradle harmony=$vHarmony")
}
if ($Version -and ($Version -ne $vTauri)) {
    Fail ("-Version $Version 与版本源 $vTauri 不一致（版本号唯一来源 = tauri.conf.json）")
}
$Version = $vTauri
Write-Output "VERSION-SYNC=PASS v=$Version (tauri=cargo=gradle=harmony)"

# ── ② 产物与哈希 ────────────────────────────────────────────────
if (-not $ArtifactPath) {
    $rel = Join-Path $root ("releases\v{0}\Jmail-{0}.exe" -f $Version)
    if (Test-Path $rel) {
        $ArtifactPath = $rel
    } elseif (Test-Path (Join-Path $root 'dist\windows\Jmail.exe')) {
        $ArtifactPath = Join-Path $root 'dist\windows\Jmail.exe'
        Write-Output "[WARN] releases/v$Version 归档缺失，回退用 dist\windows\Jmail.exe 的哈希（发布前须归档同名产物）"
    } else {
        Fail "找不到 v$Version 的 Windows 产物（releases\v$Version\Jmail-$Version.exe 与 dist\windows\Jmail.exe 均不存在）"
    }
}
$artifact = Get-Item $ArtifactPath
$sha = (Get-FileHash $artifact.FullName -Algorithm SHA256).Hash.ToLower()
Write-Output ("ARTIFACT={0} SIZE={1:N0} SHA256={2}" -f $artifact.FullName.Replace($root + '\', ''), $artifact.Length, $sha)

if (-not $Url) {
    $Url = "https://jmail.cn/downloads/Jmail-$Version.exe"
}
# 客户端白名单口径（core: updater/guard.rs url_allowed + download_name_allowed）
if (-not ($Url -match '^https://(jmail\.cn|www\.jmail\.cn|jmail\.vip|www\.jmail\.vip)/')) {
    Fail "url 不在客户端白名单主机内：$Url"
}
if (-not ($Url.ToLower().EndsWith('.exe'))) { Fail "url 必须以 .exe 结尾：$Url" }

if (-not $Notes) {
    $notesFile = Join-Path $root ("releases\v{0}\RELEASE-NOTES.md" -f $Version)
    if (-not (Test-Path $notesFile)) {
        $notesFile = Join-Path $root ("docs\changelog-v{0}.md" -f ($Version -replace '\.', ''))
    }
    if (Test-Path $notesFile) {
        $raw = Get-Content $notesFile -Raw -Encoding UTF8
        $Notes = ($raw -split "`r?`n" | Where-Object { $_.Trim() -ne '' -and -not $_.StartsWith('#') } | Select-Object -First 1)
        Write-Output "NOTES-FROM=$($notesFile.Replace($root + '\',''))"
    }
    if (-not $Notes) { $Notes = "v$Version 更新（详见官网 changelog）" }
}

$unsigned = [string]::IsNullOrWhiteSpace($Signature)
if ($unsigned) {
    Write-Output '[WARN] 未提供 signature：按纪律置空（绝不伪造），交付清单须写明「当前为未签名清单」'
}

# ── ③-0 只校验模式（-Check）：不写盘，逐字段比对"仓内清单 vs 版本源+产物"
#    用途：①入仓的 latest.json 必须是生成器产出物（防"手写值"混入）②CI/发布前一键复跑
if ($Check) {
    $chkPath = Join-Path $root 'website\update\latest.json'
    if (-not (Test-Path $chkPath)) { Fail "本地清单缺失：website\update\latest.json（先跑不带 -Check 的生成）" }
    $cur = Get-Content $chkPath -Raw -Encoding UTF8 | ConvertFrom-Json
    # 编码自检（2026-12-13 项目协调 要求）：防"内容编码"型乱码 / 双重编码，不靠人眼
    $encProblems = @()
    $rawBytes = [System.IO.File]::ReadAllBytes($chkPath)
    $utf8Strict = New-Object System.Text.UTF8Encoding($false, $true)
    try {
        $roundTrip = $utf8Strict.GetBytes($utf8Strict.GetString($rawBytes))
        if ($roundTrip.Length -ne $rawBytes.Length) { $encProblems += 'UTF-8 往返字节数不一致（疑似双重编码）' }
    } catch {
        $encProblems += '文件不是合法 UTF-8（存在非法字节序列）'
    }
    $moji = [char[]]@([char]0x00C3, [char]0x00C2, [char]0x00E7, [char]0x00E5, [char]0x00E9, [char]0x00E3)
    foreach ($fld in @('$comment', 'notes')) {
        $v = [string]$cur.PSObject.Properties[$fld].Value
        $hit = $v.IndexOfAny($moji)
        if ($hit -ge 0) { $encProblems += ("{0} 含 Latin-1 迹象字符（疑似乱码）：…{1}…" -f $fld, $v.Substring([Math]::Max(0,$hit-3), [Math]::Min(12, $v.Length-[Math]::Max(0,$hit-3)))) }
    }
    $problems = @()
    $problems += $encProblems
    if ([string]$cur.version -ne $Version) { $problems += ("version 期望 {0} 实际 {1}" -f $Version, $cur.version) }
    if ([string]$cur.sha256 -ne $sha) { $problems += ("sha256 期望 {0} 实际 {1}" -f $sha, $cur.sha256) }
    if ([string]$cur.url -ne $Url) { $problems += ("url 期望 {0} 实际 {1}" -f $Url, $cur.url) }
    if ([string]$cur.min_version -ne $MinVersion) { $problems += ("min_version 期望 {0} 实际 {1}" -f $MinVersion, $cur.min_version) }
    if ($unsigned -and -not [string]::IsNullOrEmpty([string]$cur.signature)) { $problems += '未提供签名但清单含 signature（疑似伪造）' }
    if (-not $unsigned -and [string]$cur.signature -ne $Signature) { $problems += 'signature 与本次期望不一致' }
    if (@($problems).Count -gt 0) {
        foreach ($p in $problems) { Write-Output "[FAIL] $p" }
        Write-Output 'LATEST-JSON-CHECK=FAIL'
        exit 1
    }
    Write-Output ("LATEST-JSON-CHECK=PASS version={0} sha256={1}… url={2}" -f $Version, $sha.Substring(0, 16), $Url)
    exit 0
}

# ── ③ 组装并写入（UTF-8 无 BOM）──────────────────────────────────
$comment = ("v{0} 由 scripts\gen-latest-json.ps1 从版本源生成（tauri.conf.json=cargo=gradle=harmony 四处一致）；" +
    "version/pub_date/url/sha256 均为本次实测值，sha256 取自 {1}（{2:N0} B）。" +
    "signature {3}。契约见 docs/09 §4.1 与 docs/04 §6.1。") -f $Version,
    $artifact.Name, $artifact.Length,
    $(if ($unsigned) { '为空（未签名清单，CI 签名链未接入）' } else { '由 CI minisign 签名' })

$manifest = [ordered]@{
    '$comment'   = $comment
    'version'    = $Version
    'pub_date'   = (Get-Date -Format 'yyyy-MM-dd')
    'notes'      = $Notes
    'min_version'= $MinVersion
    'url'        = $Url
    'sha256'     = $sha
    'signature'  = $(if ($unsigned) { '' } else { $Signature })
}

$outPath = Join-Path $root 'website\update\latest.json'
$json = $manifest | ConvertTo-Json -Depth 10
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
[System.IO.File]::WriteAllText($outPath, $json, $utf8NoBom)
Write-Output "WROTE=$($outPath.Replace($root + '\',''))"

# ── ④ 回读交叉校验（缺一即 FAIL）─────────────────────────────────
$back = Get-Content $outPath -Raw -Encoding UTF8 | ConvertFrom-Json
if ([string]$back.version -ne $Version) {
    Fail ("回读 version={0} ≠ 版本源 {1}（清单未追上 VERSION）" -f $back.version, $Version)
}
if ([string]$back.sha256 -ne $sha) {
    Fail ("回读 sha256 与产物不符：manifest={0} artifact={1}" -f $back.sha256, $sha)
}
if ([string]$back.url -ne $Url) { Fail "回读 url 不符：$($back.url)" }
if ($unsigned -and -not [string]::IsNullOrEmpty([string]$back.signature)) {
    Fail '未提供签名但清单里出现了 signature 值（疑似伪造）'
}

Write-Output "LATEST-VERSION=$($back.version)"
Write-Output "LATEST-SHA256=$($back.sha256)"
Write-Output "LATEST-URL=$($back.url)"
Write-Output ("LATEST-SIGNED={0}" -f $(if ($unsigned) { 'NO(未签名清单)' } else { 'YES' }))
Write-Output 'LATEST-JSON-RESULT=PASS'
