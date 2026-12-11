//! W10 R-20261204-007 真实库快照诊断与修复回归（实证诊断法，禁盲修）。
//!
//! fixture：`core/tests/fixtures/real-snapshot/`（YG 真实库快照三件套）
//! - **机密级**：零正文粘贴，全部断言使用模式匹配（CSS 特征/CJK/计数）；
//! - fixture 不存在时（CI / 其他环境）打印 SKIP 后静默通过；
//! - 诊断三问：①NamePool 邮件 body_text 存储形态（CSS 残留形态实证）
//!   ②投影自愈后零泄漏 ③get_message 基准 <50ms 保持。

use jmail_store::Store;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn fixture_dir() -> Option<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("tests")
        .join("fixtures")
        .join("real-snapshot");
    let db = dir.join("jmail.db");
    let secrets = dir.join("secrets.enc");
    if db.exists() && secrets.exists() {
        Some(dir)
    } else {
        None
    }
}

#[cfg(windows)]
fn unwrap_db_key(dir: &Path) -> String {
    use jmail_crypto::SecretsFile;
    use jmail_platform::dpapi::{DpapiProvider, WindowsDpapiProvider};
    let f = SecretsFile::load(&dir.join("secrets.enc")).expect("secrets.enc load");
    let provider = WindowsDpapiProvider::new();
    let key = provider.unprotect(&f.wrapped_db_key).expect("dpapi unprotect");
    hex::encode(&key)
}

#[cfg(not(windows))]
fn unwrap_db_key(_dir: &Path) -> String {
    panic!("真实库 fixture 仅在 Windows 本机（DPAPI）可解")
}

/// stage_copy：快照三件套 + secrets.enc → 一次性临时目录（原快照只读保留）。
fn stage_copy(dir: &Path, tag: &str) -> PathBuf {
    let tmp = std::env::temp_dir().join(format!(
        "jmail-w10-{}-{tag}-{}",
        std::process::id(),
        jmail_model::new_ulid()
    ));
    std::fs::create_dir_all(&tmp).expect("tmp dir");
    for name in ["jmail.db", "jmail.db-wal", "jmail.db-shm"] {
        let src = dir.join(name);
        if src.exists() {
            std::fs::copy(&src, tmp.join(name)).expect("copy snapshot file");
        }
    }
    std::fs::copy(dir.join("secrets.enc"), tmp.join("secrets.enc")).expect("copy secrets");
    tmp
}

/// CSS 残留特征（模式匹配，不硬编码正文）：既有 `<style>` 标签形态（A），
/// 也有无标签纯 CSS 文本形态（B：选择器{声明;} —— 分号收尾花括号块为 CSS 强特征，
/// 正文代码/JSON 不含 `;}` 收尾形态）。大小写不敏感。
fn looks_like_css_residue(text: &str) -> bool {
    let lower = text.to_lowercase();
    lower.contains("<style")
        || lower.contains("<script")
        || lower.contains(":root{")
        || lower.contains("color-scheme")
        || lower.contains("#f1f1f1")
        // 形态 B：`selector{prop:value;...}`（≥1 个分号收尾声明块）
        || lower.contains("{color:")
        || lower.contains("{margin:")
        || lower.contains("{background:")
        || lower.contains(";}")
}

/// NamePool 同构邮件定位与形态归类内联于诊断测试（subject LIKE + 模式判定）。

/// ① 诊断：NamePool 同构邮件 body_text 存储形态实证（SQL 三问）。
#[test]
#[cfg(windows)]
fn r007w10_snapshot_css_form_diagnosis() {
    let Some(dir) = fixture_dir() else {
        println!("SKIP: real-snapshot fixture 不存在（CI/非本机环境）");
        return;
    };
    let key_hex = unwrap_db_key(&dir);
    let tmp = stage_copy(&dir, "diag");
    let store = Store::open(&tmp.join("jmail.db"), &key_hex).expect("open staged snapshot");

    // 形态统计：全库 style/script 特征行（标签形态 vs 纯 CSS 文本形态）
    let (tagged, css_text, total_full): (i64, i64, i64) = {
        let conn = &store.conn;
        conn.query_row(
            "SELECT \
             COALESCE(sum(body_text LIKE '%<style%' collate nocase),0), \
             COALESCE(sum((body_text LIKE '%:root{%' collate nocase \
                OR body_text LIKE '%{color:%' collate nocase \
                OR body_text LIKE '%{background:%' collate nocase \
                OR body_text LIKE '%{margin:%' collate nocase) \
                AND body_text NOT LIKE '%<style%' collate nocase),0), \
             count(*) \
             FROM message WHERE orphaned = 0 AND fetch_state = 'full'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .expect("form stats")
    };
    println!(
        "[diag] 全库形态：带<style>标签={tagged} 无标签纯CSS文本={css_text} 全文行总数={total_full}"
    );

    // NamePool 同构（subject LIKE '%域名%' 或含营销特征）——逐封输出长度与形态判定，
    // 零正文粘贴（只输出长度/布尔/形态归类）。
    let mut hits = 0i64;
    let mut css_hits = 0i64;
    {
        let conn = &store.conn;
        let mut stmt = conn
            .prepare(
                "SELECT id, length(body_text), body_text FROM message \
                 WHERE orphaned = 0 AND fetch_state = 'full' \
                 AND (subject LIKE '%域名%' OR subject LIKE '%会员%' OR body_text LIKE '%:root{%' collate nocase) \
                 LIMIT 10",
            )
            .expect("diag prepare");
        let rows = stmt
            .query_map([], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?))
            })
            .expect("diag q");
        for r in rows.flatten() {
            let (id, len, body) = r;
            hits += 1;
            let css = looks_like_css_residue(&body);
            if css {
                css_hits += 1;
            }
            let head_class = if body.contains("<style") {
                "A(带标签)"
            } else if looks_like_css_residue(&body) {
                "B(纯CSS文本)"
            } else {
                "clean"
            };
            println!("[diag] id={id} len={len} 形态={head_class} css特征={css}");
        }
    }
    println!("[diag] NamePool 同构命中 {hits} 封，其中 CSS 残留 {css_hits} 封");
    if hits > 0 {
        assert!(css_hits >= 1, "实证预期：至少一封 NamePool 同构邮件存在 CSS 残留（形态实证）");
    }
    drop(store);
    let _ = std::fs::remove_dir_all(&tmp);
}

