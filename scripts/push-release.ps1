# Jmail 发布推送脚本（docs/08 §4.2/§7.3-6、docs/04 §6.1、docs/09 §4.1）
# 生成 latest.json：{version, pub_date, notes, min_version, url, sha256, signature}
#   sha256   = 更新包 SHA-256（小写 hex）
#   signature = minisign Ed25519 对 [url+sha256+version+pub_date] 规范化串的签名
#   密钥不存在时：signature 置空 + 警告"需 CI 机密注入"，绝不伪造签名。
# 推送目录：website\update\（stable）/ website\update\beta\（beta）
# 兼容：Windows PowerShell 5.1 与 pwsh 7 双解释器（docs/08 §8）
param(
    [string]$ArtifactDir,    # 必填（脚本体内校验，保证 -Help 可先于参数绑定处理）
    [ValidateSet('stable', 'beta')][string]$Channel = 'stable',
    [string]$RepoRoot,
    [string]$MinVersion,     # 默认取当前 version（低于当前版即进入更新流程）
    [string]$Notes,          # 默认"版本 <ver> 发布"
    [string]$FileName,       # 默认取 ArtifactDir 下第一个 *.exe
    [switch]$DryRun,
    [switch]$SkipMatrix,     # 仅限本地排障：跳过功能矩阵静态断言（发布链不得使用）
    [switch]$Help
)

$ScriptRoot = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
if (-not $RepoRoot) { $RepoRoot = (Resolve-Path (Join-Path $ScriptRoot '..')).Path }

if ($Help) {
    Write-Host "用法：push-release.ps1 -ArtifactDir <产物目录> [-Channel stable|beta] [-RepoRoot <仓库根>] [-MinVersion x.y.z] [-Notes '说明'] [-FileName <exe 名>] [-DryRun] [-SkipMatrix] [-Help]"
    Write-Host "产物：website\update\[beta\]<version>\*.exe + website\update\[beta\]latest.json（含 minisign 签名或空 signature）。"
    Write-Host "门禁：生成 latest.json 前强制跑 scripts\verify-mobile-matrix.ps1（三端源码静态断言），失败即停。"
    exit 0
}

$ErrorActionPreference = 'Stop'

if (-not $ArtifactDir) {
    Write-Host "[错误] 缺少必填参数 -ArtifactDir。" -ForegroundColor Red
    Write-Host "用法：push-release.ps1 -ArtifactDir <产物目录> [-Channel stable|beta] [-Help]"
    exit 1
}

# ---------- 产物与版本 ----------
if (-not (Test-Path $ArtifactDir)) {
    Write-Host ("[错误] ArtifactDir 不存在：{0}" -f $ArtifactDir) -ForegroundColor Red
    exit 1
}

$confPath = Join-Path $RepoRoot 'windows\src-tauri\tauri.conf.json'
if (-not (Test-Path $confPath)) {
    Write-Host ("[错误] 版本号唯一来源缺失：{0}" -f $confPath) -ForegroundColor Red
    exit 1
}
$version = ([string]((Get-Content $confPath -Raw -Encoding UTF8 | ConvertFrom-Json).version)).Trim()
if (-not $version) {
    Write-Host "[错误] tauri.conf.json 未含 version 字段。" -ForegroundColor Red
    exit 1
}

$exePath = $null
if ($FileName) {
    $exePath = Join-Path $ArtifactDir $FileName
    if (-not (Test-Path $exePath)) {
        Write-Host ("[错误] 指定的更新包不存在：{0}" -f $exePath) -ForegroundColor Red
        exit 1
    }
} else {
    $exePath = Get-ChildItem $ArtifactDir -Filter *.exe | Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if ($exePath) { $exePath = $exePath.FullName }
    else {
        Write-Host ("[错误] ArtifactDir 下无 *.exe 更新包：{0}" -f $ArtifactDir) -ForegroundColor Red
        exit 1
    }
}
$exeName = Split-Path -Leaf $exePath

$sha256 = (Get-FileHash -Algorithm SHA256 -Path $exePath).Hash.ToLowerInvariant()

if (-not $MinVersion) { $MinVersion = $version }
if (-not $Notes)      { $Notes      = ("版本 {0} 发布" -f $version) }

# pub_date：UTC ISO8601 自拼（docs/08 §8-4）
$pubDate = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ss') + 'Z'

# url：docs/09 §4.1（stable：/update/<ver>/<file>；beta：/update/beta/<ver>/<file>）
if ($Channel -eq 'beta') {
    $url = ("https://jmail.cn/update/beta/{0}/{1}" -f $version, $exeName)
    $updateDir = Join-Path $RepoRoot ('website\update\beta')
} else {
    $url = ("https://jmail.cn/update/{0}/{1}" -f $version, $exeName)
    $updateDir = Join-Path $RepoRoot 'website\update'
}

# ---------- 发布前功能矩阵门禁（scripts/verify-mobile-matrix.ps1） ----------
# 2026-12-11 门禁真实化：矩阵脚本此前全仓无调用方，且 A06/C06/H11 三项被注释蒙过 →
# 发布链（docs/08 §7.3 第 4/6 步）在生成 latest.json 之前强制做三端静态断言，失败即停。
# 注：APK 产物体积/结构断言（P01~P03）需要 release APK 在当前工作区；Windows 发布作业
# 未构建 APK 时这三项显式 SKIP（不当 PASS），Android 侧由 ci-android.yml 与 release.yml
# 的 android 作业用同口径 shell 段硬拦截；因此此处**不加 -Strict**（否则无关 SKIP 会拦发布）。
if ($SkipMatrix) {
    Write-Host "[跳过] -SkipMatrix：未执行功能矩阵静态断言（仅限本地排障，发布链不得跳过）。" -ForegroundColor Yellow
} else {
    $matrixScript = Join-Path $ScriptRoot 'verify-mobile-matrix.ps1'
    if (-not (Test-Path $matrixScript)) {
        Write-Host ("[错误] 功能矩阵门禁脚本缺失：{0}" -f $matrixScript) -ForegroundColor Red
        exit 1
    }
    Write-Host ""
    Write-Host "=== 发布前功能矩阵静态断言（三端） ==="
    & $matrixScript -RepoRoot $RepoRoot -Scope all
    $matrixExit = $LASTEXITCODE
    if ($matrixExit -ne 0) {
        Write-Host ("[错误] 功能矩阵断言未通过（exit {0}）：停止发布，不生成 latest.json。" -f $matrixExit) -ForegroundColor Red
        exit 1
    }
    Write-Host "[门禁] 功能矩阵 PASS。"
}

