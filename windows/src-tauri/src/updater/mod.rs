// W42 D-08 updater · mod.rs —— 升级编排（04 §6.2 时序唯一实现）：
//   check（清单拉取+语义比较+min_version 判定）→ verify(manifest 签名) → guard(url 白名单
//   +防降级复查) → download(.part→原子落位) → verify(file sha256 + Authenticode 宽序)
//   → swap(rename-swap+分离重启) → 每步 emit update-progress / 失败清临时物并上抛结构化错误。
// 旧「跳浏览器手动下载」通道保留（前端回退 + 设置页手动入口）。
pub mod download;
pub mod guard;
pub mod log;
pub mod state;
pub mod swap;
pub mod verify;

use serde::Serialize;
use tauri::{AppHandle, Emitter};

/// 更新清单（docs/04 §6.1 七字段；notes 宽容解析——字符串/对象双形态，
/// XDownload R-20261128-017 教训：形状漂移导致旧客户端静默「无更新」）。
#[derive(Debug, Clone, Serialize)]
pub struct UpdateManifest {
    pub version: String,
    pub pub_date: String,
    pub notes: String,
    pub min_version: String,
    pub url: String,
    pub sha256: String,
    pub signature: String,
}

impl UpdateManifest {
    pub fn parse(body: &str) -> Result<UpdateManifest, String> {
        let v: serde_json::Value =
            serde_json::from_str(body).map_err(|e| format!("latest.json 解析失败: {e}"))?;
        let field_str = |k: &str| -> String {
            v.get(k).and_then(|x| x.as_str()).unwrap_or_default().trim().to_string()
        };
        let version = field_str("version").trim_start_matches('v').trim_start_matches('V').to_string();
        if version.is_empty() {
            return Err("latest.json 缺 version 字段".to_string());
        }
        // notes：字符串直取；对象/数组取 JSON 序列化文本（宽容双形态）
        let notes = match v.get("notes") {
            None | Some(serde_json::Value::Null) => String::new(),
            Some(serde_json::Value::String(s)) => s.clone(),
            Some(other) => serde_json::to_string(other).unwrap_or_default(),
        };
        Ok(UpdateManifest {
            version,
            pub_date: field_str("pub_date"),
            notes,
            min_version: field_str("min_version"),
            url: field_str("url"),
            sha256: field_str("sha256").to_ascii_lowercase(),
            signature: field_str("signature"),
        })
    }
}

/// check 阶段结果 DTO（tauri command 返回；camelCase 对齐前端既有消费形态）。
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub version: String,
    pub notes: String,
    pub url: String,
    /// 低于 min_version 强更线 → 升级动线不可关闭（稍后/忽略按钮隐藏）。
    pub forced: bool,
    pub min_version: String,
}

/// 检查更新（经 jmail-api 门面拉清单 → guard 语义比较；**不做**清单验签——
/// 04 §6.2 时序验签在下载前的安装动线（perform_update）执行；check 仅提示）。
/// `current`：当前版本号（command 层经 AppHandle package_info 注入——版本号唯一来源
/// tauri.conf.json，AGENTS.md §3-5）。
pub async fn check(state: &crate::AppState, current: &str) -> Result<Option<UpdateCheckResult>, String> {
    let manifest = fetch_manifest(state).await?;
    if !guard::needs_update(current, &manifest.version) {
        return Ok(None);
    }
    let forced = guard::is_below_min_version(current, &manifest.min_version);
    Ok(Some(UpdateCheckResult {
        version: manifest.version,
        notes: manifest.notes,
        url: manifest.url,
        forced,
        min_version: manifest.min_version,
    }))
}

/// 清单拉取（复用壳内现有 HTTP 栈：core jmail-api 门面 fetch_latest_update_json，
/// https_get rustls 同源；JMAIL_UPDATE_URL env 可覆盖——测试/模拟清单注入点）。
pub async fn fetch_manifest(state: &crate::AppState) -> Result<UpdateManifest, String> {
    let url = std::env::var("JMAIL_UPDATE_URL")
        .unwrap_or_else(|_| "https://jmail.cn/update/latest.json".to_string());
    let body = state
        .core()?
        .fetch_latest_update_json(&url)
        .await
        .map_err(|e| e.to_string())?;
    UpdateManifest::parse(&body)
}

