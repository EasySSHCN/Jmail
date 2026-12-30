// 相关改进 新邮件通知点击：主窗前台加固（Windows）。
// 背景：0.8.16 测试通道 实测 —— 点击通知后主窗未前置（前台仍 explorer）。除点击回调
// 未触发（见 store.ts）外，壳侧 show/unminimize/set_focus 是异步投递，紧接的
// set_focus 可能读到旧 window flags 而跳过；且 Windows 前台锁会阻止后台进程
// SetForegroundWindow。这里显式 AttachThreadInput + topmost 翻转 + BringWindowToTop
// + SetForegroundWindow，并投到主线程事件循环执行（排在 show/unminimize 之后）。
use tauri::Manager;

/// 主窗前台加固（show/unminimize 之后调用；非 Windows 空实现）
pub(crate) fn force_main_window(app: &tauri::AppHandle, w: &tauri::WebviewWindow) {
    #[cfg(windows)]
    {
        let Ok(hwnd) = w.hwnd() else { return };
        let raw = hwnd.0 as isize;
        let app2 = app.clone();
        let _ = app.run_on_main_thread(move || {
            // SAFETY: raw 来自已存在的主窗 HWND；仅在主线程事件循环内调用 Win32。
            let ok = unsafe { force_foreground_raw(raw) };
            if let Some(st) = app2.try_state::<crate::AppState>() {
                crate::commands::boot_log(
                    &st.data_dir,
                    if ok {
                        "focus_main_window_forced"
                    } else {
                        "focus_main_window_failed"
                    },
                );
            }
        });
    }
    #[cfg(not(windows))]
    {
        let _ = (app, w);
    }
}

/// 新邮件提醒窗的防抢焦点加固：把顶层窗口的扩展样式设为 WS_EX_NOACTIVATE。
/// 与 builder 的 `.focusable(false)` 双保险——tao 在后续 show/set_position 时
/// 会按内部 FOCUSABLE 标志重算扩展样式，因此仅一次性 SetWindowLongPtr 不够稳。
/// 返回最终样式是否带 WS_EX_NOACTIVATE（非 Windows 恒 true，无此概念）。
#[cfg(windows)]
pub(crate) fn ensure_no_activate(w: &tauri::WebviewWindow) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_NOACTIVATE,
    };
    let Ok(hwnd) = w.hwnd() else { return false };
    if hwnd.0.is_null() {
        return false;
    }
    let hwnd = HWND(hwnd.0);
    let flag = WS_EX_NOACTIVATE.0 as isize;
    // SAFETY: hwnd 来自已存在的提醒窗；只在同进程内读写窗口样式位。
    unsafe {
        let current = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let wanted = current | flag;
        if wanted != current {
            let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, wanted);
        }
        (GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & flag) != 0
    }
}

#[cfg(not(windows))]
pub(crate) fn ensure_no_activate(_w: &tauri::WebviewWindow) -> bool {
    true
}

/// 2026-12-26 相关改进 / 协调方-APP-20261226-JMCHD-05（测试通道 r5 焦点 FAIL 修复）：
/// 不激活显示提醒窗。
///
/// RCA：tauri/tao 的 `WebviewWindow::show()` 在 Windows 上按内部可见性标志执行
/// `ShowWindow(.., SW_SHOW)`，即使扩展样式带 WS_EX_NOACTIVATE，也可能把提醒窗
/// 置为前台（r5 实测：Progman → 进度窗 → 提醒窗成为 foreground）。本函数绕开
/// tao show，纯 Win32：`ShowWindow(SW_SHOWNOACTIVATE)` + `SetWindowPos(HWND_TOPMOST,
/// SWP_NOACTIVATE|SWP_SHOWWINDOW)`；不调用 SetForegroundWindow / BringWindowToTop /
/// SetActiveWindow / SW_SHOW / SW_RESTORE。点击提醒后的主窗置前仍由
/// `mail_alert_activate` → `show_main_window` 负责（不在本函数路径内）。
#[cfg(windows)]
pub(crate) fn show_no_activate(w: &tauri::WebviewWindow) -> Result<(), String> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, ShowWindow, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        SWP_SHOWWINDOW, SW_SHOWNOACTIVATE,
    };
    // 保留 WS_EX_NOACTIVATE（tao 重算样式后也重新置位并回读校验）。
    if !ensure_no_activate(w) {
        return Err("提醒窗防抢焦点样式设置失败".to_string());
    }
    let Ok(hwnd) = w.hwnd() else {
        return Err("提醒窗句柄不可用".to_string());
    };
    if hwnd.0.is_null() {
        return Err("提醒窗句柄不可用".to_string());
    }
    let hwnd = HWND(hwnd.0);
    // SAFETY: hwnd 来自已存在的提醒窗；同进程内 Win32 调用，不激活/不抢前台。
    unsafe {
        // 不激活显示（SW_SHOWNOACTIVATE 不改 foreground HWND）。
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        // 置顶显示且显式 SWP_NOACTIVATE：不改焦点/不激活。
        SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        )
        .map_err(|e| format!("提醒窗不激活显示失败: {e}"))?;
    }
    Ok(())
}

