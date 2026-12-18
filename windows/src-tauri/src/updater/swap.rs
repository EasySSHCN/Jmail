// W42 D-08 updater · swap.rs —— Windows 运行中自替换（rename-swap）与分离重启。
// 契约：04 §6.2-7/8（D-08）+ updater-research.md §2.1/§2.2 成熟形态：
//   ① 当前 exe → jmail.old.exe（重试；权限被拒立即放弃重试）
//   ② 新 exe 顶替原路径（同卷 rename；跨卷 copy→同卷临时名→rename 原子落位）
//   ③ 落位后校验目标 exe 的 PE 版本资源（+ SHA256）== 期望版本才记 SWAP_OK 并拉起新版；
//      不符 → 删除坏目标、恢复 old→target、返回 Err（绝不拉起）
//   ④ EBUSY/占用兜底：回滚 old→exe 后转延迟 ps1（等旧进程≤30s→taskkill 兜底→
//      写权限探测/提权→删除残留→改名→移动→版本+SHA校验→拉起）
//   ⑤ 启动自愈：--upgraded 启动参数回执（须当前 exe 版本 == 回执版本）+ jmail.old.exe 残留清理
// 回滚纪律（EasyRDP OTA-LOOP 教训）：任何顶替失败必须把 old 还原到**原始路径**，
// 杜绝「名新实旧」僵尸名。
//
// 2026-12-17 假成功修复（LB 实测 0.8.13→0.8.14）：
//   旧 deferred 脚本 `$ErrorActionPreference='SilentlyContinue'` 且 Remove/Rename/Move 全带
//   `-ErrorAction SilentlyContinue`，最后用 `if (Test-Path Jmail.exe)` 判 replaced ——
//   任一步静默失败（改名目标已存在/文件被占用/目录不可写）都会被旧 exe 仍在原地骗过，
//   日志写 "replaced, launching upgraded exe" 并拉起旧版 → 1-2 秒假成功。
//   现脚本：Stop 语义 + 每步 try/catch 记真实错误并中止 + 回滚 + 版本/SHA 校验 +
//   写失败先提权（RunAs）后明确提示 + 陈旧残留清理；Rust 直替路径同样补版本/SHA 校验。
// 2026-12-18 自替换同路径读版本陈旧（LB 0.8.15→0.8.16 实测）：
//   运行中的旧进程把自身 exe 改名为 jmail.old.exe、再把新版放到原路径后，在本进程内对
//   原路径调用 GetFileVersionInfoW 仍会读到“当前已加载旧映像”的版本（实测 SHA 已是新版、
//   独立进程/独立路径副本读数是新版）。故校验改为 SHA 优先，版本不符时再用同内容临时
//   副本在独立路径复读 PE 版本，避免把成功顶替误判成版本不符并回滚。
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const OLD_NAME: &str = "jmail.old.exe";
const RETRY_TIMES: usize = 6;
const RETRY_GAP: Duration = Duration::from_millis(400);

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