# ---------- minisign 签名（密钥缺失则置空，绝不伪造） ----------
# UPDSIG-20261209 实测两陷阱（DEPLOY-UPDATE §7.4）：
#   ① minisign 0.11 默认输出**新格式**签名，客户端 minisign-verify 只认
#      **legacy Ed25519** → 必须 -l（不带 -l 首签必败）；
#   ② 0.11 无 MINISIGN_PASSWORD env 支持（实测 prompt 挂起）→ 口令经 stdin
#      管道喂入（GitHub Secrets 注入 MINISIGN_PASSWORD，日志自动打码）。
$canonical = ("{0}`n{1}`n{2}`n{3}" -f $url, $sha256, $version, $pubDate)
$signature = ''
$minisignExe = Get-Command minisign -ErrorAction SilentlyContinue
$secretKey = $env:MINISIGN_SECRET_KEY
$passphrase = $env:MINISIGN_PASSWORD

if ($minisignExe -and $secretKey -and $passphrase) {
    Write-Host "[签名] 检测到 minisign 与 MINISIGN_SECRET_KEY/MINISIGN_PASSWORD，执行 Ed25519 legacy 签名（-l）。"
    if ($DryRun) {
        Write-Host "[DryRun] 跳过实际签名。"
    } else {
        $tmp = Join-Path $env:TEMP ("jmail-push-" + [guid]::NewGuid().ToString('N'))
        New-Item -ItemType Directory -Force -Path $tmp | Out-Null
        $canonFile = Join-Path $tmp 'canonical.txt'
        $keyFile = Join-Path $tmp 'minisign.key'
        $sigFile = Join-Path $tmp 'canonical.txt.minisig'
        try {
            [System.IO.File]::WriteAllText($canonFile, $canonical, (New-Object System.Text.UTF8Encoding $false))
            [System.IO.File]::WriteAllText($keyFile, $secretKey, (New-Object System.Text.UTF8Encoding $false))
            $passphrase | & minisign -S -l -s $keyFile -m $canonFile -x $sigFile 2>&1 | Out-Null
            if ($LASTEXITCODE -eq 0 -and (Test-Path $sigFile)) {
                $signature = [System.IO.File]::ReadAllText($sigFile, [System.Text.Encoding]::UTF8).Trim() # R-20261214-004：minisign trusted comment 含原始 TAB，serde_json 严格解析必挂（0.8.4 客户端实证）；canonical 四字段不含 signature，转义不影响验签
                $signature = $signature -replace "`t", '\t'
                Write-Host "[签名] latest.json signature 已生成（legacy 格式）。"
            } else {
                Write-Host "[警告] minisign 签名失败（exit $LASTEXITCODE）：signature 置空，绝不伪造。" -ForegroundColor Yellow
            }
        } finally {
            if (Test-Path $tmp) { Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue }
        }
    }
} else {
    $missing = @(); if (-not $minisignExe) { $missing += 'minisign 命令' }; if (-not $secretKey) { $missing += 'MINISIGN_SECRET_KEY' }; if (-not $passphrase) { $missing += 'MINISIGN_PASSWORD' }
    Write-Host "[警告] $($missing -join ' / ') 缺失 → signature 置空（需 CI 机密注入，绝不伪造签名，docs/04 §6.2/D-20）。" -ForegroundColor Yellow
}

# ---------- latest.json ----------
# [ordered] 保证字段顺序（PS5.1 hashtable 无序）；显式 -Depth 10（docs/08 §8-3）
$latest = [ordered]@{
    version    = $version
    pub_date   = $pubDate
    notes      = $Notes
    min_version = $MinVersion
    url        = $url
    sha256     = $sha256
    signature  = $signature
}
$latestJson = ($latest | ConvertTo-Json -Depth 10) + "`n"

Write-Host ""
Write-Host "=== latest.json（Channel=$Channel） ==="
Write-Host $latestJson

if ($DryRun) {
    Write-Host ("[DryRun] 将写入：{0}；产物复制 → {1}\{2}\" -f (Join-Path $updateDir 'latest.json'), $updateDir, $version)
    exit 0
}

# ---------- 落盘：latest.json + 产物复制 ----------
New-Item -ItemType Directory -Force -Path $updateDir | Out-Null
$verDir = Join-Path $updateDir $version
New-Item -ItemType Directory -Force -Path $verDir | Out-Null

[System.IO.File]::WriteAllText((Join-Path $updateDir 'latest.json'), $latestJson, (New-Object System.Text.UTF8Encoding $true))
Copy-Item $exePath -Destination (Join-Path $verDir $exeName) -Force

Write-Host ("[完成] 已推送：{0}" -f (Join-Path $updateDir 'latest.json'))
Write-Host ("[完成] 产物：{0}" -f (Join-Path $verDir $exeName))
Write-Host "后续：website\ 为静态站源目录，随官网部署上线（docs/09 §2.3）；上公开渠道前 signature 必须为有效签名。"
exit 0
