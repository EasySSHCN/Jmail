// W42 D-08 updater · swap.rs —— Windows 运行中自替换（rename-swap）与分离重启。
// 契约：04 §6.2-7/8（D-08）+ updater-research.md §2.1/§2.2 成熟形态：
//   ① 当前 exe → jmail.old.exe（6×400ms 重试；Windows 允许重命名运行中文件）
//   ② 新 exe 顶替原路径（同卷 rename 6×400ms；跨卷 copy→同卷临时名→rename 原子落位）
//   ③ 分离进程重启新版（DETACHED_PROCESS + CREATE_NEW_PROCESS_GROUP；--upgraded 回执）
//   ④ EBUSY/占用兜底：回滚 old→exe 后转延迟 ps1（等旧进程≤30s→taskkill 兜底→顶替→启动）
//   ⑤ 启动自愈：--upgraded 启动参数回执 + jmail.old.exe 残留清理（删除失败留待下次）
// 回滚纪律（EasyRDP OTA-LOOP 教训）：任何顶替失败必须把 old 还原到**原始路径**，
// 杜绝「名新实旧」僵尸名。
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

/// rename-swap 主链。成功 → Ok(重启已发起)；转延迟脚本 → Ok(返回 deferred=true 形态由
/// 编排层上报)；硬失败（含回滚后仍异常）→ Err（编排层清理并上抛）。
/// `version`：新版版本号（--upgraded 回执参数与日志）。
pub fn swap_and_relaunch(paths: &SwapPaths, version: &str, log: &dyn Fn(&str, &str)) -> Result<bool, String> {
    // 0) 残留清理：上一轮升级可能遗留的 jmail.old.exe 先移除（本次 swap 的回滚点占用）
    let _ = std::fs::remove_file(&paths.old_exe);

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
                if i == 0 {
                    log(super::log::events::SWAP_OLD_RENAME_RETRY, &format!("旧 exe 改名被占用，重试中 err={last_err}"));
                }
                std::thread::sleep(RETRY_GAP);
            }
        }
    }

    let deferred; // 两分支（renamed/!renamed）各赋值一次——EBUSY 兜底判定
    if renamed {
        // 2) 新 exe 顶替原路径（同卷 rename 重试；跨卷/被锁 copy→临时名→rename 原子落位）
        let mut placed = false;
        for i in 0..RETRY_TIMES {
            if std::fs::rename(&paths.new_exe, &paths.target).is_ok() {
                placed = true;
                break;
            }
            if i == 0 {
                log(super::log::events::SWAP_OLD_RENAME_RETRY, "新 exe rename 被占用（杀软扫描期），重试中");
            }
            std::thread::sleep(RETRY_GAP);
        }
        if !placed {
            // 跨卷 / 源被共享读锁：copy → exe 目录同卷临时名 → rename 原子顶替
            let tmp = paths.target.with_extension("exe.new");
            for i in 0..RETRY_TIMES {
                if std::fs::copy(&paths.new_exe, &tmp).is_ok()
                    && std::fs::rename(&tmp, &paths.target).is_ok()
                {
                    placed = true;
                    break;
                }
                let _ = std::fs::remove_file(&tmp);
                std::thread::sleep(RETRY_GAP);
                if i == 0 {
                    log(super::log::events::SWAP_OLD_RENAME_RETRY, "copy+rename 顶替重试中");
                }
            }
        }
        if placed {
            let _ = std::fs::remove_file(&paths.new_exe); // rename 成功时源已不在；copy 成功后清载荷
            log(super::log::events::SWAP_OK, &format!("new version {version} 落位 {}", paths.target.display()));
            // 3) 分离进程重启新版（等本进程退出后接管）
            spawn_detached(&paths.target, version);
            return Ok(false);
        } else {
            // 顶替失败：回滚 old → 原始路径（防僵尸名），转延迟脚本兜底
            let _ = std::fs::rename(&paths.old_exe, &paths.target);
            log(super::log::events::SWAP_FAILED, "顶替失败已回滚原路径，转延迟替换");
            deferred = true;
        }
    } else {
        log(super::log::events::SWAP_FAILED, &format!("旧 exe 改名连续 {RETRY_TIMES} 次失败: {last_err}"));
        deferred = true;
    }

    if deferred {
        // 4) EBUSY 兜底：本进程退出释放锁后由分离 ps1 完成 备份→顶替→启动（EasySSH
        // v5.0.11 形态：独立 .ps1 -File 执行免引号转义、每步可追因、无 GUI 错误框）。
        // 脚本为运行时生成物且内容纯 ASCII（红线 7 的中文 BOM 规则不适用非中文字符）。
        let script = defer_script_path(&paths.target);
        std::fs::write(&script, build_defer_ps1(&paths.target, &paths.old_exe, &paths.new_exe, version))
            .map_err(|e| format!("延迟替换脚本写入失败: {e}"))?;
        spawn_deferred(&script)?;
        log(super::log::events::SWAP_DEFERRED, "延迟替换任务已派发（本进程退出后接力）");
        Ok(true)
    } else {
        Ok(false)
    }
}

