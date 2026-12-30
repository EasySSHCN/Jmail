//! 开发阶段 F2 线（开发阶段 ⑤⑥⑪修复遗留建议）：mock server 补全后的全链回归——
//! ① `UID SEARCH HEADER Message-ID` 真实表匹配/零命中/命中表注入（直连）；
//! ② stale 复核命中 → 改真实 uid 重试 COPY 全链（复现 jmail-api
//!    `decide_stale_recovery`：COPY 被拒 → SEARCH 复核命中 → 重试成功 →
//!    COPYUID 真实 uid 回写）；
//! ③ stale 复核零命中 → 本地迁移收敛（无重试、无 uid 回写）；
//! ④ COPYUID untagged `* OK [COPYUID …]` 形态被 `parse_copyuid` 消化并回写；
//! ⑤ COPYUID 缺失（无 UIDPLUS 老服务器）→ (0,0) → UIDNEXT 探测 → 不回写
//!    uid 的回退安全路径。
//!
//! 此前这三条真实链路只靠 项目负责人 实测验收；mock 化后纳入 cargo test 全链回归。

use jmail_api::*;
use jmail_model::{AuthType, Provider, Security};
use jmail_protocol::imap::{ImapClient, ImapConfig};
use jmail_protocol::testmock::{
    default_mock_messages, spawn_mini_imap, spawn_mini_smtp, CopyUidStyle, MiniImapConfig,
};
use jmail_protocol::MailProvider;
use std::sync::Mutex;

struct SilentCb(Mutex<Vec<String>>);
impl SyncProgressCallback for SilentCb {
    fn on_event(&self, ev: SyncEventRecord) {
        let _ = self.0.lock().unwrap().push(format!("{} {}", ev.kind, ev.detail));
    }
}

