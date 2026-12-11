# verify-mobile-matrix.ps1 — 移动端功能矩阵门禁（防「骨架当成品发版」）
# 用法：powershell -File scripts\verify-mobile-matrix.ps1 [-Strict] [-Scope all|android|harmony|core]
# 退出码：0 全 PASS；1 存在 FAIL（发布/构建门禁硬拦截）；2 无 FAIL 但存在 SKIP 且指定 -Strict（fail-closed）
#
# 设计要点（2026-12-11 加固，审计结论「三处门禁绿是假绿」）：
#   1) **匹配代码形态**：断言用调用/赋值/符号定义形态（如 `init(dataDir, x)`、
#      `blockNetworkImage = !imagesAllowed`、`pub fn compile_search_query`），不用裸关键词。
#   2) **先剔注释再匹配**：读取源文件后剔除 `//` 行注释、`/* */` 块注释、`<!-- -->`
#      —— 历史上 A06/C06/H11 三项均是被注释文本蒙过的假绿。
#   3) **产物体积/结构硬断言**：per-ABI release APK 逐个 ≤30MB（docs/05 §7.1）、
#      禁 universal APK、release 必须含 arm64-v8a + armeabi-v7a 且不含 x86_64；
#      无产物时显式 SKIP（绝不当 PASS），-Strict 下 SKIP 即 exit 2。
#   4) 输出 PASS/FAIL/SKIP 三态计数；PS5.1 与 pwsh 7 双兼容（docs/08 §8）。
param(
    [switch]$Strict,
    [ValidateSet('all', 'android', 'harmony', 'core')][string]$Scope = 'all',
    [string]$RepoRoot,
    [switch]$Help
)

$ErrorActionPreference = 'Stop'
$ScriptRoot = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
if (-not $RepoRoot) { $RepoRoot = (Resolve-Path (Join-Path $ScriptRoot '..')).Path }
$Root = (Resolve-Path $RepoRoot).Path

if ($Help) {
    Write-Host "用法：verify-mobile-matrix.ps1 [-Strict] [-Scope all|android|harmony|core] [-RepoRoot <仓库根>]"
    Write-Host "  -Strict  存在 SKIP（如无 APK 产物）时以 exit 2 失败，用于发布门禁（默认 0）"
    Write-Host "  -Scope   all（默认，三端全矩阵）/ android（android+core）/ harmony（harmony+core）/ core"
    Write-Host "退出码：0 全 PASS；1 有 FAIL；2 有 SKIP 且 -Strict"
    exit 0
}

# ===== 30MB/ABI 门禁常量（与 ci-android.yml 同口径：30 * 1024 * 1024）=====
$SizeLimitBytes = 30 * 1024 * 1024

$Script:SourceExts = @('.kt', '.kts', '.ets', '.ts', '.d.ts', '.xml', '.json5', '.rs')
$Script:SkipDirs = '\\build\\|\\target\\|\\oh_modules\\|\\node_modules\\|\\.gradle\\|\\.hvigor\\|\\.git\\|\\dist\\|\\outputs\\'
$Script:TextCache = @{}
$Script:FileCache = @{}
$results = New-Object System.Collections.Generic.List[object]

function Get-StrippedText {
    # 读源文件并剔除注释（保留代码形态）：块注释 → 行注释（`//` 前是 `:` 的放行，避免撕裂 https://）→ XML 注释
    param([string]$Full)
    if ($Script:TextCache.ContainsKey($Full)) { return $Script:TextCache[$Full] }
    $raw = ''
    try { $raw = [System.IO.File]::ReadAllText($Full, [System.Text.Encoding]::UTF8) } catch { $raw = '' }
    if ($raw) {
        $raw = [regex]::Replace($raw, '/\*[\s\S]*?\*/', '')
        $raw = [regex]::Replace($raw, '(?m)(?<!:)//[^\r\n]*', '')
        $raw = [regex]::Replace($raw, '(?s)<!--.*?-->', '')
    }
    $Script:TextCache[$Full] = $raw
    return $raw
}

