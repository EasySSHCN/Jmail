//! 匿名设备统计上报（R-20261214-004 · 0.8.22 批次）——jmail-api 门面 stat 原语。
//!
//! 口径（需求池 R-20261214-004 + 项目评审补充）：
//! - **匿名聚合**：仅 端类型/软件版本/系统架构/系统语言代码/启动次数/首次上报 等最小集；
//!   **禁采集任何个人数据/邮件内容/账户标识/服务器配置**——字段白名单在客户端与服务端
//!   （website/api/stats/common.php `st_allowed_fields()`）双侧硬编码一致。
//! - 匿名 ID：本地随机生成 16 字节 hex（32 字符），仅存本地 `<data_dir>/stats.json`，
//!   与任何账户信息无关联；清除应用数据即失效。
//! - **fail-silent**：上报任何失败静默吞掉，绝不影响邮件功能；指数退避（1h 起，封顶 24h）。
//! - **离线排队**：失败事件入本地队列（上限 [`STATS_QUEUE_CAP`] 条，溢出丢最旧），
//!   下次启动/活跃触发时重试；开关关闭时**立刻清空队列且不外发一字节**。
//! - 默认开关：`STATS_DEFAULT_ENABLED = true`（匿名聚合口径；隐私政策
//!   website/privacy.html 数据清单已同步加行——**默认值最终口径待项目评审确认**，见回执未决项）。
//! - 端点：**C1 修订口径（2026-12-21 发布线）**：host 固定为 `https://jmail.cn`（官网主站），
//!   实际上报路径 = `website/api/stats/report.php`（POST JSON 信封），密钥公开获取路径 =
//!   `website/api/feedback/envkey.php`；平台接线侧仍可经 [`StatsReporter::with_endpoint`] 覆盖。
//!
//! 协议：与 website/api/stats/report.php 一致——反馈通道加密信封
//! （AES-256-GCM + HMAC-SHA256 时效签名），master 经 `GET https://jmail.cn/api/feedback/envkey.php`
//! 公开获取（公开网页表单同源密钥，设计上即公开；真实防护在服务端限流与 admin 门禁）。
//! 明文 = `{ kind:"stats", anonId:<32hex>, fields:{白名单字段...} }`。

use base64::Engine;
use serde_json::{json, Map, Value};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Mutex;

/// 上报端点（**C1 修订：host 口径 = `https://jmail.cn`**；实际 POST 路径 = `/api/stats/report.php`，
/// 与 website/api/stats/report.php 一致；发布线 2026-12-21 定稿，原 `<STAT_ENDPOINT>` 占位废除）。
pub const STATS_REPORT_ENDPOINT_DEFAULT: &str = "https://jmail.cn/api/stats/report.php";
/// 信封密钥获取端点（同 host 口径；GET 路径 = `/api/feedback/envkey.php`）。
pub const STATS_ENVKEY_ENDPOINT_DEFAULT: &str = "https://jmail.cn/api/feedback/envkey.php";

/// 默认开关（匿名聚合口径；待隐私政策终裁确认，见模块头注释）。
pub const STATS_DEFAULT_ENABLED: bool = true;
/// 同设备两次上报最小间隔（与服务端 ST_MIN_REPORT_MS=12h 去抖对齐）。
pub const STATS_MIN_REPORT_MS: i64 = 12 * 3600 * 1000;
/// 离线队列上限。
pub const STATS_QUEUE_CAP: usize = 20;
/// 退避基值与封顶。
pub const STATS_BACKOFF_BASE_MS: i64 = 3600 * 1000;
pub const STATS_BACKOFF_MAX_MS: i64 = 24 * 3600 * 1000;
/// 客户端允许上报的字段白名单（与 website/api/stats/common.php st_allowed_fields() 逐字对齐）。
pub const STATS_ALLOWED_FIELDS: [&str; 12] = [
    "软件版本", "操作系统", "系统架构", "CPU", "内存", "磁盘容量", "显卡",
    "系统语言代码", "地域", "启动次数", "首次上报", "客户端类型",
];

/// 本地统计状态（持久化为 `<data_dir>/stats.json`）。
#[derive(Debug, Clone)]
pub struct StatsState {
    pub enabled: bool,
    pub anon_id: String,
    pub last_report_ms: i64,
    pub backoff_ms: i64,
    pub next_attempt_ms: i64,
    pub queue: VecDeque<(i64, Vec<(String, String)>)>, // (queued_at_ms, key-value 对)
}

