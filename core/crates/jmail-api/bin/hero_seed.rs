//! 官网首页 hero 动图 demo 数据直灌工具（2026-12-18 hero-redesign 专项）。
//!
//! 与 diag_seed 同口径（DPAPI 解 db_key → Store::open → INSERT 虚构数据），
//! 但数据覆盖多个文件夹（收件箱 / 已发送 / 草稿箱 / 已删除 / 垃圾邮件 + 3 个
//! 自定义夹），供 hero 动图演示「切换文件夹 → 点开邮件 → 显示正文」。
//!
//! 全部内容虚构：账户 demo@example.com、发件人 *@example.com / *.example.net /
//! *.example.org（RFC 2606 保留域），正文无任何真实邮箱、真实邮件或凭据。
//! 幂等：先按 FK 依赖序清空业务表再灌。
//!
//! 用法：hero_seed <data_dir>（jmail.db 与 secrets.enc 必须同目录且实例已关闭）。

#[cfg(windows)]
fn run() -> i32 {
    use jmail_platform::dpapi::DpapiProvider;
    use rusqlite::params;

    let args: Vec<String> = std::env::args().collect();
    let Some(data_dir) = args.get(1) else {
        eprintln!("usage: hero_seed <data_dir>");
        return 2;
    };
    let dir = std::path::Path::new(data_dir);
    let db_path = dir.join("jmail.db");
    let secrets_path = dir.join("secrets.enc");
    if !db_path.exists() || !secrets_path.exists() {
        eprintln!("jmail.db / secrets.enc 缺失（须在首启生成后的 data 根执行，实例已关闭）: {}", dir.display());
        return 2;
    }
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

    // ── 清空业务表（FK 依赖序）──────────────────────────────
    if let Err(e) = conn.execute_batch(
        "DELETE FROM attachment; DELETE FROM message_label; DELETE FROM label; \
         DELETE FROM sync_op; DELETE FROM outbox; DELETE FROM draft; \
         DELETE FROM device; DELETE FROM contact; DELETE FROM pgp_key; \
         DELETE FROM message; DELETE FROM thread; DELETE FROM folder; DELETE FROM identity; DELETE FROM account;",
    ) {
        eprintln!("清理旧数据失败: {e}");
        return 2;
    }

    // ── account（单账户：demo@example.com；display_name 留空 → 界面显示邮箱）──
    if let Err(e) = conn.execute(
        "INSERT INTO account(id, uuid, provider, auth_type, email, display_name, color, \
          oauth_provider, oauth_subject, imap_host, imap_port, imap_security, \
          smtp_host, smtp_port, smtp_security, cred_ref, sync_window_days, is_enabled, \
          last_sync_at, extra) \
         VALUES (1, '01JHEROSEED000000000000001', 'imap', 'password', 'demo@example.com', NULL, \
          '#EF5350', NULL, NULL, 'imap.example.com', 993, 'tls', \
          'smtp.example.com', 465, 'tls', 'cred:hero-demo', 90, 1, ?1, '{}')",
        params![now_ms],
    ) {
        eprintln!("INSERT account 失败: {e}");
        return 2;
    }

    if let Err(e) = conn.execute(
        "INSERT INTO identity(id, account_id, email, display_name, reply_to, \
          signature_html, signature_text, is_default) \
         VALUES (1, 1, 'demo@example.com', 'Demo User', NULL, NULL, NULL, 1)",
        [],
    ) {
        eprintln!("INSERT identity 失败: {e}");
        return 2;
    }

    // ── folder（5 个标准夹 + 3 个自定义夹）──────────────────
    // (id, remote_name, display_name, special_use, sort_order, last_uid)
    let folders: &[(i64, &str, &str, Option<&str>, i64, i64)] = &[
        (1, "INBOX", "INBOX", Some("inbox"), 0, 8),
        (2, "Drafts", "Drafts", Some("drafts"), 1, 12),
        (3, "Sent Messages", "Sent Messages", Some("sent"), 2, 11),
        (4, "Deleted Messages", "Deleted Messages", Some("trash"), 3, 13),
        (5, "Junk", "Junk", Some("junk"), 4, 14),
        (6, "项目协作", "项目协作", None, 5, 16),
        (7, "账单与发票", "账单与发票", None, 6, 17),
        (8, "订阅资讯", "订阅资讯", None, 7, 19),
    ];
    for (id, remote, display, special, order, last_uid) in folders {
        let protected = if special.is_some() { 1 } else { 0 };
        if let Err(e) = conn.execute(
            "INSERT INTO folder(id, account_id, remote_name, display_name, special_use, \
              uidvalidity, last_uid, highest_modseq, sync_state, is_synced, sort_order, \
              parent_id, is_protected, delimiter, is_selectable, is_noinferiors) \
             VALUES (?1, 1, ?2, ?3, ?4, 1733385600, ?5, 0, '{}', 1, ?6, NULL, ?7, '/', 1, 0)",
            params![id, remote, display, special, last_uid, order, protected],
        ) {
            eprintln!("INSERT folder({remote}) 失败: {e}");
            return 2;
        }
    }

    struct Mail {
        id: i64,
        folder_id: i64,
        subject: &'static str,
        from_text: &'static str,
        recipients: &'static str,
        body: &'static str,
        ago_ms: i64,
        flags: i64,
        att: Option<(&'static str, &'static str, i64)>,
    }

    let mails: Vec<Mail> = vec![
        // ── 收件箱（folder 1）──────────────────────────────
        Mail {
            id: 1, folder_id: 1,
            subject: "欢迎使用 Jmail——快速上手指南",
            from_text: "Jmail 团队 <team@example.com>",
            recipients: "Demo User <demo@example.com>",
            body: "你好，Demo！\n\n欢迎使用 Jmail。三步快速上手：\n1. 在左栏切换账户与文件夹，收件箱、已发送、草稿一目了然；\n2. 在中间列表选择邮件，右侧即可阅读正文；\n3. 顶栏搜索支持全文检索，Ctrl+K 呼出命令面板。\n\n多账户聚合 · 本地优先 · 绿色免安装。\n邮件保存在你自己的电脑里。\n\n—— Jmail 团队\n（本邮件为演示示例，内容为虚构）",
            ago_ms: 12 * min, flags: 1, att: None,
        },
        Mail {
            id: 2, folder_id: 1,
            subject: "产品周报：三端同步优化与搜索提速",
            from_text: "产品组 <product@example.com>",
            recipients: "Demo User <demo@example.com>",
            body: "本周进展\n· Windows / Android / 鸿蒙三端同步链路平均提速 32%\n· 全文搜索命中耗时降至 80ms 以内\n· 会话列表滚动帧率优化完成\n\n下周计划\n· 过滤规则编辑器开启内测\n· 附件按需下载支持断点续传\n\n感谢各位的反馈，欢迎继续在反馈区留言。\n—— 产品组",
            ago_ms: 3 * hour, flags: 0, att: None,
        },
        Mail {
            id: 3, folder_id: 1,
            subject: "会议邀请：VIP 会员方案评审",
            from_text: "日历助手 <calendar@example.com>",
            recipients: "Demo User <demo@example.com>",
            body: "邀请你参加「VIP 会员方案评审」视频会议。\n\n时间：本周四 15:00 – 16:00\n议题：会员权益分级、定价占位与开通流程\n\n请会前查阅方案文档并准备反馈。如时间冲突，请直接回复本邮件调整。\n—— 日历助手",
            ago_ms: 26 * hour, flags: 0, att: None,
        },
        Mail {
            id: 4, folder_id: 1,
            subject: "设计交付：活动页视觉稿（含附件）",
            from_text: "设计组 <design@example.com>",
            recipients: "Demo User <demo@example.com>",
            body: "设计组交付活动页视觉稿，详见附件《活动页视觉稿-v3.pdf》。\n\n· 首屏主视觉：已按上周评审意见调整留白与标题字重\n· 优惠券位：展示三个档位，移动端自动折行\n· 暗色版本：同步输出颜色变量\n\n请运营侧确认文案占位后回复确认版本。\n—— 设计组",
            ago_ms: 2 * day + 1 * hour, flags: 0,
            att: Some(("活动页视觉稿-v3.pdf", "application/pdf", 284_000)),
        },
        Mail {
            id: 5, folder_id: 1,
            subject: "本周产品更新：暗色主题全面覆盖",
            from_text: "设计组 <design@example.com>",
            recipients: "Demo User <demo@example.com>",
            body: "新版本已发布：\n\n· 暗色主题全面覆盖三栏布局与阅读窗，正文清晰可读\n· LOGO 双形态随主题自动切换\n· 设置中可随时切换浅色 / 深色\n\n立即体验「设置 → 主题」。\n—— 设计组",
            ago_ms: 2 * day + 4 * hour, flags: 1, att: None,
        },
        Mail {
            id: 6, folder_id: 1,
            subject: "文档中心更新：快捷键与邮箱授权码向导",
            from_text: "文档中心 <docs@example.com>",
            recipients: "Demo User <demo@example.com>",
            body: "文档中心本周更新：\n\n· 主流邮箱授权码开通向导（QQ / 163 / 126 / Gmail 分步图解）\n· 默认快捷键预设表（切换文件夹 / 搜索 / 撰写 / 回复全收录）\n· 常见问题：收信慢、附件打不开、迁移旧数据\n\n欢迎查阅并提出建议。\n—— 文档中心",
            ago_ms: 3 * day, flags: 1, att: None,
        },
        Mail {
            id: 7, folder_id: 1,
            subject: "安全公告：自更新三重校验机制说明",
            from_text: "安全团队 <security@example.com>",
            recipients: "Demo User <demo@example.com>",
            body: "安全公告：Jmail 自更新通道启用三重校验——HTTPS 固定证书 + 更新包 SHA-256 摘要比对 + 签名验证；本地数据库全程加密，密钥由系统凭据保护。请保持版本最新。\n—— 安全团队",
            ago_ms: 5 * day, flags: 1, att: None,
        },
        Mail {
            id: 8, folder_id: 1,
            subject: "十月账单与发票已就绪",
            from_text: "财务助手 <billing@example.com>",
            recipients: "Demo User <demo@example.com>",
            body: "十月账单与发票已就绪。\n\n本期服务费：￥ 128.00\n开票状态：已开具电子发票（演示数据）。\n\n如信息有误，请于本月 25 日前回复本邮件更正。\n—— 财务助手",
            ago_ms: 6 * day, flags: 1, att: None,
        },
        // ── 已发送（folder 3）──────────────────────────────
        Mail {
            id: 9, folder_id: 3,
            subject: "Re: 活动页视觉稿确认",
            from_text: "Demo User <demo@example.com>",
            recipients: "设计组 <design@example.com>",
            body: "视觉稿已收到，首屏主视觉与优惠券位布局都没有问题，按 B 方案推进。辛苦大家！\n\n—— Demo",
            ago_ms: 1 * hour, flags: 1, att: None,
        },
        Mail {
            id: 10, folder_id: 3,
            subject: "周会纪要（十月第 2 周）",
            from_text: "Demo User <demo@example.com>",
            recipients: "产品组 <product@example.com>",
            body: "本周周会纪要\n1. 首页截图与演示数据本周内定稿；\n2. 官网文案与多语言同步更新；\n3. 下周三前完成发布前自测。\n\n—— Demo",
            ago_ms: 26 * hour, flags: 1, att: None,
        },
        Mail {
            id: 11, folder_id: 3,
            subject: "项目协作邀请：新版官网联调",
            from_text: "Demo User <demo@example.com>",
            recipients: "设计组 <design@example.com>",
            body: "各位好，官网新首页联调安排如下：本周四前完成素材交付，周五合并发布。请各模块负责人在群里同步进度。\n—— Demo",
            ago_ms: 3 * day, flags: 1, att: None,
        },
        // ── 草稿箱（folder 2）──────────────────────────────
        Mail {
            id: 12, folder_id: 2,
            subject: "草稿：Q4 路线图讨论要点",
            from_text: "Demo User <demo@example.com>",
            recipients: "产品组 <product@example.com>",
            body: "Q4 路线图讨论要点（草稿）\n· 多账户同步性能\n· 附件按需下载\n· 规则编辑器内测\n\n—— 待补充",
            ago_ms: 2 * hour, flags: 1, att: None,
        },
        // ── 已删除（folder 4）──────────────────────────────
        Mail {
            id: 13, folder_id: 4,
            subject: "系统维护通知（旧）",
            from_text: "运维 <ops@example.net>",
            recipients: "Demo User <demo@example.com>",
            body: "本周六 02:00 – 04:00 将进行例行维护，期间可能出现短暂连接中断。给您带来的不便敬请谅解。\n—— 运维",
            ago_ms: 7 * day, flags: 1, att: None,
        },
        // ── 垃圾邮件（folder 5）────────────────────────────
        Mail {
            id: 14, folder_id: 5,
            subject: "限时优惠：云存储 1 折抢购",
            from_text: "推广 <promo@example.net>",
            recipients: "Demo User <demo@example.com>",
            body: "限时优惠！云存储扩容包低至 1 折，今日下单再加赠 100GB。点击链接立即抢购。\n—— 推广",
            ago_ms: 4 * hour, flags: 0, att: None,
        },
        // ── 项目协作（folder 6）────────────────────────────
        Mail {
            id: 15, folder_id: 6,
            subject: "联调排期：官网新首页本周五上线",
            from_text: "项目经理 <pm@example.com>",
            recipients: "Demo User <demo@example.com>",
            body: "各位好，官网新首页联调排期如下：\n· 周三：浅色 / 深色两套素材定稿\n· 周四：页面合并与线上回读\n· 周五：正式上线\n\n请各负责人按节点同步进度。\n—— 项目经理",
            ago_ms: 5 * hour, flags: 1, att: None,
        },
        Mail {
            id: 16, folder_id: 6,
            subject: "素材清单：首页截图与图标",
            from_text: "设计组 <design@example.com>",
            recipients: "Demo User <demo@example.com>",
            body: "本次需要交付的素材：\n1. 首页主界面截图（浅色 / 深色）\n2. 功能图标与品牌 LOGO\n3. 使用文档配图\n\n请按规范命名并放入共享目录。\n—— 设计组",
            ago_ms: 1 * day, flags: 1, att: None,
        },
        // ── 账单与发票（folder 7）──────────────────────────
        Mail {
            id: 17, folder_id: 7,
            subject: "九月服务费发票（电子版）",
            from_text: "财务助手 <billing@example.com>",
            recipients: "Demo User <demo@example.com>",
            body: "九月服务费电子发票已开具，发票号码：DEMO-2026-0930（示例）。\n请在财务系统中查收。\n—— 财务助手",
            ago_ms: 4 * day, flags: 1, att: None,
        },
        // ── 订阅资讯（folder 8）────────────────────────────
        Mail {
            id: 18, folder_id: 8,
            subject: "技术周刊 #42：本地优先软件与隐私设计",
            from_text: "技术周刊 <weekly@example.net>",
            recipients: "Demo User <demo@example.com>",
            body: "本期主题：本地优先软件与隐私设计。\n· 数据留在设备上的架构取舍\n· 端到端加密的常见误区\n· 本地索引与搜索性能\n\n欢迎阅读并回复你的看法。\n—— 技术周刊",
            ago_ms: 2 * day, flags: 1, att: None,
        },
        Mail {
            id: 19, folder_id: 8,
            subject: "开源月报：本月值得关注的项目",
            from_text: "开源社区 <community@example.org>",
            recipients: "Demo User <demo@example.com>",
            body: "本月开源月报精选了 12 个值得关注的项目，涵盖跨平台 GUI、本地搜索与邮件协议栈。欢迎在评论区补充。\n—— 开源社区",
            ago_ms: 4 * day + 2 * hour, flags: 1, att: None,
        },
    ];

    let mut inserted = 0usize;
    for m in &mails {
        let tid = m.id;
        let uuid = jmail_model::new_ulid();
        let message_id = format!("<hero-{}.demo@example.com>", m.id);
        let received_at = now_ms - m.ago_ms;
        let snippet: String = m.body.chars().take(60).collect::<String>().replace('\n', " ");
        let tokens = seed_tokens(&[m.subject, m.from_text, m.recipients, m.body]);
        let att_size: i64 = m.att.map(|a| a.2).unwrap_or(0);
        let size = m.body.len() as i64 + 512 + att_size;
        let has_att = if m.att.is_some() { 1 } else { 0 };

        if let Err(e) = conn.execute(
            "INSERT INTO thread(id, account_id, root_message_id, norm_subject, participants_hash, \
              first_at, last_at, message_count, unread_count, is_muted, is_pinned) \
             VALUES (?1, 1, ?2, ?3, NULL, ?4, ?4, 1, ?5, 0, 0)",
            params![tid, m.id, m.subject, received_at, 1 - m.flags],
        ) {
            eprintln!("INSERT thread({}) 失败: {e}", m.subject);
            return 2;
        }
        if let Err(e) = conn.execute(
            "INSERT INTO message(id, uuid, account_id, folder_id, uid, uidvalidity, modseq, \
              message_id, in_reply_to, refs, subject, from_text, recipients, body_text, \
              snippet_text, fts_tokens, from_json, to_json, cc_json, bcc_json, reply_to_json, \
              sent_at, received_at, size, flags, has_attachments, body_html_ref, raw_ref, \
              thread_id, fetch_state, risk_flags, auth_results, flags_changed_at, orphaned, \
              created_at, updated_at) \
             VALUES (?1, ?2, 1, ?3, ?4, 1733385600, ?4, ?5, NULL, NULL, ?6, ?7, ?8, ?9, ?10, ?11, \
              NULL, NULL, NULL, NULL, NULL, ?12, ?12, ?13, ?14, ?15, NULL, NULL, ?16, 'full', 0, \
              NULL, NULL, 0, ?17, ?17)",
            params![
                m.id,
                uuid,
                m.folder_id,
                m.id,
                message_id,
                m.subject,
                m.from_text,
                m.recipients,
                m.body,
                snippet,
                tokens,
                received_at,
                size,
                m.flags,
                has_att,
                tid,
                now_ms
            ],
        ) {
            eprintln!("INSERT message({}) 失败: {e}", m.subject);
            return 2;
        }
        if let Some((filename, mime, bytes)) = m.att {
            if let Err(e) = conn.execute(
                "INSERT INTO attachment(message_id, filename, mime_type, size, content_id, \
                  is_inline, blob_ref, part_path, cte) \
                 VALUES (?1, ?2, ?3, ?4, NULL, 0, '', '2', 'base64')",
                params![m.id, filename, mime, bytes],
            ) {
                eprintln!("INSERT attachment 失败: {e}");
                return 2;
            }
        }
        inserted += 1;
    }

    let scalar = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap_or(-1) };
    let per_folder: Vec<(i64, i64)> = {
        let mut stmt = match conn.prepare(
            "SELECT folder_id, COUNT(*) FROM message WHERE orphaned = 0 GROUP BY folder_id ORDER BY folder_id",
        ) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("查询 folder 计数失败: {e}");
                return 2;
            }
        };
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))
            .map(|it| it.filter_map(|r| r.ok()).collect::<Vec<_>>())
            .unwrap_or_default();
        rows
    };
    println!(
        "{}",
        serde_json::json!({
            "ok": true,
            "inserted_messages": inserted,
            "counts": {
                "account": scalar("SELECT COUNT(*) FROM account"),
                "identity": scalar("SELECT COUNT(*) FROM identity"),
                "folder": scalar("SELECT COUNT(*) FROM folder"),
                "thread": scalar("SELECT COUNT(*) FROM thread"),
                "message": scalar("SELECT COUNT(*) FROM message"),
                "attachment": scalar("SELECT COUNT(*) FROM attachment"),
                "unread_threads": scalar("SELECT COUNT(*) FROM thread WHERE unread_count > 0")
            },
            "per_folder": per_folder,
            "account_email": "demo@example.com"
        })
    );
    drop(store);
    0
}

#[cfg(not(windows))]
fn run() -> i32 {
    eprintln!("hero_seed 仅 Windows（DPAPI 解 db_key）");
    2
}

fn main() {
    std::process::exit(run());
}
