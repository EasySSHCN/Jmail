<#
.SYNOPSIS
  R-20261218-008④ 杀软误报静态自检清单（对 exe 只读静态检查，不运行被测件）。
.DESCRIPTION
  对指定 Windows exe 做发布前"易触发杀软误报特征"静态体检，输出清单报告（控制台 + 可选 -ReportPath JSON）。
  检查维度（对应 R-20261218-008 治理项 b）：
    1) 数字签名状态（无签名 = 360 类杀软误报主要放大器）
    2) 版本资源一致性（ProductName/CompanyName/FileDescription 与品牌口径）
    3) 加壳/打包痕迹（非常见节名、高熵节）
    4) 敏感 API 导入面（进程/注入/防调试类导入表提示）
    5) 可疑字符串（自更新/脚本执行/注册表运行键等提示）
  约束：只读（Get-AuthenticodeSignature / 二进制字节扫描），不启动被测 exe；PS 5.1 兼容。
.PARAMETER ExePath
  被检 exe 路径（默认脚本体内解析 releases 下最新版本件；不依赖 $PSScriptRoot 作参数默认值）。
.PARAMETER ReportPath
  JSON 报告输出路径（可选）。
.EXAMPLE
  .\scripts\av-fp-checklist.ps1 -ExePath releases\v0.8.21\Jmail-0.8.21.exe
#>
param(
    [string]$ExePath = "",
    [string]$ReportPath = ""
)

# PS5.1：脚本体内解析默认值（不允许 $PSScriptRoot 用在参数默认值）
if ([string]::IsNullOrWhiteSpace($ExePath)) {
    $root = Split-Path -Parent $PSScriptRoot
    $cand = Get-ChildItem -Path (Join-Path $root 'releases') -Recurse -Filter 'Jmail-*.exe' -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if ($null -eq $cand) { Write-Output "AVCHECK-RESULT: FAIL reason=no-exe-found"; exit 2 }
    $ExePath = $cand.FullName
}

if (-not (Test-Path -LiteralPath $ExePath)) {
    Write-Output "AVCHECK-RESULT: FAIL reason=exe-not-found path=$ExePath"; exit 2
}

$exe = (Resolve-Path -LiteralPath $ExePath).Path
$item = Get-Item -LiteralPath $exe
$bytes = [System.IO.File]::ReadAllBytes($exe)
$ascii = [System.Text.Encoding]::ASCII.GetString($bytes)
$uni   = [System.Text.Encoding]::Unicode.GetString($bytes)

$findings = New-Object System.Collections.Generic.List[object]

function Add-Finding([string]$Check, [string]$Status, [string]$Detail) {
    $script:findings.Add([pscustomobject]@{ check = $Check; status = $Status; detail = $Detail })
}

# ── 1) 数字签名 ─────────────────────────────────────────────
$sig = Get-AuthenticodeSignature -LiteralPath $exe
$signed = ($sig.Status -eq 'Valid')
$detail = "Status=$($sig.Status)"
if (-not $signed) {
    if ($sig.Status -eq 'NotSigned') {
        $detail = 'NotSigned（未签名。R-20261218-008 治理项 a：证书到位前为已知现状；360 对无签名 exe 误报率最高，发布说明须带"允许/加入信任区"指引）'
        Add-Finding '数字签名' 'WARN-KNOWN' $detail
    } else {
        Add-Finding '数字签名' 'FAIL' $detail
    }
} else {
    Add-Finding '数字签名' 'PASS' $detail
}

# ── 2) 版本资源一致性 ───────────────────────────────────────
$vi = $item.VersionInfo
$prodOk  = ($vi.ProductName  -eq 'Jmail')
$compOk  = (($vi.CompanyName -eq 'Jmail') -or ($vi.CompanyName -eq 'jmail.cn'))
$descOk  = ($vi.FileDescription -like '*Jmail*')
$ver     = $vi.FileVersion
if ($prodOk -and $compOk -and $descOk) {
    Add-Finding '版本资源一致性' 'PASS' "ProductName=$($vi.ProductName) CompanyName=$($vi.CompanyName) FileDescription=$($vi.FileDescription) FileVersion=$ver"
} else {
    Add-Finding '版本资源一致性' 'WARN' "ProductName=$($vi.ProductName) CompanyName=$($vi.CompanyName) FileDescription=$($vi.FileDescription) FileVersion=$ver（预期 ProductName=Jmail / CompanyName=Jmail|jmail.cn / FileDescription 含 Jmail；不一致会放大无签名的可疑度）"
}

