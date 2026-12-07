//! schema 迁移框架：`PRAGMA user_version` + 按序迁移脚本（D-23 单一迁移入口）。
//! 新版本只在 `MIGRATIONS` 尾部追加；每个脚本必须幂等性为真（仅在新版本执行一次）。

use rusqlite::Connection;

/// 单条迁移。
#[derive(Debug, Clone, Copy)]
pub struct Migration {
    /// 目标 `PRAGMA user_version`（严格递增，从 1 开始）。
    pub version: i64,
    /// 迁移 SQL（多语句批，事务内执行）。
    pub sql: &'static str,
}

/// FTS5 外部内容表 DDL（02 §5.1 形状 + M1 两项变更）：
/// - 第 5 列 `snippet` → **`snippet_text`**（lead M1-W1 ADR：避开 FTS5 aux 函数 `snippet()` 同名冲突）；
/// - 追加第 6 列 **`fts_tokens`**（lead M1-W1 预决策：入库前 Rust 侧预分词 token 列，
///   jieba+bigram+ASCII，空格拼接；查询走 unicode61。rusqlite 0.32.1 无 FTS5 扩展 API，
///   原生注册 tokenizer 不可行，故选预分词——选型理由见 docs/m1-core-report.md）。
/// `from_text`/`recipients` 为 UNINDEXED 展示列（索引输入已在 fts_tokens 内）。
pub const MESSAGE_FTS_DDL: &str = "CREATE VIRTUAL TABLE IF NOT EXISTS message_fts USING fts5(\
     subject, \
     from_text UNINDEXED, \
     recipients UNINDEXED, \
     body_text UNINDEXED, \
     snippet_text, \
     fts_tokens, \
     content='message', content_rowid='rowid', tokenize='unicode61')";

