//! IMAP 响应解析器（纯函数）：字面量 `{n}`、多行、括号列表、ENVELOPE。
//! 输入为客户端"带字面量内联"组装后的完整响应行（见 `imap::read_line_with_literals`）。

use crate::Envelope;
use crate::ProtocolError;
use jmail_model::Address;

/// 解析后的 IMAP 数据项。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    /// 裸原子（含 BODY[TEXT]、内部日期等；方括号并入原子）。
    Atom(String),
    /// 带引号字符串（已去引号、已解转义）。
    Quoted(String),
    /// 字面量原始字节（内联读取所得）。
    Literal(Vec<u8>),
    /// 括号列表。
    List(Vec<Item>),
    /// NIL。
    Nil,
}

impl Item {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Item::Atom(s) | Item::Quoted(s) => Some(s.as_str()),
            Item::Literal(b) => std::str::from_utf8(b).ok(),
            _ => None,
        }
    }
    pub fn as_list(&self) -> Option<&[Item]> {
        match self {
            Item::List(v) => Some(v),
            _ => None,
        }
    }
    /// 地址项 → `Address`（(name adl mailbox host)；NIL/空段处理）。
    pub fn as_address(&self) -> Option<Address> {
        let parts = self.as_list()?;
        let name = parts.first().and_then(|i| i.as_str()).filter(|s| !s.is_empty()).map(str::to_owned);
        let mailbox = parts.get(2).and_then(|i| i.as_str()).filter(|s| !s.is_empty())?;
        let host = parts.get(3).and_then(|i| i.as_str()).filter(|s| !s.is_empty())?;
        Some(Address { name, email: format!("{mailbox}@{host}") })
    }
}

struct Cursor<'a> {
    b: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn peek(&self) -> Option<u8> {
        self.b.get(self.pos).copied()
    }
    fn bump(&mut self) -> Option<u8> {
        let c = self.peek()?;
        self.pos += 1;
        Some(c)
    }
    fn skip_spaces(&mut self) {
        while matches!(self.peek(), Some(b' ') | Some(b'\r') | Some(b'\n') | Some(b'\t')) {
            self.pos += 1;
        }
    }
}

/// 解析一段响应为数据项序列（顶层按空白分隔的多项）。
pub fn parse_items(bytes: &[u8]) -> Result<Vec<Item>, ProtocolError> {
    let mut c = Cursor { b: bytes, pos: 0 };
    let mut out = Vec::new();
    loop {
        c.skip_spaces();
        if c.peek().is_none() {
            break;
        }
        out.push(parse_item(&mut c)?);
    }
    Ok(out)
}

fn parse_item(c: &mut Cursor<'_>) -> Result<Item, ProtocolError> {
    c.skip_spaces();
    let start_pos = c.pos;
    let item = parse_item_inner(c)?;
    if c.pos == start_pos {
        // 解析器无进展 → 防御性报错（避免调用方无限循环）
        return Err(ProtocolError::Proto("解析无进展（未知字节序列）".into()));
    }
    Ok(item)
}

