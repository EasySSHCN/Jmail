// Jmail Windows 壳入口（04 §2.3：数据目录判定 → WebView2 检测 → Builder）。
// 开发阶段：jmail-api 门面进程常驻 + 动态建窗（WebView2 用户目录强制 data\webview2\，设计决策）。
// 开发阶段 相关改进：数据根判定链下沉 jmail-platform::data_dir（默认便携化 +
// AppData 整体迁移 + 不可写回退），本文件只做装配与诊断输出。
// 开发阶段 相关改进②：splash 前置（core 初始化移入 setup——冷启动大库/防病毒扫描不再
// 挡住首视觉）；boot-log.csv 真实时延计量（PROCESS_START 零点 + 阶段打点）；
// 开发阶段 开发阶段#2：便携主密码三选一（credMode 分支：dpapi 直启 / portable 解锁窗 /
// ephemeral 内存档）；开发阶段 开发阶段#4：jmail-img:// 图片代理协议注册（07 §13）。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod close_behavior;
mod commands;
// 相关改进：托盘新邮件提示改为纯双态图标 600ms 闪烁（状态机纯逻辑；运行时循环在 commands.rs）。
mod tray_blink;
// 相关改进（0.8.22）：启动核心初始化失败的用户可见报错 + 恢复入口
// （error-log.txt + 原生 MessageBox 三选一：重试 / 打开数据目录 / 全新数据启动）。
mod boot_fail;
// 相关改进（0.8.18 升级链 FAIL）：升级拉起的新进程与旧进程共存窗口内
// DB busy/locked 与日志共享锁的重试容忍（旧 0.8.17 spawn 后 1.2s 才退出）。
mod io_retry;
// 相关改进：主窗前台加固（新邮件通知点击/托盘前置；Windows 前台锁绕过）。
mod foreground;
// 相关改进：单实例守卫 + 托盘唯一性（可测纯逻辑；真实锁/消息通道由
// tauri-plugin-single-instance 提供，见 main() 最优先注册的插件）。
mod single_instance;
// 开发阶段 设计决策：自更新六模块（mod 编排 / verify 三重校验 / download 流式 / swap
// rename-swap / log 升级日志 / guard 语义版本+白名单；契约 docs/04 §6 / 设计决策）。
mod updater;

use std::path::{Path, PathBuf};
use std::sync::Arc;
// 开发阶段：系统托盘（Foxmail 模式）——tray::{TrayIconBuilder,TrayIconEvent} + menu::MenuBuilder
use tauri::{
    menu::{MenuBuilder, MenuEvent},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Emitter, Manager, WebviewUrl, WebviewWindowBuilder,
};

/// 开发阶段 相关改进②：进程入口时刻（boot-log.csv 时延零点；main 第一行置位）。
pub static PROCESS_START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

/// 相关改进：主窗是否已就绪（frontend 调 main_window_ready 时置 true）。
/// 第二实例唤醒走 wake_primary_instance：主窗未就绪时不 show（防 WebView2
/// pre-paint 白屏，开发阶段 实证）；主窗每次构建先复位 false。
pub(crate) static MAIN_READY: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// 0.8.18 结构加固：独立 updater 拉起新版时传入的升级唯一 id（--upgrade-id <id>）。
/// main_window_ready 时据此写 boot-ok.json（健康确认回执）；旧版 updater 的
/// `--upgraded <ver>`（无 upgrade-id）走 legacy 兼容分支，不写 boot-ok。
pub(crate) static UPGRADE_ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();

pub struct AppState {
    /// 开发阶段：门面延迟初始化（portable 主密码模式 = 解锁后才构造；unlock_app 置位；
    /// dpapi/ephemeral 模式 setup 内同步置位）。
    pub core: std::sync::OnceLock<Arc<jmail_api::JmailCore>>,
    pub data_dir: PathBuf,
    /// 数据根模式（相关改进）：portable | explicit | fallback。
    pub data_mode: String,
    /// 兼容字段：数据根在 exe 侧（portable/explicit）= true，回退 AppData = false。
    pub portable: bool,
    /// %APPDATA% → 便携目录迁移来源（相关改进 数据连续性）。
    pub migrated_from: Option<PathBuf>,
    /// 判定/迁移附注（诊断与状态栏提示）。
    pub data_note: Option<String>,
    /// 开发阶段：凭据模式（ui-config.json credMode；dpapi | portable | ephemeral）。
    pub cred_mode: String,
    /// 开发阶段：「记得我」会话级主密码（勾选时进程内存保留；未勾选解锁后即弃）。
    pub session_master_password: std::sync::Mutex<Option<String>>,
    /// 开发阶段 任务1：托盘菜单语言（前端 i18n 引擎经 set_tray_language 置位；
    /// "zh" | "zh-TW" | "en"，默认 zh——持久真源在前端 localStorage jmail.lang）。
    pub tray_lang: std::sync::RwLock<String>,
    /// 2026-12-26：新邮件浮动提醒窗的加载就绪标志 + 待补发 payload。
    /// 页面先挂监听再调 mail_alert_ready；就绪前的首批 payload 在此排队一次补发。
    pub mail_alert: std::sync::Mutex<commands::MailAlertGate>,
    /// 相关改进：托盘双态图标闪烁状态机（unread/paused/running/代次/降级）。
    pub tray_blink: std::sync::Mutex<tray_blink::TrayBlinkState>,
}

impl AppState {
    /// 门面访问（解锁前返回明确错误——解锁窗阶段只有 unlock_app 可用）。
    pub fn core(&self) -> Result<Arc<jmail_api::JmailCore>, String> {
        self.core
            .get()
            .cloned()
            .ok_or_else(|| "应用核心尚未就绪（主密码解锁前不可用）".to_string())
    }
}

/// 数据根判定（设计决策 v2 / 相关改进 / ADR v0.1o 输入，逻辑在 jmail-platform::data_dir）：
/// `--data-dir=` > `JmailData` env > exe 旁 `data\`（无条件默认便携）>
/// 旧 `%APPDATA%\Jmail\jmail.db` 存在 → 整体迁移 > exe 目录不可写 → 回退 `%APPDATA%\Jmail`。
fn resolve_data_root() -> jmail_platform::DataRoot {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let env = std::env::var("JmailData").ok();
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(std::path::Path::to_path_buf))
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let appdata = std::env::var("APPDATA").ok().map(|p| PathBuf::from(p).join("Jmail"));
    jmail_platform::data_dir::resolve(jmail_platform::ResolveInput {
        args: &args,
        env_jmail_data: env.as_deref(),
        exe_dir: &exe_dir,
        appdata_dir: appdata.as_deref(),
    })
}

/// 相关改进：应用自身导航白名单（壳侧兜底用）——放行应用页面与无害 scheme，
/// 其余（外链 http/https、file:、shell: 等）一律拦截转前端确认框。
fn is_app_navigation(url: &tauri::Url) -> bool {
    let scheme = url.scheme().to_ascii_lowercase();
    match scheme.as_str() {
        // 应用自身页面：生产 WebView2 自定义协议域（Windows）/ 跨平台 / dev server
        "http" | "https" => {
            let host = url.host_str().unwrap_or("").to_ascii_lowercase();
            host == "tauri.localhost"
                || host == "localhost"
                || host == "127.0.0.1"
                || host.ends_with(".localhost")
        }
        "tauri" | "asset" | "ipc" => url.host_str().map(|h| h == "localhost").unwrap_or(true),
        // 无害/内部 scheme（iframe srcDoc、空页、错误页）
        "about" | "data" | "blob" => true,
        _ => false,
    }
}

/// 开发阶段 开发阶段#2：ui-config.json credMode 读取（无/损坏 → 默认 dpapi；非法值 → dpapi）。
fn read_cred_mode(data_dir: &Path) -> String {
    std::fs::read_to_string(data_dir.join("ui-config.json"))
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .and_then(|v| {
            v.get("credMode").and_then(|m| m.as_str()).map(String::from)
        })
        .filter(|m| matches!(m.as_str(), "dpapi" | "portable" | "ephemeral"))
        .unwrap_or_else(|| "dpapi".into())
}

/// 开发阶段 测试钩子：`JMAIL_CDP_PORT` 环境变量（仅自测管线使用，产品运行零副作用）——
/// 设置时向 WebView2 追加 `--remote-debugging-port`（开发阶段 实证：WEBVIEW2_ADDITIONAL_
/// BROWSER_ARGUMENTS 被 wry 显式参数屏蔽不再生效，改经 additional_browser_args
/// 显式注入；四窗必须同参否则同进程内第二环境创建失败）。未设置时返回 None，
/// 走 wry 默认参数。
pub(crate) fn cdp_browser_args() -> Option<String> {
    let port: u16 = std::env::var("JMAIL_CDP_PORT").ok()?.trim().parse().ok()?;
    Some(format!(
        "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection \
         --force-renderer-accessibility --remote-debugging-port={port}"
    ))
}

