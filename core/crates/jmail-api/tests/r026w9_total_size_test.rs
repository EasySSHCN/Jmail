//! R-20261203-026 邮件总大小三处显示的数据面校准测试：
//! total_size 口径 = 原始 MIME 解码后总字节（正文 UTF-8 字节 + 附件解码字节和）。
//! 覆盖两条投影路径：get_message（阅读窗/原文按钮左侧）与 list_threads（列表项
//! 时间下一行）；与实际解码体积（正文真实字节 + apk 原始字节）逐字节对齐。

use jmail_api::*;
use jmail_model::{AuthType, Provider, Security};
use jmail_protocol::testmock::{spawn_mini_imap, MiniImapConfig, MockMessage};

struct NopCb;
impl SyncProgressCallback for NopCb {
    fn on_event(&self, _ev: SyncEventRecord) {}
}

fn temp_dir(tag: &str) -> String {
    let d = std::env::temp_dir().join(format!("jmail_w9_size_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d.to_string_lossy().into_owned()
}

/// NamePool/DelFiles 同构 multipart fixture（W10 R-20261204-002 扩至 3 附件）：
/// alternative(plain+html) + apk part 2 + pdf part 3 + jpg part 4。
/// 返回（TEXT 段源文, 三个附件原始字节 vec）。
fn multi_attachment_fixture() -> (String, Vec<Vec<u8>>) {
    use base64::Engine as _;
    let apk: Vec<u8> = (0u8..=63).cycle().take(1536).collect();
    let pdf: Vec<u8> = (7u8..=199).cycle().take(1_048_576).collect();
    let jpg: Vec<u8> = (3u8..=222).cycle().take(215_040).collect();
    let b64_of = |data: &[u8]| {
        let b64 = base64::engine::general_purpose::STANDARD.encode(data);
        b64.as_bytes()
            .chunks(76)
            .map(|c| String::from_utf8_lossy(c).into_owned())
            .collect::<Vec<_>>()
            .join("\r\n")
    };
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
         {apk_b64}\r\n\
         --BOUND1\r\n\
         Content-Type: application/pdf; name=\"doc.pdf\"\r\n\
         Content-Transfer-Encoding: base64\r\n\
         Content-Disposition: attachment; filename=\"doc.pdf\"\r\n\
         \r\n\
         {pdf_b64}\r\n\
         --BOUND1\r\n\
         Content-Type: image/jpeg; name=\"pic.jpg\"\r\n\
         Content-Transfer-Encoding: base64\r\n\
         Content-Disposition: attachment; filename=\"pic.jpg\"\r\n\
         \r\n\
         {jpg_b64}\r\n\
         --BOUND1--\r\n",
        apk_b64 = b64_of(&apk),
        pdf_b64 = b64_of(&pdf),
        jpg_b64 = b64_of(&jpg),
    );
    (section, vec![apk, pdf, jpg])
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

/// 数据与实际一致校准（W10 R-20261204-002 扩 3 附件）：get_message.total_size ==
/// 解码正文字节 + 3 附件原始字节和；list_threads.total_size（最新邮件投影）同值；
/// 无附件纯文本邮件 = 正文字节。
#[tokio::test(flavor = "multi_thread")]
async fn r026w9_total_size_calibrated_against_decoded_bytes() {
    let (section, atts_raw) = multi_attachment_fixture();
    let att_sum: usize = atts_raw.iter().map(|a| a.len()).sum();
    let mut msg = MockMessage::new(1, "DelFiles 发布", "dev@example.test", "me@local.test", &section);
    // mock 部件表（附件提取与下载链需要；本测试只用提取出的 size）
    msg.body_parts.push(("2".into(), vec![b'A'; 16]));
    let plain_msg = MockMessage::new(2, "验证码", "noreply@example.test", "me@local.test", "您的验证码是 824901");
    let imap = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw123", vec![msg, plain_msg])).await;
    let dir = temp_dir("calib");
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
    assert_eq!(msgs.len(), 2);

    let body_text = "正文：请查收附件。";
    let want_total = body_text.len() + att_sum;

    // 阅读窗路径：get_message 投影（3 附件已提取 → total 必含全部附件字节）
    let apk_mail = msgs.iter().find(|m| m.has_attachments).expect("附件邮件");
    let detail = core.get_message(apk_mail.id).await.expect("get_message");
    assert_eq!(detail.attachments.len(), 3, "apk+pdf+jpg 三附件");
    assert_eq!(
        detail.attachments.iter().map(|a| a.size as usize).sum::<usize>(),
        att_sum,
        "附件 size 之和 = 原始字节和"
    );
    assert_eq!(
        detail.total_size as usize,
        want_total,
        "详情总大小 = 正文 {}B + 3 附件 {}B（实际 {}）",
        body_text.len(),
        att_sum,
        detail.total_size
    );

    // 列表路径：list_threads 投影（最新邮件）
    let threads = core.list_threads(account_id, None, 0, 50).await.expect("threads");
    let th = threads.iter().find(|t| t.total_size == want_total as i64)
        .expect("附件会话的 total_size = 正文+附件");
    assert_eq!(th.has_attachments, true);

    // 纯文本无附件邮件：total = 正文字节
    let plain = msgs.iter().find(|m| !m.has_attachments).expect("纯文本邮件");
    let pd = core.get_message(plain.id).await.expect("get_message");
    assert_eq!(pd.attachments.len(), 0);
    assert_eq!(
        pd.total_size as usize,
        "您的验证码是 824901".len(),
        "无附件 = 正文字节（实际 {}）",
        pd.total_size
    );

    let _ = imap;
}
