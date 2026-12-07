//! M1-W28 / R-20261204-085：multipart/mixed 附件邮件编码集成测试——
//! 正文 part 可解析回读 + 附件 part 名称（RFC 2047）与字节（base64 解码）正确 + 无附件回落原口径。

use base64::Engine as _;
use jmail_mail::{build_mime_with_attachments, build_simple_mime, parse_text_body, OutAttachment};

/// 多附件（含中文名）multipart/mixed：结构 + 正文回读 + 附件名/字节还原。
#[test]
fn w28_r085_mime_with_attachments_roundtrip() {
    let payload: Vec<u8> = (0..5000u32).map(|i| (i % 251) as u8).collect();
    let built = build_mime_with_attachments(
        "me@local.test",
        &["to@x.test".to_string()],
        &[],
        "周报与附件",
        "正文第一行\r\n第二行",
        &[
            OutAttachment {
                filename: "报表.xlsx".into(),
                mime_type: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".into(),
                bytes: payload.clone(),
            },
            OutAttachment {
                filename: "notes.txt".into(),
                mime_type: "text/plain".into(),
                bytes: b"plain notes".to_vec(),
            },
        ],
    );
    let text = String::from_utf8(built.bytes.clone()).unwrap();
    assert!(text.contains("Content-Type: multipart/mixed; boundary=\"----jmail-"), "顶层 multipart/mixed");
    assert!(text.contains("Content-Disposition: attachment; filename=\"=?utf-8?B?"), "附件名 RFC 2047 编码");
    assert_eq!(text.matches("Content-Disposition: attachment").count(), 2, "两附件两 part");
    // 正文可解析回读（mail-parser 首个 text part）
    let body = parse_text_body(&built.bytes).expect("正文可解析");
    assert!(body.contains("正文第一行") && body.contains("第二行"), "parsed: {body}");
    // 附件字节可还原：定位 notes.txt part（ASCII 名不经 RFC2047 编码），解码数据块
    let b64blob: String = text
        .lines()
        .skip_while(|l| !l.contains("notes.txt"))
        .skip(3) // Content-Type / Content-Transfer-Encoding / Content-Disposition 行
        .skip_while(|l| l.trim().is_empty()) // 头后空行
        .take_while(|l| !l.starts_with("--")) // MIME boundary 行（--boundary）终止
        .collect();
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(b64blob.trim())
        .expect("附件 base64 可解码");
    assert_eq!(decoded, b"plain notes", "附件字节无损");
}

/// 无附件 → 字节口径与 build_simple_mime 完全一致（除 Message-ID/Date）。
#[test]
fn w28_r085_empty_attachments_falls_back_to_simple() {
    let a = build_mime_with_attachments("me@local.test", &["t@x.test".to_string()], &[], "s", "b", &[]);
    let b = build_simple_mime("me@local.test", &["t@x.test".to_string()], &[], "s", "b");
    let strip = |m: &jmail_mail::BuiltMime| {
        String::from_utf8(m.bytes.clone())
            .unwrap()
            .lines()
            .filter(|l| !l.starts_with("Message-ID:") && !l.starts_with("Date:"))
            .collect::<Vec<_>>()
            .join("\r\n")
    };
    assert_eq!(strip(&a), strip(&b), "空附件 = 原纯文本口径字节");
}
