//! # jmail-mail
//!
//! MIME 解析/编码、HTML 净化、会话归并（norm_subject + References）、反钓鱼信号
//! （07 §12：显示名仿冒 / Reply-To 不一致 / Authentication-Results / 链接不一致 / 危险附件）。
//! 开发阶段 接入 `mail-parser`（解析）与 `ammonia`（净化，02 §1.1）；M0 骨架固化信号位与净化契约。
//!
//! 净化契约（桌面壳 / 02 §2.2 / 04 §3.3）：净化后的 HTML 仅进 `sandbox` iframe
//! （无 allow-scripts / allow-same-origin），远程图片默认不加载（追踪像素，07 §13）。

/// 危险附件扩展名（07 §12 风险信号；小写比较）。
pub const DANGEROUS_ATTACHMENT_EXT: &[&str] = &[
    "exe", "scr", "js", "vbs", "lnk", "bat", "cmd", "com", "pif", "hta", "docm", "xlsm",
];

/// `message.risk_flags` 位定义（TEXT/INTEGER 位标志，07 §12）。
pub mod risk {
    /// 显示名/域名仿冒（Punycode、同形字、编辑距离）。
    pub const SPOOFED_DISPLAY: i64 = 1 << 0;
    /// Reply-To 与 From 域不一致。
    pub const REPLYTO_MISMATCH: i64 = 1 << 1;
    /// Authentication-Results 存在失败（SPF/DKIM/DMARC）。
    pub const AUTH_RESULTS_FAIL: i64 = 1 << 2;
    /// 链接文本与 URL 不一致。
    pub const LINK_TEXT_MISMATCH: i64 = 1 << 3;
    /// 危险附件类型。
    pub const DANGEROUS_ATTACHMENT: i64 = 1 << 4;
}

/// 会话归并键：标准化主题（去 Re:/Fwd:/Fw: 空格归一，小写）。
pub fn normalize_subject(subject: &str) -> String {
    let mut s = subject.trim().to_lowercase();
    loop {
        let before = s.len();
        for prefix in ["re:", "fw:", "fwd:", "回复：", "转发："] {
            if let Some(rest) = s.strip_prefix(prefix) {
                s = rest.trim_start().to_string();
            }
        }
        if s.len() == before {
            break;
        }
    }
    s
}

/// 开发阶段 相关改进：完整 EML 导入投影（parse_eml 产物；入库字段面）。
#[derive(Debug, Clone)]
pub struct ImportedEml {
    pub message_id: String,
    pub in_reply_to: Option<String>,
    /// References 逗号串（JSON 数组形态存 refs 列时由调用方包装；此处保原始逗号串）。
    pub refs_json: Option<String>,
    pub subject: String,
    pub from_text: String,
    pub recipients: String,
    pub body_text: String,
    pub received_at: i64,
}

/// 开发阶段 相关改进：完整 RFC822 EML → 导入投影（mail-parser 全量解析）。
/// 附件部件暂不导入（后续波补部件抽取入库）。解析失败（非合法 RFC822 / 空
/// 消息）→ None。
pub fn parse_eml(raw: &[u8]) -> Option<ImportedEml> {
    use mail_parser::Address;
    let msg = mail_parser::MessageParser::default().parse(raw)?;
    let subject = msg.subject().map(|s| s.to_string()).unwrap_or_default();
    let from_text = msg
        .from()
        .and_then(Address::first)
        .map(|a| match a.name.as_deref() {
            Some(d) if !d.is_empty() => format!("{d} <{}>", a.address.as_deref().unwrap_or("")),
            _ => a.address.as_deref().unwrap_or_default().to_string(),
        })
        .unwrap_or_default();
    let recipients = msg
        .to()
        .map(|addr| match addr {
            Address::List(list) => list
                .iter()
                .filter_map(|a| a.address.as_deref().map(|s| s.to_string()))
                .collect::<Vec<_>>()
                .join(", "),
            Address::Group(groups) => groups
                .iter()
                .flat_map(|g| g.addresses.iter())
                .filter_map(|a| a.address.as_deref().map(|s| s.to_string()))
                .collect::<Vec<_>>()
                .join(", "),
        })
        .unwrap_or_default();
    let body_text = msg
        .body_text(0)
        .map(|s| s.to_string())
        .or_else(|| {
            // html-only 邮件走既有 html→text（剥 style 块）
            msg.body_html(0).map(|h| html_to_text(&h.to_string()))
        })
        .unwrap_or_default();
    let message_id = msg
        .message_id()
        .map(|s| s.trim_start_matches('<').trim_end_matches('>').to_string())
        .unwrap_or_default();
    let in_reply_to = msg
        .in_reply_to()
        .as_text()
        .map(|s| s.trim_start_matches('<').trim_end_matches('>').to_string())
        .filter(|s| !s.is_empty());
    let refs_json = msg
        .references()
        .as_text()
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty());
    let received_at = msg.date().map(|d| i64::from(*d)).unwrap_or(0) * 1000; // s → epoch ms
    Some(ImportedEml {
        message_id,
        in_reply_to,
        refs_json,
        subject,
        from_text,
        recipients,
        body_text,
        received_at,
    })
}

/// Bug①（时间显示修复）：RFC5322 `Date:` 头 → epoch 毫秒。
/// 复用 [`parse_eml`] 同一 mail-parser 口径（含时区解析），输入为头段原始
/// 字节（IMAP BODY[HEADER] / POP3 原文头段均可）；无 Date 头 / 解析失败 → None。
pub fn date_from_header(header: &[u8]) -> Option<i64> {
    let text = String::from_utf8_lossy(header);
    // 抽出首个 Date: 字段值（含 RFC 5322 折行续接）。
    let mut value: Option<String> = None;
    for line in text.lines() {
        if value.is_none() {
            let lower = line.to_ascii_lowercase();
            if let Some(_) = lower.strip_prefix("date:") {
                value = Some(line[5..].trim().to_string());
            }
        } else if line.starts_with(' ') || line.starts_with('\t') {
            let v = value.as_mut().unwrap();
            v.push(' ');
            v.push_str(line.trim());
        } else {
            break;
        }
    }
    let value = value?;
    let raw = format!("Date: {value}\r\n\r\n");
    let msg = mail_parser::MessageParser::default().parse(raw.as_bytes())?;
    let d = msg.date()?;
    Some(i64::from(*d) * 1000) // s → epoch ms（与 parse_eml 同口径）
}

/// 附件扩展名风险判定。
pub fn is_dangerous_attachment(filename: &str) -> bool {
    let lower = filename.to_lowercase();
    lower.rsplit('.').next().map_or(false, |ext| DANGEROUS_ATTACHMENT_EXT.contains(&ext))
}

// ── 反钓鱼风险位真实计算（07 §12 五信号；core-cap 落地）──────────────────────
//
// 位定义见本模块 `risk`：①SPOOFED_DISPLAY ②REPLYTO_MISMATCH ③AUTH_RESULTS_FAIL
// ④LINK_TEXT_MISMATCH ⑤DANGEROUS_ATTACHMENT。评估时机 = 邮件入库（sync/import）
// 与正文落库（update_message_body），结果落 `message.risk_flags`（单调累积）。

/// 风险评估输入（一封信一次性喂入；缺项按「无法判定 = 不计位」处理）。
pub struct RiskInput<'a> {
    /// `Name <a@b>` / `a@b`（message.from_text 同源）。
    pub from_text: &'a str,
    /// `message.reply_to_json`（`[{"name":..,"email":..}]`）。
    pub reply_to_json: Option<&'a str>,
    /// `Authentication-Results` 头原文（message.auth_results）。
    pub auth_results: Option<&'a str>,
    /// 原始 HTML 正文（可选；用于链接文字/目标不一致判定——纯文本无法判定）。
    pub html: Option<&'a str>,
    /// 附件文件名清单（message 入库时附件行可能为空，按可用为准）。
    pub attachment_names: &'a [String],
}

/// 一封邮件的风险位计算（返回位或值；0 = 未发现风险）。
pub fn analyze_risk(input: &RiskInput<'_>) -> i64 {
    let mut flags: i64 = 0;
    let (display, from_addr) = split_display_address(input.from_text);
    let from_domain = from_addr.as_deref().and_then(domain_of);
    // ① 显示名仿冒：显示名含邮箱地址 / 显示名域名与 From 域不一致 / From 域 punycode
    if let Some(d) = display.as_deref() {
        if display_name_has_foreign_address(d, from_domain.as_deref()) {
            flags |= risk::SPOOFED_DISPLAY;
        }
    }
    if from_domain.as_deref().map(is_punycode_domain).unwrap_or(false) {
        flags |= risk::SPOOFED_DISPLAY;
    }
    // ② Reply-To 域与 From 域不一致
    if let Some(json) = input.reply_to_json {
        if let Ok(addrs) = serde_json::from_str::<Vec<jmail_model::Address>>(json) {
            let mismatch = addrs.iter().any(|a| {
                let rd = domain_of(&a.email);
                match (&from_domain, &rd) {
                    (Some(f), Some(r)) => f != r,
                    (None, Some(_)) => true,
                    _ => false,
                }
            });
            if mismatch {
                flags |= risk::REPLYTO_MISMATCH;
            }
        }
    }
    // ③ Authentication-Results：SPF/DKIM/DMARC 任一 fail（softfail 同计——同属未通过）
    if let Some(ar) = input.auth_results {
        if auth_results_has_failure(ar) {
            flags |= risk::AUTH_RESULTS_FAIL;
        }
    }
    // ④ 链接文字是 URL 且与 href 目标域不一致
    if let Some(html) = input.html {
        if html_has_link_text_mismatch(html) {
            flags |= risk::LINK_TEXT_MISMATCH;
        }
    }
    // ⑤ 危险附件扩展名
    if input.attachment_names.iter().any(|n| is_dangerous_attachment(n)) {
        flags |= risk::DANGEROUS_ATTACHMENT;
    }
    flags
}

/// 展示串 → (显示名, 邮箱地址)（小写邮箱；`Name <a@b>` / `a@b`）。
pub fn split_display_address(text: &str) -> (Option<String>, Option<String>) {
    let t = text.trim();
    if let (Some(lt), Some(gt)) = (t.rfind('<'), t.rfind('>')) {
        if gt > lt {
            let addr = t[lt + 1..gt].trim().to_ascii_lowercase();
            let name = t[..lt].trim().trim_matches('"').trim().to_string();
            return (
                if name.is_empty() { None } else { Some(name) },
                if addr.contains('@') { Some(addr) } else { None },
            );
        }
    }
    if t.contains('@') {
        return (None, Some(t.to_ascii_lowercase()));
    }
    (if t.is_empty() { None } else { Some(t.to_string()) }, None)
}

/// 邮箱地址 → 域名（小写；无 `@` = None）。
pub fn domain_of(email: &str) -> Option<String> {
    let e = email.trim().to_ascii_lowercase();
    let (_, d) = e.rsplit_once('@')?;
    let d = d.trim_end_matches('>').trim();
    if d.is_empty() {
        None
    } else {
        Some(d.to_string())
    }
}

/// Punycode 混淆域（`xn--` 标签：同形字钓鱼的常见载体）。
pub fn is_punycode_domain(domain: &str) -> bool {
    domain
        .to_ascii_lowercase()
        .split('.')
        .any(|label| label.starts_with("xn--"))
}

/// 显示名是否含「他人地址」或「与 From 域不一致的域名」。
fn display_name_has_foreign_address(display: &str, from_domain: Option<&str>) -> bool {
    let d = display.trim();
    if d.is_empty() {
        return false;
    }
    // 显示名里直接塞邮箱地址（`paypal@secure-verify.com` 形态）
    if d.contains('@') {
        return true;
    }
    for tok in d.split(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | '[' | ']' | ',' | ';' | '"' | '\'')) {
        let Some(dom) = domain_like_token(tok) else { continue };
        match from_domain {
            Some(f) if f == dom => {}
            // 显示名出现的域名与实际发件域不一致 → 仿冒信号
            _ => return true,
        }
    }
    false
}

/// 词 → 域名形态（`example.com` / `xn--abc.com`）；非域名词返回 None。
fn domain_like_token(tok: &str) -> Option<String> {
    let t = tok.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '-');
    if !t.contains('.') || t.contains("..") {
        return None;
    }
    let parts: Vec<&str> = t.split('.').collect();
    if parts.len() < 2 {
        return None;
    }
    let tld = parts.last()?;
    if tld.len() < 2 || tld.len() > 24 || !tld.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    if !parts
        .iter()
        .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
    {
        return None;
    }
    Some(t.to_ascii_lowercase())
}

/// `Authentication-Results` 原文是否含 SPF/DKIM/DMARC 失败。
pub fn auth_results_has_failure(raw: &str) -> bool {
    let low = raw.to_ascii_lowercase();
    ["spf=", "dkim=", "dmarc="].iter().any(|k| {
        low.match_indices(k).any(|(i, _)| {
            let rest = &low[i + k.len()..];
            rest.starts_with("fail") || rest.starts_with("softfail") || rest.starts_with("permerror")
        })
    })
}

/// HTML 中 `<a href>` 链接文字与目标域不一致（文字本身是 URL/域名的场景）。
pub fn html_has_link_text_mismatch(html: &str) -> bool {
    for (href, text) in collect_anchors(html) {
        let Some(href_domain) = url_domain(&href) else { continue };
        let text_t = text.trim();
        let Some(text_domain) = url_domain(text_t).or_else(|| domain_like_token(text_t)) else {
            continue;
        };
        if !same_registrable(&href_domain, &text_domain) {
            return true;
        }
    }
    false
}

/// 粗略锚点扫描：返回 (href, 链接文字) 对（无闭合标签/无 href 的锚点跳过）。
fn collect_anchors(html: &str) -> Vec<(String, String)> {
    let low = html.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut cursor = 0usize;
    while let Some(rel) = low[cursor..].find("<a ") {
        let start = cursor + rel;
        let Some(gt_rel) = low[start..].find('>') else { break };
        let tag_end = start + gt_rel + 1;
        let tag = &html[start..tag_end];
        let close = low[tag_end..]
            .find("</a>")
            .map(|r| tag_end + r)
            .unwrap_or(html.len());
        let text = &html[tag_end..close];
        if let Some(href) = attr_value(tag, "href") {
            out.push((href, html_unescape_basic(text)));
        }
        cursor = (close + 4).min(low.len());
        if cursor >= low.len() {
            break;
        }
    }
    out
}

/// 标签内取属性值（`href = "x"` / `href='x'`；大小写不敏感）。
/// 索引在 ASCII 小写副本上计算（`to_ascii_lowercase` 不改变字节长度，位置可直接复用）。
fn attr_value(tag: &str, name: &str) -> Option<String> {
    let low = tag.to_ascii_lowercase();
    let mut from = 0usize;
    while let Some(rel) = low[from..].find(name) {
        let i = from + rel;
        let after = &low[i + name.len()..];
        let trimmed = after.trim_start();
        let ws = after.len() - trimmed.len();
        if trimmed.starts_with('=') {
            let rest_after_eq = &low[i + name.len() + ws + 1..];
            let lead = rest_after_eq.len() - rest_after_eq.trim_start().len();
            let val_start = i + name.len() + ws + 1 + lead;
            if val_start >= tag.len() {
                return None;
            }
            let first = tag.as_bytes()[val_start] as char;
            if first == '"' || first == '\'' {
                let body_start = val_start + 1;
                let body = &low[body_start..];
                let end = body.find(first)?;
                return Some(tag[body_start..body_start + end].trim().to_string());
            }
            let body = &low[val_start..];
            let end = body
                .find(|c: char| c.is_whitespace() || c == '>')
                .unwrap_or(body.len());
            return Some(tag[val_start..val_start + end].trim().to_string());
        }
        from = i + name.len();
    }
    None
}

/// 基础 HTML 实体还原（链接文字判定用：`&amp;` 等不影响域名，仅需处理歧义字符）。
fn html_unescape_basic(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

/// URL/裸域名 → 主机域（小写；`http://a.b/c` → a.b；`mailto:`/`javascript:` → None）。
pub fn url_domain(raw: &str) -> Option<String> {
    let t = raw.trim();
    let t = t
        .strip_prefix("http://")
        .or_else(|| t.strip_prefix("https://"))
        .or_else(|| t.strip_prefix("//"))
        .unwrap_or(t);
    if t.starts_with("mailto:") || t.starts_with("javascript:") || t.starts_with("data:") {
        return None;
    }
    let host = t.split(['/', '?', '#']).next()?.trim();
    let host = host.rsplit('@').next()?.trim();
    let host = host.split(':').next()?.trim();
    if host.is_empty() || !host.contains('.') {
        return None;
    }
    Some(host.to_ascii_lowercase())
}

/// 同注册域判定（`www.a.com` 与 `a.com` 视为同域；保守：末两级相同）。
fn same_registrable(a: &str, b: &str) -> bool {
    fn tail2(d: &str) -> String {
        let parts: Vec<&str> = d.split('.').collect();
        let n = parts.len();
        if n >= 2 {
            format!("{}.{}", parts[n - 2], parts[n - 1])
        } else {
            d.to_string()
        }
    }
    tail2(a) == tail2(b)
}

/// 原始头段字节 → 指定头的**全部实例**（折叠已展开，按出现顺序）。
/// `raw` 可为完整 RFC822 或仅头段；头段以首个空行结束（`\n\n` / `\r\n\r\n`）。
///
/// 多实例语义（P1-8 修复基础）：`Authentication-Results` / `Received` 这类头
/// RFC 5322 §3.6 允许重复出现，且**顺序有语义**——接收链每跳各追加一条，
/// 发信方伪造的实例只能出现在最前，本地/可信 MTA 的实例在最后。
pub fn header_values(raw: &[u8], name: &str) -> Vec<String> {
    let text = String::from_utf8_lossy(raw);
    let want = name.to_ascii_lowercase();
    let mut out: Vec<String> = Vec::new();
    let mut cur: Option<String> = None;
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.is_empty() {
            break; // 头段结束
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            if let Some(v) = cur.as_mut() {
                v.push(' ');
                v.push_str(line.trim());
            }
            continue;
        }
        // 新头行：此前收集中的实例收尾
        if let Some(v) = cur.take() {
            out.push(v);
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case(&want) {
                cur = Some(v.trim().to_string());
            }
        }
    }
    if let Some(v) = cur {
        out.push(v);
    }
    out
}

/// 原始头段字节 → 指定头的（折叠已展开的）**首个**实例值；缺失 → None。
pub fn header_value(raw: &[u8], name: &str) -> Option<String> {
    header_values(raw, name).into_iter().next()
}

/// 原始头段字节 → 指定头的**最后一个**实例值；缺失 → None。
/// P1-8：`Authentication-Results` 判定只信末实例（本地 MTA 追加在最后）。
pub fn header_value_last(raw: &[u8], name: &str) -> Option<String> {
    header_values(raw, name).pop()
}

/// 去掉括号注释（RFC 5322 CFWS 的 `(…)`；支持一层嵌套）。
fn strip_parenthesized(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut depth = 0usize;
    for c in s.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out
}

/// 解析 `Authentication-Results` 的 authserv-id（RFC 8601：首个 `;` 之前的 value
/// 首个 token，忽略注释/引号/CVS 版本号）。无法解析 → None。
pub fn authserv_id_of(ar: &str) -> Option<String> {
    let head = ar.split(';').next().unwrap_or("");
    let cleaned = strip_parenthesized(head);
    let token = cleaned
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_matches('"')
        .trim()
        .to_ascii_lowercase();
    if token.is_empty() || token.contains('=') || !token.contains('.') {
        return None;
    }
    Some(token)
}

/// P1-8：③ 号风险信号（认证失败）的**信任口径**——只认头段最后一个
/// `Authentication-Results` 实例，且其 authserv-id（可解析时）必须与本机
/// **接收域**后缀一致（`mx.qq.com` 对 `qq.com` 成立；`evil.example` 不成立）。
///
/// 返回 None 的语义 = 该头**不参与判定**：既不置 `AUTH_RESULTS_FAIL`，也不会
/// 用它去抑制任何其他信号（调用方拿到 None 即视为「无可信认证结果」）。
/// 攻击面：发信方可自建一条 `spf=pass` 头骗过「取首个」的旧实现；末实例口径
/// + authserv-id 校验把信任边界收回到本地接收链。
pub fn trusted_auth_results(raw: &[u8], receiver_domains: &[String]) -> Option<String> {
    let ar = header_value_last(raw, "Authentication-Results")?;
    let Some(id) = authserv_id_of(&ar) else {
        // authserv-id 不可解析 → 不施加域名约束（仍只认末实例）
        return Some(ar);
    };
    // 无接收域信息（测试态/无账号域）→ 不施加域名约束
    if receiver_domains.is_empty() {
        return Some(ar);
    }
    let ok = receiver_domains.iter().any(|d| {
        let d = d.trim().trim_start_matches('.').to_ascii_lowercase();
        if d.is_empty() {
            return false;
        }
        id == d || id.ends_with(&format!(".{d}"))
    });
    if ok {
        Some(ar)
    } else {
        None
    }
}

/// 相关改进：Deny 块预剥离（净化前预处理）。
///
/// 根因（验收方 开发阶段 包 NamePool 邮件实测）：ammonia 对 Deny 标签是 **unwrap 语义**——
/// `<style>`/`<script>` 标签本身剥除，但 **CSS/JS 文本子节点保留**，整块泄漏为
/// 可见正文（上半屏样式源码 + 下半屏正文的直接原因）。树操作修复首选 html5ever，
/// 但 ammonia 不暴露解析树，引入 markup5ever_rcdom 属新增依赖——故采用
/// **raw HTML 单遍块级扫描预剥离**（style/script 是 HTML5 raw-text 元素，内容
/// 中不可能出现各自的结束标签，找下一个 `</style`/`</script` 即精确边界，可靠）。
/// 单遍状态机同时处理（顺序无关交叉嵌套）：
/// ① HTML 注释 `<!-- … -->`（含 MSO 条件注释 `<!--[if …]><xml>…<![endif]-->`，
///    Office 元数据最常见藏身处；未闭合按 HTML5 规则延伸到 EOF 丢弃）；
/// ② `<style>` / `<script>` 块连同子文本整块移除；
/// ③ `<head>…</head>` 整块移除（head 只承载元数据，正文不可能在其中）；
/// ④ `<o:p>` 等 Office 垃圾标签不在此处理——ammonia unwrap 后仅保留其包裹的
///    正文文本，语义正确；`<xml>/<o:DocumentProperties>` 类块均在 head 或注释内，
///    已被 ①③ 覆盖。
fn strip_denied_blocks(input: &str) -> String {
    let b = input.as_bytes();
    let n = b.len();
    let mut out = String::with_capacity(n);
    let mut i = 0usize;
    // 相关改进④：三态状态机（文本 / 标签内 / 标签内引号值）——旧字节级扫描
    // 不认属性值上下文，`face="<script>"` 对抗样本中的字面量被误判为真块开始，
    // 找不到闭合 → 从该点截断到 EOF，破相残片经 ammonia 丢弃整封正文（实证
    // r103w35_font_attr_drops_dangerous_values 失败）。引号值内的 `<script>`
    // 字面量现原样放行（后续 ammonia 按属性白名单/字符集校验剥除）；文本态
    // 真实 `<script>`/`<style>`/`<head>` 块剥离语义不变。
    enum St {
        Text,
        Tag,
        Quoted(u8),
    }
    let mut st = St::Text;
    let mut seg = 0usize; // 未拷贝原样段起点（仅 deny 剥离点处 flush）
    while i < n {
        match st {
            St::Text => {
                if b[i] != b'<' {
                    i += 1;
                    continue;
                }
                let rb = &b[i..];
                // ① 注释
                if rb.starts_with(b"<!--") {
                    match input[i + 4..].find("-->") {
                        Some(p) => {
                            out.push_str(&input[seg..i]);
                            i += 4 + p + 3;
                            seg = i;
                        }
                        None => {
                            // 未闭合 → 注释延伸到 EOF 丢弃（HTML5 行为）：
                            // flush 起点 i 之前的正文后令 seg=n，尾部
                            // push_str(&input[seg..]) 即空——禁止注释内容回流
                            out.push_str(&input[seg..i]);
                            seg = n;
                            break;
                        }
                    }
                    continue;
                }
                // ②③ 块级 deny 元素 / head（大小写不敏感 + 标签名边界：后一字符非字母）
                let block = if tag_at(rb, b"style") {
                    Some(5usize)
                } else if tag_at(rb, b"script") {
                    Some(6usize)
                } else if tag_at(rb, b"head") {
                    Some(4usize)
                } else {
                    None
                };
                if let Some(name_len) = block {
                    let close = format!("</{}", &input[i + 1..i + 1 + name_len].to_ascii_lowercase());
                    // 结束标签之后（含 '>'）移除；raw-text 元素内容不可能含结束标签名
                    match input[i + name_len..].to_ascii_lowercase().find(&close) {
                        Some(p) => {
                            let after = i + name_len + p + close.len();
                            let after = input[after..].find('>').map(|g| after + g + 1).unwrap_or(after);
                            out.push_str(&input[seg..i]);
                            i = after;
                            seg = i;
                        }
                        None => {
                            // 无闭合 → raw-text 整块延伸到 EOF 移除（HTML5 语义，
                            // r017w8 s3 锁定）：flush 起点 i 之前的正文后令 seg=n，
                            // 尾部 push_str(&input[seg..]) 即空——块内容不回流
                            out.push_str(&input[seg..i]);
                            seg = n;
                            break;
                        }
                    }
                    continue;
                }
                // 真标签形态（`<x…` / `</…` / `<!…`）→ 进入标签态；其余 '<' 视作文本字面量
                if rb.len() > 1 && (rb[1].is_ascii_alphabetic() || rb[1] == b'/' || rb[1] == b'!') {
                    st = St::Tag;
                }
                i += 1;
            }
            St::Tag => {
                if b[i] == b'"' || b[i] == b'\'' {
                    st = St::Quoted(b[i]);
                } else if b[i] == b'>' {
                    st = St::Text;
                }
                i += 1;
            }
            St::Quoted(q) => {
                if b[i] == q {
                    st = St::Tag;
                }
                i += 1;
            }
        }
    }
    out.push_str(&input[seg..]);
    out
}

