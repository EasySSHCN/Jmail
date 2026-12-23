//! DAO/查询层：账户/身份/文件夹/邮件（含会话归并）/搜索（MATCH+snippet→snippet_text 映射）/
//! 附件/草稿/发件队列/sync_op/meta。全部同步阻塞 API（async 侧经 spawn_blocking 包装）。
//! 分页统一 `offset/limit` 口径；所有写路径自动维护 FTS（触发器）与 thread 计数。

use crate::migrate::run_migrations;
use crate::tokenize;
use crate::{blob_rel_path, open_encrypted, StoreError};
use jmail_model::*;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;

/// 文件夹删除计划（R-20261204-091 两段式：plan 只读收集 → 远端 DELETE → execute
/// 事务级联）。folder_ids 与 remote_names 按序一一对应，父夹在首位。
#[derive(Debug, Clone, PartialEq)]
pub struct FolderDeletePlan {
    pub account_id: i64,
    pub folder_ids: Vec<i64>,
    pub remote_names: Vec<String>,
}

/// 邮件行投影列（与 `message_from_row` 严格一一对应）。
const MESSAGE_COLS: &str = "id, uuid, account_id, folder_id, uid, uidvalidity, modseq, message_id, \
  in_reply_to, refs, subject, from_text, recipients, body_text, snippet_text, fts_tokens, \
  from_json, to_json, cc_json, bcc_json, reply_to_json, sent_at, received_at, size, flags, \
  has_attachments, body_html_ref, raw_ref, thread_id, fetch_state, risk_flags, auth_results, \
  flags_changed_at, orphaned, created_at, updated_at";

/// 会话列表/搜索投影（UI 门面映射为 UniFFI Record）。
#[derive(Debug, Clone, PartialEq)]
pub struct ThreadSummary {
    pub thread_id: i64,
    pub account_id: i64,
    pub last_message_id: i64,
    pub subject: Option<String>,
    pub from_text: String,
    pub snippet: String,
    pub last_at: i64,
    pub unread_count: i64,
    pub message_count: i64,    pub is_pinned: bool,
    pub is_muted: bool,
    /// 最新邮件位标志（已读/星标）。
    pub flags: i64,
    /// W21 R-20261204-066：星标投影（flags & msg_flags::FLAGGED != 0，
    /// IMAP \Flagged 对齐位；前端列表星标图标直接消费）。
    pub starred: bool,
    /// 最新邮件附件标记（R-20261203-016 曲别针；W6 前 engine 硬编码 false，
    /// W7 起入库/迁移双路径真值）。
    pub has_attachments: bool,
    /// R-20261203-026：最新邮件总大小（解码后总字节 = 正文 UTF-8 字节 +
    /// 附件解码字节和；SQL 内联计算，列表项时间下一行展示）。
    pub total_size: i64,
}

/// 插入结果：新插入 / 命中 (folder_id, uid) 去重（仅更新标志）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsertOutcome {
    Inserted(i64),
    DedupFlagsUpdated(i64),
}

/// 新邮件载荷（`fts_tokens`/`snippet_text` 缺省时由本层派生；thread 归并自动完成）。
#[derive(Debug, Clone, Default)]
pub struct NewMessage {
    pub uuid: String,
    pub account_id: i64,
    pub folder_id: i64,
    pub uid: i64,
    pub uidvalidity: i64,
    pub modseq: Option<i64>,
    pub message_id: String,
    pub in_reply_to: Option<String>,
    pub refs_json: Option<String>,
    pub subject: Option<String>,
    pub from_text: String,
    pub recipients: String,
    pub snippet_text: String,
    pub body_text: String,
    pub from_json: Option<String>,
    pub to_json: Option<String>,
    pub cc_json: Option<String>,
    pub bcc_json: Option<String>,
    pub reply_to_json: Option<String>,
    pub sent_at: Option<i64>,
    pub received_at: i64,
    pub size: i64,
    pub flags: i64,
    pub has_attachments: bool,
    pub body_html_ref: Option<String>,
    pub raw_ref: Option<String>,
    pub fetch_state: FetchState,
    pub risk_flags: i64,
    pub auth_results: Option<String>,
}

fn message_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Message> {
    Ok(Message {
        id: row.get(0)?,
        uuid: row.get(1)?,
        account_id: row.get(2)?,
        folder_id: row.get(3)?,
        uid: row.get(4)?,
        uidvalidity: row.get(5)?,
        modseq: row.get(6)?,
        message_id: row.get(7)?,
        in_reply_to: row.get(8)?,
        refs_json: row.get(9)?,
        subject: row.get(10)?,
        from_text: row.get(11)?,
        recipients: row.get(12)?,
        body_text: row.get(13)?,
        snippet_text: row.get(14)?,
        fts_tokens: row.get(15)?,
        from_json: row.get(16)?,
        to_json: row.get(17)?,
        cc_json: row.get(18)?,
        bcc_json: row.get(19)?,
        reply_to_json: row.get(20)?,
        sent_at: row.get(21)?,
        received_at: row.get(22)?,
        size: row.get(23)?,
        flags: row.get(24)?,
        has_attachments: row.get::<_, i64>(25)? != 0,
        body_html_ref: row.get(26)?,
        raw_ref: row.get(27)?,
        thread_id: row.get(28)?,
        fetch_state: FetchState::from_db(row.get::<_, String>(29)?.as_str())
            .unwrap_or(FetchState::HeaderOnly),
        risk_flags: row.get(30)?,
        auth_results: row.get(31)?,
        flags_changed_at: row.get(32)?,
        orphaned: row.get::<_, i64>(33)? != 0,
        created_at: row.get(34)?,
        updated_at: row.get(35)?,
    })
}

/// 正文纯文本摘要派生（空白折叠 + 截断 180 字符）。
pub fn derive_snippet(body_text: &str) -> String {
    let collapsed = body_text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = String::new();
    for (i, c) in collapsed.chars().enumerate() {
        if i >= 180 {
            out.push('…');
            break;
        }
        out.push(c);
    }
    out
}

/// 本地库门面（同步 API；持 `rusqlite::Connection`）。
pub struct Store {
    pub conn: Connection,
}

impl Store {
    pub fn from_conn(conn: Connection) -> Self {
        Self { conn }
    }

    /// 打开加密库：SQLCipher 打开序列（07 §10.2）→ WAL → 迁移。
    /// R-20261203-013 ②：打开时若存量 WAL 超 32MB 阈值 → TRUNCATE checkpoint
    /// （上次会话退出未合并的 WAL 立即收编，防 131MB 级 WAL 积压）。
    pub fn open(path: &Path, db_key_hex: &str) -> Result<Self, StoreError> {
        let conn = open_encrypted(path, db_key_hex)?;
        conn.execute_batch("PRAGMA journal_mode = WAL;")?;
        run_migrations(&conn)?;
        // WAL 实际命名是 <path>-wal（不能 with_extension，会替换 .db 后缀）
        let mut wal = path.as_os_str().to_os_string();
        wal.push("-wal");
        let wal_path = std::path::PathBuf::from(wal);
        let store = Self { conn };
        // W21 R-20261204-069：默认五夹缺失重建（P0 存量恢复）→ R-068 display 修复
        let _ = store.repair_default_folders();
        let _ = store.repair_folder_display_names();
        if let Ok(md) = std::fs::metadata(&wal_path) {
            if md.len() > crate::WAL_CHECKPOINT_THRESHOLD {
                let _ = store.checkpoint_wal_truncate();
            }
        }
        Ok(store)
    }

    /// 加密内存库（测试/临时）。
    pub fn open_memory(db_key_hex: &str) -> Result<Self, StoreError> {
        let conn = Connection::open_in_memory()?;
        crate::apply_encryption(&conn, db_key_hex)?;
        run_migrations(&conn)?;
        let store = Self { conn };
        let _ = store.repair_default_folders();
        let _ = store.repair_folder_display_names();
        Ok(store)
    }

    /// P1-4：**一致性快照**落盘（备份包 / 回滚副本统一口径）。
    ///
    /// 缺陷背景：旧实现「`checkpoint_wal_truncate()` 后放开 db 锁再 `fs::read`」——
    /// 两步之间任何写者都能写入，备份包里的主库因此可能是写中断的中间态（或
    /// 只拿到旧页而 WAL 内容丢失）。本方法**由调用方持 db 锁**，两种实现：
    /// ① 首选 `VACUUM INTO '<dest>'`——SQLite 自身保证事务一致快照，且在
    ///    SQLCipher 下以同密钥重新加密导出（无需外部再加密）；
    /// ② 退路（构建未支持 VACUUM INTO 时）：TRUNCATE checkpoint 收编 WAL 后
    ///    在锁内按字节复制主库文件。
    /// 两条路径都在锁内完成，不会与并发写交错。
    pub fn snapshot_to(
        &self,
        src_db_path: &std::path::Path,
        dest: &std::path::Path,
    ) -> Result<(), StoreError> {
        if dest.exists() {
            // VACUUM INTO 要求目标文件不存在
            std::fs::remove_file(dest).map_err(|e| StoreError::Io(e.to_string()))?;
        }
        let escaped = dest.to_string_lossy().replace('\'', "''");
        if self
            .conn
            .execute_batch(&format!("VACUUM INTO '{escaped}'"))
            .is_ok()
        {
            return Ok(());
        }
        // 退路：WAL 收编 + 字节复制（仍在调用方 db 锁内）
        let _ = self.checkpoint_wal_truncate();
        std::fs::copy(src_db_path, dest)
            .map(|_| ())
            .map_err(|e| StoreError::Io(e.to_string()))
    }

