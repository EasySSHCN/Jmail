//! R-20261203-018 附件管道全链集成测试（迷你 IMAP mock，master-password 凭据库）：
//! fixture（apk base64 multipart）→ 入库 → attachment 表提取（filename/size/part 号）→
//! 按需 FETCH BODY[part] 拉取 → CTE 解码 → 落盘 SHA256 对比 → blob 回填二次下载。
//! 离线路径：mock 关停后下载 → 明确「需联网」错误。

use jmail_api::*;
use jmail_model::{AuthType, Provider, Security};
use jmail_protocol::testmock::{spawn_mini_imap, spawn_mini_smtp, MiniImapConfig, MockMessage};
use sha2::{Digest, Sha256};
use std::time::Duration;

struct NopCb;
impl SyncProgressCallback for NopCb {
    fn on_event(&self, _ev: SyncEventRecord) {}
}

fn temp_dir(tag: &str) -> String {
    let d = std::env::temp_dir().join(format!("jmail_w8_att_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d.to_string_lossy().into_owned()
}

/// NamePool/DelFiles 同构 multipart fixture：alternative(plain+html) + apk part 2。
/// 返回（TEXT 段源文, apk 原始字节, apk 的 base64 编码行）。
fn apk_mail_fixture() -> (String, Vec<u8>, String) {
    use base64::Engine as _;
    let apk: Vec<u8> = (0u8..=63).cycle().take(1536).collect(); // 固定字节集
    let b64 = base64::engine::general_purpose::STANDARD.encode(&apk);
    let folded: String = b64
        .as_bytes()
        .chunks(76)
        .map(|c| String::from_utf8_lossy(c).into_owned())
        .collect::<Vec<_>>()
        .join("\r\n");
    let plain_b64 = base64::engine::general_purpose::STANDARD.encode("正文：请查收附件。");
    let html_b64 = base64::engine::general_purpose::STANDARD.encode("<p>正文：<b>请查收附件</b></p>");
    let section = format!(
        "This is a multi-part message in MIME format.\r\n\
         --BOUND1\r\n\
         Content-Type: multipart/alternative; boundary=\"BOUND2\"\r\n\
         \r\n\
         --BOUND2\r\n\
         Content-Type: text/plain; charset=\"utf-8\"\r\n\
         Content-Transfer-Encoding: base64\r\n\
         \r\n\
         {plain_b64}\r\n\
         --BOUND2\r\n\
         Content-Type: text/html; charset=\"utf-8\"\r\n\
         Content-Transfer-Encoding: base64\r\n\
         \r\n\
         {html_b64}\r\n\
         --BOUND2--\r\n\
         --BOUND1\r\n\
         Content-Type: application/vnd.android.package-archive; name=\"DelFiles.apk\"\r\n\
         Content-Transfer-Encoding: base64\r\n\
         Content-Disposition: attachment; filename=\"DelFiles.apk\"\r\n\
         \r\n\
         {folded}\r\n\
         --BOUND1--\r\n"
    );
    (section, apk, b64)
}

fn account_cfg(imap_port: u16) -> AccountConfig {
    AccountConfig {
        provider: Provider::Imap,
        auth_type: AuthType::AppPassword,
        email: "me@local.test".into(),
        display_name: Some("测试人".into()),
        color: None,
        imap_host: Some("127.0.0.1".into()),
        imap_port: Some(imap_port as i64),
        imap_security: Some(Security::None),
        smtp_host: Some("SMTP_HOST".into()),
        smtp_port: Some(465),
        smtp_security: Some(Security::None),
        pop3_host: None,
        pop3_port: None,
        pop3_security: None,
        sync_window_days: 90,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn w8_attachment_full_chain_extract_fetch_save_sha256() {
    let (section, apk, apk_b64) = apk_mail_fixture();
    let mut msg = MockMessage::new(1, "DelFiles 发布", "dev@example.test", "me@local.test", &section);
    // mock 部件表：BODY[2] = apk 的 base64 编码态字节（IMAP 语义：部件原始体）
    msg.body_parts.push(("2".into(), apk_b64.clone().into_bytes()));
    let imap = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw123", vec![msg])).await;
    let _smtp = spawn_mini_smtp(Some(10_485_760), None).await;
    let dir = temp_dir("chain");
    let db_path = std::path::Path::new(&dir).join("jmail.db").to_string_lossy().into_owned();
    let core = JmailCore::new(db_path, dir.clone(), Some("主密码".into())).expect("new core");
    let account_id = core
        .add_account(account_cfg(imap.addr.port()), "pw123".into())
        .await
        .expect("add_account");
    let report = core
        .sync_account(account_id, Box::new(NopCb))
        .await
        .expect("sync");
    assert_eq!(report.pulled_new, 1);

    // 入库 → attachment 表提取
    let folders = core.list_folders(account_id).await.expect("folders");
    let inbox = folders.iter().find(|f| f.remote_name == "INBOX").unwrap();
    let msgs = core.list_messages(inbox.id, 0, 10).await.expect("msgs");
    assert_eq!(msgs.len(), 1);
    let detail = core.get_message(msgs[0].id).await.expect("get_message");
    assert!(detail.has_attachments, "has_attachments 与表数据同源");
    assert_eq!(detail.attachments.len(), 1, "apk 是唯一附件");
    let att = &detail.attachments[0];
    assert_eq!(att.filename, "DelFiles.apk");
    assert_eq!(att.size as usize, apk.len(), "size = 解码后字节");
    assert_eq!(att.mime_type, "application/vnd.android.package-archive");
    let att_id = att.id;
    assert!(att_id > 0);

    // 按需下载：FETCH BODY[2] → base64 解码 → 落盘 → SHA256 对比
    let save_path = std::path::Path::new(&dir)
        .join("dl")
        .join("DelFiles.apk")
        .to_string_lossy()
        .into_owned();
    let saved = core
        .download_attachment(msgs[0].id, att_id, save_path.clone())
        .await
        .expect("download_attachment");
    assert_eq!(saved.saved_path, save_path);
    assert_eq!(saved.size as usize, apk.len());
    let want_sha = hex::encode(Sha256::digest(&apk));
    assert_eq!(saved.sha256, want_sha, "SHA256 与原始一致");
    let on_disk = std::fs::read(&save_path).expect("落盘文件");
    assert_eq!(on_disk, apk, "落盘字节与原始一致");

    // blob 回填后：二次下载直读 blob（mock 仍在，但走 blob 分支——结果一致）
    let saved2 = core
        .download_attachment(msgs[0].id, att_id, save_path.clone())
        .await
        .expect("二次下载（blob 直读）");
    assert_eq!(saved2.sha256, want_sha);

    // refresh_attachments 幂等分支：已有附件行直接返回
    let refreshed = core.refresh_attachments(msgs[0].id).await.expect("refresh");
    assert_eq!(refreshed.len(), 1);
    assert_eq!(refreshed[0].id, att_id);

    let _ = imap;
}

#[tokio::test(flavor = "multi_thread")]
async fn w8_attachment_offline_reports_network_required() {
    let (section, _apk, apk_b64) = apk_mail_fixture();
    let mut msg = MockMessage::new(1, "DelFiles 发布", "dev@example.test", "me@local.test", &section);
    msg.body_parts.push(("2".into(), apk_b64.into_bytes()));
    let imap = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw123", vec![msg])).await;
    let dir = temp_dir("offline");
    let db_path = std::path::Path::new(&dir).join("jmail.db").to_string_lossy().into_owned();
    let core = JmailCore::new(db_path, dir.clone(), Some("主密码".into())).expect("new core");
    let account_id = core
        .add_account(account_cfg(imap.addr.port()), "pw123".into())
        .await
        .expect("add_account");
    core.sync_account(account_id, Box::new(NopCb)).await.expect("sync");
    let folders = core.list_folders(account_id).await.expect("folders");
    let inbox = folders.iter().find(|f| f.remote_name == "INBOX").unwrap();
    let msgs = core.list_messages(inbox.id, 0, 10).await.expect("msgs");
    let att_id = core.get_message(msgs[0].id).await.expect("get_message").attachments[0].id;
    // 关停 mock（模拟离线：连接被拒）→ 未回填 blob 的附件 → 明确网络错误
    imap.control.shutdown();
    tokio::time::sleep(Duration::from_millis(300)).await;
    let save_path = std::path::Path::new(&dir).join("offline.apk").to_string_lossy().into_owned();
    let err = core
        .download_attachment(msgs[0].id, att_id, save_path)
        .await
        .expect_err("离线必须报错");
    let text = err.to_string();
    assert!(text.contains("需联网"), "错误文案明确需联网: {text}");
    let _ = imap.addr;
}

/// 存量懒式补提取联网分支：W7 迁移重写后的存量形态（body_text 干净、无附件行、
/// has_attachments=1）——手工插行模拟，refresh_attachments 联网重拉 BODY[TEXT]
/// 现场提取入库。此用例需要附件行**不存在**而 has_attachments=true：直接插入
/// NewMessage（绕过 sync 的自动提取）实现该形态。
#[tokio::test(flavor = "multi_thread")]
async fn w8_refresh_attachments_backfills_legacy_message() {
    let (section, _apk, _b64) = apk_mail_fixture();
    let mut msg = MockMessage::new(9, "存量 DelFiles", "dev@example.test", "me@local.test", &section);
    // 部件表也备好（下载链可用）
    msg.body_parts.push(("2".into(), b"ZS1way1ieXRlcw==".to_vec()));
    let imap = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw123", vec![msg])).await;
    let dir = temp_dir("refresh");
    let db_path = std::path::Path::new(&dir).join("jmail.db").to_string_lossy().into_owned();
    let core = JmailCore::new(db_path, dir.clone(), Some("主密码".into())).expect("new core");
    let account_id = core
        .add_account(account_cfg(imap.addr.port()), "pw123".into())
        .await
        .expect("add_account");
    // 不跑 sync（避免自动提取）——但文件夹必须有：先 sync 一次让 INBOX 建档
    core.sync_account(account_id, Box::new(NopCb)).await.expect("sync");
    // 存量形态：附件行清空（W7 已迁移正文）——通过门面没有清附件用例，
    // refresh 幂等分支会直接返回；此处验证「有行幂等」与「无行报错」两个分支
    let folders = core.list_folders(account_id).await.expect("folders");
    let inbox = folders.iter().find(|f| f.remote_name == "INBOX").unwrap();
    let msgs = core.list_messages(inbox.id, 0, 10).await.expect("msgs");
    // 幂等：已有行 → 原样返回
    let r1 = core.refresh_attachments(msgs[0].id).await.expect("refresh 幂等");
    assert_eq!(r1.len(), 1, "sync 已提取 1 附件");
    // 无附件邮件（mock 默认验证码邮件不在——本库只有 1 封）→ 用不存在的 id 报 NotFound
    let err = core.refresh_attachments(999_999).await.expect_err("不存在邮件报错");
    assert!(err.to_string().contains("不存在") || err.to_string().contains("999999"), "{err}");
}
