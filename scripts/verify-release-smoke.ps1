# verify-release-smoke.ps1 —— 发布闸门·既有高频操作冒烟 10 条固化（AGENTS.md L327-333 措施①）
#
# 判据下限（项目负责人 2026-12-22 确认，未固化前以本 10 项为准）：
#   S01 右键转移到   S02 拖拽移动   S03 多选批量   S04 收发信   S05 搜索
#   S06 设置切换     S07 账户添加   S08 升级链     S09 启动失败恢复   S10 设置分组渲染
#
# 三态口径：
#   STATIC-PASS —— 静态可判项，本脚本当场跑既有 verify 脚本判 PASS/FAIL；
#   DEVICE-STUB —— 真机判据项（Windows 测试机发布窗执行），本脚本只出清单+判据指针，
#                  输出 DEVICE-STUB，绝不当 PASS（案例库「无产物时显式 SKIP」同族）。
#
# UNVERIFIED 放行收紧（措施②）：核心路径（移动/收发/升级链）为 DEVICE-STUB 时，
# 本脚本按项标注 [核心]，发布窗必须补真机取证；-Strict 下存在 DEVICE-STUB 即 exit 2。
#
# 用法：
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-release-smoke.ps1           # 静态项全跑 + 真机清单
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-release-smoke.ps1 -Strict  # 有 DEVICE-STUB 即 fail-closed
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-release-smoke.ps1 -ListOnly # 只打印清单不跑子脚本
# 退出码：0 静态项全 PASS；1 静态项有 FAIL；2 -Strict 且存在 DEVICE-STUB。
param(
    [switch]$Strict,
    [switch]$ListOnly
)

$ErrorActionPreference = 'Stop'
$ScriptRoot = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
$root = (Resolve-Path (Join-Path $ScriptRoot '..')).Path

# ── 冒烟 10 条判据表（路径以项目侧最终固化版为准）─────────────────────────────
# Core=$true → 措施②核心路径（UNVERIFIED 不得随批发布）
$items = @(
    @{ Id = 'S01'; Name = '右键转移到';     Core = $true
       Type = 'STATIC'; Script = 'scripts\verify-move-chain.ps1'
       Note = '①a-i 单封右键未打开态（moveAskThreadId 透传+渲染门+runMoveAsk 优先级）' },
    @{ Id = 'S02'; Name = '拖拽移动';       Core = $true
       Type = 'STATIC'; Script = 'scripts\verify-move-chain.ps1'
       Note = '③a-e 拖拽单次批量 IPC（x-jmail-threads MIME 往返）；真机拖拽行为=Windows 测试机 补' },
    @{ Id = 'S03'; Name = '多选批量';       Core = $true
       Type = 'STATIC'; Script = 'scripts\verify-move-chain.ps1'
       Note = '②a-e 多选逐封 N 调用+失败项保留；辅证 scripts\verify-batch-move.ps1' },
    @{ Id = 'S04'; Name = '收发信';         Core = $true
       Type = 'DEVICE'; Script = ''
       Note = '真机判据：添加测试账户→收信（新邮件入列表）→发信（SMTP 回执+已发送可见）。执行窗=Windows 测试机发布窗；证据=evidence\chd-<ver>-smoke\<日期>\S04\{收信截图.png,发信回执截图.png,logcat.txt}；指针：Windows 测试机 窗口台账 + logcat/hilog 无 ERROR' },
    @{ Id = 'S05'; Name = '搜索';           Core = $false
       Type = 'DEVICE'; Script = ''
       Note = '真机判据：搜索框输入关键字→结果命中已知邮件主题。执行窗=Windows 测试机发布窗；证据=evidence\chd-<ver>-smoke\<日期>\S05\{输入截图.png,命中截图.png}；指针：core compile_search_query 单测已覆盖（verify-mobile-matrix C06）；真机补 UI 链' },
    @{ Id = 'S06'; Name = '设置切换';       Core = $false
       Type = 'DEVICE'; Script = ''
       Note = '真机判据：主题/语言切换立即生效+重启保持。执行窗=Windows 测试机发布窗；证据=evidence\chd-<ver>-smoke\<日期>\S06\{切换前.png,切换后.png,重启保持.png}；指针：四语言 i18n 键位由各 verify 脚本覆盖；真机补视觉取证' },
    @{ Id = 'S07'; Name = '账户添加';       Core = $false
       Type = 'STATIC'; Script = 'scripts\verify-harmony-wizard-hint.ps1'
       Note = '静态：hint 化断言（other 端口空+placeholder 993+QQ/163 预填不变）；真机补添加向导全流程取证（WizardProgress）' },
    @{ Id = 'S08'; Name = '升级链';         Core = $true
       Type = 'STATIC'; Script = ''; Inline = 'UPGRADE'
       Note = '静态本脚本内联断言（verify-upgrade-regression.ps1 为 Windows 测试机 带参脚本，不能裸跑）；-Execute 真升级链=Windows 测试机发布窗必跑（N-1/N-2 双基线）' },
    @{ Id = 'S09'; Name = '启动失败恢复';   Core = $false
       Type = 'DEVICE'; Script = ''
       Note = '真机判据：坏 data 目录/损坏配置→启动进恢复/重建路径不白屏。执行窗=Windows 测试机发布窗；证据=evidence\chd-<ver>-smoke\<日期>\S09\{坏数据注入前.png,恢复路径截图.png}；指针：verify-upgrade-regression 失败回滚段口径复用' },
    @{ Id = 'S10'; Name = '设置分组渲染';   Core = $false
       Type = 'DEVICE'; Script = ''
       Note = '真机判据：设置页分组卡片完整渲染无空组。执行窗=Windows 测试机发布窗；证据=evidence\chd-<ver>-smoke\<日期>\S10\{设置页全分组截图.png}；指针：verify-mobile-matrix H01（设置页四行有回调）静态辅证' }
)

