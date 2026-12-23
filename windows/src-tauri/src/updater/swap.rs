// W42 D-08 updater · swap.rs —— 0.8.18 结构加固：独立 updater 进程（校验/替换/回滚/启动/健康确认）。
//
// 契约（项目协调 2026-12-18 19:41 评审结论第 3 条；AGENTS.md 发布闸门判据红线）：
//   · 主进程（旧运行进程）只做：下载 → 写状态（updater/state.rs）→ 派发独立 updater → 退出。
//   · 独立 updater（本文件 DEFER_TEMPLATE 生成的 defer-upgrade.ps1，独立 PowerShell 进程）：
//       ① 载荷 SHA256 复核（主判据；缺失/不符直接拒绝替换，fail-closed）
//       ② 记录旧 exe SHA → 旧 exe→jmail.old.exe → 新 exe→原路径
//       ③ 对“落位后的磁盘文件”计算 SHA256（主判据）+ 读 PE 版本（辅助）——在独立进程内，
//          不存在旧进程同路径 GetFileVersionInfoW 读到已加载旧映像的问题
//       ④ 不符 → 删/隔离坏目标 → old 还原 → 记录 SWAP_VERIFY_FAILED/SWAP_ROLLED_BACK，
//          绝不拉起坏文件
//       ⑤ 通过 → 写 updater/pending-upgrade.json → 启动新版 --upgraded <ver> --upgrade-id <id>
//       ⑥ 等待新进程写 updater/boot-ok.json（新进程 main_window_ready 时 SHA 校验通过后写）：
//          超时（默认 75s）/新进程未回执即退出 → 杀掉新进程 → old 还原 target → 启动旧版 →
//          记录 HEALTH_FAIL/ROLLBACK_STARTED/SWAP_ROLLED_BACK/SWAP_FAILED
//       ⑦ 健康确认成功 → COMPLETE_OK + OLD_CLEANED + 清理 old/new/update 临时文件
//   · 旧运行进程的 swap_and_relaunch / 同路径 PE 判定路径已移除（不得作为通过条件）。
//   · 旧版 0.8.17 updater 升级到 0.8.18 的兼容：那条链由 0.8.17 的旧逻辑替换/拉起，
//     0.8.18 新进程 --upgraded 启动回执走 main.rs 的 legacy 分支（新进程内读当前 exe）。
//   · 2026-12-17 假成功修复保持：脚本不吞错（无 SilentlyContinue，$ErrorActionPreference='Stop'，
//     每步 try/catch 记真实错误）；2026-12-18 根因修复保持：SHA256 为主判据，PE 版本仅辅助。
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const OLD_NAME: &str = "jmail.old.exe";

/// 旧进程退出瞬间（互斥量消失 ≠ 旧进程所有句柄释放完）：清理前先短暂沉降。
pub const OLD_CLEANUP_SETTLE_MS: u64 = 200;

/// old 清理退避表（毫秒）：首试后 100/200/300/500/800 + 6×1000 ≈ 7.9s，共 12 次尝试。
pub const OLD_CLEANUP_RETRY_DELAYS_MS: &[u64] = &[
    100, 200, 300, 500, 800, 1000, 1000, 1000, 1000, 1000, 1000,
];

/// 仅对可重试的删除错误重试：Windows ERROR_ACCESS_DENIED(5) /
/// ERROR_SHARING_VIOLATION(32) / ERROR_LOCK_VIOLATION(33)。其余错误立即失败。
pub fn is_retryable_remove_error(e: &std::io::Error) -> bool {
    matches!(e.raw_os_error(), Some(5) | Some(32) | Some(33))
        || e.kind() == std::io::ErrorKind::PermissionDenied
}

/// 带退避重试的删除结果（纯函数可测，不依赖真实文件/真实睡眠）。
#[derive(Debug)]
pub enum RemoveOutcome {
    Removed { attempts: u32 },
    NotFound { attempts: u32 },
    NonRetryable { attempts: u32, error: std::io::Error },
    RetriesExhausted { attempts: u32, last_error: std::io::Error },
}

/// 删除一个文件：可重试错误按 delays_ms 退避直至成功或次数耗尽；
/// 不可重试错误立即返回；NotFound 视为已不存在（成功）。
/// remove/sleep 以闭包注入，单测可模拟“首次共享冲突、第二次成功”“持续失败”。
pub fn remove_file_with_retry<F, S>(
    path: &Path,
    mut remove: F,
    mut sleep: S,
    delays_ms: &[u64],
) -> RemoveOutcome
where
    F: FnMut(&Path) -> std::io::Result<()>,
    S: FnMut(Duration),
{
    let mut attempt: u32 = 0;
    loop {
        attempt += 1;
        match remove(path) {
            Ok(()) => return RemoveOutcome::Removed { attempts: attempt },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return RemoveOutcome::NotFound { attempts: attempt };
            }
            Err(e) if !is_retryable_remove_error(&e) => {
                return RemoveOutcome::NonRetryable {
                    attempts: attempt,
                    error: e,
                };
            }
            Err(e) => {
                let idx = (attempt - 1) as usize;
                if idx >= delays_ms.len() {
                    return RemoveOutcome::RetriesExhausted {
                        attempts: attempt,
                        last_error: e,
                    };
                }
                sleep(Duration::from_millis(delays_ms[idx]));
            }
        }
    }
}

#[derive(Debug)]
pub struct SwapPaths {
    /// 当前运行中 exe 原始路径（std::env::current_exe()）。
    pub current_exe: PathBuf,
    /// 回滚点：current 旁 jmail.old.exe。
    pub old_exe: PathBuf,
    /// 新版载荷（data\update\jmail.new.exe）。
    pub new_exe: PathBuf,
    /// 顶替目标 = current_exe 原路径。
    pub target: PathBuf,
}

pub fn plan_paths(new_payload: &Path) -> SwapPaths {
    let current = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("Jmail.exe"));
    let dir = current.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let target = dir.join(
        current
            .file_name()
            .unwrap_or_else(|| std::ffi::OsStr::new("Jmail.exe")),
    );
    SwapPaths {
        old_exe: dir.join(OLD_NAME),
        current_exe: current,
        new_exe: new_payload.to_path_buf(),
        target,
    }
}

/// 独立 updater 脚本落点（运行时生成物：exe 旁 defer-upgrade.ps1，日志同目录 defer-upgrade.log）。
pub fn updater_script_path(target: &Path) -> PathBuf {
    target
        .parent()
        .unwrap_or(Path::new("."))
        .join("defer-upgrade.ps1")
}

/// 派发独立 updater 进程。主进程写完状态后只调用本函数；从此校验/替换/回滚/启动/健康确认
/// 全部由独立进程完成。返回 Ok 仅代表脚本已写盘并成功拉起（不代表团换成功）。
pub fn spawn_updater(
    paths: &SwapPaths,
    version: &str,
    expected_sha256: &str,
    data_dir: &Path,
    upgrade_id: &str,
    health_timeout_ms: u64,
    log: &dyn Fn(&str, &str),
) -> Result<(), String> {
    let sha = expected_sha256.trim().to_ascii_lowercase();
    if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        let msg = format!("期望 SHA256 缺失或非法（{sha}）：拒绝派发替换，当前版本保持原样");
        log(super::log::events::SWAP_VERIFY_FAILED, &msg);
        log(super::log::events::SWAP_FAILED, &msg);
        return Err(msg);
    }
    let script = updater_script_path(&paths.target);
    let body = build_defer_ps1(
        &paths.target,
        &paths.old_exe,
        &paths.new_exe,
        version,
        Some(&sha),
        data_dir,
        upgrade_id,
        health_timeout_ms,
    );
    std::fs::write(&script, body).map_err(|e| {
        let msg = format!("独立 updater 脚本写入失败（{}）: {e}", script.display());
        log(super::log::events::SWAP_FAILED, &msg);
        msg
    })?;
    spawn_updater_process(&script).map_err(|e| {
        // 脚本临时文件清理同样带短退避（杀软扫描/瞬时占用）
        let _ = remove_file_with_retry(
            &script,
            |p| std::fs::remove_file(p),
            |d| std::thread::sleep(d),
            &[50, 100, 200],
        );
        let msg = format!("独立 updater 进程拉取失败: {e}");
        log(super::log::events::SWAP_FAILED, &msg);
        msg
    })?;
    Ok(())
}

// ── PE 版本资源读取（version.dll；不执行目标、不依赖 powershell）────────────────
// 注意：只允许由独立进程（新进程自检 / 外部校验）读取；不得由运行中的旧进程对自身
// 原路径的 PE 读数作为升级通过条件（SHA256 才是主判据）。

#[cfg(windows)]
#[repr(C)]
struct VsFixedFileInfo {
    dw_signature: u32,
    dw_struc_version: u32,
    dw_file_version_ms: u32,
    dw_file_version_ls: u32,
    dw_product_version_ms: u32,
    dw_product_version_ls: u32,
    dw_file_flags_mask: u32,
    dw_file_flags: u32,
    dw_file_os: u32,
    dw_file_type: u32,
    dw_file_subtype: u32,
    dw_file_date_ms: u32,
    dw_file_date_ls: u32,
}