fn temp_dir(tag: &str) -> String {
    let d = std::env::temp_dir().join(format!("jmail_w36_mock_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d.to_string_lossy().into_owned()
}

fn account_cfg(imap_port: u16, smtp_port: u16) -> AccountConfig {
    AccountConfig {
        provider: Provider::Imap,
        auth_type: AuthType::AppPassword,
        email: "me@local.test".into(),
        display_name: Some("测试人".into()),
        color: None,
        imap_host: Some("127.0.0.1".into()),
        imap_port: Some(imap_port as i64),
        imap_security: Some(Security::None),
        smtp_host: Some("127.0.0.1".into()),
        smtp_port: Some(smtp_port as i64),
        smtp_security: Some(Security::None),
        pop3_host: None,
        pop3_port: None,
        pop3_security: None,
        sync_window_days: 90,
    }
}

/// 公共装配（MockConfig 可注入 copy_uid_style / list_lines）：
/// mock IMAP/SMTP + 核心实例 + 账户 + 首同步（INBOX 两封，uid 1/2）。
async fn setup_with(
    tag: &str,
    customize: impl FnOnce(MiniImapConfig) -> MiniImapConfig,
) -> (JmailCore, jmail_protocol::testmock::MiniImap, jmail_protocol::testmock::MiniSmtp, i64, i64) {
    let base = MiniImapConfig::new("me@local.test", "pw123", default_mock_messages());
    let imap = spawn_mini_imap(customize(base)).await;
    let smtp = spawn_mini_smtp(Some(10_485_760), Some(("me@local.test".into(), "pw123".into()))).await;
    let dir = temp_dir(tag);
    let db_path = std::path::Path::new(&dir).join("jmail.db").to_string_lossy().into_owned();
    let core = JmailCore::new(db_path, dir, Some("主密码".into())).expect("new core");
    let account_id = core
        .add_account(account_cfg(imap.addr.port(), smtp.addr.port()), "pw123".into())
        .await
        .expect("add_account");
    let cb = Box::new(SilentCb(Mutex::new(Vec::new())));
    core.sync_account(account_id, cb).await.expect("首同步");
    let inbox = core
        .list_folders(account_id)
        .await
        .expect("folders")
        .into_iter()
        .find(|f| f.remote_name == "INBOX" && f.is_synced)
        .expect("INBOX 已同步");
    (core, imap, smtp, account_id, inbox.id)
}

/// ① `UID SEARCH HEADER Message-ID`：真实表命中 / 大小写不敏感 / 零命中 /
/// 命中表注入覆盖（多命中 + 显式零命中 = 服务端已清理形态）。
#[tokio::test(flavor = "multi_thread")]
async fn w36_search_header_hit_and_miss_real_table_and_injection() {
    let imap = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw123", default_mock_messages())).await;
    let mut c = ImapClient::new(ImapConfig::new(
        imap.addr.ip().to_string(),
        imap.addr.port(),
        Security::None,
    ));
    c.connect().await.expect("connect");
    c.login("me@local.test", "pw123").await.expect("login");
    c.select("INBOX").await.expect("select");

    // 真实表命中：fixture 第一封 mid = <1@mock.local>
    assert_eq!(
        c.search_uid_message_id("INBOX", "<1@mock.local>").await.expect("search hit"),
        vec![1],
        "真实表按 Message-ID 命中真实 uid"
    );
    // HEADER 检索大小写不敏感（RFC 3501 语义）
    assert_eq!(
        c.search_uid_message_id("INBOX", "<1@MOCK.LOCAL>").await.expect("search ci"),
        vec![1],
        "Message-ID 检索大小写不敏感"
    );
    // 零命中：`* SEARCH` 空响应 → 空 vec
    assert!(
        c.search_uid_message_id("INBOX", "<gone@nowhere.test>").await.expect("search miss").is_empty(),
        "不存在的 Message-ID 必须零命中"
    );

    // 命中表注入：多命中形态（uid 错位原件仍在真实 uid 场景）
    imap.control.set_search_header_hits("<1@mock.local>", vec![7, 42]);
    assert_eq!(
        c.search_uid_message_id("INBOX", "<1@mock.local>").await.expect("injected multi"),
        vec![7, 42],
        "注入表覆盖真实表匹配（多命中）"
    );
    // 注入显式零命中（QQ 反垃圾清理后检索不见原件形态）
    imap.control.set_search_header_hits("<1@mock.local>", vec![]);
    assert!(
        c.search_uid_message_id("INBOX", "<1@mock.local>").await.expect("injected zero").is_empty(),
        "注入空集 = 服务端已清理零命中"
    );

    // 命令记录确认 SEARCH HEADER 行真实发出
    assert!(
        imap.control.commands().iter().any(|x| x.contains("UID SEARCH HEADER Message-ID")),
        "mock 必须记录 UID SEARCH HEADER 命令: {:?}",
        imap.control.commands()
    );
}

/// ② stale 复核命中 → 改真实 uid 重试 COPY 全链：本地 uid=1 的 COPY 被拒
/// `Mails not exist` → SEARCH HEADER 复核命中真实 uid=42 → 重试 COPY 成功 →
/// COPYUID 真实 uid 回写本地行（复现 decide_stale_recovery Some 分支）。
#[tokio::test(flavor = "multi_thread")]
async fn w36_stale_recovered_retry_copy_full_chain() {
    let (core, imap, _smtp, _account_id, inbox_id) =
        setup_with("stale_retry", |c| c).await;

    let msgs = core.list_messages(inbox_id, 0, 1).await.expect("msgs");
    let mid_row = &msgs[0];
    let (mid, local_uid) = (mid_row.id, mid_row.uid);
    let mid_header = format!("<{local_uid}@mock.local>");

    // 注入：本地 uid 的 COPY 被拒（stale 文案）；复核命中真实 uid=42
    imap.control.set_copy_reject_uid(Some(local_uid as u32));
    imap.control.set_search_header_hits(&mid_header, vec![42]);

    let before = imap.control.commands().len();
    core.move_message(mid, inbox_id).await.expect("stale 重试链 move 成功");

    let cmds = imap.control.commands();
    let replay = &cmds[before..];
    // 命令序列：COPY 本地uid（被拒）→ SEARCH HEADER（复核）→ COPY 42（真 uid 重试）
    let copy_pat = format!("UID COPY {local_uid} ");
    let search_pat = format!("UID SEARCH HEADER Message-ID \"{mid_header}\"");
    let i_copy1 = replay.iter().position(|c| c.contains(&copy_pat)).expect("首次 COPY 本地 uid 缺失");
    let i_search = replay
        .iter()
        .position(|c| c.contains(&search_pat))
        .expect("复核 SEARCH HEADER 缺失");
    let i_copy42 = replay.iter().position(|c| c.contains("UID COPY 42 ")).expect("真 uid 重试 COPY 缺失");
    assert!(
        i_copy1 < i_search && i_search < i_copy42,
        "命令序必须 COPY被拒→SEARCH→COPY重试: {replay:?}"
    );

    // COPYUID 真实 uid 回写（重试 COPY 的 mock dst = 4242*1000+2+1 = 4242003；
    // 若回退 UIDNEXT-1 推定只会得到 2——精确区分两路径）
    let after = core.list_messages(inbox_id, 0, 10).await.expect("after move");
    let m = after.iter().find(|m| m.id == mid).expect("行仍在 INBOX");
    assert_eq!(m.uid, 4242003, "重试 COPY 的 COPYUID 真实 uid 回写: uid={}", m.uid);
}

/// ③ stale 复核零命中 → 本地迁移收敛：COPY 被拒 → SEARCH 零命中 → 无重试、
/// 无 uid 回写，move 整体成功不报错（decide_stale_recovery None 分支）。
#[tokio::test(flavor = "multi_thread")]
async fn w36_stale_cleaned_zero_hit_converges_locally() {
    let (core, imap, _smtp, _account_id, inbox_id) =
        setup_with("stale_zero", |c| c).await;

    let msgs = core.list_messages(inbox_id, 0, 1).await.expect("msgs");
    let mid_row = &msgs[0];
    let (mid, local_uid) = (mid_row.id, mid_row.uid);
    let mid_header = format!("<{local_uid}@mock.local>");

    // 注入：COPY 被拒 + 复核零命中（服务端确已清理）
    imap.control.set_copy_reject_uid(Some(local_uid as u32));
    imap.control.set_search_header_hits(&mid_header, vec![]);

    let before = imap.control.commands().len();
    core.move_message(mid, inbox_id).await.expect("零命中收敛不报错");

    let cmds = imap.control.commands();
    let replay = &cmds[before..];
    let copy_count = replay.iter().filter(|c| c.contains("UID COPY")).count();
    assert_eq!(copy_count, 1, "仅首次 COPY，零命中不得重试: {replay:?}");
    assert!(
        replay.iter().any(|c| c.contains("UID SEARCH HEADER Message-ID")),
        "零命中前必须先复核 SEARCH: {replay:?}"
    );

    // 本地迁移收敛：行仍在 INBOX（同夹迁移），uid 不回写（保持本地原 uid）
    let after = core.list_messages(inbox_id, 0, 10).await.expect("after move");
    let m = after.iter().find(|m| m.id == mid).expect("行仍在 INBOX");
    assert_eq!(m.uid, local_uid, "stale 零命中本地迁移无 uid 回写: uid={}", m.uid);
}

/// ④ COPYUID untagged 形态（`* OK [COPYUID …]` + tagged 行纯 OK）被
/// parse_copyuid 消化并回写真实 uid（若未消化会回退 UIDNEXT-1=2——断言
/// 4242003 精确区分两路径）。
#[tokio::test(flavor = "multi_thread")]
async fn w36_copyuid_untagged_form_direct_move() {
    let (core, imap, _smtp, _account_id, inbox_id) =
        setup_with("copyuid_untagged", |c| MiniImapConfig {
            copy_uid_style: CopyUidStyle::Untagged,
            ..c
        })
        .await;

    let msgs = core.list_messages(inbox_id, 0, 1).await.expect("msgs");
    let (mid, local_uid) = (msgs[0].id, msgs[0].uid);

    let before = imap.control.commands().len();
    core.move_message(mid, inbox_id).await.expect("直连 move 成功");

    let replay = &imap.control.commands()[before..];
    let copy_pat = format!("UID COPY {local_uid} ");
    assert!(replay.iter().any(|c| c.contains(&copy_pat)), "直连远端 COPY: {replay:?}");
    let after = core.list_messages(inbox_id, 0, 10).await.expect("after move");
    let m = after.iter().find(|m| m.id == mid).expect("行仍在 INBOX");
    assert_eq!(
        m.uid, 4242003,
        "untagged COPYUID 形态被 parse_copyuid 消化并回写（非 UIDNEXT-1 推定 2）: uid={}",
        m.uid
    );
}

/// ⑤ COPYUID 缺失（无 UIDPLUS 老服务器，Missing 形态）→ copy_uid_with_copyuid
/// 返回 (0,0) → 目标夹 UIDNEXT 探测（空夹 uidnext=1 → 0）→ 不回写 uid 的
/// 回退安全路径；本地迁移照常收敛。
#[tokio::test(flavor = "multi_thread")]
async fn w36_copyuid_missing_falls_back_no_uid_write() {
    let (core, imap, _smtp, account_id, _inbox_id) = setup_with(
        "copyuid_missing",
        |c| MiniImapConfig {
            list_lines: Some(vec![
                r#"* LIST (\HasNoChildren) "/" INBOX"#.into(),
                r#"* LIST (\Archive) "/" "Archive""#.into(),
            ]),
            copy_uid_style: CopyUidStyle::Missing,
            ..c
        },
    )
    .await;

    // Archive 空夹首同步后已同步（收取轮 exists==0 分支置 is_synced）
    let archive = core
        .list_folders(account_id)
        .await
        .expect("folders")
        .into_iter()
        .find(|f| f.remote_name == "Archive" && f.is_synced)
        .expect("Archive 已同步");

    let inbox = core
        .list_folders(account_id)
        .await
        .expect("folders")
        .into_iter()
        .find(|f| f.remote_name == "INBOX")
        .expect("INBOX");
    let msgs = core.list_messages(inbox.id, 0, 1).await.expect("msgs");
    let (mid, local_uid) = (msgs[0].id, msgs[0].uid);

    let before = imap.control.commands().len();
    core.move_message(mid, archive.id).await.expect("老服务器回退 move 成功");

    let replay = &imap.control.commands()[before..];
    let copy_pat = format!("UID COPY {local_uid} ");
    assert!(replay.iter().any(|c| c.contains(&copy_pat)), "远端 COPY: {replay:?}");
    assert!(
        replay.iter().any(|c| c.to_ascii_uppercase().contains("SELECT") && c.contains("Archive")),
        "COPYUID 缺失必须回退探测目标夹 UIDNEXT: {replay:?}"
    );

    // 本地迁移收敛；uid 保持原值（uidnext-1=0 → 不回写，老服务器安全路径）
    let after = core.list_messages(archive.id, 0, 10).await.expect("after move");
    assert_eq!(after.len(), 1, "行已迁移 Archive");
    assert_eq!(
        after[0].uid, local_uid,
        "COPYUID 缺失 → (0,0) → 推定 0 → 不回写 uid: uid={}",
        after[0].uid
    );
}
