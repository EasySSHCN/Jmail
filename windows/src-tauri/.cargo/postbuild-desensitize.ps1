# M1-W41 产物脱敏 patch（postbuild）——exe 内嵌编译路径等长替换
#
# 背景：--remap-path-prefix 只作用于 rustc 发出的路径（panic Location/file!/调试信息）。
# 两类残留 rustc remap 覆盖不到，只能在本产物层等长替换：
#   1) openssl 静态库 C 编译期 buildinf 字符串（OPENSSLDIR/ENGINESDIR/MODULESDIR，
#      值 = target OUT_DIR 安装路径；openssl-src Windows 分支 --openssldir 参数硬编码，
#      无 env/配置覆盖点）；
#   2) tauri codegen 嵌入的 manifest_dir 字符串字面量（env!/build.rs 生成代码内的
#      字面量不属于 rustc 路径元数据）。
#
# 机制：把 60 字符前缀 `B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace`
# 等长替换为中性串（等长 ⇒ 所有文件偏移/重定位/RVA 不变，零结构风险）。
# 替换后必须复扫 ZhenAn=0、deepseek-harness=0（本脚本自校验，fail 即非零退出）。
#
# 用法：powershell -File postbuild-desensitize.ps1 -ExePath <exe 绝对路径>
# 出包链集成（tauri build 后、哈希/签名前调用一次）：见汇报与 .cargo\config.toml 注释。
#
# PS 5.1 兼容：无中文输出（免 BOM 强制）；$PSScriptRoot 不用于参数默认值。
param(
    [Parameter(Mandatory = $true)]
    [string]$ExePath
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path -LiteralPath $ExePath)) {
    Write-Output "PATCH_FAIL: exe not found: $ExePath"
    exit 2
}

# 60-char prefix, all sensitive hits start with it (verified on W41 first build).
$prefix = 'B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace'
# Equal-length neutral replacement (60 chars, printable, ASCII only).
$replacement = 'C:\jmail-build-host\REDACTED-LOCAL-PATH-PADDING-XXXXXXXXXXXX'
if ($prefix.Length -ne $replacement.Length) {
    Write-Output ("PATCH_FAIL: length mismatch {0} vs {1}" -f $prefix.Length, $replacement.Length)
    exit 2
}

$bytes = [System.IO.File]::ReadAllBytes($ExePath)
$preLen = $prefix.Length

# Build needle byte array (ASCII).
$needle = New-Object byte[] $preLen
for ($i = 0; $i -lt $preLen; $i++) { $needle[$i] = [byte][char]$prefix[$i] }
$rple = New-Object byte[] $preLen
for ($i = 0; $i -lt $preLen; $i++) { $rple[$i] = [byte][char]$replacement[$i] }

# Scan + replace all occurrences (single pass).
$hits = 0
$n = $bytes.Length
for ($pos = 0; $pos -le $n - $preLen; $pos++) {
    $match = $true
    for ($j = 0; $j -lt $preLen; $j++) {
        if ($bytes[$pos + $j] -ne $needle[$j]) { $match = $false; break }
    }
    if ($match) {
        for ($j = 0; $j -lt $preLen; $j++) { $bytes[$pos + $j] = $rple[$j] }
        $hits++
        $pos += $preLen - 1
    }
}

if ($hits -gt 0) {
    [System.IO.File]::WriteAllBytes($ExePath, $bytes)
}
Write-Output ("PATCH_OK: replaced prefix hits = {0}" -f $hits)

# Self-check: rescan sensitive substrings must be zero.
$checkBytes = [System.IO.File]::ReadAllBytes($ExePath)
function Test-Absent([byte[]]$data, [string]$word) {
    $w = [System.Text.Encoding]::ASCII.GetBytes($word)
    for ($pos = 0; $pos -le $data.Length - $w.Length; $pos++) {
        $match = $true
        for ($j = 0; $j -lt $w.Length; $j++) {
            if ($data[$pos + $j] -ne $w[$j]) { $match = $false; break }
        }
        if ($match) { return $false }
    }
    return $true
}
$okZ = Test-Absent $checkBytes 'ZhenAn'
$okD = Test-Absent $checkBytes 'deepseek-harness'
Write-Output ("CHECK: ZhenAn absent = {0}; deepseek-harness absent = {1}" -f $okZ, $okD)
if (-not ($okZ -and $okD)) {
    Write-Output "PATCH_FAIL: sensitive strings remain after patch"
    exit 1
}
Write-Output "PATCH_PASS"
exit 0