/// `<` 之后是否为指定标签名（大小写不敏感）且名字边界成立（后一字符非字母）。
/// `name` 传小写（不含 '<'，如 b"style"）。调用点 rb[0] == b'<' 已保证。
fn tag_at(rb: &[u8], name: &[u8]) -> bool {
    let nl = name.len();
    rb.len() > 1 + nl
        && rb[1..1 + nl]
            .iter()
            .zip(name)
            .all(|(a, c)| a.to_ascii_lowercase() == *c)
        && !rb[1 + nl].is_ascii_alphabetic()
}

/// 相关改进④：内联 style **安全子集白名单**——项目负责人 实测红色文字 HTML 视图
/// 无颜色（原 tag_attributes 全量替换语义把 style 属性剥光）。本函数对 style
/// 值做声明级过滤：仅放行视觉呈现类属性（颜色/字重/对齐等），声明值含危险
/// 载荷（url()/expression/javascript/@import/behavior/-moz-binding 等）整条
/// 丢弃。脚本/事件属性不在白名单，维持既有拒绝语义。
const STYLE_ALLOWED_PROPS: &[&str] = &[
    "color",
    "background-color",
    "font-weight",
    "font-style",
    "font-size",
    "font-family",
    "text-align",
    "text-decoration",
    "line-height",
    "text-transform",
];

/// style 值危险载荷黑名单子串（命中即整条声明丢弃；大小写不敏感）。
const STYLE_VALUE_DENY: &[&str] = &[
    "url(",
    "expression",
    "javascript:",
    "@import",
    "behavior",
    "-moz-binding",
    "attr(",
    "image-set(",
    "element(",
    "position",
];

/// 过滤一条 CSS 声明（"prop: value"）：属性在白名单且值无危险载荷 → 保留。
fn style_decl_allowed(prop: &str, value: &str) -> bool {
    let p = prop.trim().to_ascii_lowercase();
    if !STYLE_ALLOWED_PROPS.contains(&p.as_str()) {
        return false;
    }
    let v = value.trim().to_ascii_lowercase();
    if v.is_empty() || v.len() > 512 {
        return false;
    }
    !STYLE_VALUE_DENY.iter().any(|d| v.contains(d))
}

/// 相关改进④（开发阶段）：`<font>` 属性值校验——传统邮件（尤其 QQ/Outlook
/// 系）用 `<font color="red">` 表达颜色；ammonia 默认标签表**无 font**，标签被
/// unwrap 剥色（项目负责人 实测红色丢失真身）。font 纳入标签白名单后，其 color/face/
/// size 值须经本函数字符集校验（颜色：#hex/命名色/rgb()；face：字体名字符；
/// size：数字与相对值），杜绝属性值夹带载荷。
fn font_attr_allowed(attr: &str, value: &str) -> bool {
    let a = attr.to_ascii_lowercase();
    let v = value.trim();
    if v.is_empty() || v.len() > 128 {
        return false;
    }
    let is_color = |s: &str| {
        let t = s.trim();
        if let Some(hexpart) = t.strip_prefix('#') {
            return !hexpart.is_empty()
                && hexpart.len() <= 8
                && hexpart.chars().all(|c| c.is_ascii_hexdigit());
        }
        // 开发阶段 缺口2修复：rgb()/rgba() 前缀判断与字符集校验大小写不敏感
        // （`RGB(255,0,0)` 大写形态此前落不进 rgb 分支；且旧字符集校验漏了
        // 前缀字母 r/g/b/a，连小写 rgb() 形态也一直被误剥）。改为剥掉前缀后
        // 仅校验括号内字符——大写/小写 RGB 形态均正确放行，载荷照拒。
        let tl = t.to_ascii_lowercase();
        if let Some(inner) = tl.strip_prefix("rgba(").or_else(|| tl.strip_prefix("rgb(")) {
            return tl.ends_with(')')
                && inner.chars().all(|c| {
                    c.is_ascii_digit() || c == ',' || c == '.' || c == ')' || c == ' ' || c == '%'
                });
        }
        // 命名色（red/AliceBlue……）：纯字母
        !t.is_empty() && t.chars().all(|c| c.is_ascii_alphabetic())
    };
    match a.as_str() {
        "color" => is_color(v),
        "face" => v
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | ',' | '-' | '_' | '\'' | '"')),
        "size" => v.chars().all(|c| c.is_ascii_digit() || matches!(c, '+' | '-')),
        _ => false,
    }
}

/// 相关改进④：style 属性声明级净化——返回保留声明重组的 style 值；
/// 无任何合法声明 → None（调用方移除该属性）。
fn sanitize_style_value(value: &str) -> Option<String> {
    let kept: Vec<String> = value
        .split(';')
        .filter_map(|decl| {
            let (prop, val) = decl.split_once(':')?;
            if style_decl_allowed(prop, val) {
                Some(format!(
                    "{}: {}",
                    prop.trim().to_ascii_lowercase(),
                    val.trim()
                ))
            } else {
                None
            }
        })
        .collect();
    if kept.is_empty() {
        None
    } else {
        Some(kept.join("; "))
    }
}

/// ammonia attribute_filter 钩子：style 属性走声明级白名单；`<font>` 的
/// color/face/size 走字符集校验（相关改进④）；其余属性原样放行
/// （是否保留仍由 generic/tag attributes 白名单决定）。
fn style_attribute_filter<'a>(
    element: &str,
    attribute: &str,
    value: &'a str,
) -> Option<std::borrow::Cow<'a, str>> {
    if element.eq_ignore_ascii_case("font") {
        // 开发阶段 缺口1修复：font 元素的 style 属性（真实 QQ/Outlook 红字载体
        // `<font style="color: #e74c3c">`）此前被 font 分支先返回整属性剥除；
        // 现放行走 sanitize_style_value 声明级净化路径——color 在
        // STYLE_ALLOWED_PROPS 白名单内则合法值保留，危险载荷照剥（与全局
        // style 语义同源）。color/face/size 仍走下方 font_attr_allowed
        // 字符集校验，语义不放宽。
        if attribute.eq_ignore_ascii_case("style") {
            return match sanitize_style_value(value) {
                Some(s) => Some(std::borrow::Cow::Owned(s)),
                None => None,
            };
        }
        if font_attr_allowed(attribute, value) {
            return Some(std::borrow::Cow::Borrowed(value));
        }
        return None;
    }
    if attribute.eq_ignore_ascii_case("style") {
        match sanitize_style_value(value) {
            Some(s) => Some(std::borrow::Cow::Owned(s)),
            None => None,
        }
    } else {
        Some(std::borrow::Cow::Borrowed(value))
    }
}

/// HTML 净化白名单管线（02 §1.1/§2.2 指定 ammonia；开发阶段 落地，替换 M0 占位）。
/// 契约（桌面壳 / 07 §13 / 开发阶段 壳侧同口径）：输出仅纯文本级标签 + 安全链接属性；
/// 脚本/事件属性/iframe/表单全部剥离；`<a href>` 限 http/https/mailto
/// （导航由前端 `sandbox` iframe 拦截 + 链接确认清单）；`link_rel` 强制
/// noopener noreferrer nofollow。远程图片默认不加载（追踪像素，07 §13）——
/// 开发阶段 开发阶段#4 起 img 标签保留但 **src 提升 data-jurl**（仅 http/https 远程地址；
/// 加载经壳侧 `jmail-img://` 代理，前端默认阻断 + 白名单/按钮放行）；
/// `data:`/`cid:`/相对路径 src 维持剥除（cid 内联图随附件管道后续波）。
/// 相关改进：净化前先 `strip_denied_blocks` 预剥离（ammonia Deny 标签
/// unwrap 语义会把 `<style>` CSS 文本子节点泄漏为可见正文，见函数注释）。
/// 相关改进④：`style` 加入 generic_attributes 白名单 + attribute_filter
/// 声明级净化（安全子集：color/background-color/font-weight/text-align 等有限
/// 内联样式放行——HTML 邮件颜色不再丢；script/事件属性仍拒）。
pub fn sanitize_html(input: &str) -> String {
    use std::collections::HashSet;
    let mut schemes = HashSet::new();
    schemes.insert("http");
    schemes.insert("https");
    schemes.insert("mailto");
    let mut img_attrs = std::collections::HashMap::new();
    let mut attrs = std::collections::HashSet::new();
    attrs.insert("data-jurl");
    attrs.insert("alt");
    attrs.insert("width");
    attrs.insert("height");
    img_attrs.insert("img", attrs);
    let mut a_attrs = std::collections::HashMap::new();
    let mut ah = std::collections::HashSet::new();
    ah.insert("href");
    a_attrs.insert("a", ah);
    let mut merged = img_attrs;
    for (k, v) in a_attrs {
        merged.insert(k, v);
    }
    // 相关改进④：`<font>` 标签+属性白名单（传统邮件颜色载体；值经
    // attribute_filter font_attr_allowed 字符集校验——非法值整属性剥除）
    let mut font_attrs = std::collections::HashSet::new();
    font_attrs.insert("color");
    font_attrs.insert("face");
    font_attrs.insert("size");
    merged.insert("font", font_attrs);
    // 相关改进④：style 属性白名单（值经 attribute_filter 声明级净化）
    let mut generic = HashSet::new();
    generic.insert("style");
    ammonia::Builder::default()
        .rm_tags(&["iframe", "script", "style", "object", "embed", "form"])
        // 相关改进④：font 纳入标签白名单（ammonia 默认表无 font → 传统
        // 颜色邮件被 unwrap 剥色；加入后属性仍走字符集校验）
        .add_tags(&["font"])
        // 保险层：hoist 后残留的任何 img src（data:/cid:/相对路径）一律剥除
        .rm_tag_attributes("img", ["src"])
        // 显式合并（tag_attributes 为整体替换语义——默认 <a href>/img 尺寸属性
        // 必须一并声明，否则被清掉，开发阶段 坑注记 5）
        .tag_attributes(merged)
        .generic_attributes(generic)
        .attribute_filter(style_attribute_filter)
        .url_schemes(schemes)
        .link_rel(Some("noopener noreferrer nofollow"))
        .clean(&strip_denied_blocks(&hoist_remote_img(input)))
        .to_string()
}

/// 开发阶段 开发阶段#4：远程图片 `src` → `data-jurl` 属性名提升（07 §13 图片代理前置）。
/// 仅改属性名，值原样保留；仅 http/https 值提升，其余 src 原样交给 ammonia
/// 剥除。字符串级扫描发生在 ammonia 重解析之前——只影响「哪个属性名存活」，
/// 值的安全边界（引号/实体/标签边界）仍由 ammonia 解析器全量重查。
fn hoist_remote_img(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut out = String::with_capacity(html.len() + 16);
    let mut i = 0usize;
    while i < bytes.len() {
        // 大小写不敏感找 "<img" 开标签（后随空白/边界）
        if bytes[i] == b'<'
            && bytes[i..].len() > 4
            && &bytes[i + 1..i + 4] == b"img"
            && (bytes[i + 4] as char).is_ascii_whitespace()
        {
            // 找开标签结束 '>'（引号内 '>' 不算）
            let mut j = i + 4;
            let mut quote: Option<u8> = None;
            while j < bytes.len() {
                let b = bytes[j];
                match quote {
                    Some(q) if b == q => quote = None,
                    None if b == b'"' || b == b'\'' => quote = Some(b),
                    None if b == b'>' => break,
                    _ => {}
                }
                j += 1;
            }
            let end = (j + 1).min(html.len());
            let tag = &html[i..end];
            out.push_str(&rename_src_to_data_jurl(tag));
            i = end;
            continue;
        }
        // 非 ASCII 字节直接按原串推进（lower 与原串同字节偏移——to_ascii_lowercase 保长）
        let ch_len = utf8_char_len(bytes[i]);
        out.push_str(&html[i..(i + ch_len).min(html.len())]);
        i += ch_len;
    }
    out
}

fn utf8_char_len(b: u8) -> usize {
    if b < 0x80 {
        1
    } else if b >> 5 == 0b110 {
        2
    } else if b >> 4 == 0b1110 {
        3
    } else if b >> 3 == 0b11110 {
        4
    } else {
        1
    }
}

/// 开标签内 `src="http(s)://…"` → `data-jurl="http(s)://…"`（非远程 src 原样返回）。
fn rename_src_to_data_jurl(tag: &str) -> String {
    let lower = tag.to_ascii_lowercase();
    let lb = lower.as_bytes();
    // 找属性边界 src：前一字节为空白，后随可选空白 + '='
    let mut k = 4usize; // 跳过 "<img"
    while k + 4 <= lb.len() {
        if &lb[k..k + 3] == b"src"
            && (lb[k - 1] as char).is_ascii_whitespace()
        {
            let mut m = k + 3;
            while m < lb.len() && (lb[m] as char).is_ascii_whitespace() {
                m += 1;
            }
            if m < lb.len() && lb[m] == b'=' {
                // 取值区间（按 lower 定位、按原串切片——ASCII lowercase 保偏移）
                let after = &tag[m + 1..];
                let val = attribute_value(after);
                let v = val.trim().to_ascii_lowercase();
                if v.starts_with("http://") || v.starts_with("https://") {
                    let mut out = String::with_capacity(tag.len() + 5);
                    out.push_str(&tag[..k]);
                    out.push_str("data-jurl");
                    out.push_str(&tag[k + 3..]);
                    return out;
                }
            }
        }
        k += 1;
    }
    tag.to_string()
}

/// 开标签属性值抠取（引号/无引号两形态；输入为 '=' 之后的剩余串）。
fn attribute_value(after_eq: &str) -> &str {
    let t = after_eq.trim_start();
    let mut chars = t.chars();
    match chars.next() {
        Some(q @ ('"' | '\'')) => {
            let end = t[1..].find(q).map(|p| p + 1).unwrap_or(t.len());
            &t[1..end]
        }
        Some(_) => {
            let end = t.find(|c: char| c.is_whitespace() || c == '>').unwrap_or(t.len());
            &t[..end]
        }
        None => "",
    }
}

/// 解析完整 raw MIME 的首个 text/html 正文。
pub fn parse_html_body(raw_mime: &[u8]) -> Option<String> {
    let msg = mail_parser::MessageParser::default().parse(raw_mime)?;
    let h = msg.body_html(0)?;
    Some(h.into_owned())
}

// ── 相关改进：RFC 2047 解码 + BODY[TEXT] 结构化解析 ────────────────────
// 背景：IMAP ENVELOPE/BODY[TEXT] 返回的是未解码原文；QQ 邮箱 multipart
// （boundary NextPart_*，text/plain+text/html，charset="gb18030"，CTE base64）
// 在旧「裸正文段」判定下把 MIME 源文整段入库。本节提供：
//   1) decode_rfc2047：B/Q encoded-word 解码 + encoding_rs charset 转换 +
//      相邻 encoded-word 空白折叠；
//   2) BODY[TEXT] 段 multipart 展平（自有 delimiter 状态机，不依赖 mail-parser
//      的 legacy charset 支持）→ text/plain→body_text、text/html→净化前 HTML；
//   3) 读取路径兜底探测 looks_like_mime_body。

/// 是否含 RFC 2047 encoded-word（存量数据读取兜底的判据）。
pub fn has_encoded_words(s: &str) -> bool {
    let b = s.as_bytes();
    let n = b.len();
    for i in 0..n.saturating_sub(1) {
        if b[i] == b'=' && b[i + 1] == b'?' {
            // 粗判：=?x?B?…?= 骨架
            let rest = &s[i + 2..];
            if let Some(q1) = rest.find('?') {
                if let Some(q2) = rest[q1 + 1..].find('?') {
                    let enc = &rest[q1 + 1..q1 + 1 + q2];
                    return matches!(enc, "B" | "b" | "Q" | "q") && rest[q1 + 2 + q2..].contains("?=");
                }
            }
        }
    }
    false
}

/// RFC 2047 encoded-word 解码：
/// * `=?charset?B?...?=`（base64）与 `=?charset?Q?...?=`（Q：`_`=空格、`=XX`=字节）；
/// * charset 经 encoding_rs（utf-8/gb18030/gbk/big5/iso-8859 系列/windows-xxxx；
///   未识别 label → UTF-8 lossy 兜底）；
/// * 多段 encoded-word 相邻空白按 RFC 2047 §6.2 折叠；普通文本原样保留。
pub fn decode_rfc2047(input: &str) -> String {
    let bytes = input.as_bytes();
    let n = bytes.len();
    let mut out = String::with_capacity(n);
    let mut i = 0;
    let mut last_was_encoded = false;
    let mut pending_ws = String::new();
    while i < n {
        if bytes[i] == b'=' && i + 1 < n && bytes[i + 1] == b'?' {
            if let Some(tok_len) = parse_encoded_word(&slices(input, i, n)) {
                let raw = &input[i..i + tok_len];
                if let Some(decoded) = decode_one_encoded_word(raw) {
                    // 相邻 encoded-word：吞掉中间空白（§6.2）
                    if last_was_encoded {
                        pending_ws.clear();
                    } else {
                        out.push_str(&pending_ws);
                        pending_ws.clear();
                    }
                    out.push_str(&decoded);
                    i += tok_len;
                    last_was_encoded = true;
                    continue;
                }
            }
        }
        let ch = input[i..].chars().next().expect("非空位置必有 char");
        if ch.is_whitespace() {
            pending_ws.push(ch);
        } else {
            out.push_str(&pending_ws);
            pending_ws.clear();
            out.push(ch);
            last_was_encoded = false;
        }
        i += ch.len_utf8();
    }
    out.push_str(&pending_ws);
    out
}

fn slices<'a>(s: &'a str, from: usize, to: usize) -> &'a str {
    &s[from..to]
}

/// 从 s[from..] 解析一个完整 encoded-word 的字节长度（骨架合法才返回 Some）。
fn parse_encoded_word(rest: &str) -> Option<usize> {
    // rest 以 "=?"
    let after = &rest[2..];
    let q1 = after.find('?')?;
    if q1 == 0 {
        return None;
    }
    let rest2 = &after[q1 + 1..];
    let q2 = rest2.find('?')?;
    let enc = &rest2[..q2];
    if !matches!(enc, "B" | "b" | "Q" | "q") {
        return None;
    }
    let rest3 = &rest2[q2 + 1..];
    let end = rest3.find("?=")?;
    Some(2 + q1 + 1 + q2 + 1 + end + 2)
}

/// 单个 encoded-word 解码（charset 转换含 encoding_rs；失败返回 None 走原样）。
fn decode_one_encoded_word(tok: &str) -> Option<String> {
    let inner = tok.strip_prefix("=?")?.strip_suffix("?=")?;
    let (charset, enc, data) = {
        let q1 = inner.find('?')?;
        let rest = &inner[q1 + 1..];
        let q2 = rest.find('?')?;
        (&inner[..q1], &rest[..q2], &rest[q2 + 1..])
    };
    let raw = match enc {
        "B" | "b" => {
            use base64::Engine as _;
            let cleaned: String = data.chars().filter(|c| !c.is_whitespace()).collect();
            base64::engine::general_purpose::STANDARD.decode(cleaned.as_bytes()).ok()?
        }
        "Q" | "q" => {
            // RFC 2047 §4.2：Q 编码中 `_` 代表空格（0x20），再走 =XX 十六进制解码
            let mapped: Vec<u8> = data
                .as_bytes()
                .iter()
                .map(|&b| if b == b'_' { b' ' } else { b })
                .collect();
            qp_decode(&mapped)
        }
        _ => return None,
    };
    let enc_cs = encoding_rs::Encoding::for_label(charset.as_bytes())
        .unwrap_or(encoding_rs::UTF_8);
    let (cow, _, _) = enc_cs.decode(&raw);
    Some(cow.into_owned())
}

