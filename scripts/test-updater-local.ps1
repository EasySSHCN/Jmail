#Requires -Version 5.1
<#
.SYNOPSIS
    Jmail 在线升级本地链路验证：本地 HTTP 服务模拟 https://jmail.cn/update/ 路径结构，
    配合 JMAIL_UPDATE_URL 完成客户端「检查→横幅→（可选）下载校验」全链实测。

.DESCRIPTION
    ① 启动本地 HTTP 静态服务（优先 python -m http.server，无 python 时 fallback node 零依赖脚本），
       serve website/ 作为站点根 → http://127.0.0.1:<Port>/update/latest.json 即为本地清单端点；
    ② 输出 JMAIL_UPDATE_URL 设置说明（会话级 $env: 推荐 / setx 持久化需测完清理）；
    ③ 输出验证清单（启动 Jmail → 设置页检查更新 → 版本比较结果预期）。
    变体模式（-TestHigherVersion / -FullChain）在 %TEMP% 生成 serve 根，website/ 本体零改动
    （latest.json 为 CI 签名管辖文件，禁手改——变体副本仅用于版本比较验证，禁部署）。

.PARAMETER Port
    本地服务端口，默认 8099。占用时换端口重跑。

.PARAMETER Stop
    停止本脚本启动的后台服务（按 %TEMP%\jmail-update-server.pid）。

.PARAMETER TestHigherVersion
    生成 version=0.2.0 变体清单（%TEMP% 隔离）验证升级横幅显示；url 保持指向 jmail.cn
    （只验证横幅与「立即升级」按钮出现，不点升级）。

.PARAMETER FullChain
    完整链路（隐含 TestHigherVersion）：变体 url 指向本地服务 + 拷贝 releases/v0.1.1/Jmail.exe
    为 0.2.0 包体 → 可实测下载 + SHA256 校验。注意：变体 signature 为空（签名动作只在 CI），
    客户端按「无签名即拒绝」中止替换——这是本地模拟的预期验证边界，日志应出现验签失败节点。

.PARAMETER DurationSeconds
    大于 0 时前台冒烟：启动服务运行 N 秒后自动停止（0 = 后台常驻，-Stop 手动停）。

.EXAMPLE
    .\test-updater-local.ps1                      # 后台起服务（serve 真实 latest.json）
    $env:JMAIL_UPDATE_URL='http://127.0.0.1:8099/update/latest.json'
    & '..\releases\v0.1.1\Jmail.exe'              # → 设置·检查更新 应显示「已是最新」
    .\test-updater-local.ps1 -Stop

.EXAMPLE
    .\test-updater-local.ps1 -FullChain -Port 8100   # 0.2.0 变体 + 本地包完整链路
#>
[CmdletBinding()]
param(
    [int]$Port = 8099,
    [switch]$Stop,
    [switch]$TestHigherVersion,
    [switch]$FullChain,
    [int]$DurationSeconds = 0
)

$ErrorActionPreference = 'Stop'

$scriptDir = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
$siteDir = (Resolve-Path -LiteralPath (Join-Path $scriptDir '..\website')).Path
$latestLocal = Join-Path $siteDir 'update\latest.json'
if (-not (Test-Path -LiteralPath $latestLocal)) { throw "latest.json 缺失：$latestLocal" }
$releaseExe = Join-Path $scriptDir '..\releases\v0.1.1\Jmail.exe'
$pidFile = Join-Path $env:TEMP 'jmail-update-server.pid'
$updateUrl = "http://127.0.0.1:$Port/update/latest.json"

# ---------- -Stop ----------
if ($Stop) {
    if (Test-Path -LiteralPath $pidFile) {
        $oldPid = Get-Content -LiteralPath $pidFile -Raw
        try { Stop-Process -Id ([int]$oldPid) -Force -ErrorAction Stop; Write-Host "已停止本地服务（PID $oldPid）" -ForegroundColor Green }
        catch { Write-Host "进程 $oldPid 已不存在（服务此前已退出）" }
        Remove-Item -LiteralPath $pidFile -Force -ErrorAction SilentlyContinue
    } else {
        Write-Host '未找到 PID 文件——服务可能未由本脚本启动或已停止。'
    }
    return
}

