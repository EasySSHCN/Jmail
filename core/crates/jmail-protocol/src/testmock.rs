//! 迷你 IMAP / SMTP mock server（仅测试：`#[cfg(test)]` 或 feature `test-mocks`）。
//!
//! 覆盖客户端联调所需最小命令集：
//! IMAP：greeting / CAPABILITY / LOGIN / AUTHENTICATE XOAUTH2 / LIST / SELECT(UIDVALIDITY/
//! UIDNEXT/HIGHESTMODSEQ) / UID SEARCH / UID FETCH(ENVELOPE+HEADER+TEXT 字面量) / IDLE
//! （控制通道可推 `* n EXISTS`，DONE 收尾）/ APPEND(APPENDUID) / LOGOUT。
//! W36 F2 补全：UID SEARCH HEADER Message-ID（真实表匹配 + 命中表注入）/
//! UID COPY stale 拒绝注入 / COPYUID 三形态（Tagged/Untagged/Missing）。
//! SMTP：220 / EHLO(SIZE/AUTH PLAIN) / AUTH PLAIN 校验 / MAIL/RCPT/DATA（点倒置还原捕获）/ 221。
//! 安全语义：mock 走明文（Security::None 为测试显式选择；生产路径仍 D-16 强校验）。

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

/// mock 邮件。
#[derive(Debug, Clone)]
pub struct MockMessage {
    pub uid: u32,
    pub subject: String,
    pub from: String,
    pub to: String,
    pub message_id: String,
    pub body: String,
    /// R-20261203-018：BODY[part] 部件表（part 路径 → 编码态字节）；默认空。
    /// 测试 fixture 按需提供（附件按需下载全链：入库→表→按需拉取→SHA256）。
    pub body_parts: Vec<(String, Vec<u8>)>,
}

impl MockMessage {
    pub fn new(uid: u32, subject: &str, from: &str, to: &str, body: &str) -> Self {
        Self {
            uid,
            subject: subject.to_string(),
            from: from.to_string(),
            to: to.to_string(),
            message_id: format!("<{uid}@mock.local>"),
            body: body.to_string(),
            body_parts: Vec::new(),
        }
    }

    /// 附加 BODY[part] 部件（R-018 附件下载链测试）。
    pub fn with_part(mut self, part_path: &str, bytes: Vec<u8>) -> Self {
        self.body_parts.push((part_path.to_string(), bytes));
        self
    }
}

/// W36 F2（mock 补全）：COPYUID 响应形态（RFC 4315 §3.2）——与
/// `parse_copyuid` 6 形态纯单测对齐做协议级覆盖。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyUidStyle {
    /// 主流（QQ 等）：tagged OK 行内嵌 `[COPYUID …]`（W35 既有默认行为）。
    Tagged,
    /// untagged `* OK [COPYUID …]` + tagged 行纯 OK（RFC 4315 允许的第二形态）。
    Untagged,
    /// 无 UIDPLUS 老服务器：纯 OK 无 COPYUID（客户端回退 UIDNEXT-1 推定）。
    Missing,
}

/// IMAP mock 配置。
#[derive(Debug, Clone)]
pub struct MiniImapConfig {
    pub username: String,
    pub password: String,
    pub uidvalidity: u32,
    pub messages: Vec<MockMessage>,
    /// W21 R-20261204-069：LIST 响应行定制（P0 默认夹存活回归用）——
    /// None = 默认硬编码两行（INBOX + Sent Items）。
    pub list_lines: Option<Vec<String>>,
    /// R-20261204-103⑪（W35 追加）：CREATE 失败注入预算——前 N 次 CREATE 回
    /// `NO [NONEXISTENT] Folder not exist!`（LB 双副本传播窗口同构），耗尽后
    /// 回 OK。跨连接共享计数（Arc）——测试「父失败子等待重试」用。
    pub create_fail_budget: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    /// W36 F2：COPYUID 响应形态（默认 Tagged = W35 既有行为，零回归）。
    pub copy_uid_style: CopyUidStyle,
    /// W36 F2：UID COPY 拒绝注入——Some(uid) 时 COPY 该 uid 回 stale 文案
    /// `NO [NONEXISTENT] Mails not exist, maybe already deleted or filtered`
    /// （复现 QQ 反垃圾把源件服务端清理/过滤）。Arc 运行期可改——测试先首
    /// 同步拿到真实本地 uid 再注入。
    pub copy_reject_uid: Arc<Mutex<Option<u32>>>,
    /// W36 F2：UID SEARCH HEADER Message-ID 命中表注入（mid 小写键 → 命中
    /// uid 集）。键存在即覆盖真实表匹配：空集 = 服务端已清理零命中形态；
    /// [42] = 本地 uid 错位、服务端原件仍在真实 uid 形态。模拟「服务端在
    /// 首同步之后发生变化」——静态邮件表表达不了的时序。
    pub search_header_hits: Arc<Mutex<HashMap<String, Vec<u32>>>>,
}