/// RFC 2045 quoted-printable 解码（`=XX` 十六进制 + `=\r\n`/`=\n` 软换行；Q 编码共用）。
fn qp_decode(data: &[u8]) -> Vec<u8> {
    let hex_val = |b: u8| -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        }
    };
    let mut out = Vec::with_capacity(data.len());
    let mut i = 0;
    while i < data.len() {
        let b = data[i];
        if b == b'=' && i + 1 < data.len() {
            if data[i + 1] == b'\r' && i + 2 < data.len() && data[i + 2] == b'\n' {
                i += 3;
                continue;
            }
            if data[i + 1] == b'\n' {
                i += 2;
                continue;
            }
            if i + 2 < data.len() {
                if let (Some(h), Some(l)) = (hex_val(data[i + 1]), hex_val(data[i + 2])) {
                    out.push(h * 16 + l);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(b);
        i += 1;
    }
    out
}

/// 一个 MIME 子部件的最小事实（CONTENT 头 + 传输编码原始体）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct MimePart {
    ctype: Option<String>,
    charset: Option<String>,
    cte: Option<String>,
    /// Content-Disposition 含 `attachment`（相关改进 附件检测；text/* 附件也据此识别）。
    disposition_attachment: bool,
    /// 部件头块原行（相关改进 附件元数据提取：disposition/cid/name 参数扫描）。
    head_lines: Vec<Vec<u8>>,
    body: Vec<u8>,
}

impl MimePart {
    fn is_text_plain(&self) -> bool {
        self.ctype.as_deref().map_or(false, |c| c.to_ascii_lowercase().starts_with("text/plain"))
    }
    fn is_text_html(&self) -> bool {
        self.ctype.as_deref().map_or(false, |c| c.to_ascii_lowercase().starts_with("text/html"))
    }
    /// 嵌套 multipart 层（multipart/mixed、multipart/alternative 等）。
    fn is_multipart(&self) -> bool {
        self.ctype.as_deref().map_or(false, |c| c.to_ascii_lowercase().starts_with("multipart/"))
    }
    /// 附件部件：非文本部件、或声明 attachment 处置（相关改进 口径）。
    fn is_attachment_like(&self) -> bool {
        self.disposition_attachment || !(self.is_text_plain() || self.is_text_html() || self.is_multipart())
    }
}

/// 头参数解析：`text/plain; charset="gb18030"; format=flowed` → (type, charset)。
fn parse_content_type(v: &str) -> (Option<String>, Option<String>) {
    let mut segs = v.split(';');
    let ctype = segs.next().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let mut charset = None;
    for p in segs {
        // 参数名大小写不敏感（charset= / CHARSET= / CharSet=，允许 `charset = x`）。
        if let Some((k, v)) = p.split_once('=') {
            if k.trim().eq_ignore_ascii_case("charset") {
                let val = v.trim().trim_matches('"').to_string();
                if !val.is_empty() {
                    charset = Some(val);
                }
            }
        }
    }
    (ctype, charset)
}

/// 段内 mini 头解析（头块 = 首个空行前；支持折行头：续行以空白起始）。
fn parse_mini_headers(head_lines: &[&[u8]]) -> (Option<String>, Option<String>, Option<String>) {
    let mut ctype = None;
    let mut charset = None;
    let mut cte = None;
    let mut joined = String::new();
    for l in head_lines {
        let s = String::from_utf8_lossy(l);
        if s.starts_with(' ') || s.starts_with('\t') {
            joined.push(' ');
            joined.push_str(s.trim());
            continue;
        }
        // 上一条头完结
        flush_header_line(&joined, &mut ctype, &mut charset, &mut cte);
        joined.clear();
        joined.push_str(s.trim_end());
    }
    flush_header_line(&joined, &mut ctype, &mut charset, &mut cte);
    (ctype, charset, cte)
}

fn flush_header_line(
    line: &str,
    ctype: &mut Option<String>,
    charset: &mut Option<String>,
    cte: &mut Option<String>,
) {
    if line.is_empty() {
        return;
    }
    let lower_prefix = |h: &str, name: &str| -> Option<String> {
        // P0 顺带修复：按字节比较 ASCII 头名，禁止 `h[..name.len()]` 在非
        // char boundary 切片（中文 Subject 头行 byte 25 落在汉字中间会 panic，
        // 同步解码正文时整个 sync 任务崩掉）。字节前缀相等时切片边界必安全。
        let bytes = h.as_bytes();
        if bytes.len() > name.len()
            && bytes[..name.len()].eq_ignore_ascii_case(name.as_bytes())
            && bytes[name.len()] == b':'
        {
            Some(h[name.len() + 1..].trim().to_string())
        } else {
            None
        }
    };
    if let Some(v) = lower_prefix(line, "Content-Type") {
        let (t, cs) = parse_content_type(&v);
        *ctype = t;
        *charset = cs;
    } else if let Some(v) = lower_prefix(line, "Content-Transfer-Encoding") {
        *cte = Some(v.to_ascii_lowercase());
    }
}

/// 传输解码（base64 / quoted-printable / 原样）。
fn transfer_decode(part: &MimePart) -> Vec<u8> {
    decode_transfer(part.cte.as_deref().unwrap_or(""), &part.body)
}

/// 传输解码公开口径（相关改进）：IMAP `BODY[part]` 返回的是部件 **编码态**
/// 原始字节（CTE 不解码），按需下载落地前必须按部件 CTE 还原真实文件字节。
pub fn decode_transfer(cte: &str, raw: &[u8]) -> Vec<u8> {
    match cte.to_ascii_lowercase().as_str() {
        "base64" => {
            use base64::Engine as _;
            let cleaned: Vec<u8> = raw.iter().copied().filter(|b| !b.is_ascii_whitespace()).collect();
            base64::engine::general_purpose::STANDARD.decode(&cleaned).unwrap_or_else(|_| raw.to_vec())
        }
        "quoted-printable" => qp_decode(raw),
        _ => raw.to_vec(),
    }
}

/// 传输解码 + charset → UTF-8 文本（未识别 charset → UTF-8 lossy 兜底）。
fn part_to_utf8(part: &MimePart) -> String {
    let raw = transfer_decode(part);
    let enc = part
        .charset
        .as_deref()
        .and_then(|cs| encoding_rs::Encoding::for_label(cs.as_bytes()))
        .unwrap_or(encoding_rs::UTF_8);
    let (cow, _, _) = enc.decode(&raw);
    cow.into_owned()
}

/// 行扫描器：按 \n 切并剥尾部 \r（BODY[TEXT] 通常 CRLF；裸 LF 亦兼容）。
fn lines_of(data: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut start = 0usize;
    for (i, b) in data.iter().enumerate() {
        if *b == b'\n' {
            let mut end = i;
            if end > start && data[end - 1] == b'\r' {
                end -= 1;
            }
            out.push(&data[start..end]);
            start = i + 1;
        }
    }
    if start < data.len() {
        let mut end = data.len();
        if end > start && data[end - 1] == b'\r' {
            end -= 1;
        }
        out.push(&data[start..end]);
    }
    out
}

fn line_is_delimiter(line: &[u8], boundary: &str, closing: bool) -> bool {
    let want = if closing { format!("--{boundary}--") } else { format!("--{boundary}") };
    let l = String::from_utf8_lossy(line);
    let t = l.trim_end();
    t == want
}

/// 探测 BODY[TEXT] 段是否 multipart，返回 boundary（取「重复出现 ≥2 次」的首个
/// `--xxx` 行，兼容 RFC 2046 preamble 文本）。
///
/// 开发阶段（相关改进 真实库实证）：候选行不再排除 `--` 结尾形态——boundary
/// 本身以 `-` 结尾的邮件（验收方 真实库 DelFiles 同类 `----=_001_NextPart…_=----`），
/// 其 opening delimiter 行即以 `--` 结尾，旧判据把全部 delimiter 行排除出候选 →
/// 拆分失败静默回退原文（2/12 封迁移漏网 + 18MB 级点击卡顿的直接根因）。
/// 候选行双解释（保留尾部 `--` / 剥尾部 `--`），任一 boundary 解释重复 ≥2 即判。
fn detect_boundary(section: &[u8]) -> Option<String> {
    let lines = lines_of(section);
    for l in &lines {
        let s = String::from_utf8_lossy(l);
        let t = s.trim_end();
        if t.len() > 2 && t.starts_with("--") {
            let mut candidates: Vec<String> = Vec::new();
            let raw = t[2..].trim().to_string();
            if !raw.is_empty() {
                candidates.push(raw);
            }
            if let Some(stripped) = t[2..].strip_suffix("--") {
                let b = stripped.trim().to_string();
                if !b.is_empty() && !candidates.contains(&b) {
                    candidates.push(b);
                }
            }
            for b in candidates {
                let mut openings = 0usize;
                let mut closings = 0usize;
                for l2 in &lines {
                    if line_is_delimiter(l2, &b, false) {
                        openings += 1;
                    } else if line_is_delimiter(l2, &b, true) {
                        closings += 1;
                    }
                }
                if openings + closings >= 2 {
                    return Some(b);
                }
            }
        }
    }
    None
}

/// multipart 段 → 子部件列表（delimiter 间：头块 + 空行 + 体）。
fn split_multipart(section: &[u8], boundary: &str) -> Vec<MimePart> {
    let lines = lines_of(section);
    let mut parts = Vec::new();
    let mut in_part = false;
    let mut head: Vec<&[u8]> = Vec::new();
    let mut body: Vec<Vec<u8>> = Vec::new();
    let mut in_body = false;
    for l in &lines {
        if line_is_delimiter(l, boundary, false) || line_is_delimiter(l, boundary, true) {
            if in_part {
                let (ctype, charset, cte) = parse_mini_headers(&head);
                let disp_att = head_has_disposition_attachment(&head);
                let mut raw = Vec::new();
                for (i, bl) in body.iter().enumerate() {
                    if i > 0 {
                        raw.extend_from_slice(b"\r\n");
                    }
                    raw.extend_from_slice(bl);
                }
                parts.push(MimePart {
                    ctype,
                    charset,
                    cte,
                    disposition_attachment: disp_att,
                    head_lines: head.iter().map(|l| l.to_vec()).collect(),
                    body: raw,
                });
            }
            head.clear();
            body.clear();
            in_body = false;
            in_part = line_is_delimiter(l, boundary, false);
            continue;
        }
        if !in_part {
            continue; // preamble
        }
        if !in_body {
            if l.is_empty() {
                in_body = true;
            } else {
                head.push(l);
            }
        } else {
            body.push(l.to_vec());
        }
    }
    parts
}

/// BODY[TEXT] 段（无外层头正文段）→ 纯文本（相关改进 修复口径）：
/// multipart 展平取 text/plain（缺则 text/html 去标签）；单部件带 mini 头 →
/// 传输解码 + charset 转换；裸文本 → UTF-8 直读。真实 multipart 邮件不再把
/// TEXT 段原文（含 boundary/CTE 头/base64 块）当纯文本入库（开发阶段 §6-5 误判修复）。
pub fn text_from_body_section(body_section: &[u8]) -> String {
    if let Some(b) = detect_boundary(body_section) {
        let parts = split_multipart(body_section, &b);
        // 开发阶段（相关改进 真实库实证）：嵌套 multipart（mixed 内嵌 alternative 等）
        // 必须递归展平——一层拆分找不到 text/* 时旧「拼全部部件」兜底会把嵌套
        // 源文 + 附件 base64 解码二进制原样拼回（验收方 真实库 27MB 邮件 reparse
        // 输出 28MB 仍判源文 → 迁移防误伤 0 行重写 + 幂等锁死的根因）。
        let mut texts: Vec<String> = Vec::new();
        let mut htmls: Vec<String> = Vec::new();
        for p in &parts {
            if p.is_multipart() {
                let nested = text_from_body_section(&p.body);
                if !nested.trim().is_empty() {
                    texts.push(nested);
                }
            } else if p.is_text_plain() {
                texts.push(part_to_utf8(p));
            } else if p.is_text_html() {
                htmls.push(html_to_text(&part_to_utf8(p)));
            }
        }
        if !texts.is_empty() {
            return texts.iter().map(|s| s.trim()).collect::<Vec<_>>().join("\r\n").trim().to_string();
        }
        if !htmls.is_empty() {
            return htmls.join("\r\n").trim().to_string();
        }
        // 无文本部件（纯附件邮件）→ 空正文（附件二进制不再拼入正文）
        return String::new();
    }
    if let Some((ctype, _charset, _cte)) = has_mini_headers(body_section) {
        let part = single_part(body_section);
        if part.is_text_html() || ctype.as_deref().map_or(false, |c| c.to_ascii_lowercase().starts_with("text/html")) {
            return html_to_text(&part_to_utf8(&part));
        }
        return part_to_utf8(&part).trim().to_string();
    }
    String::from_utf8_lossy(body_section).trim().to_string()
}

/// 带**外层邮件头**上下文的 BODY[TEXT] 段 → 纯文本（base64-body-rc 修复）。
///
/// IMAP `BODY.PEEK[TEXT]` 对**单部件**邮件只返回编码后的正文：顶层
/// `Content-Type` / `Content-Transfer-Encoding` / charset 都不在段内。
/// 本函数在段内既无 boundary 又无 mini 头（单部件裸正文）时，用外层头解析出的
/// CTE（base64 / quoted-printable）、charset、ctype 完成解码；multipart 段与
/// 自带 mini 头的段仍完整沿用 [`text_from_body_section`] 的既有逻辑。
/// `outer_headers` 缺失/无 MIME 头时与 [`text_from_body_section`] 行为一致。
pub fn text_from_body_section_with_headers(body_section: &[u8], outer_headers: &[u8]) -> String {
    if detect_boundary(body_section).is_some() || has_mini_headers(body_section).is_some() {
        return text_from_body_section(body_section);
    }
    match single_part_from_outer_headers(body_section, outer_headers) {
        Some(part) => {
            if part.is_text_html() {
                return html_to_text(&part_to_utf8(&part));
            }
            part_to_utf8(&part).trim().to_string()
        }
        None => text_from_body_section(body_section),
    }
}

/// 带外层邮件头上下文的 BODY[TEXT] 段 → HTML 正文（base64-body-rc 修复；
/// 与 [`text_from_body_section_with_headers`] 同口径）。仅当外层 ctype 为
/// text/html 时按外层 CTE/charset 解码返回；外层为 text/plain → None；
/// multipart / 自带 mini 头 / 外层头缺失时与 [`html_from_body_section`] 一致。
pub fn html_from_body_section_with_headers(
    body_section: &[u8],
    outer_headers: &[u8],
) -> Option<String> {
    if detect_boundary(body_section).is_some() || has_mini_headers(body_section).is_some() {
        return html_from_body_section(body_section);
    }
    if let Some(part) = single_part_from_outer_headers(body_section, outer_headers) {
        if part.is_text_html() {
            return Some(part_to_utf8(&part));
        }
        if part.is_text_plain() {
            return None;
        }
    }
    html_from_body_section(body_section)
}

/// 用外层头构造「单部件裸正文」的 MimePart；返回 None = 不适用（沿用现状）：
/// 无 MIME 头、顶层 multipart、非 text/* 类型。
fn single_part_from_outer_headers(body_section: &[u8], outer_headers: &[u8]) -> Option<MimePart> {
    if outer_headers.is_empty() {
        return None;
    }
    let lines = lines_of(outer_headers);
    let end = lines
        .iter()
        .position(|l| l.is_empty())
        .unwrap_or(lines.len());
    let head = &lines[..end];
    let (ctype, charset, cte) = parse_mini_headers(head);
    if let Some(c) = ctype.as_deref() {
        let lc = c.to_ascii_lowercase();
        // 顶层 multipart：正文段应自带 boundary/子部件，不按单部件解码；
        // 非 text/*（application/octet-stream 等）不做文本解码，避免把二进制当正文。
        if lc.starts_with("multipart/") || !lc.starts_with("text/") {
            return None;
        }
    }
    // 外层头完全没有 MIME 上下文 → 与现状完全一致（裸 UTF-8 直读）。
    if ctype.is_none() && charset.is_none() && cte.is_none() {
        return None;
    }
    Some(MimePart {
        ctype,
        charset,
        cte,
        disposition_attachment: head_has_disposition_attachment(head),
        head_lines: head.iter().map(|l| l.to_vec()).collect(),
        body: body_section.to_vec(),
    })
}

/// 段首是否为 MIME mini 头（首行 Name: 形态且非 delimiter）。
fn has_mini_headers(section: &[u8]) -> Option<(Option<String>, Option<String>, Option<String>)> {
    let lines = lines_of(section);
    let first = lines.first()?;
    let s = String::from_utf8_lossy(first);
    if s.starts_with("--") || !s.contains(':') {
        return None;
    }
    let name = s.split(':').next().unwrap_or("").trim();
    if name.is_empty() || name.contains(' ') {
        return None;
    }
    // 头块必须在空行结束前持续（前 10 行内出现空行）
    let blank = lines.iter().take(10).position(|l| l.is_empty())?;
    let (ctype, charset, cte) = parse_mini_headers(&lines[..blank]);
    Some((ctype, charset, cte))
}

fn single_part(section: &[u8]) -> MimePart {
    let lines = lines_of(section);
    let blank = lines.iter().take(10).position(|l| l.is_empty()).unwrap_or(0);
    let (ctype, charset, cte) = parse_mini_headers(&lines[..blank]);
    let disp_att = head_has_disposition_attachment(&lines[..blank]);
    let mut raw = Vec::new();
    for bl in &lines[(blank + 1).min(lines.len())..] {
        raw.extend_from_slice(bl);
        raw.extend_from_slice(b"\r\n");
    }
    MimePart {
        ctype,
        charset,
        cte,
        disposition_attachment: disp_att,
        head_lines: lines[..blank].iter().map(|l| l.to_vec()).collect(),
        body: raw,
    }
}

/// 头块是否含 `Content-Disposition: …attachment…`（text/* 附件的权威标记）。
fn head_has_disposition_attachment(head_lines: &[&[u8]]) -> bool {
    head_lines.iter().any(|l| {
        let s = String::from_utf8_lossy(l);
        let t = s.trim().to_ascii_lowercase();
        t.starts_with("content-disposition:") && t.contains("attachment")
    })
}

/// 极简 HTML → 文本（去标签 + 常用实体；html-only 邮件的 body_text 兜底）。
/// 相关改进 返工：**前置 `strip_denied_blocks`（与净化路径同函数复用）**——
/// 原实现只剥标签不剥子文本，仅 text/html 部件邮件的 `<style>` CSS 全文随
/// html→text 提取泄漏进 body_text（纯文本视图显示样式源码的根因；sanitize
/// 路径 开发阶段 已修，提取路径漏接）。style/script/head/注释整块移除后再去标签。
pub fn html_to_text(html: &str) -> String {
    let html = &strip_denied_blocks(html);
    let mut out = String::with_capacity(html.len());
    let mut chars = html.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '<' {
            for c2 in chars.by_ref() {
                if c2 == '>' {
                    break;
                }
            }
            continue;
        }
        out.push(c);
    }
    out.replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
}

/// 开发阶段 相关改进：body_text 是否残留 style/script 块特征（大小写不敏感）。
/// 用途 = 投影层存量自愈检测：开发阶段 之前入库的行（body_text 为含 CSS 旧提取值，
/// 迁移 reparse 判源文 0 行重写幂等锁死）读取时按此判定触发一次 html_to_text
/// 幂等清洗；正常纯文本（不含块特征）零开销直通。
/// 形态 A = 残留 `<style>`/`<script>` 标签；形态 B = 无标签纯 CSS 文本
/// （开发阶段 旧 html_to_text「剥标签留子文本」产物——`:root{`/`selector{prop:value;`
/// 声明块强特征，正文代码/JSON 无分号收尾花括号块，误伤率极低）。
pub fn has_denied_blocks(text: &str) -> bool {
    let lower = text.to_lowercase();
    if lower.contains("<style") || lower.contains("<script") {
        return true;
    }
    // 开发阶段 相关改进：粘连形态扩展（真实库第三轮实证——`:rootbody,a:link`
    // 等剥标签粘连产物无 `{` 紧邻特征，旧检测漏报）。命中特征 = CSS 高频
    // 选择器/属性子串（正文代码/JSON 无这些形态；误伤率极低）。
    for key in [
        ":root",          // 形态 A/B 通吃（`:root{` 与 `:rootbody` 粘连）
        "color-scheme",   // -webkit/meta 粘连
        "{color:",        // 声明块
        "{background:",
        "{margin:",
        "{padding:",
        "{font-",
        "{border",
        "{display:",
        "a:link",         // 粘连选择器（正文极少出现）
        "a:hover",
        "text-decoration:",
        "background-color:",
    ] {
        if lower.contains(key) {
            return true;
        }
    }
    false
}