#[cfg(windows)]
unsafe extern "system" {
    fn GetFileVersionInfoSizeW(lptstrfilename: *const u16, lpdwhandle: *mut u32) -> u32;
    fn GetFileVersionInfoW(
        lptstrfilename: *const u16,
        dwhandle: u32,
        dwlen: u32,
        lpdata: *mut core::ffi::c_void,
    ) -> i32;
    fn VerQueryValueW(
        pblock: *const core::ffi::c_void,
        lpsubblock: *const u16,
        lplpbuffer: *mut *mut core::ffi::c_void,
        pulen: *mut u32,
    ) -> i32;
}

/// 读取 PE 的 VS_FIXEDFILEINFO 文件版本 → "a.b.c.d"。
#[cfg(windows)]
pub fn exe_version(path: &Path) -> Result<String, String> {
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    unsafe {
        let mut handle: u32 = 0;
        let size = GetFileVersionInfoSizeW(wide.as_ptr(), &mut handle);
        if size == 0 {
            return Err(format!("无版本资源: {}", path.display()));
        }
        let mut buf = vec![0u8; size as usize];
        if GetFileVersionInfoW(wide.as_ptr(), 0, size, buf.as_mut_ptr() as *mut core::ffi::c_void) == 0
        {
            return Err(format!("读取版本资源失败: {}", path.display()));
        }
        let sub: Vec<u16> = "\\".encode_utf16().chain(std::iter::once(0)).collect();
        let mut ptr: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut len: u32 = 0;
        if VerQueryValueW(
            buf.as_ptr() as *const core::ffi::c_void,
            sub.as_ptr(),
            &mut ptr,
            &mut len,
        ) == 0
            || ptr.is_null()
            || (len as usize) < std::mem::size_of::<VsFixedFileInfo>()
        {
            return Err(format!("查询 VS_FIXEDFILEINFO 失败: {}", path.display()));
        }
        let info = &*(ptr as *const VsFixedFileInfo);
        if info.dw_signature != 0xFEEF_04BD {
            return Err(format!("VS_FIXEDFILEINFO 签名无效: {}", path.display()));
        }
        let ms = info.dw_file_version_ms;
        let ls = info.dw_file_version_ls;
        Ok(format!(
            "{}.{}.{}.{}",
            ms >> 16,
            ms & 0xffff,
            ls >> 16,
            ls & 0xffff
        ))
    }
}

#[cfg(not(windows))]
pub fn exe_version(path: &Path) -> Result<String, String> {
    Err(format!("非 Windows 平台无 PE 版本资源: {}", path.display()))
}

/// 期望版本（"0.8.14" 3 段或 "a.b.c.d" 4 段）与 PE 固定版本（"a.b.c.d"）比较。
/// 3 段期望只比主/次/构建号（忽略修订号）。
pub fn version_matches(actual: &str, expected: &str) -> bool {
    let actual_nums: Vec<u64> = actual.trim().split('.').filter_map(|p| p.parse().ok()).collect();
    if actual_nums.len() != 4 {
        return false;
    }
    let want_parts: Vec<&str> = expected
        .trim()
        .trim_start_matches('v')
        .trim_start_matches('V')
        .split('.')
        .collect();
    let want_nums: Option<Vec<u64>> = want_parts.iter().map(|p| p.parse::<u64>().ok()).collect();
    match want_nums {
        Some(w) if w.len() == 3 => actual_nums[..3] == w[..],
        Some(w) if w.len() == 4 => actual_nums == w,
        _ => false,
    }
}

// ── 独立 updater 脚本模板（运行时生成，UTF-8 BOM；PS 5.1 兼容）──────────────────

fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// 脚本模板。占位符替换而非 format!，避免 PS 花括号转义噪音。
/// 红线：不得出现全局/局部吞错语义；SHA256 为主判据；PE 版本仅辅助且由本独立进程在落位后读取。
const DEFER_TEMPLATE: &str = r#"param(
    [int]$OldPid = 0,
    [switch]$Elevated,
    [switch]$NoUi,
    [switch]$NoElevate,
    [int]$HealthTimeoutSec = 0
)
# Jmail independent updater (0.8.18 structural hardening).
# This script IS the updater: verify SHA256 -> replace -> verify placed file -> launch ->
# wait boot-ok health ack -> cleanup, or rollback to old exe and relaunch old on failure.
$ErrorActionPreference = 'Stop'
$Target = __TARGET__
$Old = __OLD__
$New = __NEW__
$DataDir = __DATA_DIR__
$ExpectedVersion = __VERSION__
$ExpectedSha256 = '__SHA__'
$UpgradeId = '__UPGRADE_ID__'
$HealthTimeoutMsDefault = __HEALTH_TIMEOUT_MS__
$InstallDir = Split-Path -Parent $Target
$UpdaterDir = Join-Path $DataDir 'updater'
$UpdateLog = Join-Path $UpdaterDir 'update.log'
$StatePath = Join-Path $UpdaterDir 'update-state.json'
$PendingPath = Join-Path $UpdaterDir 'pending-upgrade.json'
$BootOkPath = Join-Path $UpdaterDir 'boot-ok.json'
$LogPath = Join-Path $InstallDir 'defer-upgrade.log'
$Utf8 = New-Object System.Text.UTF8Encoding($false)
$Script:OldShaBefore = ''
$Script:NewProcessId = 0
# 清理退避表（毫秒）：只对拒绝访问(5)/共享冲突(32)/锁冲突(33)重试，总时长约 8s
$CleanupRetryDelaysMs = @(200, 300, 500, 800, 1000, 1000, 1000, 1000, 1000, 1000, 1000)

function Write-Log([string]$m) {
    $line = '[' + (Get-Date -Format s) + '] ' + $m
    try {
        [System.IO.File]::AppendAllText($LogPath, $line + [Environment]::NewLine, $Utf8)
    } catch {
        $fb = Join-Path $env:TEMP 'jmail-defer-upgrade.log'
        try { [System.IO.File]::AppendAllText($fb, $line + [Environment]::NewLine, $Utf8) } catch { }
    }
    Write-Host $line
}

# Write the canonical updater timeline event into data\updater\update.log
# (same format as Rust log.rs: [UTC ISO8601] [EVENT] detail).
function Write-UpdateLog([string]$ev, [string]$detail) {
    try {
        if (-not [System.IO.Directory]::Exists($UpdaterDir)) {
            [void][System.IO.Directory]::CreateDirectory($UpdaterDir)
        }
        if ([System.IO.File]::Exists($UpdateLog)) {
            $fi = New-Object System.IO.FileInfo($UpdateLog)
            if ($fi.Length -ge 204800) {
                $rot = $UpdateLog + '.1'
                if ([System.IO.File]::Exists($rot)) { [System.IO.File]::Delete($rot) }
                [System.IO.File]::Move($UpdateLog, $rot)
            }
        }
        $ts = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
        $clean = ($detail -replace "`r?`n", ' ')
        [System.IO.File]::AppendAllText($UpdateLog, ('[' + $ts + '] [' + $ev + '] ' + $clean + [Environment]::NewLine), $Utf8)
    } catch {
        Write-Log ('step=update-log status=failed event=' + $ev + ' reason=' + ($_.Exception.Message -replace "`r?`n", ' '))
    }
}

# 仅对可重试的删除错误（拒绝访问 5 / 共享冲突 32 / 锁冲突 33）返回 true
function Test-RetryableRemoveError($err) {
    # [IO.File]::Delete 在 PowerShell 里抛 MethodInvocationException 包裹真实 IOException：
    # 必须沿 InnerException 链逐层看 HResult（0x80070005/20/21 → 低 16 位 5/32/33）
    $ex = $err.Exception
    for ($depth = 0; ($depth -lt 4) -and ($null -ne $ex); $depth++) {
        try { if ($ex -is [System.UnauthorizedAccessException]) { return $true } } catch { }
        $hresult = 0
        try { $hresult = [int64]$ex.HResult } catch { }
        $win32 = $hresult -band 0xFFFF
        if (($win32 -eq 5) -or ($win32 -eq 32) -or ($win32 -eq 33)) { return $true }
        $ex = $ex.InnerException
    }
    return $false
}

# 带退避重试的文件删除：成功/已不存在 → true；不可重试或耗尽 → false（并写日志）
function Remove-FileWithRetry([string]$path) {
    if (-not [System.IO.File]::Exists($path)) { return $true }
    for ($attempt = 0; $attempt -le $CleanupRetryDelaysMs.Count; $attempt++) {
        try {
            [System.IO.File]::Delete($path)
            if (-not [System.IO.File]::Exists($path)) {
                if ($attempt -gt 0) {
                    Write-Log ('step=cleanup-retry status=ok path=' + $path + ' attempts=' + ($attempt + 1))
                }
                return $true
            }
        } catch {
            $errNow = $_
            if (-not (Test-RetryableRemoveError $errNow)) {
                Write-Log ('step=cleanup-retry status=nonretryable path=' + $path + ' attempts=' + ($attempt + 1) + ' reason=' + ($errNow.Exception.Message -replace "`r?`n", ' '))
                return $false
            }
            if ($attempt -ge $CleanupRetryDelaysMs.Count) {
                Write-Log ('step=cleanup-retry status=exhausted path=' + $path + ' attempts=' + ($attempt + 1) + ' reason=' + ($errNow.Exception.Message -replace "`r?`n", ' '))
                return $false
            }
        }
        Start-Sleep -Milliseconds $CleanupRetryDelaysMs[$attempt]
    }
    return $false
}

