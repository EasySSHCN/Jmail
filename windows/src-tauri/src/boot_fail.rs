// R-20261217-004（0.8.22 批次）：Windows 启动核心初始化失败（DPAPI 不解 / 库损坏 /
// 迁移失败 / db 打不开）的用户可见报错 + 恢复入口。
//
// 背景（需求池 detail）：Windows 测试机 实测 data\secrets.enc 的 wrapped_db_key 由另一用户/
// 机器 DPAPI 封装 → 当前用户 CryptUnprotectData 失败 → JmailCore::new 失败 →
// 旧实现仅 eprintln + exit(1)，用户侧表现为"闪退"，无提示无恢复入口。
//
// 本模块职责（安全失败 UI，不吞错）：
// ① 每次失败先落 data\error-log.txt（追加、带时间戳、不删旧记录）；
// ② 弹原生 MessageBoxW（MB_ICONERROR + YESNOCANCEL）：错误摘要 + DPAPI 跨用户/跨机
//    说明 + 三个恢复入口——
//      「重试初始化」(IDYES)：用户可能已修复环境（如换回原用户），原样重试；
//      「打开数据目录」(IDNO)：explorer 打开 data 目录便于手工处理，随后回到对话框；
//      「保留旧数据并以全新数据启动」(IDCANCEL)：把核心数据文件整体移入
//        data\recovered-<ts>\（不删除、不动 webview2/ui-config），再重试初始化；
//    任何时刻用户仍可直接关闭进程（对话框按 ESC/关闭 = IDCANCEL 分支前的说明已写明
//    该键为全新数据启动；真正取消路径 = 关掉弹窗后任务管理器结束进程，exit(1) 不再
//    隐身——弹窗本身就是用户可见的失败面）。
// ③ 文案三语 zh / zh-TW / en：语言探测用 GetUserDefaultUILanguage（前端 localStorage
//    在 webview 内、此阶段读不到；取系统 UI 语言为准，与托盘首建 zh 双保险并存）。
//
// 纯逻辑（映射/文案/语言归一/隔离清单）与 Win32 侧分离，单测覆盖纯逻辑部分。

use std::path::Path;

/// 对话框按钮 → 恢复动作（纯函数，单测锚点）。
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum BootFailAction {
    /// IDYES：重试初始化。
    Retry,
    /// IDNO：打开数据目录（explorer），随后回到对话框。
    OpenDataDir,
    /// IDCANCEL：保留旧数据（移入 recovered-<ts>\）后重试。
    FreshStart,
    /// 其它返回值：按"重试"无意义、无恢复动作可用 → 退出（保留旧行为底线，但此时
    /// 用户已见过错误弹窗，不再是静默闪退）。
    Abort,
}

/// MessageBoxW 返回值映射（windows 0.61：IDYES=6 / IDNO=7 / IDCANCEL=2）。
pub fn map_dialog_result(id: i32) -> BootFailAction {
    match id {
        6 => BootFailAction::Retry,      // IDYES
        7 => BootFailAction::OpenDataDir, // IDNO
        2 => BootFailAction::FreshStart,  // IDCANCEL
        _ => BootFailAction::Abort,
    }
}

/// 系统 UI 语言 id → 三语键（纯函数；zh-CN=0x0804 zh-SG=0x1004 → zh；
/// zh-TW=0x0404 zh-HK=0x0C04 zh-MO=0x1404 → zh-TW；其余 → en）。
pub fn lang_from_u16(id: u16) -> &'static str {
    match id {
        0x0804 | 0x1004 => "zh",
        0x0404 | 0x0C04 | 0x1404 => "zh-TW",
        _ => "en",
    }
}