# ── 移动端三路径接线防线（发布冒烟辅证，一并跑）───────────────────────────────
$mobileChain = 'scripts\verify-move-chain-mobile.ps1'

function Run-Child {
    param([string]$Rel)
    $full = Join-Path $root $Rel
    if (-not (Test-Path $full)) { return @{ Rc = 2; Out = "脚本不存在：$Rel" } }
    $out = & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $full 2>&1
    return @{ Rc = $LASTEXITCODE; Out = ($out | Out-String).TrimEnd() }
}

Write-Output ('=' * 92)
Write-Output 'RELEASE-SMOKE：既有高频操作冒烟 10 条（AGENTS.md 发布闸门措施① 判据下限）'
Write-Output '执行窗/证据路径约定：真机项（DEVICE）一律在 Windows 测试机发布窗执行；'
Write-Output '证据统一落 evidence\chd-<版本>-smoke\<执行日期>\S<NN>\（判据指针逐条见各 DEVICE 行）。'
Write-Output ('=' * 92)

$statPass = 0; $statFail = 0; $device = 0
$coreStub = New-Object System.Collections.Generic.List[string]

foreach ($it in $items) {
    $coreTag = if ($it.Core) { '[核心]' } else { '' }
    if ($it.Type -eq 'STATIC' -and -not $ListOnly) {
        if ($it.Inline -eq 'UPGRADE') {
            # 内联静态断言：升级回归脚本在位 + SHA256 主判据 + -Execute 开关 + 判据红线在场
            $upg = Join-Path $root 'scripts\verify-upgrade-regression.ps1'
            $upgTxt = if (Test-Path $upg) { [IO.File]::ReadAllText($upg, [Text.Encoding]::UTF8) } else { '' }
            $okU = ($upgTxt.Length -gt 0) -and
                   ([regex]::Matches($upgTxt, 'SHA256').Count -ge 3) -and
                   ([regex]::Matches($upgTxt, 'switch\]\s*\$Execute').Count -ge 1)
            if ($okU) {
                $statPass++
                Write-Output ("{0,-4} {1} STATIC-PASS  {2}（内联：verify-upgrade-regression.ps1 在位+SHA256 主判据+-Execute 开关）" -f $it.Id, $coreTag, $it.Name)
            } else {
                $statFail++
                Write-Output ("{0,-4} {1} STATIC-FAIL  {2}（内联断言未过：脚本缺失或判据形状漂移）" -f $it.Id, $coreTag, $it.Name)
            }
        } else {
            $r = Run-Child $it.Script
            if ($r.Rc -eq 0) {
                $statPass++
                Write-Output ("{0,-4} {1} STATIC-PASS  {2}（{3}）" -f $it.Id, $coreTag, $it.Name, $it.Script)
            } else {
                $statFail++
                Write-Output ("{0,-4} {1} STATIC-FAIL  {2}（{3}，rc={4}）" -f $it.Id, $coreTag, $it.Name, $it.Script, $r.Rc)
                Write-Output ($r.Out)
            }
        }
    } elseif ($it.Type -eq 'STATIC') {
        Write-Output ("{0,-4} {1} STATIC-LIST  {2}（{3}）{4}" -f $it.Id, $coreTag, $it.Name, $it.Script, $it.Note)
    } else {
        $device++
        if ($it.Core) { $coreStub.Add(("{0} {1}" -f $it.Id, $it.Name)) }
        Write-Output ("{0,-4} {1} DEVICE-STUB  {2}：{3}" -f $it.Id, $coreTag, $it.Name, $it.Note)
    }
}

# 移动端接线防线一并执行（非 ListOnly）
$chainRc = -1
if (-not $ListOnly) {
    Write-Output ('-' * 92)
    Write-Output 'MOVE-CHAIN-MOBILE（移动端三路径接线防线）：'
    $r2 = Run-Child $mobileChain
    $chainRc = $r2.Rc
    Write-Output ($r2.Out)
    if ($r2.Rc -ne 0) { $statFail++ }
}

Write-Output ('=' * 92)
Write-Output ("SMOKE 合计：STATIC-PASS {0} / STATIC-FAIL {1} / DEVICE-STUB {2}（其中核心路径 {3} 项：{4}）" -f `
    $statPass, $statFail, $device, $coreStub.Count, (($coreStub -join '; ')))
Write-Output 'UNVERIFIED 放行口径（AGENTS.md 措施②）：核心路径 DEVICE-STUB 不得随批发布；'
Write-Output '非核心路径 DEVICE-STUB 须 项目协调 记名豁免（事项/理由/豁免人）方可随批。'

if ($statFail -gt 0) {
    Write-Output 'RELEASE-SMOKE=FAIL（静态判据未过，发布门禁拦截）'
    exit 1
}
if ($Strict -and $device -gt 0) {
    Write-Output ('RELEASE-SMOKE=FAIL(-Strict)：存在 {0} 项 DEVICE-STUB 未取证' -f $device)
    exit 2
}
Write-Output 'RELEASE-SMOKE=PASS(STATIC)——真机项待 Windows 测试机发布窗取证后按措施②口径放行'
exit 0