fn parse_item_inner(c: &mut Cursor<'_>) -> Result<Item, ProtocolError> {
    c.skip_spaces();
    match c.peek() {
        None => Err(ProtocolError::Proto("解析意外终止".into())),
        Some(b'(') => {
            c.bump();
            let mut list = Vec::new();
            loop {
                c.skip_spaces();
                match c.peek() {
                    Some(b')') => {
                        c.bump();
                        return Ok(Item::List(list));
                    }
                    None => return Err(ProtocolError::Proto("括号未闭合".into())),
                    _ => list.push(parse_item(c)?),
                }
            }
        }
        Some(b'"') => {
            c.bump();
            let mut s = Vec::new();
            loop {
                match c.bump() {
                    None => return Err(ProtocolError::Proto("引号未闭合".into())),
                    Some(b'"') => break,
                    Some(b'\\') => {
                        if let Some(esc) = c.bump() {
                            s.push(esc);
                        }
                    }
                    Some(ch) => s.push(ch),
                }
            }
            Ok(Item::Quoted(String::from_utf8_lossy(&s).into_owned()))
        }
        Some(b'{') => {
            // 字面量内联形：{N}\r\n<N 字节>
            c.bump();
            let mut num = 0usize;
            while let Some(d) = c.peek() {
                if d.is_ascii_digit() {
                    num = num * 10 + (d - b'0') as usize;
                    c.bump();
                } else {
                    break;
                }
            }
            // 跳过 } + 可能的 +（LITERAL+）+ CRLF
            while let Some(d) = c.peek() {
                c.bump();
                if d == b'\n' {
                    break;
                }
            }
            if c.pos + num > c.b.len() {
                return Err(ProtocolError::Proto(format!("字面量声明 {num} 字节但载荷不足")));
            }
            let lit = c.b[c.pos..c.pos + num].to_vec();
            c.pos += num;
            Ok(Item::Literal(lit))
        }
        Some(_) => {
            let start = c.pos;
            while let Some(d) = c.peek() {
                if matches!(d, b' ' | b'(' | b')' | b'"' | b'{' | b'\r' | b'\n') {
                    break;
                }
                c.bump();
            }
            let atom = &c.b[start..c.pos];
            let s = String::from_utf8_lossy(atom).into_owned();
            if s.eq_ignore_ascii_case("NIL") {
                Ok(Item::Nil)
            } else {
                Ok(Item::Atom(s))
            }
        }
    }
}

/// 响应行分类。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineKind {
    /// `* ...`
    Untagged(Vec<u8>),
    /// `+ ...`（继续命令，IDLE/DATA）
    Continuation(String),
    /// `<tag> <STATUS> <text...>`
    Tagged { tag: String, ok: bool, no: bool, bad: bool, text: String },
    /// 其他（空行等）
    Other,
}

/// 分类一行（不含 CRLF；字面量已内联时首行同样成立）。
pub fn classify_line(line: &[u8]) -> LineKind {
    let trimmed: &[u8] = {
        let mut t = line;
        while let Some(last) = t.last() {
            if *last == b'\r' || *last == b'\n' {
                t = &t[..t.len() - 1];
            } else {
                break;
            }
        }
        t
    };
    let s = String::from_utf8_lossy(trimmed);
    let mut parts = s.splitn(3, ' ');
    match parts.next() {
        Some("*") => LineKind::Untagged(trimmed[2..].to_vec()),
        Some("+") => LineKind::Continuation(s[1..].trim().to_string()),
        Some(tag) if !tag.is_empty() && tag.chars().all(|c| c.is_ascii_alphanumeric()) => {
            let status = parts.next().unwrap_or("");
            let text = parts.next().unwrap_or("").trim().to_string();
            let up = status.to_ascii_uppercase();
            LineKind::Tagged {
                tag: tag.to_string(),
                ok: up == "OK",
                no: up == "NO",
                bad: up == "BAD",
                text,
            }
        }
        _ => LineKind::Other,
    }
}

/// FETCH 属性（`(UID n FLAGS (...) ENVELOPE (...) BODY[HEADER] ... BODY[TEXT] ...)`）。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FetchAttrs {
    pub uid: Option<u32>,
    pub seq: u32,
    pub flags: Vec<String>,
    pub internal_date: Option<String>,
    pub envelope: Option<Envelope>,
    pub header: Option<Vec<u8>>,
    pub body: Option<Vec<u8>>,
    pub size: Option<u64>,
}