function Show-Notify([string]$msg) {
    Write-Log ('step=notify msg=' + ($msg -replace "`r?`n", ' '))
    if ($NoUi) { return }
    try {
        $shell = New-Object -ComObject WScript.Shell
        [void]$shell.Popup($msg, 60, 'Jmail', 16)
    } catch {
        Write-Log ('step=notify status=failed reason=' + $_.Exception.Message)
    }
}

function Stop-Defer([string]$step, [string]$reason, [string]$userMsg) {
    Write-Log ('step=' + $step + ' status=failed reason=' + ($reason -replace "`r?`n", ' '))
    Write-Log ('defer-upgrade end result=failed step=' + $step)
    if ($userMsg) { Show-Notify $userMsg }
    exit 1
}

function Test-Writable {
    $probe = Join-Path $InstallDir ('.defer-write-probe-' + $PID + '.tmp')
    try {
        $fs = [System.IO.File]::Open($probe, [System.IO.FileMode]::CreateNew, [System.IO.FileAccess]::Write, [System.IO.FileShare]::None)
        $fs.WriteByte(0)
        $fs.Close()
        [System.IO.File]::Delete($probe)
        return $true
    } catch {
        try { if ([System.IO.File]::Exists($probe)) { [System.IO.File]::Delete($probe) } } catch { }
        return $false
    }
}

# Roll back: remove/quarantine the bad target, restore jmail.old.exe -> Jmail.exe.
# Verify restored file SHA256 equals the old exe SHA recorded before replacement.
function Invoke-Rollback([string]$after) {
    Write-Log ('step=rollback start after=' + $after)
    Write-UpdateLog 'ROLLBACK_STARTED' ('after=' + $after + ' target=' + $Target + ' old=' + $Old + ' old_sha_before=' + $Script:OldShaBefore)
    if (-not [System.IO.File]::Exists($Old)) {
        Write-Log ('step=rollback status=failed reason=old_backup_missing path=' + $Old)
        Write-UpdateLog 'SWAP_ROLLED_BACK' ('step=rollback status=failed reason=old_backup_missing after=' + $after)
        return $false
    }
    if ([System.IO.File]::Exists($Target)) {
        try {
            [System.IO.File]::Delete($Target)
        } catch {
            $bad = $Target + '.failed'
            try {
                if ([System.IO.File]::Exists($bad)) { [System.IO.File]::Delete($bad) }
                [System.IO.File]::Move($Target, $bad)
                Write-Log ('step=rollback quarantine=' + $bad)
            } catch {
                Write-Log ('step=rollback status=failed reason=cannot_clear_bad_target err=' + ($_.Exception.Message -replace "`r?`n", ' '))
                Write-UpdateLog 'SWAP_ROLLED_BACK' ('step=rollback status=failed reason=cannot_clear_bad_target after=' + $after)
                return $false
            }
        }
    }
    try {
        [System.IO.File]::Move($Old, $Target)
    } catch {
        Write-Log ('step=rollback status=failed reason=' + ($_.Exception.Message -replace "`r?`n", ' '))
        Write-UpdateLog 'SWAP_ROLLED_BACK' ('step=rollback status=failed reason=' + ($_.Exception.Message -replace "`r?`n", ' ') + ' after=' + $after)
        return $false
    }
    if (-not [System.IO.File]::Exists($Target)) {
        Write-Log 'step=rollback status=failed reason=target_missing_after_rollback'
        Write-UpdateLog 'SWAP_ROLLED_BACK' ('step=rollback status=failed reason=target_missing_after_rollback after=' + $after)
        return $false
    }
    if ($Script:OldShaBefore.Length -gt 0) {
        $rbSha = ''
        try {
            $rbSha = (Get-FileHash -LiteralPath $Target -Algorithm SHA256 -ErrorAction Stop).Hash.ToLowerInvariant()
        } catch {
            Write-Log ('step=rollback status=failed reason=restored_sha_read_error: ' + ($_.Exception.Message -replace "`r?`n", ' '))
            Write-UpdateLog 'SWAP_ROLLED_BACK' ('step=rollback status=failed reason=restored_sha_read_error after=' + $after)
            return $false
        }
        if ($rbSha -ne $Script:OldShaBefore) {
            Write-Log ('step=rollback status=failed reason=restored_sha_mismatch expected=' + $Script:OldShaBefore + ' actual=' + $rbSha)
            Write-UpdateLog 'SWAP_ROLLED_BACK' ('step=rollback status=failed reason=restored_sha_mismatch expected=' + $Script:OldShaBefore + ' actual=' + $rbSha + ' after=' + $after)
            return $false
        }
    }
    Write-Log ('step=rollback status=ok restored=' + $Target + ' sha256=' + $Script:OldShaBefore)
    Write-UpdateLog 'SWAP_ROLLED_BACK' ('step=rollback status=ok restored=' + $Target + ' sha256=' + $Script:OldShaBefore + ' after=' + $after)
    return $true
}

function Start-OldApp([string]$after) {
    try {
        $p = Start-Process -FilePath $Target -PassThru -ErrorAction Stop
        Write-Log ('step=rollback-launch status=ok pid=' + $p.Id + ' after=' + $after)
        Write-UpdateLog 'SWAP_STEP' ('step=rollback-launch status=ok pid=' + $p.Id + ' after=' + $after)
        return $true
    } catch {
        Write-Log ('step=rollback-launch status=failed reason=' + ($_.Exception.Message -replace "`r?`n", ' '))
        Write-UpdateLog 'SWAP_STEP' ('step=rollback-launch status=failed reason=' + ($_.Exception.Message -replace "`r?`n", ' ') + ' after=' + $after)
        return $false
    }
}

# Stop the unhealthy new process before restoring the old exe.
function Stop-NewProcess {
    $pidToStop = $Script:NewProcessId
    if ($pidToStop -le 0) { return }
    try {
        $null = Get-Process -Id $pidToStop -ErrorAction Stop
    } catch {
        Write-Log ('step=kill-new status=skipped reason=not_running pid=' + $pidToStop)
        return
    }
    try {
        & taskkill.exe /F /T /PID $pidToStop | Out-Null
        Start-Sleep -Milliseconds 800
    } catch {
        Write-Log ('step=kill-new status=failed reason=' + ($_.Exception.Message -replace "`r?`n", ' '))
    }
    try {
        $null = Get-Process -Id $pidToStop -ErrorAction Stop
        try {
            Stop-Process -Id $pidToStop -Force -ErrorAction Stop
            Start-Sleep -Milliseconds 500
        } catch {
            Write-Log ('step=kill-new status=failed reason=' + ($_.Exception.Message -replace "`r?`n", ' '))
        }
    } catch {
        Write-Log ('step=kill-new status=ok pid=' + $pidToStop)
    }
}

# Cleanup temp files (payload, pending, boot-ok, state, *.part). Never touches logs or jmail.old.exe.
function Remove-TempFiles {
    foreach ($tmpPath in @($New, $PendingPath, $BootOkPath, $StatePath)) {
        if ([System.IO.File]::Exists($tmpPath)) {
            if (-not (Remove-FileWithRetry $tmpPath)) {
                Write-Log ('step=cleanup-temp status=failed path=' + $tmpPath)
            }
        }
    }
    try {
        $updDir = Split-Path -Parent $New
        if ([System.IO.Directory]::Exists($updDir)) {
            $parts = Get-ChildItem -LiteralPath $updDir -Filter '*.part' -File -ErrorAction Stop
            foreach ($part in $parts) {
                if (-not (Remove-FileWithRetry $part.FullName)) {
                    Write-Log ('step=cleanup-temp status=failed path=' + $part.FullName)
                }
            }
        }
        Write-Log 'step=cleanup-temp status=ok'
    } catch {
        Write-Log ('step=cleanup-temp status=failed reason=' + ($_.Exception.Message -replace "`r?`n", ' '))
    }
}

# Read boot-ok.json and check it belongs to THIS upgrade (upgrade_id + sha256).
function Test-BootAck {
    if (-not [System.IO.File]::Exists($BootOkPath)) { return $false }
    $ack = $null
    try {
        $ack = Get-Content -LiteralPath $BootOkPath -Raw -Encoding UTF8 | ConvertFrom-Json
    } catch {
        return $false
    }
    if ($null -eq $ack) { return $false }
    $ackId = '' + $ack.upgrade_id
    $ackSha = ('' + $ack.sha256).ToLowerInvariant()
    if (($ackId -eq $UpgradeId) -and ($ackSha -eq $ExpectedSha256)) { return $true }
    return $false
}

