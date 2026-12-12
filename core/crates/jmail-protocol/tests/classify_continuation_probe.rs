// 验证 classify_line 对 mock 发的 "+ idling\r\n" 的判定
use jmail_protocol::imap_parser::{classify_line, LineKind};

#[test]
fn plus_idling_is_continuation() {
    let cases: Vec<(&[u8], &str)> = vec![
        (b"+ idling\r\n", "typical mock output CRLF"),
        (b"+ idling\n", "LF only"),
        (b"+ idling", "no terminator"),
        (b"+\r\n", "empty continuation"),
    ];
    for (raw, desc) in cases {
        let kind = classify_line(raw);
        let is_cont = matches!(kind, LineKind::Continuation(_));
        eprintln!("{:?} ({}) -> continuation={}", String::from_utf8_lossy(raw), desc, is_cont);
    }
    assert!(matches!(classify_line(b"+ idling\r\n"), LineKind::Continuation(_)),
        "+ idling CRLF must classify as Continuation");
}