/// 非 Windows：沿用平台 show（无 Windows 前台激活语义）。
#[cfg(not(windows))]
pub(crate) fn show_no_activate(w: &tauri::WebviewWindow) -> Result<(), String> {
    w.show().map_err(|e| format!("提醒窗显示失败: {e}"))
}

/// 2026-12-26 r6d（测试通道 r6c 缺陷）：不激活隐藏提醒窗（Win32 层），与
/// `show_no_activate` 严格配对。
///
/// RCA：`show_no_activate` 用 Win32 直接显示，绕开了 tao 的内部可见性状态
/// （tao 仍认为窗口隐藏）；之后 `mail_alert_hide` / `mail_alert_activate` 调
/// tauri `alert.hide()`（tao `set_visible(false)`）时状态 diff 为空、成为 no-op，
/// 窗口实际仍 `VISIBLE=True`，空壳 380×112 覆盖托盘溢出区并拦截鼠标。本函数
/// 直接 Win32：`ShowWindow(SW_HIDE)` + `SetWindowPos(... SWP_HIDEWINDOW |
/// SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER)`；保留
/// WS_EX_NOACTIVATE，不激活、不改前台/焦点。所有提醒窗隐藏路径统一调用本函数。
#[cfg(windows)]
pub(crate) fn hide_no_activate(w: &tauri::WebviewWindow) -> Result<(), String> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, ShowWindow, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        SWP_NOZORDER, SW_HIDE,
    };
    // 保留 WS_EX_NOACTIVATE（置位并回读校验）。
    if !ensure_no_activate(w) {
        return Err("提醒窗防抢焦点样式设置失败".to_string());
    }
    let Ok(hwnd) = w.hwnd() else {
        return Err("提醒窗句柄不可用".to_string());
    };
    if hwnd.0.is_null() {
        return Err("提醒窗句柄不可用".to_string());
    }
    let hwnd = HWND(hwnd.0);
    // SAFETY: hwnd 来自已存在的提醒窗；同进程内 Win32 调用，只隐藏、不激活/不抢前台。
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
        SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_HIDEWINDOW,
        )
        .map_err(|e| format!("提醒窗不激活隐藏失败: {e}"))?;
    }
    Ok(())
}

/// 非 Windows：沿用平台 hide。
#[cfg(not(windows))]
pub(crate) fn hide_no_activate(w: &tauri::WebviewWindow) -> Result<(), String> {
    w.hide().map_err(|e| format!("提醒窗隐藏失败: {e}"))
}