/// rename-swap 主链。Ok(false) = 已顶替、校验通过并拉起新版；Ok(true) = 转延迟脚本
/// （结果由 defer-upgrade.log 的 result=ok|failed 给出，**不计**为成功）；
/// Err = 硬失败（已回滚/无需回滚，编排层清理并上抛）。
/// `version`：新版版本号（--upgraded 回执参数与日志）；`expected_sha256`：清单 SHA256（校验目标）。
pub fn swap_and_relaunch(
    paths: &SwapPaths,
    version: &str,
    expected_sha256: Option<&str>,
    log: &dyn Fn(&str, &str),
) -> Result<bool, String> {
    // 0) 载荷预检：存在、是普通文件、非空（否则不碰当前 exe）
    match std::fs::metadata(&paths.new_exe) {
        Ok(m) if m.is_file() && m.len() > 0 => {}
        Ok(_) => {
            let msg = format!("新版本载荷异常（空文件或非普通文件）: {}", paths.new_exe.display());
            log(super::log::events::SWAP_FAILED, &msg);
            return Err(msg);
        }
        Err(e) => {
            let msg = format!("新版本载荷不存在/不可读: {} ({e})", paths.new_exe.display());
            log(super::log::events::SWAP_FAILED, &msg);
            return Err(msg);
        }
    }

    // 0b) 陈旧残留清理：上一轮遗留的 jmail.old.exe（删除失败即中止——不清掉它 rename 必败）
    if paths.old_exe.exists() {
        match std::fs::remove_file(&paths.old_exe) {
            Ok(()) => log(
                super::log::events::OLD_CLEANED,
                &format!("陈旧残留 {} 已清理", paths.old_exe.display()),
            ),
            Err(e) => {
                let msg = format!(
                    "陈旧残留清理失败（文件被占用或无权限），中止替换，当前程序保持原样: {e}"
                );
                log(super::log::events::SWAP_FAILED, &msg);
                return Err(msg);
            }
        }
    }

    // 1) 当前 exe → old（Windows 允许改名运行中文件；占用时重试）
    let mut renamed = false;
    let mut last_err = String::new();
    for i in 0..RETRY_TIMES {
        match std::fs::rename(&paths.target, &paths.old_exe) {
            Ok(()) => {
                renamed = true;
                break;
            }
            Err(e) => {
                last_err = format!("{e} (os error {})", e.raw_os_error().unwrap_or(0));
                let permission_denied = e.kind() == std::io::ErrorKind::PermissionDenied
                    || e.raw_os_error() == Some(5);
                if i == 0 {
                    log(
                        super::log::events::SWAP_OLD_RENAME_RETRY,
                        &format!("旧 exe 改名失败，重试中 err={last_err}"),
                    );
                }
                if permission_denied {
                    // 权限问题重试无意义（转延迟脚本，由脚本提权/明确报错）
                    break;
                }
                std::thread::sleep(RETRY_GAP);
            }
        }
    }

    if renamed {
        log(
            super::log::events::SWAP_STEP,
            &format!(
                "step=rename status=ok from={} to={}",
                paths.target.display(),
                paths.old_exe.display()
            ),
        );
        // 2) 新 exe 顶替原路径（同卷 rename 重试；跨卷/被锁 copy→临时名→rename 原子落位）
        let mut placed = false;
        let mut place_err = String::new();
        for i in 0..RETRY_TIMES {
            match std::fs::rename(&paths.new_exe, &paths.target) {
                Ok(()) => {
                    placed = true;
                    break;
                }
                Err(e) => {
                    place_err = format!("{e} (os error {})", e.raw_os_error().unwrap_or(0));
                    if i == 0 {
                        log(
                            super::log::events::SWAP_OLD_RENAME_RETRY,
                            "新 exe rename 被占用（杀软扫描期），重试中",
                        );
                    }
                    std::thread::sleep(RETRY_GAP);
                }
            }
        }
        if !placed {
            // 跨卷 / 源被共享读锁：copy → exe 目录同卷临时名 → rename 原子顶替
            let tmp = paths.target.with_extension("exe.new");
            for i in 0..RETRY_TIMES {
                let copy_res = std::fs::copy(&paths.new_exe, &tmp);
                let rename_res = match copy_res {
                    Ok(_) => std::fs::rename(&tmp, &paths.target),
                    Err(e) => Err(e),
                };
                match rename_res {
                    Ok(()) => {
                        placed = true;
                        break;
                    }
                    Err(e) => {
                        place_err = format!("{e} (os error {})", e.raw_os_error().unwrap_or(0));
                        let _ = std::fs::remove_file(&tmp);
                        std::thread::sleep(RETRY_GAP);
                        if i == 0 {
                            log(
                                super::log::events::SWAP_OLD_RENAME_RETRY,
                                "copy+rename 顶替重试中",
                            );
                        }
                    }
                }
            }
        }
        if placed {
            log(
                super::log::events::SWAP_STEP,
                &format!("step=move status=ok to={}", paths.target.display()),
            );
            // 3) 搬运后的目标校验：PE 版本资源（+清单 SHA256）必须 == 期望
            match verify_target_exe(&paths.target, version, expected_sha256) {
                Ok(actual) => {
                    log(
                        super::log::events::SWAP_VERIFY_OK,
                        &format!(
                            "target={} file_version={actual} expected_version={version}",
                            paths.target.display()
                        ),
                    );
                    // rename 成功时源已不在；copy 成功后清载荷（失败仅记录，不阻断）
                    if paths.new_exe.exists() {
                        match std::fs::remove_file(&paths.new_exe) {
                            Ok(()) => log(
                                super::log::events::SWAP_STEP,
                                &format!("step=delete-new status=ok path={}", paths.new_exe.display()),
                            ),
                            Err(e) => log(
                                super::log::events::SWAP_STEP,
                                &format!("step=delete-new status=failed err={e}"),
                            ),
                        }
                    }
                    log(
                        super::log::events::SWAP_OK,
                        &format!("new version {version} 落位并校验通过 {}", paths.target.display()),
                    );
                    // 4) 分离进程重启新版（等本进程退出后接管）
                    match spawn_detached(&paths.target, version) {
                        Ok(()) => return Ok(false),
                        Err(e) => {
                            let msg = format!(
                                "新版本 {version} 已校验落位 {}，但重启新进程失败: {e}。请手动启动；旧版保留在 {}",
                                paths.target.display(),
                                paths.old_exe.display()
                            );
                            log(super::log::events::SWAP_LAUNCH_FAILED, &msg);
                            return Err(msg);
                        }
                    }
                }
                Err(why) => {
                    // 顶替成功但校验不符：删坏目标 + 恢复 old→target，绝不拉起
                    log(
                        super::log::events::SWAP_VERIFY_FAILED,
                        &format!("替换后校验失败: {why}；开始回滚"),
                    );
                    let rollback = rollback_after_verify_failure(paths, log);
                    let msg = format!(
                        "替换后校验失败（{why}）；回滚{}；未拉起任何进程",
                        if rollback { "成功，已恢复旧版" } else { "失败" }
                    );
                    log(super::log::events::SWAP_FAILED, &msg);
                    Err(msg)
                }
            }
        } else {
            // 顶替失败：回滚 old → 原始路径（防僵尸名），转延迟脚本兜底
            let detail = format!("step=move status=failed err={place_err}；回滚 old->target");
            match std::fs::rename(&paths.old_exe, &paths.target) {
                Ok(()) => log(
                    super::log::events::SWAP_ROLLED_BACK,
                    &format!("{detail} status=ok"),
                ),
                Err(e) => log(
                    super::log::events::SWAP_FAILED,
                    &format!("{detail} status=failed err={e}；旧版仍在 {}", paths.old_exe.display()),
                ),
            }
            log(super::log::events::SWAP_FAILED, "新 exe 顶替失败，转延迟替换");
            deferred(paths, version, expected_sha256, log)
        }
    } else {
        log(
            super::log::events::SWAP_FAILED,
            &format!("旧 exe 改名连续 {RETRY_TIMES} 次失败: {last_err}"),
        );
        deferred(paths, version, expected_sha256, log)
    }
}

