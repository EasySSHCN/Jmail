//! Windows 主窗关闭行为偏好（ui-config.json `closeBehavior`）。
//!
//! 三态（项目负责人 2026-12-17）：
//! - `ask`：每次询问（缺省 / 旧配置迁移默认）
//! - `tray`：最小化到托盘（隐藏主窗，保留托盘图标与后台）
//! - `quit`：完全退出（复用既有 app.exit(0) 退出流程）
//!
//! 持久真源是 data\ui-config.json（与全部界面偏好同一文件；写入在
//! 前端 store.saveUiPatch，壳侧这里只读，避免双写竞态）。
use std::path::Path;

pub const CLOSE_BEHAVIOR_KEY: &str = "closeBehavior";
pub const DEFAULT_CLOSE_BEHAVIOR: CloseBehavior = CloseBehavior::Ask;

/// 优雅退出（app.exit(0)）的等待上限：正常路径由事件循环 ExitWithCode(0)
/// 收尾（通常 <1s）；超过该上限进程仍在则由看门狗强制终止（见 main.rs
/// arm_exit_fallback_watchdog）。仅兜底，不改变正常退出语义。
pub const EXIT_FALLBACK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseBehavior {
    Ask,
    MinimizeToTray,
    Quit,
}

/// 壳侧动作（由 CloseRequested 分支消费）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseAction {
    /// 阻止关闭并通知前端弹询问对话框。
    Prompt,
    /// 保存窗口状态后隐藏主窗（托盘保留）。
    HideToTray,
    /// 保存窗口状态后走既有退出流程。
    Quit,
}

impl CloseBehavior {
    /// 从 ui-config.json 的 `closeBehavior` 值归一化：未知/缺失/非字符串 → ask。
    pub fn from_value(v: Option<&serde_json::Value>) -> Self {
        match v.and_then(|x| x.as_str()) {
            Some("tray") => Self::MinimizeToTray,
            Some("quit") => Self::Quit,
            _ => Self::Ask,
        }
    }

    pub fn action(self) -> CloseAction {
        match self {
            Self::Ask => CloseAction::Prompt,
            Self::MinimizeToTray => CloseAction::HideToTray,
            Self::Quit => CloseAction::Quit,
        }
    }

    /// 「点 X 后是否保留进程」：仅“最小化到托盘”为真；ask 需再问、quit 必须退出。
    pub fn keeps_process_on_close(self) -> bool {
        matches!(self, Self::MinimizeToTray)
    }
}

/// 「该关闭动作是否保留后台进程」：仅 HideToTray 为真；Prompt/Quit 都不保留
/// （Prompt 由对话框的最终选择决定 tray/quit）。单测锁定「托盘才保留进程」。
pub fn action_keeps_process(action: CloseAction) -> bool {
    matches!(action, CloseAction::HideToTray)
}

/// 显式移除托盘图标后、请求退出前的短暂等待：`Shell_NotifyIconW(NIM_DELETE)` 由
/// tray-icon 0.27 的 `platform_impl::TrayIcon::drop` 发出（NIM_DELETE → DestroyWindow）。
/// `remove_tray_by_id` 返回最后一个 `TrayIcon` handle，drop 它即触发删除；随后若
/// 进程立刻终止，Explorer 可能尚未消化删除消息 → 旧图标残留到鼠标划过才消失。
/// 120ms 处于 100–300ms 经验窗，正常退出路径仍远小于 5s 看门狗。
pub const TRAY_REMOVE_SETTLE: std::time::Duration = std::time::Duration::from_millis(120);

