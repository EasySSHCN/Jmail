// 验证：修复后的 mock BODY[TEXT]（1073 字节，multipart body）能否被 extract_attachments 解析
use std::fs;

#[test]
fn body_text_section_yields_attachment() {
    let raw = fs::read(r"B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\.tmp\bodytext_only.bin").expect("read body text");
    eprintln!("input bytes = {}", raw.len());
    let atts = jmail_mail::extract_attachments(&raw);
    eprintln!("extracted {} attachment(s)", atts.len());
    for a in &atts {
        eprintln!("  filename={:?} mime={:?} size={}", a.filename, a.mime_type, a.size);
    }
    assert!(!atts.is_empty(), "BODY[TEXT] section should yield at least one attachment");
    assert!(atts.iter().any(|a| a.filename == "mock-attachment.txt"), "expected mock-attachment.txt");
}