fn deferred(
    paths: &SwapPaths,
    version: &str,
    expected_sha256: Option<&str>,
    log: &dyn Fn(&str, &str),
) -> Result<bool, String> {
    // EBUSY/占用/权限兜底：本进程退出释放锁后由分离 ps1 完成 探测→清理→改名→顶替→校验→启动。
    // 脚本为运行时生成物（UTF-8 BOM，含中文用户提示；红线 7 的 PS5.1 中文需 BOM 规则适用）。
    let script = defer_script_path(&paths.target);
    std::fs::write(
        &script,
        build_defer_ps1(&paths.target, &paths.old_exe, &paths.new_exe, version, expected_sha256),
    )
    .map_err(|e| format!("延迟替换脚本写入失败: {e}"))?;
    spawn_deferred(&script)?;
    log(super::log::events::SWAP_DEFERRED, "延迟替换任务已派发（本进程退出后接力）");
    Ok(true)
}

/// 校验失败回滚：删除坏目标（失败则隔离为 *.failed）→ old 还原为 target。
/// 返回是否成功恢复 target。
fn rollback_after_verify_failure(paths: &SwapPaths, log: &dyn Fn(&str, &str)) -> bool {
    let mut target_cleared = false;
    match std::fs::remove_file(&paths.target) {
        Ok(()) => target_cleared = true,
        Err(e) => {
            let quarantined = paths.target.with_extension("exe.failed");
            match std::fs::rename(&paths.target, &quarantined) {
                Ok(()) => {
                    target_cleared = true;
                    log(
                        super::log::events::SWAP_STEP,
                        &format!("step=quarantine status=ok path={}", quarantined.display()),
                    );
                }
                Err(e2) => log(
                    super::log::events::SWAP_ROLLED_BACK,
                    &format!("step=rollback status=failed reason=remove_bad_target err={e}/{e2}"),
                ),
            }
        }
    }
    if !target_cleared {
        return false;
    }
    match std::fs::rename(&paths.old_exe, &paths.target) {
        Ok(()) => {
            log(
                super::log::events::SWAP_ROLLED_BACK,
                &format!("step=rollback status=ok restored={}", paths.target.display()),
            );
            true
        }
        Err(e) => {
            log(
                super::log::events::SWAP_ROLLED_BACK,
                &format!(
                    "step=rollback status=failed err={e}；旧版仍在 {}",
                    paths.old_exe.display()
                ),
            );
            false
        }
    }
}

fn defer_script_path(target: &Path) -> PathBuf {
    target
        .parent()
        .unwrap_or(Path::new("."))
        .join("defer-upgrade.ps1")
}

// ── PE 版本资源读取（version.dll；不执行目标、不依赖 powershell）────────────────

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