impl MiniImapConfig {
    pub fn new(username: &str, password: &str, messages: Vec<MockMessage>) -> Self {
        Self {
            username: username.into(),
            password: password.into(),
            uidvalidity: 4242,
            messages,
            list_lines: None,
            create_fail_budget: std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            copy_uid_style: CopyUidStyle::Tagged,
            copy_reject_uid: Arc::new(Mutex::new(None)),
            search_header_hits: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}

/// IDLE 推送事件（测试 → 服务端 socket）。
#[derive(Debug, Clone, Copy)]
pub enum IdleNotify {
    Exists(u32),
}

/// 运行时控制句柄。
#[derive(Clone)]
pub struct MiniImapControl {
    pub notify_tx: mpsc::UnboundedSender<IdleNotify>,
    pub commands: Arc<Mutex<Vec<String>>>,
    /// 关停开关（R-018 离线路径测试：send(true) 后 listener 关闭）。
    pub shutdown_tx: tokio::sync::watch::Sender<bool>,
    /// W36 F2：UID COPY stale 拒绝注入句柄（运行期可改）。
    pub copy_reject_uid: Arc<Mutex<Option<u32>>>,
    /// W36 F2：UID SEARCH HEADER Message-ID 命中表注入句柄。
    pub search_header_hits: Arc<Mutex<HashMap<String, Vec<u32>>>>,
}

impl MiniImapControl {
    pub fn notify_exists(&self, n: u32) {
        let _ = self.notify_tx.send(IdleNotify::Exists(n));
    }
    pub fn commands(&self) -> Vec<String> {
        self.commands.lock().expect("mock commands lock").clone()
    }
    /// 关停 mock（端口关闭 → 客户端连接被拒 → 离线分支）。
    pub fn shutdown(&self) {
        let _ = self.shutdown_tx.send(true);
    }
    /// W36 F2：注入 UID COPY stale 拒绝（Some(uid) = COPY 该 uid 回
    /// `Mails not exist` stale 文案；None = 不拒——W35 既有行为）。
    pub fn set_copy_reject_uid(&self, uid: Option<u32>) {
        *self.copy_reject_uid.lock().expect("copy reject lock") = uid;
    }
    /// W36 F2：注入 SEARCH HEADER Message-ID 命中表（mid → uid 集；
    /// 空集 = 服务端已清理零命中；键存在即覆盖真实表匹配）。
    pub fn set_search_header_hits(&self, mid: &str, hits: Vec<u32>) {
        self.search_header_hits
            .lock()
            .expect("search hits lock")
            .insert(mid.to_ascii_lowercase(), hits);
    }
}

/// 已启动的 mini IMAP server。
pub struct MiniImap {
    pub addr: SocketAddr,
    pub control: MiniImapControl,
}

/// 启动 mini IMAP server（detached 任务；`control.shutdown_tx` 可关停——
/// R-018 离线路径测试用：关停后 connect 被拒 → 客户端网络错误分支）。
pub async fn spawn_mini_imap(cfg: MiniImapConfig) -> MiniImap {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.expect("bind mock imap");
    let addr = listener.local_addr().expect("local addr");
    let (tx, rx) = mpsc::unbounded_channel::<IdleNotify>();
    let commands: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let (shutdown_tx, mut shutdown_rx) = tokio::sync::watch::channel(false);
    let control = MiniImapControl {
        notify_tx: tx,
        commands: commands.clone(),
        shutdown_tx,
        copy_reject_uid: cfg.copy_reject_uid.clone(),
        search_header_hits: cfg.search_header_hits.clone(),
    };
    let cfg = Arc::new(cfg);
    let rx = Arc::new(tokio::sync::Mutex::new(rx));
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => break,
                accepted = listener.accept() => {
                    let Ok((sock, _)) = accepted else { break };
                    let cfg = cfg.clone();
                    let commands = commands.clone();
                    let rx = rx.clone();
                    tokio::spawn(async move {
                        let _ = serve_imap(sock, cfg, commands, &rx).await;
                    });
                }
            }
        }
    });
    MiniImap { addr, control }
}

/// 读一行（处理 APPEND 字面量：行尾 {n} → 发 continuation → 读 n 字节）。
async fn read_command_line<R: AsyncRead + Unpin>(
    reader: &mut BufReader<R>,
) -> std::io::Result<(String, Option<Vec<u8>>)> {
    let mut line = Vec::new();
    reader.read_until(b'\n', &mut line).await?;
    if line.is_empty() {
        return Err(std::io::ErrorKind::UnexpectedEof.into());
    }
    let s = String::from_utf8_lossy(&line).trim_end().to_string();
    // APPEND ... {n}
    if let Some(brace) = s.rfind('{') {
        if s.ends_with('}') {
            if let Ok(n) = s[brace + 1..s.len() - 1].parse::<usize>() {
                return Ok((s, Some(vec![0u8; n])));
            }
        }
    }
    Ok((s, None))
}