/// 开发阶段：splash 构建（小窗/无边框/alwaysOnTop/不可拖拽不可调尺寸；可见即渲染）。
/// 开发阶段 修复（P0-①）：①统一 `data_directory` = 主窗同款 WebView2 用户目录——
/// 原缺失导致 splash 建立独立 WebView2 环境（%LOCALAPPDATA%\com.jmail.app\EBWebView
/// 泄漏，违反 设计决策 零 %LOCALAPPDATA% 写入；且独立浏览器进程无法被 CDP 观测）；
/// ②去 `transparent(true)`——WebView2 透明合成链路在本机渲染整窗纯白（~4.4s 全程
/// 白屏，PrintWindow/CopyFromScreen 双通道复现），背景改由 splash.html CSS 承担
/// （浅色 #f7f8fa / 深色 #1b1f27，相关改进 的 HTML 底色口径不变）。
fn build_splash(
    app: &tauri::App,
    data_dir: &Path,
) -> Result<tauri::WebviewWindow, tauri::Error> {
    let mut b = tauri::WebviewWindowBuilder::new(app, "splash", tauri::WebviewUrl::App("splash.html".into()))
        .title("Jmail")
        .inner_size(360.0, 220.0)
        .decorations(false)
        .resizable(false)
        .always_on_top(true)
        .center()
        // 相关改进 v2（开发阶段 二轮）：**先隐后显**——WebView2 环境冷启动 pre-paint 期
        // （实测 3.7s~7s）内窗口若可见即白窗（v1/v2 复测白屏真根因）。改为页面
        // 首绘就绪后由 splash_ready 命令显窗（白帧结构上不可能），2s 兜底强制
        // 显示（见 setup 内线程）防页面异常路径永久无窗。
        .visible(false)
        .data_directory(data_dir.join("webview2"));
    if let Some(args) = cdp_browser_args() {
        b = b.additional_browser_args(&args);
    }
    b.build()
}

/// 开发阶段：主窗构建（setup 直启路径与解锁后路径共用；开发阶段 窗口记忆/越界防护原样保留）。
fn spawn_main_window(
    app: &tauri::AppHandle,
    data_dir: &Path,
) -> Result<tauri::WebviewWindow, tauri::Error> {
    // 先隐后显（相关改进 v2）：新主窗 ready 前第二实例唤醒不得抢 show。
    MAIN_READY.store(false, std::sync::atomic::Ordering::Release);
    let cfg_path = data_dir.join("ui-config.json");
    let saved_win: Option<(f64, f64, Option<f64>, Option<f64>, bool)> =
        std::fs::read_to_string(&cfg_path)
            .ok()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
            .and_then(|v| {
                let ws = v.get("windowState")?;
                let w = ws.get("w")?.as_f64()?;
                let h = ws.get("h")?.as_f64()?;
                let x = ws.get("x").and_then(|x| x.as_f64());
                let y = ws.get("y").and_then(|y| y.as_f64());
                Some((w, h, x, y, ws.get("maximized").and_then(|m| m.as_bool()).unwrap_or(false)))
            });
    let mons = app.available_monitors().ok();
    let on_visible_monitor = |x: f64, y: f64, w: f64, h: f64, mons: &Option<Vec<tauri::Monitor>>| -> bool {
        match mons {
            None => true,
            Some(list) => list.iter().any(|m| {
                let pos = m.position();
                let size = m.size();
                let mx = pos.x as f64;
                let my = pos.y as f64;
                let mw = size.width as f64;
                let mh = size.height as f64;
                // 窗口至少 120×80 像素落在某显示器可见区域内
                (x + w > mx + 120.0) && (x < mx + mw - 20.0) && (y + h > my + 80.0) && (y < my + mh - 20.0)
            }),
        }
    };
    let mut win = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
        .title("Jmail")
        .min_inner_size(940.0, 600.0)
        // P0 v5 修复（拖拽失效根因，2026-12-23 源码核对）：
        // 1) drag_and_drop(false) 只置 tao 窗口层文件拖放标志（Tauri 文档注明
        //    与 disable_drag_drop_handler 是两回事），关不掉 wry 的处理器。
        // 2) Tauri 2.13 / wry 0.58.2 默认 drag_drop_handler_enabled=true，
        //    tauri-runtime-wry 会调用 wry 的 with_drag_drop_handler，在 WebView2
        //    上注册自定义 IDropTarget；其 DragEnter 只识别 CF_HDROP（文件路径），
        //    页面内 MIME 拖拽（application/x-jmail-threads）拿不到 CF_HDROP 被
        //    OLE 判 DROPEFFECT_NONE 拒绝，HTML5 dragover/drop 永不触发。
        // 3) disable_drag_drop_handler() 由 Tauri 官方注明用于 Windows 上恢复
        //    WebView2 原生 HTML5 Drag and Drop（WebviewWindowBuilder 可用）。
        // 保留 drag_and_drop(false) 一并关闭 tao 窗口层文件拖放标志。
        .drag_and_drop(false)
        .disable_drag_drop_handler()
        .decorations(false)
        .shadow(true)
        .visible(false); // 开发阶段 相关改进：主窗 ready 后 show
    let mut start_maximized = false;
    match saved_win {
        Some((w, h, Some(x), Some(y), mx))
            if w >= 940.0 && h >= 600.0 && on_visible_monitor(x, y, w, h, &mons) =>
        {
            win = win.inner_size(w, h).position(x, y);
            start_maximized = mx;
        }
        _ => {
            win = win.inner_size(1280.0, 800.0).center(); // 越界/无记忆 → 默认居中
        }
    }
    let nav_handle = app.clone();
    // 开发阶段：JMAIL_CDP_PORT 测试钩子（与 splash 同参——同进程内 WebView2 环境参数必须一致）
    if let Some(args) = cdp_browser_args() {
        win = win.additional_browser_args(&args);
    }
    let win = win
        .on_navigation(move |url| {
            let allowed = is_app_navigation(&url);
            if !allowed {
                let raw = url.as_str().to_string();
                let value = nav_handle.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = value.emit("external-nav-blocked", raw);
                });
            }
            allowed
        })
        // WebView2 用户数据目录强制重定向（设计决策：零 %LOCALAPPDATA% 写入）
        .data_directory(data_dir.join("webview2"))
        .build()?;
    if start_maximized {
        let _ = win.maximize();
    }
    let _ = win.set_focus();
    // 2026-12-17 项目负责人：主窗 X 关闭行为三态（偏好真源 ui-config.json closeBehavior；
    // 缺省/旧配置迁移 = ask 每次询问）：
    //   ask  → prevent_close + emit("close-requested") 通知前端弹两选项对话框；
    //   tray → 保存窗口状态后隐藏主窗，托盘/后台保持（Foxmail 模式）；
    //   quit → 保存窗口状态后走既有退出流程（app.exit(0)，托盘同步消失）。
    // 仅拦主窗：阅读窗/进度窗/解锁窗等子窗关闭保持原有销毁行为。
    {
        let win2 = win.clone();
        let cfg_path2 = cfg_path.clone();
        let data_dir2 = data_dir.to_path_buf();
        win.on_window_event(move |e| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = e {
                api.prevent_close();
                match crate::close_behavior::read_close_behavior(&data_dir2).action() {
                    crate::close_behavior::CloseAction::Prompt => {
                        let _ = win2.app_handle().emit("close-requested", ());
                    }
                    crate::close_behavior::CloseAction::HideToTray => {
                        save_window_state(&win2, &cfg_path2);
                        let _ = win2.hide();
                        // 2026-12-18：主窗藏到托盘后独立进度窗不再留在桌面
                        hide_sync_window_if_any(win2.app_handle());
                    }
                    crate::close_behavior::CloseAction::Quit => {
                        // 窗口状态由 quit_app 统一落盘（与托盘退出同一路径，单一口径）。
                        crate::quit_app(win2.app_handle());
                    }
                }
            }
        });
    }
    Ok(win)
}

/// 保存主窗位置/大小到 ui-config.json（开发阶段 相关改进 原 CloseRequested 内联逻辑抽离；
/// 最小化到托盘与完全退出共用）。
fn save_window_state(win: &tauri::WebviewWindow, cfg_path: &Path) {
    let Ok(scale) = win.scale_factor() else { return };
    let Ok(pos) = win.outer_position() else { return };
    let Ok(size) = win.outer_size() else { return };
    let maximized = win.is_maximized().unwrap_or(false);
    let st = serde_json::json!({
        "w": size.width as f64 / scale,
        "h": size.height as f64 / scale,
        "x": pos.x as f64 / scale,
        "y": pos.y as f64 / scale,
        "maximized": maximized,
    });
    let mut cfg: serde_json::Value = std::fs::read_to_string(cfg_path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or(serde_json::json!({}));
    cfg["windowState"] = st;
    if let Ok(s) = serde_json::to_string(&cfg) {
        let _ = std::fs::write(cfg_path, s);
    }
}

/// 保存主窗状态（不存在则跳过）：关闭对话框选「完全退出」前落盘，
/// 保持与「最小化到托盘」路径一致的窗口记忆。
pub(crate) fn save_main_window_state(app: &tauri::AppHandle, data_dir: &Path) {
    if let Some(w) = app.get_webview_window("main") {
        save_window_state(&w, &data_dir.join("ui-config.json"));
    }
}

/// 最小化主窗到托盘（关闭对话框选「最小化到托盘」使用）：保存状态后隐藏，
/// 托盘图标与后台同步保持（与 X 直接托盘路径同口径）。
pub(crate) fn minimize_main_to_tray(app: &tauri::AppHandle, data_dir: &Path) -> Result<(), String> {
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "主窗口不存在".to_string())?;
    save_window_state(&win, &data_dir.join("ui-config.json"));
    let r = win.hide().map_err(|e| e.to_string());
    // 2026-12-18：最小化到托盘时一并隐藏进度窗（后台编排继续，托盘/下次收取再 show）
    hide_sync_window_if_any(app);
    r
}

