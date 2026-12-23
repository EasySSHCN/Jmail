# verify-move-chain-mobile.ps1 —— 移动三路径回归·移动端补齐（0.8.22 批次，2026-12-22）
#
# 背景：R-20261222-001（0.8.22 单封「转移到」失效）证明移动链断点在 UI 接线层，
#       而桌面端已有 scripts\verify-move-chain.ps1（Windows only）。本脚本为
#       Harmony（MailActions/Index/JmailRepository 移动链）与 Android
#       （MailRepository/JmailApp/MailboxScreen/NotifyActionReceiver 移动链）
#       补「入口在位 + 调用链形状」静态防线（接线断言级——移动链依赖
#       CoreRuntime/原生库，纯 UI 层无纯函数可行为测试；判据口径见 Jmail/AGENTS.md
#       案例库「验证替身形状」「死代码不得当已实现证据」）。
#
# 设计要点（沿用 verify-mobile-matrix.ps1 的防假绿纪律）：
#   1) 匹配**代码形态**（函数定义/调用点形态），不用裸关键词；
#   2) 先剔注释再匹配（防注释文本蒙混假绿）；
#   3) 对照词自检：断言组内必有「必须 ≥N 命中」的调用点，全 0 即扫描失效判 FAIL。
#
# 用法：powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-move-chain-mobile.ps1
# 退出码：0 全 PASS；1 有 FAIL。
param()

$ErrorActionPreference = 'Stop'
$ScriptRoot = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
$root = (Resolve-Path (Join-Path $ScriptRoot '..')).Path

$Script:Cache = @{}
$results = New-Object System.Collections.Generic.List[object]

function Get-Code {
    # 读源文件并剔除注释（块注释 → 行注释，`https://` 的 `//` 放行）
    param([string]$Rel)
    if ($Script:Cache.ContainsKey($Rel)) { return $Script:Cache[$Rel] }
    $full = Join-Path $root $Rel
    if (-not (Test-Path $full)) { $Script:Cache[$Rel] = $null; return $null }
    $raw = [System.IO.File]::ReadAllText($full, [System.Text.Encoding]::UTF8)
    $raw = [regex]::Replace($raw, '/\*[\s\S]*?\*/', '')
    $raw = [regex]::Replace($raw, '(?m)(?<!:)//[^\r\n]*', '')
    $Script:Cache[$Rel] = $raw
    return $raw
}

function A {
    # 单条断言：Rel 文件的（剔注释后）代码中 Pattern 命中数 ∈ [Min, Max]
    param(
        [string]$Id, [string]$Name, [string]$Rel, [string]$Pattern,
        [int]$Min = 1, [int]$Max = -1
    )
    $code = Get-Code $Rel
    if ($null -eq $code) {
        $results.Add([pscustomobject]@{ Id = $Id; Name = $Name; Status = 'FAIL'; Detail = "文件不存在：$Rel" })
        return
    }
    $hits = ([regex]::Matches($code, $Pattern)).Count
    $expect = if ($Max -ge 0) { "[$Min..$Max]" } else { ">=$Min" }
    $ok = ($hits -ge $Min) -and ($Max -lt 0 -or $hits -le $Max)
    $status = if ($ok) { 'PASS' } else { 'FAIL' }
    $results.Add([pscustomobject]@{ Id = $Id; Name = $Name; Status = $status; Detail = "hits=$hits 期望$expect @$Rel" })
}

$HarmonyMailActions = 'harmony/entry/src/main/ets/commons/MailActions.ets'
$HarmonyIndex       = 'harmony/entry/src/main/ets/pages/Index.ets'
$HarmonyRepo        = 'harmony/entry/src/main/ets/commons/core/JmailRepository.ets'
$HarmonyDts         = 'harmony/entry/src/main/ets/commons/core/libjmail_core_ohos.d.ts'
$AndRepo            = 'android/app/src/main/kotlin/com/jmail/app/data/MailRepository.kt'
$AndApp             = 'android/app/src/main/kotlin/com/jmail/app/ui/nav/JmailApp.kt'
$AndMailbox         = 'android/app/src/main/kotlin/com/jmail/app/ui/mail/MailboxScreen.kt'
$AndRow             = 'android/app/src/main/kotlin/com/jmail/app/ui/components/JmailThreadRow.kt'
$AndNotify          = 'android/app/src/main/kotlin/com/jmail/app/notify/NotifyActionReceiver.kt'
$AndUndo            = 'android/app/src/main/kotlin/com/jmail/app/ui/components/JmailUndoBar.kt'

# ===== H 组：Harmony 移动链（MailActions 会话级批量 → Repository 消息级 moveMessage）=====
# HM1 移动原语三入口在位（moveThreadTo / undoMove / moveMessages）
A 'HM1' 'MailActions: moveThreadTo/undoMove/moveMessages 三入口在位' $HarmonyMailActions `
    'export\s+async\s+function\s+(moveThreadTo|undoMove|moveMessages)\(' 3
# HM2 移动链形状：会话动作逐封落到 JmailRepository.moveMessage（防改走其它通道）
A 'HM2' 'MailActions: 会话动作逐封调用 JmailRepository.moveMessage' $HarmonyMailActions `
    'JmailRepository\.moveMessage\(' 2