async fn serve_imap(
    sock: TcpStream,
    cfg: Arc<MiniImapConfig>,
    commands: Arc<Mutex<Vec<String>>>,
    rx: &Arc<tokio::sync::Mutex<mpsc::UnboundedReceiver<IdleNotify>>>,
) -> std::io::Result<()> {
    let (rd, mut wr) = sock.into_split();
    let mut reader = BufReader::new(rd);
    wr.write_all(b"* OK Jmail mock IMAP4rev1 ready\r\n").await?;
    let mut selected: Option<String> = None;
    let mut authenticated = false;
    loop {
        let (line, literal) = read_command_line(&mut reader).await?;
        commands.lock().expect("cmd lock").push(line.clone());
        let mut parts = line.split_whitespace();
        let tag = parts.next().unwrap_or("*").to_string();
        let cmd = parts.next().unwrap_or("").to_ascii_uppercase();
        match cmd.as_str() {
            "CAPABILITY" => {
                wr.write_all(b"* CAPABILITY IMAP4rev1 IDLE UIDPLUS SPECIAL-USE LITERAL+\r\n")
                    .await?;
                wr.write_all(format!("{tag} OK CAPABILITY completed\r\n").as_bytes()).await?;
            }
            "LOGIN" => {
                let user = parts.next().unwrap_or("").trim_matches('"');
                let pass = parts.next().unwrap_or("").trim_matches('"');
                if user == cfg.username && pass == cfg.password {
                    authenticated = true;
                    wr.write_all(format!("{tag} OK [CAPABILITY IMAP4rev1 IDLE UIDPLUS] logged in\r\n").as_bytes()).await?;
                } else {
                    wr.write_all(format!("{tag} NO [AUTHENTICATIONFAILED] bad credentials\r\n").as_bytes()).await?;
                }
            }
            "AUTHENTICATE" => {
                let mech = parts.next().unwrap_or("").to_ascii_uppercase();
                let b64 = parts.next().unwrap_or("");
                if mech == "XOAUTH2" {
                    use base64::Engine as _;
                    let decoded = base64::engine::general_purpose::STANDARD
                        .decode(b64)
                        .unwrap_or_default();
                    let s = String::from_utf8_lossy(&decoded).into_owned();
                    let want = format!("user={}\x01auth=Bearer tok-good\x01\x01", cfg.username);
                    if authenticated || s == want {
                        authenticated = true;
                        wr.write_all(format!("{tag} OK xoauth2 ok\r\n").as_bytes()).await?;
                    } else {
                        wr.write_all(
                            format!("{tag} NO [AUTHENTICATIONFAILED] xoauth2 bad\r\n").as_bytes(),
                        )
                        .await?;
                    }
                } else {
                    wr.write_all(format!("{tag} NO unsupported mech\r\n").as_bytes()).await?;
                }
            }
            "LIST" => match &cfg.list_lines {
                Some(lines) => {
                    for l in lines {
                        wr.write_all(format!("{l}\r\n").as_bytes()).await?;
                    }
                    wr.write_all(format!("{tag} OK LIST completed\r\n").as_bytes()).await?;
                }
                None => {
                    wr.write_all(b"* LIST (\\HasNoChildren) \"/\" INBOX\r\n").await?;
                    wr.write_all(b"* LIST (\\Sent) \"/\" \"Sent Items\"\r\n").await?;
                    wr.write_all(format!("{tag} OK LIST completed\r\n").as_bytes()).await?;
                }
            },
            "SELECT" => {
                let name = line.rsplit(' ').next().unwrap_or("").trim_matches('"').to_string();
                selected = Some(name.clone());
                // 非 INBOX 文件夹视为空（Sent/Archive 等占位）
                let exists = if name == "INBOX" { cfg.messages.len() as u32 } else { 0 };
                let uidnext = if name == "INBOX" {
                    cfg.messages.iter().map(|m| m.uid).max().unwrap_or(0) + 1
                } else {
                    1
                };
                wr.write_all(format!("* {exists} EXISTS\r\n").as_bytes()).await?;
                wr.write_all(b"* 0 RECENT\r\n").await?;
                wr.write_all(format!("* OK [UIDVALIDITY {}] UIDs valid\r\n", cfg.uidvalidity).as_bytes()).await?;
                wr.write_all(format!("* OK [UIDNEXT {uidnext}] Predicted next UID\r\n").as_bytes()).await?;
                wr.write_all(b"* OK [HIGHESTMODSEQ 7] Highest\r\n").await?;
                wr.write_all(format!("{tag} OK [READ-WRITE] {name} selected\r\n").as_bytes()).await?;
            }
            "UID" => {
                if !authenticated {
                    wr.write_all(format!("{tag} NO not authenticated\r\n").as_bytes()).await?;
                    continue;
                }
                let rest = line.splitn(3, ' ').nth(2).unwrap_or("").trim().to_string();
                let upper = rest.to_ascii_uppercase();
                if upper.starts_with("SEARCH") {
                    // W36 F2：UID SEARCH HEADER Message-ID "<mid>"——按 Message-ID
                    // 复核真实 uid（R-103⑤⑥ stale 复核链的 mock 侧）。命中表注入
                    // 优先（服务端首同步后变化：QQ 反垃圾清理 → 检索不见原件 /
                    // uid 错位 → 原件在真实 uid），无注入走邮件表真实匹配
                    // （大小写不敏感，RFC 3501 HEADER 检索语义）。零命中回 `* SEARCH` 空行。
                    let tokens: Vec<&str> = rest.split(' ').filter(|t| !t.is_empty()).collect();
                    let is_header_mid = tokens.len() >= 4
                        && tokens[1].eq_ignore_ascii_case("HEADER")
                        && tokens[2].eq_ignore_ascii_case("Message-ID");
                    let hits: Vec<u32> = if is_header_mid {
                        let mid = tokens[3..].join(" ");
                        let mid = mid.trim().trim_matches('"');
                        let injected = cfg
                            .search_header_hits
                            .lock()
                            .expect("search hits lock")
                            .get(&mid.to_ascii_lowercase())
                            .cloned();
                        match injected {
                            Some(v) => v,
                            None => cfg
                                .messages
                                .iter()
                                .filter(|m| m.message_id.eq_ignore_ascii_case(mid))
                                .map(|m| m.uid)
                                .collect(),
                        }
                    } else {
                        // 既有 UID SEARCH UID <a>:<b> 范围分支（W1 既有行为）
                        let mut v = Vec::new();
                        if let Some(range) = rest.split(' ').last() {
                            if let Some((a, b)) = range.split_once(':') {
                                let a: u32 = a.parse().unwrap_or(1);
                                let b: u32 = if b == "*" { u32::MAX } else { b.parse().unwrap_or(u32::MAX) };
                                for m in &cfg.messages {
                                    if m.uid >= a && m.uid <= b {
                                        v.push(m.uid);
                                    }
                                }
                            }
                        }
                        v
                    };
                    let mut uids = String::new();
                    for u in &hits {
                        uids.push_str(&format!(" {u}"));
                    }
                    wr.write_all(format!("* SEARCH{uids}\r\n").as_bytes()).await?;
                    wr.write_all(format!("{tag} OK SEARCH completed\r\n").as_bytes()).await?;
                } else if upper.starts_with("FETCH") {
                    // UID FETCH <range> (...attrs...)
                    let tokens: Vec<&str> = rest.split(' ').collect();
                    let range = tokens.get(1).copied().unwrap_or("1:*");
                    let wants_text = upper.contains("BODY.PEEK[TEXT]") || upper.contains("BODY[TEXT]");
                    // R-20261203-018：BODY.PEEK[<part>] / BODY[<part>]（part 非 TEXT）→ 部件表直出
                    let part_req = extract_requested_part(&upper);
                    let (a, b) = range.split_once(':').unwrap_or((range, range));
                    let a: u32 = a.parse().unwrap_or(1);
                    let b: u32 = if b == "*" { u32::MAX } else { b.parse().unwrap_or(u32::MAX) };
                    for (i, m) in cfg.messages.iter().enumerate() {
                        if m.uid < a || m.uid > b {
                            continue;
                        }
                        let seq = i + 1;
                        if let Some((part_path, bytes)) = part_req.as_ref().and_then(|p| {
                            m.body_parts.iter().find(|(pp, _)| pp == p).map(|(pp, bb)| (pp.clone(), bb.clone()))
                        }) {
                            wr.write_all(
                                format!(
                                    "* {seq} FETCH (UID {} BODY[{part_path}] {{{}}}\r\n",
                                    m.uid,
                                    bytes.len()
                                )
                                .as_bytes(),
                            )
                            .await?;
                            wr.write_all(&bytes).await?;
                            wr.write_all(b")\r\n").await?;
                            continue;
                        }
                        let header = format!(
                            "From: {}\r\nTo: {}\r\nSubject: {}\r\nMessage-ID: {}\r\n\r\n",
                            m.from, m.to, m.subject, m.message_id
                        );
                        if wants_text {
                            wr.write_all(
                                format!(
                                    "* {seq} FETCH (UID {} BODY[TEXT] {{{}}}\r\n",
                                    m.uid,
                                    m.body.len()
                                )
                                .as_bytes(),
                            )
                            .await?;
                            wr.write_all(m.body.as_bytes()).await?;
                            wr.write_all(b")\r\n").await?;
                        } else {
                            let env = envelope_of(m);
                            wr.write_all(
                                format!(
                                    "* {seq} FETCH (UID {} FLAGS () INTERNALDATE \"01-Jan-2026 00:00:00 +0000\" {} BODY[HEADER] {{{}}}\r\n",
                                    m.uid,
                                    env,
                                    header.len()
                                )
                                .as_bytes(),
                            )
                            .await?;
                            wr.write_all(header.as_bytes()).await?;
                            wr.write_all(b")\r\n").await?;
                        }
                    }
                    wr.write_all(format!("{tag} OK FETCH completed\r\n").as_bytes()).await?;
                } else if upper.starts_with("STORE") {
                    // W15 sync_op 回放：UID STORE <uid> (FLAGS.SILENT (...))——
                    // mock 不维护远端 flags 态，记录命令即回 OK（断言走 commands() 命令序列）
                    wr.write_all(format!("{tag} OK STORE completed\r\n").as_bytes()).await?;
                } else if upper.starts_with("COPY") {
                    // R-20261204-103⑪（W35 追加）：UID COPY <uid> "dst"——回 COPYUID
                    // （UIDPLUS；dst uid = uidvalidity*1000+序列，供回放 uid 回写断言）
                    // W36 F2 补全：① COPY 拒绝注入（copy_reject_uid 命中 → QQ 反垃圾
                    // stale 文案 `NO [NONEXISTENT] Mails not exist, maybe already
                    // deleted or filtered`，is_stale_copy_reject 判定入口同源）；
                    // ② COPYUID 响应三形态（Tagged 主流 / Untagged `* OK [COPYUID …]`
                    // + tagged 纯 OK / Missing 无 UIDPLUS 老服务器）。
                    let src_uid: u32 = rest
                        .split(' ')
                        .nth(1)
                        .unwrap_or("1")
                        .trim_matches('"')
                        .parse()
                        .unwrap_or(1);
                    let reject = *cfg.copy_reject_uid.lock().expect("copy reject lock");
                    if reject == Some(src_uid) {
                        wr.write_all(
                            format!(
                                "{tag} NO [NONEXISTENT] Mails not exist, maybe already deleted or filtered\r\n"
                            )
                            .as_bytes(),
                        )
                        .await?;
                    } else {
                        let dst_uid = cfg.uidvalidity * 1000 + (cfg.messages.len() as u32) + 1;
                        match cfg.copy_uid_style {
                            CopyUidStyle::Tagged => {
                                let resp = format!(
                                    "{tag} OK [COPYUID {0} {1} {2}] COPY completed\r\n",
                                    cfg.uidvalidity, src_uid, dst_uid
                                );
                                wr.write_all(resp.as_bytes()).await?;
                            }
                            CopyUidStyle::Untagged => {
                                let resp = format!(
                                    "* OK [COPYUID {0} {1} {2}] COPY completed\r\n",
                                    cfg.uidvalidity, src_uid, dst_uid
                                );
                                wr.write_all(resp.as_bytes()).await?;
                                wr.write_all(format!("{tag} OK COPY completed\r\n").as_bytes()).await?;
                            }
                            CopyUidStyle::Missing => {
                                wr.write_all(format!("{tag} OK COPY completed\r\n").as_bytes()).await?;
                            }
                        }
                    }
                } else {
                    wr.write_all(format!("{tag} BAD unknown uid subcommand\r\n").as_bytes()).await?;
                }
            }
            "IDLE" => {
                if !authenticated {
                    wr.write_all(format!("{tag} NO not authenticated\r\n").as_bytes()).await?;
                    continue;
                }
                wr.write_all(b"+ idling\r\n").await?;
                let mut done = false;
                while !done {
                    tokio::select! {
                        notify = async { rx.lock().await.recv().await } => {
                            match notify {
                                Some(IdleNotify::Exists(n)) => {
                                    wr.write_all(format!("* {n} EXISTS\r\n").as_bytes()).await?;
                                }
                                None => { /* 控制通道关闭：等待 DONE */ }
                            }
                        }
                        line = read_command_line(&mut reader) => {
                            let (l, _) = line?;
                            commands.lock().expect("cmd lock").push(l.clone());
                            if l.trim().eq_ignore_ascii_case("DONE") {
                                done = true;
                            }
                        }
                    }
                }
                wr.write_all(format!("{tag} OK IDLE terminated\r\n").as_bytes()).await?;
            }
            "APPEND" => {
                let Some(lit) = literal else {
                    wr.write_all(format!("{tag} BAD APPEND needs literal\r\n").as_bytes()).await?;
                    continue;
                };
                wr.write_all(b"+ Ready for literal data\r\n").await?;
                let mut buf = lit;
                reader.read_exact(&mut buf).await?;
                // 行尾 CRLF
                let mut crlf = [0u8; 2];
                let _ = reader.read_exact(&mut crlf).await;
                let uid = cfg.uidvalidity * 1000 + (cfg.messages.len() as u32) + 1;
                wr.write_all(format!("{tag} OK [APPENDUID {} {uid}] APPEND completed\r\n", cfg.uidvalidity).as_bytes()).await?;
            }
            "CREATE" => {
                // R-20261204-103⑪（W35 追加）：记录 + 失败注入预算（LB 双副本
                // 传播窗口同构：`NO [NONEXISTENT] Folder not exist!`）
                let budget = cfg
                    .create_fail_budget
                    .fetch_update(
                        std::sync::atomic::Ordering::SeqCst,
                        std::sync::atomic::Ordering::SeqCst,
                        |n| n.checked_sub(1),
                    )
                    .is_ok();
                if budget {
                    wr.write_all(format!("{tag} NO [NONEXISTENT] Folder not exist!\r\n").as_bytes())
                        .await?;
                } else {
                    wr.write_all(format!("{tag} OK CREATE completed\r\n").as_bytes()).await?;
                }
            }
            "CLOSE" => {
                // expunge_folder（trait 面）= CLOSE 语义；回 OK 即可（断言走命令记录）
                wr.write_all(format!("{tag} OK CLOSE completed\r\n").as_bytes()).await?;
            }
            "LOGOUT" => {
                wr.write_all(b"* BYE mock logging out\r\n").await?;
                wr.write_all(format!("{tag} OK LOGOUT completed\r\n").as_bytes()).await?;
                break;
            }
            _ => {
                wr.write_all(format!("{tag} BAD unknown command {cmd}\r\n").as_bytes()).await?;
            }
        }
        let _ = &selected;
    }
    Ok(())
}