/// 解析一条 `* <seq> FETCH (...)` 响应（接受整行或去掉 `* ` 前缀的载荷，自适应）。
pub fn parse_fetch_response(untagged: &[u8]) -> Result<Option<FetchAttrs>, ProtocolError> {
    // 兼容调用方传整行（含 "* " 前缀）
    let payload: &[u8] = if untagged.starts_with(b"* ") { &untagged[2..] } else { untagged };
    let items = parse_items(payload)?;
    if items.len() < 2 {
        return Ok(None);
    }
    let seq: u32 = items[0]
        .as_str()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| ProtocolError::Proto("FETCH 序号不可解析".into()))?;
    if !matches!(&items[1], Item::Atom(a) if a.eq_ignore_ascii_case("FETCH")) {
        return Ok(None);
    }
    let pairs = items[2].as_list().ok_or_else(|| ProtocolError::Proto("FETCH 载荷非列表".into()))?;
    let mut attrs = FetchAttrs { seq, ..Default::default() };
    let mut i = 0;
    while i + 1 < pairs.len() {
        let key = pairs[i].as_str().unwrap_or("").to_ascii_uppercase();
        let val = &pairs[i + 1];
        match key.as_str() {
            "UID" => attrs.uid = val.as_str().and_then(|s| s.parse().ok()),
            "FLAGS" => {
                attrs.flags = val
                    .as_list()
                    .map(|l| l.iter().filter_map(|i| i.as_str().map(str::to_owned)).collect())
                    .unwrap_or_default();
            }
            "INTERNALDATE" => attrs.internal_date = val.as_str().map(str::to_owned),
            "ENVELOPE" => attrs.envelope = parse_envelope(val),
            "RFC822.SIZE" => attrs.size = val.as_str().and_then(|s| s.parse().ok()),
            "BODY[HEADER]" | "RFC822.HEADER" | "BODY.PEEK[HEADER]" => {
                attrs.header = match val {
                    Item::Literal(b) => Some(b.clone()),
                    other => other.as_str().map(|s| s.as_bytes().to_vec()),
                }
            }
            "BODY[TEXT]" | "BODY.PEEK[TEXT]" | "RFC822.TEXT" => {
                attrs.body = match val {
                    Item::Literal(b) => Some(b.clone()),
                    other => other.as_str().map(|s| s.as_bytes().to_vec()),
                }
            }
            // R-20261203-018：任意部件请求（BODY[2]、BODY[2.1]、BODY.PEEK[1.2] 等）
            // → 统一进 attrs.body（部件路径无关语义；fetch_body_part 用）。
            k if k.starts_with("BODY[") || k.starts_with("BODY.PEEK[") => {
                if attrs.body.is_none() {
                    attrs.body = match val {
                        Item::Literal(b) => Some(b.clone()),
                        other => other.as_str().map(|s| s.as_bytes().to_vec()),
                    };
                }
            }
            _ => {}
        }
        i += 2;
    }
    Ok(Some(attrs))
}

/// ENVELOPE → `Envelope`（(date subject from sender reply-to to cc bcc in-reply-to message-id)）。
pub fn parse_envelope(item: &Item) -> Option<Envelope> {
    let l = item.as_list()?;
    if l.len() < 10 {
        return None;
    }
    let addrs = |i: &Item| -> Vec<Address> {
        i.as_list()
            .map(|list| list.iter().filter_map(|a| a.as_address()).collect())
            .unwrap_or_default()
    };
    let text = |i: &Item| -> Option<String> { i.as_str().filter(|s| !s.is_empty()).map(str::to_owned) };
    Some(Envelope {
        date: text(&l[0]),
        subject: text(&l[1]),
        from: addrs(&l[2]),
        sender: addrs(&l[3]),
        reply_to: addrs(&l[4]),
        to: addrs(&l[5]),
        cc: addrs(&l[6]),
        bcc: addrs(&l[7]),
        in_reply_to: text(&l[8]),
        message_id: text(&l[9]),
    })
}

