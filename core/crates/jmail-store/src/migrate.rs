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
    /// 列级幂等语句（P1-13）：`column` 已存在 → 只跳过该语句，其余照做。
    ///
    /// 用途：`ALTER TABLE … ADD COLUMN` 不可重入——旧实现把 DDL 与
    /// `PRAGMA user_version` 分成两步，进程在两者之间退出即留下「列已加、
    /// version 未抬升」的半态，下次启动重跑迁移 → `duplicate column name`
    /// 直接启动失败。存在性守卫让半态可自愈（列在 → 跳过；version 照抬）。
    pub guarded: &'static [GuardedColumn],
}

/// 列级迁移语句（带 `(table, column)` 存在性判据）。
#[derive(Debug, Clone, Copy)]
pub struct GuardedColumn {
    pub table: &'static str,
    pub column: &'static str,
    pub sql: &'static str,
}

/// FTS5 外部内容表 DDL（02 §5.1 形状 + M1 两项变更）：
/// - 第 5 列 `snippet` → **`snippet_text`**（项目协调 M1-W1 ADR：避开 FTS5 aux 函数 `snippet()` 同名冲突）；
/// - 追加第 6 列 **`fts_tokens`**（项目协调 M1-W1 预决策：入库前 Rust 侧预分词 token 列，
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
    Migration { version: 1, sql: V1_SQL, guarded: &[] },
    // R-20261203-018：附件按需下载需要 IMAP BODY[part] 部件路径（raw MIME 不入库，
    // body_text 为解码后文本无法事后重算 part 号）→ attachment 表补 part_path 列；
    // CTE 列：BODY[part] 返回的是编码态字节，下载落地前按部件 CTE 解码。
    Migration {
        version: 2,
        sql: "",
        guarded: &[
            GuardedColumn {
                table: "attachment",
                column: "part_path",
                sql: "ALTER TABLE attachment ADD COLUMN part_path TEXT NOT NULL DEFAULT '';",
            },
            GuardedColumn {
                table: "attachment",
                column: "cte",
                sql: "ALTER TABLE attachment ADD COLUMN cte TEXT NOT NULL DEFAULT '';",
            },
        ],
    },
    // W12 R-20261204-011：文件夹体系定格——parent_id 支持自定义文件夹嵌套
    // （建 INBOX 之下）；is_protected 标记默认五文件夹（INBOX/Drafts/Sent
    // Messages/Deleted Messages/Spam）删除/改名保护（special_use 绑定仍可编辑）。
    Migration {
        version: 3,
        sql: "",
        guarded: &[
            GuardedColumn {
                table: "folder",
                column: "parent_id",
                sql: "ALTER TABLE folder ADD COLUMN parent_id INTEGER REFERENCES folder(id);",
            },
            GuardedColumn {
                table: "folder",
                column: "is_protected",
                sql: "ALTER TABLE folder ADD COLUMN is_protected INTEGER NOT NULL DEFAULT 0;",
            },
        ],
    },
    // R-052 P3⑦（M1-W25）：OpenPGP 联系人公钥存储（独立表——schema 无 contact 表，
    // 按"联系人邮箱唯一键"建表；私钥不落库由用户自管）。source ∈ {manual, autocrypt}。
    Migration {
        version: 4,
        sql: "CREATE TABLE IF NOT EXISTS pgp_key(\n\
              \x20 id INTEGER PRIMARY KEY,\n\
              \x20 email TEXT NOT NULL UNIQUE,\n\
              \x20 key_armored TEXT NOT NULL,\n\
              \x20 fingerprint TEXT NOT NULL,\n\
              \x20 source TEXT NOT NULL DEFAULT 'manual',\n\
              \x20 created_at INTEGER NOT NULL,\n\
              \x20 updated_at INTEGER NOT NULL\n\
              );\n\
              CREATE INDEX IF NOT EXISTS idx_pgp_key_email ON pgp_key(email);",
        guarded: &[],
    },
    // R-052 P3⑨（M1-W25）：Pro 设备绑定（VIP 账号 ≤5 台；超出最旧设备失效）。
    // device_id = 客户端生成的稳定设备指纹（ULID）；is_active=0 即被新设备挤下线。
    Migration {
        version: 5,
        sql: "CREATE TABLE IF NOT EXISTS device(\n\
              \x20 id INTEGER PRIMARY KEY,\n\
              \x20 account_id INTEGER NOT NULL REFERENCES account(id),\n\
              \x20 device_id TEXT NOT NULL UNIQUE,\n\
              \x20 device_name TEXT NOT NULL DEFAULT '',\n\
              \x20 is_active INTEGER NOT NULL DEFAULT 1,\n\
              \x20 first_seen INTEGER NOT NULL,\n\
              \x20 last_seen INTEGER NOT NULL\n\
              );\n\
              CREATE INDEX IF NOT EXISTS idx_device_account ON device(account_id, last_seen);",
        guarded: &[],
    },
    // R-052 P3⑦（W25 v1.1 追加）：OpenPGP 完整端到端链路——
    // ① contact 通讯录表（pgp_pubkey/pgp_fingerprint 冗余列：设置页联系人编辑录入
    //    对方公钥后本地直查，加密发送按收件人地址匹配）；
    // ② pgp_key 表补 secret_armored 列（本账号私钥 armor，NULL=联系人行/未导入；
    //    解密阅读通道——邮件客户端生态惯例本地保存，口令保护由用户持有）。
    // 合并单迁移（幂等版本化纪律：一个版本一个原子变更单元，重入零操作）。
    Migration {
        version: 6,
        sql: "CREATE TABLE IF NOT EXISTS contact(\n\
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
              CREATE INDEX IF NOT EXISTS idx_contact_account ON contact(account_id, email);",
        guarded: &[GuardedColumn {
            table: "pgp_key",
            column: "secret_armored",
            sql: "ALTER TABLE pgp_key ADD COLUMN secret_armored TEXT;",
        }],
    },
    // 稍后处理 snooze（core-cap 门面补齐）：`thread.snoozed_until` = 到期 UTC epoch ms。
    // 语义 = 到期前从会话列表（收件箱视图）隐藏，到期自动回归——list_threads /
    // count_threads 过滤条件 `snoozed_until IS NULL OR snoozed_until <= now`，
    // 无需后台任务（读取侧时间闸门，重启/离线口径一致）。
    Migration {
        version: 7,
        sql: "CREATE INDEX IF NOT EXISTS idx_thread_snooze ON thread(account_id, snoozed_until);",
        guarded: &[GuardedColumn {
            table: "thread",
            column: "snoozed_until",
            sql: "ALTER TABLE thread ADD COLUMN snoozed_until INTEGER;",
        }],
    },
    // P1-14（草稿去重）：`save_draft` 是纯 INSERT，双端防抖保存每次都新增一条 →
    // 发件箱草稿越存越多。修法是门面新增 `update_draft(draft_id, compose)`「同 id
    // 覆盖」，而旧 draft 表只存 subject/body_ref/recipients_json —— cc/bcc/
    // scheduled_at/encrypt 无处落 → 本迁移补齐四列（保存--更新--重开 App 后草稿
    // 内容仍完整）。`account_id`/`identity_id`/`created_at` 保持不动（归属不变）。
    // 注：`attachments` 不入草稿行——`ComposeInput` 没有附件字段（附件随
    // `send_mail_with_attachments` 单独传入），故无可持久化的草稿附件语义。
    Migration {
        version: 8,
        sql: "",
        guarded: &[
            GuardedColumn {
                table: "draft",
                column: "cc_json",
                sql: "ALTER TABLE draft ADD COLUMN cc_json TEXT;",
            },
            GuardedColumn {
                table: "draft",
                column: "bcc_json",
                sql: "ALTER TABLE draft ADD COLUMN bcc_json TEXT;",
            },
            GuardedColumn {
                table: "draft",
                column: "scheduled_at",
                sql: "ALTER TABLE draft ADD COLUMN scheduled_at INTEGER;",
            },
            GuardedColumn {
                table: "draft",
                column: "encrypt",
                sql: "ALTER TABLE draft ADD COLUMN encrypt INTEGER NOT NULL DEFAULT 0;",
            },
        ],
    },
    // R-20261211-026（方案 §2.1「账户 IMAP/POP3/SMTP」M2/M3 = ✅）：POP3 账户存储补齐。
    // 之前 `Account` 无 pop3_* 列，POP3 档只能靠 UI 隐藏（R-025 收窄）；本迁移把
    // 接收侧协议配置独立成列，使 POP3 账户可真实落库并被 `Pop3SyncEngine` 使用。
    // `pop3_security` 语义与 imap/smtp 一致（tls/starttls/none），缺省 NULL 表示
    // 「非 POP3 账户」，读取方需按 provider 判定而非仅看 NULL。
    Migration {
        version: 9,
        sql: "",
        guarded: &[
            GuardedColumn {
                table: "account",
                column: "pop3_host",
                sql: "ALTER TABLE account ADD COLUMN pop3_host TEXT;",
            },
            GuardedColumn {
                table: "account",
                column: "pop3_port",
                sql: "ALTER TABLE account ADD COLUMN pop3_port INTEGER;",
            },
            GuardedColumn {
                table: "account",
                column: "pop3_security",
                sql: "ALTER TABLE account ADD COLUMN pop3_security TEXT;",
            },
        ],
    },
    // R-034（HTML 撰写）：draft 表补 `body_html_ref` —— HTML 正文与纯文本正文
    // 同走内容寻址 blobs（body_ref 存 text，body_html_ref 存 html），草稿重开后
    // 「HTML/纯文本」模式与两种正文都能还原。NULL = 纯文本草稿（含全部存量草稿）。
    Migration {
        version: 10,
        sql: "",
        guarded: &[GuardedColumn {
            table: "draft",
            column: "body_html_ref",
            sql: "ALTER TABLE draft ADD COLUMN body_html_ref TEXT;",
        }],
    },
    // R-20261216-004 / R-20261216 层级文件夹补全：
    // folder.delimiter = LIST 返回的账号分隔符（NULL = NIL/无层级/未同步）；
    // folder.is_selectable = \Noselect 与虚拟容器（0 = 不可 SELECT、不抓取）；
    // folder.is_noinferiors = \Noinferiors（不得再有子夹）。
    Migration {
        version: 11,
        sql: "",
        guarded: &[
            GuardedColumn {
                table: "folder",
                column: "delimiter",
                sql: "ALTER TABLE folder ADD COLUMN delimiter TEXT;",
            },
            GuardedColumn {
                table: "folder",
                column: "is_selectable",
                sql: "ALTER TABLE folder ADD COLUMN is_selectable INTEGER NOT NULL DEFAULT 1;",
            },
            GuardedColumn {
                table: "folder",
                column: "is_noinferiors",
                sql: "ALTER TABLE folder ADD COLUMN is_noinferiors INTEGER NOT NULL DEFAULT 0;",
            },
        ],
    },
];