Write-Log ('defer-upgrade start ver=' + $ExpectedVersion + ' pid=' + $OldPid + ' elevated=' + $Elevated + ' script=' + $PSCommandPath + ' mode=independent-updater upgrade_id=' + $UpgradeId)
Write-UpdateLog 'UPDATER_START' ('version=' + $ExpectedVersion + ' sha256=' + $ExpectedSha256 + ' upgrade_id=' + $UpgradeId + ' old_pid=' + $OldPid + ' target=' + $Target + ' exe_pid=' + $PID)

# 0) SHA256 主判据前置（fail-closed）：期望 SHA 缺失/非法 → 拒绝替换，当前版本保持原样
if ($ExpectedSha256 -notmatch '^[0-9a-f]{64}$') {
    Write-UpdateLog 'SWAP_VERIFY_FAILED' ('step=payload-verify status=failed reason=expected_sha_missing_or_invalid value=' + $ExpectedSha256)
    Write-UpdateLog 'SWAP_FAILED' '期望 SHA256 缺失或非法，拒绝替换；当前版本保持原样'
    Stop-Defer 'verify_payload' 'expected_sha_missing_or_invalid' (__MSG_VERIFY_FAILED__)
}

# 1) 写权限探测（目录不可写 → 尝试提权一次；已提权/被禁则明确失败并提示用户）
if (-not (Test-Writable)) {
    Write-Log ('step=writecheck status=failed dir=' + $InstallDir)
    if ((-not $Elevated) -and (-not $NoElevate)) {
        Write-Log 'step=elevate status=requesting'
        try {
            $argStr = '-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "' + $PSCommandPath + '" -OldPid ' + $OldPid + ' -Elevated'
            if ($NoUi) { $argStr = $argStr + ' -NoUi' }
            if ($HealthTimeoutSec -gt 0) { $argStr = $argStr + ' -HealthTimeoutSec ' + $HealthTimeoutSec }
            $elev = Start-Process -FilePath 'powershell.exe' -Verb RunAs -ArgumentList $argStr -PassThru -ErrorAction Stop
            Write-Log ('step=elevate status=started pid=' + $elev.Id)
            Write-Log 'defer-upgrade end result=handed_off_to_elevated step=elevate'
            exit 0
        } catch {
            Write-Log ('step=elevate status=failed reason=' + ($_.Exception.Message -replace "`r?`n", ' '))
        }
    }
    Write-UpdateLog 'SWAP_FAILED' ('step=writecheck status=failed reason=install_dir_not_writable dir=' + $InstallDir)
    Stop-Defer 'writecheck' 'install_dir_not_writable' (__MSG_NOT_WRITABLE__)
}
Write-Log 'step=writecheck status=ok'

# 2) 等待旧进程退出；30 秒后 taskkill 兜底；仍存活则中止
if ($OldPid -gt 0) {
    $deadline = (Get-Date).AddSeconds(30)
    $alive = $true
    while ((Get-Date) -lt $deadline) {
        try { $null = Get-Process -Id $OldPid -ErrorAction Stop } catch { $alive = $false; break }
        Start-Sleep -Milliseconds 500
    }
    if ($alive) {
        try { $null = Get-Process -Id $OldPid -ErrorAction Stop } catch { $alive = $false }
    }
    if ($alive) {
        Write-Log ('step=kill start pid=' + $OldPid)
        try {
            $tk = Start-Process -FilePath 'taskkill.exe' -ArgumentList '/F', '/PID', $OldPid -WindowStyle Hidden -Wait -PassThru -ErrorAction Stop
            Write-Log ('step=kill exit=' + $tk.ExitCode)
        } catch {
            Write-Log ('step=kill status=failed reason=' + ($_.Exception.Message -replace "`r?`n", ' '))
        }
        Start-Sleep -Milliseconds 800
        try { $null = Get-Process -Id $OldPid -ErrorAction Stop } catch { $alive = $false }
        if ($alive) {
            Write-UpdateLog 'SWAP_FAILED' ('step=wait status=failed reason=old_process_still_alive pid=' + $OldPid)
            Stop-Defer 'wait' 'old_process_still_alive' (__MSG_STILL_RUNNING__)
        }
    }
    Write-Log 'step=wait status=ok'
} else {
    Write-Log 'step=wait status=skipped reason=no_pid'
}

# 3) 回滚基准：target 必须存在，记录旧 exe SHA256（回滚后比对用）
if (-not [System.IO.File]::Exists($Target)) {
    Write-UpdateLog 'SWAP_FAILED' ('step=check status=failed reason=target_missing_before_update target=' + $Target)
    Stop-Defer 'check' 'target_missing_before_update' (__MSG_TARGET_MISSING__)
}
try {
    $Script:OldShaBefore = (Get-FileHash -LiteralPath $Target -Algorithm SHA256 -ErrorAction Stop).Hash.ToLowerInvariant()
} catch {
    $err = $_.Exception.Message -replace "`r?`n", ' '
    Write-UpdateLog 'SWAP_FAILED' ('step=check status=failed reason=old_sha_read_error: ' + $err)
    Stop-Defer 'check' ('old_sha_read_error: ' + $err) (__MSG_VERIFY_FAILED__)
}
Write-Log ('step=check status=ok target_sha_before=' + $Script:OldShaBefore)

# 4) 载荷存在性 + 载荷 SHA256（独立进程读取磁盘载荷；主判据；不符拒绝替换）
if (-not [System.IO.File]::Exists($New)) {
    Write-UpdateLog 'SWAP_FAILED' 'step=check status=failed reason=new_payload_missing'
    Stop-Defer 'check' 'new_payload_missing' (__MSG_PAYLOAD_MISSING__)
}
try {
    $payloadSha = (Get-FileHash -LiteralPath $New -Algorithm SHA256 -ErrorAction Stop).Hash.ToLowerInvariant()
} catch {
    $err = $_.Exception.Message -replace "`r?`n", ' '
    Write-UpdateLog 'SHA_MISMATCH' ('step=payload-verify status=failed reason=payload_sha_read_error: ' + $err)
    Write-UpdateLog 'SWAP_VERIFY_FAILED' ('step=payload-verify status=failed reason=payload_sha_read_error: ' + $err)
    Write-UpdateLog 'SWAP_FAILED' '载荷 SHA256 读取失败，拒绝替换；当前版本保持原样'
    Stop-Defer 'verify_payload' ('payload_sha_read_error: ' + $err) (__MSG_VERIFY_FAILED__)
}
if ($payloadSha -ne $ExpectedSha256) {
    Write-UpdateLog 'SHA_MISMATCH' ('step=payload-verify expected=' + $ExpectedSha256 + ' actual=' + $payloadSha + ' path=' + $New)
    Write-UpdateLog 'SWAP_VERIFY_FAILED' ('step=payload-verify status=failed reason=sha_mismatch expected_sha256=' + $ExpectedSha256 + ' actual_sha256=' + $payloadSha)
    Write-UpdateLog 'SWAP_FAILED' '载荷 SHA256 与期望不符，拒绝替换；当前版本保持原样'
    Stop-Defer 'verify_payload' ('payload_sha_mismatch expected=' + $ExpectedSha256 + ' actual=' + $payloadSha) (__MSG_VERIFY_FAILED__)
}
Write-Log ('step=payload-verify status=ok sha256=' + $payloadSha)

# 5) 陈旧残留清理（失败即中止，当前程序保持原样；仅对可重试错误退避重试）
if ([System.IO.File]::Exists($Old)) {
    $oldGone = $false
    $lastOldErr = ''
    for ($i = 0; $i -le $CleanupRetryDelaysMs.Count; $i++) {
        try {
            Remove-Item -LiteralPath $Old -Force -ErrorAction Stop
            $oldGone = $true
            break
        } catch {
            $errNow = $_
            $lastOldErr = $errNow.Exception.Message -replace "`r?`n", ' '
            if (-not (Test-RetryableRemoveError $errNow)) { break }
            if ($i -ge $CleanupRetryDelaysMs.Count) { break }
            Start-Sleep -Milliseconds $CleanupRetryDelaysMs[$i]
        }
    }
    if (-not $oldGone -and (-not [System.IO.File]::Exists($Old))) { $oldGone = $true }
    if (-not $oldGone) {
        if ($lastOldErr.Length -eq 0) { $lastOldErr = 'stale_old_still_exists' }
        Write-UpdateLog 'SWAP_FAILED' ('step=delete-old status=failed reason=stale_old_delete_failed: ' + $lastOldErr)
        Stop-Defer 'delete' ('stale_old_delete_failed: ' + $lastOldErr) (__MSG_DELETE_FAILED__)
    }
    Write-Log ('step=delete status=ok path=' + $Old)
    Write-UpdateLog 'SWAP_STEP' ('step=delete-old status=ok path=' + $Old)
} else {
    Write-Log 'step=delete status=skipped reason=absent'
}