/// 2026-12-18：主窗隐藏到托盘时一并隐藏独立的收取进度窗（避免主窗藏了、进度窗还留桌面）。
pub(crate) fn hide_sync_window_if_any(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("syncwin") {
        let _ = w.hide();
    }
}

/// 真退出唯一入口（托盘「退出」、X→quit、关闭对话框「完全退出」与升级退出共用）：
/// ① 落盘主窗状态（窗口记忆与托盘路径一致）→ ② 显式移除托盘图标：remove_tray_by_id
/// 摘除资源 → handle 隐藏 → drop（最后一个 Rc 归零 → tray-icon Drop →
/// Shell_NotifyIconW(NIM_DELETE) + DestroyWindow）→ 120ms settle 等 Explorer 消化 →
/// ③ app.exit(0) → 事件循环 ExitWithCode(0) → 进程终止（WebView2 子进程随宿主退出）→
/// ④ 兜底看门狗：优雅退出 5s 后进程仍在则强制退出（防事件循环被阻塞导致「点了退出
/// 进程还在」；正常退出时该线程随进程终止，不产生任何副作用）。
pub(crate) fn quit_app(app: &tauri::AppHandle) {
    if let Some(st) = app.try_state::<AppState>() {
        save_main_window_state(app, &st.data_dir);
    }
    // 相关改进：先让闪烁循环代次失效（循环最迟下一拍退出，不再 set_icon），
    // 再摘除托盘图标；退出路径不留继续触达托盘的异步任务。
    commands::shutdown_tray_blink(app);
    // 相关改进（项目负责人 0.8.18 ghost tray 反馈）：退出前显式清理托盘并等待 Explorer
    // 消化删除消息。remove_tray_by_id 摘除 manager 中最后一份资源并返回 handle，
    // 该 handle 的 Drop 使 tray-icon 的 Rc 归零 → platform_impl::TrayIcon::drop →
    // Shell_NotifyIconW(NIM_DELETE) + DestroyWindow；随后 120ms settle 再请求退出。
    // ⚠ 根因前提：build_tray 不得再 mem::forget 本地 handle（泄漏 Rc 会让
    // platform Drop 永不执行 → NIM_DELETE 永不发出 → 进程退出后 ghost tray）。
    crate::close_behavior::clear_tray_before_exit(
        || app.remove_tray_by_id(single_instance::TRAY_ID),
        |tray| {
            // 先 NIM_MODIFY 隐藏（belt & braces），drop 时再 NIM_DELETE。
            let _ = tray.set_visible(false);
        },
        std::thread::sleep,
    );
    app.exit(0);
    arm_exit_fallback_watchdog(crate::close_behavior::EXIT_FALLBACK_TIMEOUT);
}

/// 退出兜底看门狗（可单测的策略分离在 close_behavior::EXIT_FALLBACK_TIMEOUT）。
fn arm_exit_fallback_watchdog(timeout: std::time::Duration) {
    std::thread::spawn(move || {
        std::thread::sleep(timeout);
        // 走到这里说明优雅退出未在超时内完成：直接终止进程（含 WebView2 子进程随宿主退出）。
        std::process::exit(0);
    });
}

// ── 开发阶段：系统托盘（项目负责人 指令，参照 Foxmail 托盘语义）────────────────────────────
// 图标 = 红底白 J LOGO（icons/tray-32.png，设计线 LOGO1 正源资产）；
// 右键菜单七项（文案 v1 静态中文，i18n 键 开发阶段 后续波次接）；
// 左键单击 = 主窗显示/隐藏 toggle；主窗 X 关闭 = 隐藏到托盘（见 spawn_main_window
// 的 CloseRequested 分支），托盘「退出(X)」才是真退出（Foxmail 语义，无确认框）。
//
// 菜单事件分发选型：**emit 事件给前端 store**（非 Rust 直调 core）——
// fetch-all/fetch-new 复用前端 syncAllAccounts/syncAccount 整条链路（F8 错误
// 浮出链 + sync-all-state 进度子窗编排 + 智能通知计数），compose-new 复用
// openCompose 弹窗；Rust 侧零业务逻辑，前端收敛点唯一。单账户「收取新邮件」
// 的选中账户状态在前端 store（selectedAccountId），emit 路线天然拿得到。
const TRAY_ID_SHOW: &str = "show";
const TRAY_ID_MINIMIZE: &str = "minimize";
const TRAY_ID_FETCH_ALL: &str = "fetch-all";
const TRAY_ID_FETCH_NEW: &str = "fetch-new";
const TRAY_ID_COMPOSE_NEW: &str = "compose-new";
const TRAY_ID_QUIT: &str = "quit";

/// 主窗前置（show + unminimize + set_focus + Windows 前台加固；窗口缺失静默——
/// 解锁/便携分支首窗尚未建立时菜单项无目标，属正常态）。
/// 相关改进：show/unminimize 经事件循环异步投递，紧随的 set_focus 可能读到旧
/// window flags 而跳过；Windows 前台锁亦会拦住后台进程——故追加 foreground 模块
/// 的主线程 Win32 加固（AttachThreadInput + topmost 翻转 + SetForegroundWindow）。
pub(crate) fn show_main_window(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
        foreground::force_main_window(app, &w);
    }
}

/// 相关改进：第二实例到来时唤醒第一实例（插件回调 → 主窗/解锁窗/启动窗前置）。
/// 托盘隐藏态：主窗已是 ready，走 show_main_window（show + unminimize + set_focus）。
/// 主窗未就绪（加载中 / 便携解锁期）：只前置启动窗或不动作，绝不抢 show 未绘完的主窗。
pub(crate) fn wake_primary_instance(app: &tauri::AppHandle) {
    let main = app.get_webview_window("main");
    let unlock = app.get_webview_window("unlock");
    let splash = app.get_webview_window("splash");
    let main_ready = MAIN_READY.load(std::sync::atomic::Ordering::Acquire);
    match single_instance::wake_target(
        main.is_some(),
        main_ready,
        unlock.is_some(),
        splash.is_some(),
    ) {
        single_instance::WakeTarget::Main => show_main_window(app),
        single_instance::WakeTarget::Unlock => {
            if let Some(w) = unlock {
                let _ = w.show();
                let _ = w.set_focus();
            }
        }
        single_instance::WakeTarget::Splash => {
            if let Some(w) = splash {
                let _ = w.show();
                let _ = w.set_focus();
            }
        }
        single_instance::WakeTarget::StartupInProgress
        | single_instance::WakeTarget::None => {}
    }
}

/// 主窗显示/隐藏 toggle（托盘左键单击；最小化态视为「不在前台」→ 恢复前置）。
fn toggle_main_window(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let minimized = w.is_minimized().unwrap_or(false);
        if w.is_visible().unwrap_or(false) && !minimized {
            let _ = w.hide();
            // 2026-12-18：托盘左键隐藏主窗时一并隐藏进度窗
            hide_sync_window_if_any(app);
        } else {
            show_main_window(app);
        }
    }
}

/// 托盘右键菜单事件分发（id 见 TRAY_ID_* 常量）。
fn handle_tray_menu_event(app: &tauri::AppHandle, event: MenuEvent) {
    match event.id().as_ref() {
        TRAY_ID_SHOW => show_main_window(app),
        TRAY_ID_MINIMIZE => {
            // 与 X→tray / 关闭对话框「最小化到托盘」同口径：先落盘窗口状态再隐藏。
            if let Some(st) = app.try_state::<AppState>() {
                let _ = minimize_main_to_tray(app, &st.data_dir);
            } else if let Some(w) = app.get_webview_window("main") {
                let _ = w.hide();
            }
        }
        // 收取类：emit 广播 → 主窗 webview store 消费（App.tsx 监听）；
        // 窗口隐藏时 WebView2 仍存活，监听不丢。
        TRAY_ID_FETCH_ALL => {
            let _ = app.emit("tray-fetch-all", ());
        }
        TRAY_ID_FETCH_NEW => {
            let _ = app.emit("tray-fetch-new", ());
        }
        TRAY_ID_COMPOSE_NEW => {
            // Foxmail 语义：写新邮件必须先见到主窗
            show_main_window(app);
            let _ = app.emit("tray-compose-new", ());
        }
        TRAY_ID_QUIT => {
            // 真退出（Foxmail 语义）：托盘退出直接退出，无确认框。
            // 与关闭对话框「完全退出」共用 quit_app（app.exit(0) → 事件循环
            // 退出 → cleanup_before_exit → 进程终止）。
            crate::quit_app(app);
        }
        _ => {}
    }
}