/// v1：12 张业务表（02 §5.1 全量）+ meta + FTS + 触发器 + 索引。
pub const V1_SQL: &str = r#"
CREATE TABLE account(
  id INTEGER PRIMARY KEY,
  uuid TEXT NOT NULL UNIQUE,
  provider TEXT NOT NULL,
  auth_type TEXT NOT NULL,
  email TEXT NOT NULL,
  display_name TEXT,
  color TEXT,
  oauth_provider TEXT,
  oauth_subject TEXT,
  imap_host TEXT,
  imap_port INTEGER,
  imap_security TEXT,
  smtp_host TEXT,
  smtp_port INTEGER,
  smtp_security TEXT,
  cred_ref TEXT NOT NULL,
  sync_window_days INTEGER NOT NULL DEFAULT 90,
  is_enabled INTEGER NOT NULL DEFAULT 1,
  last_sync_at INTEGER,
  extra TEXT NOT NULL DEFAULT '{}'
);
CREATE TABLE identity(
  id INTEGER PRIMARY KEY,
  account_id INTEGER NOT NULL REFERENCES account(id),
  email TEXT NOT NULL,
  display_name TEXT,
  reply_to TEXT,
  signature_html TEXT,
  signature_text TEXT,
  is_default INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE folder(
  id INTEGER PRIMARY KEY,
  account_id INTEGER NOT NULL REFERENCES account(id),
  remote_name TEXT NOT NULL,
  display_name TEXT NOT NULL,
  special_use TEXT,
  uidvalidity INTEGER NOT NULL DEFAULT 0,
  last_uid INTEGER NOT NULL DEFAULT 0,
  highest_modseq INTEGER NOT NULL DEFAULT 0,
  sync_state TEXT NOT NULL DEFAULT '{}',
  is_synced INTEGER NOT NULL DEFAULT 0,
  sort_order INTEGER NOT NULL DEFAULT 0,
  UNIQUE(account_id, remote_name)
);
CREATE TABLE thread(
  id INTEGER PRIMARY KEY,
  account_id INTEGER NOT NULL REFERENCES account(id),
  root_message_id INTEGER,
  norm_subject TEXT NOT NULL DEFAULT '',
  participants_hash TEXT,
  first_at INTEGER NOT NULL DEFAULT 0,
  last_at INTEGER NOT NULL DEFAULT 0,
  message_count INTEGER NOT NULL DEFAULT 0,
  unread_count INTEGER NOT NULL DEFAULT 0,
  is_muted INTEGER NOT NULL DEFAULT 0,
  is_pinned INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE message(
  id INTEGER PRIMARY KEY,
  uuid TEXT NOT NULL UNIQUE,
  account_id INTEGER NOT NULL REFERENCES account(id),
  folder_id INTEGER NOT NULL REFERENCES folder(id),
  uid INTEGER NOT NULL,
  uidvalidity INTEGER NOT NULL,
  modseq INTEGER,
  message_id TEXT NOT NULL DEFAULT '',
  in_reply_to TEXT,
  refs TEXT,
  subject TEXT,
  from_text TEXT NOT NULL DEFAULT '',
  recipients TEXT NOT NULL DEFAULT '',
  body_text TEXT NOT NULL DEFAULT '',
  snippet_text TEXT NOT NULL DEFAULT '',
  fts_tokens TEXT NOT NULL DEFAULT '',
  from_json TEXT,
  to_json TEXT,
  cc_json TEXT,
  bcc_json TEXT,
  reply_to_json TEXT,
  sent_at INTEGER,
  received_at INTEGER NOT NULL DEFAULT 0,
  size INTEGER NOT NULL DEFAULT 0,
  flags INTEGER NOT NULL DEFAULT 0,
  has_attachments INTEGER NOT NULL DEFAULT 0,
  body_html_ref TEXT,
  raw_ref TEXT,
  thread_id INTEGER NOT NULL REFERENCES thread(id),
  fetch_state TEXT NOT NULL DEFAULT 'header_only',
  risk_flags INTEGER NOT NULL DEFAULT 0,
  auth_results TEXT,
  flags_changed_at INTEGER,
  orphaned INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  UNIQUE(folder_id, uid, uidvalidity)
);
CREATE TABLE attachment(
  id INTEGER PRIMARY KEY,
  message_id INTEGER NOT NULL REFERENCES message(id),
  filename TEXT NOT NULL DEFAULT '',
  mime_type TEXT NOT NULL DEFAULT '',
  size INTEGER NOT NULL DEFAULT 0,
  content_id TEXT,
  is_inline INTEGER NOT NULL DEFAULT 0,
  blob_ref TEXT NOT NULL DEFAULT ''
);
CREATE TABLE label(
  id INTEGER PRIMARY KEY,
  account_id INTEGER NOT NULL REFERENCES account(id),
  name TEXT NOT NULL,
  color TEXT
);
CREATE TABLE message_label(
  message_id INTEGER NOT NULL REFERENCES message(id),
  label_id INTEGER NOT NULL REFERENCES label(id),
  PRIMARY KEY(message_id, label_id)
);
CREATE TABLE rule(
  id INTEGER PRIMARY KEY,
  account_id INTEGER REFERENCES account(id),
  name TEXT NOT NULL,
  priority INTEGER NOT NULL DEFAULT 0,
  enabled INTEGER NOT NULL DEFAULT 1,
  "trigger" TEXT NOT NULL DEFAULT 'incoming',
  conditions_json TEXT NOT NULL DEFAULT '{}',
  actions_json TEXT NOT NULL DEFAULT '{}',
  stop_processing INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE draft(
  id INTEGER PRIMARY KEY,
  account_id INTEGER NOT NULL REFERENCES account(id),
  identity_id INTEGER REFERENCES identity(id),
  subject TEXT,
  body_ref TEXT,
  recipients_json TEXT,
  updated_at INTEGER NOT NULL,
  created_at INTEGER NOT NULL
);
CREATE TABLE outbox(
  id INTEGER PRIMARY KEY,
  account_id INTEGER NOT NULL REFERENCES account(id),
  identity_id INTEGER REFERENCES identity(id),
  mime_ref TEXT NOT NULL DEFAULT '',
  recipients_json TEXT NOT NULL DEFAULT '[]',
  state TEXT NOT NULL DEFAULT 'draft',
  attempts INTEGER NOT NULL DEFAULT 0,
  last_error TEXT,
  next_retry_at INTEGER,
  scheduled_at INTEGER,
  sent_message_id INTEGER
);
CREATE TABLE sync_op(
  id INTEGER PRIMARY KEY,
  account_id INTEGER NOT NULL REFERENCES account(id),
  folder_id INTEGER REFERENCES folder(id),
  message_id INTEGER REFERENCES message(id),
  op_type TEXT NOT NULL,
  payload_json TEXT NOT NULL DEFAULT '{}',
  state TEXT NOT NULL DEFAULT 'pending',
  attempts INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  applied_at INTEGER
);
CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);

CREATE VIRTUAL TABLE IF NOT EXISTS message_fts USING fts5(
  subject,
  from_text UNINDEXED,
  recipients UNINDEXED,
  body_text UNINDEXED,
  snippet_text,
  fts_tokens,
  content='message',
  content_rowid='rowid',
  tokenize='unicode61'
);

CREATE TRIGGER message_fts_ai AFTER INSERT ON message BEGIN
  INSERT INTO message_fts(rowid, subject, from_text, recipients, body_text, snippet_text, fts_tokens)
  VALUES (new.id, new.subject, new.from_text, new.recipients, new.body_text, new.snippet_text, new.fts_tokens);
END;
CREATE TRIGGER message_fts_ad AFTER DELETE ON message BEGIN
  INSERT INTO message_fts(message_fts, rowid, subject, from_text, recipients, body_text, snippet_text, fts_tokens)
  VALUES ('delete', old.id, old.subject, old.from_text, old.recipients, old.body_text, old.snippet_text, old.fts_tokens);
END;
CREATE TRIGGER message_fts_au AFTER UPDATE OF subject, from_text, recipients, body_text, snippet_text, fts_tokens ON message BEGIN
  INSERT INTO message_fts(message_fts, rowid, subject, from_text, recipients, body_text, snippet_text, fts_tokens)
  VALUES ('delete', old.id, old.subject, old.from_text, old.recipients, old.body_text, old.snippet_text, old.fts_tokens);
  INSERT INTO message_fts(rowid, subject, from_text, recipients, body_text, snippet_text, fts_tokens)
  VALUES (new.id, new.subject, new.from_text, new.recipients, new.body_text, new.snippet_text, new.fts_tokens);
END;

CREATE INDEX idx_folder_account ON folder(account_id, sort_order);
CREATE INDEX idx_thread_account ON thread(account_id, last_at DESC);
CREATE INDEX idx_message_folder_time ON message(folder_id, received_at DESC);
CREATE INDEX idx_message_thread ON message(thread_id);
CREATE INDEX idx_message_account_mid ON message(account_id, message_id);
CREATE INDEX idx_attachment_message ON attachment(message_id);
CREATE INDEX idx_outbox_due ON outbox(state, next_retry_at);
CREATE INDEX idx_syncop_state ON sync_op(state, created_at);
CREATE INDEX idx_draft_account ON draft(account_id, updated_at DESC);

INSERT OR REPLACE INTO meta(key, value) VALUES ('schema_version', '1');
INSERT OR REPLACE INTO meta(key, value) VALUES ('created_at', '1');
"#;

/// 迁移脚本表（追加式）。
pub const MIGRATIONS: &[Migration] = &[
    Migration { version: 1, sql: V1_SQL },
    // R-20261203-018：附件按需下载需要 IMAP BODY[part] 部件路径（raw MIME 不入库，
    // body_text 为解码后文本无法事后重算 part 号）→ attachment 表补 part_path 列；
    // CTE 列：BODY[part] 返回的是编码态字节，下载落地前按部件 CTE 解码。
    Migration {
        version: 2,
        sql: "ALTER TABLE attachment ADD COLUMN part_path TEXT NOT NULL DEFAULT '';\n\
              ALTER TABLE attachment ADD COLUMN cte TEXT NOT NULL DEFAULT '';",
    },
    // W12 R-20261204-011：文件夹体系定格——parent_id 支持自定义文件夹嵌套
    // （建 INBOX 之下）；is_protected 标记默认五文件夹（INBOX/Drafts/Sent
    // Messages/Deleted Messages/Spam）删除/改名保护（special_use 绑定仍可编辑）。
    Migration {
        version: 3,
        sql: "ALTER TABLE folder ADD COLUMN parent_id INTEGER REFERENCES folder(id);\n\
              ALTER TABLE folder ADD COLUMN is_protected INTEGER NOT NULL DEFAULT 0;",
    },
    // R-052 P3⑦（M1-W25）：OpenPGP 联系人公钥存储（独立表——schema 无 contact 表，
    // 按"联系人邮箱唯一键"建表；私钥不落库由用户自管）。source ∈ {manual, autocrypt}。
    Migration {
        version: 4,
        sql: "CREATE TABLE pgp_key(\n\
              \x20 id INTEGER PRIMARY KEY,\n\
              \x20 email TEXT NOT NULL UNIQUE,\n\
              \x20 key_armored TEXT NOT NULL,\n\
              \x20 fingerprint TEXT NOT NULL,\n\
              \x20 source TEXT NOT NULL DEFAULT 'manual',\n\
              \x20 created_at INTEGER NOT NULL,\n\
              \x20 updated_at INTEGER NOT NULL\n\
              );\n\
              CREATE INDEX idx_pgp_key_email ON pgp_key(email);",
    },
    // R-052 P3⑨（M1-W25）：Pro 设备绑定（VIP 账号 ≤5 台；超出最旧设备失效）。
    // device_id = 客户端生成的稳定设备指纹（ULID）；is_active=0 即被新设备挤下线。
    Migration {
        version: 5,
        sql: "CREATE TABLE device(\n\
              \x20 id INTEGER PRIMARY KEY,\n\
              \x20 account_id INTEGER NOT NULL REFERENCES account(id),\n\
              \x20 device_id TEXT NOT NULL UNIQUE,\n\
              \x20 device_name TEXT NOT NULL DEFAULT '',\n\
              \x20 is_active INTEGER NOT NULL DEFAULT 1,\n\
              \x20 first_seen INTEGER NOT NULL,\n\
              \x20 last_seen INTEGER NOT NULL\n\
              );\n\
              CREATE INDEX idx_device_account ON device(account_id, last_seen);",
    },
    // R-052 P3⑦（W25 v1.1 追加）：OpenPGP 完整端到端链路——
    // ① contact 通讯录表（pgp_pubkey/pgp_fingerprint 冗余列：设置页联系人编辑录入
    //    对方公钥后本地直查，加密发送按收件人地址匹配）；
    // ② pgp_key 表补 secret_armored 列（本账号私钥 armor，NULL=联系人行/未导入；
    //    解密阅读通道——邮件客户端生态惯例本地保存，口令保护由用户持有）。
    // 合并单迁移（幂等版本化纪律：一个版本一个原子变更单元，重入零操作）。
    Migration {
        version: 6,
        sql: "CREATE TABLE contact(\n\
              \x20 id INTEGER PRIMARY KEY,\n\
              \x20 account_id INTEGER NOT NULL REFERENCES account(id),\n\
              \x20 email TEXT NOT NULL,\n\
              \x20 display_name TEXT,\n\
              \x20 pgp_pubkey TEXT,\n\
              \x20 pgp_fingerprint TEXT,\n\
              \x20 created_at INTEGER NOT NULL,\n\
              \x20 updated_at INTEGER NOT NULL,\n\
              \x20 UNIQUE(account_id, email)\n\
              );\n\
              CREATE INDEX idx_contact_account ON contact(account_id, email);\n\
              ALTER TABLE pgp_key ADD COLUMN secret_armored TEXT;",
    },
];

/// 当前库版本（未迁移库 = 0）。
pub fn current_version(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row("PRAGMA user_version", [], |r| r.get(0))
}

/// 按序执行缺失迁移；返回本次实际应用的版本号列表。每条迁移在单事务内执行。
/// W8 修复：`current` 必须随迁移推进——旧实现循环外只读一次，单迁移时代不可见；
/// 两条及以上时第二脚本误判「断档」（v0→v2）拒绝迁移。
pub fn run_migrations(conn: &Connection) -> rusqlite::Result<Vec<i64>> {
    let mut applied = Vec::new();
    let mut current = current_version(conn)?;
    for m in MIGRATIONS {
        if m.version <= current {
            continue;
        }
        if m.version != current + 1 {
            return Err(rusqlite::Error::InvalidParameterName(format!(
                "迁移断档：当前 v{current}，下一脚本却是 v{}（须连续）",
                m.version
            )));
        }
        conn.execute_batch(&format!("BEGIN; {} COMMIT;", m.sql))?;
        conn.pragma_update(None, "user_version", m.version)?;
        current = m.version;
        applied.push(m.version);
    }
    Ok(applied)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jmail_model::TABLES_V1;

    #[test]
    fn migrations_are_contiguous_from_one() {
        let mut expect = 1;
        for m in MIGRATIONS {
            assert_eq!(m.version, expect, "迁移版本必须连续");
            expect += 1;
        }
    }

    #[test]
    fn v1_creates_twelve_tables_and_fts() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA key = \"x'00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff'\";")
            .unwrap();
        let applied = run_migrations(&conn).unwrap();
        // W12 R-20261204-011：迁移链现为 v1→v2→v3（v2 = attachment 部件列；
        // v3 = folder.parent_id + folder.is_protected）；
        // W25 R-052：迁移链现为 v1→…→v6（v4 = pgp_key 联系人公钥表；
        // v5 = device Pro 设备绑定表；v6 = contact 通讯录 + pgp_key.secret_armored）。
        assert_eq!(applied, vec![1, 2, 3, 4, 5, 6]);
        assert_eq!(current_version(&conn).unwrap(), 6);
        for t in TABLES_V1 {
            let n: i64 = conn
                .query_row("SELECT count(*) FROM sqlite_master WHERE type='table' AND name=?1", [&t], |r| r.get(0))
                .unwrap();
            assert_eq!(n, 1, "表 {t} 必须存在");
        }
        // 重复执行无迁移（幂等推进）
        let again = run_migrations(&conn).unwrap();
        assert!(again.is_empty());
    }
}