/// mock 邮件 → ENVELOPE 串（单地址 from/to；中英文主题混排）。
fn envelope_of(m: &MockMessage) -> String {
    let split_addr = |a: &str| -> String {
        if let Some((local, domain)) = a.split_once('@') {
            format!("((NIL NIL \"{local}\" \"{domain}\"))")
        } else {
            "NIL".to_string()
        }
    };
    format!(
        "ENVELOPE (\"Mon, 01 Jan 2026 00:00:00 +0000\" \"{}\" {} NIL {} {} NIL NIL NIL \"{}\")",
        m.subject.replace('"', "\\\""),
        split_addr(&m.from),
        split_addr(&m.from),
        split_addr(&m.to),
        m.message_id
    )
}

// ── SMTP mock ──────────────────────────────────────────────

/// 一封被捕获的 DATA。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmtpReceived {
    pub from: String,
    pub rcpts: Vec<String>,
    pub data: String,
}

/// mini SMTP server。
pub struct MiniSmtp {
    pub addr: SocketAddr,
    pub received: Arc<Mutex<Vec<SmtpReceived>>>,
    /// 客户端命令记录（AUTH LOGIN 断言全序列用）。
    pub commands: Arc<Mutex<Vec<String>>>,
    /// RCPT 拒绝注入（共享句柄——运行期可改，W15 重试链测试用；None = 不拒）。
    pub reject_rcpt_index: Arc<Mutex<Option<usize>>>,
}