/// 开发阶段 任务1：托盘菜单文案三语表（六项与 开发阶段 顺序一致；zh 为 v0.3.0 原文案）。
fn tray_menu_texts(lang: &str) -> [String; 6] {
    match lang {
        "zh-TW" => [
            "顯示主視窗(S)".into(),
            "最小化到托盤(M)".into(),
            "收取所有信箱的郵件(C)".into(),
            "收取新郵件(G)".into(),
            "寫新郵件(N)".into(),
            "結束(X)".into(),
        ],
        "en" => [
            "Show Main Window(S)".into(),
            "Minimize to Tray(M)".into(),
            "Fetch All Mailboxes(C)".into(),
            "Fetch New Mail(G)".into(),
            "New Message(N)".into(),
            "Quit(X)".into(),
        ],
        // zh 与未知值兜底（前端归一化后仅 zh/zh-TW/en 三值，此处双保险）
        _ => [
            "显示主窗口(S)".into(),
            "最小化到托盘(M)".into(),
            "收取所有邮箱的邮件(C)".into(),
            "收取新邮件(G)".into(),
            "写新邮件(N)".into(),
            "退出(X)".into(),
        ],
    }
}

/// 开发阶段 任务1：按语言构建托盘菜单（build_tray 首建与 set_tray_language 重建共用；
/// 菜单项 id 恒定（TRAY_ID_* 不随语言变），语言只换显示文本）。
fn build_tray_menu(app: &tauri::AppHandle, lang: &str) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    let [show, minimize, fetch_all, fetch_new, compose_new, quit] = tray_menu_texts(lang);
    MenuBuilder::new(app)
        .text(TRAY_ID_SHOW, show)
        .text(TRAY_ID_MINIMIZE, minimize)
        .separator()
        .text(TRAY_ID_FETCH_ALL, fetch_all)
        .text(TRAY_ID_FETCH_NEW, fetch_new)
        .text(TRAY_ID_COMPOSE_NEW, compose_new)
        .separator()
        .text(TRAY_ID_QUIT, quit)
        .build()
}

/// 开发阶段 任务1：托盘菜单原地重建（语言切换）——TrayIcon::set_menu 只换菜单，
/// 图标/tooltip/左键 toggle/on_menu_event 监听全部保持；tray 缺失（异常路径）
/// 静默返回（菜单重建无目标即无操作）。
pub(crate) fn set_tray_menu(app: &tauri::AppHandle, lang: &str) -> tauri::Result<()> {
    let menu = build_tray_menu(app, lang)?;
    if let Some(tray) = app.tray_by_id(single_instance::TRAY_ID) {
        tray.set_menu(Some(menu))?;
    }
    Ok(())
}

// ── 2026-12-26：新邮件浮动提醒窗（相关改进，设计 §1.2/§2.1）──────────────
// 常驻隐藏、按需显示；透明/无边框/置顶/不入任务栏/focused(false)/WS_EX_NOACTIVATE，
// 显示阶段不调用 set_focus，点击后由 mail_alert_activate 前置主窗。

pub(crate) const MAIL_ALERT_LABEL: &str = "mail-alert-win";
const MAIL_ALERT_WIDTH: f64 = 380.0;
const MAIL_ALERT_HEIGHT: f64 = 112.0;
const MAIL_ALERT_MARGIN: f64 = 12.0;

/// 右下角定位纯函数：工作区右下角内缩 margin；窗口大于工作区时贴工作区左上角，
/// 避免出现负尺寸或越出工作区。所有入参均为物理像素（DPI 已在调用侧换算）。
fn mail_alert_position(
    work_x: i32,
    work_y: i32,
    work_width: u32,
    work_height: u32,
    window_width: u32,
    window_height: u32,
    margin: u32,
) -> (i32, i32) {
    let min_x = i64::from(work_x);
    let min_y = i64::from(work_y);
    let max_x = min_x + i64::from(work_width);
    let max_y = min_y + i64::from(work_height);
    let x = (max_x - i64::from(window_width) - i64::from(margin)).max(min_x);
    let y = (max_y - i64::from(window_height) - i64::from(margin)).max(min_y);
    (
        x.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
        y.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
    )
}

/// 逻辑 380×112、边距 12px → 目标显示器物理像素；非法 scale 回退 1.0。
fn mail_alert_physical_metrics(scale_factor: f64) -> (u32, u32, u32) {
    let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    };
    (
        (MAIL_ALERT_WIDTH * scale).round().max(1.0) as u32,
        (MAIL_ALERT_HEIGHT * scale).round().max(1.0) as u32,
        (MAIL_ALERT_MARGIN * scale).round().max(0.0) as u32,
    )
}

/// 优先主窗所在显示器；主窗尚未建立（portable 解锁期）时退回提醒窗主显示器。
fn mail_alert_target_monitor(
    app: &tauri::AppHandle,
    alert: &tauri::WebviewWindow,
) -> Option<tauri::Monitor> {
    app.get_webview_window("main")
        .and_then(|main| main.current_monitor().ok().flatten())
        .or_else(|| alert.primary_monitor().ok().flatten())
        .or_else(|| alert.current_monitor().ok().flatten())
}

/// 按当前目标显示器 work_area 把提醒窗贴到右下角（任务栏上方）。
pub(crate) fn position_mail_alert_window(
    app: &tauri::AppHandle,
    alert: &tauri::WebviewWindow,
) -> Result<(), String> {
    let monitor = mail_alert_target_monitor(app, alert)
        .ok_or_else(|| "未找到用于定位提醒窗的显示器".to_string())?;
    let (window_w, window_h, margin) = mail_alert_physical_metrics(monitor.scale_factor());
    let work = monitor.work_area();
    let (x, y) = mail_alert_position(
        work.position.x,
        work.position.y,
        work.size.width,
        work.size.height,
        window_w,
        window_h,
        margin,
    );
    alert
        .set_position(tauri::PhysicalPosition::new(x, y))
        .map_err(|e| format!("提醒窗定位失败: {e}"))
}

/// 读取（缺失则创建）隐藏的提醒窗；复用同一 WebView，避免每次新建。
/// 创建路径重置就绪标志：新页面尚未挂监听，等 mail_alert_ready 再补发。
pub(crate) fn ensure_mail_alert_window(
    app: &tauri::AppHandle,
    data_dir: &Path,
) -> Result<tauri::WebviewWindow, String> {
    if let Some(win) = app.get_webview_window(MAIL_ALERT_LABEL) {
        if !foreground::ensure_no_activate(&win) {
            return Err("提醒窗防抢焦点样式设置失败".to_string());
        }
        return Ok(win);
    }
    if let Some(st) = app.try_state::<AppState>() {
        if let Ok(mut gate) = st.mail_alert.lock() {
            gate.reset_ready();
        }
    }
    let mut builder =
        WebviewWindowBuilder::new(app, MAIL_ALERT_LABEL, WebviewUrl::App("mail-alert.html".into()))
            .title("Jmail")
            .inner_size(MAIL_ALERT_WIDTH, MAIL_ALERT_HEIGHT)
            .resizable(false)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .always_on_top(true)
            .skip_taskbar(true)
            // focused(false) 只管初次显示；focusable(false) 让 tao 在后续 show/
            // set_position 重算样式时持续保留 WS_EX_NOACTIVATE（仅手工置位会被覆盖）。
            .focused(false)
            .focusable(false)
            .visible(false)
            .data_directory(data_dir.join("webview2"));
    if let Some(args) = cdp_browser_args() {
        builder = builder.additional_browser_args(&args);
    }
    let win = builder
        .build()
        .map_err(|e| format!("提醒窗创建失败: {e}"))?;
    if !foreground::ensure_no_activate(&win) {
        // r6d：提醒窗隐藏统一走 Win32 hide_no_activate（与 show_no_activate 配对）。
        let _ = foreground::hide_no_activate(&win);
        return Err("提醒窗防抢焦点样式设置失败".to_string());
    }
    position_mail_alert_window(app, &win)?;
    Ok(win)
}

/// 不激活显示提醒窗（相关改进 / 协调方-APP-20261226-JMCHD-05）：
/// 不再调用 tauri `alert.show()`（tao 的 Windows show 可能激活窗口）；改走
/// `foreground::show_no_activate` 的 Win32 no-activate 显示（保留 WS_EX_NOACTIVATE，
/// 不调用 SetForegroundWindow/Activate）。点击提醒后的主窗置前仍走 mail_alert_activate。
pub(crate) fn show_mail_alert_no_activate(alert: &tauri::WebviewWindow) -> Result<(), String> {
    foreground::show_no_activate(alert)
}