# 6) 旧 exe → jmail.old.exe
if (-not [System.IO.File]::Exists($Target)) {
    Write-UpdateLog 'SWAP_FAILED' 'step=rename status=failed reason=target_missing_before_rename'
    Stop-Defer 'rename' 'target_missing_before_rename' (__MSG_RENAME_FAILED__)
}
try {
    Rename-Item -LiteralPath $Target -NewName (Split-Path -Leaf $Old) -ErrorAction Stop
} catch {
    $err = $_.Exception.Message -replace "`r?`n", ' '
    Write-UpdateLog 'SWAP_STEP' ('step=rename status=failed err=' + $err)
    Write-UpdateLog 'SWAP_FAILED' ('旧 exe 改名失败: ' + $err)
    Stop-Defer 'rename' ('rename_failed: ' + $err) (__MSG_RENAME_FAILED__)
}
if ((-not [System.IO.File]::Exists($Old)) -or [System.IO.File]::Exists($Target)) {
    $rb = Invoke-Rollback 'rename-postcondition'
    Write-UpdateLog 'SWAP_FAILED' ('step=rename status=failed reason=rename_postcondition_failed rollback=' + $rb)
    Stop-Defer 'rename' ('rename_postcondition_failed rollback=' + $rb) (__MSG_RENAME_FAILED__)
}
Write-Log ('step=rename status=ok from=' + $Target + ' to=' + $Old)
Write-UpdateLog 'SWAP_STEP' ('step=rename status=ok from=' + $Target + ' to=' + $Old)

# 7) 新 exe → target（失败回滚 old→target，不拉起）
$placed = $false
$lastMoveErr = ''
for ($i = 0; $i -lt 6; $i++) {
    try {
        Move-Item -LiteralPath $New -Destination $Target -Force -ErrorAction Stop
        $placed = $true
        break
    } catch {
        $lastMoveErr = $_.Exception.Message -replace "`r?`n", ' '
        Start-Sleep -Milliseconds 400
    }
}
if ((-not $placed) -or (-not [System.IO.File]::Exists($Target))) {
    Write-UpdateLog 'SWAP_STEP' ('step=move status=failed err=' + $lastMoveErr)
    $rb = Invoke-Rollback 'move'
    Write-UpdateLog 'SWAP_FAILED' ('新 exe 顶替失败；回滚=' + $rb + '；err=' + $lastMoveErr)
    Stop-Defer 'move' ('move_failed: ' + $lastMoveErr + ' rollback=' + $rb) (__MSG_MOVE_FAILED__)
}
Write-Log ('step=move status=ok from=' + $New + ' to=' + $Target)
Write-UpdateLog 'SWAP_STEP' ('step=move status=ok to=' + $Target)

# 8) 校验落位后的磁盘文件（独立进程读取）：SHA256 为主判据，PE 版本为辅助
$actualVersion = ''
$productVersion = ''
$actualSha = ''
try {
    $vi = (Get-Item -LiteralPath $Target).VersionInfo
    $actualVersion = ('' + $vi.FileVersion).Trim()
    $productVersion = ('' + $vi.ProductVersion).Trim()
} catch {
    Write-Log ('step=verify status=failed reason=version_read_error: ' + ($_.Exception.Message -replace "`r?`n", ' '))
}
$versionOk = ($actualVersion -eq $ExpectedVersion) -or ($actualVersion -eq ($ExpectedVersion + '.0')) -or ($productVersion -eq $ExpectedVersion) -or ($productVersion -eq ($ExpectedVersion + '.0'))
$shaOk = $false
try {
    $actualSha = (Get-FileHash -LiteralPath $Target -Algorithm SHA256 -ErrorAction Stop).Hash.ToLowerInvariant()
    $shaOk = ($actualSha -eq $ExpectedSha256)
} catch {
    Write-Log ('step=verify status=failed reason=sha_read_error: ' + ($_.Exception.Message -replace "`r?`n", ' '))
}
if (-not $shaOk) {
    $why = 'sha256_mismatch expected_sha256=' + $ExpectedSha256 + ' actual_sha256=' + $actualSha + ' actual_version=' + $actualVersion
    Write-Log ('step=verify status=failed ' + $why)
    Write-UpdateLog 'SWAP_VERIFY_FAILED' ('target=' + $Target + ' ' + $why + ' result=sha_mismatch')
    $rb = Invoke-Rollback 'verify'
    $oldLaunch = $false
    if ($rb) { $oldLaunch = Start-OldApp 'verify' }
    Write-UpdateLog 'SWAP_FAILED' ('替换后 SHA256 校验失败；回滚=' + $rb + '；旧版启动=' + $oldLaunch + '；未拉起新版')
    Stop-Defer 'verify' ($why + ' rollback=' + $rb + ' old_launched=' + $oldLaunch) (__MSG_VERIFY_FAILED__)
}
if (-not $versionOk) {
    $why = 'version_mismatch expected_version=' + $ExpectedVersion + ' actual_version=' + $actualVersion + ' product_version=' + $productVersion + ' actual_sha256=' + $actualSha
    Write-Log ('step=verify status=failed ' + $why)
    Write-UpdateLog 'SWAP_VERIFY_FAILED' ('target=' + $Target + ' ' + $why + ' result=version_mismatch')
    $rb = Invoke-Rollback 'verify'
    $oldLaunch = $false
    if ($rb) { $oldLaunch = Start-OldApp 'verify' }
    Write-UpdateLog 'SWAP_FAILED' ('替换后版本校验失败；回滚=' + $rb + '；旧版启动=' + $oldLaunch + '；未拉起新版')
    Stop-Defer 'verify' ($why + ' rollback=' + $rb + ' old_launched=' + $oldLaunch) (__MSG_VERIFY_FAILED__)
}
Write-Log ('step=verify status=ok version=' + $actualVersion + ' product_version=' + $productVersion + ' sha256=' + $actualSha)
Write-Log ('replaced ver=' + $ExpectedVersion + ' fileversion=' + $actualVersion + ' sha256=' + $actualSha + ' mode=independent-updater')
Write-UpdateLog 'SWAP_VERIFY_OK' ('target=' + $Target + ' sha256=' + $actualSha + ' file_version=' + $actualVersion + ' expected_version=' + $ExpectedVersion + ' mode=independent-updater process=' + $PID)
Write-UpdateLog 'SWAP_OK' ('new version ' + $ExpectedVersion + ' 落位并校验通过（独立 updater 进程） ' + $Target)

# 9) 写 pending-upgrade.json（新进程 --upgraded 回执 + boot-ok 的期望值），清理旧 boot-ok
try {
    if (-not [System.IO.Directory]::Exists($UpdaterDir)) {
        [void][System.IO.Directory]::CreateDirectory($UpdaterDir)
    }
    if ([System.IO.File]::Exists($BootOkPath)) { [System.IO.File]::Delete($BootOkPath) }
    $pendingObj = @{
        upgrade_id = $UpgradeId
        version = $ExpectedVersion
        sha256 = $ExpectedSha256
        target = $Target
        pid = $PID
        created_at = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
    }
    $pendingJson = $pendingObj | ConvertTo-Json -Depth 10
    [System.IO.File]::WriteAllText($PendingPath, $pendingJson, $Utf8)
} catch {
    $err = $_.Exception.Message -replace "`r?`n", ' '
    Write-Log ('step=pending-write status=failed reason=' + $err)
    Write-UpdateLog 'SWAP_LAUNCH_FAILED' ('pending_write_failed: ' + $err)
    $rb = Invoke-Rollback 'pending-write'
    $oldLaunch = $false
    if ($rb) { $oldLaunch = Start-OldApp 'pending-write' }
    Write-UpdateLog 'SWAP_FAILED' ('写 pending 回执失败；回滚=' + $rb + '；旧版启动=' + $oldLaunch)
    Stop-Defer 'launch' ('pending_write_failed: ' + $err + ' rollback=' + $rb) (__MSG_LAUNCH_FAILED__)
}
Write-Log ('step=pending-write status=ok upgrade_id=' + $UpgradeId)

# 10) 启动新版（--upgraded <ver> --upgrade-id <id>）；启动失败 → 回滚并启动旧版
try {
    $proc = Start-Process -FilePath $Target -ArgumentList '--upgraded', $ExpectedVersion, '--upgrade-id', $UpgradeId -PassThru -ErrorAction Stop
    $Script:NewProcessId = $proc.Id
} catch {
    $err = $_.Exception.Message -replace "`r?`n", ' '
    Write-Log ('step=launch status=failed reason=' + $err)
    Write-UpdateLog 'SWAP_LAUNCH_FAILED' ('version=' + $ExpectedVersion + ' target=' + $Target + ' err=' + $err)
    $rb = Invoke-Rollback 'launch'
    $oldLaunch = $false
    if ($rb) { $oldLaunch = Start-OldApp 'launch' }
    Write-UpdateLog 'SWAP_FAILED' ('新版本启动失败；回滚=' + $rb + '；旧版启动=' + $oldLaunch + '；' + $err)
    Stop-Defer 'launch' ('launch_failed: ' + $err + ' rollback=' + $rb + ' old_launched=' + $oldLaunch) (__MSG_LAUNCH_FAILED__)
}
Write-Log ('step=launch status=ok pid=' + $Script:NewProcessId)
Write-UpdateLog 'LAUNCH_OK' ('version=' + $ExpectedVersion + ' pid=' + $Script:NewProcessId + ' upgrade_id=' + $UpgradeId)
Write-UpdateLog 'SWAP_STEP' ('step=launch status=ok pid=' + $Script:NewProcessId)