/// 三语文案（标题，正文骨架）。正文按需求池 detail 必须含：错误摘要 + DPAPI
/// 跨用户/跨机说明 + 恢复入口说明。占位 {err} {dir}。
pub fn dialog_texts(lang: &str) -> (&'static str, String) {
    match lang {
        "zh-TW" => (
            "Jmail 啟動失敗",
            format!(
                "Jmail 核心初始化失敗，無法繼續啟動。\n\n錯誤摘要：{{err}}\n\n\
常見原因：資料目錄 {{dir}} 中的 secrets.enc / 資料庫是由**其他使用者或其他電腦**的 \
Windows DPAPI 封裝，本機目前使用者無法解密；資料庫檔案損壞或被佔用也會導致此錯誤。\n\n\
請選擇處理方式：\n\
是(Y)＝重試初始化（已換回原始使用者/已排除佔用後使用）\n\
否(N)＝開啟資料目錄（可自行檢查或備份檔案）\n\
取消＝保留舊資料並以全新資料啟動（舊資料將完整移入 recovered 資料夾，不刪除）"
            ),
        ),
        "en" => (
            "Jmail Startup Failure",
            format!(
                "Jmail core initialization failed and startup cannot continue.\n\n\
Error summary: {{err}}\n\n\
Common cause: secrets.enc / database under {{dir}} was wrapped by Windows DPAPI of \
**another user or another machine** and cannot be decrypted by the current user; a \
corrupted or locked database file also produces this error.\n\n\
Choose an action:\n\
Yes = Retry initialization (use after switching back to the original user or freeing the lock)\n\
No = Open the data directory (inspect or back up files yourself)\n\
Cancel = Keep old data and start with a fresh data set (old data is moved intact into \
a recovered folder, never deleted)"
            ),
        ),
        _ => (
            "Jmail 启动失败",
            format!(
                "Jmail 核心初始化失败，无法继续启动。\n\n错误摘要：{{err}}\n\n\
常见原因：数据目录 {{dir}} 中的 secrets.enc / 数据库是由**其他用户或其他电脑**的 \
Windows DPAPI 封装，本机当前用户无法解密；数据库文件损坏或被占用也会导致此错误。\n\n\
请选择处理方式：\n\
是(Y)＝重试初始化（已换回原用户/已排除占用后使用）\n\
否(N)＝打开数据目录（可自行检查或备份文件）\n\
取消＝保留旧数据并以全新数据启动（旧数据将完整移入 recovered 文件夹，不删除）"
            ),
        ),
    }
}

/// 失败落盘：追加一行到 data\error-log.txt（时间戳 + 阶段 + 错误；写失败静默——
/// 磁盘问题时仍必须弹出对话框，不能因日志失败回到"无提示"状态）。
pub fn append_error_log(data_dir: &Path, line: &str) {
    let ts = chrono_like_now();
    let entry = format!("{ts}\tboot_init_failure\t{line}\n");
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(data_dir.join("error-log.txt"))
    {
        let _ = f.write_all(entry.as_bytes());
    }
}

/// 本地时间戳（ISO8601-ish；PS/前端口径一致，不引第三方时间库）。
fn chrono_like_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // 天数 → Y-M-D 民用算法（Howard Hinnant civil_from_days，公开域算法）。
    let days = (secs / 86400) as i64;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = doe / 1461;
    let y = yoe * 4 + doe / 365 - doe / 1460 / 4;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 1460);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    let s_of_day = secs % 86400;
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        s_of_day / 3600,
        (s_of_day % 3600) / 60,
        s_of_day % 60
    )
}

/// 全新数据启动：核心数据文件/目录移入 data\recovered-<ts>\（保留、不删除；
/// webview2 / ui-config.json / error-log.txt 留在原地）。返回 Err 带首个失败路径。
pub fn quarantine_core_files(data_dir: &Path, ts_label: &str) -> Result<(), String> {
    let target = data_dir.join(format!("recovered-{ts_label}"));
    std::fs::create_dir_all(&target).map_err(|e| format!("{}: {e}", target.display()))?;
    // core 建立的核心数据面（JmailCore::new 打开/创建的路径族）。
    let candidates = [
        "jmail.db",
        "jmail.db-wal",
        "jmail.db-shm",
        "secrets.enc",
        "secrets.enc.tmp",
        "blobs",
        "attachments",
    ];
    for name in candidates {
        let src = data_dir.join(name);
        if src.exists() {
            let dst = target.join(name);
            if dst.exists() {
                continue; // 极端重入：不覆盖已隔离副本
            }
            std::fs::rename(&src, &dst)
                .map_err(|e| format!("{} -> {}: {e}", src.display(), dst.display()))?;
        }
    }
    Ok(())
}

