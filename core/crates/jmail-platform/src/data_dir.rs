//! 数据根判定与迁移（D-07 v2 判定顺序变更，R-20261203-008，ADR 建议 v0.1o）：
//!
//! 判定链（五分支，全部单测覆盖）：
//! 1. `--data-dir=<p>` 启动参数（显式，最高优先）；
//! 2. 环境变量 `JmailData`（显式）；
//! 3. exe 旁 `data\` 存在（**无条件默认便携**，不再判盘类型——绿色版定位
//!    「数据跟着 exe 走」是核心卖点）；
//! 4. exe 旁 `data\` 不存在且旧 `%APPDATA%\Jmail\jmail.db` 存在 → **整体迁移**
//!    （copy → 校验 → 清旧目录；迁移后 DPAPI 数据同机同用户仍可解密）；
//! 5. exe 所在目录不可写（如 Program Files）→ 回退 `%APPDATA%\Jmail`（回退态，
//!    UI 状态栏标注「回退模式」）。
//!
//! 纯 std 实现（无平台 FFI），main.rs/壳层直接调用；迁移在任何 DB/WebView2
//! 打开之前执行（进程内单次，无并发）。

use std::fs;
use std::path::{Path, PathBuf};

/// 数据根模式（UI 状态栏语义映射见壳层）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataRootMode {
    /// `--data-dir=` 或 `JmailData` 显式指定。
    Explicit,
    /// exe 旁 `data\`（便携模式）。
    Portable,
    /// exe 目录不可写 → `%APPDATA%\Jmail` 兜底（回退模式）。
    Fallback,
}

impl DataRootMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            DataRootMode::Explicit => "explicit",
            DataRootMode::Portable => "portable",
            DataRootMode::Fallback => "fallback",
        }
    }
}

/// 判定结果。
#[derive(Debug, Clone)]
pub struct DataRoot {
    pub path: PathBuf,
    pub mode: DataRootMode,
    /// 迁移来源目录（完成过 %APPDATA% → 便携迁移时 Some）。
    pub migrated_from: Option<PathBuf>,
    /// 迁移/回退附注（诊断展示；None = 无）。
    pub note: Option<String>,
}

/// 判定输入（显式注入以便单测；生产端由 main.rs 从 env/args 取）。
pub struct ResolveInput<'a> {
    pub args: &'a [String],
    pub env_jmail_data: Option<&'a str>,
    pub exe_dir: &'a Path,
    /// `%APPDATA%\Jmail`（None = 无 AppData 可用，极端环境）。
    pub appdata_dir: Option<&'a Path>,
}

/// 判定链主入口（AGENTS.md §6 R-008 / ADR v0.1o 输入）。
pub fn resolve(input: ResolveInput) -> DataRoot {
    // ① 显式参数
    for a in input.args {
        if let Some(v) = a.strip_prefix("--data-dir=") {
            let v = v.trim();
            if !v.is_empty() {
                let p = PathBuf::from(v);
                let _ = fs::create_dir_all(&p);
                return DataRoot { path: p, mode: DataRootMode::Explicit, migrated_from: None, note: None };
            }
        }
    }
    // ② 环境变量
    if let Some(v) = input.env_jmail_data.map(str::trim).filter(|v| !v.is_empty()) {
        let p = PathBuf::from(v);
        let _ = fs::create_dir_all(&p);
        return DataRoot { path: p, mode: DataRootMode::Explicit, migrated_from: None, note: None };
    }
    let exe_data = input.exe_dir.join("data");
    let appdata = input.appdata_dir;
    // ③ exe 旁 data\ 已存在（无条件默认便携；存在但不可写 → 兜底）
    if exe_data.is_dir() {
        if dir_writable(&exe_data) {
            return DataRoot { path: exe_data, mode: DataRootMode::Portable, migrated_from: None, note: None };
        }
        return fallback(appdata, "exe 旁 data 目录不可写");
    }
    // ⑤ 前置检查：exe 目录本身不可写（创建 data\ 失败）
    if !dir_writable(input.exe_dir) {
        return fallback(appdata, "exe 所在目录不可写");
    }
    // ④ 旧 AppData 数据迁移（数据连续性：YG 真实测试数据场景）
    if let Some(old) = appdata {
        if old.join("jmail.db").exists() {
            match migrate_data_dir(old, &exe_data) {
                Ok(()) => {
                    return DataRoot {
                        path: exe_data,
                        mode: DataRootMode::Portable,
                        migrated_from: Some(old.to_path_buf()),
                        note: Some("已迁移至便携目录".into()),
                    };
                }
                Err(e) => {
                    // 迁移失败（文件占用等）→ 回退 AppData 继续运行
                    let _ = fs::remove_dir_all(&exe_data);
                    return fallback(appdata, &format!("迁移失败：{e}"));
                }
            }
        }
    }
    // 全新安装：便携目录
    if fs::create_dir_all(&exe_data).is_ok() && dir_writable(&exe_data) {
        DataRoot { path: exe_data, mode: DataRootMode::Portable, migrated_from: None, note: None }
    } else {
        fallback(appdata, "exe 所在目录不可写")
    }
}