/// ② 修复回归：JmailCore get_message 投影自愈——快照库全量全文行投影后
/// CSS 特征零残留（模式断言）。
#[test]
#[cfg(windows)]
fn r007w10_snapshot_projection_heal_regression() {
    let Some(dir) = fixture_dir() else {
        println!("SKIP: real-snapshot fixture 不存在（CI/非本机环境）");
        return;
    };
    let key_hex = unwrap_db_key(&dir);
    let tmp = stage_copy(&dir, "heal");
    let db_path = tmp.join("jmail.db");

    let core = jmail_api::JmailCore::new(
        db_path.to_string_lossy().to_string(),
        tmp.to_string_lossy().to_string(),
        None,
    )
    .expect("core open");
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("rt");

    // 全量全文邮件逐封走 get_message（真实读取链路：store → 投影自愈 → 记录）
    let store = Store::open(&db_path, &key_hex).expect("reopen for ids");
    let ids: Vec<i64> = {
        let mut stmt = store
            .conn
            .prepare("SELECT id FROM message WHERE orphaned = 0 AND fetch_state = 'full' ORDER BY id")
            .expect("ids prepare");
        let rows = stmt.query_map([], |r| r.get(0)).expect("ids q");
        rows.flatten().collect()
    };
    drop(store);
    println!("[heal] 全文邮件总数={}", ids.len());

    let mut checked = 0usize;
    let mut leaked = Vec::new();
    for id in &ids {
        let rec = match rt.block_on(core.get_message(*id)) {
            Ok(r) => r,
            Err(_) => continue,
        };
        checked += 1;
        if looks_like_css_residue(&rec.body_text) {
            leaked.push(*id);
        }
        assert!(
            !rec.body_text.contains("NextPart"),
            "W7 契约保持：门面读取为解析后正文（id={id}）"
        );
    }
    println!(
        "[heal] 投影自愈后 CSS 残留 {}/{}（残留 id 样本 {:?}）",
        leaked.len(),
        checked,
        leaked.iter().take(5).collect::<Vec<_>>()
    );
    assert!(leaked.is_empty(), "投影自愈后全库零 CSS 残留（残留 {:?}）", leaked);

    drop(core);
    drop(rt);
    let _ = std::fs::remove_dir_all(&tmp);
}

/// ③ 基准保持：快照库单封 get_message <50ms（W7 验收延续，投影自愈零回退）。
#[test]
#[cfg(windows)]
fn r007w10_snapshot_get_message_under_50ms() {
    let Some(dir) = fixture_dir() else {
        println!("SKIP: real-snapshot fixture 不存在（CI/非本机环境）");
        return;
    };
    let key_hex = unwrap_db_key(&dir);
    let tmp = stage_copy(&dir, "bench");
    let db_path = tmp.join("jmail.db");

    let core = jmail_api::JmailCore::new(
        db_path.to_string_lossy().to_string(),
        tmp.to_string_lossy().to_string(),
        None,
    )
    .expect("core open");
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("rt");

    let store = Store::open(&db_path, &key_hex).expect("reopen for id");
    let (big_id, len): (i64, i64) = store
        .conn
        .query_row(
            "SELECT id, length(body_text) FROM message WHERE orphaned = 0 \
             ORDER BY length(body_text) DESC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .expect("largest body");
    drop(store);
    println!("[bench] 目标邮件 id={big_id} body len={len}");

    let mut samples: Vec<u128> = Vec::new();
    // 预热一次（不计入样本）：首调含 SQLite 冷读 + 净化链惰性初始化 + tokio 首次 block_on 的固定开销，
    // 与 R-007 要回归的「投影自愈后稳态读性能」无关；预热后采样才是该门的真实语义（2026-12-11 修正）。
    let tw = Instant::now();
    let _ = rt.block_on(core.get_message(big_id)).expect("warmup");
    println!("[bench] 预热（不计入）= {}ms", tw.elapsed().as_millis());
    for i in 0..5 {
        let t0 = Instant::now();
        let rec = rt.block_on(core.get_message(big_id)).expect("get_message");
        let ms = t0.elapsed().as_millis();
        samples.push(ms);
        println!("[bench#{i}] get_message = {ms}ms（body {}B）", rec.body_text.len());
    }
    let max = *samples.iter().max().unwrap();
    let avg = samples.iter().sum::<u128>() / samples.len() as u128;
    println!("[bench] max={max}ms avg={avg}ms 阈值=<50ms");
    assert!(max < 50, "真实库单封 get_message 必须 <50ms（实测 max={max}ms）");

    drop(core);
    drop(rt);
    let _ = std::fs::remove_dir_all(&tmp);
}