/// LIST 行 → (attrs, 分隔符, 名称)。形如 `(\HasNoChildren) "/" INBOX`。
/// 分隔符为 NIL（或空串）时返回 `None`（无层级），不得回退写死 `/`。
pub fn parse_list_response(untagged: &[u8]) -> Option<(Vec<String>, Option<String>, String)> {
    let items = parse_items(untagged).ok()?;
    if items.len() < 3 {
        return None;
    }
    if !matches!(&items[0], Item::Atom(a) if a.eq_ignore_ascii_case("LIST")) {
        return None;
    }
    let attrs = items[1]
        .as_list()
        .map(|l| l.iter().filter_map(|i| i.as_str().map(str::to_owned)).collect())
        .unwrap_or_default();
    let sep = items[2]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    // 名称可能是带引号字符串或裸原子（字面量形由通用 Literal 处理）
    let name = items[3].as_str().map(str::to_owned)?;
    Some((attrs, sep, name))
}

/// `* SEARCH u1 u2 ...` → uid 列表。
pub fn parse_search_response(untagged: &[u8]) -> Vec<u32> {
    let items = match parse_items(untagged) {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };
    if !matches!(&items.first(), Some(Item::Atom(a)) if a.eq_ignore_ascii_case("SEARCH")) {
        return Vec::new();
    }
    items[1..]
        .iter()
        .filter_map(|i| i.as_str().and_then(|s| s.parse().ok()))
        .collect()
}