# ── 3) 加壳痕迹：PE 节名 ────────────────────────────────────
# 极简 PE 解析：DOS e_lfanew → COFF → OptionalHeader → 节表
$commonSections = @('.text','.data','.rdata','.bss','.idata','.edata','.reloc','.rsrc','.tls','.debug','.pdata','.didat','.geh')
$peOff = [BitConverter]::ToInt32($bytes, 0x3C)
$sectionNames = @()
try {
    $numSections = [BitConverter]::ToUInt16($bytes, $peOff + 6)
    $optSize     = [BitConverter]::ToUInt16($bytes, $peOff + 20)
    $sectOff     = $peOff + 24 + $optSize
    for ($i = 0; $i -lt $numSections; $i++) {
        $o = $sectOff + $i * 40
        $raw = $bytes[$o..($o + 7)]
        $name = ([System.Text.Encoding]::ASCII.GetString($raw)).Trim([char]0)
        $sectionNames += $name
    }
} catch {
    Add-Finding '加壳痕迹(节名)' 'UNKNOWN' "PE 节表解析失败: $($_.Exception.Message)"
}
if ($sectionNames.Count -gt 0) {
    $odd = @($sectionNames | Where-Object { $commonSections -notcontains $_ })
    $s = $sectionNames -join ','
    if ($odd.Count -eq 0) {
        Add-Finding '加壳痕迹(节名)' 'PASS' "全部常规节: $s"
    } else {
        # Rust/Tauri 常见非常规节：.rustret / .pdata 变体 / .bss 等；.upx/.aspack/.themida 才是典型壳
        $packerHints = @('.upx','.aspack','.themida','.vmp','.petite','.nsp','.mew')
        $hit = @($odd | Where-Object { $n = $_.ToLowerInvariant(); $packerHints | Where-Object { $n.StartsWith($_) } })
        if ($hit.Count -gt 0) {
            Add-Finding '加壳痕迹(节名)' 'FAIL' "典型壳特征节命中: $($hit -join ',')"
        } else {
            Add-Finding '加壳痕迹(节名)' 'PASS' "非常规节（编译器特征，非壳）: $($odd -join ',')；全部节: $s"
        }
    }
}

# 高熵节启发（阈值 7.2，块 4KB，只对前 2MB 每节抽样）
$highEntropy = ''
try {
    $numSections = [BitConverter]::ToUInt16($bytes, $peOff + 6)
    $optSize     = [BitConverter]::ToUInt16($bytes, $peOff + 20)
    $sectOff     = $peOff + 24 + $optSize
    for ($i = 0; $i -lt $numSections; $i++) {
        $o = $sectOff + $i * 40
        $name = ([System.Text.Encoding]::ASCII.GetString($bytes[$o..($o+7)])).Trim([char]0)
        $vsz  = [BitConverter]::ToUInt32($bytes, $o + 8)
        if ($vsz -lt 4096) { continue }
        # raw data pointer/size
        $rptr = [BitConverter]::ToUInt32($bytes, $o + 20)
        $rsz  = [BitConverter]::ToUInt32($bytes, $o + 16)
        $take = [Math]::Min([Math]::Min($rsz, 262144), 1048576)
        if ($take -lt 4096 -or $rptr + $take -gt $bytes.Length) { continue }
        $freq = @{}
        for ($p = $rptr; $p -lt $rptr + $take; $p += 1) {
            $b = $bytes[$p]
            $freq[$b] = [int]$freq[$b] + 1
        }
        $n = $take
        $H = 0.0
        foreach ($v in $freq.Values) {
            $p2 = $v / $n
            $H -= $p2 * [Math]::Log($p2, 2)
        }
        if ($H -ge 7.2) { $highEntropy += "$name($([math]::Round($H,2))) " }
    }
} catch { }
if ([string]::IsNullOrWhiteSpace($highEntropy)) {
    Add-Finding '加壳痕迹(熵)' 'PASS' '无 ≥7.2 高熵节（无压缩/加密壳启发命中）'
} else {
    Add-Finding '加壳痕迹(熵)' 'WARN' "高熵节: $($highEntropy.Trim())（高熵可能是壳/加密资源；与节名维度交叉判断）"
}