impl MiniSmtp {
    pub fn commands(&self) -> Vec<String> {
        self.commands.lock().expect("smtp cmd lock").clone()
    }
}

pub async fn spawn_mini_smtp(max_size: Option<u64>, auth: Option<(String, String)>) -> MiniSmtp {
    spawn_mini_smtp_with_mechs(max_size, auth, &["PLAIN"]).await
}

/// 机制可配版本（R-20261203-005：仅 LOGIN（QQ 式）/ 仅 PLAIN / 无 AUTH 三场景 fixture）。
/// `mechs` 为 EHLO 宣告的 AUTH 机制（大写，如 ["LOGIN","PLAIN"]；空切片 = 不宣告 AUTH 行）。
pub async fn spawn_mini_smtp_with_mechs(
    max_size: Option<u64>,
    auth: Option<(String, String)>,
    mechs: &[&str],
) -> MiniSmtp {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.expect("bind mock smtp");
    let addr = listener.local_addr().expect("local addr");
    let received: Arc<Mutex<Vec<SmtpReceived>>> = Arc::new(Mutex::new(Vec::new()));
    let commands: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let reject_rcpt_index: Arc<Mutex<Option<usize>>> = Arc::new(Mutex::new(None));
    let received_clone = received.clone();
    let commands_clone = commands.clone();
    let reject_clone = reject_rcpt_index.clone();
    let mechs: Vec<String> = mechs.iter().map(|m| m.to_ascii_uppercase()).collect();
    tokio::spawn(async move {
        loop {
            let Ok((sock, _)) = listener.accept().await else { break };
            let received = received_clone.clone();
            let commands = commands_clone.clone();
            let reject_rcpt_index = reject_clone.clone();
            let auth = auth.clone();
            let mechs = mechs.clone();
            tokio::spawn(async move {
                let _ =
                    serve_smtp(sock, max_size, auth, &mechs, received, commands, reject_rcpt_index)
                        .await;
            });
        }
    });
    MiniSmtp { addr, received, commands, reject_rcpt_index }
}