/// 开发阶段 相关改进 形态 B 清洗：删除 CSS 声明块（`selector{prop:value;…}`）。
/// 判据三合一（防误伤）：① `{` 前紧邻段只含选择器特征字符（字母数字/./#/_/-/
/// />/*/~/:/方括号/逗号/空白）且含至少一个字母或 `.`/`#`（选择器形态）；
/// ② 块内含 `;` 或 `:`（CSS 声明必有冒号；真实库实证存在无分号直闭形态
/// `{color:#9ca3af !important}` 与嵌套 @media 块——JSON/普通花括号文本的
/// `{` 前是 `=`/`:`/行首，选择器段为空不命中）；③ 块配对闭合。
/// 逐字符扫描，O(n) 单趟；支持嵌套配对（@media）。
fn strip_css_decl_blocks(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c == '@' {
            // at-rule 头整体删除（@media/@supports/@container… prelude + 块）：
            // 真实库实证残留形态——外层块删除时 `{` 前的 `@media (…)` 头留在输出。
            let look = (i + 12).min(chars.len());
            let low: String = chars[i..look].iter().collect::<String>().to_lowercase();
            let is_at = ["@media", "@supports", "@-moz-", "@-webkit-", "@container"]
                .iter()
                .any(|k| low.starts_with(k));
            if is_at {
                // 找 prelude 后的 `{`（遇 `;`/`}` = 单行 at-rule，放弃）
                let mut k = i;
                let mut ok = true;
                while k < chars.len() {
                    let ch = chars[k];
                    if ch == '{' {
                        break;
                    }
                    if ch == ';' || ch == '}' {
                        ok = false;
                        break;
                    }
                    k += 1;
                }
                if ok && k < chars.len() {
                    let mut depth = 1usize;
                    let mut m = k + 1;
                    while m < chars.len() {
                        if chars[m] == '{' {
                            depth += 1;
                        } else if chars[m] == '}' {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        m += 1;
                    }
                    if depth == 0 {
                        i = m + 1;
                        continue;
                    }
                }
            }
            out.push(c);
            i += 1;
            continue;
        }
        if c == '{' {
            // 回溯选择器段（不含代码流特征 `{` `}` `;` `(` `)` `=`）
            let mut j = i;
            while j > 0 {
                let p = chars[j - 1];
                if p.is_alphanumeric()
                    || "._#->*~:[], \t\r\n".contains(p)
                {
                    j -= 1;
                } else {
                    break;
                }
            }
            let mut sel_has_name = chars[j..i]
                .iter()
                .any(|x| x.is_alphanumeric() || *x == '.' || *x == '#');
            // @media(…)/@supports(…) 形态（真实库实证）：`{` 前是 `)` → 常规
            // 选择器段为空——配对条件括号后回溯 at-rule 名（@ 开头）识别。
            if !sel_has_name && i > 0 && chars[i - 1] == ')' {
                let mut d = 1usize;
                let mut k2 = i - 1;
                while k2 > 0 && d > 0 {
                    k2 -= 1;
                    if chars[k2] == ')' {
                        d += 1;
                    } else if chars[k2] == '(' {
                        d -= 1;
                    }
                }
                let mut j2 = k2;
                while j2 > 0 {
                    let p = chars[j2 - 1];
                    if p.is_alphanumeric() || p == '@' || p == '-' || p == '_' || " \t\r\n".contains(p) {
                        j2 -= 1;
                    } else {
                        break;
                    }
                }
                let at_trim: String = chars[j2..k2].iter().collect::<String>().trim().to_lowercase();
                if at_trim.starts_with("@media")
                    || at_trim.starts_with("@supports")
                    || at_trim.starts_with("@-moz")
                    || at_trim.starts_with("@-webkit")
                    || at_trim.starts_with("@container")
                {
                    sel_has_name = true;
                }
            }
            if sel_has_name {
                // 找配对 `}` 并检查块内含声明特征（`;` 或 `:`）
                let mut k = i + 1;
                let mut depth = 1usize;
                let mut has_decl = false;
                while k < chars.len() {
                    if chars[k] == '{' {
                        depth += 1;
                    } else if chars[k] == '}' {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    } else if chars[k] == ';' || chars[k] == ':' {
                        has_decl = true;
                    }
                    k += 1;
                }
                if depth == 0 && has_decl {
                    // 开发阶段 相关改进：**连选择器段一起删除**——块删后选择器名残字
                    //（`:rootbody,a:link` 粘连形态实证）；该段已在 out 尾部
                    let keep = out.len() - (i - j);
                    out.truncate(keep);
                    i = k + 1;
                    continue;
                }
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

/// 开发阶段 相关改进：投影层存量自愈入口——形态 A（标签）走 html_to_text
///（前置 strip_denied_blocks）；形态 B（无标签纯 CSS 文本）走声明块剥离。
/// 幂等：干净正文两步均零改动直通。仅供 jmail-api get_message 投影调用。
pub fn project_plain_text(text: &str) -> String {
    let stripped = strip_css_decl_blocks(text);
    html_to_text(&stripped)
}

/// BODY[TEXT] 段（无外层头正文段）→ HTML 正文（相关改进 修复口径）：
/// multipart → text/html 部件（传输解码 + charset 转换，返回净化前原文；
/// sanitize 在读取路径 get_message 统一做）；单部件 text/html 同理；
/// 裸 HTML 段需明显含 HTML 标记才按 text/html 包装解析（mail-parser 包装后对
/// 任意内容都会给出 body_html，无标记探测会把纯文本误判为 HTML → None）。
pub fn html_from_body_section(body_section: &[u8]) -> Option<String> {
    if let Some(b) = detect_boundary(body_section) {
        let parts = split_multipart(body_section, &b);
        // 开发阶段：嵌套 multipart 递归找 text/html（相关改进 同口径）。
        for p in &parts {
            if p.is_multipart() {
                if let Some(h) = html_from_body_section(&p.body) {
                    return Some(h);
                }
            } else if p.is_text_html() {
                return Some(part_to_utf8(p));
            }
        }
        // multipart 无 html 部件（如 multipart/mixed 纯文本+附件）→ None
        if parts.iter().any(|p| p.is_text_plain()) {
            return None;
        }
    }
    if let Some((ctype, _charset, _cte)) = has_mini_headers(body_section) {
        let part = single_part(body_section);
        if part.is_text_html()
            || ctype.as_deref().map_or(false, |c| c.to_ascii_lowercase().starts_with("text/html"))
        {
            return Some(part_to_utf8(&part));
        }
        if part.is_text_plain() {
            return None;
        }
    }
    let lower = String::from_utf8_lossy(body_section).to_lowercase();
    let looks_html =
        ["<html", "<body", "<p", "<div", "<br", "<span", "<a ", "<table", "<b>", "<i>", "<h1", "<h2", "<ul", "<ol", "<font"]
            .iter()
            .any(|t| lower.contains(t));
    if !looks_html {
        return None;
    }
    let mut wrapped = b"Content-Type: text/html; charset=utf-8\r\nMIME-Version: 1.0\r\n\r\n".to_vec();
    wrapped.extend_from_slice(body_section);
    parse_html_body(&wrapped)
}

/// base64-body-rc 存量修复**候选**探测（只供迁移/修复入口使用，常规显示路径
/// 不得调用）：整段仅 base64 字母表 + 空白、去空白长度 ≥32 且 %4==0、可解码。
/// 这里只判「形状」——解码结果可能是任意 charset（GBK/GB18030）字节，也可能
/// 不含空白（纯中文单行正文）；命中仅代表「值得按远端外层头核验」，真正改写
/// 必须由调用方按邮件**外层头 CTE** 核验后做（见 `text_from_body_section_with_headers`），
/// 外层头缺失或 CTE 非 base64/QP 时保持原文——不做无条件「猜 base64」。
pub fn looks_like_base64_body_text(text: &str) -> bool {
    let t = text.trim();
    if t.len() < 32 {
        return false;
    }
    let mut cleaned = Vec::with_capacity(t.len());
    for b in t.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'+' | b'/' | b'=' => cleaned.push(b),
            b' ' | b'\t' | b'\r' | b'\n' => {}
            _ => return false,
        }
    }
    if cleaned.len() < 32 || cleaned.len() % 4 != 0 {
        return false;
    }
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.decode(&cleaned).is_ok()
}

/// 相关改进（项目负责人 0.8.17 现场）：存量裸 base64 正文的**离线安全解码**。
///
/// 背景：`repair_legacy_base64_bodies` 只在 IMAP full_sync 收尾执行（且要等用户
/// 点「收取」）；升级后仅打开应用阅读旧邮件时它永不触发，项目负责人 0.8.17 现场两封旧
/// 邮件（cto@example.test INBOX UID 626/627）仍是 base64 原文。
///
/// 本函数给启动迁移链用（不依赖网络/不依赖同步），只对**高置信**的候选解码：
/// - 先过 [`looks_like_base64_body_text`]（严格字母表 + 去空白长度 %4==0 + 可解码）；
/// - 解码字节必须是合法 UTF-8 文本，非空，且除 `\n\r\t` 外无控制字符；
/// - 解码结果本身不得再是 base64 形状（双层编码不猜）。
///
/// 不满足以上任一条件（如 GBK 字节、二进制、双层编码）返回 `None`，保持原文，
/// 留给下次 full_sync 的远端外层头 CTE 核验路径处理（不做无条件猜 base64）。
pub fn decode_legacy_base64_body_text(text: &str) -> Option<String> {
    if !looks_like_base64_body_text(text) {
        return None;
    }
    let cleaned: Vec<u8> = text.trim().bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    use base64::Engine as _;
    let bytes = base64::engine::general_purpose::STANDARD.decode(&cleaned).ok()?;
    let decoded = String::from_utf8(bytes).ok()?;
    if decoded.trim().is_empty() {
        return None;
    }
    if decoded.chars().any(|c| c.is_control() && c != '\n' && c != '\r' && c != '\t') {
        return None;
    }
    if looks_like_base64_body_text(&decoded) {
        return None;
    }
    Some(decoded)
}

/// 存量数据读取兜底探测：TEXT 段原文（multipart 源文）误存为 body_text 的形态。
/// 开发阶段 返工增强（相关改进 实测回归：开发阶段 首轮探测窗口过窄，preamble 开头
/// 或「完整 RFC822 头形态」的存量源文漏检 → 阅读窗/snippet 仍显示源文）：
/// ① 头特征扩到前 20 行：Content-Type 含 `boundary=` 参数、或 Content-Type +
///    Content-Transfer-Encoding 头并存（裸 base64/QP 段）；
/// ② delimiter 重复候选行窗口 3 → 8 行（兼容 preamble 前导文本）。
pub fn looks_like_mime_body(text: &str) -> bool {
    let t = text.trim_start();
    if t.starts_with("Content-Type:") || t.starts_with("MIME-Version:") {
        return true;
    }
    // 折叠单行形态（相关改进 实测：存量 snippet = derive_snippet(源文)
    // 空白折叠后 delimiter/MIME 头挤成一行，多行探测全部失效）：
    // MIME 头字样与 closing delimiter（--token--，token 无空白）共存 → 源文。
    // 普通正文不含该形态（引用 CTE 字样而无 delimiter 的不误伤）。
    if (t.contains("Content-Transfer-Encoding:") || t.contains("Content-Type:") || t.contains("boundary="))
        && has_closing_delimiter(t)
    {
        return true;
    }
    let lines = lines_of(t.as_bytes());
    // ① 头特征：boundary= 参数（multipart 权威特征）；CTE 头必须与 Content-Type
    //    头并存才判 MIME（避免正文引用了「Content-Transfer-Encoding」字样的误伤）
    let mut saw_cte = false;
    let mut saw_ctype = false;
    for l in lines.iter().take(20) {
        let s = String::from_utf8_lossy(l);
        let tl = s.trim().to_ascii_lowercase();
        if tl.starts_with("content-transfer-encoding:") {
            saw_cte = true;
        }
        if tl.starts_with("content-type:") {
            saw_ctype = true;
            if tl.contains("boundary=") {
                return true;
            }
        }
    }
    if saw_cte && saw_ctype {
        return true;
    }
    // ② delimiter 重复（preamble 形态：前几行是说明文字，boundary 行稍后才出现；
    //    开发阶段：候选不排除 `--` 结尾行——boundary 以 `-` 结尾的邮件其 opening
    //    delimiter 形态即以 `--` 结尾，同 detect_boundary 双解释口径）
    for l in lines.iter().take(8) {
        let s = String::from_utf8_lossy(l);
        let tt = s.trim_end();
        if tt.len() > 2 && tt.starts_with("--") {
            let mut cands = vec![tt[2..].trim().to_string()];
            if let Some(stripped) = tt[2..].strip_suffix("--") {
                let b = stripped.trim().to_string();
                if !b.is_empty() {
                    cands.push(b);
                }
            }
            for b in cands {
                if b.is_empty() {
                    continue;
                }
                let hits = lines
                    .iter()
                    .take(50)
                    .filter(|l2| {
                        let s2 = String::from_utf8_lossy(l2);
                        let t2 = s2.trim_end();
                        t2 == format!("--{b}") || t2 == format!("--{b}--")
                    })
                    .count();
                if hits >= 2 {
                    return true;
                }
            }
        }
    }
    false
}

/// 是否含 closing delimiter（`--token--`：token 非空、无空白；如 --B9--/--NextPart_x--）。
fn has_closing_delimiter(t: &str) -> bool {
    let b = t.as_bytes();
    let n = b.len();
    let mut i = 0;
    while i + 5 <= n {
        if b[i] == b'-' && b[i + 1] == b'-' {
            let mut j = i + 2;
            while j < n
                && b[j] != b'-'
                && b[j] != b' '
                && b[j] != b'\t'
                && b[j] != b'\n'
                && b[j] != b'\r'
            {
                j += 1;
            }
            if j + 1 < n && b[j] == b'-' && b[j + 1] == b'-' && j - i >= 4 {
                return true;
            }
            i = j.max(i + 1);
        } else {
            i += 1;
        }
    }
    false
}

/// 剥存量 body_text 误存的完整 MIME 头块（相关改进 迁移口径）：
/// 仅当①首行是头形态（`Name:`）而非 delimiter，且②前 50 行内空行前的头块含
/// Content-Type/MIME-Version/Content-Transfer-Encoding 头 → 返回头块之后的
/// 正文段。首行是 `--boundary`（TEXT 段源文）时不剥——此时「头块」其实是首个
/// part 的 mini 头，剥掉会破坏 multipart 结构（opening delimiter 被吃掉），
/// 交给 text_from_body_section 全程展平才是正确路径。
pub fn strip_outer_mime_headers(input: &str) -> std::borrow::Cow<'_, str> {
    let lines = lines_of(input.as_bytes());
    let Some(first) = lines.first() else {
        return std::borrow::Cow::Borrowed(input);
    };
    let fs = String::from_utf8_lossy(first);
    if fs.trim_start().starts_with("--") {
        // TEXT 段源文（--boundary 开头）：不剥
        return std::borrow::Cow::Borrowed(input);
    }
    if !fs.contains(':') {
        return std::borrow::Cow::Borrowed(input);
    }
    let Some(blank) = lines.iter().take(50).position(|l| l.is_empty()) else {
        return std::borrow::Cow::Borrowed(input);
    };
    let mut is_mime = false;
    for l in &lines[..blank] {
        let s = String::from_utf8_lossy(l);
        let tl = s.trim_start().to_ascii_lowercase();
        if tl.starts_with("content-type:")
            || tl.starts_with("mime-version:")
            || tl.starts_with("content-transfer-encoding:")
        {
            is_mime = true;
            break;
        }
    }
    if !is_mime {
        return std::borrow::Cow::Borrowed(input);
    }
    // 空行之后的内容（重新按字节定位：头块字节长 + 换行序列）
    let mut byte_off = 0usize;
    for l in &lines[..=blank] {
        byte_off += l.len();
        // 每行后跟 \r\n 或 \n（lines_of 剥过 \r）
        let rest = &input.as_bytes()[byte_off..];
        if rest.starts_with(b"\r\n") {
            byte_off += 2;
        } else if rest.starts_with(b"\n") {
            byte_off += 1;
        }
    }
    std::borrow::Cow::Owned(input[byte_off.min(input.len())..].to_string())
}

/// 存量源文正文二次解析产物（正文 + 可选 HTML part）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReparsedBody {
    pub text: String,
    pub html: Option<String>,
}

/// 存量 MIME 源文 body_text 的完整二次解析（相关改进 开发阶段 返工核心）：
/// ① 剥误存的完整外层头块（开发阶段 存量可能入库了整封 RFC822 或带头 TEXT 段）；
/// ② multipart 展平 → text/plain 与 text/html 提取；
/// ③ base64/QP 传输解码 + charset 转 UTF-8（encoding_rs：gb18030 等）；
/// ④ 自有展平未命中时 mail-parser 包装解析兜底；
/// ⑤ 纯文本（非源文）原样返回——幂等，已解析正文零变形。
pub fn reparse_legacy_body(text: &str) -> ReparsedBody {
    let section = strip_outer_mime_headers(text);
    let t = text_from_body_section(section.as_bytes());
    let h = html_from_body_section(section.as_bytes());
    ReparsedBody { text: t, html: h }
}

/// BODY[TEXT] 段附件检测（相关改进）：递归拆 multipart，存在附件形态
/// 部件（非 text/* 非 multipart/*，或 Content-Disposition 含 attachment）→ true。
/// 开发阶段 阶段附件不落 attachment 表（开发阶段 待办），曲别针数据源 = 正文段结构检测。
pub fn detect_has_attachments(body_section: &[u8]) -> bool {
    if let Some(b) = detect_boundary(body_section) {
        for p in split_multipart(body_section, &b) {
            if p.is_multipart() {
                if detect_has_attachments(&p.body) {
                    return true;
                }
            } else if p.is_attachment_like() {
                return true;
            }
        }
        return false;
    }
    // 单部件形态：mini 头声明 attachment 处置 → 附件；text/* 单部件 → 非附件。
    if let Some((ctype, _, _)) = has_mini_headers(body_section) {
        let part = single_part(body_section);
        return part.disposition_attachment
            || !ctype.as_deref().map_or(true, |c| c.to_ascii_lowercase().starts_with("text/"));
    }
    false
}

// ── 相关改进：附件元数据提取（attachment 表数据面，开发阶段 管道提前）──────────

/// 一个附件的元数据（入库 attachment 表；part_path 为 IMAP BODY[part] 部件路径）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedAttachment {
    pub filename: String,
    pub mime_type: String,
    /// 传输解码后的字节数（base64/QP 已还原，即下载落地大小）。
    pub size: i64,
    pub content_id: Option<String>,
    /// Content-Disposition 是否 inline（cid 内嵌图等）；attachment 处置 → false。
    pub is_inline: bool,
    /// IMAP 部件路径（RFC 3501 BODY[part] 编号：顶层 multipart 子部件 "1"/"2"，
    /// 嵌套 "1.2"；顶层单部件附件 = ""，下载按 BODY[TEXT] 全段兜底）。
    pub part_path: String,
    /// 部件传输编码（base64/quoted-printable/7bit…；下载解码依据）。
    pub cte: String,
}

/// 部件完整 mini 头（Content-Disposition / Content-ID / name 参数）扫描。
struct PartHeadFacts {
    disposition_inline: bool,
    disposition_attachment: bool,
    filename_raw: Option<String>,
    ctype_name_raw: Option<String>,
    content_id: Option<String>,
}

fn scan_part_head(head_lines: &[&[u8]]) -> PartHeadFacts {
    let mut facts = PartHeadFacts {
        disposition_inline: false,
        disposition_attachment: false,
        filename_raw: None,
        ctype_name_raw: None,
        content_id: None,
    };
    // 折行头拼接（与 parse_mini_headers 同口径）
    let mut joined_lines: Vec<String> = Vec::new();
    for l in head_lines {
        let s = String::from_utf8_lossy(l);
        if (s.starts_with(' ') || s.starts_with('\t')) && !joined_lines.is_empty() {
            let last = joined_lines.last_mut().expect("non-empty");
            last.push(' ');
            last.push_str(s.trim());
            continue;
        }
        joined_lines.push(s.trim_end().to_string());
    }
    for l in &joined_lines {
        let tl = l.trim().to_ascii_lowercase();
        if tl.starts_with("content-disposition:") {
            let v = &l[tl.find(':').map(|p| p + 1).unwrap_or(0)..];
            let vv = v.to_ascii_lowercase();
            facts.disposition_attachment = vv.contains("attachment");
            facts.disposition_inline = vv.contains("inline");
            facts.filename_raw = header_param(v, "filename");
        } else if tl.starts_with("content-id:") {
            let v = l[tl.find(':').map(|p| p + 1).unwrap_or(0)..].trim();
            facts.content_id = Some(v.trim_matches(|c| c == '<' || c == '>').to_string());
        } else if tl.starts_with("content-type:") {
            facts.ctype_name_raw = header_param(&l[tl.find(':').map(|p| p + 1).unwrap_or(0)..], "name");
        }
    }
    facts
}

/// 头参数提取：`attachment; filename="x.apk"; filename*=utf-8''%E5%90%8D.apk`。
/// filename*（RFC 2231）与裸 filename 只要有其一取其一（现实邮件只有其一；
/// 两者并存时 RFC 2231 语义更准，优先）。
fn header_param(value: &str, name: &str) -> Option<String> {
    let lower = value.to_ascii_lowercase();
    let key = name.to_ascii_lowercase();
    let key_ext = format!("{key}*");
    let mut plain = None;
    let mut ext = None;
    // 小写段做键匹配、原始段取值（保留文件名大小写）
    for (seg, seg_lower) in value.split(';').zip(lower.split(';')) {
        let sl = seg_lower.trim();
        if let Some(rest) = sl.strip_prefix(&key_ext) {
            if let Some(val) = rest.trim_start().strip_prefix('=') {
                let v = seg[seg.len() - val.len()..].trim().trim_matches('"').to_string();
                if !v.is_empty() {
                    ext = Some(v);
                }
            }
        } else if let Some(rest) = sl.strip_prefix(&key) {
            if let Some(val) = rest.trim_start().strip_prefix('=') {
                let v = seg[seg.len() - val.len()..].trim().trim_matches('"').to_string();
                if !v.is_empty() {
                    plain = Some(v);
                }
            }
        }
    }
    ext.or(plain)
}

