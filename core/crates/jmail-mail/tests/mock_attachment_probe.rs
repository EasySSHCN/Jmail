// mock IMAP 的第 4 封邮件（multipart/mixed + mock-attachment.txt）能否被 extract_attachments 正确识别。
//
// 背景：2026-12-12 R-202005 附件条真机取证前，先用这个测试证明"数据层是通的"——
// 避免在设备上白跑一趟。fixture 由 scripts/mock_imap.py 的 build_raw() 生成（UID 4）。
use std::fs;
use std::path::PathBuf;

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixture-mock-attachment.eml")
}

#[test]
fn mock_multipart_yields_attachment() {
    let raw = fs::read(fixture()).expect("read fixture");
    let atts = jmail_mail::extract_attachments(&raw);
    eprintln!("extracted {} attachment(s)", atts.len());
    for a in &atts {
        eprintln!("  filename={:?} mime={:?} size={}", a.filename, a.mime_type, a.size);
    }
    assert!(!atts.is_empty(), "expected at least one attachment from the mock multipart message");
    assert!(
        atts.iter().any(|a| a.filename == "mock-attachment.txt"),
        "expected filename mock-attachment.txt, got: {:?}",
        atts.iter().map(|a| a.filename.clone()).collect::<Vec<_>>()
    );
}