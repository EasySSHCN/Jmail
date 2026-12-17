//! Windows 主窗关闭行为偏好（ui-config.json `closeBehavior`）。
//!
//! 三态（LB 2026-12-17）：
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
}
