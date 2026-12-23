//! W23 demo 富样本补造工具（R-20261204-075 demo 数据补造；diag_seed 同构直灌口径）。
//!
//! 在既有 demo 数据（diag_seed 6 封）之上**追加** 4 封富样本邮件（幂等：重跑先清
//! 本工具数据域 id>6 再灌），供 m1-w22 SKIP 项与 m1-w23 修复版复测：
//! - #7 含附件邮件：真实 JPEG blob（0630_1.jpg）+ attachment 行 + has_attachments=1
//!   （I1/I2/I3 附件三测 + H3 附件名搜索）
//! - #8 含链接邮件：正文 3 个 http(s) 链接（get_message links 投影即出）
//! - #9 纯文本邮件：无 HTML 变体（G2/G5 三态首态样本）
//! - #10 HTML 邮件：body_html_ref 落净化前 HTML blob（G5 htmlOffer/确认框/HTML
//!   视图三态可测——demo 原无任何 HTML 变体，safeHtml 恒 null 是 W22 G5 误判根因）
//!
//! 用法：demo_seed_w23 <data_dir> <jpg_path>（jmail.db 与 secrets.enc 同目录且实例关闭）
//! 仅 Windows（DPAPI 解 db_key）；数据全部虚构，零真实信息。

#[cfg(windows)]
fn run() -> i32 {
    use jmail_platform::dpapi::DpapiProvider;
    use rusqlite::params;
    use sha2::Digest;

    let args: Vec<String> = std::env::args().collect();
    let (Some(data_dir), Some(jpg_path)) = (args.get(1), args.get(2)) else {
        eprintln!("usage: demo_seed_w23 <data_dir> <jpg_path>");
        return 2;
    };
    let dir = std::path::Path::new(data_dir);
    let db_path = dir.join("jmail.db");
    let secrets_path = dir.join("secrets.enc");
    if !db_path.exists() || !secrets_path.exists() {
        eprintln!("jmail.db / secrets.enc 缺失（须在首启生成后的 data 根执行，实例已关闭）: {}", dir.display());
        return 2;
    }
    let jpg = match std::fs::read(jpg_path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("读 JPEG 失败 {jpg_path}: {e}");
            return 2;
        }
    };
    if jpg.len() < 64 || jpg[0] != 0xFF || jpg[1] != 0xD8 {
        eprintln!("JPEG 校验失败（非 SOI 头）");
        return 2;
    }

    // DPAPI 解 db_key（与本机同一 Windows 用户上下文有效；diag_seed 同款）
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

    // blob KEK = db_key 域分离派生（jmail-api blob_kek_from_db_key 同式）
    let blob_kek: [u8; 32] = sha2::Sha256::new()
        .chain_update(&key)
        .chain_update(b"jmail-blob-v1")
        .finalize()
        .into();
    let blob = jmail_store::BlobStore::new(dir.join("blobs"), blob_kek);

    let now_ms = jmail_model::now_epoch_ms();
    let min: i64 = 60_000;
    let hour: i64 = 60 * min;

    // 幂等：清本工具数据域（id>6；FTS 外部内容表随 message DELETE 触发器清理）
    if let Err(e) = conn.execute_batch(
        "DELETE FROM attachment WHERE message_id > 6; \
         DELETE FROM message WHERE id > 6; \
         DELETE FROM thread WHERE id > 6;",
    ) {
        eprintln!("清理旧富样本失败: {e}");
        return 2;
    }

    // JPEG blob（附件落盘/下载走 blob 直读）
    let jpg_ref = match blob.write(1, &jpg) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("JPEG blob 写入失败: {e}");
            return 2;
        }
    };

    // HTML 变体 blob（净化前源文；壳侧 get_message 经 ammonia 白名单净化后出 safe_html）
    let html = "<div style=\"font-family:'Segoe UI','Microsoft YaHei',sans-serif\"> \
      <h2 style=\"color:#C62828\">HTML 版式通知（虚构示例）</h2> \
      <p>这是一封<b>含 HTML 版式</b>的示例邮件，用于验证阅读窗三态：默认纯文本 → 显示 HTML 确认框 → 净化 HTML 视图。</p> \
      <ul><li>净化视图仅保留白名单标签与样式</li><li>远程图片默认阻断（jmail-img:// 代理）</li><li>外链点击一律确认后经系统浏览器打开</li></ul> \
      <p style=\"color:#6b7280\">（虚构示例，非真实邮件）</p></div>"
        .to_string();
    let html_ref = match blob.write(1, html.as_bytes()) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("HTML blob 写入失败: {e}");
            return 2;
        }
    };

    struct Mail {
        id: i64,
        subject: &'static str,
        from_text: &'static str,
        body: String,
        received_at: i64,
        flags: i64,
        has_att: bool,
        html_ref: Option<String>,
    }
    let mails = vec![
        Mail {
            id: 7,
            subject: "设计交付：0630 活动页视觉稿（含附件）",
            from_text: "设计组 <design@example.com>",
            body: "设计组交付 0630 大促活动页视觉稿，详见附件 0630_1.jpg（首屏主视觉 + 优惠券位布局）。请运营侧确认文案占位后回复确认版本。（虚构示例，非真实邮件）".to_string(),
            received_at: now_ms - 2 * hour,
            flags: 0,
            has_att: true,
            html_ref: None,
        },
        Mail {
            id: 8,
            subject: "资源汇总：文档中心与下载入口（含链接）",
            from_text: "文档中心 <docs@example.com>",
            body: "本期资源汇总：\n1) 上手指南 https://jmail.cn/docs/getting-started\n2) 客户端下载 https://jmail.cn/download\n3) 更新日志 https://jmail.cn/release-notes\n点击链接前会弹出确认框（反钓鱼口径），确认后经系统浏览器打开。（虚构示例，非真实邮件）".to_string(),
            received_at: now_ms - 5 * hour,
            flags: 0,
            has_att: false,
            html_ref: None,
        },
        Mail {
            id: 9,
            subject: "纯文本信件：开发周记（无 HTML 版式）",
            from_text: "工程组 <eng@example.com>",
            body: "本周开发周记（纯文本样本）：splash 渲染链路修复完成；文件夹新建离线口径落地（ADR v0.1o 草案）；列表删除视图语义补全。下周进入修复版自测。（虚构示例，非真实邮件）".to_string(),
            received_at: now_ms - 9 * hour,
            flags: 0,
            has_att: false,
            html_ref: None,
        },
        Mail {
            id: 10,
            subject: "HTML 版式通知：阅读窗三态验证样本",
            from_text: "产品组 <product@example.com>",
            body: "（本邮件含 HTML 版式，纯文本为降级兜底；用于验证默认纯文本 → 显示 HTML 确认框 → 净化 HTML 视图三态链路。虚构示例，非真实邮件）".to_string(),
            received_at: now_ms - 30 * min,
            flags: 0,
            has_att: false,
            html_ref: Some(html_ref),
        },
    ];

    let mut inserted = 0usize;
    // W14 R-095：账号骨架（id=1）幂等补齐——FK 前置（原版依赖实例已有账号）
    if let Err(e) = conn.execute(
        "INSERT OR IGNORE INTO account(id, uuid, provider, auth_type, email, display_name, imap_host, imap_port, imap_security, smtp_host, smtp_port, smtp_security, cred_ref, sync_window_days, is_enabled) \
         VALUES (1, 'demo-account-uuid-1', 'imap', 'password', 'demo@outlook.com', 'Demo User', 'imap.demo.invalid', 993, 'ssl', 'smtp.demo.invalid', 465, 'ssl', 'cred:demo-account-uuid-1', 90, 1)",
        [],
    ) {
        eprintln!("INSERT account skeleton failed: {e}");
        return 2;
    }
    // W14 R-095：文件夹骨架（id=1，INBOX）幂等补齐——message.folder_id FK 前置
    if let Err(e) = conn.execute(
        "INSERT OR IGNORE INTO folder(id, account_id, remote_name, display_name, uidvalidity, last_uid, highest_modseq, is_synced, special_use) \
         VALUES (1, 1, 'INBOX', '收件箱', 1, 0, 0, 1, 'inbox')",
        [],
    ) {
        eprintln!("INSERT folder skeleton ignored/failed: {e}");
    }
    for m in &mails {
        let mid = m.id;
        let tid = m.id; // 1 会话 = 1 邮件
        let uuid = jmail_model::new_ulid();
        let message_id = format!("<seedw23-{mid}.demo@example.com>");
        let recipients = "Demo User <demo@outlook.com>";
        let snippet: String = m.body.chars().take(64).collect();
        let tokens = jmail_store::build_fts_tokens(&[m.subject, m.from_text, recipients, m.body.as_str()]);
        let att_size: i64 = if m.has_att { jpg.len() as i64 } else { 0 };
        let size = m.body.len() as i64 + 512 + att_size;

        if let Err(e) = conn.execute(
            "INSERT INTO thread(id, account_id, root_message_id, norm_subject, participants_hash, \
              first_at, last_at, message_count, unread_count, is_muted, is_pinned) \
             VALUES (?1, 1, ?2, ?3, NULL, ?4, ?4, 1, ?5, 0, 0)",
            params![tid, mid, m.subject, m.received_at, 1 - m.flags],
        ) {
            eprintln!("INSERT thread({}) 失败: {e}", m.subject);
            return 2;
        }
        let hr = m.html_ref.as_deref();
        if let Err(e) = conn.execute(
            "INSERT INTO message(id, uuid, account_id, folder_id, uid, uidvalidity, modseq, \
              message_id, in_reply_to, refs, subject, from_text, recipients, body_text, \
              snippet_text, fts_tokens, from_json, to_json, cc_json, bcc_json, reply_to_json, \
              sent_at, received_at, size, flags, has_attachments, body_html_ref, raw_ref, \
              thread_id, fetch_state, risk_flags, auth_results, flags_changed_at, orphaned, \
              created_at, updated_at) \
             VALUES (?1, ?2, 1, 1, ?3, 1733385600, ?3, ?4, NULL, NULL, ?5, ?6, ?7, ?8, ?9, ?10, \
              NULL, NULL, NULL, NULL, NULL, ?11, ?11, ?12, ?13, ?14, ?15, NULL, ?16, 'full', 0, \
              NULL, NULL, 0, ?17, ?17)",
            params![
                mid,
                uuid,
                mid,             // uid
                message_id,
                m.subject,
                m.from_text,
                recipients,
                m.body,
                snippet,
                tokens,
                m.received_at,   // sent_at = received_at
                size,
                m.flags,
                m.has_att as i64,
                hr,
                tid,
                now_ms
            ],
        ) {
            eprintln!("INSERT message({}) 失败: {e}", m.subject);
            return 2;
        }
        if m.has_att {
            if let Err(e) = conn.execute(
                "INSERT INTO attachment(message_id, filename, mime_type, size, content_id, \
                  is_inline, blob_ref, part_path, cte) \
                 VALUES (?1, '0630_1.jpg', 'image/jpeg', ?2, NULL, 0, ?3, '1', 'base64')",
                params![mid, jpg.len() as i64, jpg_ref],
            ) {
                eprintln!("INSERT attachment 失败: {e}");
                return 2;
            }
        }
        inserted += 1;
    }

    // 验证计数
    let count = |t: &str| -> i64 {
        conn.query_row(&format!("SELECT count(*) FROM {t}"), [], |r| r.get(0)).unwrap_or(-1)
    };
    let att_n: i64 = conn
        .query_row("SELECT count(*) FROM attachment", [], |r| r.get(0))
        .unwrap_or(-1);
    let html_n: i64 = conn
        .query_row("SELECT count(*) FROM message WHERE body_html_ref IS NOT NULL", [], |r| r.get(0))
        .unwrap_or(-1);
    println!(
        "{}",
        serde_json::json!({
            "ok": true,
            "inserted": inserted,
            "counts": {
                "thread": count("thread"),
                "message": count("message"),
                "attachment": att_n,
                "html_ref_messages": html_n
            },
            "jpg_blob_ref": jpg_ref,
            "jpg_bytes": jpg.len()
        })
    );
    drop(store);
    0
}

#[cfg(not(windows))]
fn run() -> i32 {
    eprintln!("demo_seed_w23 仅 Windows（DPAPI 解 db_key）");
    2
}

fn main() {
    std::process::exit(run());
}