# 11) 健康确认：等新进程写 boot-ok.json（upgrade_id+sha256 匹配）；超时/新进程未回执即退出 → 回滚
$timeoutMs = $HealthTimeoutMsDefault
if ($HealthTimeoutSec -gt 0) { $timeoutMs = $HealthTimeoutSec * 1000 }
$healthStart = Get-Date
$healthDeadline = $healthStart.AddMilliseconds($timeoutMs)
Write-UpdateLog 'HEALTH_WAIT' ('timeout_ms=' + $timeoutMs + ' upgrade_id=' + $UpgradeId + ' pid=' + $Script:NewProcessId + ' version=' + $ExpectedVersion)
Write-Log ('step=health wait timeout_ms=' + $timeoutMs)
$healthy = $false
$healthReason = ''
while ((Get-Date) -lt $healthDeadline) {
    if (Test-BootAck) { $healthy = $true; break }
    $aliveNow = $true
    try { $null = Get-Process -Id $Script:NewProcessId -ErrorAction Stop } catch { $aliveNow = $false }
    if (-not $aliveNow) {
        $healthReason = 'new_process_exited_without_boot_ack'
        break
    }
    Start-Sleep -Milliseconds 500
}
if ((-not $healthy) -and (Test-BootAck)) { $healthy = $true }
if ((-not $healthy) -and ($healthReason.Length -eq 0)) { $healthReason = 'boot_ack_timeout' }

if ($healthy) {
    $elapsedMs = [int]((Get-Date) - $healthStart).TotalMilliseconds
    Write-Log ('step=health status=ok upgrade_id=' + $UpgradeId + ' elapsed_ms=' + $elapsedMs)
    Write-UpdateLog 'HEALTH_OK' ('version=' + $ExpectedVersion + ' sha256=' + $ExpectedSha256 + ' upgrade_id=' + $UpgradeId + ' pid=' + $Script:NewProcessId + ' elapsed_ms=' + $elapsedMs)
    Write-UpdateLog 'COMPLETE_OK' ('version=' + $ExpectedVersion + ' verified sha256=' + $ExpectedSha256 + ' via=independent-updater health=ok')
    if (Remove-FileWithRetry $Old) {
        Write-Log 'step=cleanup-old status=ok'
        Write-UpdateLog 'OLD_CLEANED' ('path=' + $Old)
    } else {
        Write-Log ('step=cleanup-old status=failed reason=old_delete_failed_or_timeout path=' + $Old)
        Write-UpdateLog 'OLD_CLEAN_FAILED' ('path=' + $Old + ' reason=old_delete_failed_or_timeout（留待下次启动清理）')
        Write-UpdateLog 'SWAP_STEP' ('step=cleanup-old status=deferred path=' + $Old)
    }
    Remove-TempFiles
    Write-UpdateLog 'UPDATER_DONE' ('result=ok version=' + $ExpectedVersion + ' upgrade_id=' + $UpgradeId + ' health=ok')
    Write-Log 'defer-upgrade end result=ok'
    exit 0
}

# 健康确认失败：杀新进程 → 回滚 old→target → 启动旧版 → 记录真实原因
Write-Log ('step=health status=failed reason=' + $healthReason)
Write-UpdateLog 'HEALTH_FAIL' ('reason=' + $healthReason + ' version=' + $ExpectedVersion + ' upgrade_id=' + $UpgradeId + ' pid=' + $Script:NewProcessId + ' timeout_ms=' + $timeoutMs)
Stop-NewProcess
$rb = Invoke-Rollback 'health'
$oldLaunch = $false
if ($rb) { $oldLaunch = Start-OldApp 'health' }
Remove-TempFiles
Write-UpdateLog 'SWAP_FAILED' ('健康确认失败（' + $healthReason + '）；回滚=' + $rb + '；旧版启动=' + $oldLaunch + '；未确认新版本可用')
Write-UpdateLog 'UPDATER_DONE' ('result=failed reason=' + $healthReason + ' rollback=' + $rb + ' old_launched=' + $oldLaunch)
Stop-Defer 'health' ($healthReason + ' rollback=' + $rb + ' old_launched=' + $oldLaunch) (__MSG_HEALTH_FAILED__)
"#;

/// 独立 updater 脚本（UTF-8 BOM 运行时生成；日志落 exe 旁 defer-upgrade.log，事件同时写
/// data\updater\update.log）：载荷 SHA256 复核 → 等旧 PID ≤30s → 旧 exe→old → 新 exe→target →
/// 落位文件 SHA256（主判据）+ PE 版本（辅助）→ 启动新版 → 等 boot-ok（默认 75s）→
/// 成功清理 / 失败回滚 old→target 并启动旧版。
#[allow(clippy::too_many_arguments)]
pub fn build_defer_ps1(
    target: &Path,
    old: &Path,
    new: &Path,
    version: &str,
    expected_sha256: Option<&str>,
    data_dir: &Path,
    upgrade_id: &str,
    health_timeout_ms: u64,
) -> String {
    let q = |p: &Path| ps_quote(&p.to_string_lossy());
    let version = version.replace(['\r', '\n', '\''], "");
    let sha = expected_sha256.unwrap_or("").trim().to_ascii_lowercase().replace(['\r', '\n'], "");
    let upgrade_id = upgrade_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect::<String>();
    let health = if health_timeout_ms == 0 { 1 } else { health_timeout_ms };
    let mut s = String::from("\u{feff}");
    s.push_str(
        &DEFER_TEMPLATE
            .replace("__TARGET__", &q(target))
            .replace("__OLD__", &q(old))
            .replace("__NEW__", &q(new))
            .replace("__DATA_DIR__", &q(data_dir))
            .replace("__VERSION__", &ps_quote(&version))
            .replace("__SHA__", &sha)
            .replace("__UPGRADE_ID__", &upgrade_id)
            .replace("__HEALTH_TIMEOUT_MS__", &health.to_string())
            .replace(
                "__MSG_NOT_WRITABLE__",
                &ps_quote(
                    "Jmail 升级失败：安装目录不可写，且未能以管理员权限重试。请右键以管理员身份运行 Jmail，或把程序安装到可写目录后重新升级。当前版本保持原样。",
                ),
            )
            .replace(
                "__MSG_STILL_RUNNING__",
                &ps_quote(
                    "Jmail 升级失败：旧进程未能结束，无法替换程序文件。请退出 Jmail 后重新打开并再次升级。当前版本保持原样。",
                ),
            )
            .replace(
                "__MSG_DELETE_FAILED__",
                &ps_quote(
                    "Jmail 升级失败：旧的备份文件 jmail.old.exe 无法清理（可能被占用或权限不足），当前版本保持原样。请重启电脑后重试升级。",
                ),
            )
            .replace(
                "__MSG_PAYLOAD_MISSING__",
                &ps_quote("Jmail 升级失败：未找到更新包文件，当前版本保持原样。请重新下载更新。"),
            )
            .replace(
                "__MSG_TARGET_MISSING__",
                &ps_quote("Jmail 升级失败：未找到当前程序文件，当前版本保持原样。请重新安装 Jmail。"),
            )
            .replace(
                "__MSG_RENAME_FAILED__",
                &ps_quote(
                    "Jmail 升级失败：无法改名当前程序文件（可能被占用或权限不足），当前版本保持原样。请退出 Jmail 后重试，或以管理员身份运行。",
                ),
            )
            .replace(
                "__MSG_MOVE_FAILED__",
                &ps_quote(
                    "Jmail 升级失败：无法写入新版本程序，已恢复原来的版本。请关闭占用该目录的程序（杀毒软件/资源管理器）后重试，或以管理员身份运行。",
                ),
            )
            .replace(
                "__MSG_VERIFY_FAILED__",
                &ps_quote(
                    "Jmail 升级失败：更新包或替换后的程序校验不符（SHA256/版本），已拒绝本次升级；程序文件未改动或已恢复为原来的版本，未启动新版。请重新下载更新包后重试。",
                ),
            )
            .replace(
                "__MSG_LAUNCH_FAILED__",
                &ps_quote(
                    "Jmail 升级失败：新版本无法启动，已回滚并重新启动原来的版本。请稍后重试升级。",
                ),
            )
            .replace(
                "__MSG_HEALTH_FAILED__",
                &ps_quote(
                    "Jmail 升级失败：新版本启动后未通过健康确认，已自动回滚并重新启动原来的版本。请稍后重试升级。",
                ),
            ),
    );
    s
}