/// 用户选「打开数据目录」：explorer 打开（失败静默——回到对话框再给一次机会）。
pub fn open_data_dir(data_dir: &Path) {
    let _ = std::process::Command::new("explorer.exe")
        .arg(data_dir.as_os_str())
        .spawn();
}

/// 系统语言探测（Win32 GetUserDefaultUILanguage；失败兜底 zh——与托盘首建口径一致）。
#[cfg(windows)]
pub fn detect_lang() -> &'static str {
    use windows::Win32::Globalization::GetUserDefaultUILanguage;
    lang_from_u16(unsafe { GetUserDefaultUILanguage() })
}

/// 原生错误对话框（MB_ICONERROR + YESNOCANCEL + 置顶前置；返回原始 id）。
#[cfg(windows)]
pub fn show_dialog(title: &str, body: &str) -> i32 {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, MB_ICONERROR, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNOCANCEL,
    };
    let t = HSTRING::from(title);
    let b = HSTRING::from(body);
    let r = unsafe {
        MessageBoxW(
            None,
            PCWSTR(b.as_ptr()),
            PCWSTR(t.as_ptr()),
            MB_ICONERROR | MB_YESNOCANCEL | MB_SETFOREGROUND | MB_TOPMOST,
        )
    };
    r.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dialog_result_mapping() {
        assert_eq!(map_dialog_result(6), BootFailAction::Retry);
        assert_eq!(map_dialog_result(7), BootFailAction::OpenDataDir);
        assert_eq!(map_dialog_result(2), BootFailAction::FreshStart);
        assert_eq!(map_dialog_result(0), BootFailAction::Abort);
    }

    #[test]
    fn lang_mapping() {
        assert_eq!(lang_from_u16(0x0804), "zh");
        assert_eq!(lang_from_u16(0x0404), "zh-TW");
        assert_eq!(lang_from_u16(0x0409), "en");
    }

    #[test]
    fn texts_cover_three_langs_and_dpapi_note() {
        for lang in ["zh", "zh-TW", "en"] {
            let (title, body) = dialog_texts(lang);
            assert!(!title.is_empty());
            // 需求池判据：正文必须含错误摘要占位与 DPAPI 说明、三个恢复入口。
            assert!(body.contains("{err}"), "{lang} missing {{err}}");
            assert!(body.contains("{dir}"), "{lang} missing {{dir}}");
            assert!(body.to_lowercase().contains("dpapi"));
            assert!(body.contains("recovered"), "{lang} missing recovered entry");
        }
    }

    #[test]
    fn quarantine_moves_core_files_keeps_webview() {
        let root = std::env::temp_dir().join(format!("jmail-bootfail-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("webview2")).unwrap();
        std::fs::write(root.join("jmail.db"), "db").unwrap();
        std::fs::write(root.join("secrets.enc"), "enc").unwrap();
        std::fs::create_dir_all(root.join("blobs")).unwrap();
        quarantine_core_files(&root, "ts1").unwrap();
        let rec = root.join("recovered-ts1");
        assert!(rec.join("jmail.db").exists());
        assert!(rec.join("secrets.enc").exists());
        assert!(rec.join("blobs").is_dir());
        assert!(!root.join("jmail.db").exists());
        // webview2/ui-config 保留原地
        assert!(root.join("webview2").is_dir());
        assert!(!rec.join("webview2").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
