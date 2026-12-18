// W42 D-08 updater · log.rs —— 升级过程日志（应用数据目录 updater/update.log）。
// 落点：data_dir\updater\update.log（D-07 目录契约 §2.4：data\{...,update\,...} 的
// 兄弟子目录；应用数据目录随便携判定链，便携/回退两种形态都落此）。
// 环形 200KB（EasySSH update_flow.rs:179-200 模式）：超限 rename → .1（覆盖旧 .1）。
// 行格式：[UTC ISO8601] [EVENT] detail —— 事件常量见文件尾（全节点可追因）。
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_LOG_BYTES: u64 = 200 * 1024;

pub fn updater_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("updater")
}

pub fn log_path(data_dir: &Path) -> PathBuf {
    updater_dir(data_dir).join("update.log")
}

/// 追加一行升级日志（目录不存在自动建；失败静默——日志永不阻断升级主链）。
pub fn append(data_dir: &Path, event: &str, detail: &str) {
    let dir = updater_dir(data_dir);
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path = log_path(data_dir);
    rotate_if_oversized(&path);
    let line = format!("[{}] [{event}] {detail}\n", utc_iso8601_now());
    // R-20261219：升级拉起的新进程与旧进程/独立 updater 共存期间会并发追加
    // update.log（旧进程写 SWAP_OK/COMPLETE_OK、新进程写 UPGRADED_BOOT/OLD_CLEANED）；
    // append 共享打开 + 单行写入 + 短暂锁冲突重试（4 次 × 25ms），失败静默。
    let _ = crate::io_retry::append_line_with_retry(
        &path,
        &line,
        crate::io_retry::LOG_APPEND_ATTEMPTS,
        crate::io_retry::LOG_APPEND_RETRY_DELAY,
    );
}

fn rotate_if_oversized(path: &Path) {
    if let Ok(meta) = std::fs::metadata(path) {
        if meta.len() >= MAX_LOG_BYTES {
            let old = path.with_extension("log.1");
            let _ = std::fs::remove_file(&old);
            let _ = std::fs::rename(path, &old);
        }
    }
}

/// UTC ISO8601（无外部 chrono 依赖：civil-from-days 算法，Howard Hinnant 口径）。
pub fn utc_iso8601_now() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let secs = now.as_secs() as i64;
    let days = secs.div_euclid(86_400);
    let tod = secs.rem_euclid(86_400);
    let (h, m, s) = (tod / 3600, (tod % 3600) / 60, tod % 60);
    let (y, mo, d) = civil_from_days(days);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{m:02}:{s:02}Z")
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

// ── 事件常量（升级时间线全节点；日志消费方=运维排障 + 报告引用）──
pub mod events {
    pub const CHECK_OK: &str = "CHECK_OK";
    pub const CHECK_NONE: &str = "CHECK_NONE";
    pub const CHECK_FAILED: &str = "CHECK_FAILED";
    pub const CHECK_FORCED: &str = "CHECK_FORCED";
    pub const VERIFY_MANIFEST_OK: &str = "VERIFY_MANIFEST_OK";
    pub const VERIFY_MANIFEST_FAILED: &str = "VERIFY_MANIFEST_FAILED";
    pub const DOWNLOAD_START: &str = "DOWNLOAD_START";
    // DOWNLOAD_RETRY 不单列：重试计数并入 DOWNLOAD_FAILED 详情（「重试 N 次后」），
    // 避免每轮退避产生噪声行（EasySSH BAK_RENAME_RETRY 只记首次的模式）。
    pub const DOWNLOAD_OK: &str = "DOWNLOAD_OK";
    pub const DOWNLOAD_FAILED: &str = "DOWNLOAD_FAILED";
    pub const SHA_MISMATCH: &str = "SHA_MISMATCH";
    pub const SHA_OK: &str = "SHA_OK";
    pub const AUTHENTICODE: &str = "AUTHENTICODE";
    pub const SWAP_OLD_RENAME_RETRY: &str = "SWAP_OLD_RENAME_RETRY";
    pub const SWAP_FAILED: &str = "SWAP_FAILED";
    pub const SWAP_DEFERRED: &str = "SWAP_DEFERRED";
    pub const SWAP_OK: &str = "SWAP_OK";
    // 2026-12-17 假成功修复：替换分步/校验/回滚/拉起失败可追因（COMPLETE_OK 只在
    // 直替路径校验通过后记；deferred 不计 COMPLETE_OK，成功与否以 defer-upgrade.log 为准）。
    pub const SWAP_STEP: &str = "SWAP_STEP";
    pub const SWAP_VERIFY_OK: &str = "SWAP_VERIFY_OK";
    pub const SWAP_VERIFY_FAILED: &str = "SWAP_VERIFY_FAILED";
    pub const SWAP_ROLLED_BACK: &str = "SWAP_ROLLED_BACK";
    pub const SWAP_LAUNCH_FAILED: &str = "SWAP_LAUNCH_FAILED";
    pub const COMPLETE_OK: &str = "COMPLETE_OK";
    pub const OLD_CLEANED: &str = "OLD_CLEANED";
    pub const OLD_CLEAN_FAILED: &str = "OLD_CLEAN_FAILED";
    pub const UPGRADED_BOOT: &str = "UPGRADED_BOOT";
    pub const UPGRADED_BOOT_REJECTED: &str = "UPGRADED_BOOT_REJECTED";