/// `* <n> EXISTS` / EXPUNGE / `* FLAGS (...)` 事件提取。
pub fn parse_untagged_event(untagged: &[u8]) -> Option<crate::IdleEvent> {
    let s = String::from_utf8_lossy(untagged);
    let mut parts = s.split_whitespace();
    let first = parts.next()?;
    if first.eq_ignore_ascii_case("FLAGS") {
        return Some(crate::IdleEvent::FlagsChanged);
    }
    let n: u32 = first.parse().ok()?;
    match parts.next()?.to_ascii_uppercase().as_str() {
        "EXISTS" => Some(crate::IdleEvent::Exists(n)),
        "EXPUNGE" => Some(crate::IdleEvent::Expunge(n)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_quoted_and_list() {
        let items = parse_items(b"(\"a b\" NIL atom (1 2) \"esc\\\"q\")").unwrap();
        assert_eq!(items.len(), 1);
        let l = items[0].as_list().unwrap();
        assert_eq!(l[0].as_str(), Some("a b"));
        assert_eq!(l[1], Item::Nil);
        assert_eq!(l[2].as_str(), Some("atom"));
        assert_eq!(l[3].as_list().unwrap().len(), 2);
        assert_eq!(l[4].as_str(), Some("esc\"q"));
    }

    #[test]
    fn parse_inline_literal() {
        let mut buf = b"BODY[TEXT] {5}\r\nhello rest".to_vec();
        let items = parse_items(&mut buf).unwrap();
        assert_eq!(items.len(), 3, "literal + 尾随原子");
        assert_eq!(items[0].as_str(), Some("BODY[TEXT]"));
        assert_eq!(items[1], Item::Literal(b"hello".to_vec()));
        assert_eq!(items[2].as_str(), Some("rest"));
    }

    #[test]
    fn classify_lines() {
        assert!(matches!(
            classify_line(b"* 3 EXISTS"),
            LineKind::Untagged(_)
        ));
        assert!(matches!(classify_line(b"+ idling"), LineKind::Continuation(_)));
        let LineKind::Tagged { ok, no, text, .. } = classify_line(b"A0001 OK [READ-WRITE] done") else {
            panic!("tagged");
        };
        assert!(ok && !no);
        assert!(text.contains("READ-WRITE"));
        let LineKind::Tagged { no, text, .. } = classify_line(b"A0002 NO [AUTHENTICATIONFAILED] bad") else {
            panic!("tagged");
        };
        assert!(no);
        assert!(text.contains("AUTHENTICATIONFAILED"));
        assert_eq!(classify_line(b""), LineKind::Other);
    }

    #[test]
    fn fetch_response_with_literals_and_envelope() {
        let header = "From: a@x.com\r\nSubject: hi\r\n\r\n".as_bytes();
        let body = b"hello body";
        let mut line = format!(
            "* 1 FETCH (UID 101 FLAGS (\\Seen) INTERNALDATE \"01-Jan-2026 10:00:00 +0000\" \
             ENVELOPE (\"Mon, 1 Jan 2026 10:00:00 +0000\" \"主题标题\" ((NIL NIL \"alice\" \"x.com\")) NIL NIL \
             ((NIL NIL \"bob\" \"y.com\")) NIL NIL NIL \"<101@test.local>\") \
             BODY[HEADER] {{{}}}\r\n",
            header.len()
        )
        .into_bytes();
        line.extend_from_slice(header);
        line.extend_from_slice(format!(" BODY[TEXT] {{{}}}\r\n", body.len()).as_bytes());
        line.extend_from_slice(body);
        line.extend_from_slice(b")");
        let attrs = parse_fetch_response(&line).unwrap().expect("FETCH 解析");
        assert_eq!(attrs.uid, Some(101));
        assert_eq!(attrs.flags, vec!["\\Seen".to_string()]);
        let env = attrs.envelope.expect("ENVELOPE");
        assert_eq!(env.subject.as_deref(), Some("主题标题"));
        assert_eq!(env.from[0].email, "alice@x.com");
        assert_eq!(env.to[0].email, "bob@y.com");
        assert_eq!(env.message_id.as_deref(), Some("<101@test.local>"));
        assert_eq!(attrs.header.as_deref(), Some(header), "HEADER 字面量字节保真");
        assert_eq!(attrs.body.as_deref(), Some(&body[..]));
    }

    #[test]
    fn list_and_search_parse() {
        let (attrs, sep, name) = parse_list_response(b"LIST (\\HasNoChildren) \"/\" INBOX").unwrap();
        assert_eq!(attrs, vec!["\\HasNoChildren".to_string()]);
        assert_eq!(sep.as_deref(), Some("/"));
        assert_eq!(name, "INBOX");
        let quoted = parse_list_response(b"LIST () \".\" \"Sent Items\"").unwrap();
        assert_eq!(quoted.1.as_deref(), Some("."));
        assert_eq!(quoted.2, "Sent Items");
        // R-20261216: NIL 分隔符保留为 None（无层级），不得写死 "/"
        let nil = parse_list_response(b"LIST (\\Noselect) NIL \"Flat\"").unwrap();
        assert_eq!(nil.1, None);
        assert_eq!(nil.2, "Flat");

        assert_eq!(parse_search_response(b"SEARCH 2 5 9"), vec![2, 5, 9]);
        assert!(parse_search_response(b"SEARCH").is_empty());
        assert!(parse_search_response(b"OK something").is_empty());
    }

    #[test]
    fn remote_folder_noselect_noinferiors_flags() {
        let noselect = crate::RemoteFolder {
            name: "Container".into(),
            attrs: vec!["\\Noselect".into(), "\\HasChildren".into()],
            special_use: None,
            delimiter: Some("/".into()),
            exists: None,
        };
        assert!(!noselect.is_selectable());
        assert!(!noselect.is_noinferiors());
        let noinf = crate::RemoteFolder {
            name: "Leaf".into(),
            attrs: vec!["\\Noinferiors".into()],
            special_use: None,
            delimiter: Some(".".into()),
            exists: None,
        };
        assert!(noinf.is_selectable());
        assert!(noinf.is_noinferiors());
        let plain = crate::RemoteFolder {
            name: "INBOX".into(),
            attrs: vec![],
            special_use: None,
            delimiter: None,
            exists: None,
        };
        assert!(plain.is_selectable());
        assert!(!plain.is_noinferiors());
    }

    #[test]
    fn untagged_events() {
        assert_eq!(parse_untagged_event(b"7 EXISTS"), Some(crate::IdleEvent::Exists(7)));
        assert_eq!(parse_untagged_event(b"2 EXPUNGE"), Some(crate::IdleEvent::Expunge(2)));
        assert_eq!(parse_untagged_event(b"FLAGS (\\Seen)"), Some(crate::IdleEvent::FlagsChanged));
        assert_eq!(parse_untagged_event(b"RECENT 0"), None);
    }
}