    /// WAL TRUNCATE checkpoint（R-20261203-013 ②）：把 WAL 内容合并回主库并截断
    /// WAL 文件到 0。返回 (busy, log_pages, checkpointed_pages)。
    /// 调用时机：同步完成（写密集段收尾）与打开时超阈值（见 `open`）。
    pub fn checkpoint_wal_truncate(&self) -> Result<(i64, i64, i64), StoreError> {
        // 裸 PRAGMA 形态（SQLCipher 构建未暴露 pragma_wal_checkpoint 表值函数）
        let (busy, log, ckpt) = self.conn.query_row(
            "PRAGMA wal_checkpoint(TRUNCATE)",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        Ok((busy, log, ckpt))
    }

    /// 主库页占用统计（诊断口径：page_count × page_size）。
    /// pragma_page_size() 表值列是 TEXT（SQLite 怪癖）→ 显式 CAST。
    pub fn db_page_stats(&self) -> Result<(i64, i64), StoreError> {
        let (pages, size) = self.conn.query_row(
            "SELECT CAST((SELECT page_count FROM pragma_page_count()) AS INTEGER), \
                    CAST((SELECT page_size FROM pragma_page_size()) AS INTEGER)",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok((pages, size))
    }

    /// 逐表行数（诊断口径：sqlite_master 全业务表遍历）。
    pub fn table_row_counts(&self) -> Result<Vec<(String, i64)>, StoreError> {
        let mut out = Vec::new();
        let mut stmt = self
            .conn
            .prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' AND name NOT LIKE 'message_fts_%' AND name != 'message_fts' ORDER BY name")?;
        let names: Vec<String> = stmt
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<_>>()?;
        for name in names {
            let n: i64 = self
                .conn
                .query_row(&format!("SELECT count(*) FROM \"{name}\""), [], |r| r.get(0))?;
            out.push((name, n));
        }
        Ok(out)
    }

    /// fts_tokens 膨胀比（诊断口径）：fts_tokens 总字节 / body_text 总字节。
    pub fn fts_inflation_ratio(&self) -> Result<(i64, i64, f64), StoreError> {
        let (tok, body): (i64, i64) = self.conn.query_row(
            "SELECT COALESCE(sum(length(fts_tokens)),0), COALESCE(sum(length(body_text)),0) FROM message",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let ratio = if body > 0 { tok as f64 / body as f64 } else { 0.0 };
        Ok((tok, body, ratio))
    }

    /// 存量 MIME 源文正文批量重解析（R-20261203-006 ③ 首启一次性迁移；W7 升级）：
    /// 逐行加载 body_text，命中 `looks_like_mime_body` 探测者 → `reparse_legacy_body`
    /// 二次展平 → `update_message_body` 重写正文并重算 snippet/fts_tokens（FTS
    /// 经 UPDATE 触发器重索引）。meta 键幂等；返回本次迁移行数。
    ///
    /// W7（R-20261203-015 真实库实证）：幂等键 v2 → **v3**。v2 版迁移因
    /// `text_from_body_section` 一层拆分不递归（嵌套 multipart 走「拼全部部件」
    /// 兜底 → reparse 输出仍判源文）+ 防误伤条件拦截 → **0 行重写即锁定 v2**，
    /// 用户真实库 12 封源文永久未迁移（snippet 兜底同源失效）。v3：递归展平
    /// 修复后重跑——判据幂等（已迁移行 `looks_like_mime_body`=false 自动跳过，
    /// 零成本），重写行顺带回填 `has_attachments`（R-016 曲别针存量修复），
    /// 收尾 TRUNCATE checkpoint（27MB 级源文重写的 WAL 峰值立即收编）。
    pub fn migrate_legacy_bodies(&self) -> Result<usize, StoreError> {
        if self.meta_get("legacy_body_reparse")?.as_deref() == Some("v3") {
            return Ok(0);
        }
        let mut affected: Vec<(i64, String)> = Vec::new();
        let mut stmt = self.conn.prepare(
            "SELECT id, body_text FROM message \
             WHERE orphaned = 0 AND fetch_state = 'full' AND length(body_text) >= 64",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        for row in rows {
            let (id, body) = row?;
            if jmail_mail::looks_like_mime_body(&body) {
                affected.push((id, body));
            }
        }
        drop(stmt);
        let mut migrated = 0usize;
        for (id, body) in affected {
            let rp = jmail_mail::reparse_legacy_body(&body);
            // 只在解析确实消除了源文特征时才重写（防探测误伤破坏正文）
            if !jmail_mail::looks_like_mime_body(&rp.text) || rp.text.len() < body.len() / 2 {
                self.update_message_body(id, &rp.text, "", jmail_model::FetchState::Full)?;
                // 附件标记回填（R-20261203-016）：源文结构含附件部件 → 曲别针数据真值
                if jmail_mail::detect_has_attachments(body.as_bytes()) {
                    let _ = self.conn.execute(
                        "UPDATE message SET has_attachments = 1 WHERE id = ?1",
                        params![id],
                    );
                }
                migrated += 1;
            }
        }
        self.meta_set("legacy_body_reparse", "v3")?;
        // 大源文行重写（WAL 峰值）后立即收编，不留给下一轮同步
        let _ = self.checkpoint_wal_truncate();
        Ok(migrated)
    }

    /// R-20261219（项目负责人 0.8.17 现场）：存量裸 base64 正文**启动离线自愈**。
    ///
    /// `repair_legacy_base64_bodies` 只在 IMAP full_sync 收尾（用户点「收取」且本轮
    /// 走到收尾）执行；升级后仅打开应用查看旧邮件不会触发——项目负责人 0.8.17 实测两封旧邮件
    /// 仍显示 base64（cto@6xm.net INBOX UID 626/627；库内无 `legacy_base64_body_repair`
    /// 令牌、account.last_sync_at 停在升级前）。本迁移在 core 打开时执行（与
    /// `migrate_legacy_bodies`/`migrate_css_residue` 同链路），不依赖网络与同步。
    ///
    /// 只改写 `decode_legacy_base64_body_text` 高置信结果（合法 UTF-8 可读文本）；
    /// 歧义/GBK 等保持原文，仍由远端 CTE 核验路径处理。meta 键
    /// `legacy_base64_local_decode=v1` 幂等。
    pub fn migrate_legacy_base64_bodies(&self) -> Result<usize, StoreError> {
        if self.meta_get("legacy_base64_local_decode")?.as_deref() == Some("v1") {
            return Ok(0);
        }
        let mut affected: Vec<(i64, String)> = Vec::new();
        {
            let mut stmt = self.conn.prepare(
                "SELECT m.id, m.body_text FROM message m JOIN folder f ON f.id = m.folder_id \
                 WHERE m.orphaned = 0 AND m.fetch_state = 'full' AND m.uid > 0 \
                   AND length(m.body_text) >= 32",
            )?;
            let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
            for row in rows {
                let (id, body) = row?;
                if let Some(text) = jmail_mail::decode_legacy_base64_body_text(&body) {
                    affected.push((id, text));
                }
            }
        }
        let mut migrated = 0usize;
        for (id, text) in affected {
            self.update_message_body(id, &text, "", jmail_model::FetchState::Full)?;
            migrated += 1;
        }
        self.meta_set("legacy_base64_local_decode", "v1")?;
        let _ = self.checkpoint_wal_truncate();
        Ok(migrated)
    }

    /// W14 R-048：本地文件夹迁移（转移；远端 COPY+DELETE 由门面先行）。
    pub fn move_message_to_folder(&self, message_id: i64, target_folder_id: i64) -> Result<(), StoreError> {
        self.conn.execute(
            "UPDATE message SET folder_id = ?2 WHERE id = ?1",
            params![message_id, target_folder_id],
        )?;
        // 会话计数/未读聚合由下一次同步/列表查询自然刷新（thread 层投影实时）
        Ok(())
    }

    /// R-20261204-100⑦：MOVE 后回写目标夹真实 UID——远端 COPY 后邮件在目标夹
    /// 获得新 UID（与源夹 uid 无关）；原实现保留旧 uid → 后续对该邮件的远端
    /// 操作（取消垃圾/再转移/远端删）按旧 uid 寻址 = QQ「NONEXISTENT Mails not
    /// exist」（验收方实测「取消标记垃圾无反应」类缺陷根因）。新 uid 由门面经
    /// 目标夹 UIDNEXT-1 推定（RFC 3501 UIDNEXT 语义；并发窗口由下次同步按
    /// Message-ID 去重收敛）。
    pub fn set_message_uid(&self, message_id: i64, uid: i64) -> Result<(), StoreError> {
        self.conn.execute(
            "UPDATE message SET uid = ?2 WHERE id = ?1",
            params![message_id, uid],
        )?;
        Ok(())
    }

    /// R-20261204-103⑥：本地迁移 + uid 回写**同事务**（unchecked_transaction：
    /// 单连接 Mutex 保护的 &self 场景，rusqlite 官方 &self 事务入口）。
    /// 旧路径两步独立 UPDATE：move 生效后 set uid 撞 UNIQUE(folder_id,uid,
    /// uidvalidity) 会留下「行已迁移、uid 未回写」半态——后续远端操作按旧 uid
    /// 寻址 = NONEXISTENT 缺陷复发。实现要点：folder_id/uid **单条 UPDATE 一步
    /// 到位**——两步 UPDATE 存在中间态（folder 已改、uid 仍旧值），目标夹已有
    /// 同 uid 行时中间态即撞 UNIQUE 误报（r103_tx_tests 实证抓取）；单条形态
    /// 只对最终态做约束检查。任一步撞键/失败 → 事务整体回滚并上抛明确错误
    /// （不静默）。
    pub fn move_message_to_folder_and_uid(
        &self,
        message_id: i64,
        target_folder_id: i64,
        new_uid: i64,
    ) -> Result<(), StoreError> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "UPDATE message SET folder_id = ?2, uid = ?3 WHERE id = ?1",
            params![message_id, target_folder_id, new_uid],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// W14 R-20261204-037：CSS 残留一次性清洗回写（meta 锁 `css_residue=v1` 幂等）——
    /// 三轮失败根治方案：存量 CSS 形态 body_text（W9 旧 html_to_text「剥标签留子
    /// 文本」产物 + 剥标签粘连形态）投影自愈只覆盖读取路径，**列表 snippet 与
    /// plain_html 生成链不经过投影**（用户 W13 终版实证泄漏面）。本迁移一次性把
    /// 存量脏行回写干净（body_text + snippet_text 同步重算），读取路径投影自愈
    /// 继续兜底增量。门面调用（core 初始化迁移链），非自动触发。
    pub fn migrate_css_residue(&self) -> Result<usize, StoreError> {
        if self.meta_get("css_residue")?.as_deref() == Some("v1") {
            return Ok(0);
        }
        let mut affected: Vec<i64> = Vec::new();
        {
            let mut stmt = self.conn.prepare(
                "SELECT id, body_text FROM message \
                 WHERE orphaned = 0 AND fetch_state = 'full' AND length(body_text) >= 24",
            )?;
            let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
            for row in rows {
                let (id, body) = row?;
                if jmail_mail::has_denied_blocks(&body) {
                    affected.push(id);
                }
            }
        }
        let mut migrated = 0usize;
        for id in affected {
            let body: String = self
                .conn
                .query_row("SELECT body_text FROM message WHERE id = ?1", [id], |r| r.get(0))?;
            let cleaned = jmail_mail::project_plain_text(&body);
            // 防误伤：清洗后长度塌缩超半 → 内容主体是 CSS（保留清洗）；否则仅当
            // 确有块被剥除才回写（正常正文 project 幂等原样）
            if cleaned.len() < body.len() || !jmail_mail::has_denied_blocks(&cleaned) {
                self.update_message_body(id, &cleaned, "", jmail_model::FetchState::Full)?;
                migrated += 1;
            }
        }
        self.meta_set("css_residue", "v1")?;
        let _ = self.checkpoint_wal_truncate();
        Ok(migrated)
    }

    /// base64-body-rc 存量修复**候选**（只读，不改写）：本账户全文邮件中命中
    /// 「严格 base64 编码体」形态的 body_text 行。真正改写由同步引擎取远端外层头
    /// 核验 CTE 后进行（`SyncEngine::repair_legacy_base64_bodies`）；本函数只做
    /// 候选筛选，避免把无头启发式当成解码依据。
    pub fn list_legacy_base64_body_candidates(
        &self,
        account_id: i64,
    ) -> Result<Vec<(i64, i64, i64, i64, String)>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT m.id, m.folder_id, m.uid, m.uidvalidity, m.body_text \
             FROM message m JOIN folder f ON f.id = m.folder_id \
             WHERE f.account_id = ?1 AND m.orphaned = 0 AND m.fetch_state = 'full' \
               AND m.uid > 0 AND length(m.body_text) >= 32",
        )?;
        let rows = stmt.query_map(params![account_id], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, String>(4)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let row = row?;
            if jmail_mail::looks_like_base64_body_text(&row.4) {
                out.push(row);
            }
        }
        Ok(out)
    }

    // ── 账户 / 身份 ─────────────────────────────────────────

    #[allow(clippy::too_many_arguments)]
    pub fn insert_account(&self, n: &NewAccountInput) -> Result<i64, StoreError> {
        self.conn.execute(
            "INSERT INTO account(uuid, provider, auth_type, email, display_name, color, \
             oauth_provider, oauth_subject, imap_host, imap_port, imap_security, \
             smtp_host, smtp_port, smtp_security, cred_ref, sync_window_days, is_enabled, \
             last_sync_at, extra, pop3_host, pop3_port, pop3_security) \
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,1,?17,'{}',?18,?19,?20)",
            params![
                n.uuid,
                n.provider.as_str(),
                n.auth_type.as_str(),
                n.email,
                n.display_name,
                n.color,
                n.oauth_provider,
                n.oauth_subject,
                n.imap_host,
                n.imap_port,
                n.imap_security.as_ref().map(|s| s.as_str()),
                n.smtp_host,
                n.smtp_port,
                n.smtp_security.as_ref().map(|s| s.as_str()),
                n.cred_ref,
                n.sync_window_days,
                n.last_sync_at,
                n.pop3_host,
                n.pop3_port,
                n.pop3_security.as_ref().map(|s| s.as_str())
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn get_account(&self, id: i64) -> Result<Option<Account>, StoreError> {
        Ok(self
            .conn
            .query_row(
                "SELECT id, uuid, provider, auth_type, email, display_name, color, \
                 oauth_provider, oauth_subject, imap_host, imap_port, imap_security, \
                 smtp_host, smtp_port, smtp_security, cred_ref, sync_window_days, is_enabled, \
                 last_sync_at, extra, pop3_host, pop3_port, pop3_security \
                 FROM account WHERE id = ?1",
                [id],
                |r| {
                    Ok(Account {
                        id: r.get(0)?,
                        uuid: r.get(1)?,
                        provider: Provider::from_db(&r.get::<_, String>(2)?).unwrap_or(Provider::Imap),
                        auth_type: AuthType::from_db(&r.get::<_, String>(3)?).unwrap_or(AuthType::Password),
                        email: r.get(4)?,
                        display_name: r.get(5)?,
                        color: r.get(6)?,
                        oauth_provider: r.get(7)?,
                        oauth_subject: r.get(8)?,
                        imap_host: r.get(9)?,
                        imap_port: r.get(10)?,
                        imap_security: r.get::<_, Option<String>>(11)?.and_then(|s| Security::from_db(&s)),
                        smtp_host: r.get(12)?,
                        smtp_port: r.get(13)?,
                        smtp_security: r.get::<_, Option<String>>(14)?.and_then(|s| Security::from_db(&s)),
                        cred_ref: r.get(15)?,
                        sync_window_days: r.get(16)?,
                        is_enabled: r.get::<_, i64>(17)? != 0,
                        last_sync_at: r.get(18)?,
                        extra: r.get(19)?,
                        pop3_host: r.get(20)?,
                        pop3_port: r.get(21)?,
                        pop3_security: r.get::<_, Option<String>>(22)?.and_then(|s| Security::from_db(&s)),
                    })
                },
            )
            .optional()?)
    }

    pub fn list_accounts(&self) -> Result<Vec<Account>, StoreError> {
        let mut stmt = self.conn.prepare("SELECT id FROM account ORDER BY id")?;
        let ids: Vec<i64> = stmt
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(a) = self.get_account(id)? {
                out.push(a);
            }
        }
        Ok(out)
    }

    /// 活跃（未软删）账户列表（W3：list_accounts 门面默认视图；is_enabled=0 不出）。
    pub fn list_enabled_accounts(&self) -> Result<Vec<Account>, StoreError> {
        Ok(self
            .list_accounts()?
            .into_iter()
            .filter(|a| a.is_enabled)
            .collect())
    }

    /// 活跃账户计数（免费档 5 账户上限校验，M1-W3 门面权威化）。
    pub fn count_enabled_accounts(&self) -> Result<i64, StoreError> {
        Ok(self
            .conn
            .query_row("SELECT count(*) FROM account WHERE is_enabled = 1", [], |r| r.get(0))?)
    }

    /// 软删账户（默认策略）：`is_enabled = 0` + `extra.deleted_at` 时间戳；
    /// 消息/blob/凭据全部保留，可恢复（恢复用例后续排期）。
    pub fn soft_delete_account(&self, id: i64) -> Result<bool, StoreError> {
        let acc = self
            .get_account(id)?
            .ok_or_else(|| StoreError::NotFound(format!("account {id}")))?;
        let mut extra: serde_json::Value =
            serde_json::from_str(&acc.extra).unwrap_or(serde_json::Value::Null);
        if !extra.is_object() {
            extra = serde_json::json!({});
        }
        extra["deleted_at"] = serde_json::json!(now_epoch_ms());
        let n = self.conn.execute(
            "UPDATE account SET is_enabled = 0, extra = ?2 WHERE id = ?1",
            params![id, serde_json::to_string(&extra).expect("extra json")],
        )?;
        Ok(n > 0)
    }

    /// 硬删账户（purge）：事务内级联删除该账户全部行；返回需清理的 blob_ref 清单
    /// （文件本体由调用方经 BlobStore 删除，DB 事务与文件系统操作解耦）。
    /// 凭据（cred_ref）由调用方经 KeyStore 删除。
    pub fn delete_account_cascade(&self, id: i64) -> Result<Vec<String>, StoreError> {
        let mut blob_refs: Vec<String> = Vec::new();
        self.conn.execute_batch("BEGIN IMMEDIATE")?;
        let r = (|| -> Result<(), StoreError> {
            let mut collect = |sql: &str| -> Result<(), StoreError> {
                let mut stmt = self.conn.prepare(sql)?;
                let rows = stmt.query_map(params![id], |r| r.get::<_, String>(0))?;
                for v in rows {
                    let v = v?;
                    if !v.is_empty() && !blob_refs.contains(&v) {
                        blob_refs.push(v);
                    }
                }
                Ok(())
            };
            collect("SELECT raw_ref FROM message WHERE account_id = ?1 AND raw_ref IS NOT NULL")?;
            collect("SELECT body_html_ref FROM message WHERE account_id = ?1 AND body_html_ref IS NOT NULL")?;
            collect("SELECT a.blob_ref FROM attachment a JOIN message m ON a.message_id = m.id \
                     WHERE m.account_id = ?1 AND a.blob_ref != ''")?;
            collect("SELECT body_ref FROM draft WHERE account_id = ?1 AND body_ref IS NOT NULL")?;
            // R-034：HTML 正文同走内容寻址 blobs，删除账号时须一并纳入引用集，
            // 否则纯文本 ref 之外的 html blob 会被回收器误判为悬空。
            collect(
                "SELECT body_html_ref FROM draft WHERE account_id = ?1 AND body_html_ref IS NOT NULL",
            )?;
            collect("SELECT mime_ref FROM outbox WHERE account_id = ?1 AND mime_ref != ''")?;

            for sql in [
                "DELETE FROM message_label WHERE message_id IN (SELECT id FROM message WHERE account_id = ?1)",
                "DELETE FROM attachment WHERE message_id IN (SELECT id FROM message WHERE account_id = ?1)",
                "DELETE FROM message WHERE account_id = ?1",
                "DELETE FROM thread WHERE account_id = ?1",
                "DELETE FROM label WHERE account_id = ?1",
                "DELETE FROM rule WHERE account_id = ?1",
                "DELETE FROM draft WHERE account_id = ?1",
                "DELETE FROM outbox WHERE account_id = ?1",
                "DELETE FROM sync_op WHERE account_id = ?1",
                "DELETE FROM folder WHERE account_id = ?1",
                "DELETE FROM identity WHERE account_id = ?1",
                "DELETE FROM account WHERE id = ?1",
            ] {
                self.conn.execute(sql, params![id])?;
            }
            Ok(())
        })();
        match r {
            Ok(()) => self.conn.execute_batch("COMMIT")?,
            Err(e) => {
                let _ = self.conn.execute_batch("ROLLBACK");
                return Err(e);
            }
        }
        Ok(blob_refs)
    }

    pub fn set_account_last_sync(&self, id: i64, ts: i64) -> Result<usize, StoreError> {
        Ok(self.conn.execute("UPDATE account SET last_sync_at = ?2 WHERE id = ?1", params![id, ts])?)
    }

    pub fn insert_identity(
        &self,
        account_id: i64,
        email: &str,
        display_name: Option<&str>,
        is_default: bool,
    ) -> Result<i64, StoreError> {
        self.conn.execute(
            "INSERT INTO identity(account_id, email, display_name, is_default) VALUES (?1,?2,?3,?4)",
            params![account_id, email, display_name, is_default as i64],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn default_identity(&self, account_id: i64) -> Result<Option<Identity>, StoreError> {
        Ok(self
            .conn
            .query_row(
                "SELECT id, account_id, email, display_name, reply_to, signature_html, signature_text, is_default \
                 FROM identity WHERE account_id = ?1 ORDER BY is_default DESC, id ASC LIMIT 1",
                [account_id],
                |r| {
                    Ok(Identity {
                        id: r.get(0)?,
                        account_id: r.get(1)?,
                        email: r.get(2)?,
                        display_name: r.get(3)?,
                        reply_to: r.get(4)?,
                        signature_html: r.get(5)?,
                        signature_text: r.get(6)?,
                        is_default: r.get::<_, i64>(7)? != 0,
                    })
                },
            )
            .optional()?)
    }

    // ── 文件夹 ──────────────────────────────────────────────

    /// 按 (account_id, remote_name) upsert；返回 rowid。
    /// W21 R-20261204-068 字段写权分离：`display_name` 是本地展示列，**只有用户
    /// 显式操作（映射对话框 set_folder_special_use / 改名 rename_folder）可写**；
    /// 同步 upsert 属远端事实通道——UPDATE 列清单显式排除 display_name，用户映射
    /// 中文永不被远端解码名覆盖。display_name 参数仅用于 INSERT 新夹兜底。
    pub fn upsert_folder(
        &self,
        account_id: i64,
        remote_name: &str,
        display_name: &str,
        special_use: Option<SpecialUse>,
        sort_order: i64,
    ) -> Result<i64, StoreError> {
        self.upsert_folder_impl(
            account_id,
            remote_name,
            display_name,
            special_use,
            sort_order,
            None,
            None,
            true,
            false,
            false,
        )
    }

    /// R-20261216 层级文件夹补全：同步通道 upsert 同时写入 parent_id、LIST
    /// delimiter、`\Noselect`（is_selectable）与 `\Noinferiors`。
    ///
    /// display_name 仍是用户映射优先：仅当旧值为空/仍是远端全名解码形态/
    /// 编码残留时，才用本次传入的叶名刷新；用户改名值保持不动。
    #[allow(clippy::too_many_arguments)]
    pub fn upsert_folder_full(
        &self,
        account_id: i64,
        remote_name: &str,
        display_name: &str,
        special_use: Option<SpecialUse>,
        sort_order: i64,
        parent_id: Option<i64>,
        delimiter: Option<&str>,
        is_selectable: bool,
        is_noinferiors: bool,
    ) -> Result<i64, StoreError> {
        self.upsert_folder_impl(
            account_id,
            remote_name,
            display_name,
            special_use,
            sort_order,
            parent_id,
            delimiter,
            is_selectable,
            is_noinferiors,
            true,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn upsert_folder_impl(
        &self,
        account_id: i64,
        remote_name: &str,
        display_name: &str,
        special_use: Option<SpecialUse>,
        sort_order: i64,
        parent_id: Option<i64>,
        delimiter: Option<&str>,
        is_selectable: bool,
        is_noinferiors: bool,
        refresh_auto_display: bool,
    ) -> Result<i64, StoreError> {
        let existing: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM folder WHERE account_id = ?1 AND remote_name = ?2",
                params![account_id, remote_name],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(id) = existing {
            // W21 R-20261204-069：special_use COALESCE——服务器未声明
            // （LIST 无属性 → None）≠ 撤销既有绑定，NULL 保留旧值防默认夹
            // 从左栏默认组降级消失（前端按 special_use 分组渲染）。
            let decoded_full = jmail_mail::decode_modified_utf7(remote_name);
            self.conn.execute(
                "UPDATE folder SET special_use = COALESCE(?2, special_use), \
                    sort_order = ?3, \
                    parent_id = COALESCE(?4, parent_id), \
                    delimiter = ?5, \
                    is_selectable = ?6, \
                    is_noinferiors = ?7, \
                    display_name = CASE \
                        WHEN ?11 != 0 AND ?2 IS NULL AND (display_name = ?8 OR display_name = ?9 \
                            OR TRIM(COALESCE(display_name,'')) = '' OR display_name LIKE '%&%') \
                        THEN ?10 ELSE display_name END \
                 WHERE id = ?1",
                params![
                    id,
                    special_use.map(|s| s.as_str()),
                    sort_order,
                    parent_id,
                    delimiter,
                    is_selectable as i64,
                    is_noinferiors as i64,
                    remote_name,
                    decoded_full,
                    display_name,
                    refresh_auto_display as i64
                ],
            )?;
            Ok(id)
        } else {
            self.conn.execute(
                "INSERT INTO folder(account_id, remote_name, display_name, special_use, sort_order, \
                    parent_id, delimiter, is_selectable, is_noinferiors) \
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                params![
                    account_id,
                    remote_name,
                    display_name,
                    special_use.map(|s| s.as_str()),
                    sort_order,
                    parent_id,
                    delimiter,
                    is_selectable as i64,
                    is_noinferiors as i64
                ],
            )?;
            Ok(self.conn.last_insert_rowid())
        }
    }

    /// R-20261216：设置文件夹父节点（None = 根；同步时按 delimiter 解析后写入）。
    pub fn set_folder_parent(
        &self,
        folder_id: i64,
        parent_id: Option<i64>,
    ) -> Result<(), StoreError> {
        if let Some(pid) = parent_id {
            if pid == folder_id {
                return Err(StoreError::Config("文件夹不能以自身为父".into()));
            }
        }
        self.conn.execute(
            "UPDATE folder SET parent_id = ?2 WHERE id = ?1",
            params![folder_id, parent_id],
        )?;
        Ok(())
    }

    /// W21 R-20261204-069：默认五文件夹缺失重建（存量恢复，幂等）。
    /// 历史误合并删除的默认夹（INBOX/Drafts/Sent Messages/Deleted Messages/
    /// Junk）按标准 remote_name 重建行（is_protected=1 + 权威中文 display +
    /// special_use）；旧代消息随下次收取按新行重拉恢复（D-13 换代语义）。
    /// 每账号检查一轮，正常库零写入。返回重建行数。
    pub fn repair_default_folders(&self) -> Result<usize, StoreError> {
        const DEFAULTS: [(&str, &str, SpecialUse); 5] = [
            ("INBOX", "收件箱", SpecialUse::Inbox),
            ("Drafts", "草稿箱", SpecialUse::Drafts),
            ("Sent Messages", "已发送", SpecialUse::Sent),
            ("Deleted Messages", "已删除", SpecialUse::Trash),
            ("Junk", "垃圾邮件", SpecialUse::Junk),
        ];
        let accounts: Vec<i64> = {
            let mut stmt = self.conn.prepare("SELECT id FROM account ORDER BY id")?;
            let rows = stmt.query_map([], |r| r.get(0))?;
            rows.flatten().collect()
        };
        let mut built = 0usize;
        for acc in accounts {
            for (rn, dn, su) in &DEFAULTS {
                let exists: Option<i64> = self
                    .conn
                    .query_row(
                        "SELECT id FROM folder WHERE account_id = ?1 AND (remote_name = ?2 OR special_use = ?3)",
                        rusqlite::params![acc, rn, su.as_str()],
                        |r| r.get(0),
                    )
                    .optional()?;
                if exists.is_none() {
                    self.conn.execute(
                        "INSERT INTO folder(account_id, remote_name, display_name, special_use, is_protected, sort_order) \
                         VALUES (?1,?2,?3,?4,1,(SELECT COALESCE(MAX(sort_order),0)+1 FROM folder WHERE account_id=?1))",
                        rusqlite::params![acc, rn, dn, su.as_str()],
                    )?;
                    built += 1;
                }
            }
        }
        Ok(built)
    }

    /// W21 R-20261204-068 + R-20261218：存量 display_name / parent_id 修复
    /// （幂等，Store::open 挂载）。
    ///
    /// ① 空白 / 编码残留 / display == remote_name → 解码；
    /// ② 自动全名（display == 解码后的 remote_name）→ 按分隔符取叶名。QQ 旧库
    ///    （0.8.13 前同步落的是「其他文件夹/保留」全路径）打开即显示「保留」，
    ///    不再等下一轮 sync 才刷新；
    /// ③ parent_id 缺失且父夹已存在 → 按同一分隔符补链（根「其他文件夹」是真实
    ///    父节点，不另建虚拟容器）。
    ///
    /// 用户映射值（非自动形态）永不动 display_name。分隔符来源：该行显式值 →
    /// 同账号其它行显式值 → `/` 前缀推断（wire 名 = 同账号已存在夹名 + "/" +
    /// 余段；旧库 delimiter 列为 NULL 的 QQ 形态即命中）。NIL 账号（无此前缀
    /// 关系）保持平铺不动。返回修复行数（display 更新 + parent 补链）。
    pub fn repair_folder_display_names(&self) -> Result<usize, StoreError> {
        use std::collections::HashMap;
        struct Row {
            id: i64,
            account_id: i64,
            remote_name: String,
            display_name: String,
            delimiter: Option<String>,
            parent_id: Option<i64>,
        }
        let rows: Vec<Row> = {
            let mut stmt = self.conn.prepare(
                "SELECT id, account_id, remote_name, COALESCE(display_name,''), delimiter, parent_id \
                 FROM folder",
            )?;
            let mapped = stmt.query_map([], |r| {
                Ok(Row {
                    id: r.get(0)?,
                    account_id: r.get(1)?,
                    remote_name: r.get(2)?,
                    display_name: r.get(3)?,
                    delimiter: r.get(4)?,
                    parent_id: r.get(5)?,
                })
            })?;
            mapped.collect::<Result<Vec<_>, _>>()?
        };
        // 同账号 remote_name → id；同账号已知分隔符（任一行显式给出即采用）。
        let mut names: HashMap<i64, HashMap<String, i64>> = HashMap::new();
        let mut acct_delim: HashMap<i64, String> = HashMap::new();
        for r in &rows {
            names
                .entry(r.account_id)
                .or_default()
                .insert(r.remote_name.clone(), r.id);
            if let Some(d) = r.delimiter.as_deref().filter(|d| !d.is_empty()) {
                acct_delim.entry(r.account_id).or_insert_with(|| d.to_string());
            }
        }
        let mut fixed = 0usize;
        for r in &rows {
            let decoded_full = jmail_mail::decode_modified_utf7(&r.remote_name);
            // 自动生成形态才允许改写 display_name；用户改名值保持不动。
            let auto = r.display_name.trim().is_empty()
                || r.display_name == r.remote_name
                || jmail_mail::looks_like_modified_utf7(&r.display_name)
                || r.display_name == decoded_full;
            let delim: Option<String> = r
                .delimiter
                .as_deref()
                .filter(|d| !d.is_empty())
                .map(str::to_owned)
                .or_else(|| {
                    acct_delim
                        .get(&r.account_id)
                        .filter(|d| r.remote_name.contains(d.as_str()))
                        .cloned()
                })
                .or_else(|| {
                    let map = names.get(&r.account_id)?;
                    (r.remote_name.contains('/')
                        && map.keys().any(|other| {
                            other != &r.remote_name
                                && r.remote_name.starts_with(&format!("{other}/"))
                        }))
                    .then(|| "/".to_string())
                });
            if auto {
                let desired = match delim.as_deref() {
                    Some(d) if r.remote_name.contains(d) => {
                        let leaf = r
                            .remote_name
                            .rsplit_once(d)
                            .map(|(_, l)| l)
                            .unwrap_or(&r.remote_name);
                        jmail_mail::decode_modified_utf7(leaf)
                    }
                    _ => decoded_full.clone(),
                };
                if !desired.trim().is_empty() && desired != r.display_name {
                    fixed += self.conn.execute(
                        "UPDATE folder SET display_name = ?2 WHERE id = ?1",
                        params![r.id, desired],
                    )?;
                }
            }
            if r.parent_id.is_none() {
                if let Some(d) = delim.as_deref() {
                    if let Some((parent_wire, leaf)) = r.remote_name.rsplit_once(d) {
                        if !parent_wire.is_empty() && !leaf.is_empty() {
                            if let Some(pid) = names
                                .get(&r.account_id)
                                .and_then(|m| m.get(parent_wire))
                                .copied()
                            {
                                if pid != r.id {
                                    fixed += self.conn.execute(
                                        "UPDATE folder SET parent_id = ?2 WHERE id = ?1",
                                        params![r.id, pid],
                                    )?;
                                }
                            }
                        }
                    }
                }
            }
        }
        Ok(fixed)
    }

    /// W21 R-20261204-061：合并重复文件夹（keep 保留、drop 并入后删除）。
    /// 消息按 (uid, uidvalidity) 冲突检测——drop 侧与 keep 侧同代同 uid 的旧行
    /// 置 orphaned，其余原样改绑（uidvalidity 保持，同步换代链路照常裁决）；
    /// sync_op 引用改绑；keep 无代际信息时继承 drop 的（uidvalidity/last_uid/
    /// highest_modseq/is_synced，使 mark_orphaned_generation 换代语义完整）；
    /// 子文件夹 parent_id 重挂 keep。返回并入的消息数。
    pub fn merge_folders(&self, keep_id: i64, drop_id: i64) -> Result<usize, StoreError> {
        if keep_id == drop_id {
            return Ok(0);
        }
        // W21 R-20261204-069 保险丝：is_protected 默认五夹永不作为被吞方
        //（白名单防御——上游误判也不允许删除默认夹；keep 侧允许正常归并）。
        let drop_protected: i64 = self.conn.query_row(
            "SELECT is_protected FROM folder WHERE id = ?1",
            [drop_id],
            |r| r.get(0),
        )?;
        if drop_protected != 0 {
            return Err(StoreError::Config("默认文件夹不可被合并删除（is_protected 保护）".into()));
        }
        // ① 同代同 uid 冲突：drop 侧置 orphaned（保留 keep 侧行）
        self.conn.execute(
            "UPDATE message SET orphaned = 1, updated_at = ?3 WHERE folder_id = ?1 AND orphaned = 0 \
             AND EXISTS(SELECT 1 FROM message k WHERE k.folder_id = ?2 AND k.uid = message.uid \
                         AND k.uidvalidity = message.uidvalidity AND k.orphaned = 0)",
            params![drop_id, keep_id, jmail_model::now_epoch_ms()],
        )?;
        // ② 其余改绑 keep
        let moved = self.conn.execute(
            "UPDATE message SET folder_id = ?2, updated_at = ?3 WHERE folder_id = ?1 AND orphaned = 0",
            params![drop_id, keep_id, jmail_model::now_epoch_ms()],
        )?;
        // ③ sync_op 引用改绑（pending 链不断）
        self.conn.execute(
            "UPDATE sync_op SET folder_id = ?2 WHERE folder_id = ?1",
            params![drop_id, keep_id],
        )?;
        // ④ 子文件夹重挂
        self.conn.execute(
            "UPDATE folder SET parent_id = ?2 WHERE parent_id = ?1",
            params![drop_id, keep_id],
        )?;
        // ⑤ keep 无代际信息时继承 drop 的（选 uidvalidity 最大的一行）
        let keep_uv: i64 = self.conn.query_row(
            "SELECT uidvalidity FROM folder WHERE id = ?1",
            [keep_id],
            |r| r.get(0),
        )?;
        if keep_uv == 0 {
            let inherit: Option<(i64, i64, i64, i64)> = self
                .conn
                .query_row(
                    "SELECT uidvalidity, last_uid, highest_modseq, is_synced FROM folder \
                     WHERE id = ?1 AND uidvalidity > 0 ORDER BY uidvalidity DESC LIMIT 1",
                    [drop_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional()
                .unwrap_or(None);
            if let Some((uv, lu, hm, synced)) = inherit {
                self.conn.execute(
                    "UPDATE folder SET uidvalidity = ?2, last_uid = ?3, highest_modseq = ?4, is_synced = ?5 WHERE id = ?1",
                    params![keep_id, uv, lu, hm, synced],
                )?;
            }
        }
        // ⑥ 会话计数重算（两侧涉及的 thread）
        let mut stmt = self.conn.prepare(
            "SELECT DISTINCT thread_id FROM message WHERE folder_id IN (?1, ?2)",
        )?;
        let threads: Vec<i64> = stmt
            .query_map(params![keep_id, drop_id], |r| r.get(0))?
            .flatten()
            .collect();
        drop(stmt);
        for t in threads {
            self.recompute_thread(t)?;
        }
        // ⑦ 删除 drop 行（消息已改绑/置 orphaned——orphaned 行 folder_id 仍指 drop，
        // folder 删除不受 FK 影响：message.folder_id 无 ON DELETE 约束且 orphaned
        // 行本就不可见；为引用完整性此处保留 orphaned 行原 folder_id 悬挂——
        // D-13 只读保留 30 天由清理任务连行删除）
        self.conn.execute("DELETE FROM folder WHERE id = ?1", [drop_id])?;
        Ok(moved)
    }

    /// W21 R-20261204-061：同 special_use 多行去重（存量清理，幂等）。
    /// **W21 R-20261204-069 白名单收窄：去重仅限 `archive`**——五默认夹
    /// （inbox/sent/drafts/trash/junk）永不参与合并（P0 回归教训：任意
    /// special_use 分组去重存在误吞默认夹风险面）。保留序：is_synced=1
    /// 优先 → id 最小；其余行逐一并入保留行。返回合并删除的行数。
    pub fn dedupe_special_use_folders(&self, account_id: i64) -> Result<usize, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT special_use, id FROM folder \
             WHERE account_id = ?1 AND special_use = 'archive' \
             ORDER BY special_use, is_synced DESC, id",
        )?;
        let rows: Vec<(String, i64)> = stmt
            .query_map([account_id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .flatten()
            .collect();
        let mut keep_of: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
        let mut merged = 0usize;
        for (su, id) in rows {
            let keep = *keep_of.entry(su).or_insert(id);
            if id != keep {
                self.merge_folders(keep, id)?;
                merged += 1;
            }
        }
        Ok(merged)
    }

    /// W21 R-20261204-061：同账号同 special_use 的其他行 id（upsert 后合并用；
    /// 排除当前行）。
    pub fn list_other_folder_ids_by_special_use(
        &self,
        account_id: i64,
        special_use: SpecialUse,
        exclude_id: i64,
    ) -> Result<Vec<i64>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id FROM folder WHERE account_id = ?1 AND special_use = ?2 AND id != ?3",
        )?;
        let rows: Vec<i64> = stmt
            .query_map(params![account_id, special_use.as_str(), exclude_id], |r| r.get(0))?
            .flatten()
            .collect();
        Ok(rows)
    }

    pub fn list_folders(&self, account_id: i64) -> Result<Vec<Folder>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, account_id, remote_name, display_name, special_use, uidvalidity, last_uid, \
             highest_modseq, sync_state, is_synced, sort_order, parent_id, is_protected, \
             delimiter, is_selectable, is_noinferiors \
             FROM folder WHERE account_id = ?1 ORDER BY sort_order, id",
        )?;
        let rows = stmt.query_map([account_id], |r| {
            Ok(Folder {
                id: r.get(0)?,
                account_id: r.get(1)?,
                remote_name: r.get(2)?,
                display_name: r.get(3)?,
                special_use: r.get::<_, Option<String>>(4)?.and_then(|s| SpecialUse::from_db(&s)),
                uidvalidity: r.get(5)?,
                last_uid: r.get(6)?,
                highest_modseq: r.get(7)?,
                sync_state: r.get(8)?,
                is_synced: r.get::<_, i64>(9)? != 0,
                sort_order: r.get(10)?,
                parent_id: r.get(11)?,
                is_protected: r.get::<_, i64>(12)? != 0,
                delimiter: r.get(13)?,
                is_selectable: r.get::<_, i64>(14)? != 0,
                is_noinferiors: r.get::<_, i64>(15)? != 0,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn get_folder(&self, id: i64) -> Result<Option<Folder>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, account_id, remote_name, display_name, special_use, uidvalidity, last_uid, \
             highest_modseq, sync_state, is_synced, sort_order, parent_id, is_protected, \
             delimiter, is_selectable, is_noinferiors FROM folder WHERE id = ?1",
        )?;
        Ok(stmt.query_row([id], |r| {
            Ok(Folder {
                id: r.get(0)?,
                account_id: r.get(1)?,
                remote_name: r.get(2)?,
                display_name: r.get(3)?,
                special_use: r.get::<_, Option<String>>(4)?.and_then(|s| SpecialUse::from_db(&s)),
                uidvalidity: r.get(5)?,
                last_uid: r.get(6)?,
                highest_modseq: r.get(7)?,
                sync_state: r.get(8)?,
                is_synced: r.get::<_, i64>(9)? != 0,
                sort_order: r.get(10)?,
                parent_id: r.get(11)?,
                is_protected: r.get::<_, i64>(12)? != 0,
                delimiter: r.get(13)?,
                is_selectable: r.get::<_, i64>(14)? != 0,
                is_noinferiors: r.get::<_, i64>(15)? != 0,
            })
        }).optional()?)
    }

    /// W12 R-20261204-011：创建自定义文件夹（可嵌套于 parent；parent 须属同账号）。
    pub fn create_folder(
        &self,
        account_id: i64,
        remote_name: &str,
        display_name: &str,
        parent_id: Option<i64>,
    ) -> Result<i64, StoreError> {
        if let Some(pid) = parent_id {
            let ok: bool = self
                .conn
                .query_row(
                    "SELECT account_id = ?2 FROM folder WHERE id = ?1",
                    params![pid, account_id],
                    |r| r.get(0),
                )
                .optional()?
                .unwrap_or(false);
            if !ok {
                return Err(StoreError::Config("parent 文件夹不存在或跨账号".into()));
            }
        }
        self.conn.execute(
            "INSERT INTO folder(account_id, remote_name, display_name, parent_id, is_protected, sort_order) \
             VALUES (?1,?2,?3,?4,0,(SELECT COALESCE(MAX(sort_order),0)+1 FROM folder WHERE account_id=?1))",
            params![account_id, remote_name, display_name, parent_id],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// W12 R-20261204-010：本地改名（显示名 + 可选远端名；保护夹禁改远端名）。
    pub fn rename_folder(
        &self,
        id: i64,
        display_name: &str,
        remote_name: Option<&str>,
    ) -> Result<(), StoreError> {
        let f = self.get_folder(id)?.ok_or(StoreError::NotFound(format!("folder {id}")))?;
        if f.is_protected && remote_name.is_some() && remote_name != Some(f.remote_name.as_str()) {
            return Err(StoreError::Config("默认文件夹不可改远端名".into()));
        }
        match remote_name {
            Some(rn) => {
                self.conn.execute(
                    "UPDATE folder SET display_name = ?2, remote_name = ?3 WHERE id = ?1",
                    params![id, display_name, rn],
                )?;
            }
            None => {
                self.conn.execute(
                    "UPDATE folder SET display_name = ?2 WHERE id = ?1",
                    params![id, display_name],
                )?;
            }
        }
        Ok(())
    }

    /// W12 R-20261204-010：本地删除（保护夹拒绝；含子文件夹一并删 + 消息级联）。
    /// 返回删除的文件夹 id 列表（含子树；门面据此同步远端）。
    /// R-20261204-091：内部改走 plan/execute 两段（FK 级联修复），本方法保留
    /// 既有签名（既有测试/调用零破坏）。
    pub fn delete_folder(&self, id: i64) -> Result<Vec<i64>, StoreError> {
        let plan = self.plan_folder_delete(id)?;
        self.execute_folder_delete(&plan.folder_ids)?;
        Ok(plan.folder_ids)
    }

    /// R-20261204-091 第①段：删除计划收集（只读，不落删除）。
    /// 保护夹拒绝；子树 = parent_id BFS ∪ 路径式前缀补集（`parent/` 前缀的历史
    /// 建链夹，W24 R-060 路径式子夹语义）——两路合并去重，父夹在首位。
    pub fn plan_folder_delete(&self, id: i64) -> Result<FolderDeletePlan, StoreError> {
        let f = self.get_folder(id)?.ok_or(StoreError::NotFound(format!("folder {id}")))?;
        if f.is_protected {
            return Err(StoreError::Config(
                "默认文件夹（收件箱/草稿/已发送/已删除/垃圾）不可删除".into(),
            ));
        }
        let mut ids = vec![f.id];
        let mut names = vec![f.remote_name.clone()];
        // ① parent_id BFS（嵌套建链子夹）
        let mut i = 0usize;
        while i < ids.len() {
            let mut stmt = self.conn.prepare("SELECT id FROM folder WHERE parent_id = ?1")?;
            let kids: Vec<i64> = stmt
                .query_map([ids[i]], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            ids.extend(kids);
            i += 1;
        }
        // ② 路径式前缀补集：`<父 remote_name>/` 前缀（含多级；parent_id 未建链的
        //    历史夹也可回收）。逐前缀 LIKE 查询，新命中夹的名字继续作为前缀展开。
        let acc = f.account_id;
        let mut i = 0usize;
        while i < names.len() {
            let prefix = format!("{}/%", names[i]);
            let mut stmt = self.conn.prepare(
                "SELECT id, remote_name FROM folder \
                 WHERE account_id = ?1 AND remote_name LIKE ?2",
            )?;
            let hits: Vec<(i64, String)> = stmt
                .query_map(params![acc, prefix], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?;
            for (hid, hname) in hits {
                if !ids.contains(&hid) {
                    ids.push(hid);
                    names.push(hname);
                }
            }
            i += 1;
        }
        Ok(FolderDeletePlan {
            account_id: acc,
            folder_ids: ids,
            remote_names: names,
        })
    }

    /// R-20261204-091 第②段：事务内级联删除（FK 依赖序）。
    /// 依赖序：sync_op → message_label → attachment → message → 孤儿 thread →
    /// folder。附件/正文/raw 的 blob_ref 收集返回（文件本体由调用方经
    /// BlobStore::remove 清理，DB 事务与文件系统操作解耦——delete_account_cascade
    /// 同模式）。FOREIGN KEY 真根因（attachment/sync_op/message_label 引用未清）
    /// 在此闭环。
    pub fn execute_folder_delete(&self, doomed_ids: &[i64]) -> Result<Vec<String>, StoreError> {
        if doomed_ids.is_empty() {
            return Ok(Vec::new());
        }
        // IN 列表占位（id 来自本库 folder 表主键，数值安全）。
        // 注意：嵌套 IN（sync_op 的 folder 直引 + message 间引）占位翻倍，参数随行。
        let ph = doomed_ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
        let in_folders = format!("folder_id IN ({ph})");
        let in_messages = format!("message_id IN (SELECT id FROM message WHERE {in_folders})");
        let in_folders_twice = format!(
            "folder_id IN ({ph}) OR message_id IN (SELECT id FROM message WHERE {in_folders})"
        );
        let mut blob_refs: Vec<String> = Vec::new();
        let params: Vec<i64> = doomed_ids.to_vec();
        let params_twice: Vec<i64> = [params.as_slice(), params.as_slice()].concat();
        self.conn.execute_batch("BEGIN IMMEDIATE")?;
        let r = (|| -> Result<(), StoreError> {
            let mut collect = |sql: String, ps: &[i64]| -> Result<(), StoreError> {
                let mut stmt = self.conn.prepare(&sql)?;
                let rows = stmt.query_map(rusqlite::params_from_iter(ps.iter()), |r| {
                    r.get::<_, String>(0)
                })?;
                for v in rows {
                    let v = v?;
                    if !v.is_empty() && !blob_refs.contains(&v) {
                        blob_refs.push(v);
                    }
                }
                Ok(())
            };
            // blob_ref 收集（删行前取）：raw / body_html / 附件
            collect(
                format!("SELECT raw_ref FROM message WHERE {in_folders} AND raw_ref IS NOT NULL"),
                &params,
            )?;
            collect(
                format!(
                    "SELECT body_html_ref FROM message WHERE {in_folders} AND body_html_ref IS NOT NULL"
                ),
                &params,
            )?;
            collect(
                format!(
                    "SELECT a.blob_ref FROM attachment a JOIN message m ON a.message_id = m.id \
                     WHERE a.blob_ref != '' AND m.{in_folders}"
                ),
                &params,
            )?;
            // FK 依赖序删除
            self.conn.execute(
                // sync_op 双引用：folder_id 直引 + message_id 间引（占位×2）
                &format!("DELETE FROM sync_op WHERE {in_folders_twice}"),
                rusqlite::params_from_iter(params_twice.iter()),
            )?;
            self.conn.execute(
                &format!("DELETE FROM message_label WHERE {in_messages}"),
                rusqlite::params_from_iter(params.iter()),
            )?;
            self.conn.execute(
                &format!("DELETE FROM attachment WHERE {in_messages}"),
                rusqlite::params_from_iter(params.iter()),
            )?;
            self.conn.execute(
                &format!("DELETE FROM message WHERE {in_folders}"),
                rusqlite::params_from_iter(params.iter()),
            )?;
            // 孤儿 thread 清理（该账号内已无任何消息引用的会话行）
            self.conn.execute(
                "DELETE FROM thread WHERE account_id = (\
                   SELECT account_id FROM folder WHERE id = ?1 LIMIT 1\
                 ) AND id NOT IN (\
                   SELECT DISTINCT thread_id FROM message WHERE account_id = (\
                     SELECT account_id FROM folder WHERE id = ?1 LIMIT 1\
                   )\
                 )",
                [doomed_ids[0]],
            )?;
            // 先解除 doomed 内部 parent_id 引用（migration v3：folder.parent_id
            // REFERENCES folder(id)——子夹引用父夹，先置 NULL 再删（第二真根因）
            self.conn.execute(
                &format!("UPDATE folder SET parent_id = NULL WHERE id IN ({ph})"),
                rusqlite::params_from_iter(params.iter()),
            )?;
            // R-20261204-099④：级联补全——再解除**全部存活夹**对 doomed 集的
            // parent_id 引用（plan BFS ∪ 路径前缀双路收集之外的盲区形态：历史
            // 改名/未建链悬挂引用——验收方真实库 333 FOREIGN KEY 残留场景兜底）。
            self.conn.execute(
                &format!("UPDATE folder SET parent_id = NULL WHERE parent_id IN ({ph})"),
                rusqlite::params_from_iter(params.iter()),
            )?;
            for fid in doomed_ids {
                self.conn.execute("DELETE FROM folder WHERE id = ?1", [fid])?;
            }
            Ok(())
        })();
        match r {
            Ok(()) => self.conn.execute_batch("COMMIT")?,
            Err(e) => {
                let _ = self.conn.execute_batch("ROLLBACK");
                return Err(e);
            }
        }
        Ok(blob_refs)
    }

    /// W12 R-20261204-011：special_use 映射编辑（账号级 special_use→remote_name
    /// 绑定 = folder.special_use 列可编辑；remote_name 不变）。
    /// W14 R-20261204-047：映射保存联动 display_name（中文显示名落库——
    /// UI 左栏显示 displayName，映射后中文即时可见）。
    pub fn set_folder_special_use(
        &self,
        id: i64,
        special_use: Option<SpecialUse>,
        display_name: Option<&str>,
    ) -> Result<(), StoreError> {
        match display_name {
            Some(dn) if !dn.trim().is_empty() => {
                self.conn.execute(
                    "UPDATE folder SET special_use = ?2, display_name = ?3 WHERE id = ?1",
                    params![id, special_use.map(|s| s.as_str()), dn.trim()],
                )?;
            }
            _ => {
                self.conn.execute(
                    "UPDATE folder SET special_use = ?2 WHERE id = ?1",
                    params![id, special_use.map(|s| s.as_str())],
                )?;
            }
        }
        Ok(())
    }

    /// W12 R-20261204-010：文件夹全部已读（本地批量 SEEN）——返回受影响行数
    /// （sync_op 入队与远端 STORE 由门面编排）。
    pub fn mark_folder_read(&self, folder_id: i64) -> Result<i64, StoreError> {
        let n = self.conn.execute(
            "UPDATE message SET flags = flags | 1 \
             WHERE folder_id = ?1 AND (flags & 1) = 0",
            [folder_id],
        )?;
        // R-20261204-099⑨：批量后同步 thread.unread_count 投影列——原实现只改
        // message.flags，thread 表投影全旧（list_threads 读 t.unread_count）→
        // 列表徽章/未读态纹丝不动 = 验收方实测「文件夹全部已读无效」根因。
        self.refresh_thread_unread_projection(folder_id)?;
        Ok(n as i64)
    }

    /// 文件夹全部未读（R-20261204-090⑤：下级自定义夹「全部未读」；清 SEEN 位）。
    /// R-20261204-099⑨：同 mark_folder_read 补 thread.unread_count 投影同步。
    pub fn mark_folder_unread(&self, folder_id: i64) -> Result<i64, StoreError> {
        let n = self.conn.execute(
            "UPDATE message SET flags = flags & ~1 \
             WHERE folder_id = ?1 AND (flags & 1) = 1",
            [folder_id],
        )?;
        self.refresh_thread_unread_projection(folder_id)?;
        Ok(n as i64)
    }

    /// R-20261204-099⑨：按 folder 内消息重算会话未读投影（与单封 set_message_flags
    /// 链的 `unread_count = (SELECT count(*) ...)` 同口径：orphaned=0 且 SEEN 位清零）。
    fn refresh_thread_unread_projection(&self, folder_id: i64) -> Result<(), StoreError> {
        self.conn.execute(
            "UPDATE thread SET unread_count = (\
               SELECT COUNT(*) FROM message m \
               WHERE m.thread_id = thread.id AND m.orphaned = 0 AND (m.flags & 1) = 0\
             ) WHERE id IN (\
               SELECT DISTINCT thread_id FROM message WHERE folder_id = ?1\
             )",
            [folder_id],
        )?;
        Ok(())
    }

    /// W12 R-20261204-010：邮件统计聚合——账号总数/库内占用（正文+附件解码字节）
    /// + 各文件夹 (id, 名称, 邮件数, 字节) 表格（blobs 另存占用不在本轮口径）。
    pub fn folder_stats(
        &self,
        account_id: i64,
    ) -> Result<(i64, i64, Vec<(i64, String, i64, i64)>), StoreError> {
        let (total, bytes): (i64, i64) = self.conn.query_row(
            "SELECT COUNT(*), \
             COALESCE(SUM(LENGTH(CAST(m.body_text AS BLOB)) + \
               (SELECT COALESCE(SUM(a.size),0) FROM attachment a WHERE a.message_id = m.id)), 0) \
             FROM message m WHERE m.account_id = ?1 AND m.orphaned = 0",
            [account_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let mut stmt = self.conn.prepare(
            "SELECT f.id, f.display_name, COUNT(m.id), \
             COALESCE(SUM(LENGTH(CAST(m.body_text AS BLOB)) + \
               (SELECT COALESCE(SUM(a.size),0) FROM attachment a WHERE a.message_id = m.id)), 0) \
             FROM folder f LEFT JOIN message m ON m.folder_id = f.id AND m.orphaned = 0 \
             WHERE f.account_id = ?1 GROUP BY f.id ORDER BY f.sort_order, f.id",
        )?;
        let rows = stmt
            .query_map([account_id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok((total, bytes, rows))
    }

    /// W12 R-20261204-010：导入 .eml 原文入库。
    /// W14 R-20261204-053 修复：改走 insert_message 统一入口（原手写 INSERT 缺
    /// thread_id → W13 加严 NOT NULL 约束必败；insert_message 经 thread_for 自动
    /// 会话归并 + snippet/fts 派生）。导入即已读（SEEN）；APPEND 上行由门面编排
    /// sync_op。返回新 message id。
    pub fn insert_imported_eml(
        &self,
        account_id: i64,
        folder_id: i64,
        raw: &[u8],
    ) -> Result<i64, StoreError> {
        let parsed = jmail_mail::parse_eml(raw)
            .ok_or_else(|| StoreError::Config("EML 解析失败（非合法 RFC822）".into()))?;
        let uid = self
            .conn
            .query_row(
                "SELECT COALESCE(MAX(uid), 0) + 1 FROM message WHERE folder_id = ?1",
                [folder_id],
                |r| r.get(0),
            )
            .unwrap_or(1);
        let received_at = if parsed.received_at > 0 { parsed.received_at } else { jmail_model::now_epoch_ms() };
        let new = NewMessage {
            uuid: jmail_model::new_ulid(),
            account_id,
            folder_id,
            uid,
            uidvalidity: 1,
            message_id: parsed.message_id,
            in_reply_to: parsed.in_reply_to,
            refs_json: parsed.refs_json,
            subject: Some(parsed.subject.clone()),
            from_text: parsed.from_text,
            recipients: parsed.recipients,
            body_text: parsed.body_text,
            received_at,
            size: raw.len() as i64,
            flags: 1, // SEEN
            fetch_state: jmail_model::FetchState::Full,
            ..Default::default()
        };
        match self.insert_message(&new)? {
            crate::InsertOutcome::Inserted(id) => Ok(id),
            crate::InsertOutcome::DedupFlagsUpdated(id) => Ok(id),
        }
    }

    pub fn update_folder_progress(
        &self,
        id: i64,
        uidvalidity: i64,
        last_uid: i64,
        highest_modseq: i64,
        is_synced: bool,
    ) -> Result<usize, StoreError> {
        Ok(self.conn.execute(
            "UPDATE folder SET uidvalidity=?2, last_uid=?3, highest_modseq=?4, is_synced=?5 WHERE id=?1",
            params![id, uidvalidity, last_uid, highest_modseq, is_synced as i64],
        )?)
    }

    /// R-20261204-103⑪（W35 追加）：只更新 is_synced 单列——sync_op 回放
    /// create_folder/move/copy 成功（远端目标态已确认落地）后置位，无需覆盖
    /// uidvalidity/last_uid/highest_modseq（那些由收取轮 LIST/SELECT 权威回写）。
    /// 此前回放成功不动标志 → 本地先行夹在收取轮 LIST 未刷出的窗口里
    /// is_synced 恒 false（W35 实证 L2/L3 两轮收取后仍未同步呈现）。
    pub fn set_folder_synced(&self, id: i64, synced: bool) -> Result<usize, StoreError> {
        Ok(self.conn.execute(
            "UPDATE folder SET is_synced = ?2 WHERE id = ?1",
            params![id, synced as i64],
        )?)
    }

    pub fn set_folder_sync_state(&self, id: i64, st: &FolderSyncState) -> Result<(), StoreError> {
        self.conn.execute(
            "UPDATE folder SET sync_state = ?2 WHERE id = ?1",
            params![id, serde_json::to_string(st).expect("sync_state json")],
        )?;
        Ok(())
    }

    /// P0 R2 热修（2026-12-22）：目标夹标记 needs_resync——move 远端 COPY 已成功
    /// 但本地 uid 回写撞 UNIQUE(folder_id,uid,uidvalidity) 降级为无 uid 迁移时
    /// 置位（sync_state JSON 追加，无 schema 变更）；同步引擎/诊断据此强制收敛
    /// 该夹（行已落位，uid 由同步按 message_id 归位）。其余 sync_state 字段保留。
    pub fn mark_folder_resync(&self, folder_id: i64) -> Result<(), StoreError> {
        let raw: String = self.conn.query_row(
            "SELECT sync_state FROM folder WHERE id = ?1",
            [folder_id],
            |r| r.get(0),
        )?;
        let mut st: FolderSyncState =
            serde_json::from_str(&raw).unwrap_or_default();
        st.needs_resync = Some(true);
        self.set_folder_sync_state(folder_id, &st)
    }

    // ── 会话归并 ────────────────────────────────────────────

    /// 会话分配：References/In-Reply-To 精确归并 → 同账户同规范主题 → 新建。
    fn thread_for(
        &self,
        account_id: i64,
        in_reply_to: Option<&str>,
        refs_json: Option<&str>,
        norm_subj: &str,
    ) -> Result<i64, StoreError> {
        let mut parent_ids: Vec<String> = Vec::new();
        if let Some(r) = refs_json {
            if let Ok(v) = serde_json::from_str::<Vec<String>>(r) {
                parent_ids.extend(v);
            }
        }
        if let Some(irt) = in_reply_to {
            if !irt.trim().is_empty() {
                parent_ids.push(irt.to_string());
            }
        }
        for pid in &parent_ids {
            if let Some(tid) = self
                .conn
                .query_row(
                    "SELECT thread_id FROM message WHERE account_id = ?1 AND message_id = ?2 AND orphaned = 0 LIMIT 1",
                    params![account_id, pid],
                    |r| r.get(0),
                )
                .optional()?
            {
                return Ok(tid);
            }
        }
        if !norm_subj.is_empty() {
            if let Some(tid) = self
                .conn
                .query_row(
                    "SELECT id FROM thread WHERE account_id = ?1 AND norm_subject = ?2 ORDER BY last_at DESC LIMIT 1",
                    params![account_id, norm_subj],
                    |r| r.get(0),
                )
                .optional()?
            {
                return Ok(tid);
            }
        }
        self.conn.execute(
            "INSERT INTO thread(account_id, norm_subject) VALUES (?1, ?2)",
            params![account_id, norm_subj],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// thread 计数重算（message_count/unread/first/last/root，仅非 orphaned）。
    pub fn recompute_thread(&self, thread_id: i64) -> Result<(), StoreError> {
        self.conn.execute(
            "UPDATE thread SET \
               message_count = (SELECT count(*) FROM message WHERE thread_id = ?1 AND orphaned = 0), \
               unread_count = (SELECT count(*) FROM message WHERE thread_id = ?1 AND orphaned = 0 AND (flags & 1) = 0), \
               first_at = COALESCE((SELECT min(received_at) FROM message WHERE thread_id = ?1 AND orphaned = 0), 0), \
               last_at = COALESCE((SELECT max(received_at) FROM message WHERE thread_id = ?1 AND orphaned = 0), 0), \
               root_message_id = (SELECT id FROM message WHERE thread_id = ?1 AND orphaned = 0 ORDER BY received_at ASC, id ASC LIMIT 1) \
             WHERE id = ?1",
            [thread_id],
        )?;
        Ok(())
    }

    // ── 邮件 ────────────────────────────────────────────────

    /// 插入邮件（分词 + 摘要派生 + 会话归并 + 计数重算）；同代 (folder_id, uid) 命中 → 仅更新标志。
    /// 谓词带 `uidvalidity` 且排除 orphaned：UIDVALIDITY 变更后的旧代行不拦截新代重拉（D-13）。
    pub fn insert_message(&self, m: &NewMessage) -> Result<InsertOutcome, StoreError> {
        let existing: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM message WHERE folder_id = ?1 AND uid = ?2 AND uidvalidity = ?3 AND orphaned = 0",
                params![m.folder_id, m.uid, m.uidvalidity],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(id) = existing {
            let now = now_epoch_ms();
            self.conn.execute(
                "UPDATE message SET flags = ?2, flags_changed_at = ?3, updated_at = ?3 WHERE id = ?1",
                params![id, m.flags, now],
            )?;
            self.conn
                .query_row("SELECT thread_id FROM message WHERE id = ?1", [id], |r| r.get::<_, i64>(0))
                .map_err(StoreError::Sql)
                .and_then(|tid| self.recompute_thread(tid))?;
            return Ok(InsertOutcome::DedupFlagsUpdated(id));
        }

        let subject = m.subject.clone().unwrap_or_default();
        let fts_tokens = tokenize::build_fts_tokens(&[subject.as_str(), &m.from_text, &m.recipients, &m.body_text]);
        let snippet = if m.snippet_text.is_empty() {
            derive_snippet(&m.body_text)
        } else {
            m.snippet_text.clone()
        };
        // 反钓鱼风险位（07 §12）：入库即评估并**单调累积**（调用方已算的位不清零）。
        // 链接文字一致性需要 HTML（store 无 blob 通道）→ 由收信链在 to_new_message
        // 里带 html 计算后经 m.risk_flags 传入；此处覆盖可用信号（显示名/Reply-To/
        // Authentication-Results/正文文本）。
        let risk_flags = m.risk_flags | self.compute_message_risk(
            &m.from_text,
            m.reply_to_json.as_deref(),
            m.auth_results.as_deref(),
            None,
            &[],
        );
        let norm_subj = jmail_mail::normalize_subject(&subject);
        let thread_id = self.thread_for(m.account_id, m.in_reply_to.as_deref(), m.refs_json.as_deref(), &norm_subj)?;
        let now = now_epoch_ms();
        self.conn.execute(
            "INSERT INTO message(uuid, account_id, folder_id, uid, uidvalidity, modseq, message_id, \
              in_reply_to, refs, subject, from_text, recipients, body_text, snippet_text, fts_tokens, \
              from_json, to_json, cc_json, bcc_json, reply_to_json, sent_at, received_at, size, flags, \
              has_attachments, body_html_ref, raw_ref, thread_id, fetch_state, risk_flags, auth_results, \
              flags_changed_at, orphaned, created_at, updated_at) \
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28,?29,?30,?31,NULL,0,?32,?32)",
            params![
                m.uuid,
                m.account_id,
                m.folder_id,
                m.uid,
                m.uidvalidity,
                m.modseq,
                m.message_id,
                m.in_reply_to,
                m.refs_json,
                m.subject,
                m.from_text,
                m.recipients,
                m.body_text,
                snippet,
                fts_tokens,
                m.from_json,
                m.to_json,
                m.cc_json,
                m.bcc_json,
                m.reply_to_json,
                m.sent_at,
                m.received_at,
                m.size,
                m.flags,
                m.has_attachments,
                m.body_html_ref,
                m.raw_ref,
                thread_id,
                m.fetch_state.as_str(),
                risk_flags,
                m.auth_results,
                now
            ],
        )?;
        let id = self.conn.last_insert_rowid();
        self.recompute_thread(thread_id)?;
        Ok(InsertOutcome::Inserted(id))
    }

    /// 该代（folder_id, uid, uidvalidity）是否已有邮件行（R-20261211-021 POP3 同步预检）。
    ///
    /// 与 `insert_message` 的去重谓词**逐字一致**（同代 + 非 orphaned）——POP3 链
    /// 用它避免对已入库邮件重复 `RETR`（07 §4：POP3 无按需正文，RETR 是全量下载）。
    /// 只读、单行查询，不改变任何写入语义。
    pub fn message_uid_exists(
        &self,
        folder_id: i64,
        uid: i64,
        uidvalidity: i64,
    ) -> Result<bool, StoreError> {
        let n: i64 = self.conn.query_row(
            "SELECT count(*) FROM message WHERE folder_id = ?1 AND uid = ?2 AND uidvalidity = ?3 AND orphaned = 0",
            params![folder_id, uid, uidvalidity],
            |r| r.get(0),
        )?;
        Ok(n > 0)
    }

    /// 账户内是否已有该 Message-ID 的邮件（R-20261211-021：POP3 `TOP n 0` 预检）。
    ///
    /// POP3 的邮件序号会随服务器侧删除整体前移，Message-ID 是跨会话最可靠的
    /// 「这封已经收过」信号（与 `insert_message` 的去重互补：后者按 uid 幂等）。
    /// 只读、单行查询；`message_id` 空串恒 false（无 ID 头不参与预检）。
    pub fn message_id_exists(&self, account_id: i64, message_id: &str) -> Result<bool, StoreError> {
        if message_id.trim().is_empty() {
            return Ok(false);
        }
        let n: i64 = self.conn.query_row(
            "SELECT count(*) FROM message WHERE account_id = ?1 AND message_id = ?2 AND orphaned = 0",
            params![account_id, message_id],
            |r| r.get(0),
        )?;
        Ok(n > 0)
    }

    /// 正文按需补抓（先头后体，02 §5.2）：更新正文/摘要/token，FTS 经 UPDATE 触发器重索引。
    pub fn update_message_body(
        &self,
        id: i64,
        body_text: &str,
        snippet_text: &str,
        fetch_state: FetchState,
    ) -> Result<(), StoreError> {
        let subject: Option<String> = self
            .conn
            .query_row("SELECT subject FROM message WHERE id = ?1", [id], |r| r.get(0))
            .optional()?
            .flatten();
        let (from_text, recipients): (String, String) = self.conn.query_row(
            "SELECT from_text, recipients FROM message WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let tokens = tokenize::build_fts_tokens(&[
            subject.as_deref().unwrap_or(""),
            &from_text,
            &recipients,
            body_text,
        ]);
        let snippet = if snippet_text.is_empty() { derive_snippet(body_text) } else { snippet_text.to_string() };
        let now = now_epoch_ms();
        self.conn.execute(
            "UPDATE message SET body_text=?2, snippet_text=?3, fts_tokens=?4, fetch_state=?5, updated_at=?6 WHERE id=?1",
            params![id, body_text, snippet, tokens, fetch_state.as_str(), now],
        )?;
        // 正文落库后重算风险位（正文到位 = 重新评估时机；单调累积不清位）。
        let _ = self.refresh_message_risk(id)?;
        Ok(())
    }

    pub fn get_message(&self, id: i64) -> Result<Option<Message>, StoreError> {
        let sql = format!("SELECT {MESSAGE_COLS} FROM message WHERE id = ?1");
        Ok(self.conn.query_row(&sql, [id], |r| message_from_row(r)).optional()?)
    }

    pub fn list_messages(&self, folder_id: i64, offset: i64, limit: i64) -> Result<Vec<Message>, StoreError> {
        let sql = format!(
            "SELECT {MESSAGE_COLS} FROM message WHERE folder_id = ?1 AND orphaned = 0 \
             ORDER BY received_at DESC, uid DESC LIMIT ?2 OFFSET ?3"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![folder_id, limit, offset], |r| message_from_row(r))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_message_flags(&self, id: i64, flags: i64) -> Result<usize, StoreError> {
        let now = now_epoch_ms();
        let n = self.conn.execute(
            "UPDATE message SET flags = ?2, flags_changed_at = ?3, updated_at = ?3 WHERE id = ?1",
            params![id, flags, now],
        )?;
        if let Some(tid) = self
            .conn
            .query_row("SELECT thread_id FROM message WHERE id = ?1", [id], |r| r.get::<_, i64>(0))
            .optional()?
        {
            self.recompute_thread(tid)?;
        }
        Ok(n)
    }

    /// 会话内邮件卡堆叠（01 §3.2 完整体）：时间正序，排除 orphaned（M1-W3 门面用例）。
    pub fn list_thread_messages(
        &self,
        thread_id: i64,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<Message>, StoreError> {
        let sql = format!(
            "SELECT {MESSAGE_COLS} FROM message WHERE thread_id = ?1 AND orphaned = 0 \
             ORDER BY received_at ASC, uid ASC LIMIT ?2 OFFSET ?3"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![thread_id, limit, offset], |r| message_from_row(r))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// HTML 正文引用落库（同步侧 HTML part 存 blobs 后回填，M1-W3）。
    pub fn update_message_html_ref(&self, id: i64, html_ref: Option<&str>) -> Result<usize, StoreError> {
        Ok(self.conn.execute(
            "UPDATE message SET body_html_ref = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, html_ref, now_epoch_ms()],
        )?)
    }

    /// 取一封邮件的 blob 引用（正文/HTML/raw 三个引用；附件引用用 list_attachments）。
    pub fn message_blob_refs(&self, id: i64) -> Result<Vec<String>, StoreError> {
        let m = self
            .get_message(id)?
            .ok_or_else(|| StoreError::NotFound(format!("message {id}")))?;
        let mut out = Vec::new();
        for v in [m.raw_ref, m.body_html_ref] {
            if let Some(v) = v {
                if !v.is_empty() && !out.contains(&v) {
                    out.push(v);
                }
            }
        }
        Ok(out)
    }

    /// UIDVALIDITY 变更 → 旧代置 orphaned（D-13；只读保留 30 天由清理任务执行）。
    /// 返回 (受影响行数, 需重算的 thread 列表——已重算)。
    pub fn mark_orphaned_generation(
        &self,
        folder_id: i64,
        uidvalidity: i64,
    ) -> Result<(usize, Vec<i64>), StoreError> {
        let now = now_epoch_ms();
        let n = self.conn.execute(
            "UPDATE message SET orphaned = 1, updated_at = ?2 WHERE folder_id = ?1 AND uidvalidity = ?3 AND orphaned = 0",
            params![folder_id, now, uidvalidity],
        )?;
        let mut threads = Vec::new();
        {
            let mut stmt = self.conn.prepare(
                "SELECT DISTINCT thread_id FROM message WHERE folder_id = ?1 AND uidvalidity = ?2",
            )?;
            let rows = stmt.query_map(params![folder_id, uidvalidity], |r| r.get(0))?;
            for r in rows {
                threads.push(r?);
            }
        }
        for t in &threads {
            self.recompute_thread(*t)?;
        }
        Ok((n, threads))
    }

    /// R-20261203-018：写入附件元数据（part_path = IMAP BODY[part] 路径；
    /// cte = 部件传输编码）。附件正文不落 blob（blob_ref=''），按需下载
    /// FETCH BODY[part] 后回填。
    pub fn insert_attachment(
        &self,
        message_id: i64,
        filename: &str,
        mime_type: &str,
        size: i64,
        content_id: Option<&str>,
        is_inline: bool,
        part_path: &str,
        cte: &str,
    ) -> Result<i64, StoreError> {
        self.conn.execute(
            "INSERT INTO attachment(message_id, filename, mime_type, size, content_id, is_inline, blob_ref, part_path, cte) \
             VALUES (?1,?2,?3,?4,?5,?6,'',?7,?8)",
            params![message_id, filename, mime_type, size, content_id, is_inline as i64, part_path, cte],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// R-20261203-018：批量替换一封邮件的附件行（存量懒式补提取幂等：先清后插）。
    pub fn replace_attachments(
        &self,
        message_id: i64,
        atts: &[jmail_mail::ExtractedAttachment],
    ) -> Result<usize, StoreError> {
        self.conn.execute("DELETE FROM attachment WHERE message_id = ?1", [message_id])?;
        for a in atts {
            self.insert_attachment(
                message_id,
                &a.filename,
                &a.mime_type,
                a.size,
                a.content_id.as_deref(),
                a.is_inline,
                &a.part_path,
                &a.cte,
            )?;
        }
        // 危险附件位（07 §12 ⑤）：附件行是唯一权威来源 → 替换后立即重算并累积。
        let _ = self.refresh_message_risk(message_id)?;
        Ok(atts.len())
    }

    pub fn list_attachments(&self, message_id: i64) -> Result<Vec<Attachment>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, message_id, filename, mime_type, size, content_id, is_inline, blob_ref, part_path, cte \
             FROM attachment WHERE message_id = ?1 ORDER BY id",
        )?;
        let rows = stmt.query_map([message_id], |r| {
            Ok(Attachment {
                id: r.get(0)?,
                message_id: r.get(1)?,
                filename: r.get(2)?,
                mime_type: r.get(3)?,
                size: r.get(4)?,
                content_id: r.get(5)?,
                is_inline: r.get::<_, i64>(6)? != 0,
                blob_ref: r.get(7)?,
                part_path: r.get(8)?,
                cte: r.get(9)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// R-20261203-018：单附件行读取（download_attachment 用）。
    pub fn get_attachment(&self, id: i64) -> Result<Option<Attachment>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, message_id, filename, mime_type, size, content_id, is_inline, blob_ref, part_path, cte \
             FROM attachment WHERE id = ?1",
        )?;
        let mut rows = stmt.query_map([id], |r| {
            Ok(Attachment {
                id: r.get(0)?,
                message_id: r.get(1)?,
                filename: r.get(2)?,
                mime_type: r.get(3)?,
                size: r.get(4)?,
                content_id: r.get(5)?,
                is_inline: r.get::<_, i64>(6)? != 0,
                blob_ref: r.get(7)?,
                part_path: r.get(8)?,
                cte: r.get(9)?,
            })
        })?;
        rows.next().transpose().map_err(StoreError::from)
    }

    /// R-20261203-018：按需下载后回填 blob 引用（下次离线可直接读盘）。
    pub fn update_attachment_blob_ref(&self, id: i64, blob_ref: &str) -> Result<usize, StoreError> {
        Ok(self.conn.execute(
            "UPDATE attachment SET blob_ref = ?2 WHERE id = ?1",
            params![id, blob_ref],
        )?)
    }

    // ── 会话列表 / 搜索 ─────────────────────────────────────

    /// 会话归并列表（D-24 命名 thread）：置顶优先 → 最近活跃；每会话投影最新一封。
    /// R-20261203-026：total_size 内联计算（LENGTH(CAST(body_text AS BLOB)) =
    /// 解码正文 UTF-8 字节数；attachment.size 为 W8 起入库的解码字节，SUM 即附件
    /// 解码总字节；无正文行（LEFT JOIN 空）COALESCE 归零）。
    /// W14 R-20261204-036：folder 过滤——folder_id Some = 仅含该文件夹邮件的会话
    ///（EXISTS 子查询；thread 为账号级聚合，一个会话可能跨文件夹）；None = 账号全量。
    /// W35-F5（R-103① Bug B 真根因）：folder 过滤行的**投影列**（last_message_id/
    /// flags/subject/snippet/total_size…）原取账号级最新一封（跨文件夹）——垃圾夹
    /// 行点击 openThread 用该 id 调 set_message_flags，实际标的是收件箱副本，夹内
    /// 真未读邮件永不被置读（data-w35 冻结库取证：thread 25 账号级投影 mid=40
    /// flags=1，夹内真值 mid=29 flags=8；sync_op #94 残留 = 点击时刻写入了 40）。
    /// 修复：folder 过滤时投影子查询同步限定该夹（行集 EXISTS 语义不变；EXISTS
    /// 已保证夹内至少一封 → LEFT JOIN 恒命中，COALESCE 兜底仅账号级分支生效）。
    pub fn list_threads(
        &self,
        account_id: i64,
        folder_id: Option<i64>,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<ThreadSummary>, StoreError> {
        let (folder_filter, projection_filter) = if folder_id.is_some() {
            (
                "AND EXISTS(SELECT 1 FROM message mm WHERE mm.thread_id = t.id AND mm.folder_id = ?4 AND mm.orphaned = 0)",
                "AND folder_id = ?4",
            )
        } else {
            ("", "")
        };
        let sql = format!(
            "SELECT t.id, t.account_id, t.unread_count, t.message_count, t.is_pinned, t.is_muted, t.last_at, \
              COALESCE(m.id, 0), m.subject, m.from_text, m.snippet_text, COALESCE(m.flags, 0), \
              COALESCE(m.has_attachments, 0), \
              COALESCE(LENGTH(CAST(m.body_text AS BLOB)), 0) \
                + COALESCE((SELECT SUM(size) FROM attachment WHERE message_id = m.id), 0) \
              FROM thread t \
              LEFT JOIN message m ON m.id = ( \
                SELECT id FROM message WHERE thread_id = t.id AND orphaned = 0 {projection_filter} \
                ORDER BY received_at DESC, id DESC LIMIT 1) \
              WHERE t.account_id = ?1 {folder_filter} \
                AND (t.snoozed_until IS NULL OR t.snoozed_until <= {now}) \
              ORDER BY t.is_pinned DESC, t.last_at DESC, t.id DESC \
              LIMIT ?2 OFFSET ?3",
            now = now_epoch_ms()
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = if let Some(fid) = folder_id {
            stmt.query_map(params![account_id, limit, offset, fid], |r| {
                Self::thread_summary_from_row(r)
            })?
            .collect::<rusqlite::Result<_>>()?
        } else {
            stmt.query_map(params![account_id, limit, offset], |r| {
                Self::thread_summary_from_row(r)
            })?
            .collect::<rusqlite::Result<_>>()?
        };
        let mut out: Vec<ThreadSummary> = rows;
        self.repair_legacy_snippets(&mut out);
        Ok(out)
    }

    /// 行 → ThreadSummary（list_threads 与 folder 过滤分支共用投影）。
    fn thread_summary_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<ThreadSummary> {
        Ok(ThreadSummary {
            thread_id: r.get(0)?,
            account_id: r.get(1)?,
            unread_count: r.get(2)?,
            message_count: r.get(3)?,
            is_pinned: r.get::<_, i64>(4)? != 0,
            is_muted: r.get::<_, i64>(5)? != 0,
            last_at: r.get(6)?,
            last_message_id: r.get(7)?,
            // 2026-12-12 修：列表投影此前完全不解 RFC 2047，含 "=?utf-8?B?...?="
            // 的主题在会话列表显示为乱码原文（单封邮件路径有解码兜底，这条漏了）。
            subject: {
                let v: Option<String> = r.get(8)?;
                match v {
                    Some(s) if jmail_mail::has_encoded_words(&s) => Some(jmail_mail::decode_rfc2047(&s)),
                    other => other,
                }
            },
            from_text: {
                let v: String = r.get::<_, Option<String>>(9)?.unwrap_or_default();
                if jmail_mail::has_encoded_words(&v) { jmail_mail::decode_rfc2047(&v) } else { v }
            },
            snippet: r.get::<_, Option<String>>(10)?.unwrap_or_default(),
            flags: r.get(11)?,
            starred: r.get::<_, i64>(11)? & jmail_model::msg_flags::FLAGGED != 0,
            has_attachments: r.get::<_, i64>(12)? != 0,
            total_size: r.get(13)?,
        })
    }

    /// R-20261203-026：单封邮件总大小（解码后总字节）= 正文 UTF-8 字节 +
    /// attachment.size 之和（size 列自 W8 起为解码字节）。search_threads ③ 投影用
    /// （list_threads 走 SQL 内联表达式，同口径）。
    fn message_total_size(&self, message_id: i64, body_len: i64) -> Result<i64, StoreError> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT COALESCE(SUM(size), 0) FROM attachment WHERE message_id = ?1")?;
        let atts: i64 = stmt.query_row([message_id], |r| r.get(0))?;
        Ok(body_len + atts)
    }

    /// 存量源文 snippet 修复（R-20261203-006 W6，列表投影兜底）：snippet 若仍是
    /// MIME 源文形态（W4 入库派生 + 未跑首启迁移的场景），从最新邮件原文二次
    /// 解析后重派生——列表摘要绝不出现 boundary/CTE 头。折叠单行的源文 snippet
    /// 无法直接解析（空格折叠破坏了结构），必须回原文 body_text 恢复。
    fn repair_legacy_snippets(&self, rows: &mut [ThreadSummary]) {
        for t in rows.iter_mut() {
            // W14 R-037：CSS 残留 snippet 兜底——检测扩展后（粘连形态命中）
            // 从最新邮件 body_text 重派生（body_text 经投影自愈/本迁移已清洗）
            let css_dirty = jmail_mail::has_denied_blocks(&t.snippet);
            if !jmail_mail::looks_like_mime_body(&t.snippet) && !css_dirty {
                continue;
            }
            if t.last_message_id <= 0 {
                continue;
            }
            if let Ok(Some(m)) = self.get_message(t.last_message_id) {
                let rp = jmail_mail::reparse_legacy_body(&m.body_text);
                if css_dirty {
                    // CSS 残留路径：body_text 投影自愈清洗后重派生 snippet
                    let source = if jmail_mail::has_denied_blocks(&m.body_text) {
                        jmail_mail::project_plain_text(&m.body_text)
                    } else {
                        m.body_text.clone()
                    };
                    t.snippet = derive_snippet(&source);
                    // 回写库（下次列表直读干净；get_message 读取链亦一致）
                    let _ = self.update_message_body(
                        m.id,
                        &source,
                        "",
                        jmail_model::FetchState::Full,
                    );
                } else {
                    let source = if !jmail_mail::looks_like_mime_body(&rp.text) {
                        rp.text
                    } else {
                        m.body_text
                    };
                    t.snippet = derive_snippet(&source);
                }
            }
        }
    }

    /// W14 R-20261204-036：会话总数（list_threads 同口径；folder 过滤同步）。
    pub fn count_threads(&self, account_id: i64, folder_id: Option<i64>) -> Result<i64, StoreError> {
        let folder_filter = if folder_id.is_some() {
            "AND EXISTS(SELECT 1 FROM message mm WHERE mm.thread_id = t.id AND mm.folder_id = ?2 AND mm.orphaned = 0)"
        } else {
            ""
        };
        let sql = format!(
            "SELECT COUNT(*) FROM thread t WHERE t.account_id = ?1 {folder_filter} \
               AND (t.snoozed_until IS NULL OR t.snoozed_until <= {now})",
            now = now_epoch_ms()
        );
        if let Some(fid) = folder_id {
            self.conn
                .query_row(&sql, params![account_id, fid], |r| r.get(0))
                .map_err(StoreError::from)
        } else {
            self.conn
                .query_row(&sql, params![account_id], |r| r.get(0))
                .map_err(StoreError::from)
        }
    }

    // ── 逐封平铺列表（R-20261221-003 · 0.8.22「会话聚合开关」off 态）──────────
    // 语义：不按 thread 归并，同主题同人邮件各占一行；行身份（thread_id 槽位）=
    // message.id、last_message_id = message.id —— 三端 UI 既有 openThread 路径
    // （getMessage(last_message_id)）零改动即打开单封；message_count 恒 1、
    // unread_count 按该封 flags 投影（未读=1）。列序与 thread_summary_from_row
    // 完全一致，复用其 RFC 2047 解码与 snippet 修复链。

    /// 平铺单封投影 SQL 片段（列序 = thread_summary_from_row 期望；SEEN 位=1）。
    fn flat_message_projection(where_extra: &str) -> String {
        format!(
            "SELECT m.id, m.account_id, \
              CASE WHEN (m.flags & 1) = 0 THEN 1 ELSE 0 END, 1, 0, 0, \
              m.received_at, m.id, m.subject, m.from_text, m.snippet_text, m.flags, m.has_attachments, \
              COALESCE(LENGTH(CAST(m.body_text AS BLOB)), 0) \
                + COALESCE((SELECT SUM(size) FROM attachment WHERE message_id = m.id), 0) \
              FROM message m \
              WHERE m.orphaned = 0 {where_extra}"
        )
    }

    /// 逐封平铺列表：每封邮件独立一行（folder 过滤语义与 list_threads 一致）。
    pub fn list_threads_flat(
        &self,
        account_id: i64,
        folder_id: Option<i64>,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<ThreadSummary>, StoreError> {
        let folder_filter = if folder_id.is_some() { "AND m.folder_id = ?4" } else { "" };
        let sql = format!(
            "{} ORDER BY m.received_at DESC, m.id DESC LIMIT ?2 OFFSET ?3",
            Self::flat_message_projection("AND m.account_id = ?1") + &format!(" {folder_filter}")
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = if let Some(fid) = folder_id {
            stmt.query_map(params![account_id, limit, offset, fid], |r| {
                Self::thread_summary_from_row(r)
            })?
            .collect::<rusqlite::Result<_>>()?
        } else {
            stmt.query_map(params![account_id, limit, offset], |r| {
                Self::thread_summary_from_row(r)
            })?
            .collect::<rusqlite::Result<_>>()?
        };
        let mut out: Vec<ThreadSummary> = rows;
        self.repair_legacy_snippets(&mut out);
        Ok(out)
    }

    /// 逐封平铺总数（list_threads_flat 同口径；folder 过滤同步）。
    pub fn count_threads_flat(&self, account_id: i64, folder_id: Option<i64>) -> Result<i64, StoreError> {
        let sql = if folder_id.is_some() {
            "SELECT COUNT(*) FROM message WHERE account_id = ?1 AND folder_id = ?2 AND orphaned = 0"
        } else {
            "SELECT COUNT(*) FROM message WHERE account_id = ?1 AND orphaned = 0"
        };
        if let Some(fid) = folder_id {
            self.conn
                .query_row(sql, params![account_id, fid], |r| r.get(0))
                .map_err(StoreError::from)
        } else {
            self.conn
                .query_row(sql, params![account_id], |r| r.get(0))
                .map_err(StoreError::from)
        }
    }

    /// 平铺单封投影（按 message.id 取一行；搜索平铺逐行复用）。
    fn flat_summary_for_message(&self, mid: i64) -> Result<Option<ThreadSummary>, StoreError> {
        let sql = format!(
            "{} ORDER BY m.received_at DESC LIMIT 1",
            Self::flat_message_projection("AND m.id = ?1")
        );
        Ok(self
            .conn
            .query_row(&sql, params![mid], |r| Self::thread_summary_from_row(r))
            .optional()?)
    }

    /// 逐封平铺搜索（无会话去重：命中邮件各占一行；snippet 用库内 snippet_text）。
    pub fn search_threads_flat_q(
        &self,
        q: &tokenize::CompiledSearch,
        account_id: Option<i64>,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<ThreadSummary>, StoreError> {
        let hits = self.search_candidates(q, account_id)?;
        let page: Vec<i64> = hits
            .into_iter()
            .skip(offset.max(0) as usize)
            .take(limit.max(0) as usize)
            .map(|(mid, _tid)| mid)
            .collect();
        let mut out = Vec::with_capacity(page.len());
        for mid in page {
            if let Some(t) = self.flat_summary_for_message(mid)? {
                out.push(t);
            }
        }
        self.repair_legacy_snippets(&mut out);
        Ok(out)
    }

    /// 逐封平铺搜索命中数（无去重，命中邮件计数）。
    pub fn count_search_threads_flat_q(
        &self,
        q: &tokenize::CompiledSearch,
        account_id: Option<i64>,
    ) -> Result<i64, StoreError> {
        Ok(self.search_candidates(q, account_id)?.len() as i64)
    }

    /// W14 R-044：附件名命中流（从 match_expr 反拆词，filename LIKE 逐词 OR）——
    /// 与 FTS 命中流并集（全字段覆盖：附件名参与匹配）。
    fn attachment_name_hits(&self, match_expr: &str) -> Vec<(i64, i64)> {
        let words: Vec<String> = match_expr
            .split(" AND ")
            .map(|s| {
                // W21 R-063：match_expr 的 ASCII 词现为前缀短语 `"w"*`——
                // 反拆词按集合剥两端引号与前缀星（顺序剥会停在 `"` 上）。
                format!(
                    "%{}%",
                    s.trim()
                        .trim_matches(|c| c == '"' || c == '*')
                        .to_lowercase()
                )
            })
            .collect();
        if words.is_empty() {
            return Vec::new();
        }
        let mut sql = String::from(
            "SELECT m.id, m.thread_id FROM message m WHERE m.orphaned = 0 AND EXISTS(\
             SELECT 1 FROM attachment a WHERE a.message_id = m.id AND (",
        );
        for (i, _) in words.iter().enumerate() {
            if i > 0 {
                sql.push_str(" OR ");
            }
            sql.push_str(&format!("LOWER(a.filename) LIKE ?{}", i + 1));
        }
        sql.push_str(")) ORDER BY m.received_at DESC, m.id DESC");
        let refs: Vec<&dyn rusqlite::ToSql> =
            words.iter().map(|w| w as &dyn rusqlite::ToSql).collect();
        let Ok(mut stmt) = self.conn.prepare(&sql) else {
            return Vec::new();
        };
        let rows = stmt.query_map(refs.as_slice(), |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
        });
        match rows {
            Ok(rows) => rows.collect::<rusqlite::Result<_>>().unwrap_or_default(),
            Err(_) => Vec::new(),
        }
    }

    /// W11 R-20261204-013：搜索命中会话数（search_threads ①②同口径：FTS 命中
    /// → 会话去重 → 账户过滤后计数；上限 5000 与命中流一致，报告注明口径）。
    pub fn count_search_threads(
        &self,
        match_expr: &str,
        account_id: Option<i64>,
    ) -> Result<i64, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT m.id, m.thread_id \
             FROM message_fts JOIN message AS m ON m.id = message_fts.rowid \
             WHERE message_fts MATCH ?1 AND m.orphaned = 0 \
             ORDER BY m.received_at DESC, m.id DESC LIMIT 5000",
        )?;
        let mut hits: Vec<(i64, i64)> = stmt
            .query_map([match_expr], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        // W14 R-044：附件名命中并入（全字段）
        hits.extend(self.attachment_name_hits(match_expr));
        let mut seen = std::collections::HashSet::new();
        let mut n = 0i64;
        for (_mid, tid) in hits {
            if !seen.insert(tid) {
                continue;
            }
            if let Some(acc) = account_id {
                let ok: bool = self
                    .conn
                    .query_row(
                        "SELECT account_id = ?2 FROM thread WHERE id = ?1",
                        params![tid, acc],
                        |r| r.get(0),
                    )
                    .optional()?
                    .unwrap_or(false);
                if !ok {
                    continue;
                }
            }
            n += 1;
        }
        Ok(n)
    }

    /// 全文搜索（会话聚合）：FTS5 aux 函数（snippet）不允许出现在 CTE/JOIN 上下文，
    /// 因此三步走：①MATCH 命中（id/thread/时间，最新序）→ ②Rust 侧按会话去重取最新命中
    /// + 账户过滤 + 分页 → ③逐条取 thread 投影与 `snippet(message_fts, 4, …)`（直查单表，
    /// 列 4 = snippet_text，ADR 改名后可调）。
    pub fn search_threads(
        &self,
        match_expr: &str,
        account_id: Option<i64>,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<ThreadSummary>, StoreError> {
        // R-20261211-028（M2 硬指标「搜索 ≤200ms」）：旧实现在 Rust 侧去重后**逐条**
        // 执行 `SELECT account_id = ?2 FROM thread WHERE id = ?1`——最坏 5000 次 N+1
        // 查询，是实测 p95=382ms 的主因。改为：
        //   ① 账户过滤下推进 SQL（`idx_thread_account` 直接可用，JOIN 一次完成）；
        //   ② 命中流 LIMIT 从固定 5000 改为 `(offset+limit)*8`（去重余量，夹在 64~5000），
        //      小页查询不再把整库命中拉出来再做内存排序。
        let fetch_cap: i64 = ((offset + limit.max(1)) * 8).clamp(64, 5000);
        let mut stmt = self.conn.prepare(
            "SELECT m.id, m.thread_id, m.received_at \
             FROM message_fts \
             JOIN message AS m ON m.id = message_fts.rowid \
             JOIN thread AS t ON t.id = m.thread_id \
             WHERE message_fts MATCH ?1 AND m.orphaned = 0 \
               AND (?2 IS NULL OR t.account_id = ?2) \
             ORDER BY m.received_at DESC, m.id DESC LIMIT ?3",
        )?;
        let hits: Vec<(i64, i64, i64)> = stmt
            .query_map(params![match_expr, account_id, fetch_cap], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        // W14 R-044：附件名命中并入（全字段；rat 用当前时间占位——去重序由 FTS 主流先行）
        let now = jmail_model::now_epoch_ms();
        let mut merged: Vec<(i64, i64, i64)> = hits;
        // R-20261211-028：`attachment_name_hits` 是 `LIKE '%词%'` 全表扫描（无法走索引），
        // 仅在 FTS 命中不足以凑满一页时才补扫——常见场景不再为附件名付全表代价。
        let need_fill = merged.len() < ((offset + limit).max(1) as usize);
        for (mid, tid) in if need_fill {
            self.attachment_name_hits(match_expr)
        } else {
            Vec::new()
        } {
            merged.push((mid, tid, now));
        }
        merged.sort_by(|a, b| b.2.cmp(&a.2).then(b.0.cmp(&a.0)));

        // ② 按会话去重 + 分页（账户过滤已在 SQL 内完成，循环内不再逐条查询）
        let mut seen = std::collections::HashSet::new();
        let mut page: Vec<(i64, i64)> = Vec::new();
        let mut skipped = 0i64;
        for (mid, tid, _rat) in merged {
            if !seen.insert(tid) {
                continue;
            }
            if skipped < offset {
                skipped += 1;
                continue;
            }
            page.push((mid, tid));
            if page.len() as i64 >= limit {
                break;
            }
        }
        // ③ 投影 + snippet
        let mut out = Vec::with_capacity(page.len());
        for (mid, tid) in page {
            let Some(thread_row): Option<(i64, i64, bool, bool, i64, i64)> = self
                .conn
                .query_row(
                    "SELECT unread_count, message_count, is_pinned, is_muted, last_at, account_id \
                     FROM thread WHERE id = ?1",
                    [tid],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? != 0, r.get::<_, i64>(3)? != 0, r.get(4)?, r.get(5)?)),
                )
                .optional()?
            else {
                continue;
            };
            let sql = format!("SELECT {MESSAGE_COLS} FROM message WHERE id = ?1");
            let Some(m) = self.conn.query_row(&sql, [mid], |r| message_from_row(r)).optional()? else {
                continue;
            };
            let snippet: String = self
                .conn
                .query_row(
                    "SELECT snippet(message_fts, 4, '[', ']', '…', 16) FROM message_fts \
                     WHERE message_fts MATCH ?1 AND rowid = ?2",
                    params![match_expr, mid],
                    |r| r.get(0),
                )
                .optional()?
                .unwrap_or_else(|| m.snippet_text.clone());
            out.push(ThreadSummary {
                thread_id: tid,
                account_id: thread_row.5,
                last_message_id: mid,
                subject: m.subject,
                from_text: m.from_text,
                snippet,
                last_at: thread_row.4,
                unread_count: thread_row.0,
                message_count: thread_row.1,
                is_pinned: thread_row.2,
                is_muted: thread_row.3,
                flags: m.flags,
                starred: m.flags & jmail_model::msg_flags::FLAGGED != 0,
                has_attachments: m.has_attachments,
                total_size: self.message_total_size(m.id, m.body_text.len() as i64)?,
            });
        }
        self.repair_legacy_snippets(&mut out);
        Ok(out)
    }

    /// 字段语法搜索（`compile_search_query` 产物）：FTS 收窄 + 行级谓词过滤。
    ///
    /// 与 `search_threads` 同三步走（命中流 → 会话去重/账户过滤/分页 → 投影），
    /// 差别在：① `from:` / `to:` 在候选行上做 `from_text` / `recipients` 的
    /// 小写包含判定（两列为 FTS UNINDEXED，无法列搜索——FTS 已按 token 收窄，
    /// 行级判定只作用于候选集）；② `has:attachment` / `is:unread` 直接进候选 SQL；
    /// ③ `match_expr = None`（纯谓词查询）→ 走 message 表扫描（仍限 5000 上限）。
    pub fn search_threads_q(
        &self,
        q: &tokenize::CompiledSearch,
        account_id: Option<i64>,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<ThreadSummary>, StoreError> {
        let hits = self.search_candidates(q, account_id)?;
        // ② 会话去重 + 分页
        let mut seen = std::collections::HashSet::new();
        let mut page: Vec<(i64, i64)> = Vec::new();
        let mut skipped = 0i64;
        for (mid, tid) in hits {
            if !seen.insert(tid) {
                continue;
            }
            if skipped < offset {
                skipped += 1;
                continue;
            }
            page.push((mid, tid));
            if page.len() as i64 >= limit {
                break;
            }
        }
        // ③ 投影（snippet：有 FTS 表达式时取高亮片段，否则用库内 snippet_text）
        let mut out = Vec::with_capacity(page.len());
        for (mid, tid) in page {
            let Some(thread_row): Option<(i64, i64, bool, bool, i64, i64)> = self
                .conn
                .query_row(
                    "SELECT unread_count, message_count, is_pinned, is_muted, last_at, account_id \
                     FROM thread WHERE id = ?1",
                    [tid],
                    |r| {
                        Ok((
                            r.get(0)?,
                            r.get(1)?,
                            r.get::<_, i64>(2)? != 0,
                            r.get::<_, i64>(3)? != 0,
                            r.get(4)?,
                            r.get(5)?,
                        ))
                    },
                )
                .optional()?
            else {
                continue;
            };
            let sql = format!("SELECT {MESSAGE_COLS} FROM message WHERE id = ?1");
            let Some(m) = self.conn.query_row(&sql, [mid], message_from_row).optional()? else {
                continue;
            };
            let snippet: String = match q.match_expr.as_deref() {
                Some(expr) => self
                    .conn
                    .query_row(
                        "SELECT snippet(message_fts, 4, '[', ']', '…', 16) FROM message_fts \
                         WHERE message_fts MATCH ?1 AND rowid = ?2",
                        params![expr, mid],
                        |r| r.get(0),
                    )
                    .optional()?
                    .unwrap_or_else(|| m.snippet_text.clone()),
                None => m.snippet_text.clone(),
            };
            out.push(ThreadSummary {
                thread_id: tid,
                account_id: thread_row.5,
                last_message_id: mid,
                subject: m.subject,
                from_text: m.from_text,
                snippet,
                last_at: thread_row.4,
                unread_count: thread_row.0,
                message_count: thread_row.1,
                is_pinned: thread_row.2,
                is_muted: thread_row.3,
                flags: m.flags,
                starred: m.flags & jmail_model::msg_flags::FLAGGED != 0,
                has_attachments: m.has_attachments,
                total_size: self.message_total_size(m.id, m.body_text.len() as i64)?,
            });
        }
        self.repair_legacy_snippets(&mut out);
        Ok(out)
    }

    /// 字段语法搜索命中数（`search_threads_count` 同口径；上限 5000）。
    pub fn count_search_threads_q(
        &self,
        q: &tokenize::CompiledSearch,
        account_id: Option<i64>,
    ) -> Result<i64, StoreError> {
        let hits = self.search_candidates(q, account_id)?;
        let mut seen = std::collections::HashSet::new();
        Ok(hits.into_iter().filter(|(_, tid)| seen.insert(*tid)).count() as i64)
    }

    /// 候选集（FTS 命中或纯谓词扫描）+ 行级谓词过滤；上限 5000 防失控。
    /// 返回 (message_id, thread_id)，按最新命中序。
    fn search_candidates(
        &self,
        q: &tokenize::CompiledSearch,
        account_id: Option<i64>,
    ) -> Result<Vec<(i64, i64)>, StoreError> {
        const CAP: i64 = 5000;
        let rows: Vec<(i64, i64, String, String, i64, bool, String)>;
        match q.match_expr.as_deref() {
            Some(expr) => {
                let mut stmt = self.conn.prepare(
                    "SELECT m.id, m.thread_id, m.from_text, m.recipients, m.flags, m.has_attachments, \
                            COALESCE(m.subject, '') \
                     FROM message_fts JOIN message AS m ON m.id = message_fts.rowid \
                     WHERE message_fts MATCH ?1 AND m.orphaned = 0 \
                     ORDER BY m.received_at DESC, m.id DESC LIMIT ?2",
                )?;
                let it = stmt.query_map(params![expr, CAP], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, i64>(4)?,
                        r.get::<_, i64>(5)? != 0,
                        r.get::<_, String>(6)?,
                    ))
                })?;
                rows = it.collect::<rusqlite::Result<_>>()?;
            }
            None => {
                let mut sql = String::from(
                    "SELECT id, thread_id, from_text, recipients, flags, has_attachments, \
                            COALESCE(subject, '') FROM message \
                     WHERE orphaned = 0",
                );
                if let Some(unread) = q.unread_only {
                    sql.push_str(if unread {
                        " AND (flags & 1) = 0"
                    } else {
                        " AND (flags & 1) != 0"
                    });
                }
                if let Some(has) = q.has_attachment {
                    sql.push_str(if has {
                        " AND has_attachments = 1"
                    } else {
                        " AND has_attachments = 0"
                    });
                }
                sql.push_str(" ORDER BY received_at DESC, id DESC LIMIT 5000");
                let mut stmt = self.conn.prepare(&sql)?;
                let it = stmt.query_map([], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, i64>(4)?,
                        r.get::<_, i64>(5)? != 0,
                        r.get::<_, String>(6)?,
                    ))
                })?;
                rows = it.collect::<rusqlite::Result<_>>()?;
            }
        }
        // 行级谓词（FTS 路径同样需要——列限定无法覆盖 UNINDEXED 的 from/recipients，
        // 且 subject 列对 CJK 是整段单 token，统一以行级判定落地列限定语义）
        let mut out = Vec::with_capacity(rows.len());
        for (mid, tid, from_text, recipients, flags, has_att, subject) in rows {
            if let Some(unread) = q.unread_only {
                let is_unread = flags & jmail_model::msg_flags::SEEN == 0;
                if is_unread != unread {
                    continue;
                }
            }
            if let Some(has) = q.has_attachment {
                if has_att != has {
                    continue;
                }
            }
            let from_l = from_text.to_lowercase();
            if !q.from_terms.iter().all(|t| from_l.contains(t)) {
                continue;
            }
            let to_l = recipients.to_lowercase();
            if !q.to_terms.iter().all(|t| to_l.contains(t)) {
                continue;
            }
            let subject_l = subject.to_lowercase();
            if !q.subject_terms.iter().all(|t| subject_l.contains(&t.to_lowercase())) {
                continue;
            }
            if let Some(acc) = account_id {
                let ok: bool = self
                    .conn
                    .query_row(
                        "SELECT account_id = ?2 FROM message WHERE id = ?1",
                        params![mid, acc],
                        |r| r.get(0),
                    )
                    .optional()?
                    .unwrap_or(false);
                if !ok {
                    continue;
                }
            }
            out.push((mid, tid));
        }
        Ok(out)
    }

    // ── 草稿 / 发件队列 / sync_op / meta ────────────────────
    pub fn save_draft(
        &self,
        account_id: i64,
        identity_id: Option<i64>,
        subject: Option<&str>,
        body_ref: Option<&str>,
        recipients_json: Option<&str>,
    ) -> Result<i64, StoreError> {
        let now = now_epoch_ms();
        self.conn.execute(
            "INSERT INTO draft(account_id, identity_id, subject, body_ref, recipients_json, updated_at, created_at) \
             VALUES (?1,?2,?3,?4,?5,?6,?6)",
            params![account_id, identity_id, subject, body_ref, recipients_json, now],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn update_draft(
        &self,
        id: i64,
        subject: Option<&str>,
        body_ref: Option<&str>,
        recipients_json: Option<&str>,
    ) -> Result<usize, StoreError> {
        self.update_draft_full(id, subject, body_ref, recipients_json, None, None, None, false)
    }

    /// P1-14：草稿**新建**（单条 INSERT，含 v8 的四个新列——口径与
    /// `update_draft_full` 一致，编辑一次即可整封覆盖）。
    #[allow(clippy::too_many_arguments)]
    pub fn save_draft_full(
        &self,
        account_id: i64,
        identity_id: Option<i64>,
        subject: Option<&str>,
        body_ref: Option<&str>,
        recipients_json: Option<&str>,
        cc_json: Option<&str>,
        bcc_json: Option<&str>,
        scheduled_at: Option<i64>,
        encrypt: bool,
    ) -> Result<i64, StoreError> {
        let now = now_epoch_ms();
        self.conn.execute(
            "INSERT INTO draft(account_id, identity_id, subject, body_ref, recipients_json, \
             cc_json, bcc_json, scheduled_at, encrypt, updated_at, created_at) \
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?10)",
            params![
                account_id,
                identity_id,
                subject,
                body_ref,
                recipients_json,
                cc_json,
                bcc_json,
                scheduled_at,
                encrypt as i64,
                now
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// P1-14：草稿**整封覆盖**（同 id；迁移 v8 的四个新列一并写入）。
    ///
    /// `account_id` / `identity_id` / `created_at` 不变（归属不随编辑漂移）；
    /// `updated_at` 刷新。返回受影响行数（0 = 该草稿不存在 → 门面报 NotFound）。
    #[allow(clippy::too_many_arguments)]
    pub fn update_draft_full(
        &self,
        id: i64,
        subject: Option<&str>,
        body_ref: Option<&str>,
        recipients_json: Option<&str>,
        cc_json: Option<&str>,
        bcc_json: Option<&str>,
        scheduled_at: Option<i64>,
        encrypt: bool,
    ) -> Result<usize, StoreError> {
        let now = now_epoch_ms();
        Ok(self.conn.execute(
            "UPDATE draft SET subject=?2, body_ref=?3, recipients_json=?4, cc_json=?5, \
             bcc_json=?6, scheduled_at=?7, encrypt=?8, updated_at=?9 WHERE id=?1",
            params![
                id,
                subject,
                body_ref,
                recipients_json,
                cc_json,
                bcc_json,
                scheduled_at,
                encrypt as i64,
                now
            ],
        )?)
    }

    /// 草稿是否存在（P1-14 FFI 更新前的存在性校验；避免"更新 0 行"被当成成功）。
    pub fn draft_exists(&self, id: i64) -> Result<bool, StoreError> {
        let n: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM draft WHERE id = ?1", params![id], |r| r.get(0))?;
        Ok(n > 0)
    }

    pub fn list_drafts(&self, account_id: i64) -> Result<Vec<Draft>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, account_id, identity_id, subject, body_ref, recipients_json, updated_at, created_at \
             FROM draft WHERE account_id = ?1 ORDER BY updated_at DESC",
        )?;
        let rows = stmt.query_map([account_id], |r| {
            Ok(Draft {
                id: r.get(0)?,
                account_id: r.get(1)?,
                identity_id: r.get(2)?,
                subject: r.get(3)?,
                body_ref: r.get(4)?,
                recipients_json: r.get(5)?,
                updated_at: r.get(6)?,
                created_at: r.get(7)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn delete_draft(&self, id: i64) -> Result<usize, StoreError> {
        Ok(self.conn.execute("DELETE FROM draft WHERE id = ?1", [id])?)
    }

    /// 草稿抄送/密送原始 JSON（R-20261211-008；`Draft` 模型只覆盖 v1 八列，
    /// cc_json/bcc_json 是迁移 v8 追加列且**模型未含**）。
    ///
    /// 单查询取回整账号映射（`list_drafts` 之后按 draft.id 索引），避免逐行 N+1；
    /// 返回 (draft_id, cc_json, bcc_json)，未写过的老草稿为 (None, None)。
    pub fn list_draft_cc_bcc(
        &self,
        account_id: i64,
    ) -> Result<Vec<(i64, Option<String>, Option<String>)>, StoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, cc_json, bcc_json FROM draft WHERE account_id = ?1")?;
        let rows = stmt.query_map([account_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// R-034（HTML 撰写）：草稿 HTML 正文引用（`body_html_ref`，blobs 内容寻址）。
    ///
    /// 与 `list_draft_cc_bcc` 同理由单查询整账号取回（`Draft` 模型只覆盖 v1 八列，
    /// 迁移 v10 追加列不进模型），返回 (draft_id, body_html_ref)；纯文本草稿为 None。
    pub fn list_draft_html_refs(
        &self,
        account_id: i64,
    ) -> Result<Vec<(i64, Option<String>)>, StoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, body_html_ref FROM draft WHERE account_id = ?1")?;
        let rows = stmt.query_map([account_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// R-034：写/清单份草稿的 HTML 正文引用（`None` = 切回纯文本 → 列置 NULL）。
    ///
    /// 独立于 `save_draft_full`/`update_draft_full`（两函数签名与 `@since v8`
    /// 调用点零改动：先整封覆盖纯文本，再补写 HTML ref），返回受影响行数。
    pub fn set_draft_body_html_ref(
        &self,
        id: i64,
        html_ref: Option<&str>,
    ) -> Result<usize, StoreError> {
        Ok(self.conn.execute(
            "UPDATE draft SET body_html_ref = ?2 WHERE id = ?1",
            params![id, html_ref],
        )?)
    }

    /// 发件入队（07 §5 状态机入口；`state` 一般 draft/queued）。
    pub fn enqueue_outbox(
        &self,
        account_id: i64,
        identity_id: Option<i64>,
        mime_ref: &str,
        recipients_json: &str,
        state: OutboxState,
        scheduled_at: Option<i64>,
    ) -> Result<i64, StoreError> {
        self.conn.execute(
            "INSERT INTO outbox(account_id, identity_id, mime_ref, recipients_json, state, attempts, scheduled_at) \
             VALUES (?1,?2,?3,?4,?5,0,?6)",
            params![account_id, identity_id, mime_ref, recipients_json, state.as_str(), scheduled_at],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn get_outbox(&self, id: i64) -> Result<Option<OutboxItem>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, account_id, identity_id, mime_ref, recipients_json, state, attempts, last_error, \
             next_retry_at, scheduled_at, sent_message_id FROM outbox WHERE id = ?1",
        )?;
        Ok(stmt.query_row([id], outbox_from_row).optional()?)
    }

    /// 到期队列项（queued/retrying；定时 scheduled_at 到点 + 退避 next_retry_at 到点）。
    pub fn due_outbox(&self, now: i64, limit: i64) -> Result<Vec<OutboxItem>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, account_id, identity_id, mime_ref, recipients_json, state, attempts, last_error, \
             next_retry_at, scheduled_at, sent_message_id FROM outbox \
             WHERE state IN ('queued','retrying') \
               AND (scheduled_at IS NULL OR scheduled_at <= ?1) \
               AND (next_retry_at IS NULL OR next_retry_at <= ?1) \
             ORDER BY id LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![now, limit], outbox_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// 发件队列分页（跨重启可见，07 §5 完整态；M1-W3 门面用例）。
    pub fn list_outbox(&self, account_id: i64, offset: i64, limit: i64) -> Result<Vec<OutboxItem>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, account_id, identity_id, mime_ref, recipients_json, state, attempts, last_error, \
             next_retry_at, scheduled_at, sent_message_id FROM outbox \
             WHERE account_id = ?1 ORDER BY id DESC LIMIT ?2 OFFSET ?3",
        )?;
        let rows = stmt.query_map(params![account_id, limit, offset], outbox_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// W15 R-W4#3：发件队列总数（outbox 页分页条数据面；与 list_outbox 同域）。
    pub fn count_outbox(&self, account_id: i64) -> Result<i64, StoreError> {
        self.conn
            .query_row(
                "SELECT COUNT(*) FROM outbox WHERE account_id = ?1",
                [account_id],
                |r| r.get(0),
            )
            .map_err(Into::into)
    }

    pub fn update_outbox_state(
        &self,
        id: i64,
        state: OutboxState,
        attempts: i64,
        last_error: Option<&str>,
        next_retry_at: Option<i64>,
        sent_message_id: Option<i64>,
    ) -> Result<usize, StoreError> {
        Ok(self.conn.execute(
            "UPDATE outbox SET state=?2, attempts=?3, last_error=?4, next_retry_at=?5, sent_message_id=?6 WHERE id=?1",
            params![id, state.as_str(), attempts, last_error, next_retry_at, sent_message_id],
        )?)
    }

    pub fn push_sync_op(
        &self,
        account_id: i64,
        folder_id: Option<i64>,
        message_id: Option<i64>,
        op_type: SyncOpType,
        payload_json: &str,
    ) -> Result<i64, StoreError> {
        let now = now_epoch_ms();
        self.conn.execute(
            "INSERT INTO sync_op(account_id, folder_id, message_id, op_type, payload_json, state, attempts, created_at) \
             VALUES (?1,?2,?3,?4,?5,'pending',0,?6)",
            params![account_id, folder_id, message_id, op_type.as_str(), payload_json, now],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn pending_sync_ops(&self, account_id: i64, limit: i64) -> Result<Vec<SyncOp>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, account_id, folder_id, message_id, op_type, payload_json, state, attempts, created_at, applied_at \
             FROM sync_op WHERE account_id = ?1 AND state IN ('pending','in_flight') ORDER BY id LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![account_id, limit], |r| {
            Ok(SyncOp {
                id: r.get(0)?,
                account_id: r.get(1)?,
                folder_id: r.get(2)?,
                message_id: r.get(3)?,
                op_type: SyncOpType::from_db(&r.get::<_, String>(4)?).unwrap_or(SyncOpType::Flags),
                payload_json: r.get(5)?,
                state: OpState::from_db(&r.get::<_, String>(6)?).unwrap_or(OpState::Pending),
                attempts: r.get(7)?,
                created_at: r.get(8)?,
                applied_at: r.get(9)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn update_sync_op_state(
        &self,
        id: i64,
        state: OpState,
        attempts: i64,
        applied_at: Option<i64>,
    ) -> Result<usize, StoreError> {
        Ok(self.conn.execute(
            "UPDATE sync_op SET state=?2, attempts=?3, applied_at=?4 WHERE id=?1",
            params![id, state.as_str(), attempts, applied_at],
        )?)
    }

    // ── 规则 CRUD（R-052 P1②：过滤规则设置页 core 支撑；rule 表 v1 已有，DAO 此前缺位）──

    /// 新建规则；返回 rowid。
    pub fn insert_rule(
        &self,
        account_id: Option<i64>,
        name: &str,
        priority: i64,
        enabled: bool,
        trigger: &str,
        conditions_json: &str,
        actions_json: &str,
        stop_processing: bool,
    ) -> Result<i64, StoreError> {
        self.conn.execute(
            "INSERT INTO rule(account_id, name, priority, enabled, \"trigger\", conditions_json, actions_json, stop_processing) \
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![account_id, name, priority, enabled as i64, trigger, conditions_json, actions_json, stop_processing as i64],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// 规则清单（account_id=None = 全局规则行 + 指定账号的行；与 rule.account_id NULL=全局 语义对齐）。
    pub fn list_rules(&self, account_id: Option<i64>) -> Result<Vec<Rule>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, account_id, name, priority, enabled, \"trigger\", conditions_json, actions_json, stop_processing \
             FROM rule WHERE account_id IS NULL OR account_id = ?1 \
             ORDER BY priority ASC, id ASC",
        )?;
        let rows = stmt.query_map([account_id.unwrap_or(-1)], rule_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// **全库规则总数（跨账户累计）**：`rule` 表无条件 `COUNT(*)`，全局规则行
    /// （`account_id IS NULL`）与各账号的规则一并计入。
    ///
    /// 口径说明：`list_rules(account_id)` 是**单账户**清单（含全局行），不能用于
    /// "免费档规则总数上限"判界——多账户逐账户判界可被绕过（R-20261213-001）。
    /// 只读聚合，不改表结构；与 [`Self::count_conflicts`] 同风格。
    pub fn count_rules_all(&self) -> Result<i64, StoreError> {
        Ok(self.conn.query_row("SELECT COUNT(*) FROM rule", [], |r| r.get(0))?)
    }

    pub fn get_rule(&self, id: i64) -> Result<Option<Rule>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, account_id, name, priority, enabled, \"trigger\", conditions_json, actions_json, stop_processing \
             FROM rule WHERE id = ?1",
        )?;
        Ok(stmt.query_row([id], rule_from_row).optional()?)
    }

    /// 更新规则（全字段覆盖；None 账户维度不可改——改账号=删旧建新，前端组合使用）。
    pub fn update_rule(
        &self,
        id: i64,
        name: &str,
        priority: i64,
        enabled: bool,
        trigger: &str,
        conditions_json: &str,
        actions_json: &str,
        stop_processing: bool,
    ) -> Result<usize, StoreError> {
        Ok(self.conn.execute(
            "UPDATE rule SET name=?2, priority=?3, enabled=?4, \"trigger\"=?5, conditions_json=?6, actions_json=?7, stop_processing=?8 \
             WHERE id=?1",
            params![id, name, priority, enabled as i64, trigger, conditions_json, actions_json, stop_processing as i64],
        )?)
    }

    /// 启用/停用（设置页开关；停用的规则在引擎侧永不命中——rules::rule_matches 已锁定）。
    pub fn set_rule_enabled(&self, id: i64, enabled: bool) -> Result<usize, StoreError> {
        Ok(self.conn.execute("UPDATE rule SET enabled=?2 WHERE id=?1", params![id, enabled as i64])?)
    }

    pub fn delete_rule(&self, id: i64) -> Result<usize, StoreError> {
        Ok(self.conn.execute("DELETE FROM rule WHERE id = ?1", [id])?)
    }

    // ── PGP 联系人公钥（R-052 P3⑦：迁移 v4 pgp_key 表；upsert = Autocrypt TOFU 更新口径；
    //    v6 补 secret_armored 本账号私钥列——解密阅读通道）──

    /// 插入或更新联系人公钥（email UNIQUE；更新时刷新 armor/指纹/source，不清空私钥列）。
    pub fn upsert_pgp_key(
        &self,
        email: &str,
        key_armored: &str,
        fingerprint: &str,
        source: &str,
    ) -> Result<i64, StoreError> {
        let now = now_epoch_ms();
        let email = email.to_ascii_lowercase();
        self.conn.execute(
            "INSERT INTO pgp_key(email, key_armored, fingerprint, source, created_at, updated_at) \
             VALUES (?1,?2,?3,?4,?5,?5) \
             ON CONFLICT(email) DO UPDATE SET key_armored=?2, fingerprint=?3, source=?4, updated_at=?5",
            params![email, key_armored, fingerprint, source, now],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn get_pgp_key(&self, email: &str) -> Result<Option<PgpKey>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, email, key_armored, fingerprint, source, created_at, updated_at, secret_armored \
             FROM pgp_key WHERE email = ?1",
        )?;
        Ok(stmt.query_row([email.to_ascii_lowercase()], pgp_key_from_row).optional()?)
    }

    pub fn list_pgp_keys(&self) -> Result<Vec<PgpKey>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, email, key_armored, fingerprint, source, created_at, updated_at, secret_armored \
             FROM pgp_key ORDER BY updated_at DESC",
        )?;
        let rows = stmt.query_map([], pgp_key_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn delete_pgp_key(&self, email: &str) -> Result<usize, StoreError> {
        Ok(self.conn.execute("DELETE FROM pgp_key WHERE email = ?1", [email.to_ascii_lowercase()])?)
    }

    /// 存/更新本账号私钥 armor（生成/导入后调用；解密阅读依赖此列）。
    pub fn store_pgp_secret(&self, email: &str, secret_armored: &str) -> Result<usize, StoreError> {
        Ok(self.conn.execute(
            "UPDATE pgp_key SET secret_armored = ?2, updated_at = ?3 WHERE email = ?1",
            params![email.to_ascii_lowercase(), secret_armored, now_epoch_ms()],
        )?)
    }

    pub fn get_pgp_secret(&self, email: &str) -> Result<Option<String>, StoreError> {
        Ok(self
            .conn
            .query_row(
                "SELECT secret_armored FROM pgp_key WHERE email = ?1",
                [email.to_ascii_lowercase()],
                |r| r.get(0),
            )
            .optional()?
            .flatten())
    }

    // ── 通讯录联系人（W25 v1.1：迁移 v6 contact 表——完整端到端链路）──

    /// 插入或更新联系人（email 账号内 UNIQUE；更新时仅刷新 display_name，不动公钥列）。
    pub fn upsert_contact(
        &self,
        account_id: i64,
        email: &str,
        display_name: Option<&str>,
    ) -> Result<i64, StoreError> {
        let now = now_epoch_ms();
        let email = email.to_ascii_lowercase();
        self.conn.execute(
            "INSERT INTO contact(account_id, email, display_name, created_at, updated_at) \
             VALUES (?1,?2,?3,?4,?4) \
             ON CONFLICT(account_id, email) DO UPDATE SET display_name=?3, updated_at=?4",
            params![account_id, email, display_name, now],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn list_contacts(&self, account_id: i64) -> Result<Vec<Contact>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, account_id, email, display_name, pgp_pubkey, pgp_fingerprint, created_at, updated_at \
             FROM contact WHERE account_id = ?1 ORDER BY updated_at DESC",
        )?;
        let rows = stmt.query_map([account_id], contact_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn get_contact(&self, contact_id: i64) -> Result<Option<Contact>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, account_id, email, display_name, pgp_pubkey, pgp_fingerprint, created_at, updated_at \
             FROM contact WHERE id = ?1",
        )?;
        Ok(stmt.query_row([contact_id], contact_from_row).optional()?)
    }

    /// 录入/更新联系人公钥（armored 已规范化 + 指纹已提取；同时刷新 pgp_key 钥匙环由门面组合）。
    pub fn update_contact_pgp(
        &self,
        contact_id: i64,
        pubkey: &str,
        fingerprint: &str,
    ) -> Result<usize, StoreError> {
        Ok(self.conn.execute(
            "UPDATE contact SET pgp_pubkey=?2, pgp_fingerprint=?3, updated_at=?4 WHERE id=?1",
            params![contact_id, pubkey, fingerprint, now_epoch_ms()],
        )?)
    }

    pub fn delete_contact(&self, contact_id: i64) -> Result<usize, StoreError> {
        Ok(self.conn.execute("DELETE FROM contact WHERE id = ?1", [contact_id])?)
    }

    /// 按收件人邮箱查公钥（contact.pgp_pubkey 优先，pgp_key.key_armored 兜底——
    /// 钥匙环双通道：Autocrypt/手动导入的钥匙不依赖联系人行也可加密）。
    pub fn lookup_recipient_pubkey(&self, account_id: i64, email: &str) -> Result<Option<String>, StoreError> {
        let email = email.to_ascii_lowercase();
        let from_contact: Option<String> = self
            .conn
            .query_row(
                "SELECT pgp_pubkey FROM contact WHERE account_id = ?1 AND email = ?2",
                params![account_id, email],
                |r| r.get(0),
            )
            .optional()?
            .flatten();
        if from_contact.is_some() {
            return Ok(from_contact);
        }
        let from_keyring: Option<String> = self
            .conn
            .query_row(
                "SELECT key_armored FROM pgp_key WHERE email = ?1",
                [&email],
                |r| r.get(0),
            )
            .optional()?
            .flatten();
        Ok(from_keyring)
    }

    // ── Pro 设备绑定（R-052 P3⑨：迁移 v5 device 表；上限/挤下线策略在门面层）──

    /// 登记设备（upsert：已存在 → 刷新 name/last_seen 并复激活；新设备 → first_seen=now）。
    pub fn upsert_device(
        &self,
        account_id: i64,
        device_id: &str,
        device_name: &str,
    ) -> Result<i64, StoreError> {
        let now = now_epoch_ms();
        self.conn.execute(
            "INSERT INTO device(account_id, device_id, device_name, is_active, first_seen, last_seen) \
             VALUES (?1,?2,?3,1,?4,?4) \
             ON CONFLICT(device_id) DO UPDATE SET account_id=?1, device_name=?3, last_seen=?4, is_active=1",
            params![account_id, device_id, device_name, now],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn list_devices(&self, account_id: i64) -> Result<Vec<DeviceInfo>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, account_id, device_id, device_name, is_active, first_seen, last_seen \
             FROM device WHERE account_id = ?1 ORDER BY last_seen DESC",
        )?;
        let rows = stmt.query_map([account_id], device_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// 活跃设备数（VIP ≤5 校验输入）。
    pub fn count_active_devices(&self, account_id: i64) -> Result<i64, StoreError> {
        self.conn.query_row(
            "SELECT COUNT(*) FROM device WHERE account_id = ?1 AND is_active = 1",
            [account_id],
            |r| r.get(0),
        ).map_err(Into::into)
    }

    /// 最旧活跃设备（last_seen 最小；挤下线目标）。
    pub fn oldest_active_device(&self, account_id: i64) -> Result<Option<DeviceInfo>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, account_id, device_id, device_name, is_active, first_seen, last_seen \
             FROM device WHERE account_id = ?1 AND is_active = 1 ORDER BY last_seen ASC, id ASC LIMIT 1",
        )?;
        Ok(stmt.query_row([account_id], device_from_row).optional()?)
    }

    /// 挤下线（is_active=0；device_id 定位）。
    pub fn deactivate_device(&self, device_id: &str) -> Result<usize, StoreError> {
        Ok(self.conn.execute("UPDATE device SET is_active = 0 WHERE device_id = ?1", [device_id])?)
    }

    pub fn meta_get(&self, key: &str) -> Result<Option<String>, StoreError> {
        Ok(self
            .conn
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()?)
    }

    pub fn meta_set(&self, key: &str, value: &str) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT OR REPLACE INTO meta(key, value) VALUES (?1, ?2)",
            params![key, value],
        )?;
        Ok(())
    }

    // ── 反钓鱼风险位（07 §12；core-cap 真实计算）─────────────────────────────

    /// 单封风险位评估（可用信号：显示名/Reply-To/Authentication-Results/HTML/附件名）。
    /// store 侧无 blob 通道 → html 由调用方传入（收信链用），附件名由
    /// `replace_attachments` 补算。
    pub fn compute_message_risk(
        &self,
        from_text: &str,
        reply_to_json: Option<&str>,
        auth_results: Option<&str>,
        html: Option<&str>,
        attachment_names: &[String],
    ) -> i64 {
        jmail_mail::analyze_risk(&jmail_mail::RiskInput {
            from_text,
            reply_to_json,
            auth_results,
            html,
            attachment_names,
        })
    }

    /// 从库内行重算风险位并与既有位取或（单调累积，绝不静默降级已标记邮件）。
    /// 返回落库后的位。
    pub fn refresh_message_risk(&self, id: i64) -> Result<i64, StoreError> {
        let row: Option<(String, Option<String>, Option<String>, i64)> = self
            .conn
            .query_row(
                "SELECT from_text, reply_to_json, auth_results, risk_flags FROM message WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        let Some((from_text, reply_to_json, auth_results, current)) = row else {
            return Ok(0);
        };
        let names: Vec<String> = {
            let mut stmt = self
                .conn
                .prepare_cached("SELECT filename FROM attachment WHERE message_id = ?1")?;
            let rows = stmt.query_map([id], |r| r.get::<_, String>(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        let fresh = self.compute_message_risk(
            &from_text,
            reply_to_json.as_deref(),
            auth_results.as_deref(),
            None,
            &names,
        );
        let merged = current | fresh;
        if merged != current {
            self.conn.execute(
                "UPDATE message SET risk_flags = ?2, updated_at = ?3 WHERE id = ?1",
                params![id, merged, now_epoch_ms()],
            )?;
        }
        Ok(merged)
    }

    // ── 标签（label / message_label；W2 起表已存在，DAO 此前缺位）────────────

    /// 账号标签清单（名称升序；`list_labels`）。
    pub fn list_labels(&self, account_id: i64) -> Result<Vec<Label>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, account_id, name, color FROM label WHERE account_id = ?1 ORDER BY name ASC, id ASC",
        )?;
        let rows = stmt.query_map([account_id], |r| {
            Ok(Label { id: r.get(0)?, account_id: r.get(1)?, name: r.get(2)?, color: r.get(3)? })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// 新建标签（同账号同名幂等：已存在则返回既有 id）。
    pub fn create_label(
        &self,
        account_id: i64,
        name: &str,
        color: Option<&str>,
    ) -> Result<i64, StoreError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(StoreError::Config("标签名不能为空".into()));
        }
        if let Some((id,)) = self
            .conn
            .query_row(
                "SELECT id FROM label WHERE account_id = ?1 AND name = ?2",
                params![account_id, trimmed],
                |r| Ok((r.get::<_, i64>(0)?,)),
            )
            .optional()?
        {
            return Ok(id);
        }
        self.conn.execute(
            "INSERT INTO label(account_id, name, color) VALUES (?1, ?2, ?3)",
            params![account_id, trimmed, color],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// 删除标签（级联清 message_label）；返回删除的关联行数。
    pub fn delete_label(&self, id: i64) -> Result<usize, StoreError> {
        let linked = self
            .conn
            .execute("DELETE FROM message_label WHERE label_id = ?1", [id])?;
        self.conn.execute("DELETE FROM label WHERE id = ?1", [id])?;
        Ok(linked)
    }

    /// 整封覆写标签集（`set_message_labels`；空集 = 清空）。返回写入行数。
    ///
    /// R-20261211-019（安全性）：写入前做**账号归属校验**——标签必须与邮件同账号。
    /// 此前是「DELETE 全清 + 逐个 INSERT OR IGNORE」直插，跨账号 label id（多账号
    /// 场景下前端传错/接口被直接调用）会把 A 账号的标签挂到 B 账号的邮件上，
    /// 且列表按 label_id 反查（`list_messages_by_label` 不校验账号）会串号。
    /// 语义：邮件或标签不存在 → `NotFound`；归属不一致 → `Config`（中文原文，
    /// 门面 `friendly_store_err` 原样上浮）。校验在事务前完成，不留半写。
    pub fn set_message_labels(&self, message_id: i64, label_ids: &[i64]) -> Result<usize, StoreError> {
        let msg_account: Option<i64> = self
            .conn
            .query_row("SELECT account_id FROM message WHERE id = ?1", [message_id], |r| r.get(0))
            .optional()?;
        let Some(msg_account) = msg_account else {
            return Err(StoreError::NotFound(format!("邮件 {message_id}")));
        };
        for lid in label_ids {
            let label_account: Option<i64> = self
                .conn
                .query_row("SELECT account_id FROM label WHERE id = ?1", [lid], |r| r.get(0))
                .optional()?;
            match label_account {
                None => return Err(StoreError::NotFound(format!("标签 {lid}"))),
                Some(acc) if acc != msg_account => {
                    return Err(StoreError::Config(format!(
                        "标签 {lid} 属于账号 {acc}，与邮件 {message_id}（账号 {msg_account}）不一致：不允许跨账号打标签"
                    )))
                }
                Some(_) => {}
            }
        }
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM message_label WHERE message_id = ?1", [message_id])?;
        let mut n = 0usize;
        for lid in label_ids {
            n += tx.execute(
                "INSERT OR IGNORE INTO message_label(message_id, label_id) VALUES (?1, ?2)",
                params![message_id, lid],
            )?;
        }
        tx.commit()?;
        Ok(n)
    }

    /// 追加单个标签（规则 add_label 动作用；重复关联幂等）。
    pub fn add_message_label(&self, message_id: i64, label_id: i64) -> Result<usize, StoreError> {
        Ok(self.conn.execute(
            "INSERT OR IGNORE INTO message_label(message_id, label_id) VALUES (?1, ?2)",
            params![message_id, label_id],
        )?)
    }

    /// 某封邮件的标签 id 清单（详情/编辑态回显）。
    pub fn message_label_ids(&self, message_id: i64) -> Result<Vec<i64>, StoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT label_id FROM message_label WHERE message_id = ?1 ORDER BY label_id")?;
        let rows = stmt.query_map([message_id], |r| r.get::<_, i64>(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// 按标签列邮件（`list_messages_by_label`；最新序 + 分页，含 orphaned 过滤）。
    pub fn list_messages_by_label(
        &self,
        label_id: i64,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<Message>, StoreError> {
        let sql = format!(
            "SELECT {MESSAGE_COLS} FROM message WHERE orphaned = 0 AND id IN \
             (SELECT message_id FROM message_label WHERE label_id = ?1) \
             ORDER BY received_at DESC, id DESC LIMIT ?2 OFFSET ?3"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![label_id, limit, offset], message_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // ── 稍后处理 snooze（迁移 v7：thread.snoozed_until）──────────────────────

    /// 会话置 snooze：`until` = 到期 UTC epoch ms（到期前从会话列表隐藏）。
    pub fn snooze_thread(&self, thread_id: i64, until: i64) -> Result<usize, StoreError> {
        Ok(self.conn.execute(
            "UPDATE thread SET snoozed_until = ?2 WHERE id = ?1",
            params![thread_id, until],
        )?)
    }

    /// 取消 snooze（立即回归列表）。
    pub fn unsnooze_thread(&self, thread_id: i64) -> Result<usize, StoreError> {
        Ok(self.conn.execute(
            "UPDATE thread SET snoozed_until = NULL WHERE id = ?1",
            [thread_id],
        )?)
    }

    /// 当前仍处于 snooze 中的会话（`list_snoozed`；含未到期者，到期者不再返回）。
    pub fn list_snoozed(&self, account_id: Option<i64>) -> Result<Vec<SnoozedThread>, StoreError> {
        let now = now_epoch_ms();
        let sql = "SELECT t.id, t.account_id, t.snoozed_until, \
                    COALESCE(m.subject, ''), COALESCE(m.from_text, ''), t.message_count, t.unread_count \
                   FROM thread t \
                   LEFT JOIN message m ON m.id = ( \
                     SELECT id FROM message WHERE thread_id = t.id AND orphaned = 0 \
                     ORDER BY received_at DESC, id DESC LIMIT 1) \
                   WHERE t.snoozed_until IS NOT NULL AND t.snoozed_until > ?1 \
                     AND (?2 IS NULL OR t.account_id = ?2) \
                   ORDER BY t.snoozed_until ASC, t.id ASC";
        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map(params![now, account_id], |r| {
            Ok(SnoozedThread {
                thread_id: r.get(0)?,
                account_id: r.get(1)?,
                snoozed_until: r.get(2)?,
                subject: r.get(3)?,
                from_text: r.get(4)?,
                message_count: r.get(5)?,
                unread_count: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// 清掉已到期的 snooze 标记（读取侧定时闸门已隐藏，此处仅清理陈旧标记）。
    pub fn purge_expired_snoozes(&self) -> Result<usize, StoreError> {
        let now = now_epoch_ms();
        Ok(self.conn.execute(
            "UPDATE thread SET snoozed_until = NULL WHERE snoozed_until IS NOT NULL AND snoozed_until <= ?1",
            [now],
        )?)
    }

    // ── 冲突出口（sync_op.state = 'conflict'；D-14 冲突表）────────────────────

    /// 冲突操作清单（`list_conflicts`；按 id 升序分页）。
    pub fn list_conflicts(&self, offset: i64, limit: i64) -> Result<Vec<SyncOp>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, account_id, folder_id, message_id, op_type, payload_json, state, attempts, created_at, applied_at \
             FROM sync_op WHERE state = 'conflict' ORDER BY id ASC LIMIT ?1 OFFSET ?2",
        )?;
        let rows = stmt.query_map(params![limit, offset], |r| {
            Ok(SyncOp {
                id: r.get(0)?,
                account_id: r.get(1)?,
                folder_id: r.get(2)?,
                message_id: r.get(3)?,
                op_type: SyncOpType::from_db(&r.get::<_, String>(4)?).unwrap_or(SyncOpType::Flags),
                payload_json: r.get(5)?,
                state: OpState::from_db(&r.get::<_, String>(6)?).unwrap_or(OpState::Conflict),
                attempts: r.get(7)?,
                created_at: r.get(8)?,
                applied_at: r.get(9)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// 冲突总数（SyncReport.conflict_count 数据面）。
    pub fn count_conflicts(&self) -> Result<i64, StoreError> {
        Ok(self
            .conn
            .query_row("SELECT COUNT(*) FROM sync_op WHERE state = 'conflict'", [], |r| r.get(0))?)
    }

    /// 冲突裁决：`keep_local` → 重置为 pending（下次回放以本地意图为准）；
    /// `keep_remote` → 标记 done（丢弃本地意图，服务端状态保持）。返回是否命中冲突行。
    pub fn resolve_conflict(&self, op_id: i64, keep_local: bool) -> Result<bool, StoreError> {
        let current: Option<String> = self
            .conn
            .query_row("SELECT state FROM sync_op WHERE id = ?1", [op_id], |r| r.get(0))
            .optional()?;
        let Some(state) = current else { return Ok(false) };
        if state != OpState::Conflict.as_str() {
            return Err(StoreError::Config(format!(
                "sync_op {op_id} 不是冲突态（当前 {state}）"
            )));
        }
        if keep_local {
            self.conn.execute(
                "UPDATE sync_op SET state = 'pending', attempts = 0, applied_at = NULL WHERE id = ?1",
                [op_id],
            )?;
        } else {
            self.conn.execute(
                "UPDATE sync_op SET state = 'done', applied_at = ?2 WHERE id = ?1",
                params![op_id, now_epoch_ms()],
            )?;
        }
        Ok(true)
    }

    // ── 身份 identity（表 v1 已有；签名/Reply-To 数据源）──────────────────────

    /// 账号身份清单（默认身份优先）。
    pub fn list_identities(&self, account_id: i64) -> Result<Vec<Identity>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, account_id, email, display_name, reply_to, signature_html, signature_text, is_default \
             FROM identity WHERE account_id = ?1 ORDER BY is_default DESC, id ASC",
        )?;
        let rows = stmt.query_map([account_id], |r| {
            Ok(Identity {
                id: r.get(0)?,
                account_id: r.get(1)?,
                email: r.get(2)?,
                display_name: r.get(3)?,
                reply_to: r.get(4)?,
                signature_html: r.get(5)?,
                signature_text: r.get(6)?,
                is_default: r.get::<_, i64>(7)? != 0,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn get_identity(&self, id: i64) -> Result<Option<Identity>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, account_id, email, display_name, reply_to, signature_html, signature_text, is_default \
             FROM identity WHERE id = ?1",
        )?;
        Ok(stmt
            .query_row([id], |r| {
                Ok(Identity {
                    id: r.get(0)?,
                    account_id: r.get(1)?,
                    email: r.get(2)?,
                    display_name: r.get(3)?,
                    reply_to: r.get(4)?,
                    signature_html: r.get(5)?,
                    signature_text: r.get(6)?,
                    is_default: r.get::<_, i64>(7)? != 0,
                })
            })
            .optional()?)
    }

    /// 新建或更新身份（`id = None` → 新建；`is_default = true` → 同账号其他身份降级）。
    pub fn upsert_identity(
        &self,
        id: Option<i64>,
        account_id: i64,
        email: &str,
        display_name: Option<&str>,
        reply_to: Option<&str>,
        signature_html: Option<&str>,
        signature_text: Option<&str>,
        is_default: bool,
    ) -> Result<i64, StoreError> {
        if email.trim().is_empty() {
            return Err(StoreError::Config("身份邮箱不能为空".into()));
        }
        let tx = self.conn.unchecked_transaction()?;
        let new_id = match id {
            Some(existing) => {
                tx.execute(
                    "UPDATE identity SET account_id=?2, email=?3, display_name=?4, reply_to=?5, \
                      signature_html=?6, signature_text=?7, is_default=?8 WHERE id=?1",
                    params![
                        existing,
                        account_id,
                        email.trim(),
                        display_name,
                        reply_to,
                        signature_html,
                        signature_text,
                        is_default as i64
                    ],
                )?;
                existing
            }
            None => {
                tx.execute(
                    "INSERT INTO identity(account_id, email, display_name, reply_to, signature_html, signature_text, is_default) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        account_id,
                        email.trim(),
                        display_name,
                        reply_to,
                        signature_html,
                        signature_text,
                        is_default as i64
                    ],
                )?;
                tx.last_insert_rowid()
            }
        };
        if is_default {
            tx.execute(
                "UPDATE identity SET is_default = 0 WHERE account_id = ?1 AND id != ?2",
                params![account_id, new_id],
            )?;
        }
        tx.commit()?;
        Ok(new_id)
    }

    /// 删除身份（返回删除行数；草稿/队列的 identity_id 引用置空由调用方口径承担）。
    pub fn delete_identity(&self, id: i64) -> Result<usize, StoreError> {
        self.conn.execute("UPDATE draft SET identity_id = NULL WHERE identity_id = ?1", [id])?;
        self.conn.execute("UPDATE outbox SET identity_id = NULL WHERE identity_id = ?1", [id])?;
        Ok(self.conn.execute("DELETE FROM identity WHERE id = ?1", [id])?)
    }

    // ── 定时发送（outbox.scheduled_at；R-052 P1①）─────────────────────────────

    /// 待投递的定时邮件（`list_scheduled`；state 未终结且 scheduled_at 非空）。
    pub fn list_scheduled(&self) -> Result<Vec<OutboxItem>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, account_id, identity_id, mime_ref, recipients_json, state, attempts, last_error, \
                    next_retry_at, scheduled_at, sent_message_id \
             FROM outbox WHERE scheduled_at IS NOT NULL AND state IN ('queued','retrying') \
             ORDER BY scheduled_at ASC, id ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(OutboxItem {
                id: r.get(0)?,
                account_id: r.get(1)?,
                identity_id: r.get(2)?,
                mime_ref: r.get(3)?,
                recipients_json: r.get(4)?,
                state: OutboxState::from_db(&r.get::<_, String>(5)?).unwrap_or(OutboxState::Queued),
                attempts: r.get(6)?,
                last_error: r.get(7)?,
                next_retry_at: r.get(8)?,
                scheduled_at: r.get(9)?,
                sent_message_id: r.get(10)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// 撤销定时发送（删除未投递的 outbox 行；已终态返回 false）。
    pub fn cancel_scheduled(&self, outbox_id: i64) -> Result<bool, StoreError> {
        let n = self.conn.execute(
            "DELETE FROM outbox WHERE id = ?1 AND state IN ('queued','retrying')",
            [outbox_id],
        )?;
        Ok(n > 0)
    }

    /// 按草稿所属账号查找最新一条待投递定时邮件（`cancel_scheduled(draft_id)` 兜底路径）。
    pub fn latest_scheduled_of_draft(&self, draft_id: i64) -> Result<Option<i64>, StoreError> {
        Ok(self
            .conn
            .query_row(
                "SELECT o.id FROM outbox o JOIN draft d ON d.account_id = o.account_id \
                  WHERE d.id = ?1 AND o.scheduled_at IS NOT NULL AND o.state IN ('queued','retrying') \
                  ORDER BY o.id DESC LIMIT 1",
                [draft_id],
                |r| r.get::<_, i64>(0),
            )
            .optional()?)
    }

    // ── 导出（EML/MBOX）取数 ──────────────────────────────────────────────────

    /// 按 id 批量取邮件（保持传入顺序；缺失的 id 静默跳过）。
    pub fn messages_by_ids(&self, ids: &[i64]) -> Result<Vec<Message>, StoreError> {
        let mut out = Vec::with_capacity(ids.len());
        let mut stmt = self
            .conn
            .prepare_cached(&format!("SELECT {MESSAGE_COLS} FROM message WHERE id = ?1"))?;
        for id in ids {
            if let Some(m) = stmt.query_row([id], message_from_row).optional()? {
                out.push(m);
            }
        }
        Ok(out)
    }

    /// 文件夹内全部邮件（MBOX 导出；received_at 升序 = 邮箱内时间序）。
    pub fn messages_in_folder(&self, folder_id: i64) -> Result<Vec<Message>, StoreError> {
        let sql = format!(
            "SELECT {MESSAGE_COLS} FROM message WHERE folder_id = ?1 AND orphaned = 0 \
             ORDER BY received_at ASC, id ASC"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([folder_id], message_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // ── 表量统计（备份 manifest 用）───────────────────────────────────────────

    /// 各表行数（备份 manifest `item counts`；表缺席按 0）。
    pub fn backup_counts(&self) -> Result<Vec<(String, i64)>, StoreError> {
        let mut out = Vec::new();
        for t in [
            "account", "identity", "folder", "thread", "message", "attachment", "label",
            "message_label", "draft", "outbox", "sync_op", "contact", "pgp_key", "device",
        ] {
            let n: i64 = self
                .conn
                .query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0))
                .unwrap_or(0);
            out.push((t.to_string(), n));
        }
        Ok(out)
    }
}

/// 稍后处理会话投影（`list_snoozed` 返回；门面映射 SnoozeRecord）。
#[derive(Debug, Clone, PartialEq)]
pub struct SnoozedThread {
    pub thread_id: i64,
    pub account_id: i64,
    pub snoozed_until: i64,
    pub subject: String,
    pub from_text: String,
    pub message_count: i64,
    pub unread_count: i64,
}

fn outbox_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<OutboxItem> {
    Ok(OutboxItem {
        id: r.get(0)?,
        account_id: r.get(1)?,
        identity_id: r.get(2)?,
        mime_ref: r.get(3)?,
        recipients_json: r.get(4)?,
        state: OutboxState::from_db(&r.get::<_, String>(5)?).unwrap_or(OutboxState::Queued),
        attempts: r.get(6)?,
        last_error: r.get(7)?,
        next_retry_at: r.get(8)?,
        scheduled_at: r.get(9)?,
        sent_message_id: r.get(10)?,
    })
}

fn rule_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Rule> {
    Ok(Rule {
        id: r.get(0)?,
        account_id: r.get(1)?,
        name: r.get(2)?,
        priority: r.get(3)?,
        enabled: r.get::<_, i64>(4)? != 0,
        trigger: r.get(5)?,
        conditions_json: r.get(6)?,
        actions_json: r.get(7)?,
        stop_processing: r.get::<_, i64>(8)? != 0,
    })
}

fn pgp_key_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<PgpKey> {
    Ok(PgpKey {
        id: r.get(0)?,
        email: r.get(1)?,
        key_armored: r.get(2)?,
        fingerprint: r.get(3)?,
        source: r.get(4)?,
        created_at: r.get(5)?,
        updated_at: r.get(6)?,
        secret_armored: r.get(7)?,
    })
}

fn contact_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Contact> {
    Ok(Contact {
        id: r.get(0)?,
        account_id: r.get(1)?,
        email: r.get(2)?,
        display_name: r.get(3)?,
        pgp_pubkey: r.get(4)?,
        pgp_fingerprint: r.get(5)?,
        created_at: r.get(6)?,
        updated_at: r.get(7)?,
    })
}

fn device_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<DeviceInfo> {
    Ok(DeviceInfo {
        id: r.get(0)?,
        account_id: r.get(1)?,
        device_id: r.get(2)?,
        device_name: r.get(3)?,
        is_active: r.get::<_, i64>(4)? != 0,
        first_seen: r.get(5)?,
        last_seen: r.get(6)?,
    })
}

/// 新账户载荷（门面 `add_account` → store）。
#[derive(Debug, Clone, Default)]
pub struct NewAccountInput {
    pub uuid: String,
    pub provider: Provider,
    pub auth_type: AuthType,
    pub email: String,
    pub display_name: Option<String>,
    pub color: Option<String>,
    pub oauth_provider: Option<String>,
    pub oauth_subject: Option<String>,
    pub imap_host: Option<String>,
    pub imap_port: Option<i64>,
    pub imap_security: Option<Security>,
    pub smtp_host: Option<String>,
    pub smtp_port: Option<i64>,
    pub smtp_security: Option<Security>,
    /// POP3 接收侧（schema v9，R-20261211-026）
    pub pop3_host: Option<String>,
    pub pop3_port: Option<i64>,
    pub pop3_security: Option<Security>,
    pub cred_ref: String,
    pub sync_window_days: i64,
    pub last_sync_at: Option<i64>,
}

/// 内容寻址引用便捷封装（raw MIME 存 blobs/ 时使用，D-04）。
pub fn blob_ref_for(account_id: i64, sha256_hex: &str) -> String {
    blob_rel_path(account_id, sha256_hex)
}

#[cfg(test)]
mod r103_tx_tests {
    use super::*;
    use crate::NewMessage;

    /// R-20261204-103⑥：迁移+uid 回写同事务——撞 UNIQUE(folder_id,uid,uidvalidity)
    /// 时整体回滚（源夹行原地不动）并返回明确错误；无撞键路径双向生效。
    #[test]
    fn r103_move_and_uid_atomic_rollback_on_unique_conflict() {
        let s = Store::open_memory(&crate::generate_db_key_hex()).expect("mem store");
        let acc = s
            .insert_account(&crate::NewAccountInput {
                uuid: jmail_model::new_ulid(),
                email: "tx@x.test".into(),
                cred_ref: "cr".into(),
                ..Default::default()
            })
            .expect("account");
        let src = s.create_folder(acc, "INBOX", "INBOX", None).expect("src");
        let dst = s.create_folder(acc, "Junk", "垃圾邮件", None).expect("dst");
        let ins = |folder: i64, uid: i64| -> i64 {
            match s
                .insert_message(&NewMessage {
                    uuid: jmail_model::new_ulid(),
                    account_id: acc,
                    folder_id: folder,
                    uid,
                    uidvalidity: 1,
                    ..Default::default()
                })
                .expect("insert")
            {
                crate::InsertOutcome::Inserted(id) => id,
                other => panic!("期望新插入，得到 {other:?}"),
            }
        };
        let moving = ins(src, 1); // 待迁移行
        let _occupier = ins(dst, 1); // 目标夹占 (dst,1,1) 键 → 制造撞键

        // 撞键：new_uid=1 已被目标夹占位 → Err 且整体回滚（行仍在源夹、uid 不变）
        let err = s.move_message_to_folder_and_uid(moving, dst, 1);
        assert!(err.is_err(), "撞 UNIQUE 必须报错: {err:?}");
        let m = s.get_message(moving).expect("get").expect("exists");
        assert_eq!(m.folder_id, src, "撞键后必须整体回滚（行仍留源夹）");
        assert_eq!(m.uid, 1, "撞键后 uid 不得被改写");

        // 无撞键路径：迁移 + 回写双向生效
        s.move_message_to_folder_and_uid(moving, dst, 7).expect("tx ok");
        let m = s.get_message(moving).expect("get").expect("exists");
        assert_eq!(m.folder_id, dst);
        assert_eq!(m.uid, 7);
    }
}