#[cfg(windows)]
static VERIFY_SNAPSHOT_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// 读取 PE 版本：同路径直读 + 独立路径临时副本复读。
/// 运行中的旧进程替换自身 exe 后，同路径直读可能返回已加载旧映像的版本（Windows 行为），
/// 因此直读不符或失败时，把目标复制到不同路径再读一次；临时副本始终清理。
#[cfg(windows)]
fn verify_version_with_fallback<F, G>(
    target: &Path,
    expected_version: &str,
    direct: F,
    snapshot: G,
) -> Result<String, String>
where
    F: Fn(&Path) -> Result<String, String>,
    G: Fn(&Path) -> Result<String, String>,
{
    match direct(target) {
        Ok(actual) if version_matches(&actual, expected_version) => Ok(actual),
        Ok(actual) => match snapshot(target) {
            Ok(snap) if version_matches(&snap, expected_version) => Ok(snap),
            Ok(snap) => Err(format!(
                "版本不符: 期望 {expected_version} 实际 {actual}（独立副本 {snap}）（{}）",
                target.display()
            )),
            Err(e) => Err(format!(
                "版本不符: 期望 {expected_version} 实际 {actual}（独立副本读数失败: {e}）（{}）",
                target.display()
            )),
        },
        Err(direct_err) => match snapshot(target) {
            Ok(snap) if version_matches(&snap, expected_version) => Ok(snap),
            Ok(snap) => Err(format!(
                "版本不符: 期望 {expected_version} 直读失败 {direct_err}（独立副本 {snap}）（{}）",
                target.display()
            )),
            Err(copy_err) => Err(format!(
                "版本读取失败: 直读 {direct_err}；独立副本 {copy_err}（{}）",
                target.display()
            )),
        },
    }
}

/// 目标 exe 校验：SHA256 匹配（若提供，先做）+ PE 固定文件版本匹配（Windows）。
/// 返回目标实际版本串（失败给真实原因）。版本校验走“同路径直读 + 独立副本复读”，
/// 避免运行中旧进程替换自身后同路径版本 API 返回旧映像版本（2026-12-18 实测）。
pub fn verify_target_exe(
    target: &Path,
    expected_version: &str,
    expected_sha256: Option<&str>,
) -> Result<String, String> {
    // SHA 是内容绑定，先做：内容不符直接失败；也避免版本 API 陈旧把错误原因盖住。
    if let Some(want) = expected_sha256 {
        let want = want.trim().to_ascii_lowercase();
        if !want.is_empty() {
            let got = super::verify::sha256_file(target)?;
            if got != want {
                return Err(format!(
                    "SHA256 不符: 期望 {want} 实际 {got}（{}）",
                    target.display()
                ));
            }
        }
    }
    #[cfg(windows)]
    {
        verify_version_with_fallback(
            target,
            expected_version,
            exe_version,
            read_version_from_snapshot,
        )
    }
    #[cfg(not(windows))]
    {
        let _ = target;
        Ok(format!("{expected_version}.0"))
    }
}

/// 把目标复制到独立路径后读取 PE 版本，规避运行中旧进程对原路径的版本读陈旧。
#[cfg(windows)]
fn read_version_from_snapshot(target: &Path) -> Result<String, String> {
    use std::sync::atomic::Ordering;
    let seq = VERIFY_SNAPSHOT_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = std::env::temp_dir().join(format!(
        "jmail-verify-snapshot-{}-{seq}.exe",
        std::process::id()
    ));
    let copied = std::fs::copy(target, &tmp);
    let version = match copied {
        Ok(_) => exe_version(&tmp),
        Err(e) => Err(format!("复制目标到独立路径失败: {e}")),
    };
    let _ = std::fs::remove_file(&tmp);
    version
}

// ── 延迟替换脚本（运行时生成）────────────────────────────────────────────────

fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// 延迟替换脚本模板（UTF-8 BOM；中文用户提示需 BOM 供 PS 5.1 正确解析）。
/// 占位符替换而非 format!，避免 PS 花括号转义噪音。
const DEFER_TEMPLATE: &str = r#"param(
    [int]$OldPid = 0,
    [switch]$Elevated,
    [switch]$NoUi,
    [switch]$NoElevate
)
$ErrorActionPreference = 'Stop'
$Target = __TARGET__
$Old = __OLD__
$New = __NEW__
$ExpectedVersion = __VERSION__
$ExpectedSha256 = '__SHA__'
$InstallDir = Split-Path -Parent $Target
$LogPath = Join-Path $InstallDir 'defer-upgrade.log'
$Utf8 = New-Object System.Text.UTF8Encoding($false)

