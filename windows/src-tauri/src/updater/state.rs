// W42 D-08 updater · state.rs —— 独立进程 updater 的状态/回执文件（0.8.18 结构加固）。
//
// 流程（项目协调 2026-12-18 19:41 评审结论第 3 条）：
//   主进程：下载 → 写 update-state.json → 派发独立 updater 进程 → 退出。
//   独立 updater（defer-upgrade.ps1，由 swap.rs 生成）：校验载荷 SHA256（主判据）→
//   替换 → 校验落位磁盘文件 SHA256+PE 版本（独立进程读取，非旧映像）→ 写
//   pending-upgrade.json → 启动新版 --upgraded <ver> --upgrade-id <id> →
//   等待 boot-ok.json 健康回执 → 成功清理 / 失败自动回滚旧版并启动旧版。
//   新进程：--upgraded 启动回执按 pending 的 SHA256（主判据）+ 自身 PE 版本（辅助，
//   新进程读当前 exe）校验；主窗就绪（main_window_ready）时写 boot-ok.json。
//
// 本模块只放文件形状 + 判定纯逻辑；PowerShell 侧读写同名字段（ConvertTo-Json）。
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// 健康确认默认超时（毫秒）：60-90s 区间取 75s。
pub const HEALTH_TIMEOUT_MS_DEFAULT: u64 = 75_000;
/// 测试/演练注入点（仅正整数毫秒有效）。
pub const HEALTH_TIMEOUT_ENV: &str = "JMAIL_UPDATE_HEALTH_TIMEOUT_MS";

/// 主进程落盘的升级状态（可观测 + 独立 updater 的输入快照）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdateState {
    pub version: String,
    pub sha256: String,
    pub target: String,
    pub old: String,
    pub new_exe: String,
    pub upgrade_id: String,
    pub pid: u32,
    pub health_timeout_ms: u64,
    pub started_at: String,
    pub phase: String,
}

/// 独立 updater 启动新版前写入；新进程 --upgraded 回执与 boot-ok 健康确认的期望值。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PendingUpgrade {
    pub upgrade_id: String,
    pub version: String,
    pub sha256: String,
    pub target: String,
    #[serde(default)]
    pub created_at: String,
}

/// 新进程主窗就绪后写入；独立 updater 轮询该文件确认 boot-ok。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BootAck {
    pub upgrade_id: String,
    pub version: String,
    pub sha256: String,
    pub pid: u32,
    pub exe: String,
    pub file_version: String,
    pub acked_at: String,
}

pub fn updater_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("updater")
}

pub fn state_path(data_dir: &Path) -> PathBuf {
    updater_dir(data_dir).join("update-state.json")
}

pub fn pending_path(data_dir: &Path) -> PathBuf {
    updater_dir(data_dir).join("pending-upgrade.json")
}

pub fn boot_ok_path(data_dir: &Path) -> PathBuf {
    updater_dir(data_dir).join("boot-ok.json")
}

/// 原子写 JSON（先写 .tmp 再 rename；目录不存在则创建）。
pub fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("创建目录失败 {}: {e}", parent.display()))?;
    }
    let body = serde_json::to_vec_pretty(value).map_err(|e| format!("JSON 序列化失败: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, &body).map_err(|e| format!("写临时文件失败 {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("落位状态文件失败 {}: {e}", path.display())
    })
}

pub fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let raw = std::fs::read_to_string(path).map_err(|e| format!("读取失败 {}: {e}", path.display()))?;
    serde_json::from_str(&raw).map_err(|e| format!("解析失败 {}: {e}", path.display()))
}

pub fn write_state(data_dir: &Path, state: &UpdateState) -> Result<(), String> {
    write_json_atomic(&state_path(data_dir), state)
}

pub fn read_pending(data_dir: &Path) -> Option<PendingUpgrade> {
    read_json::<PendingUpgrade>(&pending_path(data_dir)).ok()
}

/// 升级唯一 id（时间戳+pid+序号；不依赖 rand crate）。
pub fn new_upgrade_id() -> String {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    format!("{:x}-{:x}-{:x}", ms, std::process::id(), seq)
}