# ---------- serve 根决定（变体在 %TEMP% 隔离，website/ 本体零改动）----------
$serveRoot = $siteDir
$modeLabel = '真实清单（version=0.1.1）'
if ($FullChain -or $TestHigherVersion) {
    if (-not (Test-Path -LiteralPath $releaseExe)) {
        throw "FullChain 需要 releases/v0.1.1/Jmail.exe，未找到：$releaseExe"
    }
    $serveRoot = Join-Path $env:TEMP ("jmail-update-test-$Port")
    if (Test-Path -LiteralPath $serveRoot) { Remove-Item -LiteralPath $serveRoot -Recurse -Force }
    New-Item -ItemType Directory -Path (Join-Path $serveRoot 'update\0.1.1') -Force | Out-Null

    # 变体清单：基于真实 latest.json 改 version/notes[/url]；signature 保持空（本地无 minisign 环境）
    $base = Get-Content -LiteralPath $latestLocal -Raw -Encoding UTF8 | ConvertFrom-Json
    $base.version = '0.2.0'
    $base.notes = '[本地测试变体] 模拟发现新版本横幅——仅存于 %TEMP%，禁部署禁提交。'
    if ($FullChain) {
        $base.url = "http://127.0.0.1:$Port/update/0.1.1/Jmail-0.2.0.exe"
        Copy-Item -LiteralPath $releaseExe -Destination (Join-Path $serveRoot 'update\0.1.1\Jmail-0.2.0.exe') -Force
        $modeLabel = '完整链路变体（0.2.0 + 本地包；signature 空 → 替换步预期被无签名拒绝）'
    } else {
        $modeLabel = '高版本变体（0.2.0，url 保留 jmail.cn；只验证横幅）'
    }
    $json = $base | ConvertTo-Json -Depth 10
    $utf8NoBom = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllText((Join-Path $serveRoot 'update\latest.json'), $json, $utf8NoBom)
    Write-Host "变体清单：$(Join-Path $serveRoot 'update\latest.json')（CI 签名管辖文件本体未动）"
}

# ---------- 服务启动（python → node 兜底；HttpListener 需管理员 ACL，不采用）----------
$existing = $null
if (Test-Path -LiteralPath $pidFile) {
    $existing = Get-Content -LiteralPath $pidFile -Raw
    if ($existing -and (Get-Process -Id ([int]$existing) -ErrorAction SilentlyContinue)) {
        Write-Host "本地服务已在运行（PID $existing，端口可能占用）——先 -Stop 再重跑，或换 -Port。" -ForegroundColor Yellow
        return
    }
}

$proc = $null
$py = Get-Command python -ErrorAction SilentlyContinue
$pyLauncher = Get-Command py -ErrorAction SilentlyContinue
$node = Get-Command node -ErrorAction SilentlyContinue

if ($py) {
    $proc = Start-Process -FilePath $py.Source -WindowStyle Hidden -PassThru `
        -ArgumentList '-m', 'http.server', "$Port", '--bind', '127.0.0.1', '--directory', "`"$serveRoot`""
    $serverKind = 'python -m http.server'
} elseif ($pyLauncher) {
    $proc = Start-Process -FilePath $pyLauncher.Source -WindowStyle Hidden -PassThru `
        -ArgumentList '-3', '-m', 'http.server', "$Port", '--bind', '127.0.0.1', '--directory', "`"$serveRoot`""
    $serverKind = 'py -3 -m http.server'
} elseif ($node) {
    # node 零依赖静态服务（脚本无凭据可落盘 %TEMP%）
    $srvJs = Join-Path $env:TEMP 'jmail-local-update-server.js'
    @'
const http=require('http'),fs=require('fs'),path=require('path');
const root=path.resolve(process.argv[2]),port=Number(process.argv[3]);
const types={'.json':'application/json','.html':'text/html','.css':'text/css','.js':'text/javascript','.png':'image/png','.xml':'application/xml','.txt':'text/plain','.ico':'image/x-icon'};
http.createServer((req,res)=>{
  let p=decodeURIComponent(req.url.split('?')[0]);
  if(p.endsWith('/'))p+='index.html';
  const f=path.resolve(root,'.'+p);
  if(!f.startsWith(root)){res.writeHead(403);return res.end('forbidden');}
  fs.readFile(f,(e,d)=>{
    if(e){res.writeHead(404);return res.end('not found');}
    res.writeHead(200,{'Content-Type':types[path.extname(f).toLowerCase()]||'application/octet-stream'});
    res.end(d);
  });
}).listen(port,'127.0.0.1',()=>console.log('serving '+root+' at http://127.0.0.1:'+port));
'@ | Out-File -LiteralPath $srvJs -Encoding utf8   # PS5.1 utf8 带 BOM；node 对 BOM 的 .js 完全兼容
    $proc = Start-Process -FilePath $node.Source -WindowStyle Hidden -PassThru `
        -ArgumentList "`"$srvJs`"", "`"$serveRoot`"", "$Port"
    $serverKind = 'node 零依赖静态服务'
} else {
    throw 'python 与 node 均不可用：请安装 Python 3.7+ 或 Node.js，或用管理员会话跑 HttpListener 方案（本脚本未内置）。'
}

