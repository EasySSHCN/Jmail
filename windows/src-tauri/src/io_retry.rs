//! 升级拉起的新进程与旧进程共存窗口（旧 0.8.17 spawn 后 sleep 1.2s 才 app.exit；
//! 0.8.18 独立 updater 链同样延迟退出）内的 DB / 日志并发容忍。
//!
//! 约束：只对「可识别的短暂锁冲突」重试（SQLite busy/locked、文件短暂共享冲突）；
//! 其他错误立即返回，绝不掩盖密钥错误/库损坏等真故障。日志写失败仍静默（日志永不
//! 阻断升级主链）。

use std::fmt::Display;
use std::path::Path;
use std::time::Duration;

/// 启动阶段打开 DB 的重试参数：40 次 × 150ms ≈ 5.85s，覆盖旧进程延迟退出窗口。
pub(crate) const DB_OPEN_ATTEMPTS: u32 = 40;
pub(crate) const DB_OPEN_RETRY_DELAY: Duration = Duration::from_millis(150);

/// 日志追加重试：4 次 × 25ms（boot-log 用更短间隔，避免拖慢启动打点）。
pub(crate) const LOG_APPEND_ATTEMPTS: u32 = 4;
pub(crate) const LOG_APPEND_RETRY_DELAY: Duration = Duration::from_millis(25);

/// 识别 SQLite 锁冲突（rusqlite/StoreError 的 Display 文本口径）。
/// 例：`sql: database is locked` / `database table is locked` / `database is busy`。
pub fn is_db_busy_error(msg: &str) -> bool {
    let m = msg.to_ascii_lowercase();
    m.contains("database is locked")
        || m.contains("database table is locked")
        || m.contains("database schema is locked")
        || m.contains("database is busy")
        || m.contains("sqlite_busy")
}

/// 对 op 做「仅 busy 重试」：attempts 为最大总尝试次数（至少 1）。
/// - 成功 → Ok(v)
/// - 非 busy 错误 → 立即返回 Err（不重试）
/// - busy 且还有次数 → 调 on_retry(第几次失败, 错误文本) 后 sleep(delay) 再试
/// - busy 且次数用尽 → 返回最后一次 Err
pub fn retry_on_busy<T, E, F, S>(
    attempts: u32,
    delay: Duration,
    mut op: F,
    mut on_retry: S,
) -> Result<T, E>
where
    F: FnMut() -> Result<T, E>,
    E: Display,
    S: FnMut(u32, &str),
{
    let attempts = attempts.max(1);
    let mut attempt = 0u32;
    loop {
        attempt += 1;
        match op() {
            Ok(v) => return Ok(v),
            Err(e) => {
                let msg = e.to_string();
                if attempt >= attempts || !is_db_busy_error(&msg) {
                    return Err(e);
                }
                on_retry(attempt, &msg);
                std::thread::sleep(delay);
            }
        }
    }
}

/// 追加一行到共享日志文件（update.log / boot-log.csv）：append 打开（Rust 在 Windows
/// 默认共享读写删）+ write_all 单行；遇短暂锁冲突重试。返回是否成功写入。
pub fn append_line_with_retry(path: &Path, line: &str, attempts: u32, delay: Duration) -> bool {
    use std::io::Write;
    let attempts = attempts.max(1);
    for i in 0..attempts {
        let ok = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .ok()
            .and_then(|mut f| f.write_all(line.as_bytes()).ok())
            .is_some();
        if ok {
            return true;
        }
        if i + 1 < attempts {
            std::thread::sleep(delay);
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn busy_error_classification() {
        assert!(is_db_busy_error("sql: database is locked"));
        assert!(is_db_busy_error("database table is locked: message"));
        assert!(is_db_busy_error("SQLITE_BUSY"));
        assert!(is_db_busy_error("database is busy"));
        // 真故障不得当 busy 重试
        assert!(!is_db_busy_error("sql: no such table: message"));
        assert!(!is_db_busy_error("库损坏/密钥错误"));
        assert!(!is_db_busy_error("disk I/O error"));
    }

    #[test]
    fn retry_on_busy_waits_then_succeeds() {
        let mut calls = 0u32;
        let mut retries = Vec::new();
        let r: Result<u32, String> = retry_on_busy(
            5,
            Duration::from_millis(1),
            || {
                calls += 1;
                if calls < 3 {
                    Err("sql: database is locked".to_string())
                } else {
                    Ok(7)
                }
            },
            |n, msg| retries.push((n, msg.to_string())),
        );
        assert_eq!(r.unwrap(), 7);
        assert_eq!(calls, 3, "busy 两次后第三次成功");
        assert_eq!(retries.len(), 2);
        assert_eq!(retries[0].0, 1);
        assert!(retries[0].1.contains("database is locked"));
    }

    #[test]
    fn retry_on_busy_does_not_retry_real_errors() {
        let mut calls = 0u32;
        let r: Result<u32, String> = retry_on_busy(
            5,
            Duration::from_millis(1),
            || {
                calls += 1;
                Err("密钥错误".to_string())
            },
            |_, _| {},
        );
        assert!(r.is_err());
        assert_eq!(calls, 1, "非 busy 错误立即返回");
    }

    #[test]
    fn retry_on_busy_exhausts_and_returns_last_error() {
        let mut calls = 0u32;
        let r: Result<u32, String> = retry_on_busy(
            3,
            Duration::from_millis(1),
            || {
                calls += 1;
                Err("database is locked".to_string())
            },
            |_, _| {},
        );
        assert!(r.is_err());
        assert_eq!(calls, 3, "总尝试次数 = attempts");
    }

    #[test]
    fn append_line_with_retry_writes_file() {
        let dir = std::env::temp_dir().join(format!("jmail-io-retry-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("update.log");
        let _ = std::fs::remove_file(&p);
        assert!(append_line_with_retry(&p, "line-1\n", 3, Duration::from_millis(1)));
        assert!(append_line_with_retry(&p, "line-2\n", 3, Duration::from_millis(1)));
        let raw = std::fs::read_to_string(&p).unwrap();
        assert_eq!(raw, "line-1\nline-2\n");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn append_line_with_retry_concurrent_threads_keep_all_lines() {
        let dir = std::env::temp_dir().join(format!("jmail-io-conc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("boot-log.csv");
        let _ = std::fs::remove_file(&p);
        let mut handles = Vec::new();
        for t in 0..4 {
            let path = p.clone();
            handles.push(std::thread::spawn(move || {
                for i in 0..25 {
                    let line = format!("{t},{i}\n");
                    assert!(append_line_with_retry(&path, &line, LOG_APPEND_ATTEMPTS, Duration::from_millis(1)));
                }
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
        let raw = std::fs::read_to_string(&p).unwrap();
        assert_eq!(raw.lines().count(), 100, "并发追加不丢行");
        for t in 0..4 {
            for i in 0..25 {
                assert!(raw.contains(&format!("{t},{i}\n")));
            }
        }
        std::fs::remove_dir_all(&dir).ok();
    }
}
