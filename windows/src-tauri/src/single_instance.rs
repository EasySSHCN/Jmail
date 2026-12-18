//! 单实例守卫与托盘唯一性的壳侧可测逻辑（R-20261218）。
//!
//! 锁与跨实例消息通道由 tauri-plugin-single-instance（Windows 实现）提供：
//!   - 命名互斥量 `<identifier>-sim`（identifier = com.jmail.app）判定是否已有实例；
//!   - 第一实例创建隐藏消息窗 `<identifier>-siw`（class `<identifier>-sic`）；
//!   - 第二实例经 WM_COPYDATA 把 argv + cwd 转发给第一实例回调，
//!     随后 cleanup_before_exit + exit(0)。插件在 plugin setup 阶段完成判定
//!     （Tauri Builder::build 内、app setup 之前），因此第二实例不会走到
//!     splash / 主窗 / 托盘创建。
//!   - 命名互斥量随进程终止（含 5s 看门狗 process::exit）由 OS 自动释放。
//!
//! 本模块只放纯决策：第二实例到来时第一实例该前置哪个窗口、托盘是否允许再建。
//! 这样单测可直接覆盖（不启动被测 exe，遵守「禁止在本机运行被测产品的 Windows 端」）。

/// Tauri 托盘图标 id（build_tray 创建 / set_tray_menu 重建 / quit_app 移除共用同一 id）。
pub const TRAY_ID: &str = "jmail-tray";

/// 单实例命名互斥量名（与 tauri-plugin-single-instance 2.5.5 Windows 实现一致：
/// identifier = com.jmail.app → `<identifier>-sim`；本 crate 未启用 semver feature）。
pub const INSTANCE_MUTEX_NAME: &str = "com.jmail.app-sim";

/// 升级拉起的新进程等待旧进程释放互斥量的上限。旧 0.8.17 spawn 新进程后
/// sleep 1.2s 才 app.exit(0)；0.8.18 独立 updater 链同样是延迟退出，留足余量。
pub const UPGRADE_PRIMARY_WAIT: std::time::Duration = std::time::Duration::from_secs(8);

///  argv 是否为「升级拉起」：含 `--upgraded` 或 `--upgrade-id`（支持 `--flag` 与
/// `--flag=value` 两种形态；args 含 argv[0]）。这类启动是升级链拉起的**新主进程**，
/// 不得被 single-instance 判成「第二实例 → 唤醒旧进程 → exit(0)」。
pub fn is_upgrade_launch_args(args: &[String]) -> bool {
    args.iter().skip(1).any(|a| {
        let a = a.as_str();
        a == "--upgraded"
            || a.starts_with("--upgraded=")
            || a == "--upgrade-id"
            || a.starts_with("--upgrade-id=")
    })
}

/// 是否注册 single-instance 插件：
/// - 普通启动（upgrade_launch=false）：始终注册 → 既有单实例唤醒行为不变。
/// - 升级拉起：旧实例还在时先不注册（否则插件 setup 会判第二实例并 exit(0)，
///   升级进程直接死掉）；等旧实例退出（互斥量消失）后再按普通主实例注册，使
///   之后用户双击仍走单实例唤醒；等待超时仍不注册（优先保证升级进程存活）。
pub fn should_register_single_instance(upgrade_launch: bool, old_instance_gone: bool) -> bool {
    !upgrade_launch || old_instance_gone
}

/// 等待旧实例释放单实例互斥量（只查询不持有）：不存在/已消失 → true；
/// 超时仍存在（或无法确认已消失）→ false。非 Windows 平台恒 true（测试宿主行为）。
#[cfg(windows)]
pub fn wait_until_instance_gone(mutex_name: &str, timeout: std::time::Duration) -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
    let wide: Vec<u16> = mutex_name.encode_utf16().chain(std::iter::once(0)).collect();
    let deadline = std::time::Instant::now() + timeout;
    loop {
        // OpenMutexW 成功 = 旧实例仍持有互斥量（查询所得句柄需关闭，不改变持有者）。
        match unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, PCWSTR(wide.as_ptr())) } {
            Ok(h) => {
                let _ = unsafe { CloseHandle(h) };
            }
            Err(e) => {
                // ERROR_FILE_NOT_FOUND（0x80070002）= 命名互斥量已不存在 → 旧进程已退出。
                if e.code().0 == (0x8007_0002u32 as i32) {
                    return true;
                }
            }
        }
        if std::time::Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

#[cfg(not(windows))]
pub fn wait_until_instance_gone(_mutex_name: &str, _timeout: std::time::Duration) -> bool {
    true
}

/// 第二实例到来时第一实例前置的目标窗口。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WakeTarget {
    /// 主窗已就绪：show + unminimize + set_focus（托盘隐藏态即被唤醒）。
    Main,
    /// 主窗尚未创建（便携主密码解锁期）：前置解锁窗。
    Unlock,
    /// 启动期前置 splash。
    Splash,
    /// 主窗加载中（「先隐后显」防白屏）且无启动窗可前置：不抢 show，等主窗自身
    /// main_window_ready 后显示。
    StartupInProgress,
    /// 无窗口可前置。
    None,
}