impl Default for StatsState {
    fn default() -> Self {
        Self {
            enabled: STATS_DEFAULT_ENABLED,
            anon_id: new_anon_id(),
            last_report_ms: 0,
            backoff_ms: 0,
            next_attempt_ms: 0,
            queue: VecDeque::new(),
        }
    }
}

/// 随机匿名 ID：16 随机字节 → 32 hex 字符（rand 来自门面既有依赖；与账户数据零关联）。
pub fn new_anon_id() -> String {
    let bytes: [u8; 16] = rand::random();
    hex::encode(bytes)
}

/// 字段白名单过滤：非白名单键一律丢弃，值截断 160 字符（与服务端 ST_MAX_VALUE 对齐）。
pub fn sanitize_fields(pairs: &[(String, String)]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (k, v) in pairs {
        let v = v.trim();
        if v.is_empty() {
            continue;
        }
        if STATS_ALLOWED_FIELDS.iter().any(|a| a == k) {
            out.push((k.clone(), v.chars().take(160).collect())); // 值截断 160
        }
    }
    out
}

/// 统计信封：AES-256-GCM + HMAC-SHA256 时效签名（与 fb_decrypt_envelope 逐字节一致）。
/// master_raw 为 base64 解码后的 master 密钥原始字节。
pub fn build_envelope(master_raw: &[u8], plaintext_json: &str, now_ms: i64) -> Result<String, String> {
    use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
    use ring::hmac::{self, HMAC_SHA256};
    if master_raw.is_empty() {
        return Err("master 为空".into());
    }
    let enc_key = hmac::sign(&hmac::Key::new(HMAC_SHA256, master_raw), b"enc").as_ref().to_vec();
    let mac_key = hmac::Key::new(HMAC_SHA256, master_raw);
    let mac_sub = hmac::sign(&mac_key, b"mac").as_ref().to_vec();
    let mac_sub_key = hmac::Key::new(HMAC_SHA256, &mac_sub);

    let nonce_bytes: [u8; 12] = rand::random();
    let nonce_b64 = base64::engine::general_purpose::STANDARD.encode(nonce_bytes);
    let unbound = UnboundKey::new(&AES_256_GCM, &enc_key).map_err(|e| e.to_string())?;
    let key = LessSafeKey::new(unbound);
    let aad = Aad::empty();
    let mut in_out = plaintext_json.as_bytes().to_vec();
    let tag = key
        .seal_in_place_separate_tag(
            Nonce::try_assume_unique_for_key(&nonce_bytes).map_err(|e| e.to_string())?,
            aad,
            &mut in_out,
        )
        .map_err(|e| e.to_string())?;
    let ct_b64 = base64::engine::general_purpose::STANDARD.encode(&in_out);
    let tag_b64 = base64::engine::general_purpose::STANDARD.encode(tag.as_ref());
    let mac = hmac::sign(
        &mac_sub_key,
        format!("{now_ms}.{nonce_b64}.{ct_b64}.{tag_b64}").as_bytes(),
    );
    let env = json!({
        "v": 1,
        "alg": "A256GCM-HS256",
        "ts": now_ms,
        "nonce": nonce_b64,
        "ct": ct_b64,
        "tag": tag_b64,
        "mac": base64::engine::general_purpose::STANDARD.encode(mac.as_ref()),
    });
    serde_json::to_string(&env).map_err(|e| e.to_string())
}

