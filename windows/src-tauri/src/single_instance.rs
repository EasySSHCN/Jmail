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
}