function Write-Log([string]$m) {
    $line = '[' + (Get-Date -Format s) + '] ' + $m
    try {
        [System.IO.File]::AppendAllText($LogPath, $line + [Environment]::NewLine, $Utf8)
    } catch {
        $fb = Join-Path $env:TEMP 'jmail-defer-upgrade.log'
        try { [System.IO.File]::AppendAllText($fb, $line + [Environment]::NewLine, $Utf8) } catch { }
    }
    Write-Output $line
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

function Restore-Old([string]$step) {
    Write-Log ('step=rollback start after=' + $step)
    if (-not [System.IO.File]::Exists($Old)) {
        Write-Log ('step=rollback status=failed reason=old_backup_missing path=' + $Old)
        return $false
    }
    try {
        Rename-Item -LiteralPath $Old -NewName (Split-Path -Leaf $Target) -ErrorAction Stop
    } catch {
        Write-Log ('step=rollback status=failed reason=' + ($_.Exception.Message -replace "`r?`n", ' '))
        return $false
    }
    if ([System.IO.File]::Exists($Target)) {
        Write-Log ('step=rollback status=ok restored=' + $Target)
        return $true
    }
    Write-Log 'step=rollback status=failed reason=target_missing_after_rollback'
    return $false
}

Write-Log ('defer-upgrade start ver=' + $ExpectedVersion + ' pid=' + $OldPid + ' elevated=' + $Elevated + ' script=' + $PSCommandPath)

# 0) 写权限探测（目录不可写 → 尝试提权一次；已提权/被禁则明确失败并提示用户）
if (-not (Test-Writable)) {
    Write-Log ('step=writecheck status=failed dir=' + $InstallDir)
    if ((-not $Elevated) -and (-not $NoElevate)) {
        Write-Log 'step=elevate status=requesting'
        try {
            $argStr = '-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "' + $PSCommandPath + '" -OldPid ' + $OldPid + ' -Elevated'
            if ($NoUi) { $argStr = $argStr + ' -NoUi' }
            $elev = Start-Process -FilePath 'powershell.exe' -Verb RunAs -ArgumentList $argStr -PassThru -ErrorAction Stop
            Write-Log ('step=elevate status=started pid=' + $elev.Id)
            Write-Log 'defer-upgrade end result=handed_off_to_elevated step=elevate'
            exit 0
        } catch {
            Write-Log ('step=elevate status=failed reason=' + ($_.Exception.Message -replace "`r?`n", ' '))
        }
    }
    Stop-Defer 'writecheck' 'install_dir_not_writable' (__MSG_NOT_WRITABLE__)
}
Write-Log 'step=writecheck status=ok'

# 1) 等待旧进程退出；30 秒后 taskkill 兜底；仍存活则中止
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
            Stop-Defer 'wait' 'old_process_still_alive' (__MSG_STILL_RUNNING__)
        }
    }
    Write-Log 'step=wait status=ok'
} else {
    Write-Log 'step=wait status=skipped reason=no_pid'
}

# 2) 陈旧残留清理（失败即中止，当前程序保持原样）
if ([System.IO.File]::Exists($Old)) {
    try {
        Remove-Item -LiteralPath $Old -Force -ErrorAction Stop
    } catch {
        Stop-Defer 'delete' ('stale_old_delete_failed: ' + ($_.Exception.Message -replace "`r?`n", ' ')) (__MSG_DELETE_FAILED__)
    }
    if ([System.IO.File]::Exists($Old)) {
        Stop-Defer 'delete' 'stale_old_still_exists' (__MSG_DELETE_FAILED__)
    }
    Write-Log ('step=delete status=ok path=' + $Old)
} else {
    Write-Log 'step=delete status=skipped reason=absent'
}

# 3) 载荷存在性
if (-not [System.IO.File]::Exists($New)) {
    Stop-Defer 'check' 'new_payload_missing' (__MSG_PAYLOAD_MISSING__)
}
Write-Log ('step=check status=ok payload=' + $New)

# 4) 旧 exe → jmail.old.exe
if (-not [System.IO.File]::Exists($Target)) {
    Stop-Defer 'rename' 'target_missing_before_rename' (__MSG_RENAME_FAILED__)
}
try {
    Rename-Item -LiteralPath $Target -NewName (Split-Path -Leaf $Old) -ErrorAction Stop
} catch {
    Stop-Defer 'rename' ('rename_failed: ' + ($_.Exception.Message -replace "`r?`n", ' ')) (__MSG_RENAME_FAILED__)
}
if ((-not [System.IO.File]::Exists($Old)) -or [System.IO.File]::Exists($Target)) {
    Stop-Defer 'rename' 'rename_postcondition_failed' (__MSG_RENAME_FAILED__)
}
Write-Log ('step=rename status=ok from=' + $Target + ' to=' + $Old)