# ── 4) 敏感 API 导入提示 ───────────────────────────────────
# 导入表全文匹配（节内 IAT 名以 ASCII 存在；宽匹配即可覆盖提示面，误报由人工判定栏兜底）
$apiGroups = [ordered]@{
    '进程注入/远程线程' = @('WriteProcessMemory','CreateRemoteThread','NtWriteVirtualMemory','RtlCreateUserThread','QueueUserAPC')
    '防调试'            = @('IsDebuggerPresent','CheckRemoteDebuggerPresent','NtQueryInformationProcess','OutputDebugStringW')
    '进程枚举/快照'     = @('CreateToolhelp32Snapshot','Process32FirstW','Process32NextW','EnumProcesses')
    '键盘/钩子'         = @('SetWindowsHookExW','GetAsyncKeyState','GetKeyboardState')
    '脚本/命令执行'     = @('WinExec','ShellExecuteW','CreateProcessW','system')
}
$importHits = New-Object System.Collections.Generic.List[string]
foreach ($g in $apiGroups.Keys) {
    foreach ($api in $apiGroups[$g]) {
        if ($ascii.Contains($api)) { $importHits.Add("$g/$api") }
    }
}
# Tauri/Rust 客户端常见合理命中说明
if ($importHits.Count -eq 0) {
    Add-Finding '敏感API导入面' 'PASS' '0 命中（无注入/防调试/进程枚举/钩子类导入提示）'
} else {
    Add-Finding '敏感API导入面' 'REVIEW' "命中: $($importHits -join '; ')（更新器 CreateProcessW/ShellExecuteW 属升级替换合理面；IsDebuggerPresent 类若命中需在发布评审说明）"
}

# ── 5) 可疑字符串提示 ───────────────────────────────────────
$suspStrings = [ordered]@{
    '注册表运行键' = @('Software\Microsoft\Windows\CurrentVersion\Run')
    '计划任务持久化' = @('schtasks /create','schtasks.exe /create')
    '服务安装' = @('sc create ')
    '批处理自替换' = @('jmail.old.exe','Jmail-Upgrade-Fix.cmd')
}
$suspHits = New-Object System.Collections.Generic.List[string]
foreach ($g in $suspStrings.Keys) {
    foreach ($s in $suspStrings[$g]) {
        if ($ascii.Contains($s) -or $uni.Contains($s)) { $suspHits.Add("$g/$s") }
    }
}
if ($suspHits.Count -eq 0) {
    Add-Finding '可疑字符串' 'PASS' '0 命中（无运行键/计划任务/服务安装类持久化字符串提示）'
} else {
    Add-Finding '可疑字符串' 'REVIEW' "命中: $($suspHits -join '; ')（更新链路 jmail.old.exe/救生包为已知合理面，须在发布评审逐条确认归属）"
}

# ── 汇总 ────────────────────────────────────────────────────
$pass = @($findings | Where-Object { $_.status -eq 'PASS' }).Count
$warn = @($findings | Where-Object { $_.status -like 'WARN*' }).Count
$rev  = @($findings | Where-Object { $_.status -eq 'REVIEW' }).Count
$fail = @($findings | Where-Object { $_.status -eq 'FAIL' }).Count

Write-Output "AVCHECK-EXE: $exe"
Write-Output ("AVCHECK-SIZE: {0} bytes  SHA256: {1}" -f $item.Length, [BitConverter]::ToString([System.Security.Cryptography.SHA256]::Create().ComputeHash($bytes)).Replace('-','').ToLower())
foreach ($f in $findings) {
    Write-Output ("  [{0}] {1}: {2}" -f $f.status, $f.check, $f.detail)
}
Write-Output ("AVCHECK-RESULT: PASS={0} WARN={1} REVIEW={2} FAIL={3}" -f $pass, $warn, $rev, $fail)

if (-not [string]::IsNullOrWhiteSpace($ReportPath)) {
    $report = [ordered]@{
        exe = $exe; size = $item.Length
        sha256 = [BitConverter]::ToString([System.Security.Cryptography.SHA256]::Create().ComputeHash($bytes)).Replace('-','').ToLower()
        generatedAt = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
        summary = @{ pass = $pass; warn = $warn; review = $rev; fail = $fail }
        findings = $findings
    }
    $report | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $ReportPath -Encoding UTF8
    Write-Output "AVCHECK-REPORT: $ReportPath"
}

if ($fail -gt 0) { exit 1 } else { exit 0 }