/// RFC 2231 扩展参数值解码：`utf-8''%E5%90%8D.apk` / `''%D0%9F.bin`。
fn decode_rfc2231_value(v: &str) -> String {
    let Some((meta, rest)) = v.split_once("''") else {
        return v.to_string();
    };
    let charset = meta.trim();
    let enc = encoding_rs::Encoding::for_label(charset.as_bytes()).unwrap_or(encoding_rs::UTF_8);
    // percent-decode：%XX → 字节；非法序列原样保留
    let bytes = rest.as_bytes();
    let mut raw = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let h = (bytes[i + 1] as char).to_digit(16);
            let l = (bytes[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (h, l) {
                raw.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        raw.push(bytes[i]);
        i += 1;
    }
    let (cow, _, _) = enc.decode(&raw);
    cow.into_owned()
}

/// 部件 → 附件元数据（filename 解码链：RFC2231 → RFC2047 → 原样）。
fn extracted_attachment_from(part: &MimePart, head: &PartHeadFacts, part_path: &str) -> ExtractedAttachment {
    let filename_raw = head
        .filename_raw
        .as_deref()
        .map(|f| {
            if f.contains("''") {
                decode_rfc2231_value(f)
            } else if has_encoded_words(f) {
                decode_rfc2047(f)
            } else {
                f.to_string()
            }
        })
        .or_else(|| {
            head.ctype_name_raw.as_deref().map(|f| {
                if has_encoded_words(f) {
                    decode_rfc2047(f)
                } else {
                    f.to_string()
                }
            })
        })
        .unwrap_or_default();
    let size = transfer_decode(part).len() as i64;
    let mime_type = part.ctype.clone().unwrap_or_else(|| "application/octet-stream".into());
    ExtractedAttachment {
        filename: filename_raw,
        mime_type,
        size,
        content_id: head.content_id.clone(),
        is_inline: head.disposition_inline && !head.disposition_attachment,
        part_path: part_path.to_string(),
        cte: part.cte.clone().unwrap_or_else(|| "7bit".into()),
    }
}

/// BODY[TEXT] 段附件元数据提取（相关改进）：
/// 自有递归展平器（与 开发阶段 判据/展平同源）负责结构与 **IMAP BODY[part] 编号**
/// （RFC 3501：顶层 multipart 子部件自 1 起，嵌套 `x.y`）。mail-parser 0.11 的
/// `MessagePartId` 是扁平数组索引（源码实证 `pub type MessagePartId = u32`），
/// 与 IMAP 层级编号无映射——故 part 号以自有编号器为权威，mail-parser 仅作
/// 「元数据兜底」（自有 split 失败时给 filename/size，part_path 置空 → 下载走
/// BODY[TEXT] 全段现场解析）。
pub fn extract_attachments(body_section: &[u8]) -> Vec<ExtractedAttachment> {
    let mut out = Vec::new();
    collect_attachments(body_section, "", &mut out);
    if out.is_empty() {
        // 兜底：正文无附件部件但整段是单附件部件（disposition attachment 单部件）
        if let Some((ctype, _, _)) = has_mini_headers(body_section) {
            let part = single_part(body_section);
            if part.disposition_attachment
                || !ctype.as_deref().map_or(true, |c| c.to_ascii_lowercase().starts_with("text/"))
            {
                let head =
                    scan_part_head(&part.head_lines.iter().map(|v| v.as_slice()).collect::<Vec<_>>());
                out.push(extracted_attachment_from(&part, &head, ""));
            }
        }
    }
    out
}

fn collect_attachments(section: &[u8], prefix: &str, out: &mut Vec<ExtractedAttachment>) {
    let Some(boundary) = detect_boundary(section) else {
        return;
    };
    for (i, p) in split_multipart(section, &boundary).into_iter().enumerate() {
        let path = if prefix.is_empty() {
            format!("{}", i + 1)
        } else {
            format!("{prefix}.{}", i + 1)
        };
        if p.is_multipart() {
            collect_attachments(&p.body, &path, out);
            continue;
        }
        if p.is_attachment_like() {
            let head = scan_part_head(
                &p.head_lines.iter().map(|v| v.as_slice()).collect::<Vec<_>>(),
            );
            out.push(extracted_attachment_from(&p, &head, &path));
        }
    }
}

// ── 相关改进：RFC 3501 §5.1.3 modified UTF-7（IMAP mailbox 名）─────────
// modified base64 是 UTF-16BE 变体：`,` 代 `/`、无 padding；`&-` 转义字面 &；
// INBOX 特例永远不编码。remote_name 保留原编码（协议操作 SELECT/EXAMINE 用），
// display_name 存解码后 UTF-8（UI 展示用）。

/// modified UTF-7 解码。非法段（base64 长度 %4==1、孤立 &）原样保留。
/// 开发阶段 相关改进 宽容形态：部分服务器/代理未做 `+`→`&` modified 替换，
/// base64 段内出现 `+`（62 号）甚至 `&`（modified 62 号）——两者都按 base64
/// 字符接受（实证：QQ 邮箱「&d+1P4ZAad+U-」→「短信通知」）。
pub fn decode_modified_utf7(input: &str) -> String {
    let b = input.as_bytes();
    let n = b.len();
    let mut out = String::with_capacity(n);
    let mut i = 0;
    while i < n {
        if b[i] != b'&' {
            let ch = input[i..].chars().next().expect("非空位置必有 char");
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        let rest = &input[i + 1..];
        match rest.find('-') {
            Some(0) => {
                out.push('&'); // &- → 字面 &
                i += 2;
            }
            Some(end) => {
                let body = &rest[..end];
                // modified base64 段：字母数字 + `,`；长度 mod 4 ∈ {0,2,3}
                // 开发阶段 相关改进：宽容接受 `+`（标准 62 号，服务器漏替换）与
                // `&`（modified 62 号，段内转义残迹）。
                let valid_len = body.len() % 4 != 1;
                let alnum = body
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == ',' || c == '+' || c == '&');
                if valid_len && alnum {
                    if let Some(s) = decode_mutf7_b64(body) {
                        out.push_str(&s);
                        i += end + 2;
                        continue;
                    }
                }
                out.push('&');
                i += 1;
            }
            None => {
                out.push('&');
                i += 1;
            }
        }
    }
    out
}

/// modified base64 段 → UTF-16BE → String（含代理对重组）。
/// 开发阶段 相关改进：自写 6-bit 拼接解码（base64 crate 严格校验会拒绝非零 padding
/// 位——`InvalidLastSymbol`，而宽容解码正是本函数的使命）；`,`/`/`=63、
/// `+`/`&`=62（服务器漏替换 modified 62 号形态）。
fn decode_mutf7_b64(body: &str) -> Option<String> {
    let mut bits: u32 = 0;
    let mut nbits: u32 = 0;
    let mut bytes: Vec<u8> = Vec::with_capacity(body.len() * 6 / 8 + 1);
    for c in body.chars() {
        let v: u32 = match c {
            'A'..='Z' => c as u32 - 'A' as u32,
            'a'..='z' => c as u32 - 'a' as u32 + 26,
            '0'..='9' => c as u32 - '0' as u32 + 52,
            '+' | '&' => 62,
            ',' | '/' => 63,
            _ => return None,
        };
        bits = (bits << 6) | v;
        nbits += 6;
        if nbits >= 8 {
            nbits -= 8;
            bytes.push((bits >> nbits) as u8);
            bits &= (1 << nbits) - 1;
        }
    }
    // 余位（<8 bit）丢弃（宽容：非零 padding 位不影响已解字节）
    if bytes.len() % 2 != 0 {
        return None;
    }
    let units: Vec<u16> =
        bytes.chunks(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
    let mut s = String::new();
    let mut k = 0;
    while k < units.len() {
        let u = units[k];
        let ch = if (0xD800..0xDC00).contains(&u) {
            let lo = *units.get(k + 1)?;
            if !(0xDC00..0xE000).contains(&lo) {
                return None;
            }
            k += 2;
            char::from_u32(0x10000 + ((u as u32 - 0xD800) << 10) + (lo as u32 - 0xDC00))?
        } else {
            k += 1;
            char::from_u32(u as u32)?
        };
        s.push(ch);
    }
    Some(s)
}

/// modified UTF-7 编码（解码往返用；SELECT 仍走 remote_name 原编码，本函数
/// 主要服务测试与未来服务端命名）。INBOX 永不编码（RFC 3501 §5.1.3）。
pub fn encode_modified_utf7(input: &str) -> String {
    if input == "INBOX" {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut buf: Vec<u16> = Vec::new();
    for ch in input.chars() {
        // RFC 3501 §5.1.3：仅可打印 US-ASCII（0x20..=0x7E，除 '&'）原样输出；
        // 控制字符（含 DEL）与全部非 ASCII 必须进入 modified BASE64 段。
        if ch == '&' {
            flush_mutf7(&mut buf, &mut out);
            out.push_str("&-");
        } else if (0x20..=0x7e).contains(&(ch as u32)) {
            flush_mutf7(&mut buf, &mut out);
            out.push(ch);
        } else {
            let mut tmp = [0u16; 2];
            for u in ch.encode_utf16(&mut tmp) {
                buf.push(*u);
            }
        }
    }
    flush_mutf7(&mut buf, &mut out);
    out
}

fn flush_mutf7(buf: &mut Vec<u16>, out: &mut String) {
    if buf.is_empty() {
        return;
    }
    use base64::Engine as _;
    let bytes: Vec<u8> = buf.iter().flat_map(|u| u.to_be_bytes()).collect();
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    let no_pad: String = b64.chars().filter(|c| *c != '=').collect();
    out.push('&');
    out.push_str(&no_pad.replace('/', ","));
    out.push('-');
    buf.clear();
}

/// 是否为 modified UTF-7 编码形态（存量 display_name 读取兜底的判据）。
/// 纯 ASCII（无 &）与 INBOX → false；判据宽松无害——解码对非法段幂等原样。
/// 开发阶段 相关改进：宽容接受段内 `+`（服务器漏替换形态）与 `&`（残迹）。
pub fn looks_like_modified_utf7(s: &str) -> bool {
    if !s.contains('&') {
        return false;
    }
    let b = s.as_bytes();
    let n = b.len();
    let mut i = 0;
    let mut found = false;
    while i < n {
        if b[i] != b'&' {
            i += 1;
            continue;
        }
        if i + 1 < n && b[i + 1] == b'-' {
            found = true;
            i += 2;
            continue;
        }
        let rest = &s[i + 1..];
        match rest.find('-') {
            Some(end) if end > 0 && end % 4 != 1 => {
                let body = &rest[..end];
                if body
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == ',' || c == '+' || c == '&')
                {
                    found = true;
                    i += end + 2;
                } else {
                    return false;
                }
            }
            _ => return false,
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subject_normalization_strips_replies() {
        assert_eq!(normalize_subject("Re: Re: 会议纪要"), "会议纪要");
        assert_eq!(normalize_subject("FWD: 转发：报价"), "报价");
        assert_eq!(normalize_subject("  Hello World "), "hello world");
    }

    #[test]
    fn dangerous_ext_detected() {
        assert!(is_dangerous_attachment("invoice.exe"));
        assert!(is_dangerous_attachment("报价单.DOCM"));
        assert!(!is_dangerous_attachment("photo.jpg"));
        assert!(!is_dangerous_attachment("noext"));
    }

    #[test]
    fn risk_flags_distinct_bits() {
        assert_ne!(risk::SPOOFED_DISPLAY, risk::AUTH_RESULTS_FAIL);
        assert_eq!(risk::DANGEROUS_ATTACHMENT, 16);
    }

    // ── 反钓鱼风险位真实计算（core-cap：①显示名仿冒 ②Reply-To ③认证失败
    //    ④链接文字不一致 ⑤危险附件）────────────────────────────────────────

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    /// 干净邮件：五个位全不计（避免误报）。
    #[test]
    fn risk_clean_message_has_zero_flags() {
        let empty: Vec<String> = Vec::new();
        let flags = analyze_risk(&RiskInput {
            from_text: "Alice <alice@example.com>",
            reply_to_json: Some(r#"[{"name":"Alice","email":"alice@example.com"}]"#),
            auth_results: Some("mx.example.com; spf=pass smtp.mailfrom=alice@example.com; dkim=pass"),
            html: Some(r#"<a href="https://example.com/a">点此查看</a>"#),
            attachment_names: &empty,
        });
        assert_eq!(flags, 0, "误报: {flags:b}");
    }

    /// ① 显示名塞他人邮箱 / 显示名域名与 From 域不一致 / From 域 punycode。
    #[test]
    fn risk_spoofed_display_variants() {
        let empty: Vec<String> = Vec::new();
        let mk = |from: &str| {
            analyze_risk(&RiskInput {
                from_text: from,
                reply_to_json: None,
                auth_results: None,
                html: None,
                attachment_names: &empty,
            })
        };
        // 显示名含邮箱地址
        assert_ne!(mk("support@paypal.com <evil@secure-verify.top>") & risk::SPOOFED_DISPLAY, 0);
        // 显示名含与实际域不一致的域名
        assert_ne!(mk("paypal.com 安全中心 <notice@secure-verify.top>") & risk::SPOOFED_DISPLAY, 0);
        // 显示名域名与 From 域一致 → 不计位
        assert_eq!(mk("paypal.com <notice@paypal.com>") & risk::SPOOFED_DISPLAY, 0);
        // punycode 混淆域
        assert_ne!(mk("Apple <no-reply@xn--ppl-9ma.com>") & risk::SPOOFED_DISPLAY, 0);
        // 纯地址无显示名 → 不计位
        assert_eq!(mk("notice@secure-verify.top") & risk::SPOOFED_DISPLAY, 0);
    }

    /// ② Reply-To 域与 From 域不一致（同域/缺头不计位）。
    #[test]
    fn risk_replyto_mismatch() {
        let empty: Vec<String> = Vec::new();
        let mk = |reply: Option<&str>| {
            analyze_risk(&RiskInput {
                from_text: "Bank <service@bank.example>",
                reply_to_json: reply,
                auth_results: None,
                html: None,
                attachment_names: &empty,
            }) & risk::REPLYTO_MISMATCH
        };
        assert_ne!(mk(Some(r#"[{"name":"","email":"collect@evil.top"}]"#)), 0);
        assert_eq!(mk(Some(r#"[{"name":"","email":"help@bank.example"}]"#)), 0);
        assert_eq!(mk(None), 0);
        assert_eq!(mk(Some("[]")), 0);
    }

    /// ③ Authentication-Results：spf/dkim/dmarc 任一 fail（含 softfail）计位。
    #[test]
    fn risk_auth_results_failure() {
        let empty: Vec<String> = Vec::new();
        let mk = |ar: &str| {
            analyze_risk(&RiskInput {
                from_text: "a@example.com",
                reply_to_json: None,
                auth_results: Some(ar),
                html: None,
                attachment_names: &empty,
            }) & risk::AUTH_RESULTS_FAIL
        };
        assert_ne!(mk("mx; spf=fail smtp.mailfrom=a@example.com"), 0);
        assert_ne!(mk("mx; dkim=fail header.d=example.com"), 0);
        assert_ne!(mk("mx; dmarc=fail header.from=example.com"), 0);
        assert_ne!(mk("mx; spf=softfail"), 0);
        assert_eq!(mk("mx; spf=pass dkim=pass dmarc=pass"), 0);
        // 词形不得误命中（failed 之外的前缀语义仅 fail/softfail/permerror）
        assert_eq!(mk("mx; spf=neutral"), 0);
    }

    /// ④ 链接文字是 URL/域名且与 href 目标域不一致（同域/纯文字链接不计位）。
    #[test]
    fn risk_link_text_mismatch() {
        let empty: Vec<String> = Vec::new();
        let mk = |html: &str| {
            analyze_risk(&RiskInput {
                from_text: "a@example.com",
                reply_to_json: None,
                auth_results: None,
                html: Some(html),
                attachment_names: &empty,
            }) & risk::LINK_TEXT_MISMATCH
        };
        assert_ne!(mk(r#"<a href="https://evil.top/login">https://bank.example/login</a>"#), 0);
        assert_ne!(mk(r#"<a href="https://evil.top">bank.example</a>"#), 0);
        // 子域同注册域 → 不计位
        assert_eq!(mk(r#"<a href="https://www.bank.example/a">https://bank.example/a</a>"#), 0);
        // 链接文字非 URL → 不计位
        assert_eq!(mk(r#"<a href="https://evil.top">点击这里</a>"#), 0);
        // mailto/javascript 不参与域比较
        assert_eq!(mk(r#"<a href="mailto:a@b.c">a@b.c</a>"#), 0);
    }

    /// ⑤ 危险附件扩展名（大小写不敏感；安全扩展名不计位）。
    #[test]
    fn risk_dangerous_attachment() {
        let empty: Vec<String> = Vec::new();
        let mk = |names_v: &[String]| {
            analyze_risk(&RiskInput {
                from_text: "a@example.com",
                reply_to_json: None,
                auth_results: None,
                html: None,
                attachment_names: names_v,
            }) & risk::DANGEROUS_ATTACHMENT
        };
        assert_ne!(mk(&names(&["invoice.pdf.exe"])), 0);
        assert_ne!(mk(&names(&["REPORT.XLSM"])), 0);
        assert_eq!(mk(&names(&["invoice.pdf", "photo.png"])), 0);
    }

    /// 五信号叠加：位或全中（一次评估一封信）。
    #[test]
    fn risk_all_signals_or_together() {
        let atts = names(&["setup.js"]);
        let flags = analyze_risk(&RiskInput {
            from_text: "paypal.com <x@secure-verify.top>",
            reply_to_json: Some(r#"[{"name":"","email":"y@evil.top"}]"#),
            auth_results: Some("mx; dmarc=fail"),
            html: Some(r#"<a href="https://evil.top">https://paypal.com</a>"#),
            attachment_names: &atts,
        });
        let want = risk::SPOOFED_DISPLAY
            | risk::REPLYTO_MISMATCH
            | risk::AUTH_RESULTS_FAIL
            | risk::LINK_TEXT_MISMATCH
            | risk::DANGEROUS_ATTACHMENT;
        assert_eq!(flags, want, "实际 {flags:b} 期望 {want:b}");
    }

    /// 头部取值：折叠行展开；大小写不敏感；缺头 None。
    #[test]
    fn header_value_unfolds_and_is_case_insensitive() {
        let raw = b"From: a@b.c\r\nAuthentication-Results: mx.example.com;\r\n spf=fail; dkim=pass\r\nSubject: hi\r\n\r\nbody";
        let v = header_value(raw, "authentication-results").expect("头存在");
        assert!(v.contains("spf=fail"), "{v}");
        assert!(v.contains("dkim=pass"), "{v}");
        assert!(!v.contains("Subject"), "不得越界吞后续头: {v}");
        assert!(header_value(raw, "x-missing").is_none());
    }

    /// P1-8②：头段多实例按序返回；首个/末个各自可取（末实例 = 本地 MTA 追加）。
    #[test]
    fn header_values_returns_every_instance_in_order() {
        let raw = b"Authentication-Results: evil.example; spf=pass\r\n\
                    Subject: hi\r\n\
                    Authentication-Results: mx.qq.com;\r\n\tspf=pass dkim=pass\r\n\
                    Authentication-Results: mx.qq.com; dmarc=fail\r\n\r\nbody";
        let all = header_values(raw, "authentication-results");
        assert_eq!(all.len(), 3, "三条实例全收: {all:?}");
        assert!(all[0].contains("evil.example"));
        assert!(all[1].contains("dkim=pass"), "折叠行已拼接: {}", all[1]);
        assert!(header_value(raw, "authentication-results").unwrap().contains("evil.example"));
        let last = header_value_last(raw, "authentication-results").unwrap();
        assert!(last.contains("dmarc=fail") && !last.contains("evil"), "末实例: {last}");
        assert!(header_value_last(raw, "x-missing").is_none());
        assert!(header_values(raw, "x-missing").is_empty());
    }

    /// P1-8：authserv-id 解析（注释/CVS 版本/引号形态；无点/含 `=` → None）。
    #[test]
    fn authserv_id_parsing() {
        assert_eq!(authserv_id_of("mx.qq.com; spf=pass").as_deref(), Some("mx.qq.com"));
        assert_eq!(
            authserv_id_of("MX.QQ.COM (Postfix) 1; spf=pass").as_deref(),
            Some("mx.qq.com")
        );
        assert_eq!(authserv_id_of("\"mx.qq.com\"; spf=fail").as_deref(), Some("mx.qq.com"));
        assert_eq!(authserv_id_of("localhost; spf=fail"), None, "无点的不当地域名");
        assert_eq!(authserv_id_of("spf=pass"), None, "无 authserv-id");
        assert_eq!(authserv_id_of(""), None);
    }

    /// P1-8 主用例①：伪造首头 pass + 末头 fail → 必须置 AUTH_RESULTS_FAIL。
    #[test]
    fn spoofed_first_auth_results_pass_last_fail_sets_risk_bit() {
        let raw = b"From: paypal <notice@secure-verify.top>\r\n\
                    Authentication-Results: mx.secure-verify.top; spf=pass dkim=pass dmarc=pass\r\n\
                    Authentication-Results: mx.qq.com; spf=fail dkim=fail dmarc=fail\r\n\r\nbody";
        let domains = vec!["qq.com".to_string()];
        let trusted = trusted_auth_results(raw, &domains).expect("末实例可信");
        assert!(trusted.contains("dmarc=fail"), "{trusted}");
        let flags = analyze_risk(&RiskInput {
            from_text: "paypal <notice@secure-verify.top>",
            reply_to_json: None,
            auth_results: Some(&trusted),
            html: None,
            attachment_names: &[],
        });
        assert_ne!(flags & risk::AUTH_RESULTS_FAIL, 0, "末实例 fail 必须置位");
        // 反向对照：旧「取首个」口径会读到 pass（本用例锁定回归）
        let first = header_value(raw, "Authentication-Results").unwrap();
        assert!(!auth_results_has_failure(&first), "首实例是伪造的 pass");
    }

    /// P1-8 主用例②：只有伪造首头（authserv-id 不属本接收域）→ 不置位也不抑制。
    #[test]
    fn forged_auth_results_outside_receiver_domain_is_ignored() {
        let domains = vec!["qq.com".to_string()];
        // 伪造 fail：不得置位（头不可信）
        let forged_fail = b"Authentication-Results: evil.example; spf=fail dkim=fail dmarc=fail\r\n\r\n";
        assert_eq!(trusted_auth_results(forged_fail, &domains), None, "不可信 → 不参与判定");
        let flags = analyze_risk(&RiskInput {
            from_text: "Alice <alice@example.com>",
            reply_to_json: None,
            auth_results: trusted_auth_results(forged_fail, &domains).as_deref(),
            html: None,
            attachment_names: &[],
        });
        assert_eq!(flags & risk::AUTH_RESULTS_FAIL, 0, "伪造头不得置位");
        // 伪造 pass：同样不可信 → 拿不到值，自然也不"抑制"任何后续判定
        let forged_pass = b"Authentication-Results: evil.example; spf=pass dkim=pass dmarc=pass\r\n\r\n";
        assert_eq!(trusted_auth_results(forged_pass, &domains), None);
        // 对照：本域末实例 pass → 可参与判定且不计位
        let genuine_pass = b"Authentication-Results: mx.qq.com; spf=pass dkim=pass dmarc=pass\r\n\r\n";
        let v = trusted_auth_results(genuine_pass, &domains).expect("本域可信");
        let flags = analyze_risk(&RiskInput {
            from_text: "Alice <alice@example.com>",
            reply_to_json: None,
            auth_results: Some(&v),
            html: None,
            attachment_names: &[],
        });
        assert_eq!(flags & risk::AUTH_RESULTS_FAIL, 0, "pass 不计位");
    }

    /// 外发 MIME：identity Reply-To 生效（紧随 From），附件/正文不受影响。
    #[test]
    fn build_outgoing_injects_reply_to() {
        let built = build_outgoing(
            "Me <me@example.com>",
            Some("reply@example.com"),
            &["to@example.com".to_string()],
            &[],
            "主题",
            "正文",
            &[],
        );
        let text = String::from_utf8_lossy(&built.bytes).into_owned();
        assert!(text.contains("Reply-To: reply@example.com\r\n"), "{text}");
        let from_pos = text.find("From: ").unwrap();
        let reply_pos = text.find("Reply-To: ").unwrap();
        let subject_pos = text.find("Subject: ").unwrap();
        assert!(from_pos < reply_pos && reply_pos < subject_pos, "Reply-To 紧随 From");
        // 无 Reply-To 时不产生该头（原字节口径不变）
        let plain = build_outgoing("Me <me@example.com>", None, &["t@e.com".to_string()], &[], "s", "b", &[]);
        assert!(!String::from_utf8_lossy(&plain.bytes).contains("Reply-To:"));
    }

    #[test]
    fn sanitize_html_strips_scripts_events_and_remote_images() {
        let dirty = r#"<p onclick="evil()">你好 <b>加粗</b></p><script>alert(1)</script>\
<iframe src="https://evil.test"></iframe><img src="https://track.test/p.png" onerror="x()">\
<a href="javascript:bad()">link</a><a href="https://ok.test/a">ok</a>"#;
        let clean = sanitize_html(dirty);
        assert!(!clean.contains("<script"), "脚本剥离: {clean}");
        assert!(!clean.contains("onerror"), "事件属性剥离: {clean}");
        assert!(!clean.contains("onclick"), "事件属性剥离: {clean}");
        assert!(!clean.contains("<iframe"), "iframe 剥离: {clean}");
        // 开发阶段 开发阶段#4：img 标签保留但 src 提升 data-jurl（默认不加载；壳侧
        // jmail-img:// 代理按需放行）——任何形态的存活 src 都不得出现。
        assert!(!clean.contains("src=\"https://track.test"), "远程 src 不得保留: {clean}");
        assert!(!clean.contains(" src="), "img src 一律剥除（hoist 后残留保险层）: {clean}");
        assert!(
            clean.contains("data-jurl=\"https://track.test/p.png\""),
            "远程图片提升 data-jurl: {clean}"
        );
        assert!(!clean.contains("javascript:"), "js scheme 剥离: {clean}");
        assert!(clean.contains("<b>加粗</b>") || clean.contains("<b>"), "安全标签保留: {clean}");
        assert!(clean.contains("https://ok.test/a"), "合法链接保留: {clean}");
        assert!(clean.contains("noopener"), "link_rel 注入: {clean}");
    }

    /// 开发阶段 开发阶段#4：非远程 src（data:/cid:/相对路径）与未提升形态一律剥除，
    /// img 标签本体与 alt 保留；大小写混合 `<IMG SRC=...>` 同样提升。
    #[test]
    fn w15_img_hoist_only_remote_https_and_keeps_alt() {
        let dirty = "<div><img src=\"data:image/png;base64,AAAA\" alt=\"内联\">\
<img src=\"cid:logo001\" alt=\"内联2\">\
<img SRC='HTTPS://CDN.Mail.Test/B.PNG' alt=\"远程大写\" width=\"80\">\
<img src=\"/relative/x.png\" alt=\"相对\"></div>";
        let clean = sanitize_html(dirty);
        assert!(!clean.contains("src=\"data:"), "data: src 剥除: {clean}");
        assert!(!clean.contains("cid:"), "cid: src 剥除: {clean}");
        assert!(!clean.contains("src=\"/relative"), "相对 src 剥除: {clean}");
        assert!(
            clean.contains("data-jurl=\"HTTPS://CDN.Mail.Test/B.PNG\""),
            "大写远程同提升（值保原样）: {clean}"
        );
        assert!(clean.contains("alt=\"远程大写\""), "img alt 保留: {clean}");
        assert!(!clean.contains("onerror"), "无事件属性: {clean}");
    }

    // ── 相关改进：Deny 块预剥离（ammonia unwrap 泄漏修复）──────────────

    /// NamePool 营销邮件同构 fixture：完整 <style> CSS 块 + <script> + head。
    /// 旧实现（纯 ammonia）会把 `:root{--color…}` 等整块 CSS 泄漏为可见文本。
    #[test]
    fn r017w8_style_script_blocks_stripped_before_sanitize() {
        let dirty = "<html><head><meta name=\"Generator\"><title>Newsletter</title>\
<style type=\"text/css\">:root{--color-scheme:light dark}#outlook a{padding:0}\
body{margin:0;background:#f1f1f1}.btn{color:#fff}</style></head>\
<body><div>尊敬的会员您好</div><script>var tracking = 1;fetch('/x')</script>\
<p style=\"font-size:14px\">活动详情见内页</p></body></html>";
        let clean = sanitize_html(dirty);
        // 零 CSS/JS 文本泄漏
        assert!(!clean.contains(":root"), "CSS 变量泄漏: {clean}");
        assert!(!clean.contains("color-scheme"), "CSS 泄漏: {clean}");
        assert!(!clean.contains("#f1f1f1"), "CSS 色值泄漏: {clean}");
        assert!(!clean.contains(".btn"), "CSS 类泄漏: {clean}");
        assert!(!clean.contains("var tracking"), "JS 泄漏: {clean}");
        assert!(!clean.contains("fetch("), "JS 泄漏: {clean}");
        // head 元数据零残留
        assert!(!clean.contains("Generator"), "head 元数据泄漏: {clean}");
        assert!(!clean.contains("Newsletter"), "title 泄漏: {clean}");
        assert!(!clean.contains("<style"), "style 标签残留: {clean}");
        assert!(!clean.contains("<script"), "script 标签残留: {clean}");
        // 正文保留
        assert!(clean.contains("尊敬的会员您好"), "正文保留: {clean}");
        assert!(clean.contains("活动详情见内页"), "正文保留: {clean}");
    }

    /// MSO/Office 垃圾：条件注释内嵌 xml/DocumentProperties、o: 前缀标签。
    #[test]
    fn r017w8_mso_conditional_comments_and_office_junk_removed() {
        let dirty = "<!--[if gte mso 9]><xml><o:OfficeDocumentSettings><o:AllowPNG/></o:OfficeDocumentSettings>\
</xml><![endif]--><!--[if !mso]><!--><table><tr><td>正文内容</td></tr></table><!--<![endif]-->\
<p><o:p>&nbsp;</o:p>正常段落</p>";
        let clean = sanitize_html(dirty);
        assert!(!clean.contains("OfficeDocument"), "OfficeDocumentSettings 泄漏: {clean}");
        assert!(!clean.contains("AllowPNG"), "Office 设置泄漏: {clean}");
        assert!(!clean.contains("<xml"), "xml 标签泄漏: {clean}");
        assert!(!clean.contains("if gte mso"), "条件注释泄漏: {clean}");
        assert!(clean.contains("正文内容"), "正文保留: {clean}");
        assert!(clean.contains("正常段落"), "正文保留: {clean}");
    }

    /// 标签边界：`<styles>`（非 style 标签）不得触发块删除；大小写混排
    /// `<STYLE>`、无闭合 `<style>`（延伸 EOF）各形态处理正确。
    #[test]
    fn r017w8_strip_tag_boundaries_and_case() {
        // <styles> 不是 <style>：其文本内容保留
        let s1 = strip_denied_blocks("<styles>保留文本</styles>正文");
        assert!(s1.contains("保留文本"), "{s1}");
        assert!(s1.contains("正文"), "{s1}");
        // 大写 <STYLE> 同样剥离
        let s2 = strip_denied_blocks("<STYLE>css{}</STYLE><b>ok</b>");
        assert!(!s2.contains("css"), "{s2}");
        assert!(s2.contains("<b>ok</b>"), "{s2}");
        // 未闭合 style → 延伸 EOF 丢弃（HTML5 raw-text 语义）
        let s3 = strip_denied_blocks("<p>前文</p><style>.x{}</p>尾巴");
        assert!(s3.contains("前文"), "{s3}");
        assert!(!s3.contains("尾巴"), "{s3}");
        // 未闭合注释 → 延伸 EOF 丢弃
        let s4 = strip_denied_blocks("<p>可见</p><!-- 截断注释");
        assert!(s4.contains("可见"), "{s4}");
        assert_eq!(s4, "<p>可见</p>", "{s4}");
    }

    // ── 相关改进 返工：html→text 提取路径前置剥离（纯文本视图零 CSS）──

    /// 验收方 复测同构 fixture：仅 text/html 部件 + `<style>` 块邮件 →
    /// text_from_body_section（html→text 提取路径）产出零 CSS、正文保留。
    #[test]
    fn r021w9_html_to_text_extraction_strips_style_blocks() {
        let html_only = "--B\r\nContent-Type: text/html; charset=\"utf-8\"\r\n\r\n\
<html><head><style type=\"text/css\">:root{--color-scheme:light dark}\
body{margin:0;background:#f1f1f1}.btn{color:#fff}</style></head>\
<body><div>NamePool 同构营销正文</div></body></html>\r\n--B--\r\n";
        let text = text_from_body_section(html_only.as_bytes());
        assert!(!text.contains(":root"), "CSS 变量泄漏进纯文本: {text}");
        assert!(!text.contains("color-scheme"), "CSS 泄漏: {text}");
        assert!(!text.contains("#f1f1f1"), "CSS 色值泄漏: {text}");
        assert!(!text.contains(".btn"), "CSS 类名泄漏: {text}");
        assert!(!text.contains("<style"), "style 标签残留: {text}");
        assert!(!text.contains("light dark"), "CSS 内容泄漏: {text}");
        assert!(text.contains("NamePool 同构营销正文"), "正文保留: {text}");
        // 单部件（带 mini 头）text/html 同路径
        let single = "Content-Type: text/html; charset=utf-8\r\n\r\n\
<style>.x{color:red}</style><p>单部件正文</p>";
        let t2 = text_from_body_section(single.as_bytes());
        assert!(!t2.contains(".x{"), "单部件 CSS 泄漏: {t2}");
        assert!(!t2.contains("color:red"), "单部件 CSS 内容泄漏: {t2}");
        assert!(t2.contains("单部件正文"), "单部件正文保留: {t2}");
        // 纯文本邮件不受影响（幂等不变形）
        assert_eq!(text_from_body_section("普通纯文本邮件".as_bytes()), "普通纯文本邮件");
    }

    /// html_from_body_section（净化 HTML 路径源头）不受影响：原样返回 HTML 原文，
    /// style 块的零泄漏由读取路径 sanitize（r017w8 用例锁定）+ 提取路径
    /// （上一用例）双侧保证。
    #[test]
    fn r021w9_html_body_section_path_unchanged() {
        let section = b"Content-Type: text/html; charset=utf-8\r\n\r\n<style>.y{}</style><p>hi</p>";
        let h = html_from_body_section(section).expect("html part");
        assert!(h.contains("<style>"), "html 路径原文返回契约变化: {h}");
        assert!(h.contains("<p>hi</p>"), "{h}");
    }

    // ── 开发阶段 相关改进：投影层存量自愈（has_denied_blocks + project_plain_text）──

    /// 存量脏行形态 A（残留 `<style>` 标签的旧提取值）→ 检测命中 + 清洗后
    /// 零 CSS、正文保留；正常纯文本检测不命中、投影直通零变形。
    /// （形态 B = 无标签纯 CSS 文本——开发阶段 旧 html_to_text「剥标签留子文本」产物，
    /// 检测特征以真实库快照 SQL 实证为准，见 历史设计记录 §相关改进。）
    #[test]
    fn r007w10_projection_heal_stale_css_body() {
        // 形态 A：带 <style> 标签的存量 body_text
        let stale_tagged = "<style>:root{--color-scheme:light dark}.btn{color:#fff}</style>\
                            <p>NamePool 同构营销正文 尊敬的会员您好</p>";
        assert!(has_denied_blocks(stale_tagged), "形态 A 必须命中检测");
        let healed = project_plain_text(stale_tagged);
        assert!(!healed.contains(":root"), "CSS 泄漏: {healed}");
        assert!(!healed.contains("--color-scheme"), "CSS 变量泄漏: {healed}");
        assert!(healed.contains("NamePool 同构营销正文"), "正文保留: {healed}");
        // 大小写混排 + 无闭合块仍命中
        assert!(has_denied_blocks("<STYLE>x{}</STYLE>ok"), "大小写不敏感");
        assert!(has_denied_blocks("<script>var a=1;"), "无闭合 script 命中");
        // 正常纯文本：检测零命中 + 投影直通（幂等零变形）
        let plain = "普通纯文本邮件 正文第二行";
        assert!(!has_denied_blocks(plain), "纯文本不得误报");
        assert_eq!(project_plain_text(plain), plain, "纯文本直通");
        // 含 <b> 行内标签的文本（非块特征）：不触发自愈（由 sanitize/净化路径管）
        let inline = "含标签 <b>加粗</b> 文本";
        assert!(!has_denied_blocks(inline), "行内标签不误报");
    }

    // ── 相关改进：附件元数据提取 ─────────────────────────────────────

    /// NamePool/DelFiles 同构嵌套 fixture（mixed〔alternative(plain+html) + apk〕）：
    /// part 号 = IMAP 权威编号（2 = apk），filename/size/cid/inline 逐项断言。
    #[test]
    fn r018w8_extract_attachments_nested_multipart_imap_part_paths() {
        use base64::Engine as _;
        let b64 = |s: &str| base64::engine::general_purpose::STANDARD.encode(s.as_bytes());
        let apk_bytes = b"PK\x03\x04 fake apk bytes here".to_vec();
        let section = format!(
            "This is a multi-part message in MIME format.\r\n\
             --BOUND1\r\n\
             Content-Type: multipart/alternative; boundary=\"BOUND2\"\r\n\
             \r\n\
             --BOUND2\r\n\
             Content-Type: text/plain; charset=\"utf-8\"\r\n\
             Content-Transfer-Encoding: base64\r\n\
             \r\n\
             {0}\r\n\
             --BOUND2\r\n\
             Content-Type: text/html; charset=\"utf-8\"\r\n\
             Content-Transfer-Encoding: base64\r\n\
             \r\n\
             {1}\r\n\
             --BOUND2--\r\n\
             --BOUND1\r\n\
             Content-Type: application/octet-stream; name=\"DelFilesV1.0.20251104-release.apk\"\r\n\
             Content-Transfer-Encoding: base64\r\n\
             Content-Disposition: attachment; filename=\"DelFilesV1.0.20251104-release.apk\"\r\n\
             Content-ID: <apk-cid-77>\r\n\
             \r\n\
             {2}\r\n\
             --BOUND1--\r\n",
            b64("正文文字"),
            b64("<p>正文 HTML</p>"),
            b64(&apk_bytes.iter().map(|b| *b as char).collect::<String>())
        );
        let atts = extract_attachments(section.as_bytes());
        assert_eq!(atts.len(), 1, "只 apk 是附件: {atts:?}");
        let a = &atts[0];
        assert_eq!(a.part_path, "2", "IMAP 部件编号（mixed 的第 2 子部件）: {a:?}");
        assert_eq!(a.filename, "DelFilesV1.0.20251104-release.apk", "{a:?}");
        assert_eq!(a.mime_type, "application/octet-stream", "{a:?}");
        assert_eq!(a.size as usize, apk_bytes.len(), "size = 解码后字节: {a:?}");
        assert_eq!(a.content_id.as_deref(), Some("apk-cid-77"), "{a:?}");
        assert!(!a.is_inline, "attachment 处置非 inline: {a:?}");
        // 与 detect_has_attachments 一致（相关改进 同源口径）
        assert!(detect_has_attachments(section.as_bytes()));
    }

    /// RFC 2231 扩展 filename（中文附件名）与 RFC 2047 encoded-word 解码。
    #[test]
    fn r018w8_extract_attachment_filename_decoding() {
        use base64::Engine as _;
        let b64 = |s: &str| base64::engine::general_purpose::STANDARD.encode(s.as_bytes());
        // ① RFC 2231：filename*=utf-8''%E5%90%88%E5%90%8C.pdf（"合同.pdf"）
        let sec2231 = format!(
            "--B\r\nContent-Type: application/pdf\r\nContent-Transfer-Encoding: base64\r\n\
             Content-Disposition: attachment; filename*=utf-8''%E5%90%88%E5%90%8C.pdf\r\n\r\n{0}\r\n--B--\r\n",
            b64("%PDF-1.7 test")
        );
        let a1 = extract_attachments(sec2231.as_bytes());
        assert_eq!(a1.len(), 1);
        assert_eq!(a1[0].filename, "合同.pdf", "RFC2231 解码: {:?}", a1[0].filename);
        assert_eq!(a1[0].part_path, "1");
        // ② RFC 2047：filename="=?utf-8?B?...?="
        let b64name = base64::engine::general_purpose::STANDARD.encode("报价单.xlsx".as_bytes());
        let sec2047 = format!(
            "--B\r\nContent-Type: application/vnd.openxmlformats-officedocument.spreadsheetml.sheet\r\n\
             Content-Transfer-Encoding: base64\r\n\
             Content-Disposition: attachment; filename=\"=?utf-8?B?{b64name}?=\"\r\n\r\n{0}\r\n--B--\r\n",
            b64("xlsx-bytes")
        );
        let a2 = extract_attachments(sec2047.as_bytes());
        assert_eq!(a2.len(), 1);
        assert_eq!(a2[0].filename, "报价单.xlsx", "RFC2047 解码: {:?}", a2[0].filename);
        // ③ 纯文本/HTML 邮件零附件
        assert!(extract_attachments(b"plain text only").is_empty());
        let alt = format!(
            "--B\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n{0}\r\n--B\r\n\
             Content-Type: text/html; charset=utf-8\r\n\r\n{1}\r\n--B--\r\n",
            b64("正文"),
            b64("<p>正文</p>")
        );
        assert!(extract_attachments(alt.as_bytes()).is_empty(), "alternative 无附件");
        // ④ inline 处置（cid 内嵌图）→ is_inline=true
        let inline_sec = format!(
            "--B\r\nContent-Type: text/plain\r\n\r\n{0}\r\n--B\r\n\
             Content-Type: image/png; name=\"logo.png\"\r\n\
             Content-Transfer-Encoding: base64\r\n\
             Content-Disposition: inline; filename=\"logo.png\"\r\n\
             Content-ID: <logo-cid>\r\n\r\n{1}\r\n--B--\r\n",
            b64("body"),
            b64("PNGDATA")
        );
        let a3 = extract_attachments(inline_sec.as_bytes());
        assert_eq!(a3.len(), 1, "{a3:?}");
        assert!(a3[0].is_inline, "inline 处置: {a3:?}");
        assert_eq!(a3[0].content_id.as_deref(), Some("logo-cid"));
        assert_eq!(a3[0].filename, "logo.png");
    }

    /// 单部件附件邮件（整段即附件部件，disposition attachment）→ part_path=""。
    #[test]
    fn r018w8_extract_single_part_attachment_empty_path() {
        use base64::Engine as _;
        let b64 = base64::engine::general_purpose::STANDARD.encode("raw-zip-data");
        let sec = format!(
            "Content-Type: application/zip; name=\"backup.zip\"\r\n\
             Content-Transfer-Encoding: base64\r\n\
             Content-Disposition: attachment; filename=\"backup.zip\"\r\n\
             \r\n{b64}\r\n"
        );
        let atts = extract_attachments(sec.as_bytes());
        assert_eq!(atts.len(), 1, "{atts:?}");
        assert_eq!(atts[0].part_path, "", "顶层单部件 → BODY[TEXT] 兜底路径");
        assert_eq!(atts[0].filename, "backup.zip");
        assert_eq!(atts[0].size, "raw-zip-data".len() as i64);
    }

    #[test]
    fn sanitize_html_keeps_plain_tags() {
        assert_eq!(sanitize_html("<p>纯文本</p>"), "<p>纯文本</p>");
    }

    // ── 相关改进④：内联 style 安全子集白名单 ─────────────────────────
    #[test]
    fn r100w32_style_whitelist_keeps_colors() {
        let dirty =
            "<p style=\"color:#dc2626;font-weight:700;text-align:center\">红色加粗</p>";
        let clean = sanitize_html(dirty);
        assert!(clean.contains("color: #dc2626"), "颜色声明保留: {clean}");
        assert!(clean.contains("font-weight: 700"), "字重声明保留: {clean}");
        assert!(clean.contains("text-align: center"), "对齐声明保留: {clean}");
        assert!(clean.contains("红色加粗"), "正文保留");
    }

    #[test]
    fn r100w32_style_whitelist_drops_unsafe_and_unlisted() {
        // 位置/URL/事件类声明丢弃；白名单外属性（onclick）丢弃
        let dirty = "<p style=\"position:fixed;left:0;background:url(javascript:alert(1));color:blue\" onclick=\"alert(1)\">x</p>";
        let clean = sanitize_html(dirty);
        assert!(!clean.contains("position"), "position 丢弃: {clean}");
        assert!(!clean.contains("left:"), "白名单外 left 丢弃: {clean}");
        assert!(!clean.to_ascii_lowercase().contains("url("), "url() 载荷丢弃: {clean}");
        assert!(!clean.to_ascii_lowercase().contains("javascript"), "javascript 载荷丢弃: {clean}");
        assert!(!clean.contains("onclick"), "事件属性仍拒: {clean}");
        assert!(clean.contains("color: blue"), "合法颜色声明保留: {clean}");
    }

    #[test]
    fn r100w32_style_all_denied_removes_attr() {
        // 全部声明非法 → style 属性整体移除（不残留空 style）
        let dirty = "<p style=\"position:fixed\">x</p>";
        let clean = sanitize_html(dirty);
        assert!(!clean.contains("style"), "纯危险声明 → style 属性移除: {clean}");
    }

    #[test]
    fn r103w35_font_tag_color_whitelist() {
        // 相关改进④：<font color=red> 传统颜色载体不再被剥（标签+属性白名单）
        let clean = sanitize_html("<p><font color=\"red\">font 标签红字</font> <font color=\"#c0392b\" face=\"Arial\" size=\"4\">hex 红字</font></p>");
        assert!(clean.contains("<font"), "font 标签保留: {clean}");
        assert!(clean.contains("color=\"red\""), "命名色保留: {clean}");
        assert!(clean.contains("color=\"#c0392b\""), "hex 色保留: {clean}");
        assert!(clean.contains("face=\"Arial\""), "face 保留: {clean}");
        assert!(clean.contains("size=\"4\""), "size 保留: {clean}");
        assert!(clean.contains("font 标签红字"), "正文保留");
    }

    #[test]
    fn r103w35_font_attr_drops_dangerous_values() {
        // 属性值字符集校验：color 夹带 URL/表达式形态、未知属性 → 属性剥除；正文保留
        let clean = sanitize_html(
            "<font color=\"url(javascript:alert(1))\" face=\"<script>\" onmouseover=\"alert(1)\" size=\"abc;x\">x</font>",
        );
        assert!(!clean.to_ascii_lowercase().contains("javascript"), "危险 color 值剥除: {clean}");
        assert!(!clean.contains("onmouseover"), "白名单外属性仍拒: {clean}");
        assert!(!clean.contains("<script"), "script 形态 face 值剥除: {clean}");
        assert!(!clean.contains("size="), "非法 size 值剥除: {clean}");
        assert!(clean.contains("x"), "正文保留: {clean}");
        // 合法 red 邻件不受牵连
        let clean2 = sanitize_html("<font color=\"red\">ok</font>");
        assert!(clean2.contains("color=\"red\""), "合法值不受危险值分支影响: {clean2}");
    }

    // ── 开发阶段 净化缺口修复：font 元素 style 声明级净化 + rgb 大小写不敏感 ─────

    /// 开发阶段 缺口1回归：`<font style="color: #e74c3c">`（真实 QQ 邮件红字载体）
    /// 此前被 font 分支先返回整属性剥除；修复后 font 元素 style 走
    /// sanitize_style_value 声明级净化——合法色值保留。
    #[test]
    fn w35_font_style_attr_keeps_safe_color() {
        let clean = sanitize_html("<p><font style=\"color: #e74c3c\">x</font></p>");
        assert!(clean.contains("<font"), "font 标签保留: {clean}");
        assert!(
            clean.contains("style=\"color: #e74c3c\""),
            "font style 合法色值保留: {clean}"
        );
        assert!(clean.contains("x"), "正文保留: {clean}");
    }

    /// 开发阶段 缺口1安全面：font 元素 style 的危险/白名单外声明仍移除——
    /// 纯危险声明整属性移除（不残留空 style）；混合声明走声明级过滤
    /// （危险丢弃、合法保留），语义与全局 style 净化一致只严不松。
    #[test]
    fn w35_font_style_attr_drops_unsafe_decls() {
        let clean = sanitize_html("<font style=\"position:fixed\">x</font>");
        assert!(!clean.contains("style"), "font 纯危险声明 → style 移除: {clean}");
        assert!(clean.contains("x"), "正文保留: {clean}");
        let mixed = sanitize_html("<font style=\"position:fixed;color:red\">y</font>");
        assert!(!mixed.contains("position"), "危险声明丢弃: {mixed}");
        assert!(mixed.contains("color: red"), "合法声明保留: {mixed}");
    }

    /// 开发阶段 缺口2回归：rgb()/rgba() 前缀判断与字符校验大小写不敏感
    /// （`RGB(255,0,0)` 此前落不进 rgb 分支、命名色分支因括号失败 → 被剥）。
    #[test]
    fn w35_font_color_rgb_case_insensitive() {
        let clean = sanitize_html("<font color=\"RGB(255,0,0)\">大写红</font>");
        assert!(
            clean.contains("color=\"RGB(255,0,0)\""),
            "大写 rgb 形态保留（值原样）: {clean}"
        );
        let rgba = sanitize_html("<font color=\"RGBA( 1 , 2 , 3 , 50% )\">大写含空格</font>");
        assert!(
            rgba.contains("color=\"RGBA( 1 , 2 , 3 , 50% )\""),
            "大写 rgba + 空格保留: {rgba}"
        );
        // 小写形态既有行为不回退
        let lower = sanitize_html("<font color=\"rgb(255,0,0)\">小写红</font>");
        assert!(lower.contains("color=\"rgb(255,0,0)\""), "小写 rgb 保留: {lower}");
    }

    /// 开发阶段 缺口2安全面：大写 `URL(javascript:…)` 危险 color 值仍剥
    /// （大小写改动只放宽 rgb 前缀识别，不放宽危险值判断）；rgb 大写放行
    /// 不放宽字符集——超集载荷仍整属性移除。
    #[test]
    fn w35_font_color_uppercase_dangerous_value_still_dropped() {
        let clean = sanitize_html("<font color=\"URL(javascript:alert(1))\">x</font>");
        assert!(
            !clean.to_ascii_lowercase().contains("javascript"),
            "大写危险值剥除: {clean}"
        );
        assert!(!clean.contains("color="), "非法值整属性移除: {clean}");
        assert!(clean.contains("x"), "正文保留: {clean}");
        let bad = sanitize_html("<font color=\"RGB(255,0,0);behavior:url(#x)\">y</font>");
        assert!(!bad.contains("color="), "rgb 前缀命中但超字符集的载荷仍剥: {bad}");
    }

    #[test]
    fn html_body_section_parse() {
        let html = "<html><body><p>富文本 <b>正文</b></p></body></html>".as_bytes();
        assert_eq!(html_from_body_section(html).as_deref(), Some("<html><body><p>富文本 <b>正文</b></p></body></html>"), "裸 HTML 包头解析");
        // 真实 BODY[TEXT] 形态：multipart 段自带子 MIME 头（IMAP 语义），第一遍直接解析
        let multipart = "Content-Type: multipart/alternative; boundary=\"bound\"\r\n\r\n\
--bound\r\nContent-Type: text/plain\r\n\r\ntext part\r\n\
--bound\r\nContent-Type: text/html\r\n\r\n<p>html part</p>\r\n--bound--\r\n".as_bytes();
        assert_eq!(html_from_body_section(multipart).as_deref(), Some("<p>html part</p>"));
        let plain = b"just plain text no html";
        assert!(html_from_body_section(plain).is_none(), "纯文本无 HTML part → None");
    }
}

// ── 开发阶段：MIME 解析/编码（mail-parser 底座 + 简单信构造）───────────────────

/// RFC2047 B 编码（UTF-8 主题等头部；ASCII 原样直出）。
pub fn encode_rfc2047_b(value: &str) -> String {
    if value.is_ascii() {
        return value.to_string();
    }
    use base64::Engine as _;
    let b64 = base64::engine::general_purpose::STANDARD.encode(value.as_bytes());
    format!("=?utf-8?B?{b64}?=")
}

/// 构造好的简单 MIME（字节 + Message-ID 回传）。
pub struct BuiltMime {
    pub bytes: Vec<u8>,
    pub message_id: String,
}

/// 构造简单 text/plain 邮件（UTF-8 正文 base64 传输编码；开发阶段 发送口径）。
pub fn build_simple_mime(
    from: &str,
    to: &[String],
    cc: &[String],
    subject: &str,
    text_body: &str,
) -> BuiltMime {
    let date = rfc2822_date_now();
    let msg_id = format!("<{}.jmail@local>", ulid::Ulid::new().to_string());
    let mut out = String::new();
    out.push_str(&format!("From: {from}\r\n"));
    if !to.is_empty() {
        out.push_str(&format!("To: {}\r\n", to.join(", ")));
    }
    if !cc.is_empty() {
        out.push_str(&format!("Cc: {}\r\n", cc.join(", ")));
    }
    out.push_str(&format!("Subject: {}\r\n", encode_rfc2047_b(subject)));
    out.push_str(&format!("Date: {date}\r\n"));
    out.push_str(&format!("Message-ID: {msg_id}\r\n"));
    out.push_str("MIME-Version: 1.0\r\n");
    out.push_str("Content-Type: text/plain; charset=utf-8\r\n");
    out.push_str("Content-Transfer-Encoding: base64\r\n\r\n");
    out.push_str(&b64_76(text_body.as_bytes()));
    out.push_str("\r\n");
    BuiltMime { bytes: out.into_bytes(), message_id: msg_id }
}

/// base64 标准编码 + 每 76 字符 CRLF 折行（RFC 2045 §2.1 行长约束）。
pub fn b64_76(data: &[u8]) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD
        .encode(data)
        .chars()
        .collect::<Vec<_>>()
        .chunks(76)
        .map(|c| c.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("\r\n")
}

/// 外发附件（相关改进）：文件名 / MIME 类型 / 解码后原始字节。
#[derive(Debug, Clone, PartialEq)]
pub struct OutAttachment {
    pub filename: String,
    pub mime_type: String,
    pub bytes: Vec<u8>,
}

/// 构造 multipart/mixed 邮件（相关改进 附件发送）：
/// part 1 = text/plain 正文（原口径 base64 UTF-8）；其后每个附件一个
/// base64 part（Content-Disposition: attachment；文件名 RFC 2047 B 编码，
/// 非 ASCII 名收件方可正确还原；MIME 空缺回落 application/octet-stream）。
/// attachments 为空 → 直接复用 build_simple_mime（无附件原字节口径不变）。
pub fn build_mime_with_attachments(
    from: &str,
    to: &[String],
    cc: &[String],
    subject: &str,
    text_body: &str,
    attachments: &[OutAttachment],
) -> BuiltMime {
    if attachments.is_empty() {
        return build_simple_mime(from, to, cc, subject, text_body);
    }
    let date = rfc2822_date_now();
    let msg_id = format!("<{}.jmail@local>", ulid::Ulid::new().to_string());
    let boundary = format!("----jmail-{}", ulid::Ulid::new().to_string());
    let mut out = String::new();
    out.push_str(&format!("From: {from}\r\n"));
    if !to.is_empty() {
        out.push_str(&format!("To: {}\r\n", to.join(", ")));
    }
    if !cc.is_empty() {
        out.push_str(&format!("Cc: {}\r\n", cc.join(", ")));
    }
    out.push_str(&format!("Subject: {}\r\n", encode_rfc2047_b(subject)));
    out.push_str(&format!("Date: {date}\r\n"));
    out.push_str(&format!("Message-ID: {msg_id}\r\n"));
    out.push_str("MIME-Version: 1.0\r\n");
    out.push_str(&format!(
        "Content-Type: multipart/mixed; boundary=\"{boundary}\"\r\n\r\n"
    ));
    // part 1：正文
    out.push_str(&format!("--{boundary}\r\n"));
    out.push_str("Content-Type: text/plain; charset=utf-8\r\n");
    out.push_str("Content-Transfer-Encoding: base64\r\n\r\n");
    out.push_str(&b64_76(text_body.as_bytes()));
    out.push_str("\r\n");
    // 附件 parts
    for a in attachments {
        let mime = if a.mime_type.trim().is_empty() {
            "application/octet-stream"
        } else {
            a.mime_type.trim()
        };
        let fname = encode_rfc2047_b(&a.filename);
        out.push_str(&format!("--{boundary}\r\n"));
        out.push_str(&format!("Content-Type: {mime}; name=\"{fname}\"\r\n"));
        out.push_str("Content-Transfer-Encoding: base64\r\n");
        out.push_str(&format!(
            "Content-Disposition: attachment; filename=\"{fname}\"\r\n\r\n"
        ));
        out.push_str(&b64_76(&a.bytes));
        out.push_str("\r\n");
    }
    out.push_str(&format!("--{boundary}--\r\n"));
    BuiltMime { bytes: out.into_bytes(), message_id: msg_id }
}

/// 外发 MIME 构造（identity 口径：From 展示名 + Reply-To + 附件）。
///
/// 与 `build_simple_mime` / `build_mime_with_attachments` 同字节口径，仅在
/// `reply_to` 非空时于 `From:` 之后插入 `Reply-To:` 头（RFC 5322 §3.6.2 推荐序，
/// 收件方回信走该地址）。既有两函数签名不变（壳侧/测试调用点零改动）。
pub fn build_outgoing(
    from_header: &str,
    reply_to: Option<&str>,
    to: &[String],
    cc: &[String],
    subject: &str,
    text_body: &str,
    attachments: &[OutAttachment],
) -> BuiltMime {
    let built = build_mime_with_attachments(from_header, to, cc, subject, text_body, attachments);
    let Some(rt) = reply_to.map(str::trim).filter(|s| !s.is_empty()) else {
        return built;
    };
    let text = String::from_utf8_lossy(&built.bytes).into_owned();
    // 在首个头行（From: …）之后插入 Reply-To（找不到 From 则退化为前置）
    let mut out = String::with_capacity(text.len() + rt.len() + 16);
    let mut injected = false;
    for (i, line) in text.split_inclusive("\r\n").enumerate() {
        out.push_str(line);
        if !injected && i == 0 && line.to_ascii_lowercase().starts_with("from:") {
            out.push_str(&format!("Reply-To: {rt}\r\n"));
            injected = true;
        }
    }
    if !injected {
        out.insert_str(0, &format!("Reply-To: {rt}\r\n"));
    }
    BuiltMime { bytes: out.into_bytes(), message_id: built.message_id }
}

/// 文本 → HTML 转义（相关改进：签名/兜底文本拼进 text/html 部件时防止破坏标记）。
pub fn escape_html_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\n' => out.push_str("<br>"),
            _ => out.push(c),
        }
    }
    out
}

/// multipart/alternative 部件块（part1 text/plain 兜底 + part2 text/html）。
///
/// 块首即 `Content-Type: multipart/alternative` 头行——**无附件**时它直接跟在
/// 顶层信封头之后（= 顶层 body）；**有附件**时它是 multipart/mixed 的第一个
/// part（RFC 2046 §5.1.3 嵌套惯例：mixed(alternative(text,html), attachment…)），
/// 故同一块可在两处复用、字节口径一致。
fn alternative_block(alt_boundary: &str, text_body: &str, html_body: &str) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "Content-Type: multipart/alternative; boundary=\"{alt_boundary}\"\r\n\r\n"
    ));
    out.push_str(&format!("--{alt_boundary}\r\n"));
    out.push_str("Content-Type: text/plain; charset=utf-8\r\n");
    out.push_str("Content-Transfer-Encoding: base64\r\n\r\n");
    out.push_str(&b64_76(text_body.as_bytes()));
    out.push_str("\r\n");
    out.push_str(&format!("--{alt_boundary}\r\n"));
    out.push_str("Content-Type: text/html; charset=utf-8\r\n");
    out.push_str("Content-Transfer-Encoding: base64\r\n\r\n");
    out.push_str(&b64_76(html_body.as_bytes()));
    out.push_str("\r\n");
    out.push_str(&format!("--{alt_boundary}--\r\n"));
    out
}

/// 外发 MIME 构造（HTML 撰写，相关改进）。
///
/// `html_body` 为 `Some` 且非空白 → **multipart/alternative** 双形态：
/// `text/plain` 用 `text_body`（不支持 HTML 的客户端兜底），`text/html` 用
/// `html_body`；有附件时外层再套一层 `multipart/mixed`（附件不漏）。
/// `html_body` 为 `None`/空白 → 完全退化为 [`build_outgoing`]（纯文本发送
/// 字节口径零回归，既有调用点与测试不受影响）。
#[allow(clippy::too_many_arguments)]
pub fn build_outgoing_html(
    from_header: &str,
    reply_to: Option<&str>,
    to: &[String],
    cc: &[String],
    subject: &str,
    text_body: &str,
    html_body: Option<&str>,
    attachments: &[OutAttachment],
) -> BuiltMime {
    // 纯文本路径：空白 html 视同未提供（不留空 text/html 部件）
    let html = match html_body.map(str::trim).filter(|s| !s.is_empty()) {
        Some(h) => h.to_string(),
        None => {
            return build_outgoing(from_header, reply_to, to, cc, subject, text_body, attachments)
        }
    };
    let date = rfc2822_date_now();
    let msg_id = format!("<{}.jmail@local>", ulid::Ulid::new().to_string());
    let alt_boundary = format!("----jmail-alt-{}", ulid::Ulid::new().to_string());
    let mut out = String::new();
    out.push_str(&format!("From: {from_header}\r\n"));
    if let Some(rt) = reply_to.map(str::trim).filter(|s| !s.is_empty()) {
        out.push_str(&format!("Reply-To: {rt}\r\n"));
    }
    if !to.is_empty() {
        out.push_str(&format!("To: {}\r\n", to.join(", ")));
    }
    if !cc.is_empty() {
        out.push_str(&format!("Cc: {}\r\n", cc.join(", ")));
    }
    out.push_str(&format!("Subject: {}\r\n", encode_rfc2047_b(subject)));
    out.push_str(&format!("Date: {date}\r\n"));
    out.push_str(&format!("Message-ID: {msg_id}\r\n"));
    out.push_str("MIME-Version: 1.0\r\n");
    let alt = alternative_block(&alt_boundary, text_body, &html);
    if attachments.is_empty() {
        // 顶层即 alternative
        out.push_str(&alt);
    } else {
        let mix = format!("----jmail-{}", ulid::Ulid::new().to_string());
        out.push_str(&format!(
            "Content-Type: multipart/mixed; boundary=\"{mix}\"\r\n\r\n"
        ));
        out.push_str(&format!("--{mix}\r\n"));
        out.push_str(&alt);
        for a in attachments {
            let mime = if a.mime_type.trim().is_empty() {
                "application/octet-stream"
            } else {
                a.mime_type.trim()
            };
            let fname = encode_rfc2047_b(&a.filename);
            out.push_str(&format!("--{mix}\r\n"));
            out.push_str(&format!("Content-Type: {mime}; name=\"{fname}\"\r\n"));
            out.push_str("Content-Transfer-Encoding: base64\r\n");
            out.push_str(&format!(
                "Content-Disposition: attachment; filename=\"{fname}\"\r\n\r\n"
            ));
            out.push_str(&b64_76(&a.bytes));
            out.push_str("\r\n");
        }
        out.push_str(&format!("--{mix}--\r\n"));
    }
    BuiltMime { bytes: out.into_bytes(), message_id: msg_id }
}

/// 解析完整 raw MIME 的首个 text/plain 正文。
pub fn parse_text_body(raw_mime: &[u8]) -> Option<String> {
    let msg = mail_parser::MessageParser::default().parse(raw_mime)?;
    let t = msg.body_text(0)?;
    Some(t.into_owned())
}

/// RFC 2822 当日时间（Date 头；本地 UTC）。
pub fn rfc2822_date_now() -> String {
    // 轻量实现：epoch ms → UTC 分量（避免引第三方时间格式库）
    let now_ms = jmail_model::now_epoch_ms();
    let secs = (now_ms / 1000) as i64;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (h, m, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // civil_from_days（Howard Hinnant 算法）
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if mo <= 2 { y + 1 } else { y };
    const WD: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MON: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let wd = WD[days.rem_euclid(7) as usize];
    let mon = MON[(mo - 1).clamp(0, 11) as usize];
    format!("{wd}, {d:02} {mon} {y} {h:02}:{m:02}:{s:02} +0000")
}

#[cfg(test)]
mod mime_tests {
    use super::*;

    #[test]
    fn rfc2047_encodes_cjk_subject() {
        let enc = encode_rfc2047_b("会议纪要");
        assert!(enc.starts_with("=?utf-8?B?"));
        // ASCII 不编码
        assert_eq!(encode_rfc2047_b("hello"), "hello");
    }

    #[test]
    fn simple_mime_roundtrip_via_parser() {
        let built = build_simple_mime(
            "me@local.test",
            &["to@x.test".to_string()],
            &[],
            "中文主题 hello",
            "正文内容 line1\r\nline2",
        );
        let mime = built.bytes;
        let text = String::from_utf8(mime.clone()).unwrap();
        assert!(text.contains("From: me@local.test"));
        assert!(text.contains("To: to@x.test"));
        assert!(text.contains("=?utf-8?B?"));
        assert!(text.contains(&format!("Message-ID: {}", built.message_id)));
        // 解析回读
        let parsed = parse_text_body(&mime).expect("mail-parser 解析");
        assert!(parsed.contains("line1") && parsed.contains("line2"), "parsed: {parsed}");
    }

    #[test]
    fn body_section_parse_fallback() {
        let got = text_from_body_section(b"plain body only");
        assert_eq!(got, "plain body only");
        let with_headers = "Content-Type: text/plain; charset=utf-8\r\n\r\n带 头 的 正文".as_bytes();
        assert_eq!(text_from_body_section(with_headers), "带 头 的 正文");
    }

    // ── 相关改进（验收方 截图真实结构 fixture）────────────────────────────

    #[test]
    fn r006_decode_rfc2047_b_q_and_multi_segment() {
        use base64::Engine as _;
        let b64 = |s: &str| base64::engine::general_purpose::STANDARD.encode(s.as_bytes());
        // 多段 encoded-word 相邻空白折叠（RFC 2047 §6.2）
        let raw = format!("=?utf-8?B?{0}?= =?utf-8?B?{1}?=", b64("会议纪要"), b64("与订单确认"));
        assert_eq!(decode_rfc2047(&raw), "会议纪要与订单确认");
        // 折行形态（CRLF+WSP 分隔的两段）
        let folded = format!("=?utf-8?B?{0}?=\r\n =?utf-8?B?{1}?=", b64("订单"), b64("通知"));
        assert_eq!(decode_rfc2047(&folded), "订单通知");
        // Q 编码：_ = 空格、=XX 十六进制（"你" UTF-8 = E4 BD A0）
        assert_eq!(decode_rfc2047("=?utf-8?Q?=E4=BD=A0=E5=A5=BD_a?="), "你好 a");
        assert_eq!(decode_rfc2047("=?utf-8?q?a_b?="), "a b");
        // gb18030 charset B 编码
        let (enc, _, _) = encoding_rs::GB18030.encode("迪");
        let g = base64::engine::general_purpose::STANDARD.encode(enc.as_ref());
        assert_eq!(decode_rfc2047(&format!("=?gb18030?B?{g}?=")), "迪");
        // 混排：普通前缀 + encoded-word + 普通后缀
        let mixed = format!("Fwd: =?utf-8?B?{0}?= (urgent)", b64("报价"));
        assert_eq!(decode_rfc2047(&mixed), "Fwd: 报价 (urgent)");
        // 无 encoded-word → 原样
        assert_eq!(decode_rfc2047("纯文本 already"), "纯文本 already");
        assert!(has_encoded_words("=?utf-8?B?SGVsbG8=?="));
        assert!(!has_encoded_words("hello world"));
    }

    #[test]
    fn r006_gb18030_multipart_base64_section() {
        // 验收方 截图真实结构：boundary NextPart_62ED1830_124192C8_3B325958 +
        // text/plain & text/html（charset="gb18030"，CTE base64）
        use base64::Engine as _;
        let gb = |s: &str| -> String {
            let (cow, _, _) = encoding_rs::GB18030.encode(s);
            base64::engine::general_purpose::STANDARD.encode(cow.as_ref())
        };
        let plain_body = "尊敬的客户：您的验证码是482913，请勿泄露。\r\n第二行 GB18030 内容";
        let html_body = "<html><body><p>尊敬的客户：<b>验证码 482913</b></p></body></html>";
        let section = format!(
            "--NextPart_62ED1830_124192C8_3B325958\r\n\
             Content-Type: text/plain; charset=\"gb18030\"\r\n\
             Content-Transfer-Encoding: base64\r\n\
             \r\n\
             {0}\r\n\
             --NextPart_62ED1830_124192C8_3B325958\r\n\
             Content-Type: text/html; charset=\"gb18030\"\r\n\
             Content-Transfer-Encoding: base64\r\n\
             \r\n\
             {1}\r\n\
             --NextPart_62ED1830_124192C8_3B325958--\r\n",
            gb(plain_body),
            gb(html_body)
        );
        let bytes = section.as_bytes();
        let got_text = text_from_body_section(bytes);
        assert_eq!(got_text, plain_body, "multipart 展平 + gb18030 + base64 解码");
        let got_html = html_from_body_section(bytes).expect("html part 必须解析出");
        assert!(got_html.contains("验证码 482913") && got_html.starts_with("<html>"), "{got_html}");
        // 存量兜底探测
        assert!(looks_like_mime_body(&section));
        assert!(!looks_like_mime_body(plain_body));
    }

    #[test]
    fn r006_single_part_gb18030_base64_with_mini_headers() {
        use base64::Engine as _;
        let (cow, _, _) = encoding_rs::GB18030.encode("单部件 GB18030 正文");
        let b64 = base64::engine::general_purpose::STANDARD.encode(cow.as_ref());
        let section = format!(
            "Content-Type: text/plain; charset=\"gb18030\"\r\n\
             Content-Transfer-Encoding: base64\r\n\
             \r\n\
             {b64}\r\n"
        );
        assert_eq!(text_from_body_section(section.as_bytes()), "单部件 GB18030 正文");
    }

    #[test]
    fn r006_quoted_printable_section() {
        let section = "Content-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\n=E4=BD=A0=E5=A5=BD=\r\n world".as_bytes();
        assert_eq!(text_from_body_section(section), "你好 world");
    }

    #[test]
    fn r006_plain_ascii_and_utf8_regression_no_degradation() {
        // 纯 ASCII 简单邮件回归：不劣化
        assert_eq!(text_from_body_section(b"hello plain"), "hello plain");
        assert_eq!(html_from_body_section(b"hello plain"), None);
        // UTF-8 裸中文（无头）保持
        assert_eq!(text_from_body_section("裸中文正文".as_bytes()), "裸中文正文");
        // 已解码入库的正文不做二次变形
        let decoded = "已解码中文正文";
        assert_eq!(text_from_body_section(decoded.as_bytes()), decoded);
    }

    // ── base64-body-rc：单部件 BODY[TEXT] 不带顶层 MIME 头 → 外层头上下文解码 ──

    #[test]
    fn base64_body_rc_uid627_single_part_with_outer_headers() {
        // 证据样本 uid627.eml 的外层头 + 原文 base64 体（48 字符 → 35 字节正文）
        let outer = b"Return-Path: <sender@example.test>\r\n\
From: <sender@example.test>\r\n\
To: sender@example.test\r\n\
Subject: self-send\r\n\
MIME-Version: 1.0\r\n\
Content-Type: text/plain; charset=utf-8\r\n\
Content-Transfer-Encoding: base64\r\n\r\n";
        let body = b"d29ya2VyNiBzZWxmLXNlbmQgdmVyaWZpY2F0aW9uIGJvZHk=";
        assert_eq!(
            text_from_body_section_with_headers(body, outer),
            "worker6 self-send verification body"
        );
        // 现状（不带外层头）保持 base64 原文：修复只在带外层头入口生效，不做猜 base64。
        assert_eq!(
            text_from_body_section(body),
            "d29ya2VyNiBzZWxmLXNlbmQgdmVyaWZpY2F0aW9uIGJvZHk="
        );
        assert!(html_from_body_section_with_headers(body, outer).is_none());
    }

    #[test]
    fn base64_body_rc_uid626_long_utf8_with_quoted_charset() {
        // 证据样本 uid626.eml 形态：单部件 text/plain; charset="utf-8" + base64 折行体
        let text = format!(
            "Jmail 每日简报 2026-12-16（周三）\r\n\r\n{}",
            "今日摘要行内容测试……\r\n".repeat(350)
        );
        let body = b64_76(text.as_bytes());
        let outer = b"Delivered-To: x\r\n\
Content-Type: text/plain; charset=\"utf-8\"\r\n\
MIME-Version: 1.0\r\n\
Content-Transfer-Encoding: base64\r\n\
From: GZ Mail API <sender@example.test>\r\n\r\n";
        let got = text_from_body_section_with_headers(body.as_bytes(), outer);
        assert!(got.starts_with("Jmail 每日简报 2026-12-16（周三）"), "{got}");
        assert!(got.contains("今日摘要行内容测试"), "多行折行 base64 解码");
        assert!(!got.contains("5pel"), "不得残留 base64 源文");
    }

    #[test]
    fn base64_body_rc_qp_single_part_with_outer_headers() {
        let outer = b"Content-Type: text/plain; charset=utf-8\r\n\
Content-Transfer-Encoding: quoted-printable\r\n\r\n";
        let body = b"=E4=BD=A0=E5=A5=BD=\r\n world";
        assert_eq!(text_from_body_section_with_headers(body, outer), "你好 world");
    }

    #[test]
    fn base64_body_rc_gb18030_single_part_with_outer_headers() {
        use base64::Engine as _;
        let (cow, _, _) = encoding_rs::GB18030.encode("单部件 GB18030 正文");
        let body = base64::engine::general_purpose::STANDARD.encode(cow.as_ref());
        let outer = b"Content-Type: text/plain; charset=GB18030\r\n\
Content-Transfer-Encoding: base64\r\n\r\n";
        assert_eq!(
            text_from_body_section_with_headers(body.as_bytes(), outer),
            "单部件 GB18030 正文"
        );
    }

    #[test]
    fn base64_body_rc_case_and_folded_outer_headers() {
        use base64::Engine as _;
        let body = base64::engine::general_purpose::STANDARD.encode("折行头与大小写".as_bytes());
        let outer = b"content-type: text/plain;\r\n\tcharset=\"utf-8\"\r\n\
content-transfer-encoding: BASE64\r\n\r\n";
        assert_eq!(
            text_from_body_section_with_headers(body.as_bytes(), outer),
            "折行头与大小写"
        );
    }

    #[test]
    fn base64_body_rc_missing_outer_headers_keeps_legacy_behavior() {
        use base64::Engine as _;
        let raw = base64::engine::general_purpose::STANDARD.encode("普通正文".as_bytes());
        // 外层头缺失 → 与现状完全一致（原样返回，不猜 base64）
        assert_eq!(text_from_body_section_with_headers(raw.as_bytes(), b""), raw);
        // 外层头存在但没有 MIME 头（如只有 From/Subject）→ 同样原样
        let non_mime = b"From: a@example.test\r\nSubject: hi\r\n\r\n";
        assert_eq!(text_from_body_section_with_headers(raw.as_bytes(), non_mime), raw);
    }

    #[test]
    fn base64_body_rc_no_base64_guessing_on_8bit_body() {
        use base64::Engine as _;
        let raw = base64::engine::general_purpose::STANDARD.encode("看起来像 base64 的普通正文".as_bytes());
        // 外层 CTE=8bit：不得按 base64 猜测解码（即便整段是合法 base64 字母表）
        let outer = b"Content-Type: text/plain; charset=utf-8\r\n\
Content-Transfer-Encoding: 8bit\r\n\r\n";
        assert_eq!(
            text_from_body_section_with_headers(raw.as_bytes(), outer),
            raw
        );
    }

    #[test]
    fn base64_body_rc_html_single_part_with_outer_headers() {
        let html = "<html><body><p>外层头 HTML 正文</p></body></html>";
        let body = b64_76(html.as_bytes());
        let outer = b"Content-Type: text/html; charset=\"utf-8\"\r\n\
Content-Transfer-Encoding: base64\r\n\r\n";
        assert_eq!(
            html_from_body_section_with_headers(body.as_bytes(), outer).as_deref(),
            Some(html)
        );
        assert!(text_from_body_section_with_headers(body.as_bytes(), outer).contains("外层头 HTML 正文"));
        // 外层明确 text/plain → 不产出 HTML（即便内容看起来像 HTML）
        let plain_outer = b"Content-Type: text/plain; charset=utf-8\r\n\
Content-Transfer-Encoding: base64\r\n\r\n";
        assert!(html_from_body_section_with_headers(body.as_bytes(), plain_outer).is_none());
    }

    #[test]
    fn base64_body_rc_multipart_not_regressed() {
        use base64::Engine as _;
        let b64 = |s: &str| base64::engine::general_purpose::STANDARD.encode(s.as_bytes());
        let outer = b"Content-Type: multipart/alternative; boundary=\"b1\"\r\n\r\n";
        let section = format!(
            "--b1\r\nContent-Type: text/plain; charset=utf-8\r\n\
Content-Transfer-Encoding: base64\r\n\r\n{0}\r\n\
--b1\r\nContent-Type: text/html; charset=utf-8\r\n\
Content-Transfer-Encoding: base64\r\n\r\n{1}\r\n--b1--\r\n",
            b64("multipart 纯文本部件"),
            b64("<p>multipart HTML 部件</p>")
        );
        // multipart 仍走既有逐 part 展平，与外层头无关
        assert_eq!(
            text_from_body_section_with_headers(section.as_bytes(), outer),
            text_from_body_section(section.as_bytes())
        );
        assert_eq!(text_from_body_section_with_headers(section.as_bytes(), outer), "multipart 纯文本部件");
        assert_eq!(
            html_from_body_section_with_headers(section.as_bytes(), outer).as_deref(),
            Some("<p>multipart HTML 部件</p>")
        );
        // 段内自带 mini 头：mini 头优先，外层 8bit 不得覆盖
        let outer_8bit = b"Content-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: 8bit\r\n\r\n";
        let mini = format!(
            "Content-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: base64\r\n\r\n{}\r\n",
            b64("mini 头优先")
        );
        assert_eq!(
            text_from_body_section_with_headers(mini.as_bytes(), outer_8bit),
            "mini 头优先"
        );
    }

    #[test]
    fn base64_body_rc_legacy_candidate_guard() {
        use base64::Engine as _;
        let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
        // 证据样本 uid627 的 base64 体（48 字符）→ 候选
        assert!(looks_like_base64_body_text(
            "d29ya2VyNiBzZWxmLXNlbmQgdmVyaWZpY2F0aW9uIGJvZHk="
        ));
        // 旧门（要求解码含空白）曾漏掉：纯中文单行正文（无任何空白字符）→ 仍是候选
        let cn = b64("这是一封旧邮件正文，升级前已写成base64".as_bytes());
        assert!(
            !String::from_utf8(base64::engine::general_purpose::STANDARD.decode(&cn).unwrap())
                .unwrap()
                .chars()
                .any(|c| c.is_whitespace()),
            "夹具必须是无空白中文正文"
        );
        assert!(looks_like_base64_body_text(&cn), "无空白中文 base64 必须进候选");
        // 旧门（要求解码合法 UTF-8）曾漏掉：GBK/GB18030 中文正文 → 仍是候选
        let (gbk, _, _) = encoding_rs::GB18030.encode("这是一封GBK编码的旧邮件正文");
        assert!(looks_like_base64_body_text(&b64(gbk.as_ref())), "GBK base64 必须进候选");
        // 普通正文不命中
        assert!(!looks_like_base64_body_text("这是一封普通中文邮件正文，不是 base64。"));
        assert!(!looks_like_base64_body_text("hello plain body text"));
        // 形状合法但解码为二进制 → 仍进候选；是否改写由远端外层头 CTE 决定（不猜）
        assert!(looks_like_base64_body_text("AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8="));
        // 过短 → 不命中
        assert!(!looks_like_base64_body_text("SGVsbG8="));
        // 带非 base64 字符（冒号/汉字）→ 不命中
        assert!(!looks_like_base64_body_text("Subject: SGVsbG8gd29ybGQgdGhpcyBpcyBhIHRlc3Q="));
    }

    /// 相关改进（项目负责人 0.8.17 现场）：启动离线解码只收高置信 UTF-8 正文。
    #[test]
    fn legacy_base64_body_offline_decode_lb_shapes() {
        use base64::Engine as _;
        let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
        // 项目负责人 现场 ②（INBOX UID 627 自寄件，48 字符、单行）：`d29ya2VyNiBzZWxm...`
        let selfsend = "d29ya2VyNiBzZWxmLXNlbmQgdmVyaWZpY2F0aW9uIGJvZHk=";
        assert_eq!(
            decode_legacy_base64_body_text(selfsend).as_deref(),
            Some("worker6 self-send verification body")
        );
        // 项目负责人 现场 ①（INBOX UID 626，长中文简报 base64，76 列 CRLF 折行，无 BOM/尾随）
        let mut raw = String::new();
        for i in 0..40 {
            raw.push_str(&format!("【每日简报 {i}】会话数 51 个，计费口径合计 7,407 tokens。\n"));
        }
        let one = b64(raw.as_bytes());
        let wrapped: String = one
            .as_bytes()
            .chunks(76)
            .map(|c| std::str::from_utf8(c).unwrap())
            .collect::<Vec<_>>()
            .join("\r\n");
        let got = decode_legacy_base64_body_text(&wrapped).expect("长中文 CRLF 折行 base64 必须可离线解码");
        assert_eq!(got, raw);
        // GBK 字节（非法 UTF-8）→ 不本地解码，留给远端 CTE 核验路径
        let (gbk, _, _) = encoding_rs::GB18030.encode("这是一封GBK编码的旧邮件正文");
        assert_eq!(decode_legacy_base64_body_text(&b64(gbk.as_ref())), None);
        // 二进制（含控制字节）→ 不本地解码
        assert_eq!(
            decode_legacy_base64_body_text("AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8="),
            None
        );
        // 普通正文 → None
        assert_eq!(decode_legacy_base64_body_text("这不是 base64 正文"), None);
    }

    #[test]
    fn rfc2822_date_shape() {
        let d = rfc2822_date_now();
        assert!(d.contains("+0000"));
        assert_eq!(d.split(' ').count(), 6, "weekday day month year time tz: {d}");
        // 月名为英文三字母缩写（RFC 2822）
        let mon = d.split(' ').nth(2).unwrap();
        assert_eq!(mon.len(), 3);
        assert!(mon.chars().all(|c| c.is_ascii_alphabetic()), "{d}");
    }

    // ── 开发阶段（相关改进 返工）：存量二次解析 + 探测增强 ────────────────────

    /// ① 验收方 截图同构 fixture：base64 utf-8 multipart/alternative（boundary 含
    /// 下划线数字）→ 存量二次解析（开发阶段 reparse 口径）。
    #[test]
    fn r006w6_yg_isomorphic_fixture_legacy_reparse() {
        use base64::Engine as _;
        let b64 = |s: &str| -> String {
            let b = base64::engine::general_purpose::STANDARD.encode(s.as_bytes());
            // 模拟真实 76 列折行
            b.as_bytes()
                .chunks(76)
                .map(|c| String::from_utf8_lossy(c).into_owned())
                .collect::<Vec<_>>()
                .join("\r\n")
        };
        let plain_body = "尊敬的用户您好，这是一封测试邮件。\r\n第二行正文内容。";
        let html_body = "<html><body><p>尊敬的用户您好，<b>测试正文</b></p></body></html>";
        // 存量形态：完整 TEXT 段源文（multipart + base64 裸块）
        let section = format!(
            "--NextPart_62ED1830_124192C8_3B325958\r\n\
             Content-Type: text/plain; charset=\"utf-8\"\r\n\
             Content-Transfer-Encoding: base64\r\n\
             \r\n\
             {0}\r\n\
             --NextPart_62ED1830_124192C8_3B325958\r\n\
             Content-Type: text/html; charset=\"utf-8\"\r\n\
             Content-Transfer-Encoding: base64\r\n\
             \r\n\
             {1}\r\n\
             --NextPart_62ED1830_124192C8_3B325958--\r\n",
            b64(plain_body),
            b64(html_body)
        );
        assert!(looks_like_mime_body(&section), "存量源文必须被探测");
        let rp = reparse_legacy_body(&section);
        assert!(rp.text.contains("第二行正文内容"), "text: {}", rp.text);
        assert!(!rp.text.contains("NextPart"), "boundary 不得残留: {}", rp.text);
        assert!(!rp.text.contains("Content-Transfer-Encoding"), "CTE 头不得残留");
        assert!(rp.html.as_deref().is_some_and(|h| h.contains("测试正文")), "html part 提取");
        // 剥头形态（开发阶段 存量可能入库了完整 RFC822）
        let full = format!(
            "Received: from mx.qq.com (IDENT unknown)\r\n\
             \tby smtp.local with ESMTP\r\n\
             From: =?utf-8?B?{0}?= <info8@example.test>\r\n\
             Subject: =?utf-8?B?{1}?=\r\n\
             MIME-Version: 1.0\r\n\
             Content-Type: multipart/alternative; boundary=\"NextPart_62ED1830_124192C8_3B325958\"\r\n\
             \r\n\
             {section}",
            base64::engine::general_purpose::STANDARD.encode("腾讯团队".as_bytes()),
            base64::engine::general_purpose::STANDARD.encode("测试主题".as_bytes()),
        );
        assert!(looks_like_mime_body(&full), "完整 RFC822 形态必须被探测（开发阶段 漏检修复）");
        let rp2 = reparse_legacy_body(&full);
        assert!(rp2.text.contains("第二行正文内容"), "剥外层头后展平: {}", rp2.text);
        assert!(!rp2.text.contains("boundary="), "外层头不得残留: {}", rp2.text);
    }

    /// ② gb18030 变体存量二次解析（QP 编码形态）。
    #[test]
    fn r006w6_gb18030_qp_variant_reparse() {
        let (cow, _, _) = encoding_rs::GB18030.encode("验证码 882301，五分钟内有效。");
        let mut qp = String::new();
        for b in cow.as_ref() {
            if b.is_ascii_alphanumeric() || *b == b' ' {
                qp.push(*b as char);
            } else {
                qp.push_str(&format!("={b:02X}"));
            }
        }
        let section = format!(
            "--Bmix_001\r\n\
             Content-Type: text/plain; charset=\"gb18030\"\r\n\
             Content-Transfer-Encoding: quoted-printable\r\n\
             \r\n\
             {qp}\r\n\
             --Bmix_001--\r\n"
        );
        assert!(looks_like_mime_body(&section));
        let rp = reparse_legacy_body(&section);
        assert!(rp.text.contains("验证码 882301"), "gb18030 QP 解码: {}", rp.text);
        assert!(!rp.text.contains("=B"), "QP 转义不得残留: {}", rp.text);
    }

    /// ③ 纯文本无 MIME 头邮件不误伤（幂等恒等）。
    #[test]
    fn r006w6_plain_text_not_damaged() {
        let plain = "你好，这是一封普通文本邮件。\r\n没有 MIME 结构，只有两行正文。";
        assert!(!looks_like_mime_body(plain), "纯文本不得误判");
        let rp = reparse_legacy_body(plain);
        assert_eq!(rp.text, plain, "纯文本零变形");
        assert_eq!(rp.html, None);
        // 常见正文形态回归：含空行分段、含冒号行、含 URL
        let chatty = "会议纪要\r\n\r\n时间：周五 14:00\r\n链接：https://example.test/meet\r\n";
        assert!(!looks_like_mime_body(chatty), "普通分段正文不得误判");
        // 正文尾部空白剥离是 开发阶段 既有口径（trim），内容本体零变形
        assert_eq!(reparse_legacy_body(chatty).text, chatty.trim_end());
        // 引用「Content-Transfer-Encoding」字样但无 Content-Type 头 → 不误判
        let quoted_cte = "有人问我 Content-Transfer-Encoding: base64 是什么\r\n我说是一种传输编码";
        assert!(!looks_like_mime_body(quoted_cte), "CTE 字样无 Content-Type 并存 → 不误判");
        // 已解析入库的正文幂等
        let decoded = "已解析入库的中文正文，无任何 MIME 特征。";
        assert_eq!(reparse_legacy_body(decoded).text, decoded);
    }

    /// ④ snippet 链路无 boundary 断言：折叠源文 snippet（开发阶段 存量形态）经投影
    /// 兜底从已解析正文重截取（真实链路：snippet 折叠串无法直接解析——空格折叠
    /// 破坏了 MIME 结构，必须以 body_text 解析产物为源，见 DAO repair_legacy_snippets）。
    #[test]
    fn r006w6_snippet_from_reparsed_body_no_boundary() {
        use base64::Engine as _;
        let b64 = |s: &str| base64::engine::general_purpose::STANDARD.encode(s.as_bytes());
        let plain = "列表摘要必须来自解析后的正文，绝不出现 boundary 源文片段。";
        let section = format!(
            "--Np_99\r\nContent-Type: text/plain; charset=\"utf-8\"\r\n\
             Content-Transfer-Encoding: base64\r\n\r\n{0}\r\n--Np_99--\r\n",
            b64(plain)
        );
        // 模拟存量：snippet = derive_snippet(源文)（折叠单行，含 boundary）
        let legacy_snippet: String = section.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(legacy_snippet.contains("Np_99"), "存量 snippet 确含源文（复现）");
        assert!(looks_like_mime_body(&legacy_snippet), "折叠源文 snippet 必须被探测");
        // 真实兜底链路（message_record_from）：body_text 先解析 → 干净 → 作为 snippet 源
        let parsed_body = reparse_legacy_body(&section).text;
        assert!(!looks_like_mime_body(&parsed_body), "正文已解析干净");
        let repaired = if looks_like_mime_body(&legacy_snippet) && !looks_like_mime_body(&parsed_body) {
            parsed_body.split_whitespace().collect::<Vec<_>>().join(" ")
        } else {
            legacy_snippet.clone()
        };
        assert!(!repaired.contains("Np_99"), "修复后 snippet 无 boundary: {repaired}");
        assert!(!repaired.contains("Content-Type"), "修复后 snippet 无 MIME 头: {repaired}");
        assert!(repaired.contains("列表摘要"), "修复后 snippet 为正文: {repaired}");
        // fallback 为空且只有折叠串本身时（thread 场景）：DAO 层回原文恢复，
        // 不对折叠串做原地解析（原地解析产物仍是源文 → 保持原样不伪造干净）
        let standalone = reparse_legacy_body(&legacy_snippet).text;
        let _ = standalone; // 仅锁行为存在性；真实恢复在 repair_legacy_snippets
    }

    // ── 开发阶段（相关改进）：modified UTF-7 ─────────────────────────────────

    /// 验收方 截图同款真实样例：&UXZO1mWHTvZZOQ- → 「其他文件夹」（QQ 邮箱）。
    #[test]
    fn r014_decode_yg_samples() {
        assert_eq!(decode_modified_utf7("&UXZO1mWHTvZZOQ-"), "其他文件夹");
        // &- 转义：字面 &（&B- 段非法长度 → 原样保留）
        assert_eq!(decode_modified_utf7("A&B-Test"), "A&B-Test");
        assert_eq!(decode_modified_utf7("&-"), "&");
        assert_eq!(decode_modified_utf7("&AQA-"), "Ā"); // U+0100（UTF-16BE 0x0100）
        // 纯 ASCII 不变
        assert_eq!(decode_modified_utf7("INBOX"), "INBOX");
        assert_eq!(decode_modified_utf7("Sent Messages"), "Sent Messages");
        assert_eq!(decode_modified_utf7("AT&T Mail"), "AT&T Mail"); // 孤立 & 原样
        // 非法段（长度 %4==1）原样保留
        assert_eq!(decode_modified_utf7("X&ABCDE-Y"), "X&ABCDE-Y");
    }

    /// 解码-重编码往返一致（保证 SELECT 用 remote_name 原编码仍成功）。
    #[test]
    fn r014_roundtrip() {
        for name in [
            "&UXZO1mWHTvZZOQ-", // 其他文件夹（验收方 截图）
            "&AQA-",            // U+0100
            "Sent Messages",
            "INBOX",
            "[Gmail]/所有邮件",
            "草稿箱",
            "😀emoji 文件夹", // 代理对（U+1F600）
        ] {
            let decoded = decode_modified_utf7(name);
            let re = encode_modified_utf7(&decoded);
            assert_eq!(decode_modified_utf7(&re), decoded, "roundtrip decode: {name} -> {re}");
        }
        // 已编码名直接重编码（先解码回 UTF-8）→ 与原编码逐字节一致
        assert_eq!(encode_modified_utf7("其他文件夹"), "&UXZO1mWHTvZZOQ-");
        assert_eq!(encode_modified_utf7("INBOX"), "INBOX");
        assert_eq!(encode_modified_utf7("A&B"), "A&-B");
        // 编码形态探测
        assert!(looks_like_modified_utf7("&UXZO1mWHTvZZOQ-"));
        assert!(looks_like_modified_utf7("Mixed&ABA-Folder"));
        assert!(!looks_like_modified_utf7("INBOX"));
        assert!(!looks_like_modified_utf7("Sent Messages"));
        assert!(!looks_like_modified_utf7("AT&T Mail"));
    }

    // ── 开发阶段（相关改进）：宽容形态解码矩阵 ─────────────────────────────

    /// 验收方 开发阶段 复测同款（快照库 id=9 实证 remote_name 段）：`+` 未做 modified
    /// 替换的服务器形态。「d+1P4ZAad+U」base64 → UTF-16BE 77ED 4FE1 901A 77E5
    /// → 「短信通知」。修复前 alnum 校验拒收 `+` → 整段原样回显（乱码根因）。
    #[test]
    fn r062_decode_plus_literal_form() {
        assert_eq!(decode_modified_utf7("&d+1P4ZAad+U-"), "短信通知");
        // 嵌套路径段（快照库真实形态：父夹/子夹各一段）
        assert_eq!(
            decode_modified_utf7("&UXZO1mWHTvZZOQ-/&d+1P4ZAad+U-"),
            "其他文件夹/短信通知"
        );
    }

    /// `&` 归一为 62 号（modified 段内残迹）与多连续块、混合形态。
    #[test]
    fn r062_decode_amp_and_multi_block() {
        // `&` 宽容当 62 号：段内 &（&…- 块在首个 - 截断，段内可含 & 残迹）。
        // A(000000) &(111110) B(000001) → 0x03E0（ࠠ）→ 段外 C 原样。
        assert_eq!(decode_modified_utf7("&A&B-C"), "\u{3E0}C");
        // 多连续 base16 块（中文 + 中文 + 中文 → 三个独立 &…- 块，块间 ASCII 交错）
        let mixed = format!(
            "{}x{}y{}",
            encode_modified_utf7("通"),
            encode_modified_utf7("知"),
            encode_modified_utf7("栏"),
        );
        assert_eq!(decode_modified_utf7(&mixed), "通x知y栏");
        // 混合：ASCII 与编码段交错
        assert_eq!(decode_modified_utf7("a&AQA-b&AQA-c"), "aĀbĀc");
    }

    /// 中文 / emoji / 混合全解码断言（含代理对重组）+ 宽容不破坏非法回退。
    #[test]
    fn r062_decode_matrix() {
        // 中文长名（多 UTF-16 码元单块）
        assert_eq!(
            decode_modified_utf7(&encode_modified_utf7("已发送邮件备份箱")),
            "已发送邮件备份箱"
        );
        // emoji 代理对（U+1F600 → D83D DE00 两单元单块）
        assert_eq!(decode_modified_utf7(&encode_modified_utf7("😀收件")), "😀收件");
        // 中英混合
        assert_eq!(
            decode_modified_utf7(&format!("INBOX/{}", encode_modified_utf7("待办事项"))),
            "INBOX/待办事项"
        );
        // 宽容不吞非法：长度 %4==1 仍原样保留；孤立 & 仍原样
        assert_eq!(decode_modified_utf7("X&ABCDE-Y"), "X&ABCDE-Y");
        assert_eq!(decode_modified_utf7("AT&T Mail"), "AT&T Mail");
        // base64 解码必败（含非法字符）→ 原样回退
        assert_eq!(decode_modified_utf7("&A*A-"), "&A*A-");
    }

    // ── 相关改进（文件夹映射缺陷）：mUTF-7 编解码完整性 ────────────────

    /// 空段 / & 转义 / - 终止 / 非 ASCII / 代理对 / 控制字符的完整双向矩阵。
    #[test]
    fn r004_mutf7_completeness() {
        // 空输入与空段
        assert_eq!(decode_modified_utf7(""), "");
        assert_eq!(encode_modified_utf7(""), "");
        assert_eq!(decode_modified_utf7("&-"), "&");
        assert_eq!(decode_modified_utf7("&--"), "&-");
        assert_eq!(decode_modified_utf7("a&-b"), "a&b");
        assert_eq!(encode_modified_utf7("a&b"), "a&-b");
        // `-` 终止：相邻编码段与 ASCII 交错
        assert_eq!(decode_modified_utf7("&AQA-&AQA-"), "ĀĀ");
        assert_eq!(decode_modified_utf7("&AQA-x&AQA-"), "ĀxĀ");
        // 非 ASCII（BMP）
        assert_eq!(encode_modified_utf7("通"), "&kBo-");
        assert_eq!(encode_modified_utf7("a通b"), "a&kBo-b");
        assert_eq!(decode_modified_utf7("a&kBo-b"), "a通b");
        // 代理对（U+1F600 → D83D DE00 → UTF-16BE base64 2D3eAA，无 padding）
        assert_eq!(encode_modified_utf7("😀"), "&2D3eAA-");
        assert_eq!(decode_modified_utf7("&2D3eAA-"), "😀");
        // 不成对高代理（D800）→ 非法段原样保留，不 panic
        assert_eq!(decode_modified_utf7("&2AA-"), "&2AA-");
        assert_eq!(decode_modified_utf7("&2D3e-"), "&2D3e-");
        // 控制字符（不可打印 ASCII）按 RFC 3501 必须编码，不得裸输出
        assert_eq!(encode_modified_utf7("\u{0001}"), "&AAE-");
        assert_eq!(decode_modified_utf7("&AAE-"), "\u{0001}");
        assert_eq!(encode_modified_utf7("a\u{0001}b"), "a&AAE-b");
        // 可打印 ASCII（空格/波浪号）原样保留
        assert_eq!(encode_modified_utf7("Sent Messages~1"), "Sent Messages~1");
        // 全量往返：ASCII/中文/emoji/控制字符/字面 &/空段混合
        for name in [
            "INBOX",
            "INBOX.报表",
            "Sent Messages",
            "A&B",
            "&-literal",
            "通x知y栏",
            "😀收件",
            "emoji😀文件夹",
            "a\u{0001}b",
            "草稿箱",
            "",
        ] {
            let enc = encode_modified_utf7(name);
            let dec = decode_modified_utf7(&enc);
            assert_eq!(dec, name, "mUTF-7 roundtrip: {name:?} -> {enc:?} -> {dec:?}");
            // 二次往返幂等
            assert_eq!(decode_modified_utf7(&encode_modified_utf7(&dec)), name);
        }
        // INBOX 前缀不因特殊规则被改写（仅精确 INBOX 不编码，而 ASCII 本就不变）
        assert_eq!(encode_modified_utf7("INBOX.报表"), "INBOX.&YqWIaA-");
    }

    // ── 开发阶段（相关改进 真实库实证）：嵌套 multipart 递归展平 + 附件检测 ────

    /// 验收方 真实库同构形态（探针实证）：外层 multipart/mixed〔嵌套
    /// multipart/alternative(text/plain base64 + text/html base64) +
    /// application/octet-stream(base64 二进制)〕。开发阶段 一层拆分对此形态走
    /// 「拼全部部件」兜底 → reparse 输出仍判源文 → 迁移 0 行 + 幂等锁死
    /// （真实库 12 封全跳过的直接根因）。开发阶段 递归展平必须产出纯正文。
    #[test]
    fn r007w7_nested_multipart_recursively_flattens() {
        use base64::Engine as _;
        let b64 = |s: &str| -> String {
            let b = base64::engine::general_purpose::STANDARD.encode(s.as_bytes());
            b.as_bytes()
                .chunks(76)
                .map(|c| String::from_utf8_lossy(c).into_owned())
                .collect::<Vec<_>>()
                .join("\r\n")
        };
        let plain = "这是嵌套正文第一段。";
        let html = "<html><body><p>嵌套 HTML 正文</p></body></html>";
        // 附件：模拟 APK 二进制（含非 UTF-8 字节）
        let apk_bytes: Vec<u8> = (0u16..512).map(|i| (i % 251) as u8).collect();
        let apk_b64 = base64::engine::general_purpose::STANDARD.encode(&apk_bytes)
            .as_bytes()
            .chunks(76)
            .map(|c| String::from_utf8_lossy(c).into_owned())
            .collect::<Vec<_>>()
            .join("\r\n");
        let outer = "----=_NextPart_5955CE41_09E08858_64390959";
        let inner = "----=_NextPart_5955CE41_09E08858_29AD9901";
        let section = format!(
            "--{outer}\r\n\
             Content-Type: multipart/alternative;\r\n\
              \tboundary=\"{inner}\"\r\n\
             \r\n\
             --{inner}\r\n\
             Content-Type: text/plain; charset=\"utf-8\"\r\n\
             Content-Transfer-Encoding: base64\r\n\
             \r\n\
             {0}\r\n\
             --{inner}\r\n\
             Content-Type: text/html; charset=\"utf-8\"\r\n\
             Content-Transfer-Encoding: base64\r\n\
             \r\n\
             {1}\r\n\
             --{inner}--\r\n\
             --{outer}\r\n\
             Content-Type: application/octet-stream; name=\"app.apk\"\r\n\
             Content-Disposition: attachment; filename=\"app.apk\"\r\n\
             Content-Transfer-Encoding: base64\r\n\
             \r\n\
             {2}\r\n\
             --{outer}--\r\n",
            b64(plain),
            b64(html),
            apk_b64
        );
        assert!(looks_like_mime_body(&section), "嵌套源文必须被探测（真实库 12/12 命中口径）");
        let rp = reparse_legacy_body(&section);
        assert!(rp.text.contains("嵌套正文第一段"), "递归展平取出 text/plain: {}", rp.text);
        assert!(!rp.text.contains("NextPart"), "boundary 不得残留: {}", rp.text);
        assert!(!rp.text.contains("Content-Transfer-Encoding"), "MIME 头不得残留");
        assert!(!rp.text.contains("application/octet-stream"), "附件部件头不得残留");
        // 附件二进制不得拼入正文（旧兜底产物膨胀 + 仍判源文的根因）
        assert!(rp.text.len() < 300, "正文应为解码后短文本: len={}", rp.text.len());
        assert!(!looks_like_mime_body(&rp.text), "reparse 输出必须干净（迁移放行条件）");
        assert!(
            rp.html.as_deref().is_some_and(|h| h.contains("嵌套 HTML 正文")),
            "嵌套 html part 递归提取"
        );
    }

    /// 相关改进：附件结构检测（曲别针数据源）。
    #[test]
    fn r007w7_detect_has_attachments() {
        use base64::Engine as _;
        let b64s = |s: &str| base64::engine::general_purpose::STANDARD.encode(s.as_bytes());
        // ① 纯 alternative（无附件）→ false
        let alt = format!(
            "--A1\r\nContent-Type: text/plain; charset=\"utf-8\"\r\nContent-Transfer-Encoding: base64\r\n\r\n{0}\r\n\
             --A1\r\nContent-Type: text/html; charset=\"utf-8\"\r\nContent-Transfer-Encoding: base64\r\n\r\n{1}\r\n--A1--\r\n",
            b64s("正文"),
            b64s("<p>正文</p>")
        );
        assert!(!detect_has_attachments(alt.as_bytes()), "纯文本/HTML 无附件");
        // ② mixed〔alternative + octet-stream〕→ true（验收方 同构）
        let mixed = format!(
            "--开发阶段\r\nContent-Type: multipart/alternative; boundary=\"A1\"\r\n\r\n{0}--开发阶段\r\n\
             Content-Type: application/octet-stream; name=\"x.apk\"\r\nContent-Transfer-Encoding: base64\r\n\r\n{1}\r\n--开发阶段--\r\n",
            alt,
            b64s("data")
        );
        assert!(detect_has_attachments(mixed.as_bytes()), "嵌套附件部件 → true");
        // ③ text/* + Content-Disposition: attachment（文本附件）→ true
        let txt_att = format!(
            "--T1\r\nContent-Type: text/plain; charset=\"utf-8\"\r\nContent-Disposition: attachment; filename=\"a.csv\"\r\n\r\n{0}\r\n--T1--\r\n",
            b64s("a,b")
        );
        assert!(detect_has_attachments(txt_att.as_bytes()), "disposition attachment → true");
        // ④ 单部件 text/plain（无附件）→ false
        let single = format!(
            "Content-Type: text/plain; charset=\"utf-8\"\r\nContent-Transfer-Encoding: base64\r\n\r\n{0}\r\n",
            b64s("普通单部件正文")
        );
        assert!(!detect_has_attachments(single.as_bytes()));
        // ⑤ 裸文本 → false
        assert!(!detect_has_attachments(b"plain text"));
    }

    /// 验收方 真实库 DelFiles 同类（探针实证第三形态）：boundary 本身以 `-` 结尾
    /// （`----=_001_NextPart…_=----`）→ opening delimiter 行以 `--` 结尾。
    /// 旧 detect_boundary 候选判据把全部 delimiter 行排除 → 拆分失败回退原文
    /// （2/12 封迁移漏网 + 18MB 级点击 3.5s 的根因）。
    #[test]
    fn r007w7_dash_terminated_boundary_section_parses() {
        use base64::Engine as _;
        let b64 = |s: &[u8]| base64::engine::general_purpose::STANDARD.encode(s);
        let b = "----=_001_NextPart787068328264_=----";
        let open = format!("--{b}");
        let close = format!("--{b}--");
        let section = format!(
            "{open}\r\nContent-Type: text/plain; charset=\"utf-8\"\r\nContent-Transfer-Encoding: base64\r\n\r\n{0}\r\n\
             {open}\r\nContent-Type: application/octet-stream; name=\"a.apk\"\r\n\
             Content-Disposition: attachment; filename=\"a.apk\"\r\n\
             Content-Transfer-Encoding: base64\r\n\r\n{1}\r\n{close}\r\n",
            b64("DelFiles 正文标记中文".as_bytes()),
            b64(&[3u8; 128])
        );
        assert!(looks_like_mime_body(&section), "破折号结尾 boundary 形态必须被探测");
        let rp = reparse_legacy_body(&section);
        assert!(rp.text.contains("DelFiles 正文标记中文"), "拆分展平: {:?}", rp.text);
        assert!(!looks_like_mime_body(&rp.text), "reparse 输出干净（迁移放行）");
        assert!(!rp.text.contains("NextPart"), "无 boundary 残留: {:?}", rp.text);
        assert!(detect_has_attachments(section.as_bytes()), "附件部件检测");
    }
}