/// 唤醒目标选择纯函数：已就绪主窗优先 → 启动窗 → 主窗加载中不动窗口。
///
/// 关键约束：主窗存在但尚未 ready 时不得 show——W23 实证 WebView2 pre-paint 期
/// 显窗会整窗白屏（R-023 v2「先隐后显」）。此时候选启动窗（splash/unlock）前置。
pub fn wake_target(
    has_main: bool,
    main_ready: bool,
    has_unlock: bool,
    has_splash: bool,
) -> WakeTarget {
    if has_main {
        if main_ready {
            return WakeTarget::Main;
        }
        if has_splash {
            return WakeTarget::Splash;
        }
        if has_unlock {
            return WakeTarget::Unlock;
        }
        return WakeTarget::StartupInProgress;
    }
    if has_unlock {
        WakeTarget::Unlock
    } else if has_splash {
        WakeTarget::Splash
    } else {
        WakeTarget::None
    }
}

/// 托盘唯一性守卫：同 id 托盘已注册 → 不再新建（build_tray 幂等）。
///
/// 正常路径由单实例插件保证只有第一实例进入 setup；此守卫防任何重复调用
/// build_tray 的路径再建第二个图标（始终复用同一 TRAY_ID）。
pub fn should_build_tray(tray_already_registered: bool) -> bool {
    !tray_already_registered
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ready_main_window_is_preferred_and_woken() {
        // 托盘隐藏态：主窗存在且已就绪 → 必须 show/focus 主窗（即使残留启动窗）。
        assert_eq!(wake_target(true, true, false, false), WakeTarget::Main);
        assert_eq!(wake_target(true, true, true, true), WakeTarget::Main);
    }

    #[test]
    fn unready_main_window_is_not_shown_to_avoid_white_flash() {
        // W23：主窗 pre-paint 期显窗会白屏 → 改前置启动窗；无启动窗则不动。
        assert_eq!(wake_target(true, false, false, true), WakeTarget::Splash);
        assert_eq!(wake_target(true, false, true, false), WakeTarget::Unlock);
        assert_eq!(
            wake_target(true, false, false, false),
            WakeTarget::StartupInProgress
        );
    }

    #[test]
    fn no_main_window_falls_back_to_startup_windows() {
        // 便携主密码解锁期（无主窗）：前置 unlock；启动早期只有 splash：前置 splash。
        assert_eq!(wake_target(false, false, true, true), WakeTarget::Unlock);
        assert_eq!(wake_target(false, false, false, true), WakeTarget::Splash);
        assert_eq!(wake_target(false, false, false, false), WakeTarget::None);
    }

    #[test]
    fn tray_build_guard_is_unique() {
        // 不存在 → 允许建（第一实例）；已存在 → 拒绝再建（重复启动/重复调用不新增图标）。
        assert!(should_build_tray(false));
        assert!(!should_build_tray(true));
    }

    fn args(list: &[&str]) -> Vec<String> {
        let mut v = vec!["Jmail.exe".to_string()];
        v.extend(list.iter().map(|s| s.to_string()));
        v
    }

    #[test]
    fn upgrade_launch_args_detection() {
        // 0.8.17 旧 updater：--upgraded <ver>
        assert!(is_upgrade_launch_args(&args(&["--upgraded", "0.8.18"])));
        // 0.8.18 独立 updater：--upgraded <ver> --upgrade-id <id>
        assert!(is_upgrade_launch_args(&args(&[
            "--upgraded",
            "0.8.19",
            "--upgrade-id",
            "up-123"
        ])));
        // = 形态与只有 --upgrade-id 的形态
        assert!(is_upgrade_launch_args(&args(&["--upgraded=0.8.18"])));
        assert!(is_upgrade_launch_args(&args(&["--upgrade-id=up-123"])));
        // 普通双击/普通参数 → 不是升级拉起
        assert!(!is_upgrade_launch_args(&args(&[])));
        assert!(!is_upgrade_launch_args(&args(&["--data-dir=C:/tmp"])));
        // 近似串不得误判
        assert!(!is_upgrade_launch_args(&args(&["--upgradedness", "1"])));
        assert!(!is_upgrade_launch_args(&args(&["--upgrade-identifier"])));
        // argv[0] 本身即使含该串也不算
        assert!(!is_upgrade_launch_args(&["--upgraded".to_string()]));
    }

    #[test]
    fn upgrade_launch_single_instance_registration_decision() {
        // 普通启动：始终注册（单实例唤醒行为不变，不依赖旧实例状态）
        assert!(should_register_single_instance(false, true));
        assert!(should_register_single_instance(false, false));
        // 升级拉起：旧实例仍在 → 不注册（不被判第二实例 exit）；旧实例已退出 → 注册
        // 为主实例（之后用户双击仍走单实例唤醒）。
        assert!(!should_register_single_instance(true, false));
        assert!(should_register_single_instance(true, true));
    }

    #[test]
    fn wait_returns_true_for_absent_mutex() {
        let name = format!("jmail-test-absent-mutex-{}", std::process::id());
        assert!(wait_until_instance_gone(
            &name,
            std::time::Duration::from_millis(100)
        ));
    }
}