async fn serve_smtp(
    sock: TcpStream,
    max_size: Option<u64>,
    auth: Option<(String, String)>,
    mechs: &[String],
    received: Arc<Mutex<Vec<SmtpReceived>>>,
    commands: Arc<Mutex<Vec<String>>>,
    reject_rcpt_index: Arc<Mutex<Option<usize>>>,
) -> std::io::Result<()> {
    let (rd, mut wr) = sock.into_split();
    let mut reader = BufReader::new(rd);
    wr.write_all(b"220 mock ESMTP Jmail-ready\r\n").await?;
    let mut from = String::new();
    let mut rcpts: Vec<String> = Vec::new();
    let mut authed = auth.is_none();
    let record = |commands: &Arc<Mutex<Vec<String>>>, line: &str| {
        commands.lock().expect("smtp cmd lock").push(line.to_string());
    };
    loop {
        let mut line = Vec::new();
        reader.read_until(b'\n', &mut line).await?;
        if line.is_empty() {
            break;
        }
        let s = String::from_utf8_lossy(&line).trim_end().to_string();
        record(&commands, &s);
        let upper = s.to_ascii_uppercase();
        if upper.starts_with("EHLO") || upper.starts_with("HELO") {
            let mut resp = String::from("250-mock greets you\r\n");
            if let Some(max) = max_size {
                resp.push_str(&format!("250-SIZE {max}\r\n"));
            }
            resp.push_str("250-8BITMIME\r\n");
            if !mechs.is_empty() {
                resp.push_str(&format!("250-AUTH {}\r\n", mechs.join(" ")));
            }
            resp.push_str("250 SMTPUTF8\r\n");
            wr.write_all(resp.as_bytes()).await?;
        } else if upper == "STARTTLS" {
            // mock 不支持真 TLS；客户端测试固定明文，不会走到这里
            wr.write_all(b"454 TLS not available (mock)\r\n").await?;
        } else if upper.starts_with("AUTH LOGIN") {
            use base64::Engine as _;
            if !mechs.iter().any(|m| m == "LOGIN") {
                wr.write_all(b"504 5.5.4 mechanism not advertised\r\n").await?;
                continue;
            }
            if let Some(b64) = s.split_whitespace().nth(2) {
                // 本客户端不发 initial-response 形态；防御性拒绝保持状态机简单
                let _ = b64;
                wr.write_all(b"501 5.5.2 initial-response not accepted (mock)\r\n").await?;
                continue;
            }
            wr.write_all(b"334 VXNlcm5hbWU6\r\n").await?; // base64("Username:")
            let mut ul = Vec::new();
            reader.read_until(b'\n', &mut ul).await?;
            if ul.is_empty() {
                break;
            }
            let user_b64 = String::from_utf8_lossy(&ul).trim_end().to_string();
            record(&commands, &user_b64);
            let user = String::from_utf8_lossy(
                &base64::engine::general_purpose::STANDARD
                    .decode(user_b64.trim())
                    .unwrap_or_default(),
            )
            .into_owned();
            wr.write_all(b"334 UGFzc3dvcmQ6\r\n").await?; // base64("Password:")
            let mut pl = Vec::new();
            reader.read_until(b'\n', &mut pl).await?;
            if pl.is_empty() {
                break;
            }
            let pass_b64 = String::from_utf8_lossy(&pl).trim_end().to_string();
            record(&commands, &pass_b64);
            let pass = String::from_utf8_lossy(
                &base64::engine::general_purpose::STANDARD
                    .decode(pass_b64.trim())
                    .unwrap_or_default(),
            )
            .into_owned();
            let ok = match &auth {
                None => true,
                Some((u, p)) => user == *u && pass == *p,
            };
            if ok {
                authed = true;
                wr.write_all(b"235 2.7.0 accepted\r\n").await?;
            } else {
                wr.write_all(b"535 5.7.8 authentication credentials rejected\r\n").await?;
            }
        } else if upper.starts_with("AUTH PLAIN") {
            use base64::Engine as _;
            if !mechs.iter().any(|m| m == "PLAIN") {
                wr.write_all(b"504 5.5.4 mechanism not advertised\r\n").await?;
                continue;
            }
            let b64 = s.split_whitespace().nth(2).unwrap_or("");
            let dec = base64::engine::general_purpose::STANDARD.decode(b64).unwrap_or_default();
            let s2 = String::from_utf8_lossy(&dec).into_owned();
            let ok = match &auth {
                None => true,
                Some((u, p)) => s2 == format!("\x00{u}\x00{p}"),
            };
            if ok {
                authed = true;
                wr.write_all(b"235 2.7.0 accepted\r\n").await?;
            } else {
                wr.write_all(b"535 5.7.8 authentication credentials rejected\r\n").await?;
            }
        } else if upper.starts_with("MAIL FROM:") {
            if !authed {
                wr.write_all(b"530 auth required\r\n").await?;
                continue;
            }
            from = extract_angle(&s).unwrap_or_default();
            wr.write_all(b"250 2.1.0 sender ok\r\n").await?;
        } else if upper.starts_with("RCPT TO:") {
            // 先取值再 await（std MutexGuard 非 Send，跨 await 会传染整个 future）
            let reject_idx = *reject_rcpt_index.lock().expect("reject rcpt lock");
            if let Some(idx) = reject_idx {
                if idx == rcpts.len() {
                    wr.write_all(b"550 5.1.1 recipient rejected (mock scenario)\r\n").await?;
                    continue;
                }
            }
            rcpts.push(extract_angle(&s).unwrap_or_default());
            wr.write_all(b"250 2.1.5 recipient ok\r\n").await?;
        } else if upper == "DATA" {
            wr.write_all(b"354 end with <CRLF>.<CRLF>\r\n").await?;
            let mut data = String::new();
            loop {
                let mut dl = Vec::new();
                reader.read_until(b'\n', &mut dl).await?;
                if dl.is_empty() {
                    break;
                }
                let l = String::from_utf8_lossy(&dl).trim_end().to_string();
                if l == "." {
                    break;
                }
                // 点倒置还原
                let unstuffed = l.strip_prefix("..").map(|r| format!(".{r}")).unwrap_or(l);
                data.push_str(&unstuffed);
                data.push_str("\r\n");
            }
            received.lock().expect("smtp recv lock").push(SmtpReceived { from: from.clone(), rcpts: rcpts.clone(), data });
            rcpts.clear();
            wr.write_all(b"250 2.0.0 queued as MOCK123\r\n").await?;
        } else if upper == "QUIT" {
            wr.write_all(b"221 2.0.0 bye\r\n").await?;
            break;
        } else {
            wr.write_all(b"500 unrecognized\r\n").await?;
        }
    }
    Ok(())
}