# HM3 撤销语义真实记录（MovedRef 回执入列 ≥2 处：正向移动+批量移动）
A 'HM3' 'MailActions: MovedRef 回执在位（撤销=真反向 move）' $HarmonyMailActions `
    'refs\.push\(\s*new\s+MovedRef\(' 2
# HM4 UI 接线：Index 页 moveThreadToUse 定义 + ≥2 处调用（归档/删除/文件夹转移）
A 'HM4' 'Index: moveThreadToUse 定义在位' $HarmonyIndex `
    'private\s+async\s+moveThreadToUse\s*\(' 1
A 'HM5' 'Index: moveThreadTo 调用点 >=3（归档/删除/长按转移/批量）' $HarmonyIndex `
    'moveThreadTo\(' 3
# HM6 撤销接线：undoMove(refs) 真实调用（撤销条状态机闭环）
A 'HM6' 'Index: undoMove(refs) 撤销调用在位' $HarmonyIndex `
    'undoMove\(\s*refs\s*\)' 1
# HM7 Repository 层：消息级 moveMessage 定义 + 原生桥真实调用
A 'HM7' 'JmailRepository: moveMessage 定义 + jmail.moveMessage 原生调用' $HarmonyRepo `
    'moveMessage\(\s*messageId:\s*number,\s*targetFolderId:\s*number\s*\)' 1
A 'HM8' 'JmailRepository: 原生桥 jmail.moveMessage 调用在位' $HarmonyRepo `
    'await\s+jmail\.moveMessage\(' 1
# HM9 原生导出在位（对照词：so 门面声明，0 命中=扫描失效）
A 'HM9' 'libjmail_core_ohos.d.ts: moveMessage 导出声明在位' $HarmonyDts `
    'export\s+const\s+moveMessage\s*:' 1

# ===== A 组：Android 移动链（MailRepository 四入口 → CoreRuntime.moveMessage）=====
# AM1 Repository 四入口在位：specialUse / 批量 / 转夹 / 单封
A 'AM1' 'MailRepository: moveMessageToSpecialUse 在位' $AndRepo `
    'suspend\s+fun\s+moveMessageToSpecialUse\s*\(' 1
A 'AM2' 'MailRepository: moveThreads（会话批量）在位' $AndRepo `
    'suspend\s+fun\s+moveThreads\s*\(' 1
A 'AM3' 'MailRepository: moveThreadsToFolder（转移到夹）在位' $AndRepo `
    'suspend\s+fun\s+moveThreadsToFolder\s*\(' 1
A 'AM4' 'MailRepository: moveSingleMessage（单封转移）在位' $AndRepo `
    'suspend\s+fun\s+moveSingleMessage\s*\(' 1
# AM2b 调用链形状：四入口统一落 CoreRuntime.moveMessage（防绕开 core 门面）
A 'AM5' 'MailRepository: CoreRuntime.moveMessage 调用点 >=4' $AndRepo `
    'CoreRuntime\.call\s*\{\s*c\s*->\s*c\.moveMessage\(' 4
# AM3 撤销链：反向 moveMessage 回原夹（真反向 op）
A 'AM6' 'MailRepository: 撤销=反向 moveMessage(messageId, folderId) 在位' $AndRepo `
    'c\.moveMessage\(\s*messageId,\s*folderId\s*\)' 1
# AM4 抽屉/批量接线：JmailApp 三类 specialUse + 转夹各挂 repo
A 'AM7' 'JmailApp: repo.moveThreads(ids, ...) 调用点 >=3（归档/删除/垃圾）' $AndApp `
    'repo\.moveThreads\(\s*ids,' 3
A 'AM8' 'JmailApp: repo.moveThreadsToFolder 调用在位' $AndApp `
    'repo\.moveThreadsToFolder\(\s*ids,' 1
# AM5 列表行接线：combinedClickable 长按入口（多选/长按菜单）+ MailboxScreen 单会话 move
A 'AM9' 'JmailThreadRow: combinedClickable(onClick, onLongClick) 在位' $AndRow `
    'combinedClickable\(\s*onClick\s*=\s*onClick,\s*onLongClick\s*=\s*onLongClick\s*\)' 1
A 'AM10' 'MailboxScreen: repo.moveThreads(listOf(thread.threadId), ...) >=2' $AndMailbox `
    'repo\.moveThreads\(\s*listOf\(thread\.threadId\),' 2
# AM6 通知动作接线：整会话归档真实落 moveMessage
A 'AM11' 'NotifyActionReceiver: 归档动作落 c.moveMessage 在位' $AndNotify `
    'c\.moveMessage\(\s*m\.id,\s*archive\.id\s*\)' 1
# AM7 撤销条组件在位（反向 moveMessage 语义载体）
A 'AM12' 'JmailUndoBar 组件文件在位' $AndUndo '.' 1

# ===== 输出 =====
$pass = @($results | Where-Object { $_.Status -eq 'PASS' })
$fail = @($results | Where-Object { $_.Status -eq 'FAIL' })
Write-Output ('-' * 92)
$results | ForEach-Object { "{0,-4}  {1,-5} {2,-52} {3}" -f $_.Status, $_.Id, $_.Name, $_.Detail }
Write-Output ('-' * 92)
Write-Output ("MOVE-CHAIN-MOBILE 合计 {0} 项：PASS {1} / FAIL {2}" -f $results.Count, $pass.Count, $fail.Count)
if ($fail.Count -gt 0) {
    Write-Output 'MOVE-CHAIN-MOBILE=FAIL（移动链接线防线被破坏，发布门禁拦截）'
    exit 1
}
Write-Output 'MOVE-CHAIN-MOBILE=PASS'
exit 0