function Get-SourceFiles {
    # 目录递归取候选源文件（按扩展名白名单 + 构建产物目录剔除），结果按 (路径,文件名过滤) 缓存
    param([string]$RelPath, [string]$Include)
    $key = "$RelPath|$Include"
    if ($Script:FileCache.ContainsKey($key)) { return $Script:FileCache[$key] }
    $full = Join-Path $Root $RelPath
    $list = @()
    if (Test-Path $full) {
        $filter = if ($Include) { $Include } else { '*' }
        $list = @(Get-ChildItem $full -Recurse -File -Filter $filter -ErrorAction SilentlyContinue |
            Where-Object { $Script:SourceExts -contains $_.Extension.ToLowerInvariant() } |
            Where-Object { $_.FullName -notmatch $Script:SkipDirs } |
            ForEach-Object { $_.FullName })
    }
    $Script:FileCache[$key] = $list
    return $list
}

function Add-Result {
    param([string]$Id, [string]$Name, [string]$Status, [string]$Detail)
    $results.Add([pscustomobject]@{ Id = $Id; Name = $Name; Status = $Status; Detail = $Detail })
}

function Test-Scope {
    param([string]$Platform)
    if ($Scope -eq 'all') { return $true }
    switch ($Scope) {
        'android' { return ($Platform -eq 'android' -or $Platform -eq 'core') }
        'harmony' { return ($Platform -eq 'harmony' -or $Platform -eq 'core') }
        'core'    { return ($Platform -eq 'core') }
    }
    return $true
}

function T {
    # 源码断言：Path 下（可选 Include 文件名过滤）剔除注释后统计 Pattern 命中次数
    param(
        [string]$Id, [string]$Name, [string]$Path, [string]$Pattern,
        [string]$Platform, [int]$Min = 1, [int]$Max = -1, [string]$Include = ''
    )
    if (-not (Test-Scope $Platform)) { return }
    $full = Join-Path $Root $Path
    if (-not (Test-Path $full)) {
        Add-Result $Id $Name 'FAIL' "断言路径不存在：$Path"
        return
    }
    $hits = 0
    foreach ($f in (Get-SourceFiles $Path $Include)) {
        $c = Get-StrippedText $f
        if ($c) { $hits += ([regex]::Matches($c, $Pattern)).Count }
    }
    $expect = if ($Max -ge 0) { "[$Min..$Max]" } else { ">=$Min" }
    $ok = ($hits -ge $Min) -and ($Max -lt 0 -or $hits -le $Max)
    $where = if ($Include) { "$Path/$Include" } else { $Path }
    $status = if ($ok) { 'PASS' } else { 'FAIL' }
    Add-Result $Id $Name $status ("hits=$hits 期望$expect @$where")
}