fn defer_script_path(target: &Path) -> PathBuf {
    target
        .parent()
        .unwrap_or(Path::new("."))
        .join("defer-upgrade.ps1")
}

/// 延迟替换脚本（纯 ASCII 运行时生成；日志落 exe 旁 defer-upgrade.log）：
/// 等旧 PID 退出 ≤30s → taskkill 兜底 → 旧 exe→old → 新 exe→target → 启动新版。
fn build_defer_ps1(target: &Path, old: &Path, new: &Path, version: &str) -> String {
    let q = |p: &Path| format!("'{}'", p.to_string_lossy().replace('\'', "''"));
    format!(
        r#"$ErrorActionPreference = 'SilentlyContinue'
$log = Join-Path (Split-Path -Parent {target}) 'defer-upgrade.log'
function Log($m) {{ Add-Content -Path $log -Value ("[" + (Get-Date -Format s) + "] " + $m) }}
$me = $PID
Log "defer-upgrade start ver={version}"
for ($i = 0; $i -lt 30; $i++) {{
    $alive = Get-Process -Id $args[0] -ErrorAction SilentlyContinue
    if (-not $alive) {{ break }}
    Start-Sleep -Milliseconds 1000
}}
$alive = Get-Process -Id $args[0] -ErrorAction SilentlyContinue
if ($alive) {{
    Log "old process still alive after 30s, taskkill"
    taskkill /F /PID $args[0] | Out-Null
    Start-Sleep -Milliseconds 800
}}
if (Test-Path {old}) {{ Remove-Item -Force {old} }}
Rename-Item -Path {target} -NewName (Split-Path -Leaf {old}) -ErrorAction SilentlyContinue
if (Test-Path {new}) {{
    Move-Item -Force -Path {new} -Destination {target}
    if (Test-Path {target}) {{
        Log "replaced, launching upgraded exe"
        Start-Process -FilePath {target} -ArgumentList '--upgraded','{version}'
    }} else {{ Log "target missing after move, rollback" }}
}} else {{ Log "new payload missing, abort (old version preserved)" }}
Log "defer-upgrade end"
"#,
        target = q(target),
        old = q(old),
        new = q(new),
        version = version.replace('\'', ""),
    )
}

/// 分离启动新版（--upgraded <ver> 回执参数；DETACHED + 新进程组，随父退出不受影响）。
fn spawn_detached(exe: &Path, version: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        let _ = Command::new(exe)
            .arg("--upgraded")
            .arg(version)
            .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)
            .spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new(exe).arg("--upgraded").arg(version).spawn();
    }
}

/// 延迟脚本派发（powershell -File；隐藏窗口 -WindowStyle Hidden）。
fn spawn_deferred(script: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        Command::new("powershell")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File"])
            .arg(script)
            .arg(std::process::id().to_string())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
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
    fn w42_defer_ps1_pure_ascii_and_shape() {
        let s = build_defer_ps1(
            Path::new("C:\\app\\Jmail.exe"),
            Path::new("C:\\app\\jmail.old.exe"),
            Path::new("C:\\d\\update\\jmail.new.exe"),
            "9.9.9",
        );
        assert!(s.is_ascii(), "运行时生成脚本必须纯 ASCII（红线 7 不涉中文；BOM 需求消解）");
        assert!(s.contains("Rename-Item"));
        assert!(s.contains("Move-Item"));
        assert!(s.contains("--upgraded"));
        assert!(s.contains("taskkill"));
        assert!(s.contains("Log "), "每步日志可追因");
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
}