    // ── 0.8.18 结构加固：独立 updater 进程（校验/替换/回滚/启动/健康确认）──
    // 主进程派发后即退出；以下事件均由独立 updater / 新进程自检写入 update.log。
    pub const UPDATER_START: &str = "UPDATER_START";
    pub const UPDATER_DONE: &str = "UPDATER_DONE";
    pub const HEALTH_WAIT: &str = "HEALTH_WAIT";
    pub const HEALTH_OK: &str = "HEALTH_OK";
    pub const HEALTH_FAIL: &str = "HEALTH_FAIL";
    pub const ROLLBACK_STARTED: &str = "ROLLBACK_STARTED";
    pub const LAUNCH_OK: &str = "LAUNCH_OK";
    pub const BOOT_ACK: &str = "BOOT_ACK";
    pub const BOOT_ACK_REJECTED: &str = "BOOT_ACK_REJECTED";

    // ── §2.2-M1-更新成功率：本地可统计口径（AGENTS 案例「死代码不得当已实现证据」
    // 的反向应用——事件已在时间线里，缺的只是聚合读取口）。
    // 定义：一次尝试 = 一条 CHECK_OK/CHECK_FORCED（有更新可比）；一次成功 = COMPLETE_OK
    // （rename-swap 落地 + 重启引导）。成功率 = 成功 / 尝试（0 尝试 → None，不判 100%）。
    pub const STATS_WINDOW_LINES: usize = 500;
}

// §2.2-M1-更新成功率：读取 update.log 尾部 STATS_WINDOW_LINES 行，聚合
// [尝试数, 成功数] —— 尝试=CHECK_OK/CHECK_FORCED，成功=COMPLETE_OK。
// 读写失败一律 None（日志永不阻断主链，统计亦然）。
pub fn update_stats(data_dir: &Path) -> Option<(u64, u64)> {
    let path = log_path(data_dir);
    let raw = std::fs::read_to_string(&path).ok()?;
    let lines: Vec<&str> = raw.lines().collect();
    let start = lines.len().saturating_sub(events::STATS_WINDOW_LINES);
    let mut attempts = 0u64;
    let mut successes = 0u64;
    for line in &lines[start..] {
        if line.contains("[CHECK_OK]") || line.contains("[CHECK_FORCED]") {
            attempts += 1;
        } else if line.contains("[COMPLETE_OK]") {
            successes += 1;
        }
    }
    if attempts == 0 {
        return None;
    }
    Some((attempts, successes))
}

#[cfg(test)]

mod tests {
    use super::*;

    #[test]
    fn w42_log_append_and_rotate() {
        let dir = std::env::temp_dir().join(format!("jmail-w42-log-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        append(&dir, "TEST_EV", "hello 更新日志 UTF-8");
        let p = log_path(&dir);
        let raw = std::fs::read(&p).unwrap();
        assert!(raw.starts_with(b"[20"), "时间戳前缀");
        let text = String::from_utf8_lossy(&raw);
        assert!(text.contains("[TEST_EV] hello 更新日志 UTF-8"));
        // 时间线格式锁定：[UTC ISO8601] [EVENT] detail
        let line = text.lines().next().unwrap();
        assert!(line.starts_with("[20"), "时间戳前缀: {line}");
        assert!(line.contains("T") && line.contains("Z] [TEST_EV]"), "ISO8601 UTC 形态: {line}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn w42_log_iso8601_shape() {
        let ts = utc_iso8601_now();
        // 2026-xx-xxTxx:xx:xxZ
        assert_eq!(ts.len(), 20, "{ts}");
        assert_eq!(&ts[4..5], "-");
        assert_eq!(&ts[10..11], "T");
        assert!(ts.ends_with('Z'));
    }
}

    #[test]
    fn w42_update_stats_aggregation() {
        let dir = std::env::temp_dir().join(format!("jmail-w42-stats-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // 三次尝试两次成功一次失败
        append(&dir, events::CHECK_OK, "v0.8.5→v0.8.6");
        append(&dir, events::COMPLETE_OK, "swap+boot ok");
        append(&dir, events::CHECK_FORCED, "forced check");
        append(&dir, events::DOWNLOAD_FAILED, "mock net down");
        append(&dir, events::CHECK_OK, "retry");
        append(&dir, events::COMPLETE_OK, "swap ok 2nd");
        let (a, s) = update_stats(&dir).expect("attempts>0");
        assert_eq!((a, s), (3, 2), "尝试=3 成功=2");
        // 空目录：None（不判 100%）
        let empty = std::env::temp_dir().join(format!("jmail-w42-empty-{}", std::process::id()));
        std::fs::create_dir_all(&empty).unwrap();
        assert!(update_stats(&empty).is_none(), "0 尝试 → None");
        std::fs::remove_dir_all(&dir).ok();
        std::fs::remove_dir_all(&empty).ok();
    }