# 5) 新 exe → target（失败回滚）
try {
    Move-Item -LiteralPath $New -Destination $Target -Force -ErrorAction Stop
} catch {
    $rb = Restore-Old 'move'
    Stop-Defer 'move' ('move_failed: ' + ($_.Exception.Message -replace "`r?`n", ' ') + ' rollback=' + $rb) (__MSG_MOVE_FAILED__)
}
if (-not [System.IO.File]::Exists($Target)) {
    $rb = Restore-Old 'move'
    Stop-Defer 'move' ('target_missing_after_move rollback=' + $rb) (__MSG_MOVE_FAILED__)
}
Write-Log ('step=move status=ok from=' + $New + ' to=' + $Target)

# 6) 校验目标 exe 版本 + SHA256（任一不符 → 回滚、不拉起）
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
$shaOk = $true
if ($ExpectedSha256.Length -gt 0) {
    try {
        $actualSha = (Get-FileHash -LiteralPath $Target -Algorithm SHA256 -ErrorAction Stop).Hash.ToLowerInvariant()
        $shaOk = ($actualSha -eq $ExpectedSha256.ToLowerInvariant())
    } catch {
        $shaOk = $false
        Write-Log ('step=verify status=failed reason=sha_read_error: ' + ($_.Exception.Message -replace "`r?`n", ' '))
    }
}
if ((-not $versionOk) -or (-not $shaOk)) {
    $why = 'verify_mismatch expected_version=' + $ExpectedVersion + ' actual_version=' + $actualVersion + ' expected_sha256=' + $ExpectedSha256 + ' actual_sha256=' + $actualSha
    Write-Log ('step=verify status=failed ' + $why)
    $badRemoved = $false
    try {
        Remove-Item -LiteralPath $Target -Force -ErrorAction Stop
        $badRemoved = $true
    } catch {
        Write-Log ('step=verify status=failed reason=remove_bad_target_failed: ' + ($_.Exception.Message -replace "`r?`n", ' '))
    }
    if (-not $badRemoved) {
        try {
            Move-Item -LiteralPath $Target -Destination ($Target + '.failed') -Force -ErrorAction Stop
            $badRemoved = $true
            Write-Log ('step=verify quarantine=' + $Target + '.failed')
        } catch {
            Write-Log ('step=verify status=failed reason=quarantine_bad_target_failed: ' + ($_.Exception.Message -replace "`r?`n", ' '))
        }
    }
    $rb = $false
    if ($badRemoved) { $rb = Restore-Old 'verify' }
    Stop-Defer 'verify' ($why + ' rollback=' + $rb) (__MSG_VERIFY_FAILED__)
}
Write-Log ('step=verify status=ok version=' + $actualVersion + ' sha256=' + $actualSha)

# 7) 校验通过才记 replaced 并拉起新版
Write-Log ('replaced ver=' + $ExpectedVersion + ' fileversion=' + $actualVersion + ' sha256=' + $actualSha)
try {
    $proc = Start-Process -FilePath $Target -ArgumentList '--upgraded', $ExpectedVersion -PassThru -ErrorAction Stop
} catch {
    Write-Log ('step=launch status=failed reason=' + ($_.Exception.Message -replace "`r?`n", ' '))
    Write-Log 'defer-upgrade end result=failed step=launch'
    Show-Notify (__MSG_LAUNCH_FAILED__)
    exit 1
}
Write-Log ('step=launch status=ok pid=' + $proc.Id)

# 8) 成功后清理回滚备份（失败仅记日志，启动自愈会再试）
try {
    Remove-Item -LiteralPath $Old -Force -ErrorAction Stop
    Write-Log 'step=cleanup-old status=ok'
} catch {
    Write-Log ('step=cleanup-old status=failed reason=' + ($_.Exception.Message -replace "`r?`n", ' '))
}

Write-Log 'defer-upgrade end result=ok'
exit 0
"#;

/// 延迟替换脚本（UTF-8 BOM 运行时生成；日志落 exe 旁 defer-upgrade.log，目录不可写时回退
/// %TEMP%\jmail-defer-upgrade.log）：写权限探测/提权 → 等旧 PID ≤30s → taskkill 兜底 →
/// 清残留 → 旧 exe→old → 新 exe→target → 版本+SHA 校验 → 拉起新版。
fn build_defer_ps1(
    target: &Path,
    old: &Path,
    new: &Path,
    version: &str,
    expected_sha256: Option<&str>,
) -> String {
    let q = |p: &Path| ps_quote(&p.to_string_lossy());
    let version = version.replace(['\r', '\n'], "");
    let sha = expected_sha256.unwrap_or("").trim().to_ascii_lowercase().replace(['\r', '\n'], "");
    let mut s = String::from("\u{feff}");
    s.push_str(
        &DEFER_TEMPLATE
            .replace("__TARGET__", &q(target))
            .replace("__OLD__", &q(old))
            .replace("__NEW__", &q(new))
            .replace("__VERSION__", &ps_quote(&version))
            .replace("__SHA__", &sha)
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
                    "Jmail 升级失败：替换后的程序版本校验不符，已回滚到原来的版本，未启动新版。请重新下载更新包后重试。",
                ),
            )
            .replace(
                "__MSG_LAUNCH_FAILED__",
                &ps_quote(
                    "Jmail 升级已完成替换，但自动重启新版失败。请手动启动 Jmail；若仍不行，请重新下载更新包后重试。",
                ),
            ),
    );
    s
}