/// 解析健康超时注入值：仅正整数毫秒有效，其余回落默认值。
pub fn parse_health_timeout_ms(raw: Option<&str>) -> u64 {
    match raw.and_then(|s| s.trim().parse::<u64>().ok()) {
        Some(ms) if ms > 0 => ms,
        _ => HEALTH_TIMEOUT_MS_DEFAULT,
    }
}

pub fn health_timeout_ms_from_env() -> u64 {
    let raw = std::env::var(HEALTH_TIMEOUT_ENV).ok();
    parse_health_timeout_ms(raw.as_deref())
}

/// 回执判定（纯逻辑）：upgrade_id 相符 + 新进程 exe SHA256 == pending 期望（主判据）
/// + 新进程自身 PE 版本 == pending 期望（辅助）。任何一项不满足都不得确认健康。
pub fn evaluate_boot_ack(
    pending: &PendingUpgrade,
    upgrade_id: &str,
    exe_sha256: &str,
    file_version: &str,
) -> Result<(), String> {
    if upgrade_id.is_empty() || pending.upgrade_id != upgrade_id {
        return Err(format!(
            "upgrade_id 不匹配（pending={} 回执={}）",
            pending.upgrade_id, upgrade_id
        ));
    }
    let want = pending.sha256.trim().to_ascii_lowercase();
    if want.is_empty() {
        return Err("pending 缺少期望 SHA256（fail-closed，不得确认健康）".to_string());
    }
    let got = exe_sha256.trim().to_ascii_lowercase();
    if got != want {
        return Err(format!("新进程 exe SHA256 与 pending 不符: 期望 {want} 实际 {got}"));
    }
    if !super::swap::version_matches(file_version, &pending.version) {
        return Err(format!(
            "新进程 PE 版本与 pending 不符: 期望 {} 实际 {}",
            pending.version, file_version
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AckOutcome {
    /// 没有 pending-upgrade.json（普通启动或旧版 0.8.17 updater 拉起）。
    NoPending,
    /// 当前进程不是独立 updater 拉起的那一个（无 --upgrade-id 或 id 不符）。
    NotUpgradeLaunched(String),
    /// SHA/版本/写入失败，拒绝确认健康。
    Rejected(String),
    /// boot-ok.json 已写。
    Acked,
}

/// 新进程主窗就绪时调用：校验自身 SHA256（主判据）+ PE 版本（辅助，新进程读当前 exe），
/// 通过则写 boot-ok.json 并记 BOOT_ACK；不通过记 BOOT_ACK_REJECTED（独立 updater 超时回滚）。
pub fn record_boot_ack(data_dir: &Path, upgrade_id: &str, exe_path: &Path) -> AckOutcome {
    let pending = match read_pending(data_dir) {
        Some(p) => p,
        None => return AckOutcome::NoPending,
    };
    if upgrade_id.is_empty() || pending.upgrade_id != upgrade_id {
        return AckOutcome::NotUpgradeLaunched(format!(
            "pending={} 当前进程 upgrade_id={upgrade_id}",
            pending.upgrade_id
        ));
    }
    let exe_sha = match super::verify::sha256_file(exe_path) {
        Ok(h) => h,
        Err(e) => {
            let msg = format!("读取当前 exe SHA256 失败: {e}");
            super::log::append(data_dir, super::log::events::BOOT_ACK_REJECTED, &msg);
            return AckOutcome::Rejected(msg);
        }
    };
    let file_version = super::swap::exe_version(exe_path).unwrap_or_default();
    if let Err(msg) = evaluate_boot_ack(&pending, upgrade_id, &exe_sha, &file_version) {
        super::log::append(data_dir, super::log::events::BOOT_ACK_REJECTED, &msg);
        return AckOutcome::Rejected(msg);
    }
    let ack = BootAck {
        upgrade_id: upgrade_id.to_string(),
        version: pending.version.clone(),
        sha256: exe_sha.clone(),
        pid: std::process::id(),
        exe: exe_path.display().to_string(),
        file_version: file_version.clone(),
        acked_at: super::log::utc_iso8601_now(),
    };
    match write_json_atomic(&boot_ok_path(data_dir), &ack) {
        Ok(()) => {
            super::log::append(
                data_dir,
                super::log::events::BOOT_ACK,
                &format!(
                    "upgrade_id={} version={} sha256={} file_version={} pid={} exe={}",
                    upgrade_id,
                    ack.version,
                    exe_sha,
                    file_version,
                    std::process::id(),
                    exe_path.display()
                ),
            );
            AckOutcome::Acked
        }
        Err(e) => {
            super::log::append(
                data_dir,
                super::log::events::BOOT_ACK_REJECTED,
                &format!("写入 boot-ok 失败: {e}"),
            );
            AckOutcome::Rejected(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "jmail-updater-state-{tag}-{}-{}",
            std::process::id(),
            new_upgrade_id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn state_json_roundtrip_and_overwrite() {
        let dir = temp_dir("state");
        let st = UpdateState {
            version: "0.8.18".into(),
            sha256: "a".repeat(64),
            target: "C:\\app\\Jmail.exe".into(),
            old: "C:\\app\\jmail.old.exe".into(),
            new_exe: "C:\\app\\data\\update\\jmail.new.exe".into(),
            upgrade_id: new_upgrade_id(),
            pid: 1234,
            health_timeout_ms: 75_000,
            started_at: "2026-12-19T00:00:00Z".into(),
            phase: "prepared".into(),
        };
        write_state(&dir, &st).unwrap();
        let got: UpdateState = read_json(&state_path(&dir)).unwrap();
        assert_eq!(got, st);
        // 二次覆盖（原子写替换旧文件）
        let mut st2 = st.clone();
        st2.phase = "handed_off".into();
        write_state(&dir, &st2).unwrap();
        let got2: UpdateState = read_json(&state_path(&dir)).unwrap();
        assert_eq!(got2.phase, "handed_off");
        assert!(!state_path(&dir).with_extension("json.tmp").exists());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn pending_and_boot_ack_paths_shape() {
        let dir = temp_dir("paths");
        assert_eq!(pending_path(&dir), dir.join("updater").join("pending-upgrade.json"));
        assert_eq!(boot_ok_path(&dir), dir.join("updater").join("boot-ok.json"));
        assert!(read_pending(&dir).is_none(), "无 pending 文件 → None");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn evaluate_boot_ack_requires_id_sha_and_version() {
        let sha = "b".repeat(64);
        let p = PendingUpgrade {
            upgrade_id: "up-1".into(),
            version: "0.8.18".into(),
            sha256: sha.clone(),
            target: "C:\\app\\Jmail.exe".into(),
            created_at: String::new(),
        };
        assert!(evaluate_boot_ack(&p, "up-1", &sha, "0.8.18.0").is_ok());
        assert!(evaluate_boot_ack(&p, "up-1", &sha.to_uppercase(), "0.8.18.0").is_ok());
        // upgrade_id 不符
        assert!(evaluate_boot_ack(&p, "up-2", &sha, "0.8.18.0").unwrap_err().contains("upgrade_id"));
        assert!(evaluate_boot_ack(&p, "", &sha, "0.8.18.0").is_err());
        // SHA 不符（即便 PE 版本对）→ 拒绝
        let err = evaluate_boot_ack(&p, "up-1", &"c".repeat(64), "0.8.18.0").unwrap_err();
        assert!(err.contains("SHA256"), "{err}");
        // PE 版本不符（即便 SHA 对）→ 拒绝
        let err = evaluate_boot_ack(&p, "up-1", &sha, "0.8.17.0").unwrap_err();
        assert!(err.contains("PE 版本"), "{err}");
        // pending 缺 SHA → fail-closed
        let mut p2 = p.clone();
        p2.sha256 = String::new();
        assert!(evaluate_boot_ack(&p2, "up-1", &sha, "0.8.18.0").is_err());
    }

    #[test]
    fn record_boot_ack_no_pending_is_noop() {
        let dir = temp_dir("nopending");
        let exe = dir.join("Jmail.exe");
        std::fs::write(&exe, b"x").unwrap();
        assert_eq!(record_boot_ack(&dir, "up-1", &exe), AckOutcome::NoPending);
        assert!(!boot_ok_path(&dir).exists());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn record_boot_ack_rejects_sha_mismatch_before_writing() {
        let dir = temp_dir("reject");
        let exe = dir.join("Jmail.exe");
        std::fs::write(&exe, b"old-bytes").unwrap();
        let p = PendingUpgrade {
            upgrade_id: "up-9".into(),
            version: "0.8.18".into(),
            sha256: "f".repeat(64),
            target: exe.display().to_string(),
            created_at: String::new(),
        };
        write_json_atomic(&pending_path(&dir), &p).unwrap();
        let out = record_boot_ack(&dir, "up-9", &exe);
        assert!(matches!(out, AckOutcome::Rejected(_)), "{out:?}");
        assert!(!boot_ok_path(&dir).exists(), "SHA 不符不得写 boot-ok");
        // id 不符 → 不是本次升级的进程
        assert!(matches!(record_boot_ack(&dir, "up-other", &exe), AckOutcome::NotUpgradeLaunched(_)));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(windows)]
    #[test]
    fn record_boot_ack_accepts_matching_sha_and_version_real_pe() {
        // 用系统 where.exe 做夹具（静态读 SHA/PE 版本；不执行产品 exe）
        let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
        let src = Path::new(&windir).join("System32").join("where.exe");
        let dir = temp_dir("ack-ok");
        let exe = dir.join("Jmail.exe");
        std::fs::copy(&src, &exe).unwrap();
        let sha = super::super::verify::sha256_file(&exe).unwrap();
        let ver = super::super::swap::exe_version(&exe).unwrap();
        let three: Vec<&str> = ver.split('.').collect();
        let three_part = format!("{}.{}.{}", three[0], three[1], three[2]);
        let p = PendingUpgrade {
            upgrade_id: "up-ok".into(),
            version: three_part.clone(),
            sha256: sha.clone(),
            target: exe.display().to_string(),
            created_at: String::new(),
        };
        write_json_atomic(&pending_path(&dir), &p).unwrap();
        let out = record_boot_ack(&dir, "up-ok", &exe);
        assert_eq!(out, AckOutcome::Acked, "SHA+PE 版本匹配应写 boot-ok");
        let ack: BootAck = read_json(&boot_ok_path(&dir)).unwrap();
        assert_eq!(ack.upgrade_id, "up-ok");
        assert_eq!(ack.version, three_part);
        assert_eq!(ack.sha256, sha);
        assert_eq!(ack.file_version, ver);
        // 版本不符（SHA 对）→ 拒绝
        let mut p2 = p.clone();
        p2.version = "0.0.0".into();
        write_json_atomic(&pending_path(&dir), &p2).unwrap();
        let _ = std::fs::remove_file(boot_ok_path(&dir));
        assert!(matches!(record_boot_ack(&dir, "up-ok", &exe), AckOutcome::Rejected(_)));
        assert!(!boot_ok_path(&dir).exists());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn health_timeout_parse_defaults_and_override() {
        assert_eq!(parse_health_timeout_ms(None), HEALTH_TIMEOUT_MS_DEFAULT);
        assert_eq!(parse_health_timeout_ms(Some("")), HEALTH_TIMEOUT_MS_DEFAULT);
        assert_eq!(parse_health_timeout_ms(Some("abc")), HEALTH_TIMEOUT_MS_DEFAULT);
        assert_eq!(parse_health_timeout_ms(Some("0")), HEALTH_TIMEOUT_MS_DEFAULT);
        assert_eq!(parse_health_timeout_ms(Some(" 3000 ")), 3000);
        assert_eq!(HEALTH_TIMEOUT_MS_DEFAULT, 75_000);
    }

    #[test]
    fn upgrade_id_is_unique_and_parseable() {
        let a = new_upgrade_id();
        let b = new_upgrade_id();
        assert_ne!(a, b);
        assert!(a.split('-').count() == 3, "{a}");
    }
}