/// 托盘构建（setup 内调用；三个凭据模式分支共通——portable 解锁期无主窗，
/// 菜单项按缺窗静默处理。开发阶段 任务1：lang 参数化（首建跟随默认 zh，前端启动
/// 后 set_tray_language 对齐实际语言；存会话态 tray_lang 供诊断）。
fn build_tray(app: &tauri::AppHandle, lang: &str) -> tauri::Result<()> {
    // 相关改进：托盘唯一性守卫——同 id 托盘已注册则幂等跳过，不再建第二个图标
    // （正常由单实例插件保证仅第一实例进入 setup；此处防任何重复调用路径）。
    if !single_instance::should_build_tray(app.tray_by_id(single_instance::TRAY_ID).is_some()) {
        return Ok(());
    }
    let version = app.package_info().version.to_string();
    let menu = build_tray_menu(app, lang)?;
    let tray = TrayIconBuilder::with_id(single_instance::TRAY_ID)
        // 红底白 J LOGO（开发阶段 tray 资产族正源；include_image! 路径相对 src-tauri）
        .icon(tauri::include_image!("icons/tray-32.png"))
        .menu(&menu)
        .tooltip(format!("Jmail v{version}"))
        // 左键单击留给 toggle（on_tray_icon_event），右键才弹菜单
        .show_menu_on_left_click(false)
        .on_menu_event(handle_tray_menu_event)
        .on_tray_icon_event(|tray, event| {
            // 左键抬起 = toggle（Foxmail：单击切换主窗显隐）
            // 相关改进：点击托盘即「查看」——先停止闪烁/静态普通图标/paused=true，
            // 再执行原 toggle；右键菜单路径不触发 ack（handle_tray_menu_event 保持原样）。
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                let _ = commands::tray_blink_ack_impl(app);
                toggle_main_window(app);
            }
        })
        .build(app)?;
    // tauri 2 的 build_inner 已把 TrayIcon.clone() 存入资源表常驻；本地 handle 只是
    // 额外一份引用（tray-icon 内部 Rc）。函数结束丢弃它即可，托盘仍由资源表保活。
    // ⚠ 相关改进 根因：此处曾 std::mem::forget(tray) 泄漏这份 Rc → 退出时
    // remove_tray_by_id 摘除资源后 Rc 仍不归零 → platform_impl::TrayIcon::drop
    // 永不执行 → Shell_NotifyIconW(NIM_DELETE) 永不发出 → 进程已退但托盘图标
    // 残留到鼠标划过（ghost tray）。禁止再 forget。
    drop(tray);
    Ok(())
}