function T-Apk {
    # 产物断言（per-ABI 体积 / universal / ABI 结构）；无产物 → SKIP（不当 PASS）
    $rel = 'android/app/build/outputs/apk'
    $full = Join-Path $Root $rel
    $apks = @()
    if (Test-Path $full) {
        $apks = @(Get-ChildItem $full -Recurse -File -Filter *.apk -ErrorAction SilentlyContinue |
            Where-Object { (Split-Path (Split-Path $_.FullName -Parent) -Leaf) -eq 'release' })
    }
    if ($apks.Count -eq 0) {
        Add-Result 'P01' 'per-ABI APK 体积 ≤30MB/ABI' 'SKIP' "无 release APK 产物（$rel/*/release/*.apk）——先构建"
        Add-Result 'P02' '无 universal APK（isUniversalApk=false）' 'SKIP' '同上（无产物）'
        Add-Result 'P03' 'release 含 arm64-v8a + armeabi-v7a 且无 x86_64' 'SKIP' '同上（无产物）'
        Add-Result 'P04' 'APK 内 so 与 jniLibs 源一致（sha256 相等）' 'SKIP' '同上（无产物）'
        Add-Result 'P05' 'APK 内 so 含新增 UniFFI 符号（checksum/Idle）' 'SKIP' '同上（无产物）'
        return
    }
    $names = @($apks | ForEach-Object { $_.Name })

    # P01 体积门禁
    $over = New-Object System.Collections.Generic.List[string]
    $sizes = New-Object System.Collections.Generic.List[string]
    foreach ($a in $apks) {
        $mb = [math]::Round($a.Length / 1MB, 2)
        $sizes.Add(("{0}={1}MB" -f $a.Name, $mb))
        if ($a.Length -gt $SizeLimitBytes) { $over.Add(("{0}={1}MB" -f $a.Name, $mb)) }
    }
    if ($over.Count -gt 0) {
        Add-Result 'P01' 'per-ABI APK 体积 ≤30MB/ABI' 'FAIL' ("超限：" + ($over -join '; ') + "（限 30MB/ABI，docs/05 §7.1）")
    } else {
        Add-Result 'P01' 'per-ABI APK 体积 ≤30MB/ABI' 'PASS' ($sizes -join '; ')
    }

    # P02 无 universal
    $uni = @($names | Where-Object { $_ -match 'universal' })
    if ($uni.Count -gt 0) {
        Add-Result 'P02' '无 universal APK（isUniversalApk=false）' 'FAIL' ("检测到 universal：" + ($uni -join ', '))
    } else {
        Add-Result 'P02' '无 universal APK（isUniversalApk=false）' 'PASS' ("$($apks.Count) 个 per-ABI APK，零 universal")
    }

    # P03 ABI 结构
    $need = @('arm64-v8a', 'armeabi-v7a')
    $lack = @($need | Where-Object { $abi = $_; -not ($names | Where-Object { $_ -match [regex]::Escape($abi) }) })
    $extra = @($names | Where-Object { $_ -match 'x86_64' })
    if ($lack.Count -gt 0 -or $extra.Count -gt 0) {
        $msg = @()
        if ($lack.Count -gt 0) { $msg += ("缺少 ABI：" + ($lack -join ',')) }
        if ($extra.Count -gt 0) { $msg += ("release 不应含 x86_64：" + ($extra -join ',')) }
        Add-Result 'P03' 'release 含 arm64-v8a + armeabi-v7a 且无 x86_64' 'FAIL' ($msg -join '；')
    } else {
        Add-Result 'P03' 'release 含 arm64-v8a + armeabi-v7a 且无 x86_64' 'PASS' ("ABI 结构合规（{0} 个包）" -f $apks.Count)
    }

    # ===== P04/P05：so ↔ 绑定同源（发布阻断门禁，2026-12-11 事故后补） =====
    # 背景：v0.8.0 曾把 12-09 的旧 libjmail_api.so 打进 APK，而 Kotlin 绑定已含新方法
    # （list_drafts/backup/start_idle…）→ JNA 查 uniffi_jmail_api_checksum_method_jmailcore_backup
    # 得到 undefined symbol，真机「核心初始化失败」。UniFFI 的每个导出都带 checksum，
    # 所以 so 与绑定不是同一版本时 init 直接炸，不是"新方法调不到"。
    # 本组断言：①APK 内的 so 必须与 jniLibs 源文件 sha256 完全相同；②so 字符串池必须含新增符号。
    Add-Type -AssemblyName System.IO.Compression.FileSystem -ErrorAction SilentlyContinue
    $syms = @(
        'uniffi_jmail_api_checksum_method_jmailcore_backup',
        'uniffi_jmail_api_fn_method_jmailcore_start_idle'
    )
    $mismatch = New-Object System.Collections.Generic.List[string]
    $missSym = New-Object System.Collections.Generic.List[string]
    $checked = 0
    foreach ($a in $apks) {
        $abi = $null
        foreach ($cand in @('arm64-v8a', 'armeabi-v7a', 'x86_64')) {
            if ($a.Name -match [regex]::Escape($cand)) { $abi = $cand; break }
        }
        if (-not $abi) { continue }
        $entryName = "lib/$abi/libjmail_api.so"
        $inner = $null
        try {
            $zip = [System.IO.Compression.ZipFile]::OpenRead($a.FullName)
            try {
                $entry = $zip.Entries | Where-Object { $_.FullName -eq $entryName } | Select-Object -First 1
                if ($entry) {
                    $ms = New-Object System.IO.MemoryStream
                    $st = $entry.Open()
                    $st.CopyTo($ms)
                    $st.Close()
                    $inner = $ms.ToArray()
                }
            } finally { $zip.Dispose() }
        } catch {
            $mismatch.Add(("{0}: 解包失败 {1}" -f $a.Name, $_.Exception.Message))
            continue
        }
        if (-not $inner) {
            $mismatch.Add(("{0}: 缺 $entryName" -f $a.Name))
            continue
        }
        $checked++
        # ①与 jniLibs 源比对
        $src = Join-Path $Root ("android/app/src/main/jniLibs/{0}/libjmail_api.so" -f $abi)
        if (-not (Test-Path $src)) {
            $mismatch.Add(("{0}: 缺 jniLibs 源 {1}" -f $a.Name, $abi))
        } else {
            $hIn = [System.BitConverter]::ToString(
                [System.Security.Cryptography.SHA256]::Create().ComputeHash($inner)).Replace('-', '').ToLower()
            $hSrc = (Get-FileHash -Algorithm SHA256 $src).Hash.ToLower()
            if ($hIn -ne $hSrc) { $mismatch.Add(("{0}[{1}]: APK 内 so={2}… ≠ jniLibs={3}…" -f $a.Name, $abi, $hIn.Substring(0, 12), $hSrc.Substring(0, 12))) }
        }
        # ②符号命中
        $txt = [System.Text.Encoding]::ASCII.GetString($inner)
        foreach ($s in $syms) {
            if (-not $txt.Contains($s)) { $missSym.Add(("{0}[{1}]: 缺 {2}" -f $a.Name, $abi, $s)) }
        }
    }
    if ($checked -eq 0) {
        Add-Result 'P04' 'APK 内 so 与 jniLibs 源一致（sha256 相等）' 'SKIP' '未匹配到可检查的 per-ABI APK'
        Add-Result 'P05' 'APK 内 so 含新增 UniFFI 符号（checksum/Idle）' 'SKIP' '同上'
    } else {
        if ($mismatch.Count -gt 0) {
            Add-Result 'P04' 'APK 内 so 与 jniLibs 源一致（sha256 相等）' 'FAIL' ($mismatch -join '；')
        } else {
            Add-Result 'P04' 'APK 内 so 与 jniLibs 源一致（sha256 相等）' 'PASS' ("{0} 个 APK 的 so 与 jniLibs 逐字节一致" -f $checked)
        }
        if ($missSym.Count -gt 0) {
            Add-Result 'P05' 'APK 内 so 含新增 UniFFI 符号（checksum/Idle）' 'FAIL' ($missSym -join '；')
        } else {
            Add-Result 'P05' 'APK 内 so 含新增 UniFFI 符号（checksum/Idle）' 'PASS' ("{0} 个 APK × 2 符号全部命中" -f $checked)
        }
    }

    # ===== P06：打包源目录唯一（防"旧 so 副本"被误用）=====
    # 背景：.tmp\build-iso\app\src\main\jniLibs 曾是隔离构建树的镜像副本，里面长期停着
    # 12-09 的旧 so（19,534,712 / 14,436,292 / 21,363,224B）。若从该目录取 so 打包，
    # 即使 P04/P05 全绿也会发出坏包 —— 因为 P04 只比对 APK ↔ 正式 jniLibs。
    # 本断言：仓库内除 `android/app/src/main/jniLibs` 外的其它 jniLibs 副本，其 so
    # 必须与正式源 sha256 相同；不同即 FAIL（提示"存在旧 so 副本，可能被打包"）。
    $canon = Join-Path $Root 'android/app/src/main/jniLibs'
    $canonMap = @{}
    if (Test-Path $canon) {
        foreach ($c in (Get-ChildItem $canon -Recurse -File -Filter libjmail_api.so -ErrorAction SilentlyContinue)) {
            $abiKey = Split-Path $c.DirectoryName -Leaf
            $canonMap[$abiKey] = (Get-FileHash -Algorithm SHA256 $c.FullName).Hash.ToLower()
        }
    }
    $stale = New-Object System.Collections.Generic.List[string]
    foreach ($dup in (Get-ChildItem $Root -Recurse -File -Filter libjmail_api.so -ErrorAction SilentlyContinue)) {
        if ($dup.FullName -like "$canon*") { continue }
        if ($dup.FullName -notmatch 'jniLibs') { continue }
        $abiKey = Split-Path $dup.DirectoryName -Leaf
        $h = (Get-FileHash -Algorithm SHA256 $dup.FullName).Hash.ToLower()
        if ($canonMap.ContainsKey($abiKey)) {
            if ($h -ne $canonMap[$abiKey]) {
                $stale.Add(("{0}（{1}B, {2}）与正式源不一致" -f $dup.FullName.Replace($Root + '\', ''), $dup.Length, $dup.LastWriteTime.ToString('yyyy-MM-dd')))
            }
        } else {
            $stale.Add(("{0}（无对应正式源 ABI={1}）" -f $dup.FullName.Replace($Root + '\', ''), $abiKey))
        }
    }
    if ($canonMap.Count -eq 0) {
        Add-Result 'P06' '打包源目录唯一（无旧 so 副本）' 'SKIP' '未找到正式 jniLibs 源'
    } elseif ($stale.Count -gt 0) {
        Add-Result 'P06' '打包源目录唯一（无旧 so 副本）' 'FAIL' ("发现旧 so 副本，可能被打包：" + ($stale -join '；'))
    } else {
        Add-Result 'P06' '打包源目录唯一（无旧 so 副本）' 'PASS' ('仅 android/app/src/main/jniLibs 一处 so（{0} 个 ABI）' -f $canonMap.Count)
    }
}

# ===== A 鸿蒙端（ArkTS，代码形态断言）=====
T 'H01' '设置页四行有回调' 'harmony/entry/src/main/ets' 'onSelectRow\s*:' 'harmony' 4
T 'H02' '阅读页动作栏有真实动作' 'harmony/entry/src/main/ets' 'readActionBar|onReadAction|READ_ACTIONS' 'harmony' 1
T 'H03' '断点由窗口尺寸驱动' 'harmony/entry/src/main/ets' 'onAreaChange|mediaquery|getLastWindow|display\.getDefaultDisplaySync' 'harmony' 1
T 'H04' '列表虚拟化 LazyForEach' 'harmony/entry/src/main/ets' 'LazyForEach' 'harmony' 1
T 'H05' '手势 swipeAction' 'harmony/entry/src/main/ets' 'swipeAction' 'harmony' 1
T 'H06' '长按多选与批量条' 'harmony/entry/src/main/ets' 'LongPressGesture|BatchBar' 'harmony' 1
T 'H07' '撤销条（undoMove/undoVisible 真实状态机）' 'harmony/entry/src/main/ets' '\bundoMove\s*\(|undoVisible|pendingUndo' 'harmony' 1
T 'H08' '离线态（NetworkKit 真实订阅）' 'harmony/entry/src/main/ets' 'conn(?:ection)?\.register\s*\(|@kit\.NetworkKit' 'harmony' 1
T 'H09' '通知（鸿蒙）' 'harmony/entry/src/main/ets' 'notificationManager|publishNotification' 'harmony' 1
T 'H10' '长时任务/周期任务' 'harmony/entry/src/main/ets' 'backgroundTaskManager|workScheduler' 'harmony' 1
# H11 加固：必须是**调用点传了第二参**（`...init(dataDir, masterPassword)`，声明式 `init(dataDir: string, ...)` 不算），
# 或存在 ArkTS 侧凭据保险箱（Asset Store）/HUKS 真实 API 调用。旧断言 `masterPassword` 只命中 EntryAbility.ets:36 注释。
T 'H11' '凭据持久化（init 第二参非空 / Asset Store / HUKS）' 'harmony/entry/src/main/ets' '(?:\b\w+\.init\s*\(\s*dataDir\s*,\s*[A-Za-z_$][\w$]*)|(?:AssetStore|asset\.add\s*\(|huks\.)' 'harmony' 1
T 'H12' '聚合收件箱' 'harmony/entry/src/main/ets' 'aggregate|AGGREGATE' 'harmony' 1

# ===== B Android 端（Kotlin，代码形态断言）=====
T 'A01' 'Keystore 包裹主密码' 'android/app/src/main' 'AndroidKeyStore|KeyGenParameterSpec|KeyProperties' 'android' 1
T 'A02' 'Keystore 密文载体 master.enc' 'android/app/src/main' 'master\.enc' 'android' 1
T 'A02b' '明文降级仅限 DEBUG' 'android/app/src/main' 'BuildConfig\.DEBUG' 'android' 1
T 'A03' '通知渠道' 'android/app/src/main' 'NotificationChannel' 'android' 1
T 'A04' '前台服务 dataSync' 'android/app/src/main' 'foregroundServiceType|startForeground\(' 'android' 1
T 'A05' 'WorkManager 周期同步' 'android/app/src/main' 'WorkManager|PeriodicWorkRequest' 'android' 1
# A06 加固：只认**代码赋值形态**（短注释已剔除），两种合法设计取其一：
#   ① 放行翻转：`blockNetworkImage = !<开关变量>`（默认关、用户放行才开）；
#   ② 恒真 + 代理内联：`blockNetworkImage = true`（WebView 永不发图片请求），此时必须由
#      A06c 的 ImageProxy 真实调用点（buildInlineHtml/cspImgSrc 等）承担图片渲染。
# 旧断言 `blockNetworkImage\s*=\s*true` 单独存在时可被 ReadScreen.kt:564 的注释蒙过（审计结论），
# 因此 `= true` 形态必须与 A06c 同时成立；`= false` 写死由 A06b 反向断言拦截。
T 'A06' '远程图片默认关（blockNetworkImage 赋值形态：取反开关或恒真）' 'android/app/src/main' 'blockNetworkImage\s*=\s*(?:!\s*[A-Za-z_]\w*|true\b)' 'android' 1
# A06b 反向断言：不得出现常量放行（`blockNetworkImage = false` 写死 = 默认开）。
T 'A06b' '远程图片不得常量放行（无 = false 写死）' 'android/app/src/main' 'blockNetworkImage\s*=\s*false\b' 'android' -Min 0 -Max 0
T 'A06c' '图片代理真实调用点（ImageProxy.*）' 'android/app/src/main' 'ImageProxy\.\w+\s*\(' 'android' 1
T 'A07' '反钓鱼横幅读 riskFlags' 'android/app/src/main' 'riskFlags' 'android' 1
T 'A08' '应用锁 Biometric' 'android/app/src/main' 'BiometricPrompt|androidx\.biometric' 'android' 1
T 'A09' '附件选择链路' 'android/app/src/main' 'OpenDocument|ACTION_OPEN_DOCUMENT|GetContent|OpenMultipleDocuments' 'android' 1
T 'A10' '主题持久化' 'android/app/src/main' 'PrefsStore' 'android' 1
# A11 加固：ABI 拆分配置的**代码形态**（splits.abi.include 声明 + isUniversalApk=false）
T 'A11' 'per-ABI 拆分配置（splits include arm64-v8a）' 'android/app' 'include\s*\(\s*"arm64-v8a"' 'android' -Min 1 -Include 'build.gradle.kts'
T 'A11b' '禁用 universal APK（isUniversalApk = false）' 'android/app' 'isUniversalApk\s*=\s*false' 'android' -Min 1 -Include 'build.gradle.kts'

# ===== C core/bindings 能力 =====
T 'C01' 'IDLE 导出' 'core/bindings/android' 'startIdle|start_idle' 'core' 1
T 'C02' '备份/恢复' 'core/bindings/android' 'backup|restore' 'core' 1
T 'C03' 'EML/MBOX 导出' 'core/bindings/android' 'exportEml|exportMbox|export_eml|export_mbox' 'core' 1
T 'C04' '图片代理导出' 'core/bindings/android' 'fetchRemoteImage|fetch_remote_image' 'core' 1
T 'C05' '风险位真实计算' 'core/crates/jmail-mail/src' 'SPOOFED_DISPLAY|REPLYTO_MISMATCH' 'core' 1
# C06 加固：目标文件改 jmail-store/src/tokenize.rs，断言**符号定义** `pub fn compile_search_query(`
# （旧断言 `has:attachment|subject:` 只命中 jmail-search/src 的结构体字段与注释）。
T 'C06' '搜索字段语法解析（compile_search_query 实现）' 'core/crates/jmail-store/src' 'pub\s+fn\s+compile_search_query\s*\(' 'core' -Min 1 -Include 'tokenize.rs'
T 'C07' '标签真实写入（store 层）' 'core/crates/jmail-store/src' 'fn add_message_label' 'core' 1
T 'C08' '风险位下发 FFI' 'core/bindings/android' 'riskFlags' 'core' 1
T 'C09' 'NAPI 规则/附件导出' 'harmony/rust/jmail-core-ohos/src' 'setRuleEnabled' 'harmony' 1

# ===== D 产物形态（体积/结构；仅 android/all scope）=====
if ($Scope -eq 'all' -or $Scope -eq 'android') { T-Apk }

# ===== 输出 =====
$pass = @($results | Where-Object { $_.Status -eq 'PASS' })
$fail = @($results | Where-Object { $_.Status -eq 'FAIL' })
$skip = @($results | Where-Object { $_.Status -eq 'SKIP' })

Write-Output ("仓库根：{0}  范围：{1}" -f $Root, $Scope)
Write-Output ('-' * 92)
$results | ForEach-Object {
    "{0,-4}  {1,-5} {2,-44} {3}" -f $_.Status, $_.Id, $_.Name, $_.Detail
}
Write-Output ('-' * 92)
Write-Output ("合计 {0} 项：PASS {1} / FAIL {2} / SKIP {3}" -f $results.Count, $pass.Count, $fail.Count, $skip.Count)

if ($fail.Count -gt 0) {
    Write-Output '失败项（门禁拦截）：'
    $fail | ForEach-Object { "  - $($_.Id) $($_.Name) → $($_.Detail)" }
}
if ($skip.Count -gt 0) {
    Write-Output '跳过项（未验证，非 PASS）：'
    $skip | ForEach-Object { "  - $($_.Id) $($_.Name) → $($_.Detail)" }
}

if ($fail.Count -gt 0) {
    Write-Output '退出码：1（存在 FAIL）'
    exit 1
}
if ($skip.Count -gt 0 -and $Strict) {
    Write-Output '退出码：2（-Strict 且存在 SKIP：未验证即视为不通过）'
    exit 2
}
Write-Output '退出码：0（全通过）'
exit 0