/// 信封自解密回环（单测用，也是与 PHP 端字节级一致性的本地可复核证据）。
#[cfg(test)]
pub fn decrypt_envelope_self(master_raw: &[u8], envelope_json: &str) -> Result<String, String> {
    use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
    use ring::hmac::{self, HMAC_SHA256};
    let env: Value = serde_json::from_str(envelope_json).map_err(|e| e.to_string())?;
    let b64d = |s: &str| base64::engine::general_purpose::STANDARD.decode(s).map_err(|e| e.to_string());
    let enc_key = hmac::sign(&hmac::Key::new(HMAC_SHA256, master_raw), b"enc").as_ref().to_vec();
    let mac_key = hmac::Key::new(HMAC_SHA256, master_raw);
    let mac_sub = hmac::sign(&mac_key, b"mac").as_ref().to_vec();
    let nonce = b64d(env["nonce"].as_str().unwrap_or(""))?;
    let ct = b64d(env["ct"].as_str().unwrap_or(""))?;
    let tag = b64d(env["tag"].as_str().unwrap_or(""))?;
    let want = hmac::sign(
        &hmac::Key::new(HMAC_SHA256, &mac_sub),
        format!(
            "{}.{}.{}.{}",
            env["ts"].as_i64().unwrap_or(0),
            env["nonce"].as_str().unwrap_or(""),
            env["ct"].as_str().unwrap_or(""),
            env["tag"].as_str().unwrap_or("")
        )
        .as_bytes(),
    );
    if want.as_ref() != b64d(env["mac"].as_str().unwrap_or(""))?.as_slice() {
        return Err("mac 校验失败".into());
    }
    let mut buf = ct;
    buf.extend_from_slice(&tag);
    let unbound = UnboundKey::new(&AES_256_GCM, &enc_key).map_err(|e| e.to_string())?;
    let key = LessSafeKey::new(unbound);
    let plain = key
        .open_in_place(
            Nonce::try_assume_unique_for_key(&nonce).map_err(|e| e.to_string())?,
            Aad::empty(),
            &mut buf,
        )
        .map_err(|e| e.to_string())?;
    String::from_utf8(plain.to_vec()).map_err(|e| e.to_string())
}

/// 上报载荷构造：`{ kind:"stats", anonId, fields:{...} }`。
pub fn build_payload(anon_id: &str, fields: &[(String, String)]) -> String {
    let mut map = Map::new();
    for (k, v) in fields {
        map.insert(k.clone(), Value::String(v.clone()));
    }
    json!({ "kind": "stats", "anonId": anon_id, "fields": Value::Object(map) }).to_string()
}

/// 退避序列：失败 n 次后的下次尝试延迟（基值 × 2^(n-1)，封顶 24h）。
pub fn backoff_after(failures: u32) -> i64 {
    let mut d = STATS_BACKOFF_BASE_MS;
    for _ in 0..failures.saturating_sub(1) {
        d = d.saturating_mul(2);
        if d >= STATS_BACKOFF_MAX_MS {
            return STATS_BACKOFF_MAX_MS;
        }
    }
    d.min(STATS_BACKOFF_MAX_MS)
}

/// 发送器注入点：测试 = mock 闭包（生产网络路径在 lib.rs stats_flush 异步实现）。
/// 返回 Err(String) 即视为本次失败（计入退避）。
pub type Sender<'a> = dyn FnMut(&str, &str) -> Result<(), String> + 'a;

/// 统计上报器：持有本地状态文件路径与内存态，fail-silent 对外零错误。
pub struct StatsReporter {
    path: PathBuf,
    pub endpoint: String,
    pub envkey_endpoint: String,
    state: Mutex<StatsState>,
}

impl StatsReporter {
    pub fn new(data_dir: &std::path::Path) -> Self {
        Self::with_endpoint(
            data_dir,
            STATS_REPORT_ENDPOINT_DEFAULT.to_string(),
            STATS_ENVKEY_ENDPOINT_DEFAULT.to_string(),
        )
    }

    pub fn with_endpoint(data_dir: &std::path::Path, endpoint: String, envkey: String) -> Self {
        let path = data_dir.join("stats.json");
        let state = load_state(&path).unwrap_or_default();
        Self { path, endpoint, envkey_endpoint: envkey, state: Mutex::new(state) }
    }

    pub fn enabled(&self) -> bool {
        self.state.lock().map(|s| s.enabled).unwrap_or(false)
    }

    /// 开关：关 ⇒ 立即清空队列、重置退避，此后所有上报请求零外发。
    pub fn set_enabled(&self, enabled: bool) {
        if let Ok(mut s) = self.state.lock() {
            s.enabled = enabled;
            if !enabled {
                s.queue.clear();
                s.backoff_ms = 0;
                s.next_attempt_ms = 0;
            }
            save_state(&self.path, &s);
        }
    }

    pub fn anon_id(&self) -> String {
        self.state.lock().map(|s| s.anon_id.clone()).unwrap_or_default()
    }

