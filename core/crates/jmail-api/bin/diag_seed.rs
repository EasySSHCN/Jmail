//! R-20261204-055：官网大图 demo 数据直灌工具（m1w20-screenshot 专项调用，Windows 专用）。
//!
//! 复用 vacuum bin 的 DPAPI 解 key 路径（w7_real_snapshot_test 同口径）：
//! SecretsFile::load(<data_dir>\secrets.enc) → WindowsDpapiProvider::unprotect(wrapped_db_key)
//! → hex key → Store::open → INSERT 虚构演示数据（实例必须处于关闭状态执行）。
//!
//! 数据内容（全部虚构，零真实信息）：
//! - account 1 行：demo@outlook.com / Demo（imap.example.com:993 tls，凭据引用 cred:demo-seed）
//! - identity 1 行：Demo User <demo@outlook.com>（默认发件身份）
//! - folder 5 行：INBOX / Drafts / Sent Messages / Deleted Messages / Junk（W12 默认五文件夹，is_protected=1）
//! - thread 6 + message 6：发件人 *@example.com，收件人 Demo User <demo@outlook.com>，
//!   正文均带「（虚构示例，非真实邮件）」标注；received_at 递增（最新在顶，首封已读便于选中阅读）。
//!
//! 幂等：写入前清空本工具数据域（message/thread/folder/identity/account + FTS 触发器随行）。
//! 用法：diag_seed <data_dir>（jmail.db 与 secrets.enc 必须同目录且实例已关闭）。