/// 独立 updater 进程派发（powershell -File；隐藏窗口；-OldPid 显式绑定参数）。
fn spawn_updater_process(script: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        Command::new("powershell")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File"])
            .arg(script)
            .arg("-OldPid")
            .arg(std::process::id().to_string())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("powershell 派发失败: {e}"))?;
    }
    #[cfg(not(windows))]
    {
        let _ = script;
        return Err("独立 updater 仅支持 Windows".to_string());
    }
    Ok(())
}

/// 启动自愈：检测并清理 jmail.old.exe 残留（新版已正常运行的证明成立时调用；
/// 0.8.18 的独立 updater 在健康确认成功后自行清理，本函数服务旧版 updater 升级链
/// 兼容路径 + 下次启动的“留待下次”重试路径）。
/// 互斥量消失 ≠ 旧进程所有句柄释放完：先短暂沉降，再对 5/32/33（拒绝访问/共享冲突/
/// 锁冲突）按退避表重试至成功或耗尽（≈8s）。成功/已不存在 → OLD_CLEANED；
/// 耗尽或不可重试 → OLD_CLEAN_FAILED（留待下次启动重试；下次升级的独立 updater
/// 第 5 步也会带重试清理陈旧 old）。绝不 MoveFileEx 强延迟。
pub fn cleanup_stale_old(target_dir: &Path, log: &dyn Fn(&str, &str)) {
    let old = target_dir.join(OLD_NAME);
    if !old.exists() {
        return;
    }
    // 不贴着旧进程退出瞬间删：等待旧进程句柄释放沉降窗口
    std::thread::sleep(Duration::from_millis(OLD_CLEANUP_SETTLE_MS));
    if !old.exists() {
        return;
    }
    let outcome = remove_file_with_retry(
        &old,
        |p| std::fs::remove_file(p),
        |d| std::thread::sleep(d),
        OLD_CLEANUP_RETRY_DELAYS_MS,
    );
    match &outcome {
        RemoveOutcome::Removed { attempts } => log(
            super::log::events::OLD_CLEANED,
            &format!("残留 {} 已清理 (attempts={attempts})", old.display()),
        ),
        RemoveOutcome::NotFound { attempts } => log(
            super::log::events::OLD_CLEANED,
            &format!(
                "残留 {} 已不存在（视为已清理, attempts={attempts}）",
                old.display()
            ),
        ),
        RemoveOutcome::NonRetryable { attempts, error } => log(
            super::log::events::OLD_CLEAN_FAILED,
            &format!(
                "残留清理失败（留待下次启动重试, nonretryable）: {error} (attempts={attempts})"
            ),
        ),
        RemoveOutcome::RetriesExhausted {
            attempts,
            last_error,
        } => log(
            super::log::events::OLD_CLEAN_FAILED,
            &format!(
                "残留清理失败（留待下次启动重试, retries_exhausted）: {last_error} (attempts={attempts})"
            ),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn w42_plan_paths_shape() {
        let payload = Path::new("C:\\d\\update\\jmail.new.exe");
        let p = plan_paths(payload);
        assert!(p.old_exe.file_name().unwrap() == "jmail.old.exe");
        assert!(p.new_exe == payload);
        assert_eq!(p.target.parent(), p.current_exe.parent());
        assert_eq!(updater_script_path(&p.target).file_name().unwrap(), "defer-upgrade.ps1");
    }

    fn fixture_ps1() -> String {
        build_defer_ps1(
            Path::new("C:\\app\\Jmail.exe"),
            Path::new("C:\\app\\jmail.old.exe"),
            Path::new("C:\\app\\data\\update\\jmail.new.exe"),
            "9.9.9",
            Some(&"abcdef0123456789".repeat(4)),
            Path::new("C:\\app\\data"),
            "up-abc123",
            75000,
        )
    }

    #[test]
    fn w42_defer_ps1_shape_and_no_silent_swallow() {
        let s = fixture_ps1();
        assert!(s.starts_with('\u{feff}'), "运行时生成脚本带 UTF-8 BOM（PS5.1 中文提示）");
        assert!(!s.contains("SilentlyContinue"), "不得吞错（假成功根因）");
        assert!(s.contains("$ErrorActionPreference = 'Stop'"));
        assert!(s.contains("Rename-Item -LiteralPath $Target"));
        assert!(s.contains("Move-Item -LiteralPath $New"));
        assert!(s.contains("Remove-Item -LiteralPath $Old"));
        assert!(s.contains("--upgraded"));
        assert!(s.contains("--upgrade-id"));
        assert!(s.contains("-Verb RunAs"), "写失败提权");
        assert!(s.contains("Get-FileHash"), "SHA256 为主判据");
        assert!(s.contains("VersionInfo") && s.contains(".FileVersion"), "PE 版本辅助校验");
        assert!(s.contains("replaced ver="), "校验通过才记 replaced");
        assert!(s.contains("result=failed") && s.contains("result=ok"));
        for step in ["step=writecheck", "step=delete", "step=rename", "step=move", "step=verify", "step=rollback", "step=launch", "step=health", "step=payload-verify"] {
            assert!(s.contains(step), "缺日志步骤 {step}");
        }
        assert!(s.contains("'9.9.9'"));
        assert!(s.contains("'abcdef0123"));
        assert!(s.contains("$UpgradeId = 'up-abc123'"));
        assert!(s.contains("$DataDir = 'C:\\app\\data'"));
        assert!(s.contains("$HealthTimeoutMsDefault = 75000"));
        for ph in ["__TARGET__", "__OLD__", "__NEW__", "__VERSION__", "__SHA__", "__MSG_", "__DATA_DIR__", "__UPGRADE_ID__", "__HEALTH_TIMEOUT_MS__"] {
            assert!(!s.contains(ph), "未替换占位符 {ph}");
        }
    }

    #[test]
    fn w42_defer_ps1_is_independent_updater_with_health_and_rollback() {
        let s = fixture_ps1();
        // 校验在独立进程内对落位文件做 SHA（主判据）+ PE 版本（辅助）
        assert!(s.contains("$actualSha = (Get-FileHash -LiteralPath $Target -Algorithm SHA256"), "落位文件 SHA256 校验");
        assert!(s.contains("$script:OldShaBefore") || s.contains("$Script:OldShaBefore"), "记录旧 exe SHA 以验证回滚");
        // 健康确认 boot-ok + 超时
        assert!(s.contains("pending-upgrade.json"));
        assert!(s.contains("boot-ok.json"));
        assert!(s.contains("Test-BootAck"));
        assert!(s.contains("HEALTH_WAIT"));
        assert!(s.contains("HEALTH_OK"));
        assert!(s.contains("HEALTH_FAIL"));
        assert!(s.contains("boot_ack_timeout"));
        assert!(s.contains("new_process_exited_without_boot_ack"));
        // 失败自动回滚并启动旧版
        assert!(s.contains("ROLLBACK_STARTED"));
        assert!(s.contains("SWAP_ROLLED_BACK"));
        assert!(s.contains("Start-OldApp"));
        assert!(s.contains("step=rollback-launch"));
        // 成功清理 old + 临时文件
        assert!(s.contains("OLD_CLEANED"));
        assert!(s.contains("COMPLETE_OK"));
        assert!(s.contains("Remove-TempFiles"));
        // 载荷 SHA 拒绝替换（fail-closed）
        assert!(s.contains("payload_sha_mismatch"));
        assert!(s.contains("expected_sha_missing_or_invalid"));
        // 独立进程自身事件日志
        assert!(s.contains("update.log"));
        assert!(s.contains("UPDATER_START"));
        assert!(s.contains("UPDATER_DONE"));
        // Write-Log 不得把日志行写进函数返回值管道（否则 $rb = Invoke-Rollback 被日志污染）
        assert!(s.contains("Write-Host $line"), "日志走 Host 流，避免污染函数返回值");
        assert!(!s.contains("Write-Output $line"));
        // 绝不出现旧进程同路径 PE 作为通过条件：脚本不含 swap_and_relaunch 等 Rust 路径
        assert!(!s.contains("SWAP_OLD_RENAME_RETRY"));
    }

    #[test]
    fn w42_defer_ps1_rejects_missing_sha_fail_closed() {
        let s = build_defer_ps1(
            Path::new("C:\\app\\Jmail.exe"),
            Path::new("C:\\app\\jmail.old.exe"),
            Path::new("C:\\app\\data\\update\\jmail.new.exe"),
            "0.8.18",
            None,
            Path::new("C:\\app\\data"),
            "up-1",
            75000,
        );
        assert!(s.contains("$ExpectedSha256 = ''"));
        assert!(s.contains("expected_sha_missing_or_invalid"), "空 SHA fail-closed 拒绝替换");
    }

    #[test]
    fn w42_defer_ps1_quotes_single_quote_paths() {
        let s = build_defer_ps1(
            Path::new("C:\\a'b\\Jmail.exe"),
            Path::new("C:\\a'b\\jmail.old.exe"),
            Path::new("C:\\d\\jmail.new.exe"),
            "0.8.14",
            None,
            Path::new("C:\\a'b\\data"),
            "up-x",
            75000,
        );
        assert!(s.contains("C:\\a''b\\Jmail.exe"));
        assert!(s.contains("C:\\a''b\\data"));
    }

    #[test]
    fn w42_spawn_updater_refuses_bad_sha_without_spawning() {
        let dir = std::env::temp_dir().join(format!("jmail-w42-spawn-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let paths = SwapPaths {
            current_exe: dir.join("Jmail.exe"),
            old_exe: dir.join("jmail.old.exe"),
            new_exe: dir.join("data").join("update").join("jmail.new.exe"),
            target: dir.join("Jmail.exe"),
        };
        let hits = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let h2 = hits.clone();
        let log = move |_e: &str, _d: &str| {
            h2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        };
        for bad in ["", "abc", &"z".repeat(64)] {
            let err = spawn_updater(&paths, "0.8.18", bad, &dir.join("data"), "up-1", 75000, &log).unwrap_err();
            assert!(err.contains("SHA256"), "{err}");
        }
        assert!(!updater_script_path(&paths.target).exists(), "SHA 非法时不写脚本/不派发");
        assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 6, "3 个非法 SHA × (SWAP_VERIFY_FAILED+SWAP_FAILED)");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn w42_version_matches_semantics() {
        assert!(version_matches("0.8.18.0", "0.8.18"));
        assert!(version_matches("0.8.14.0", "0.8.14.0"));
        assert!(version_matches("10.0.19041.1", "10.0.19041"));
        assert!(version_matches("10.0.19041.1", "10.0.19041.1"));
        assert!(version_matches("0.8.14.0", "v0.8.14"));
        assert!(!version_matches("0.8.17.0", "0.8.18"));
        assert!(!version_matches("0.8.140.0", "0.8.14"));
        assert!(!version_matches("10.0.19041.1", "10.0.19041.2"));
        assert!(!version_matches("", "0.8.14"));
        assert!(!version_matches("0.8.14.0", ""));
    }

    #[test]
    fn old_cleanup_retry_schedule_bounded_within_10s() {
        let total: u64 = OLD_CLEANUP_RETRY_DELAYS_MS.iter().sum();
        assert!(total >= 3_000, "退避总量至少数秒: {total}");
        assert!(total <= 10_000, "退避总量不超过 ~10s: {total}");
        assert!(OLD_CLEANUP_RETRY_DELAYS_MS[0] <= 200, "首次退避短（50~200ms 级）");
    }

    #[test]
    fn remove_retry_retries_sharing_violation_then_succeeds() {
        let mut calls = 0u32;
        let mut slept: Vec<u64> = Vec::new();
        let out = remove_file_with_retry(
            Path::new("synthetic-old"),
            |_| {
                calls += 1;
                if calls == 1 {
                    Err(std::io::Error::from_raw_os_error(32)) // ERROR_SHARING_VIOLATION
                } else {
                    Ok(())
                }
            },
            |d| slept.push(d.as_millis() as u64),
            &[50, 100, 200],
        );
        match out {
            RemoveOutcome::Removed { attempts } => assert_eq!(attempts, 2),
            other => panic!("应重试后成功: {other:?}"),
        }
        assert_eq!(calls, 2);
        assert_eq!(slept, vec![50], "只睡一次退避，第二次即成功");
    }

    #[test]
    fn remove_retry_retries_access_denied_then_exhausts() {
        let mut calls = 0u32;
        let mut slept: Vec<u64> = Vec::new();
        let out = remove_file_with_retry(
            Path::new("synthetic-old"),
            |_| {
                calls += 1;
                Err(std::io::Error::from_raw_os_error(5)) // ERROR_ACCESS_DENIED（verify3 现场错误）
            },
            |d| slept.push(d.as_millis() as u64),
            &[10, 20, 30],
        );
        match out {
            RemoveOutcome::RetriesExhausted { attempts, last_error } => {
                assert_eq!(attempts, 4, "首试 + 3 次退避重试");
                assert_eq!(last_error.raw_os_error(), Some(5));
            }
            other => panic!("应记耗尽失败: {other:?}"),
        }
        assert_eq!(calls, 4);
        assert_eq!(slept, vec![10, 20, 30]);
    }

    #[test]
    fn remove_retry_does_not_retry_non_retryable_or_missing() {
        let mut calls = 0u32;
        let mut slept: Vec<u64> = Vec::new();
        let out = remove_file_with_retry(
            Path::new("synthetic-old"),
            |_| {
                calls += 1;
                Err(std::io::Error::from_raw_os_error(123)) // 非可重试错误
            },
            |d| slept.push(d.as_millis() as u64),
            &[10, 20, 30],
        );
        match out {
            RemoveOutcome::NonRetryable { attempts, error } => {
                assert_eq!(attempts, 1);
                assert_eq!(error.raw_os_error(), Some(123));
            }
            other => panic!("非可重试错误应立即失败: {other:?}"),
        }
        assert_eq!(calls, 1, "不重试");
        assert!(slept.is_empty(), "不睡眠退避");

        let out = remove_file_with_retry(
            Path::new("synthetic-old"),
            |_| Err(std::io::Error::from_raw_os_error(2)), // NotFound
            |_| panic!("NotFound 不应睡眠"),
            &[10, 20, 30],
        );
        assert!(matches!(out, RemoveOutcome::NotFound { attempts: 1 }));
    }

    #[test]
    fn w42_defer_ps1_cleanup_has_retry_and_deferred_failure() {
        let s = fixture_ps1();
        assert!(s.contains("$CleanupRetryDelaysMs = @("), "模板含退避表");
        assert!(s.contains("function Test-RetryableRemoveError"), "仅可重试错误重试");
        assert!(s.contains("function Remove-FileWithRetry"), "通用带重试删除");
        assert!(s.contains("$win32 -eq 5") && s.contains("$win32 -eq 32") && s.contains("$win32 -eq 33"));
        assert!(s.contains("if (Remove-FileWithRetry $Old)"), "成功路径 old 清理带重试");
        assert!(s.contains("OLD_CLEANED") && s.contains("OLD_CLEAN_FAILED"), "超时记失败");
        assert!(s.contains("step=cleanup-old status=deferred"), "失败留待下次");
        assert!(s.contains("Remove-FileWithRetry $tmpPath"), "临时文件清理带重试");
        assert!(s.contains("Remove-FileWithRetry $part.FullName"), "*.part 清理带重试");
    }

    #[test]
    fn w42_cleanup_stale_is_safe_on_missing() {
        let dir = std::env::temp_dir().join(format!("jmail-w42-swap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let hits = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let h2 = hits.clone();
        let log = move |e: &str, _d: &str| {
            if e == super::super::log::events::OLD_CLEANED {
                h2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
        };
        cleanup_stale_old(&dir, &log); // 不存在 → 不触发
        assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 0);
        std::fs::write(dir.join(OLD_NAME), b"x").unwrap();
        cleanup_stale_old(&dir, &log); // 存在 → 清理 + 记日志
        assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert!(!dir.join(OLD_NAME).exists());
        std::fs::remove_dir_all(&dir).ok();
    }

    /// 供外部模拟测试（scripts/verify-defer-upgrade-sim.ps1）生成真实脚本：
    /// JM_DEFER_SIM_ROOT 指向测试根目录，JM_DEFER_SIM_VERSION/JM_DEFER_SIM_SHA 为新载荷期望值；
    /// 每个场景脚本路径 <root>\ps1\<case>.ps1，场景目录 <root>\<case>\。
    #[test]
    #[ignore = "simulation emitter; run via scripts/verify-defer-upgrade-sim.ps1"]
    fn emit_defer_ps1_for_sim() {
        let root = PathBuf::from(
            std::env::var("JM_DEFER_SIM_ROOT").expect("JM_DEFER_SIM_ROOT 未设置"),
        );
        let ver = std::env::var("JM_DEFER_SIM_VERSION").unwrap_or_default();
        let sha = std::env::var("JM_DEFER_SIM_SHA").unwrap_or_default();
        let out = root.join("ps1");
        std::fs::create_dir_all(&out).unwrap();
        let cases: Vec<(&str, String, String)> = vec![
            ("success", ver.clone(), sha.clone()),
            ("verify_version_mismatch", "0.0.0".to_string(), sha.clone()),
            ("verify_sha_mismatch", ver.clone(), "0".repeat(64)),
            ("locked_old", ver.clone(), sha.clone()),
            ("locked_target", ver.clone(), sha.clone()),
            ("move_fail", ver.clone(), sha.clone()),
            ("readonly", ver.clone(), sha.clone()),
            ("health_crash", ver.clone(), sha.clone()),
            ("health_timeout", ver.clone(), sha.clone()),
            ("cleanup_retry", ver.clone(), sha.clone()),
            ("cleanup_fail", ver.clone(), sha.clone()),
        ];
        for (case, v, s) in cases {
            let d = root.join(case);
            let script = build_defer_ps1(
                &d.join("Jmail.exe"),
                &d.join("jmail.old.exe"),
                &d.join("data").join("update").join("jmail.new.exe"),
                &v,
                Some(&s),
                &d.join("data"),
                &format!("sim-{case}"),
                75000,
            );
            std::fs::write(out.join(format!("{case}.ps1")), script).unwrap();
        }
    }
}