    pub fn queue_len(&self) -> usize {
        self.state.lock().map(|s| s.queue.len()).unwrap_or(0)
    }

    /// 记录一次事件（白名单过滤 + 12h 最小间隔判定）。返回是否入队/待发。
    /// **不发网络**——网络统一走 flush 路径，保证逻辑可单测。
    pub fn record_event(&self, pairs: Vec<(String, String)>, now_ms: i64) -> bool {
        if !self.enabled() {
            return false; // 关闭态：零外发、零入队
        }
        let fields = sanitize_fields(&pairs);
        if fields.is_empty() {
            return false;
        }
        let mut s = match self.state.lock() {
            Ok(s) => s,
            Err(_) => return false,
        };
        if now_ms - s.last_report_ms < STATS_MIN_REPORT_MS && s.last_report_ms > 0 {
            return false; // 服务端 12h 去抖，客户端不白排队
        }
        s.queue.push_back((now_ms, fields));
        while s.queue.len() > STATS_QUEUE_CAP {
            s.queue.pop_front(); // 溢出丢最旧
        }
        save_state(&self.path, &s);
        true
    }

    /// 退避窗口是否已过（异步 flush 路径判据）。
    pub fn attempt_allowed(&self, now_ms: i64) -> bool {
        let s = match self.state.lock() { Ok(s) => s, Err(_) => return false };
        s.queue.is_empty() || now_ms >= s.next_attempt_ms
    }

    /// 取队首待发事件（不弹出；发送成功后调 [`Self::mark_sent`]）。
    pub fn next_pending(&self) -> Option<Vec<(String, String)>> {
        let s = match self.state.lock() { Ok(s) => s, Err(_) => return None };
        s.queue.front().cloned().map(|(_, f)| f)
    }

    /// 发送成功：弹队首 + 复位退避 + 记 last_report_ms。
    pub fn mark_sent(&self, now_ms: i64) {
        if let Ok(mut s) = self.state.lock() {
            s.queue.pop_front();
            s.last_report_ms = now_ms;
            s.backoff_ms = 0;
            s.next_attempt_ms = 0;
            save_state(&self.path, &s);
        }
    }

    /// 发送失败：保留队首 + 递增进退避。
    pub fn mark_failed(&self, now_ms: i64) {
        if let Ok(mut s) = self.state.lock() {
            // backoff_after(n)=base*2^(n-1)：由当前 backoff 反推 n 再 +1
            let n = if s.backoff_ms > 0 {
                (s.backoff_ms / STATS_BACKOFF_BASE_MS.max(1)).trailing_zeros() as i64 + 2
            } else {
                1
            };
            s.backoff_ms = backoff_after(n as u32);
            s.next_attempt_ms = now_ms + s.backoff_ms;
            save_state(&self.path, &s);
        }
    }

    /// 刷新队列：master_b64 经 envkey 获取后传入；sender 失败计入退避。
    /// 返回 (尝试条数, 成功条数)。任何错误只反映在返回值里，**不 panic 不外抛**。
    pub fn flush_with(&self, master_b64: &str, sender: &mut Sender, now_ms: i64) -> (usize, usize) {
        if !self.enabled() {
            return (0, 0);
        }
        let master_raw = match base64::engine::general_purpose::STANDARD.decode(master_b64.trim()) {
            Ok(v) => v,
            Err(_) => return (0, 0),
        };
        let mut s = match self.state.lock() {
            Ok(s) => s,
            Err(_) => return (0, 0),
        };
        if !s.queue.is_empty() && now_ms < s.next_attempt_ms {
            return (0, 0); // 退避窗口内不试
        }
        let mut failures_before = 0u32;
        if s.backoff_ms > 0 {
            failures_before = (s.backoff_ms / STATS_BACKOFF_BASE_MS.max(1)).trailing_zeros() + 1;
        }
        let attempts = s.queue.len();
        let mut sent = 0usize;
        while let Some((_, fields)) = s.queue.front().cloned() {
            let payload = build_payload(&s.anon_id, &fields);
            let env = match build_envelope(&master_raw, &payload, now_ms) {
                Ok(e) => e,
                Err(_) => break,
            };
            match sender(&self.endpoint, &env) {
                Ok(()) => {
                    s.queue.pop_front();
                    s.last_report_ms = now_ms;
                    s.backoff_ms = 0;
                    s.next_attempt_ms = 0;
                    sent += 1;
                }
                Err(_) => {
                    s.backoff_ms = backoff_after(failures_before + 1);
                    s.next_attempt_ms = now_ms + s.backoff_ms;
                    break;
                }
            }
        }
        save_state(&self.path, &s);
        (attempts, sent)
    }
}