fn extract_angle(s: &str) -> Option<String> {
    let a = s.find('<')?;
    let b = s.find('>')?;
    if b > a {
        Some(s[a + 1..b].to_string())
    } else {
        None
    }
}

/// 从大写化 FETCH 命令抠部件路径：`UID FETCH 5 (BODY.PEEK[2])` → Some("2")；
/// `BODY.PEEK[TEXT]` / 无部件请求 → None。
fn extract_requested_part(upper: &str) -> Option<String> {
    for key in ["BODY.PEEK[", "BODY["] {
        if let Some(start) = upper.find(key) {
            let rest = &upper[start + key.len()..];
            if let Some(end) = rest.find(']') {
                let part = &rest[..end];
                if !part.is_empty() && !part.eq_ignore_ascii_case("TEXT") && !part.eq_ignore_ascii_case("HEADER") {
                    return Some(part.to_string());
                }
                return None;
            }
        }
    }
    None
}

/// 便捷：创建带 2 封中文/英文混排 mock 邮件的标准 fixture。
pub fn default_mock_messages() -> Vec<MockMessage> {
    vec![
        MockMessage::new(1, "登录确认", "no-reply@example.test", "me@local.test", "您的验证码是482913"),
        MockMessage::new(2, "Weekly report", "boss@example.test", "me@local.test", "hello body"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_shape_has_quotes() {
        let m = MockMessage::new(1, "主题", "a@x.com", "b@y.com", "body");
        let env = envelope_of(&m);
        assert!(env.contains("\"主题\""));
        assert!(env.contains("a@x.com") || env.contains("\"a\" \"x.com\""));
        assert!(env.starts_with("ENVELOPE ("));
    }

    #[tokio::test]
    async fn mini_imap_binds() {
        let s = spawn_mini_imap(MiniImapConfig::new("u", "p", default_mock_messages())).await;
        assert!(s.addr.port() > 0);
    }

    #[tokio::test]
    async fn mini_smtp_binds() {
        let s = spawn_mini_smtp(Some(10_485_760), None).await;
        assert!(s.addr.port() > 0);
    }
}