/// 退出前托盘清理（依赖注入便于单测锁定调用顺序）：
/// remove（从 Tauri manager 摘除并取得最后一个 handle）→ hide（NIM_MODIFY 隐藏）→
/// drop（最后一个 Rc 归零 → tray-icon Drop → Shell_NotifyIconW(NIM_DELETE) +
/// DestroyWindow）→ settle（等待 Explorer 处理删除）。
/// 返回 remove 是否命中托盘；未命中仍执行 settle（无副作用）。
pub fn clear_tray_before_exit<T, R, H, S>(remove: R, hide: H, settle: S) -> bool
where
    R: FnOnce() -> Option<T>,
    H: FnOnce(&T),
    S: FnOnce(std::time::Duration),
{
    let tray = remove();
    let removed = tray.is_some();
    if let Some(tray) = tray {
        hide(&tray);
        drop(tray); // 必须在 settle 之前：Drop 发出 NIM_DELETE
    }
    settle(TRAY_REMOVE_SETTLE);
    removed
}

/// 读取偏好：文件不存在 / JSON 损坏 / 无字段 / 非法值一律回退 `Ask`
/// （旧版 ui-config.json 没有 closeBehavior ⇒ 迁移默认 = 每次询问）。
pub fn read_close_behavior(data_dir: &Path) -> CloseBehavior {
    let raw = match std::fs::read_to_string(data_dir.join("ui-config.json")) {
        Ok(s) => s,
        Err(_) => return DEFAULT_CLOSE_BEHAVIOR,
    };
    let cfg: serde_json::Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(_) => return DEFAULT_CLOSE_BEHAVIOR,
    };
    CloseBehavior::from_value(cfg.get(CLOSE_BEHAVIOR_KEY))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "jmail-close-behavior-{}-{}-{}",
            std::process::id(),
            tag,
            n
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("创建测试临时目录");
        dir
    }

    fn write_cfg(dir: &Path, body: &str) {
        std::fs::write(dir.join("ui-config.json"), body).expect("写测试配置");
    }

    #[test]
    fn close_behavior_reads_three_states() {
        let dir = temp_dir("three");
        write_cfg(&dir, r#"{"closeBehavior":"ask"}"#);
        assert_eq!(read_close_behavior(&dir), CloseBehavior::Ask);
        write_cfg(&dir, r#"{"closeBehavior":"tray"}"#);
        assert_eq!(read_close_behavior(&dir), CloseBehavior::MinimizeToTray);
        write_cfg(&dir, r#"{"closeBehavior":"quit"}"#);
        assert_eq!(read_close_behavior(&dir), CloseBehavior::Quit);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_config_without_close_behavior_migrates_to_ask() {
        let dir = temp_dir("legacy");
        write_cfg(
            &dir,
            r#"{"version":1,"buttons":["receive","compose"],"windowState":{"w":1280.0,"h":800.0}}"#,
        );
        assert_eq!(read_close_behavior(&dir), CloseBehavior::Ask);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_or_invalid_config_defaults_to_ask() {
        let dir = temp_dir("missing");
        // 无 ui-config.json
        assert_eq!(read_close_behavior(&dir), CloseBehavior::Ask);
        // JSON 损坏
        write_cfg(&dir, "{not json");
        assert_eq!(read_close_behavior(&dir), CloseBehavior::Ask);
        // 非法字符串 / 非字符串
        write_cfg(&dir, r#"{"closeBehavior":"bogus"}"#);
        assert_eq!(read_close_behavior(&dir), CloseBehavior::Ask);
        write_cfg(&dir, r#"{"closeBehavior":123}"#);
        assert_eq!(read_close_behavior(&dir), CloseBehavior::Ask);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn close_actions_map_to_expected_behavior() {
        assert_eq!(CloseBehavior::Ask.action(), CloseAction::Prompt);
        assert_eq!(
            CloseBehavior::MinimizeToTray.action(),
            CloseAction::HideToTray
        );
        assert_eq!(CloseBehavior::Quit.action(), CloseAction::Quit);
    }

    /// 三态语义锁定：只有 tray 保留进程；ask/quit 都不保留（ask 对话框选完
    /// 后 tray→保留 / quit→退出，与设置页三态共用同一 closeBehavior 值）。
    #[test]
    fn only_tray_keeps_process_alive() {
        assert!(!CloseBehavior::Ask.keeps_process_on_close());
        assert!(CloseBehavior::MinimizeToTray.keeps_process_on_close());
        assert!(!CloseBehavior::Quit.keeps_process_on_close());
        assert!(!action_keeps_process(CloseBehavior::Ask.action()));
        assert!(action_keeps_process(CloseBehavior::MinimizeToTray.action()));
        assert!(!action_keeps_process(CloseBehavior::Quit.action()));
    }

    /// 前端 store 落盘的字符串字面量必须与壳侧消费一致（ask/tray/quit）；
    /// 任一值读错都会导致「设置成退出却仍驻留」或反之。
    #[test]
    fn persisted_string_values_match_close_actions() {
        for (raw, behavior, action, keeps) in [
            ("ask", CloseBehavior::Ask, CloseAction::Prompt, false),
            (
                "tray",
                CloseBehavior::MinimizeToTray,
                CloseAction::HideToTray,
                true,
            ),
            ("quit", CloseBehavior::Quit, CloseAction::Quit, false),
        ] {
            let v = serde_json::Value::String(raw.to_string());
            let got = CloseBehavior::from_value(Some(&v));
            assert_eq!(got, behavior, "ui-config closeBehavior={raw}");
            assert_eq!(got.action(), action);
            assert_eq!(action_keeps_process(got.action()), keeps);
        }
    }

    /// 退出兜底超时有界（过短会误杀优雅退出/WebView2 收尾；过长等于没有兜底）。
    #[test]
    fn exit_fallback_timeout_is_bounded() {
        assert!(EXIT_FALLBACK_TIMEOUT >= std::time::Duration::from_secs(2));
        assert!(EXIT_FALLBACK_TIMEOUT <= std::time::Duration::from_secs(15));
    }

    /// 退出前托盘清理调用顺序：remove → hide → drop(NIM_DELETE) → settle，
    /// 且 settle 必须发生在 drop 之后（否则 Explorer 可能收不到删除消息 → ghost tray）。
    #[test]
    fn exit_clears_tray_before_settle() {
        use std::cell::RefCell;
        use std::rc::Rc;

        struct FakeTray {
            log: Rc<RefCell<Vec<&'static str>>>,
        }
        impl Drop for FakeTray {
            fn drop(&mut self) {
                self.log.borrow_mut().push("drop");
            }
        }

        let log = Rc::new(RefCell::new(Vec::<&'static str>::new()));
        let log_remove = log.clone();
        let log_hide = log.clone();
        let log_settle = log.clone();
        let removed = clear_tray_before_exit(
            move || {
                log_remove.borrow_mut().push("remove");
                Some(FakeTray { log: log_remove.clone() })
            },
            move |_tray| log_hide.borrow_mut().push("hide"),
            move |d| {
                assert_eq!(d, TRAY_REMOVE_SETTLE);
                log_settle.borrow_mut().push("settle");
            },
        );
        assert!(removed);
        assert_eq!(
            *log.borrow(),
            vec!["remove", "hide", "drop", "settle"],
            "托盘清理必须在退出等待前完成 hide/drop（NIM_DELETE）"
        );
        assert!(TRAY_REMOVE_SETTLE >= std::time::Duration::from_millis(100));
        assert!(TRAY_REMOVE_SETTLE <= std::time::Duration::from_millis(300));
        assert!(TRAY_REMOVE_SETTLE < EXIT_FALLBACK_TIMEOUT);

        // 未命中托盘（异常/已移除）也要走 settle，且不得 panic。
        let log2 = Rc::new(RefCell::new(Vec::<&'static str>::new()));
        let log2_settle = log2.clone();
        let removed2 = clear_tray_before_exit::<FakeTray, _, _, _>(
            || None,
            |_| unreachable!("无托盘时不应调用 hide"),
            move |_| log2_settle.borrow_mut().push("settle"),
        );
        assert!(!removed2);
        assert_eq!(*log2.borrow(), vec!["settle"]);
    }
}