#[cfg(windows)]
unsafe fn force_foreground_raw(raw: isize) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow,
        SetWindowPos, ShowWindow, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOMOVE, SWP_NOSIZE,
        SWP_SHOWWINDOW, SW_SHOW, SW_RESTORE,
    };
    if raw == 0 {
        return false;
    }
    let hwnd = HWND(raw as *mut core::ffi::c_void);
    // 已最小化/隐藏时先恢复显示（幂等；show/unminimize 已发但事件循环可能尚未处理）
    let _ = ShowWindow(hwnd, SW_RESTORE);
    let _ = ShowWindow(hwnd, SW_SHOW);
    let fg = GetForegroundWindow();
    let fg_tid = GetWindowThreadProcessId(fg, None);
    let cur_tid = GetCurrentThreadId();
    // 附着前台线程输入队列 → 绕过 Windows 前台锁（后台进程 SetForegroundWindow 失败的主因）
    let attached =
        fg_tid != 0 && fg_tid != cur_tid && AttachThreadInput(cur_tid, fg_tid, true).as_bool();
    // topmost 翻转保证 z-order 与激活；再恢复普通层级
    let _ = SetWindowPos(
        hwnd,
        Some(HWND_TOPMOST),
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
    );
    let _ = BringWindowToTop(hwnd);
    let focused = SetForegroundWindow(hwnd).as_bool();
    let _ = SetWindowPos(
        hwnd,
        Some(HWND_NOTOPMOST),
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
    );
    if attached {
        let _ = AttachThreadInput(cur_tid, fg_tid, false);
    }
    focused || GetForegroundWindow() == hwnd
}

#[cfg(test)]
mod tests {
    /// 测试通道 r5 焦点 FAIL（协调方-APP-20261226-JMCHD-05）：提醒窗显示路径必须是
    /// Win32 no-activate 显示，且不出现任何激活/置前 API（静态断言；真实焦点
    /// 对照由后续 测试通道 r6 窗验证）。
    #[test]
    fn show_no_activate_win32_path_is_non_activating() {
        let src = include_str!("foreground.rs");
        let start = src
            .find("#[cfg(windows)]\npub(crate) fn show_no_activate")
            .expect("Win32 show_no_activate");
        let end = src[start..]
            .find("#[cfg(not(windows))]")
            .map(|i| start + i)
            .expect("non-windows fallback");
        let win_impl = &src[start..end];
        for required in [
            "SW_SHOWNOACTIVATE",
            "SWP_NOACTIVATE",
            "SWP_SHOWWINDOW",
            "HWND_TOPMOST",
            "ensure_no_activate(w)",
        ] {
            assert!(
                win_impl.contains(required),
                "不激活显示缺少 {required}: {win_impl}"
            );
        }
        for banned in [
            "SetForegroundWindow",
            "BringWindowToTop",
            "SetActiveWindow",
            "SW_SHOW,",
            "SW_SHOW)",
            "SW_RESTORE",
            ".show()",
        ] {
            assert!(
                !win_impl.contains(banned),
                "不激活显示不得调用 {banned}: {win_impl}"
            );
        }
    }

    /// 测试通道 r6c 缺陷（r6d 修复）：`show_no_activate` 绕开 tao 可见状态后，tauri
    /// `alert.hide()` 会因内部状态 diff 为空而 no-op；隐藏必须走 Win32
    /// `hide_no_activate`（ShowWindow SW_HIDE + SWP_HIDEWINDOW，保留 WS_EX_NOACTIVATE，
    /// 不激活），真实隐藏窗口、不再拦截托盘点击。
    #[test]
    fn hide_no_activate_win32_path_hides_without_activating() {
        let src = include_str!("foreground.rs");
        let start = src
            .find("#[cfg(windows)]\npub(crate) fn hide_no_activate")
            .expect("Win32 hide_no_activate");
        let end = src[start..]
            .find("#[cfg(not(windows))]")
            .map(|i| start + i)
            .expect("non-windows fallback");
        let win_impl = &src[start..end];
        for required in [
            "ShowWindow(hwnd, SW_HIDE)",
            "SWP_HIDEWINDOW",
            "SWP_NOACTIVATE",
            "SWP_NOMOVE",
            "SWP_NOSIZE",
            "SWP_NOZORDER",
            "ensure_no_activate(w)",
        ] {
            assert!(
                win_impl.contains(required),
                "不激活隐藏缺少 {required}: {win_impl}"
            );
        }
        for banned in [
            "SetForegroundWindow",
            "BringWindowToTop",
            "SetActiveWindow",
            "SW_SHOW",
            "SW_RESTORE",
            ".show()",
            ".hide()",
        ] {
            assert!(
                !win_impl.contains(banned),
                "不激活隐藏不得调用 {banned}: {win_impl}"
            );
        }
    }
}