/// 当前库版本（未迁移库 = 0）。
pub fn current_version(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row("PRAGMA user_version", [], |r| r.get(0))
}

/// 迁移链最终版本（`PRAGMA user_version` 的目标值）。
/// 备份清单 `schema_version` 与恢复时的「备份版本」校验都以**真实迁移版本**为准
/// （`jmail_model::SCHEMA_VERSION` 是契约常量，按既有惯例不随迁移递增——
/// v2~v7 均未 bump，故不能用作跨版本互导判据）。
pub fn migration_target_version() -> i64 {
    MIGRATIONS.last().map(|m| m.version).unwrap_or(0)
}

/// 列是否已存在（`pragma_table_info` 表值函数；SQLite ≥3.16）。
pub fn column_exists(conn: &Connection, table: &str, column: &str) -> rusqlite::Result<bool> {
    let n: i64 = conn.query_row(
        "SELECT COUNT(*) FROM pragma_table_info(?1) WHERE name = ?2",
        rusqlite::params![table, column],
        |r| r.get(0),
    )?;
    Ok(n > 0)
}

/// 单条迁移：DDL + `PRAGMA user_version` 抬升 **同一事务**（P1-13）。
///
/// 两条纪律同时满足：
/// ① 原子性——`user_version` 与 DDL 在同一 `BEGIN…COMMIT` 内，进程中断只会整体
///    回滚，不会留下「列已加、version 仍旧」的半态；
/// ② 自愈——存量半态（历史版本已落地这种不一致）由 `guarded` 的列存在性守卫
///    逐条跳过，重跑只补缺失列并抬 version，不再 `duplicate column name` 崩启动。
fn apply_one(conn: &Connection, m: &Migration) -> rusqlite::Result<()> {
    let mut prelude = String::new();
    for g in m.guarded {
        if !column_exists(conn, g.table, g.column)? {
            prelude.push_str(g.sql);
            prelude.push('\n');
        }
    }
    let batch = format!(
        "BEGIN;\n{prelude}{sql}\nPRAGMA user_version = {version};\nCOMMIT;",
        sql = m.sql,
        version = m.version
    );
    match conn.execute_batch(&batch) {
        Ok(()) => Ok(()),
        Err(e) => {
            // 事务可能仍开着（批内失败）→ 显式回滚，保持连接可用
            let _ = conn.execute_batch("ROLLBACK;");
            Err(e)
        }
    }
}

/// 按序执行缺失迁移；返回本次实际应用的版本号列表。每条迁移在单事务内执行
/// （DDL 与 `user_version` 同事务，P1-13）。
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
        apply_one(conn, m)?;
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
        // v5 = device Pro 设备绑定表；v6 = contact 通讯录 + pgp_key.secret_armored）；
        // core-cap：v7 = thread.snoozed_until（稍后处理）。
        // P1-14：v8 = draft.cc_json/bcc_json/scheduled_at/encrypt（草稿覆盖更新）。
        // R-20261211-026：v9 = account.pop3_host/pop3_port/pop3_security（POP3 档落库）。
        // R-034：v10 = draft.body_html_ref；R-20261216：v11 = folder.delimiter/
        // is_selectable/is_noinferiors（层级文件夹、Noselect/Noinferiors）。
        assert_eq!(applied, vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
        assert_eq!(current_version(&conn).unwrap(), 11);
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