// ── 编排事件（前端消费：update-progress 进度条 / update-result 终态）────────────

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgressEvent {
    pub phase: &'static str,
    /// None = 不定进度（spinner 形态）；Some(0.0~100.0)。
    pub percent: Option<f64>,
    pub message: String,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct UpdateResultEvent {
    pub ok: bool,
    pub phase: &'static str,
    pub message: String,
    /// 验签/校验失败 → true：前端展示「跳浏览器手动下载」回退（openExternal(latest.url)）。
    pub manual_fallback: bool,
}

pub mod phases {
    pub const CHECK: &str = "check";
    pub const VERIFY_MANIFEST: &str = "verify_manifest";
    pub const DOWNLOAD: &str = "download";
    pub const VERIFY_FILE: &str = "verify_file";
    pub const SWAP: &str = "swap";
    pub const DONE: &str = "done";
}

/// 结构化失败（command 层上抛字符串 = "PHASE|message"，前端按 | 拆分回退判定）。
pub struct UpdateFailure {
    pub phase: &'static str,
    pub message: String,
    pub manual_fallback: bool,
}

fn emit_progress(app: &AppHandle, phase: &'static str, percent: Option<f64>, message: &str) {
    let _ = app.emit(
        "update-progress",
        UpdateProgressEvent { phase, percent, message: message.to_string() },
    );
}

/// 完整升级动线（perform_update 命令体）。每步失败：清理临时物 + 结构化错误上抛。
pub async fn run_update(app: AppHandle, state: &crate::AppState, current: &str) -> Result<(), UpdateFailure> {
    let data_dir = state.data_dir.clone();
    let log = |event: &str, detail: &str| log::append(&data_dir, event, detail);

    // ① 清单拉取（与 check 同源；静态文件 60s 缓存语义无冲突）
    emit_progress(&app, phases::CHECK, None, "正在获取更新清单…");
    let manifest = match fetch_manifest(state).await {
        Ok(m) => m,
        Err(e) => {
            log(log::events::CHECK_FAILED, &format!("清单拉取失败: {e}"));
            return Err(UpdateFailure { phase: phases::CHECK, message: e, manual_fallback: false });
        }
    };
    log(log::events::CHECK_OK, &format!("version={} url={}", manifest.version, manifest.url));

    // ② guard：URL 白名单 + 防降级复查（安装动线前双重 cmp_version，updater-research §5-6）
    if !guard::url_allowed(&manifest.url) {
        let msg = format!("更新包地址不在白名单（{}）", manifest.url);
        log(log::events::VERIFY_MANIFEST_FAILED, &msg);
        return Err(UpdateFailure { phase: phases::VERIFY_MANIFEST, message: msg, manual_fallback: true });
    }
    if !guard::needs_update(current, &manifest.version) {
        let msg = format!("清单版本 {} 未高于当前 {}（防降级拒绝）", manifest.version, current);
        log(log::events::CHECK_NONE, &msg);
        return Err(UpdateFailure { phase: phases::CHECK, message: msg, manual_fallback: false });
    }
    // min_version 强更线触发（升级动线不可关闭由前端 forced 标志执行；此处记日志）
    if guard::is_below_min_version(current, &manifest.min_version) {
        log(log::events::CHECK_FORCED, &format!("current={} < min_version={}", current, manifest.min_version));
    }

    // ③ 清单签名验证（fail-closed：canonical 与 push-release.ps1 L88 逐字节一致）
    emit_progress(&app, phases::VERIFY_MANIFEST, None, "正在校验清单签名…");
    let canonical = verify::canonical_string(&manifest.url, &manifest.sha256, &manifest.version, &manifest.pub_date);
    match verify::verify_manifest_signature(&manifest.signature, &canonical) {
        Ok(slot) => {
            log(log::events::VERIFY_MANIFEST_OK, &format!("key_slot={slot} pub_sha256={}", verify::PRIMARY_PUB_SHA256));
        }
        Err(e) => {
            log(log::events::VERIFY_MANIFEST_FAILED, &e);
            return Err(UpdateFailure { phase: phases::VERIFY_MANIFEST, message: e, manual_fallback: true });
        }
    }

    // ④ 下载（.part → 原子落位 data\update\jmail.new.exe；进度 0~95）
    let update_dir = data_dir.join("update");
    let _ = std::fs::create_dir_all(&update_dir);
    let dst = update_dir.join("jmail.new.exe");
    let app2 = app.clone();
    let mut progress_cb = move |received: u64, total: Option<u64>| {
        let percent = match total {
            Some(t) if t > 0 => Some((received as f64 / t as f64 * 95.0).min(95.0)),
            _ => None,
        };
        let _ = app2.emit(
            "update-progress",
            UpdateProgressEvent {
                phase: phases::DOWNLOAD,
                percent,
                message: format!("正在下载更新包… {received} 字节"),
            },
        );
    };
    emit_progress(&app, phases::DOWNLOAD, Some(0.0), "正在下载更新包…");
    log(log::events::DOWNLOAD_START, &manifest.url);
    let downloaded = {
        match download::download_file(&manifest.url, &dst, &mut progress_cb).await {
            Ok(p) => p,
            Err(e) => {
                let _ = std::fs::remove_file(&dst);
                let msg = format!("更新包下载失败（重试 {} 次后）：{e}", e.retries_used);
                log(log::events::DOWNLOAD_FAILED, &msg);
                return Err(UpdateFailure { phase: phases::DOWNLOAD, message: msg, manual_fallback: false });
            }
        }
    };
    log(log::events::DOWNLOAD_OK, &downloaded.display().to_string());

    // ⑤ 文件完整性：SHA256（小写 hex 逐字比对）→ Authenticode（宽序）
    emit_progress(&app, phases::VERIFY_FILE, Some(96.0), "正在校验更新包完整性…");
    let actual = match verify::sha256_file(&downloaded) {
        Ok(h) => h,
        Err(e) => {
            let _ = std::fs::remove_file(&downloaded);
            log(log::events::SHA_MISMATCH, &format!("无法计算摘要: {e}"));
            return Err(UpdateFailure { phase: phases::VERIFY_FILE, message: e, manual_fallback: true });
        }
    };
    if actual != manifest.sha256 {
        let _ = std::fs::remove_file(&downloaded);
        let msg = format!(
            "更新包 SHA256 与清单不符（清单 {} 实际 {}），已删除可疑文件",
            manifest.sha256, actual
        );
        log(log::events::SHA_MISMATCH, &msg);
        return Err(UpdateFailure { phase: phases::VERIFY_FILE, message: msg, manual_fallback: true });
    }
    log(log::events::SHA_OK, &actual);

    match verify::verify_authenticode(&downloaded) {
        Ok(verify::AuthenticodeOutcome::Valid) => {
            log(log::events::AUTHENTICODE, "Valid");
        }
        Ok(verify::AuthenticodeOutcome::SkippedUnsigned) => {
            // 宽序：EV 证书（手工清单 B5）就绪前放行；记日志可追溯（非静默——
            // DEPLOY-UPDATE.md 补记同步该时序决策；EV 就绪后 AUTHENTICODE_STRICT=true 切强制）
            log(log::events::AUTHENTICODE, "SkippedUnsigned（宽序：EV 证书就绪前对无签名包放行）");
        }
        Ok(verify::AuthenticodeOutcome::Failed) => {
            let _ = std::fs::remove_file(&downloaded);
            let msg = format!("更新包 Authenticode 签名验证失败，已拒绝安装。请到 jmail.cn/download.html 手动下载");
            log(log::events::AUTHENTICODE, "Failed（fail-closed）");
            return Err(UpdateFailure { phase: phases::VERIFY_FILE, message: msg, manual_fallback: true });
        }
        Err(e) => {
            let _ = std::fs::remove_file(&downloaded);
            log(log::events::AUTHENTICODE, &format!("校验调用异常: {e}"));
            return Err(UpdateFailure { phase: phases::VERIFY_FILE, message: e, manual_fallback: false });
        }
    }

    // ⑥ 0.8.18 结构加固：替换/校验/回滚/启动/健康确认统一下沉到独立 updater 进程。
    //   主进程只做：写状态（data\updater\update-state.json）→ 派发独立进程 → 返回后退出。
    //   禁止旧运行进程对自身路径做 PE 版本判定作为通过条件；SHA256 为主判据，且由独立
    //   进程读取磁盘上的载荷与落位文件（swap.rs DEFER_TEMPLATE）。
    emit_progress(&app, phases::SWAP, Some(99.0), "正在委派独立更新进程…");
    let paths = swap::plan_paths(&downloaded);
    let upgrade_id = state::new_upgrade_id();
    let health_timeout_ms = state::health_timeout_ms_from_env();
    let st = state::UpdateState {
        version: manifest.version.clone(),
        sha256: manifest.sha256.clone(),
        target: paths.target.display().to_string(),
        old: paths.old_exe.display().to_string(),
        new_exe: paths.new_exe.display().to_string(),
        upgrade_id: upgrade_id.clone(),
        pid: std::process::id(),
        health_timeout_ms,
        started_at: log::utc_iso8601_now(),
        phase: "prepared".to_string(),
    };
    if let Err(e) = state::write_state(&data_dir, &st) {
        let _ = std::fs::remove_file(&downloaded);
        let msg = format!("升级状态写入失败: {e}");
        log(log::events::SWAP_FAILED, &msg);
        return Err(UpdateFailure { phase: phases::SWAP, message: msg, manual_fallback: false });
    }
    let data_dir_for_log = data_dir.clone();
    let log_fn = move |event: &str, detail: &str| log::append(&data_dir_for_log, event, detail);
    match swap::spawn_updater(
        &paths,
        &manifest.version,
        &manifest.sha256,
        &data_dir,
        &upgrade_id,
        health_timeout_ms,
        &log_fn,
    ) {
        Ok(()) => {
            // 独立进程尚未执行完：只记“已派发/待验证”，主进程不计 COMPLETE_OK。
            // 成功与否以独立进程写入 update.log 的 HEALTH_OK/COMPLETE_OK（或 HEALTH_FAIL/
            // ROLLBACK_STARTED/SWAP_ROLLED_BACK/SWAP_FAILED）与 defer-upgrade.log 的 result= 为准。
            log(
                log::events::SWAP_DEFERRED,
                &format!(
                    "version={} upgrade_id={} pending: 独立 updater 已派发（主进程退出后由独立进程校验 SHA256+磁盘版本/替换/回滚/启动/健康确认 boot-ok）；结果以 update.log 的 COMPLETE_OK/HEALTH_OK 与 defer-upgrade.log 的 result=ok|failed 为准",
                    manifest.version, upgrade_id
                ),
            );
            let _ = app.emit(
                "update-result",
                UpdateResultEvent {
                    ok: true,
                    phase: phases::SWAP,
                    message: format!(
                        "新版 {} 的独立更新进程已派发，本程序退出后由独立进程完成校验/替换/启动/健康确认；结果见 data\\updater\\update.log 与安装目录 defer-upgrade.log",
                        manifest.version
                    ),
                    manual_fallback: false,
                },
            );
            Ok(())
        }
        Err(e) => {
            let _ = std::fs::remove_file(&downloaded);
            let _ = std::fs::remove_file(state::state_path(&data_dir));
            log(log::events::SWAP_FAILED, &e);
            Err(UpdateFailure { phase: phases::SWAP, message: e, manual_fallback: false })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_dir() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
    }

    #[test]
    fn w42_manifest_parse_full() {
        let body = r#"{
            "version": "9.9.9",
            "pub_date": "2026-12-09T01:36:00Z",
            "notes": "测试版",
            "min_version": "1.0.0",
            "url": "https://jmail.cn/update/9.9.9/Jmail-9.9.9.exe",
            "sha256": "ABC123",
            "signature": "untrusted comment: x\nAbC\nDeF"
        }"#;
        let m = UpdateManifest::parse(body).unwrap();
        assert_eq!(m.version, "9.9.9");
        assert_eq!(m.sha256, "abc123", "sha256 归一小写");
        assert_eq!(m.min_version, "1.0.0");
        assert!(m.signature.contains("untrusted comment"));
    }

    #[test]
    fn w42_manifest_notes_object_tolerated() {
        // R-20261128-017 同款场景：notes 从字符串漂移为对象 → 解析不得整体失败
        let body = r#"{"version":"1.0.1","notes":{"zh":"a","en":"b"}}"#;
        let m = UpdateManifest::parse(body).unwrap();
        assert!(m.notes.contains("zh"));
    }

    #[test]
    fn w42_manifest_missing_version_rejected() {
        assert!(UpdateManifest::parse(r#"{"notes":"x"}"#).is_err());
        assert!(UpdateManifest::parse("not json").is_err());
    }

    #[test]
    fn w42_manifest_v_prefix_stripped() {
        let m = UpdateManifest::parse(r#"{"version":"v9.9.9"}"#).unwrap();
        assert_eq!(m.version, "9.9.9");
    }

    #[test]
    fn w42_manifest_fixture_matches_signed_canonical() {
        // 全链一致性：fixture 清单字段 → canonical 构造 == 预签 fixture canonical（逐字节）
        let canon_fixture = std::fs::read_to_string(fixture_dir().join("test-canonical.txt")).unwrap();
        // fixture canonical 形如 url\nsha256\nversion\npub_date
        let parts: Vec<&str> = canon_fixture.trim_end_matches('\n').split('\n').collect();
        assert_eq!(parts.len(), 4, "canonical 必须 4 字段 3 分隔");
        let m = UpdateManifest::parse(&format!(
            r#"{{"version":"{}","pub_date":"{}","url":"{}","sha256":"{}"}}"#,
            parts[2], parts[3], parts[0], parts[1]
        ))
        .unwrap();
        let rebuilt = verify::canonical_string(&m.url, &m.sha256, &m.version, &m.pub_date);
        assert_eq!(rebuilt, canon_fixture.trim_end_matches('\n'), "parse→canonical 与签名输入逐字节一致");
    }
}