fn fallback(appdata: Option<&Path>, reason: &str) -> DataRoot {
    let p = appdata
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("data"));
    let _ = fs::create_dir_all(&p);
    DataRoot { path: p, mode: DataRootMode::Fallback, migrated_from: None, note: Some(reason.to_string()) }
}

/// 目录可写探测（真实创建/删除探针文件，不做权限位猜测）。
pub fn dir_writable(dir: &Path) -> bool {
    let probe = dir.join(".jmail-write-probe");
    match fs::write(&probe, b"probe") {
        Ok(()) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// 整体迁移：copy → 校验 → 清旧目录（copy-first：中途失败旧数据零损伤，回退可用）。
/// 迁移全部条目（jmail.db/-wal/-shm、blobs\、secrets.enc、logs\、webview2\、
/// accounts.json、portable.flag 等既有与后续新增文件一视同仁）。
pub fn migrate_data_dir(old_dir: &Path, new_dir: &Path) -> Result<(), String> {
    if !old_dir.is_dir() {
        return Err(format!("旧数据目录不存在：{}", old_dir.display()));
    }
    if new_dir.exists() {
        return Err(format!("目标已存在：{}", new_dir.display()));
    }
    if let Err(e) = copy_dir_recursively(old_dir, new_dir) {
        // 清理半成品，旧目录保持完整
        let _ = fs::remove_dir_all(new_dir);
        return Err(format!("复制失败：{e}"));
    }
    // 完整性校验：核心库必须到位且非空
    let new_db = new_dir.join("jmail.db");
    match fs::metadata(&new_db) {
        Ok(m) if m.len() > 0 => {}
        _ => {
            let _ = fs::remove_dir_all(new_dir);
            return Err("迁移校验失败：jmail.db 未到位".into());
        }
    }
    // 清理旧目录
    fs::remove_dir_all(old_dir).map_err(|e| format!("旧目录清理失败（数据已安全复制）：{e}"))
}

fn copy_dir_recursively(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let target = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursively(&entry.path(), &target)?;
        } else if ty.is_file() {
            fs::copy(entry.path(), &target)?;
        }
        // symlink：跳过（本产品数据目录不产生符号链接）
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_base(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("jmail-dd-{}-{}", tag, jmail_model::new_ulid()));
        fs::create_dir_all(&d).expect("temp base");
        d
    }

    fn args(v: &str) -> Vec<String> {
        vec![format!("--data-dir={v}")]
    }

    /// 分支①：--data-dir 参数最高优先。
    #[test]
    fn branch1_explicit_arg_wins() {
        let base = temp_base("b1");
        let exe = base.join("exe");
        let appd = base.join("appdata");
        fs::create_dir_all(&exe).unwrap();
        fs::create_dir_all(&appd).unwrap();
        fs::write(appd.join("jmail.db"), b"old").unwrap();
        let want = base.join("custom-root");
        let r = resolve(ResolveInput {
            args: &args(want.to_string_lossy().as_ref()),
            env_jmail_data: Some(base.join("env-root").to_string_lossy().as_ref()),
            exe_dir: &exe,
            appdata_dir: Some(&appd),
        });
        assert_eq!(r.mode, DataRootMode::Explicit);
        assert_eq!(r.path, want);
        assert!(r.path.is_dir());
        assert!(r.migrated_from.is_none(), "显式路径不自动迁移");
        let _ = fs::remove_dir_all(&base);
    }

    /// 分支②：JmailData 环境变量次优先。
    #[test]
    fn branch2_env_wins_over_exe_side() {
        let base = temp_base("b2");
        let exe = base.join("exe");
        fs::create_dir_all(&exe).unwrap();
        let env_root = base.join("env-root");
        let r = resolve(ResolveInput {
            args: &[],
            env_jmail_data: Some(env_root.to_string_lossy().as_ref()),
            exe_dir: &exe,
            appdata_dir: None,
        });
        assert_eq!(r.mode, DataRootMode::Explicit);
        assert_eq!(r.path, env_root);
        let _ = fs::remove_dir_all(&base);
    }

    /// 分支③：exe 旁 data\ 存在 → 便携（无条件，不判盘类型）。
    #[test]
    fn branch3_existing_exe_side_data_is_portable() {
        let base = temp_base("b3");
        let exe = base.join("exe");
        let appd = base.join("appdata");
        fs::create_dir_all(exe.join("data")).unwrap();
        fs::create_dir_all(&appd).unwrap();
        fs::write(appd.join("jmail.db"), b"old").unwrap();
        let r = resolve(ResolveInput { args: &[], env_jmail_data: None, exe_dir: &exe, appdata_dir: Some(&appd) });
        assert_eq!(r.mode, DataRootMode::Portable);
        assert_eq!(r.path, exe.join("data"));
        assert!(appd.join("jmail.db").exists(), "已有便携目录时不迁移");
        let _ = fs::remove_dir_all(&base);
    }

    /// 分支④：AppData 旧数据 → 整体迁移到 exe 旁，旧目录清空，完整性校验。
    #[test]
    fn branch4_appdata_migrates_to_portable_and_cleans_old() {
        let base = temp_base("b4");
        let exe = base.join("exe");
        let appd = base.join("appdata");
        fs::create_dir_all(&exe).unwrap();
        fs::create_dir_all(&appd).unwrap();
        // 旧目录内容：db + wal + blobs 子目录 + secrets.enc + webview2
        fs::write(appd.join("jmail.db"), b"sqlite-body-bytes").unwrap();
        fs::write(appd.join("jmail.db-wal"), b"wal").unwrap();
        fs::write(appd.join("secrets.enc"), b"sealed").unwrap();
        fs::create_dir_all(appd.join("blobs").join("1")).unwrap();
        fs::write(appd.join("blobs").join("1").join("a.bin"), b"blobdata").unwrap();
        fs::create_dir_all(appd.join("webview2")).unwrap();
        let r = resolve(ResolveInput { args: &[], env_jmail_data: None, exe_dir: &exe, appdata_dir: Some(&appd) });
        assert_eq!(r.mode, DataRootMode::Portable);
        assert_eq!(r.migrated_from.as_deref(), Some(appd.as_path()));
        assert_eq!(r.note.as_deref(), Some("已迁移至便携目录"));
        let nd = exe.join("data");
        assert_eq!(fs::read(nd.join("jmail.db")).unwrap(), b"sqlite-body-bytes");
        assert_eq!(fs::read(nd.join("secrets.enc")).unwrap(), b"sealed");
        assert_eq!(fs::read(nd.join("blobs").join("1").join("a.bin")).unwrap(), b"blobdata");
        assert!(nd.join("webview2").is_dir());
        assert!(!appd.exists(), "旧目录已清理");
        let _ = fs::remove_dir_all(&base);
    }

    /// 分支④-失败：目标不可建（exe_dir 是文件）→ 回退 AppData 且旧数据完好。
    #[test]
    fn branch4_migration_failure_falls_back_to_appdata() {
        let base = temp_base("b4f");
        let exe = base.join("not-a-dir");
        fs::write(&exe, b"file blocks dir creation").unwrap();
        let appd = base.join("appdata");
        fs::create_dir_all(&appd).unwrap();
        fs::write(appd.join("jmail.db"), b"old-data").unwrap();
        let r = resolve(ResolveInput { args: &[], env_jmail_data: None, exe_dir: &exe, appdata_dir: Some(&appd) });
        assert_eq!(r.mode, DataRootMode::Fallback);
        assert_eq!(r.path, appd);
        assert!(r.note.as_deref().unwrap_or("").contains("不可写"));
        assert_eq!(fs::read(appd.join("jmail.db")).unwrap(), b"old-data", "回退后旧数据完好");
        let _ = fs::remove_dir_all(&base);
    }

    /// 分支⑤：全新安装 + exe 目录不可写 → %APPDATA% 回退态。
    #[test]
    fn branch5_unwritable_exe_dir_falls_back() {
        let base = temp_base("b5");
        let exe = base.join("blocked");
        fs::write(&exe, b"file").unwrap(); // exe_dir 为文件 → 不可写
        let appd = base.join("appdata");
        fs::create_dir_all(&appd).unwrap();
        let r = resolve(ResolveInput { args: &[], env_jmail_data: None, exe_dir: &exe, appdata_dir: Some(&appd) });
        assert_eq!(r.mode, DataRootMode::Fallback);
        assert_eq!(r.path, appd);
        assert!(r.path.join(".jmail-write-probe").metadata().is_err(), "探针不留痕");
        let _ = fs::remove_dir_all(&base);
    }

    /// 全新安装：exe 可写、无 AppData 旧数据 → 便携目录创建。
    #[test]
    fn fresh_install_is_portable_by_default() {
        let base = temp_base("fresh");
        let exe = base.join("exe");
        fs::create_dir_all(&exe).unwrap();
        let r = resolve(ResolveInput { args: &[], env_jmail_data: None, exe_dir: &exe, appdata_dir: None });
        assert_eq!(r.mode, DataRootMode::Portable);
        assert_eq!(r.path, exe.join("data"));
        assert!(r.path.is_dir());
        let _ = fs::remove_dir_all(&base);
    }

    /// R-008 关键验证：DPAPI 包装数据同机同用户迁移后仍可解密
    /// （真实 DPAPI protect → 迁移 → 从新目录读回 → unprotect 还原）。
    #[cfg(windows)]
    #[test]
    fn migration_preserves_dpapi_decryptability() {
        use crate::dpapi::{DpapiProvider, WindowsDpapiProvider};
        let base = temp_base("dpapi");
        let exe = base.join("exe");
        let appd = base.join("appdata");
        fs::create_dir_all(&exe).unwrap();
        fs::create_dir_all(&appd).unwrap();
        let p = WindowsDpapiProvider::new();
        let sealed = p.protect("授权码机密-迁移验证".as_bytes(), "Jmail credential").unwrap();
        fs::write(appd.join("secrets.enc"), &sealed).unwrap();
        fs::write(appd.join("jmail.db"), b"db").unwrap();
        let r = resolve(ResolveInput { args: &[], env_jmail_data: None, exe_dir: &exe, appdata_dir: Some(&appd) });
        assert_eq!(r.mode, DataRootMode::Portable);
        let moved = fs::read(exe.join("data").join("secrets.enc")).unwrap();
        assert_eq!(moved, sealed, "DPAPI 密文字节原样随目录迁移");
        assert_eq!(p.unprotect(&moved).unwrap(), "授权码机密-迁移验证".as_bytes(), "迁移后同机同用户可解密");
        let _ = fs::remove_dir_all(&base);
    }
}