/// 分离启动新版（--upgraded <ver> 回执参数；DETACHED + 新进程组，随父退出不受影响）。
fn spawn_detached(exe: &Path, version: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        Command::new(exe)
            .arg("--upgraded")
            .arg(version)
            .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("{e}"))
    }
    #[cfg(not(windows))]
    {
        Command::new(exe)
            .arg("--upgraded")
            .arg(version)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("{e}"))
    }
}

/// 延迟脚本派发（powershell -File；隐藏窗口 -WindowStyle Hidden；-OldPid 显式绑定参数）。
fn spawn_deferred(script: &Path) -> Result<(), String> {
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
    }
    Ok(())
}

/// 启动自愈：检测并清理 jmail.old.exe 残留（新版已正常运行的证明成立时调用）。
/// 删除失败（占用/权限）→ 记日志留待下次（绝不 MoveFileEx 强延迟，避免重启耗时）。
pub fn cleanup_stale_old(target_dir: &Path, log: &dyn Fn(&str, &str)) {
    let old = target_dir.join(OLD_NAME);
    if !old.exists() {
        return;
    }
    match std::fs::remove_file(&old) {
        Ok(()) => log(super::log::events::OLD_CLEANED, &format!("残留 {} 已清理", old.display())),
        Err(e) => log(super::log::events::OLD_CLEAN_FAILED, &format!("残留清理失败（留待下次）: {e}")),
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
        // target/current 同目录
        assert_eq!(p.target.parent(), p.current_exe.parent());
    }

    #[test]
    fn w42_defer_ps1_shape_and_no_silent_swallow() {
        let s = build_defer_ps1(
            Path::new("C:\\app\\Jmail.exe"),
            Path::new("C:\\app\\jmail.old.exe"),
            Path::new("C:\\d\\update\\jmail.new.exe"),
            "9.9.9",
            Some("ABCDEF0123"),
        );
        assert!(s.starts_with('\u{feff}'), "运行时生成脚本带 UTF-8 BOM（PS5.1 中文提示）");
        assert!(!s.contains("SilentlyContinue"), "不得全局吞错（原假成功根因）");
        assert!(s.contains("$ErrorActionPreference = 'Stop'"));
        assert!(s.contains("Rename-Item -LiteralPath $Target"));
        assert!(s.contains("Move-Item -LiteralPath $New"));
        assert!(s.contains("Remove-Item -LiteralPath $Old"));
        assert!(s.contains("--upgraded"));
        assert!(s.contains("-Verb RunAs"), "写失败提权");
        assert!(s.contains("Get-FileHash"), "目标 SHA256 校验");
        assert!(s.contains("VersionInfo") && s.contains(".FileVersion"), "目标 PE 版本校验");
        assert!(s.contains("replaced ver="), "校验通过才记 replaced");
        assert!(s.contains("result=failed") && s.contains("result=ok"));
        for step in ["step=writecheck", "step=delete", "step=rename", "step=move", "step=verify", "step=rollback", "step=launch"] {
            assert!(s.contains(step), "缺日志步骤 {step}");
        }
        assert!(s.contains("'9.9.9'"));
        assert!(s.contains("'abcdef0123'"), "SHA 小写落脚本");
        // 占位符全部消费
        for ph in ["__TARGET__", "__OLD__", "__NEW__", "__VERSION__", "__SHA__", "__MSG_"] {
            assert!(!s.contains(ph), "未替换占位符 {ph}");
        }
    }

    #[test]
    fn w42_defer_ps1_quotes_single_quote_paths() {
        let s = build_defer_ps1(
            Path::new("C:\\a'b\\Jmail.exe"),
            Path::new("C:\\a'b\\jmail.old.exe"),
            Path::new("C:\\d\\jmail.new.exe"),
            "0.8.14",
            None,
        );
        assert!(s.contains("C:\\a''b\\Jmail.exe"));
        assert!(s.contains("$ExpectedSha256 = ''"));
    }

    #[test]
    fn w42_version_matches_semantics() {
        assert!(version_matches("0.8.14.0", "0.8.14"));
        assert!(version_matches("0.8.14.0", "0.8.14.0"));
        assert!(version_matches("10.0.19041.1", "10.0.19041"));
        assert!(version_matches("10.0.19041.1", "10.0.19041.1"));
        assert!(version_matches("0.8.14.0", "v0.8.14"));
        assert!(!version_matches("0.8.13.0", "0.8.14"));
        assert!(!version_matches("0.8.140.0", "0.8.14"));
        assert!(!version_matches("10.0.19041.1", "10.0.19041.2"));
        assert!(!version_matches("", "0.8.14"));
        assert!(!version_matches("0.8.14.0", ""));
    }

    #[cfg(windows)]
    #[test]
    fn w42_verify_target_exe_version_and_sha() {
        // 用系统 where.exe 副本做夹具（静态读版本资源 + SHA256；不执行产品）
        let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
        let src = Path::new(&windir).join("System32").join("where.exe");
        let dir = std::env::temp_dir().join(format!("jmail-w42-verify-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fixture = dir.join("Jmail.exe");
        std::fs::copy(&src, &fixture).unwrap();
        let ver = exe_version(&fixture).unwrap();
        let three: Vec<&str> = ver.split('.').collect();
        let three_part = format!("{}.{}.{}", three[0], three[1], three[2]);
        let sha = super::super::verify::sha256_file(&fixture).unwrap();
        // 匹配（3 段期望、4 段期望、带 sha）
        assert!(verify_target_exe(&fixture, &three_part, Some(&sha)).is_ok());
        assert!(verify_target_exe(&fixture, &ver, Some(&sha.to_uppercase())).is_ok());
        // 版本旧 → 失败
        let old = verify_target_exe(&fixture, "0.0.1", Some(&sha)).unwrap_err();
        assert!(old.contains("版本不符"), "{old}");
        // 版本对但 sha 不符 → 失败（Move 成功仍是坏件）
        let bad_sha = verify_target_exe(&fixture, &three_part, Some("0".repeat(64).as_str())).unwrap_err();
        assert!(bad_sha.contains("SHA256 不符"), "{bad_sha}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(windows)]
    #[test]
    fn w42_verify_version_uses_snapshot_when_own_path_read_is_stale() {
        // 复现 2026-12-18 LB 0.8.15→0.8.16：运行中旧进程替换自身 exe 后，同路径直读
        // 仍返回旧映像 0.8.15.0；独立路径副本读数是新版 0.8.16.0。修复前此用例失败。
        let target = Path::new("P:\\Program Files (x86)\\Jmail\\Jmail.exe");
        let got = verify_version_with_fallback(
            target,
            "0.8.16",
            |_| Ok("0.8.15.0".to_string()),
            |_| Ok("0.8.16.0".to_string()),
        )
        .expect("独立副本版本匹配时应通过");
        assert_eq!(got, "0.8.16.0");
    }

    #[cfg(windows)]
    #[test]
    fn w42_verify_version_accepts_snapshot_when_direct_read_errors() {
        let target = Path::new("P:\\Program Files (x86)\\Jmail\\Jmail.exe");
        let got = verify_version_with_fallback(
            target,
            "0.8.16",
            |_| Err("无版本资源".to_string()),
            |_| Ok("0.8.16.0".to_string()),
        )
        .expect("直读失败但独立副本匹配时应通过");
        assert_eq!(got, "0.8.16.0");
    }

    #[cfg(windows)]
    #[test]
    fn w42_verify_version_rejects_when_both_reads_mismatch() {
        let target = Path::new("P:\\Program Files (x86)\\Jmail\\Jmail.exe");
        let err = verify_version_with_fallback(
            target,
            "0.8.16",
            |_| Ok("0.8.15.0".to_string()),
            |_| Ok("0.8.15.0".to_string()),
        )
        .unwrap_err();
        assert!(err.contains("版本不符"), "{err}");
        assert!(err.contains("0.8.15.0"), "{err}");
    }

    #[cfg(windows)]
    #[test]
    fn w42_read_version_snapshot_matches_direct_on_real_pe() {
        let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
        let src = Path::new(&windir).join("System32").join("where.exe");
        let dir = std::env::temp_dir().join(format!("jmail-w42-snapshot-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fixture = dir.join("Jmail.exe");
        std::fs::copy(&src, &fixture).unwrap();
        assert_eq!(read_version_from_snapshot(&fixture).unwrap(), exe_version(&fixture).unwrap());
        std::fs::remove_dir_all(&dir).ok();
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
        ];
        for (case, v, s) in cases {
            let d = root.join(case);
            let script = build_defer_ps1(
                &d.join("Jmail.exe"),
                &d.join("jmail.old.exe"),
                &d.join("data").join("update").join("jmail.new.exe"),
                &v,
                Some(&s),
            );
            std::fs::write(out.join(format!("{case}.ps1")), script).unwrap();
        }
    }
}