Set-Content -LiteralPath $pidFile -Value $proc.Id -Encoding ascii

# ---------- 就绪探测 ----------
$ready = $false
for ($i = 0; $i -lt 12; $i++) {
    Start-Sleep -Milliseconds 500
    try {
        $resp = Invoke-WebRequest -Uri $updateUrl -UseBasicParsing -TimeoutSec 3
        if ($resp.StatusCode -eq 200) { $ready = $true; break }
    } catch { }
}
if (-not $ready) {
    Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $pidFile -Force -ErrorAction SilentlyContinue
    throw "本地服务就绪探测失败（$updateUrl 12×500ms 不通）——端口被占用或服务启动失败，换 -Port 重试。"
}
$seen = (Invoke-WebRequest -Uri $updateUrl -UseBasicParsing).Content
$seenVer = ($seen | ConvertFrom-Json).version

Write-Host ''
Write-Host '=== 本地升级链路服务已就绪 ===' -ForegroundColor Green
Write-Host "  服务：$serverKind（PID $($proc.Id)，serve 根 $serveRoot）"
Write-Host "  模式：$modeLabel"
Write-Host "  端点：$updateUrl  ← 远端清单 version=$seenVer"
Write-Host ''
Write-Host '=== JMAIL_UPDATE_URL 设置说明 ===' -ForegroundColor Cyan
Write-Host '  会话级（推荐，测完即弃——同一 PowerShell 会话内执行后再启动 Jmail）：'
Write-Host "    `$env:JMAIL_UPDATE_URL = '$updateUrl'"
Write-Host '  用户级持久化（测完必须清理，防残留影响后续真实验证）：'
Write-Host "    setx JMAIL_UPDATE_URL '$updateUrl'"
Write-Host '    清理：setx JMAIL_UPDATE_URL ""'
Write-Host '  Jmail 启动示例：& ''<Jmail.exe 路径>''（如 ..\releases\v0.1.1\Jmail.exe 或 windows\src-tauri\target\release\Jmail.exe）'
Write-Host ''
Write-Host '=== 验证清单（对照执行）===' -ForegroundColor Cyan
if (-not ($FullChain -or $TestHigherVersion)) {
    Write-Host '  [V1]「已是最新」：本模式 serve version=0.1.1 + 客户端 0.1.1 → 设置页「检查更新」应显示「已是最新」。'
} else {
    Write-Host '  [V0] 基线回归：先以真实清单模式（无变体开关）复跑确认「已是最新」，再切变体验证横幅。'
}
if ($FullChain -or $TestHigherVersion) {
    Write-Host '  [V2] 升级横幅：重启 Jmail → 启动 3s 自动探测应弹横幅「发现新版本 0.2.0」+「立即升级」按钮。'
}
if ($FullChain) {
    Write-Host '  [V3] 完整链路（预期边界）：点「立即升级」→ 下载本地包 → SHA256 通过（ec112e3c…）→ signature 空 →'
    Write-Host '       客户端按「无签名即拒绝」中止替换 = 预期失败（签名动作只在 CI，DEPLOY-UPDATE.md §3）。'
    Write-Host '       日志（cfgDir/update.log）应出现验签失败节点；UI 报错文案可读且按钮复位可重试。'
}
Write-Host '  [T] 服务停止：.\test-updater-local.ps1 -Stop（或本次 DurationSeconds 冒烟自动停）。'
Write-Host ''

if ($DurationSeconds -gt 0) {
    Write-Host "冒烟模式：$DurationSeconds 秒后自动停止服务…"
    Start-Sleep -Seconds $DurationSeconds
    Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $pidFile -Force -ErrorAction SilentlyContinue
    Write-Host '服务已停止。'
} else {
    Write-Host "服务后台常驻（PID $($proc.Id)）。停止：.\test-updater-local.ps1 -Stop"
}
