# verify-remote-range.ps1 —— 发布硬序 W7 固化：16 路 Range GET + sha256 断言（演练缺口 G4，2026-12-23）
#
# 用途：清单切换前对线上产物做 16 路并发 Range GET 下载、拼装后复算 SHA256，
#       与期望哈希/字节数逐字节断言（0.8.23-干跑演练 §11 G4 固化产物）。
#       替代历版"手工/临时命令"，发布窗内直接照抄调用。
#
# 用法（PS5.1）：
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-remote-range.ps1 `
#     -Url https://jmail.cn/downloads/Jmail-0.8.22.exe `
#     -ExpectedSha256 67246692359afd1200e54b57d463d21842ed1188763c6bceeec71685861b9179 `
#     -ExpectedSize 21494272
#
# 退出码：0 = PASS（size + sha 全对）；1 = FAIL（任一断言不成立或下载失败）。
# 输出逐段：HEAD size 断言 → 16 段 Range 取回字节数 → 拼装总长 → SHA256 断言 → verdict。
param(
    [Parameter(Mandatory = $true)][string]$Url,
    [string]$ExpectedSha256 = '',
    [long]$ExpectedSize = 0,
    [int]$Parts = 16,
    [int]$TimeoutSec = 120
)

$ErrorActionPreference = 'Stop'
$ScriptRoot = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }

function Get-RemoteSize {
    param([string]$U)
    $req = [System.Net.HttpWebRequest]::Create($U)
    $req.Method = 'HEAD'
    $req.Timeout = $TimeoutSec * 1000
    $req.UserAgent = 'Jmail-Release-Gate/1.0 (verify-remote-range)'
    try {
        $resp = $req.GetResponse()
        $len = $resp.ContentLength
        $resp.Close()
        if ($len -gt 0) { return $len }
    } catch { }
    # 兜底：Range 0-0 取 Content-Range total
    $req2 = [System.Net.HttpWebRequest]::Create($U)
    $req2.Method = 'GET'
    $req2.Timeout = $TimeoutSec * 1000
    $req2.AddRange(0, 0)
    $req2.UserAgent = 'Jmail-Release-Gate/1.0 (verify-remote-range)'
    $resp2 = $req2.GetResponse()
    $cr = $resp2.Headers['Content-Range']
    $resp2.Close()
    if ($cr -match '/(\d+)\s*$') { return [long]$Matches[1] }
    throw "REMOTE-SIZE-UNKNOWN：HEAD 无 Content-Length 且 Content-Range 不可解析（url=$U）"
}

Write-Output ('=' * 92)
Write-Output ("REMOTE-RANGE-VERIFY：{0} 路 Range GET + SHA256 断言（W7 发布硬序）" -f $Parts)
Write-Output ("URL={0}" -f $Url)

$total = Get-RemoteSize -U $Url
Write-Output ("HEAD-SIZE={0}" -f $total)
if ($ExpectedSize -gt 0) {
    if ($total -eq $ExpectedSize) {
        Write-Output ("SIZE-ASSERT=PASS（remote {0} == expected {1}）" -f $total, $ExpectedSize)
    } else {
        Write-Output ("SIZE-ASSERT=FAIL（remote {0} != expected {1}）" -f $total, $ExpectedSize)
        Write-Output 'REMOTE-RANGE-VERIFY=FAIL'
        exit 1
    }
}

# ── 16 路 Range 切片 ──────────────────────────────────────────────────────────
$ranges = New-Object System.Collections.Generic.List[object]
$chunk = [math]::Floor($total / $Parts)
for ($i = 0; $i -lt $Parts; $i++) {
    $s = $i * $chunk
    $e = if ($i -eq $Parts - 1) { $total - 1 } else { ($s + $chunk - 1) }
    $ranges.Add(@{ Idx = $i; Start = [long]$s; End = [long]$e })
}

$fetchScript = {
    param($U, $Start, $End, $TimeoutSec)
    $req = [System.Net.HttpWebRequest]::Create($U)
    $req.Method = 'GET'
    $req.Timeout = $TimeoutSec * 1000
    $req.ReadWriteTimeout = $TimeoutSec * 1000
    $req.AddRange([long]$Start, [long]$End)
    $req.UserAgent = 'Jmail-Release-Gate/1.0 (verify-remote-range)'
    $resp = $req.GetResponse()
    $ms = New-Object System.IO.MemoryStream
    $stream = $resp.GetResponseStream()
    $buf = New-Object byte[] 65536
    while (($n = $stream.Read($buf, 0, $buf.Length)) -gt 0) { $ms.Write($buf, 0, $n) }
    $stream.Close(); $resp.Close()
    @{ Idx = $null; Len = $ms.Length; B64 = [Convert]::ToBase64String($ms.ToArray()) }
}

$pool = [runspacefactory]::CreateRunspacePool(1, $Parts)
$pool.Open()
$jobs = @()
foreach ($r in $ranges) {
    $ps = [powershell]::Create()
    $ps.RunspacePool = $pool
    [void]$ps.AddScript($fetchScript).AddParameter('U', $Url).AddParameter('Start', $r.Start).AddParameter('End', $r.End).AddParameter('TimeoutSec', $TimeoutSec)
    $jobs += @{ Ps = $ps; Handle = $ps.BeginInvoke(); Idx = $r.Idx; Start = $r.Start; End = $r.End }
}

$out = New-Object byte[] $total
$fail = $false
foreach ($j in $jobs) {
    $res = $j.Ps.EndInvoke($j.Handle)
    $j.Ps.Dispose()
    if ($null -eq $res -or $res.Len -ne ($j.End - $j.Start + 1)) {
        Write-Output ("PART[{0}] FAIL：期望 {1}B 实得 {2}B" -f $j.Idx, ($j.End - $j.Start + 1), ($(if ($res) { $res.Len } else { 0 })))
        $fail = $true
        continue
    }
    $bytes = [Convert]::FromBase64String($res.B64)
    [Array]::Copy($bytes, 0, $out, $j.Start, $bytes.Length)
    Write-Output ("PART[{0}] OK bytes=[{1}..{2}] len={3}" -f $j.Idx, $j.Start, $j.End, $res.Len)
}
$pool.Close()

if ($fail) {
    Write-Output 'REMOTE-RANGE-VERIFY=FAIL（存在未完整取回的分段，不拼装断言）'
    exit 1
}
Write-Output ("ALL-PARTS=OK（{0} 段全量取回，拼装总长 {1}B）" -f $Parts, $out.Length)

$sha = [System.Security.Cryptography.SHA256]::Create()
$actual = ([BitConverter]::ToString($sha.ComputeHash($out))).Replace('-', '').ToLower()
$sha.Dispose()
Write-Output ("ACTUAL-SHA256={0}" -f $actual)

if ($ExpectedSha256) {
    $exp = ($ExpectedSha256.Replace(' ', '')).ToLower()
    if ($actual -eq $exp) {
        Write-Output ("SHA-ASSERT=PASS（== expected {0}）" -f $exp)
        Write-Output 'REMOTE-RANGE-VERIFY=PASS'
        exit 0
    } else {
        Write-Output ("SHA-ASSERT=FAIL（!= expected {0}）" -f $exp)
        Write-Output 'REMOTE-RANGE-VERIFY=FAIL'
        exit 1
    }
} else {
    Write-Output 'SHA-ASSERT=SKIPPED（未提供 -ExpectedSha256，仅输出实测哈希）'
    Write-Output 'REMOTE-RANGE-VERIFY=PASS(size-only)'
    exit 0
}
