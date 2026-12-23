# verify-tokens-sync.ps1 —— tokens 单一来源一致性门禁（§3.5 / ③tokens 单一来源）
#
# 口径：design/tokens.json = 唯一权威。三端消费方式：
#   Windows  windows/src/src/tokens.ts           → 运行时 import JSON（真单一来源，无抄录，不参与比对）
#   Android  android/.../theme/Tokens.kt          → 手工抄录（val LightBg = Color(0xFFF5F7FA)）
#   Harmony  harmony/.../element/color.json       → 手工抄录（{name:"c_bg", value:"#F5F7FA"}）
#           dark 目录同结构（dark 主题）
#
# 判据：color.light / color.dark 的每个键，两端抄录值必须与 JSON **完全一致**（大小写归一后比）。
# 机读标记：TOKENS-SYNC=PASS|FAIL ；明细行 TOKENS-DIFF 端/主题/键/期望/实际。
#
# 用法：powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-tokens-sync.ps1
# 退出码：0 一致；1 存在差异（CI/推前门禁据此阻断）；2 输入缺失

$ErrorActionPreference = 'Stop'
$ScriptRoot = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
$RepoRoot = (Resolve-Path (Join-Path $ScriptRoot '..')).Path

$TokensPath = Join-Path $RepoRoot 'design\tokens.json'
$AndroidPath = Join-Path $RepoRoot 'android\app\src\main\kotlin\com\jmail\app\ui\theme\Tokens.kt'
$HarmonyLight = Join-Path $RepoRoot 'harmony\entry\src\main\resources\base\element\color.json'
$HarmonyDark = Join-Path $RepoRoot 'harmony\entry\src\main\resources\dark\element\color.json'

foreach ($p in @($TokensPath, $AndroidPath, $HarmonyLight)) {
    if (-not (Test-Path $p)) {
        Write-Output ("TOKENS-SYNC=FAIL reason=missing-input path={0}" -f $p)
        exit 2
    }
}

$tokens = [System.IO.File]::ReadAllText($TokensPath, (New-Object System.Text.UTF8Encoding($false))) | ConvertFrom-Json
$diffs = @()

# ── Android：val LightBg = Color(0xFFF5F7FA) ──
$androidText = [System.IO.File]::ReadAllText($AndroidPath, (New-Object System.Text.UTF8Encoding($false)))
$android = @{}
foreach ($m in [regex]::Matches($androidText, 'val\s+(Light|Dark)([A-Za-z0-9]+)\s*=\s*Color\(0x([0-9A-Fa-f]{8})\)')) {
    $theme = $m.Groups[1].Value.ToLower()
    $k = $m.Groups[2].Value
    $k = $k.Substring(0, 1).ToLower() + $k.Substring(1)
    $hex = '#' + $m.Groups[3].Value.Substring(2).ToUpper()
    $android["$theme/$k"] = $hex
}

# ── Harmony：{name:"c_bg", value:"#F5F7FA"}（camel → c_snake）──
function Read-Harmony($path) {
    $map = @{}
    if (-not (Test-Path $path)) { return $map }
    $json = [System.IO.File]::ReadAllText($path, (New-Object System.Text.UTF8Encoding($false))) | ConvertFrom-Json
    foreach ($it in $json.color) {
        if ($it.name -and $it.value) { $map[[string]$it.name] = ([string]$it.value).ToUpper() }
    }
    return $map
}
function ConvertTo-HarmonyKey([string]$key) {
    'c_' + ([regex]::Replace($key, '([A-Z])', { param($m) '_' + $m.Groups[1].Value.ToLower() }))
}
$hl = Read-Harmony $HarmonyLight
$hd = Read-Harmony $HarmonyDark

foreach ($theme in @('light', 'dark')) {
    $section = $tokens.color.$theme
    foreach ($prop in $section.PSObject.Properties) {
        $key = $prop.Name
        $want = ([string]$prop.Value).ToUpper()
        # Android
        $got = $android["$theme/$key"]
        if ($null -eq $got) {
            $diffs += "TOKENS-DIFF android/$theme/$key want=$want got=MISSING"
        } elseif ($got -ne $want) {
            $diffs += "TOKENS-DIFF android/$theme/$key want=$want got=$got"
        }
        # Harmony
        $hmap = if ($theme -eq 'light') { $hl } else { $hd }
        $hkey = ConvertTo-HarmonyKey $key
        $hgot = $hmap[$hkey]
        if ($null -eq $hgot) {
            $diffs += "TOKENS-DIFF harmony/$theme/$key want=$want got=MISSING($hkey)"
        } elseif ($hgot -ne $want) {
            $diffs += "TOKENS-DIFF harmony/$theme/$key want=$want got=$hgot"
        }
    }
}

foreach ($d in $diffs) { Write-Output $d }
Write-Output ("TOKENS-SYNC-STATS android={0} harmonyLight={1} harmonyDark={2} diffs={3}" -f $android.Count, $hl.Count, $hd.Count, $diffs.Count)
if ($diffs.Count -eq 0) {
    Write-Output 'TOKENS-SYNC=PASS'
    exit 0
}
Write-Output 'TOKENS-SYNC=FAIL'
exit 1