/// 状态持久化：原子写（tmp + rename），损坏时按默认状态重建（fail-silent）。
fn load_state(path: &std::path::Path) -> Option<StatsState> {
    let text = std::fs::read_to_string(path).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    let mut st = StatsState::default();
    st.enabled = v["enabled"].as_bool().unwrap_or(STATS_DEFAULT_ENABLED);
    let id = v["anonId"].as_str().unwrap_or("");
    if (16..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_hexdigit()) {
        st.anon_id = id.to_string();
    }
    st.last_report_ms = v["lastReportMs"].as_i64().unwrap_or(0);
    st.backoff_ms = v["backoffMs"].as_i64().unwrap_or(0);
    st.next_attempt_ms = v["nextAttemptMs"].as_i64().unwrap_or(0);
    if let Some(arr) = v["queue"].as_array() {
        for it in arr {
            let at = it[0].as_i64().unwrap_or(0);
            let mut pairs = Vec::new();
            if let Some(obj) = it[1].as_object() {
                for (k, val) in obj {
                    if let Some(s) = val.as_str() {
                        pairs.push((k.clone(), s.to_string()));
                    }
                }
            }
            st.queue.push_back((at, pairs));
        }
    }
    Some(st)
}

fn save_state(path: &std::path::Path, st: &StatsState) {
    let q: Vec<Value> = st
        .queue
        .iter()
        .map(|(at, pairs)| {
            let mut m = Map::new();
            for (k, v) in pairs {
                m.insert(k.clone(), Value::String(v.clone()));
            }
            json!([at, Value::Object(m)])
        })
        .collect();
    let text = json!({
        "enabled": st.enabled,
        "anonId": st.anon_id,
        "lastReportMs": st.last_report_ms,
        "backoffMs": st.backoff_ms,
        "nextAttemptMs": st.next_attempt_ms,
        "queue": q,
    });
    let _ = std::fs::create_dir_all(path.parent().unwrap_or(std::path::Path::new(".")));
    let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
    if std::fs::write(&tmp, text.to_string()).is_ok() {
        let _ = std::fs::rename(&tmp, path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn master_b64() -> String {
        // 测试 master：与服务端无关的本地固定向量（32 字节 → base64）。
        base64::engine::general_purpose::STANDARD.encode([7u8; 32])
    }

    /// r-stats-①：信封自解密回环（AES-256-GCM + HMAC 链与 PHP fb_decrypt_envelope 同构）。
    #[test]
    fn envelope_roundtrip_self_decrypt() {
        let payload = build_payload(
            "0123456789abcdef0123456789abcdef",
            &[("软件版本".into(), "0.8.22".into())],
        );
        let m = base64::engine::general_purpose::STANDARD.decode(master_b64()).unwrap();
        let env = build_envelope(&m, &payload, 1_700_000_000_000).unwrap();
        let plain = decrypt_envelope_self(&m, &env).unwrap();
        assert!(plain.contains("\"kind\":\"stats\""));
        assert!(plain.contains("0.8.22"));
    }

    /// r-stats-②：信封 mac 篡改必须解密失败。
    #[test]
    fn envelope_tampered_mac_fails() {
        let payload = build_payload("0123456789abcdef0123456789abcdef", &[]);
        let m = base64::engine::general_purpose::STANDARD.decode(master_b64()).unwrap();
        let env = build_envelope(&m, &payload, 1).unwrap();
        let mut v: Value = serde_json::from_str(&env).unwrap();
        v["mac"] = Value::String("AAAA".into());
        assert!(decrypt_envelope_self(&m, &v.to_string()).is_err());
    }

    /// r-stats-③：字段白名单——非白名单键（含疑似账户/邮件字段）一律丢弃，值截断。
    #[test]
    fn sanitize_fields_whitelist_and_truncate() {
        let out = sanitize_fields(&[
            ("客户端类型".into(), "windows".into()),
            ("email".into(), "a@b.c".into()),   // 非白名单 ⇒ 丢
            ("邮件主题".into(), "secret".into()), // 非白名单 ⇒ 丢
            ("系统语言代码".into(), "zh-CN".into()),
            ("软件版本".into(), "x".repeat(300)), // 截断 160
        ]);
        assert_eq!(out.len(), 3);
        assert_eq!(out[0].0, "客户端类型");
        assert_eq!(out[2].1.chars().count(), 160);
    }

    /// r-stats-④：开关关闭 → 不入队、flush 零发送、且已排队内容被清空。
    #[test]
    fn disabled_switch_never_sends() {
        let dir = std::env::temp_dir().join(format!("jmail-stats-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let r = StatsReporter::new(&dir);
        r.set_enabled(false);
        assert!(!r.record_event(vec![("客户端类型".into(), "windows".into())], 1000));
        assert_eq!(r.queue_len(), 0);
        let mut sent = 0;
        let mut sender = |_: &str, _: &str| -> Result<(), String> { sent += 1; Ok(()) };
        let s: &mut Sender = &mut sender;
        let (att, ok) = r.flush_with(&master_b64(), s, 2000);
        assert_eq!((att, ok, sent), (0, 0, 0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// r-stats-⑤：正常上报一次成功 → 队列清空、退避复位；失败 → 退避递增且窗口内不再尝试。
    #[test]
    fn flush_success_and_backoff() {
        let dir = std::env::temp_dir().join(format!("jmail-stats-test2-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let r = StatsReporter::new(&dir);
        assert!(r.record_event(vec![("客户端类型".into(), "harmony".into())], 1000));
        let mut ok_sender = |_: &str, _: &str| -> Result<(), String> { Ok(()) };
        let s: &mut Sender = &mut ok_sender;
        let (att, ok) = r.flush_with(&master_b64(), s, 2000);
        assert_eq!((att, ok), (1, 1));
        assert_eq!(r.queue_len(), 0);
        // 失败路径
        assert!(r.record_event(vec![("客户端类型".into(), "android".into())], 1_000_000_000));
        let mut fail_sender = |_: &str, _: &str| -> Result<(), String> { Err("net down".into()) };
        let sf: &mut Sender = &mut fail_sender;
        let (att2, ok2) = r.flush_with(&master_b64(), sf, 1_000_100_000);
        assert_eq!((att2, ok2), (1, 0));
        assert_eq!(r.queue_len(), 1);
        let (att3, ok3) = r.flush_with(&master_b64(), s, 1_000_200_000); // 退避窗口内
        assert_eq!((att3, ok3), (0, 0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// r-stats-⑥：队列上限——溢出丢最旧；12h 最小间隔内重复事件不入队。
    #[test]
    fn queue_cap_and_dedup() {
        let dir = std::env::temp_dir().join(format!("jmail-stats-test3-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let r = StatsReporter::new(&dir);
        let mut base = 0i64;
        for i in 0..(STATS_QUEUE_CAP + 5) {
            base += STATS_MIN_REPORT_MS + 1;
            assert!(r.record_event(vec![("启动次数".into(), i.to_string())], base));
        }
        assert_eq!(r.queue_len(), STATS_QUEUE_CAP);
        // 12h 去抖：成功上报后 12h 内重复事件不入队
        let mut ok_sender = |_: &str, _: &str| -> Result<(), String> { Ok(()) };
        let s: &mut Sender = &mut ok_sender;
        let r2 = StatsReporter::new(&dir);
        assert!(r2.record_event(vec![("客户端类型".into(), "windows".into())], 10_000));
        let _ = r2.flush_with(&master_b64(), s, 10_001);
        assert!(!r2.record_event(vec![("客户端类型".into(), "windows".into())], 20_000));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// r-stats-⑦：退避序列封顶。
    #[test]
    fn backoff_caps() {
        assert_eq!(backoff_after(1), STATS_BACKOFF_BASE_MS);
        assert_eq!(backoff_after(2), STATS_BACKOFF_BASE_MS * 2);
        assert_eq!(backoff_after(10), STATS_BACKOFF_MAX_MS);
    }
}