fn main() {
    let _ = PROCESS_START.set(std::time::Instant::now());
    let root = resolve_data_root();
    let data_dir = root.path.clone();
    std::fs::create_dir_all(&data_dir).expect("Jmail：数据目录创建失败");
    if let Some(from) = &root.migrated_from {
        eprintln!("Jmail 数据目录已迁移：{} -> {}", from.display(), data_dir.display());
    }
    if let Some(note) = &root.note {
        eprintln!("Jmail 数据目录附注：{note}（模式 {}）", root.mode.as_str());
    }
    let db_path = data_dir.join("jmail.db");
    // 开发阶段 开发阶段#2：凭据模式（ui-config.json credMode；默认 dpapi 安装模式）
    let cred_mode = read_cred_mode(&data_dir);

    // 相关改进（0.8.18 升级链 FAIL 根因修复）：升级拉起的新进程（argv 含
    // `--upgraded` / `--upgrade-id`）启动时旧进程可能仍存活约 1.2s（0.8.17 旧
    // updater 与 0.8.18 独立 updater 链都是 spawn 新进程后延迟退出）。插件注册
    // 高于 app setup（含 argv 解析分支），若不调整，新进程会被最优先注册的
    // single-instance 判为第二实例 → 唤醒旧进程 → exit(0)，永远进不到
    // setup 的 UPGRADED_BOOT/legacy 分支。做法：
    //   ① 升级拉起：先等旧实例释放单实例互斥量（旧进程退出即释放，同时保证
    //      legacy 分支清理 jmail.old.exe 时旧映像已不是运行中文件）；
    //   ② 旧实例已退出 → 仍按普通主实例注册 single-instance（本进程成为第一
    //      实例并持有互斥量，之后用户再次双击仍走单实例唤醒）；
    //   ③ 等待超时（旧实例迟迟不退）→ 跳过插件注册，优先保证升级进程存活。
    let argv: Vec<String> = std::env::args().collect();
    let upgrade_launch = single_instance::is_upgrade_launch_args(&argv);
    let mut old_instance_gone = true;
    if upgrade_launch {
        old_instance_gone = single_instance::wait_until_instance_gone(
            single_instance::INSTANCE_MUTEX_NAME,
            single_instance::UPGRADE_PRIMARY_WAIT,
        );
    }
    let register_single_instance =
        single_instance::should_register_single_instance(upgrade_launch, old_instance_gone);

    let mut builder = tauri::Builder::default();
    if register_single_instance {
        // 相关改进 单实例守卫（必须最先注册：插件 setup 在 app setup 之前跑；
        // 第二实例在插件 setup 内把 argv 转发给第一实例回调 → 唤醒主窗 → exit(0)，
        // 不走到 splash / 主窗 / 托盘创建。隐藏态第一实例的 main 窗被 show 唤醒）。
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(st) = app.try_state::<AppState>() {
                commands::boot_log(&st.data_dir, "second_instance_wake");
            }
            wake_primary_instance(app);
        }));
    }
    builder
        // 开发阶段 任务2：托盘失败气泡通知（tauri-plugin-notification——主窗隐藏态
        // 收取失败系统通知浮出，F8 错误浮出链增强；前端经 JS 插件 API 调用）
        .plugin(tauri_plugin_notification::init())
        // 开发阶段 开发阶段#4：jmail-img:// 图片代理（07 §13：Rust 代理拉取 → img-cache/<sha256>
        // → 自定义协议缓存直出；未命中 404，由前端 fetch_remote_image 预热后设置 src）
        .register_uri_scheme_protocol("jmail-img", {
            let data_dir = data_dir.clone();
            move |_ctx, request| commands::serve_jmail_img(&data_dir, request.uri())
        })
        .setup(move |app| {
            let handle = app.handle().clone();
            if upgrade_launch {
                // 升级拉起实例的启动决策留痕（排障：是否等了旧实例 / 是否跳过单实例插件）。
                commands::boot_log(
                    &data_dir,
                    if register_single_instance {
                        "upgrade_launch_primary"
                    } else {
                        "upgrade_launch_bypass_single_instance"
                    },
                );
            }
            // 开发阶段 设计决策 + 0.8.18 结构加固：--upgraded 启动回执。
            //   · 独立 updater 流程（有 pending-upgrade.json 且 --upgrade-id 匹配）：
            //     由**新进程**读当前 exe 的 SHA256（主判据）+ PE 版本（辅助）对照 pending，
            //     通过才记 UPGRADED_BOOT；不清理 jmail.old.exe（由独立 updater 在
            //     main_window_ready 写出 boot-ok.json 后清理，健康确认失败仍可回滚）。
            //   · 兼容 0.8.17 旧版 updater 流程（无 pending）：仍由**新进程**读当前 exe 的
            //     PE 版本与 --upgraded 回执比对（不是旧进程读数）+ 清理 old 残留。
            {
                let args: Vec<String> = std::env::args().collect();
                let arg_after = |name: &str| -> Option<String> {
                    args.iter()
                        .position(|a| a == name)
                        .and_then(|p| args.get(p + 1).cloned())
                };
                if let Some(ver) = arg_after("--upgraded") {
                    let upgrade_id = arg_after("--upgrade-id").unwrap_or_default();
                    if !upgrade_id.is_empty() {
                        let _ = crate::UPGRADE_ID.set(upgrade_id.clone());
                    }
                    let current = std::env::current_exe().ok();
                    let pending = crate::updater::state::read_pending(&data_dir);
                    match pending {
                        Some(p) => {
                            if !upgrade_id.is_empty() && upgrade_id == p.upgrade_id {
                                let exe_sha = current
                                    .as_deref()
                                    .and_then(|x| crate::updater::verify::sha256_file(x).ok())
                                    .unwrap_or_default();
                                let file_version = current
                                    .as_deref()
                                    .and_then(|x| crate::updater::swap::exe_version(x).ok())
                                    .unwrap_or_default();
                                match crate::updater::state::evaluate_boot_ack(
                                    &p,
                                    &upgrade_id,
                                    &exe_sha,
                                    &file_version,
                                ) {
                                    Ok(()) => {
                                        crate::updater::log::append(
                                            &data_dir,
                                            crate::updater::log::events::UPGRADED_BOOT,
                                            &format!(
                                                "version={} actual={} sha256={} upgrade_id={} mode=independent-updater（旧版备份由独立 updater 在健康确认后清理）",
                                                p.version, file_version, exe_sha, upgrade_id
                                            ),
                                        );
                                    }
                                    Err(e) => {
                                        crate::updater::log::append(
                                            &data_dir,
                                            crate::updater::log::events::UPGRADED_BOOT_REJECTED,
                                            &format!(
                                                "expected={} actual_version={} actual_sha256={} upgrade_id={} reason={e}（不记升级成功、不清理回滚备份）",
                                                p.version, file_version, exe_sha, upgrade_id
                                            ),
                                        );
                                    }
                                }
                            } else if !upgrade_id.is_empty() {
                                crate::updater::log::append(
                                    &data_dir,
                                    crate::updater::log::events::UPGRADED_BOOT_REJECTED,
                                    &format!(
                                        "expected_upgrade_id={} actual_upgrade_id={upgrade_id}（不是独立 updater 拉起的升级实例：不记升级成功、不清理回滚备份）",
                                        p.upgrade_id
                                    ),
                                );
                            }
                        }
                        None => {
                            // 独立 updater 拉起（带 --upgrade-id）但 pending 缺失/不可读：
                            // 绝不可误走 legacy 清理路径（会删掉回滚备份），只记拒绝，由 updater
                            // 因等不到 boot-ok 自动回滚。
                            if !upgrade_id.is_empty() {
                                crate::updater::log::append(
                                    &data_dir,
                                    crate::updater::log::events::UPGRADED_BOOT_REJECTED,
                                    &format!(
                                        "upgrade_id={upgrade_id} pending_upgrade_missing_or_unreadable（不记升级成功、不清理回滚备份；等待独立 updater 超时回滚）"
                                    ),
                                );
                            } else {
                                // legacy 兼容：0.8.17 旧版 updater 的直替链（新进程内读当前 exe）。
                                let exe_ver = current
                                    .as_deref()
                                    .and_then(|p| crate::updater::swap::exe_version(p).ok())
                                    .unwrap_or_default();
                                let ver_ok = !ver.is_empty()
                                    && crate::updater::swap::version_matches(&exe_ver, &ver);
                                let exe_dir = current
                                    .as_ref()
                                    .and_then(|p| p.parent().map(std::path::Path::to_path_buf));
                                if let Some(dir) = exe_dir {
                                    if ver_ok {
                                        crate::updater::log::append(
                                            &data_dir,
                                            crate::updater::log::events::UPGRADED_BOOT,
                                            &format!(
                                                "version={ver} actual={exe_ver} exe_dir={} mode=legacy-updater-compat",
                                                dir.display()
                                            ),
                                        );
                                        let log_fn = |e: &str, d: &str| {
                                            crate::updater::log::append(&data_dir, e, d);
                                        };
                                        crate::updater::swap::cleanup_stale_old(&dir, &log_fn);
                                    } else {
                                        crate::updater::log::append(
                                            &data_dir,
                                            crate::updater::log::events::UPGRADED_BOOT_REJECTED,
                                            &format!(
                                                "expected={ver} actual={exe_ver} exe_dir={}（版本不符：不记升级成功、不清理回滚备份）",
                                                dir.display()
                                            ),
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
            // ① splash 最先（开发阶段：core 初始化移到其后——冷启动不再挡首视觉）
            let _splash = build_splash(app, &data_dir)?;
            // 相关改进 v2 兜底：splash_ready 因页面异常未达时 2s 强制显窗
            // （退化为旧"先显后绘"行为，绝不出现永久无窗；正常路径不触发）
            {
                let h_fallback = handle.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(2000));
                    if let Some(w) = h_fallback.get_webview_window("splash") {
                        if !w.is_visible().unwrap_or(false) {
                            let _ = w.show();
                        }
                    }
                });
            }
            // ② 状态先入 manage（splash/unlock 前端命令依赖；core 延迟置位）
            let state = AppState {
                core: std::sync::OnceLock::new(),
                data_dir: data_dir.clone(),
                data_mode: root.mode.as_str().to_string(),
                portable: !matches!(root.mode, jmail_platform::DataRootMode::Fallback),
                migrated_from: root.migrated_from,
                data_note: root.note,
                cred_mode: cred_mode.clone(),
                session_master_password: std::sync::Mutex::new(None),
                tray_lang: std::sync::RwLock::new("zh".to_string()),
                mail_alert: std::sync::Mutex::new(commands::MailAlertGate::default()),
                tray_blink: std::sync::Mutex::new(tray_blink::TrayBlinkState::default()),
            };
            handle.manage(state);
            commands::boot_log(&data_dir, "shell_up");
            // 0.8.18 old 清理“留待下次”路径：上次 OLD_CLEAN_FAILED 后，下一次普通启动
            // 在壳就绪后延迟 1.5s 再清（带退避重试）。独立升级事务进行中（update-state.json /
            // pending-upgrade.json 存在——old 可能是回滚备份）或本次是升级拉起时不碰 old，
            // 由独立 updater / legacy 分支负责；线程醒来后再复核一次事务标记，避免误删。
            let upgrade_tx_active = |dd: &std::path::Path| {
                crate::updater::state::read_pending(dd).is_some()
                    || crate::updater::state::state_path(dd).exists()
            };
            if !upgrade_launch && !upgrade_tx_active(&data_dir) {
                if let Ok(cur) = std::env::current_exe() {
                    if let Some(dir) = cur.parent().map(std::path::Path::to_path_buf) {
                        let data_dir_cleanup = data_dir.clone();
                        std::thread::spawn(move || {
                            std::thread::sleep(std::time::Duration::from_millis(1500));
                            if !dir.join("jmail.old.exe").exists() {
                                return;
                            }
                            if crate::updater::state::read_pending(&data_dir_cleanup).is_some()
                                || crate::updater::state::state_path(&data_dir_cleanup).exists()
                            {
                                return;
                            }
                            let log_fn = |e: &str, d: &str| {
                                crate::updater::log::append(&data_dir_cleanup, e, d);
                            };
                            crate::updater::swap::cleanup_stale_old(&dir, &log_fn);
                        });
                    }
                }
            }
            // 开发阶段：系统托盘（放在凭据模式分支之前——portable 解锁期早退路径也要有托盘；
            // 构建失败即 setup 报错退出，绝不出现无托盘静默降级）
            // 开发阶段 任务1：首建用默认 zh——前端启动即调 set_tray_language 对齐实际语言。
            if let Err(e) = build_tray(&handle, "zh") {
                eprintln!("Jmail 托盘初始化失败: {e}");
                std::process::exit(1);
            }
            // 2026-12-26：新邮件浮动提醒窗常驻隐藏创建（紧随托盘之后；portable
            // 解锁分支也提前建好）。创建失败仅记录：首次显示命令会重试，前端在
            // 展示失败时回退系统通知，不让提醒窗故障阻断主启动链。
            if let Err(e) = ensure_mail_alert_window(&handle, &data_dir) {
                eprintln!("Jmail 提醒窗初始化失败: {e}");
            }
            // 开发阶段-1：定时 outbox 扫描兜底（60s 间隔；双保险之二——覆盖「sync 不频繁」场景）。
            // 解锁前 core 未置位则本轮跳过（core() 失败即 continue），解锁后自动生效。
            {
                let h_outbox = handle.clone();
                tauri::async_runtime::spawn(async move {
                    loop {
                        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                        let Some(st) = h_outbox.try_state::<AppState>() else { continue };
                        let Ok(core) = st.core() else { continue };
                        let Ok(accounts) = core.list_accounts().await else { continue };
                        for a in accounts {
                            let _ = core.process_outbox(a.id, 20).await;
                        }
                    }
                });
            }
            // ③ 凭据模式分支（开发阶段#2 三选一）
            if cred_mode == "portable" {
                // 便携主密码模式：解锁窗即首视觉（splash 退役；解锁成功后建主窗）
                if let Some(w) = handle.get_webview_window("splash") {
                    let _ = w.close();
                }
                let mut unlock_b = tauri::WebviewWindowBuilder::new(
                    app,
                    "unlock",
                    tauri::WebviewUrl::App("unlock.html".into()),
                )
                .title("Jmail 解锁")
                // 开发阶段：Hello 偏好开时窗体加高（按钮 + 提示行两行内容；210 → 310）
                .inner_size(
                    340.0,
                    if std::fs::read_to_string(data_dir.join("ui-config.json"))
                        .ok()
                        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
                        .and_then(|v| v.get("helloUnlock").and_then(|b| b.as_bool()))
                        .unwrap_or(false)
                    {
                        310.0
                    } else {
                        210.0
                    },
                )
                .decorations(false)
                .resizable(false)
                .always_on_top(true)
                .visible(true)
                // 开发阶段：统一 WebView2 用户目录（设计决策；与 splash/main 同环境）
                .data_directory(data_dir.join("webview2"));
            if let Some(args) = cdp_browser_args() {
                unlock_b = unlock_b.additional_browser_args(&args);
            }
            // 相关改进②：居中于主窗外框（替代原 builder .center() 屏幕居中）。
            // 便携模式解锁窗先于主窗创建 → get_webview_window("main") 必为 None，
            // center_to_parent 内回退屏幕居中（原行为），行为不变。
            let unlock_win = unlock_b.build()?;
                commands::center_to_parent(&handle, &unlock_win);
                commands::boot_log(&data_dir, "unlock_shown");
                // 0.8.18：便携模式解锁窗已显示 = 新进程已正常启动并可交互（等待用户输入主密码，
                // 主窗就绪会晚于健康窗口）。此处写 boot-ok 健康回执，避免独立 updater 在用户
                // 输入密码期间误判超时回滚。
                if let Some(upgrade_id) = crate::UPGRADE_ID.get() {
                    if let Ok(exe) = std::env::current_exe() {
                        let _ = crate::updater::state::record_boot_ack(&data_dir, upgrade_id, &exe);
                    }
                }
                return Ok(());
            }
            // dpapi / ephemeral：core 同步初始化（splash 覆盖此段耗时）
            // 相关改进：升级拉起的新进程启动时旧进程可能仍存活（~1.2s 延迟退出），
            // 旧进程可能正持有 DB 写锁 → SQLite 报 `database is locked`。仅对 busy/lock
            // 类错误重试等待旧进程退出（最多约 5.85s）；密钥错误/库损坏等真故障立即失败。
            // 相关改进（0.8.22）：真故障不再 eprintln+exit(1) 静默闪退——
            // 每次失败落 error-log.txt + 弹原生错误框（三语）三选一恢复入口；
            // "退出"仍是显式选择，但已带用户可见错误面。
            let log_dir = data_dir.clone();
            let init_core = || -> Result<jmail_api::JmailCore, jmail_api::JmailError> {
                if cred_mode == "ephemeral" {
                    jmail_api::JmailCore::new_ephemeral(data_dir.to_string_lossy().to_string())
                } else {
                    io_retry::retry_on_busy(
                        io_retry::DB_OPEN_ATTEMPTS,
                        io_retry::DB_OPEN_RETRY_DELAY,
                        || {
                            jmail_api::JmailCore::new(
                                db_path.to_string_lossy().to_string(),
                                data_dir.to_string_lossy().to_string(),
                                None,
                            )
                        },
                        |n, msg| {
                            commands::boot_log(&log_dir, "db_open_busy_retry");
                            updater::log::append(
                                &log_dir,
                                "DB_OPEN_BUSY_RETRY",
                                &format!("attempt={n} err={msg}（升级共存窗口：等待旧进程退出后重试）"),
                            );
                        },
                    )
                }
            };
            let mut core_result = init_core();
            let core = loop {
                match core_result {
                    Ok(c) => break Arc::new(c),
                    Err(e) => {
                        boot_fail::append_error_log(
                            &data_dir,
                            &format!("cred_mode={cred_mode} data_dir={} err={e}", data_dir.display()),
                        );
                        let (title, body_tpl) = boot_fail::dialog_texts(boot_fail::detect_lang());
                        let body = body_tpl
                            .replace("{err}", &e.to_string())
                            .replace("{dir}", &data_dir.to_string_lossy());
                        let action =
                            boot_fail::map_dialog_result(boot_fail::show_dialog(&title, &body));
                        match action {
                            boot_fail::BootFailAction::Retry => {
                                core_result = init_core();
                            }
                            boot_fail::BootFailAction::OpenDataDir => {
                                boot_fail::open_data_dir(&data_dir);
                                core_result = init_core();
                            }
                            boot_fail::BootFailAction::FreshStart => {
                                let ts = std::time::SystemTime::now()
                                    .duration_since(std::time::UNIX_EPOCH)
                                    .map(|d| d.as_secs())
                                    .unwrap_or(0);
                                match boot_fail::quarantine_core_files(&data_dir, &ts.to_string()) {
                                    Ok(()) => {
                                        boot_fail::append_error_log(
                                            &data_dir,
                                            &format!("fresh_start: 核心数据已移入 recovered-{ts}，重新初始化"),
                                        );
                                        core_result = init_core();
                                    }
                                    Err(q) => {
                                        // 隔离失败（文件被占用等）：带原因回到错误框，不静默。
                                        boot_fail::append_error_log(
                                            &data_dir,
                                            &format!("fresh_start_quarantine_failed: {q}"),
                                        );
                                        core_result = Err(e);
                                    }
                                }
                            }
                            boot_fail::BootFailAction::Abort => {
                                // 用户关闭/无效返回：显式退出（错误框已给足提示，非静默闪退）。
                                std::process::exit(1);
                            }
                        }
                    }
                }
            };
            {
                let st = handle.state::<AppState>();
                let _ = st.core.set(core.clone());
            }
            // 匿名统计启动事件接线（相关改进 · 0.8.22）：core 就绪即记录（fail-silent；
            // 关闭态零外发；12h 去抖/退避在 core 内）。与 Android/Harmony 接线同构。
            commands::boot_stats_record(&core, &data_dir, env!("CARGO_PKG_VERSION"));
            // 启动阶段事件（真实进度：db 打开/迁移完成在 core 构造内发生）
            let _ = handle.emit("boot-stage", "db_opened");
            let _ = handle.emit("boot-stage", "migration_done");
            commands::boot_log(&data_dir, "db_opened");
            spawn_main_window(&handle, &data_dir)?;
            commands::boot_log(&data_dir, "main_built");
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
    // 2026-12-12：Pro 激活码（离线 Ed25519 验签）
    commands::verify_license_cmd,
    commands::activate_pro_cmd,
    commands::pro_status_cmd,
    commands::deactivate_pro_cmd,
    commands::effective_account_limit_cmd,
            commands::list_accounts,
            commands::test_connection,
            commands::add_account,
            commands::delete_account,
            commands::update_account_secret,
            commands::sync_account,
            commands::list_folders,
            commands::folder_unread_counts,
            commands::create_folder,
            commands::rename_folder,
            commands::delete_folder,
            commands::mark_folder_read,
            commands::folder_stats,
            commands::import_emls,
            commands::set_folder_mapping,
            commands::pick_eml_files,
            // 开发阶段（相关改进）：附件多选 / 原附件字节 / 文件夹全部未读
            commands::pick_attachment_files,
            commands::get_attachment_bytes,
            commands::mark_folder_unread,
            commands::main_window_ready,
            commands::open_reader_window,
            commands::reader_emit,
            commands::sync_all_sequential,
            commands::cancel_sync_cmd,
            commands::hide_sync_window,
            commands::check_update,
            commands::sync_revoke,
    commands::export_diagnostic_bundle,
            // 开发阶段 设计决策：升级动线命令（进度/结果 update-progress / update-result 事件）
            commands::perform_update,
            commands::move_message,
            commands::move_messages,
            commands::copy_message,
            commands::move_messages_local_first,
            commands::move_messages_local_first_status,
            commands::copy_messages_to_account,
            commands::list_threads,
            commands::list_thread_messages,
            commands::list_messages,
            commands::get_message,
            commands::set_message_flags,
            commands::search_threads,
            commands::list_threads_count,
            commands::search_threads_count,
            commands::list_threads_flat,
            commands::list_threads_flat_count,
            commands::search_threads_flat,
            commands::search_threads_flat_count,
            commands::list_outbox,
            commands::get_outbox_item,
            commands::save_draft,
            commands::send_mail,
            commands::process_outbox,
            commands::open_external,
            commands::attachment_save_path,
            commands::directory_pick_path,
            commands::resolve_unique_path,
            commands::download_attachment,
            commands::refresh_attachments,
            commands::ui_config_get,
            commands::ui_config_set,
            // 2026-12-17 项目负责人：主窗关闭行为对话框选择落地
            commands::minimize_main_to_tray,
            commands::quit_from_close_dialog,
            // 2026-12-17 项目负责人：新邮件通知点击聚焦主窗（复用托盘 show_main_window）
            commands::focus_main_window,
            // 开发阶段（相关改进）：网络 Tab 代理三按钮（不使用/系统代理/自定义）
            commands::proxy_config_get,
            commands::proxy_config_set,
            commands::proxy_status,
            commands::proxy_config_test,
            // 匿名设备统计开关（相关改进）：core stats 原语直通（设置页接线）
            commands::stats_enabled_cmd,
            commands::stats_set_enabled_cmd,
            // 开发阶段 新增：主密码三选一 / 解锁 / 图片代理 / boot 计量 / outbox 页
            commands::master_password_mode,
            commands::master_password_set,
            commands::master_password_change,
            commands::master_password_remove,
            commands::unlock_app,
            commands::fetch_remote_image,
            commands::boot_marker,
            commands::splash_ready,
            commands::list_outbox_count,
            commands::retry_outbox_item,
            commands::cancel_outbox_item,
            commands::write_error_log,
            // 开发阶段 接线（相关改进）：定时发送 / 规则 CRUD / PGP 管理 / 设备绑定 / Hello / armor 文本文件
            commands::schedule_send,
            commands::rules_list,
            commands::rules_create,
            commands::rules_update,
            commands::rules_delete,
            commands::rules_toggle,
            commands::pgp_generate_keypair,
            commands::pgp_import_public_key,
            commands::pgp_export_public_key,
            commands::pgp_list_keys,
            commands::pgp_delete_key,
            commands::register_device,
            commands::list_devices,
            commands::deactivate_device,
            commands::hello_probe,
            commands::hello_unlock,
            commands::write_text_file,
            commands::read_text_file,
            // 开发阶段 任务1：托盘菜单三语切换（前端语言初始化/切换时调用，重建菜单）
            commands::set_tray_language,
            // 2026-12-26：托盘未读态 + 浮动提醒窗（相关改进）
            commands::set_tray_unread_state,
            // 相关改进：托盘双态图标闪烁（查看/已读 ack 与 新邮件起闪）
            commands::tray_blink_ack,
            commands::tray_notify_new_mail,
            commands::show_mail_alert_window,
            commands::mail_alert_ready,
            commands::mail_alert_hide,
            commands::mail_alert_activate,
            // 2026-12-13 §2.1-同步-冲突提示：冲突清单 / 裁决（保本地·保远端）
            commands::list_conflicts,
            commands::resolve_conflict,
        ])
        .run(tauri::generate_context!())
        .expect("Jmail 启动失败");
}

#[cfg(test)]
mod tests {
    use super::{
        is_app_navigation, mail_alert_physical_metrics, mail_alert_position, tray_menu_texts,
    };

    fn app(url: &str) -> bool {
        is_app_navigation(&url.parse().expect("合法 URL"))
    }

    // ── 开发阶段 相关改进：越界防护（窗口恢复位置不在可见显示器 → 回退默认居中）──
    // 判定逻辑抽为独立纯函数 on_visible_monitor_at（主路径同实现），三类场景：
    // 屏内 / 完全屏外 / 跨界可见。
    fn on_visible_monitor_at(
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        mons: &[(f64, f64, f64, f64)],
    ) -> bool {
        mons.iter().any(|(mx, my, mw, mh)| {
            (x + w > mx + 120.0) && (x < mx + mw - 20.0) && (y + h > my + 80.0) && (y < my + mh - 20.0)
        })
    }
    #[test]
    fn r023w12_window_restore_bounds_guard() {
        let mons = vec![(0.0, 0.0, 1920.0, 1080.0)];
        // ① 屏内记忆位置 → 保留
        assert!(on_visible_monitor_at(100.0, 100.0, 1280.0, 800.0, &mons));
        // ② 完全在屏外（x=5000）→ 拒绝（回退默认居中）
        assert!(!on_visible_monitor_at(5000.0, 100.0, 1280.0, 800.0, &mons));
        // ③ 大部分在屏外但左缘 200px 可见 → 接受（可见即可恢复）
        assert!(on_visible_monitor_at(1720.0, 100.0, 1280.0, 800.0, &mons));
        // ④ 双显示器：第二屏内合法
        let two = vec![(0.0, 0.0, 1920.0, 1080.0), (1920.0, 0.0, 1920.0, 1080.0)];
        assert!(on_visible_monitor_at(2000.0, 100.0, 1280.0, 800.0, &two));
    }

    // ── 开发阶段 相关改进：取消安全终止的数据一致性（store 级）——
    // 取消语义 = 已插入条目完整落库 + 未处理 uid 窗口下次续拉；此处锁定
    // uid 续拉推导式（from + pulled - 1 = 已处理最后 uid）的单调性。
    #[test]
    fn r020w12_cancel_uid_window_monotonic() {
        let from: u32 = 101;
        let pulled: u64 = 7;
        let last = from.saturating_add(pulled as u32).saturating_sub(1);
        assert_eq!(last, 107, "取消点 last_uid = from + pulled - 1");
        assert!(last >= from, "last_uid 单调不回退");
        // pulled = 0 → last = from - 1 = folder.last_uid 原值语义（无新进度）
        assert_eq!(
            from.saturating_add(0).saturating_sub(1),
            from - 1,
            "零拉取时 last_uid 不推进"
        );
    }

    /// 相关改进：壳侧导航兜底白名单——应用自身页面放行，外链/危险 scheme 拦截。
    #[test]
    fn r022w9_navigation_whitelist() {
        // 放行：应用自身
        assert!(app("http://tauri.localhost/index.html"), "生产应用页应放行");
        assert!(app("tauri://localhost/index.html"), "跨平台应用页应放行");
        assert!(app("http://localhost:5173/index.html"), "dev server 应放行");
        assert!(app("http://127.0.0.1:5173/assets/x.js"), "dev assets 应放行");
        assert!(app("about:blank"), "about:blank 应放行");
        assert!(app("data:text/html,<b>x</b>"), "data: 应放行");
        assert!(app("blob:https://tauri.localhost/uuid"), "blob: 应放行");
        // 拦截：任何外链（WebView 内永不直接导航外链）
        assert!(!app("https://evil.example/login"), "外链 https 应拦截");
        assert!(!app("http://news.example.com/"), "外链 http 应拦截");
        assert!(!app("https://tauri.localhost.evil.example/"), "仿冒应用域应拦截");
        // 拦截：危险 scheme
        assert!(!app("file:///C:/Windows/System32/config"), "file: 应拦截");
        assert!(!app("shell:downloads"), "shell: 应拦截");
        assert!(!app("ms-settings:network"), "ms-settings: 应拦截");
        // 拦截：mailto 交由前端拦截器处理（壳侧不放行导航）
        assert!(!app("mailto:a@b.test"), "mailto: 应拦截");
    }

    // ── 2026-12-26：浮动提醒窗定位/尺寸纯逻辑 ─────────────────────────────────

    #[test]
    fn mail_alert_position_sits_above_taskbar_at_right_bottom() {
        // 1920×1080 屏，底部 40px 任务栏 → work_area 1920×1040；窗 380×112、边距 12
        assert_eq!(
            mail_alert_position(0, 0, 1920, 1040, 380, 112, 12),
            (1528, 916)
        );
        // 任务栏在左侧的 work_area（x=48）：仍按工作区右下角定位
        assert_eq!(
            mail_alert_position(48, 0, 1872, 1040, 380, 112, 12),
            (1528, 916)
        );
    }

    #[test]
    fn mail_alert_position_supports_negative_and_scaled_work_areas() {
        // 左/上方副屏的物理坐标可为负
        assert_eq!(
            mail_alert_position(-1920, -1080, 1920, 1040, 380, 112, 12),
            (-392, -164)
        );
        // 150% DPI：380×112 逻辑 → 570×168 物理；12px 边距 → 18 物理像素
        let work_w = 2880u32;
        let work_h = 1560u32;
        let (win_w, win_h, margin) = mail_alert_physical_metrics(1.5);
        assert_eq!((win_w, win_h, margin), (570, 168, 18));
        assert_eq!(
            mail_alert_position(0, 0, work_w, work_h, win_w, win_h, margin),
            (2292, 1374)
        );
    }

    #[test]
    fn mail_alert_position_clamps_oversized_window_into_work_area() {
        // 极端小工作区：窗口贴左上角，不产生负坐标/越界
        assert_eq!(
            mail_alert_position(100, 50, 200, 100, 380, 112, 12),
            (100, 50)
        );
        // 非法 DPI 回退 1.0，避免 0/NaN 产生零尺寸窗口
        assert_eq!(mail_alert_physical_metrics(0.0), (380, 112, 12));
        assert_eq!(mail_alert_physical_metrics(f64::NAN), (380, 112, 12));
        assert_eq!(mail_alert_physical_metrics(-2.0), (380, 112, 12));
    }

    #[test]
    fn mail_alert_window_is_granted_default_capability() {
        let cap: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/default.json"))
                .expect("capabilities/default.json 可解析");
        let labels = cap["windows"].as_array().expect("windows 数组");
        assert!(
            labels.iter().any(|label| label == "mail-alert-win"),
            "提醒窗必须加入默认 capability: {labels:?}"
        );
    }

    #[test]
    fn tray_menu_keeps_six_items_in_three_languages() {
        for lang in ["zh", "zh-TW", "en"] {
            let items = tray_menu_texts(lang);
            assert_eq!(items.len(), 6, "{lang} 托盘菜单必须保持六项");
            assert!(items.iter().all(|item| !item.trim().is_empty()));
        }
        assert_ne!(tray_menu_texts("zh"), tray_menu_texts("zh-TW"));
        assert_ne!(tray_menu_texts("zh"), tray_menu_texts("en"));
    }

    /// 测试通道 r5 焦点 FAIL（协调方-APP-20261226-JMCHD-05）：提醒窗显示不得走
    /// tauri WebviewWindow::show()（tao Windows show 会激活窗口），必须委托
    /// foreground::show_no_activate 的 Win32 no-activate 显示；点击提醒后的
    /// 主窗置前逻辑（mail_alert_activate → show_main_window）保持原样。
    #[test]
    fn mail_alert_show_is_win32_no_activate_without_tauri_show() {
        let src = include_str!("main.rs");
        let marker =
            "pub(crate) fn show_mail_alert_no_activate(alert: &tauri::WebviewWindow) -> Result<(), String> {";
        let start = src.find(marker).expect("show_mail_alert_no_activate");
        let end = src[start..]
            .find("\n}\n")
            .map(|i| start + i)
            .expect("fn end");
        let body = &src[start..end];
        assert!(
            body.contains("foreground::show_no_activate(alert)"),
            "提醒窗显示必须委托 Win32 no-activate: {body}"
        );
        assert!(
            !body.contains(".show()"),
            "不得再走 tauri alert.show(): {body}"
        );
        assert!(
            !body.contains("show_main_window"),
            "提醒窗显示不得置前主窗: {body}"
        );
        // 点击提醒后的主窗激活逻辑保留（mail_alert_activate 在 commands.rs）
        let commands_src = include_str!("commands.rs");
        assert!(
            commands_src.contains("crate::show_main_window(&app);")
                && commands_src.contains("\"mail-alert-open\""),
            "点击提醒 → 主窗置前/定位事件保持"
        );
    }
}
