// R-20261218 新邮件通知点击：主窗前台加固（Windows）。
// 背景：0.8.16 Windows 测试机 实测 —— 点击通知后主窗未前置（前台仍 explorer）。除点击回调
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