#[cfg(windows)]
fn run() -> i32 {
    use jmail_platform::dpapi::DpapiProvider;
    use rusqlite::params;

    let args: Vec<String> = std::env::args().collect();
    let Some(data_dir) = args.get(1) else {
        eprintln!("usage: diag_seed <data_dir>");
        return 2;
    };
    let dir = std::path::Path::new(data_dir);
    let db_path = dir.join("jmail.db");
    let secrets_path = dir.join("secrets.enc");
    if !db_path.exists() || !secrets_path.exists() {
        eprintln!(
            "jmail.db / secrets.enc 缺失（须在首启生成后的 Jmail data 根执行，实例须已关闭）: {}",
            dir.display()
        );
        return 2;
    }
    // DPAPI 解 db_key（仅本机同一 Windows 用户上下文有效）
    let f = match jmail_crypto::SecretsFile::load(&secrets_path) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("secrets.enc 读取失败: {e}");
            return 2;
        }
    };
    let provider = jmail_platform::dpapi::WindowsDpapiProvider::new();
    let key = match provider.unprotect(&f.wrapped_db_key) {
        Ok(k) => k,
        Err(e) => {
            eprintln!("DPAPI 解 db_key 失败: {e}");
            return 2;
        }
    };
    let key_hex = hex::encode(&key);
    let store = match jmail_store::Store::open(&db_path, &key_hex) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("打开库失败: {e}");
            return 2;
        }
    };
    let conn = &store.conn;

    // schema 现场探列（PRAGMA table_info）——列名以真实库为准，防编译期假设漂移
    for t in ["account", "identity", "folder", "thread", "message"] {
        let have: Vec<String> = {
            let mut stmt = match conn.prepare(&format!("PRAGMA table_info({t})")) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("PRAGMA table_info({t}) 失败: {e}");
                    return 2;
                }
            };
            let rows = match stmt.query_map([], |r| r.get::<_, String>(1)) {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("query_map({t}) 失败: {e}");
                    return 2;
                }
            };
            let mut cols = Vec::new();
            for r in rows {
                match r {
                    Ok(c) => cols.push(c),
                    Err(e) => {
                        eprintln!("row({t}) 失败: {e}");
                        return 2;
                    }
                }
            }
            cols
        };
        println!("table {t}: {} 列 [{}]", have.len(), have.join(","));
    }

    // 简版预分词（jieba 不可用时退化为 unicode61 友好形态：ASCII 词 + 中文 bigram）
    fn seed_tokens(parts: &[&str]) -> String {
        let joined = parts.join(" ");
        let lower = joined.to_lowercase();
        let chars: Vec<char> = lower.chars().collect();
        let mut out: Vec<String> = Vec::new();
        let mut ascii_buf = String::new();
        let flush = |buf: &mut String, out: &mut Vec<String>| {
            if !buf.is_empty() {
                out.push(buf.clone());
                buf.clear();
            }
        };
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            if c.is_ascii_alphanumeric() {
                ascii_buf.push(c);
            } else {
                flush(&mut ascii_buf, &mut out);
                if !c.is_ascii_whitespace() && c.to_string().len() >= 3 {
                    // 非 ASCII（CJK 等）两字 bigram
                    if i + 1 < chars.len() {
                        out.push(format!("{}{}", c, chars[i + 1]));
                    }
                }
            }
            i += 1;
        }
        flush(&mut ascii_buf, &mut out);
        out.join(" ")
    }

    let now_ms = jmail_model::now_epoch_ms();
    let min: i64 = 60_000;
    let hour: i64 = 60 * min;
    let day: i64 = 24 * hour;

    // ── 清理本工具数据域（幂等重灌）─────────────────────────
    // W38 扩展：应用运行期会写 attachment/sync_op/outbox 等引用行（点击已读写
    // sync_op 等），按 FK 依赖序先清引用表再清主表，否则 DELETE FROM message
    // 触发 FOREIGN KEY constraint failed（v0.1.5 库实测）。
    if let Err(e) = conn.execute_batch(
        "DELETE FROM attachment; DELETE FROM message_label; DELETE FROM label; \
         DELETE FROM sync_op; DELETE FROM outbox; DELETE FROM draft; \
         DELETE FROM device; DELETE FROM contact; \
         DELETE FROM message; DELETE FROM thread; DELETE FROM folder; DELETE FROM identity; DELETE FROM account;",
    ) {
        eprintln!("清理旧数据失败: {e}");
        return 2;
    }

    // ── account ────────────────────────────────────────────
    if let Err(e) = conn.execute(
        "INSERT INTO account(id, uuid, provider, auth_type, email, display_name, color, \
          oauth_provider, oauth_subject, imap_host, imap_port, imap_security, \
          smtp_host, smtp_port, smtp_security, cred_ref, sync_window_days, is_enabled, \
          last_sync_at, extra) \
         VALUES (1, '01JDEMOSEED0000000000000001', 'imap', 'password', 'demo@outlook.com', 'Demo', \
          '#EF5350', NULL, NULL, 'imap.example.com', 993, 'tls', \
          'smtp.example.com', 465, 'tls', 'cred:demo-seed', 90, 1, ?1, '{}')",
        params![now_ms],
    ) {
        eprintln!("INSERT account 失败: {e}");
        return 2;
    }

    // ── identity（默认发件身份，add_account 同款写入）──────────
    if let Err(e) = conn.execute(
        "INSERT INTO identity(id, account_id, email, display_name, reply_to, \
          signature_html, signature_text, is_default) \
         VALUES (1, 1, 'demo@outlook.com', 'Demo User', NULL, NULL, \
          '—— Demo User（虚构示例）', 1)",
        [],
    ) {
        eprintln!("INSERT identity 失败: {e}");
        return 2;
    }

    // ── folder（W12 默认五文件夹，is_protected=1）─────────────
    let folders = [
        (1, "INBOX", "INBOX", Some("inbox"), 0),
        (2, "Drafts", "Drafts", Some("drafts"), 1),
        (3, "Sent Messages", "Sent Messages", Some("sent"), 2),
        (4, "Deleted Messages", "Deleted Messages", Some("trash"), 3),
        (5, "Junk", "Junk", Some("junk"), 4),
    ];
    for (id, remote, display, special, order) in folders {
        if let Err(e) = conn.execute(
            "INSERT INTO folder(id, account_id, remote_name, display_name, special_use, \
              uidvalidity, last_uid, highest_modseq, sync_state, is_synced, sort_order, \
              parent_id, is_protected) \
             VALUES (?1, 1, ?2, ?3, ?4, 1733385600, 6, 6, '{}', 1, ?5, NULL, 1)",
            params![id, remote, display, special, order],
        ) {
            eprintln!("INSERT folder({remote}) 失败: {e}");
            return 2;
        }
    }

    // ── thread + message（6 封虚构邮件，received_at 递增最新在顶）──
    let mails: [(i64, &str, &str, &str, &str, i64, i64); 6] = [
        (
            1, "欢迎使用 Jmail——快速上手指南", "Jmail 团队 <team@example.com>",
            "你好，Demo User！欢迎使用 Jmail。三步上手：1) 添加你的第一个邮箱账户；2) 点击左栏文件夹浏览邮件；3) 试试顶栏搜索与快捷键。更多技巧见官网文档中心。（虚构示例，非真实邮件）",
            "team@example.com", now_ms - 8 * min, 1, // 已读（选中展示）
        ),
        (
            2, "产品周报：三端同步优化与搜索提速", "产品组 <product@example.com>",
            "本周进展：Windows/Android/鸿蒙三端同步链路平均提速 32%；全文搜索命中耗时下降至 80ms 内；会话列表滚动帧率优化完成。下周计划：过滤规则编辑器内测。（虚构示例，非真实邮件）",
            "product@example.com", now_ms - 3 * hour, 0,
        ),
        (
            3, "会议邀请：VIP 会员方案评审", "日历助手 <calendar@example.com>",
            "邀请你参加「VIP 会员方案评审」视频会议，时间：本周四 15:00-16:00，议题：会员权益分级、定价占位与开通流程。请会前查阅方案文档并准备反馈。（虚构示例，非真实邮件）",
            "calendar@example.com", now_ms - 26 * hour, 0,
        ),
        (
            4, "产品更新通知：LOGO 双形态与暗色主题上线", "设计组 <design@example.com>",
            "新版本已发布：LOGO 双形态（浅色红板/暗色白板）随主题自动切换；暗色主题全面覆盖三栏布局与阅读窗，纯文本正文在暗色下清晰可读。立即体验「设置 → 主题」切换。（虚构示例，非真实邮件）",
            "design@example.com", now_ms - 2 * day, 1,
        ),
        (
            5, "文档中心更新：授权码向导与快捷键预设", "文档中心 <docs@example.com>",
            "文档中心本周更新：主流邮箱授权码开通向导（QQ/163/126/Gmail 分步图解）；默认快捷键预设表（切换文件夹/搜索/撰写/回复全收录）。欢迎查阅并提出建议。（虚构示例，非真实邮件）",
            "docs@example.com", now_ms - 3 * day, 1,
        ),
        (
            6, "安全公告：自更新三重校验机制说明", "安全团队 <security@example.com>",
            "安全公告：Jmail 自更新通道启用三重校验——HTTPS 固定证书 + 更新包 SHA-256 摘要比对 + 签名验证；本地数据库全程 SQLCipher 加密，密钥经系统凭据保护。请保持版本最新。（虚构示例，非真实邮件）",
            "security@example.com", now_ms - 5 * day, 1,
        ),
    ];

    let mut inserted = 0usize;
    for (i, (_, subject, from_text, body, from_addr, received_at, flags)) in mails.iter().enumerate() {
        let mid = i as i64 + 1;
        let tid = mid; // 1 会话 = 1 邮件
        let uuid = jmail_model::new_ulid();
        let message_id = format!("<seed-{mid}.demo@example.com>");
        let recipients = "Demo User <demo@outlook.com>";
        let snippet: String = body.chars().take(64).collect();
        let tokens = seed_tokens(&[subject, from_text, recipients, body]);
        let size = body.len() as i64 + 512;

        if let Err(e) = conn.execute(
            "INSERT INTO thread(id, account_id, root_message_id, norm_subject, participants_hash, \
              first_at, last_at, message_count, unread_count, is_muted, is_pinned) \
             VALUES (?1, 1, ?2, ?3, NULL, ?4, ?4, 1, ?5, 0, 0)",
            params![tid, mid, subject, received_at, 1 - flags],
        ) {
            eprintln!("INSERT thread({subject}) 失败: {e}");
            return 2;
        }
        if let Err(e) = conn.execute(
            "INSERT INTO message(id, uuid, account_id, folder_id, uid, uidvalidity, modseq, \
              message_id, in_reply_to, refs, subject, from_text, recipients, body_text, \
              snippet_text, fts_tokens, from_json, to_json, cc_json, bcc_json, reply_to_json, \
              sent_at, received_at, size, flags, has_attachments, body_html_ref, raw_ref, \
              thread_id, fetch_state, risk_flags, auth_results, flags_changed_at, orphaned, \
              created_at, updated_at) \
             VALUES (?1, ?2, 1, 1, ?3, 1733385600, ?3, ?4, NULL, NULL, ?5, ?6, ?7, ?8, ?9, ?10, \
              NULL, NULL, NULL, NULL, NULL, ?11, ?11, ?12, ?13, 0, NULL, NULL, ?14, 'full', 0, \
              NULL, NULL, 0, ?15, ?15)",
            params![
                mid,
                uuid,
                mid,               // uid
                message_id,
                subject,
                from_text,
                recipients,
                body,
                snippet,
                tokens,
                received_at,       // sent_at = received_at
                size,
                flags,
                tid,
                now_ms
            ],
        ) {
            eprintln!("INSERT message({subject}) 失败: {e}");
            return 2;
        }
        let _ = from_addr;
        inserted += 1;
    }

    // ── 验证计数 ───────────────────────────────────────────
    let count = |t: &str| -> i64 {
        conn.query_row(&format!("SELECT count(*) FROM {t}"), [], |r| r.get(0))
            .unwrap_or(-1)
    };
    let unread: i64 = conn
        .query_row("SELECT COALESCE(SUM(unread_count),0) FROM thread", [], |r| r.get(0))
        .unwrap_or(-1);
    let latest: Option<String> = conn
        .query_row(
            "SELECT m.subject FROM thread t LEFT JOIN message m ON m.thread_id = t.id \
              ORDER BY t.last_at DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .ok();
    println!(
        "{}",
        serde_json::json!({
            "ok": true,
            "counts": {
                "account": count("account"),
                "identity": count("identity"),
                "folder": count("folder"),
                "thread": count("thread"),
                "message": count("message"),
                "unread": unread
            },
            "latest_subject": latest,
            "inserted_messages": inserted
        })
    );
    drop(store);
    0
}

#[cfg(not(windows))]
fn run() -> i32 {
    eprintln!("diag_seed 仅 Windows（DPAPI 解 db_key）");
    2
}

fn main() {
    std::process::exit(run());
}
