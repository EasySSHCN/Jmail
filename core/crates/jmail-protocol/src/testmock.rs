//! 迷你 IMAP / SMTP mock server（仅测试：`#[cfg(test)]` 或 feature `test-mocks`）。
//!
//! 覆盖客户端联调所需最小命令集：
//! IMAP：greeting / CAPABILITY / LOGIN / AUTHENTICATE XOAUTH2 / LIST / SELECT(UIDVALIDITY/
//! UIDNEXT/HIGHESTMODSEQ) / UID SEARCH / UID FETCH(ENVELOPE+HEADER+TEXT 字面量) / IDLE
//! （控制通道可推 `* n EXISTS`，DONE 收尾）/ APPEND(APPENDUID) / LOGOUT。
//! 开发阶段 F2 补全：UID SEARCH HEADER Message-ID（真实表匹配 + 命中表注入）/
//! UID COPY stale 拒绝注入 / COPYUID 三形态（Tagged/Untagged/Missing）。
//! SMTP：220 / EHLO(SIZE/AUTH PLAIN) / AUTH PLAIN 校验 / MAIL/RCPT/DATA（点倒置还原捕获）/ 221。
//! 安全语义：mock 走明文（Security::None 为测试显式选择；生产路径仍 传输安全 强校验）。

use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;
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
    /// 相关改进：BODY[part] 部件表（part 路径 → 编码态字节）；默认空。
    /// 测试 fixture 按需提供（附件按需下载全链：入库→表→按需拉取→SHA256）。
    pub body_parts: Vec<(String, Vec<u8>)>,
    /// T2：INTERNALDATE 的 epoch 日数（UTC）。**默认 = 「现在」**——首同步的收信
    /// 窗口（`sync_window_days`）按 INTERNALDATE 裁剪，若默认值固定成某个历史
    /// 日期，则任何窗口 >0 的用例都会随墙上时钟漂移出窗口（时效性定时炸弹）。
    /// 窗口外/历史样本必须用 [`MockMessage::with_internaldate`] 显式指定。
    pub internaldate_days: i64,
    /// 追加到 BODY[HEADER] 的额外 MIME 头行（如 Content-Type / CTE；不含 CRLF）。
    /// base64-body-rc 回归用：模拟真实服务器 HEADER 段携带顶层 MIME 头。
    pub extra_headers: Vec<String>,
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
            internaldate_days: jmail_model::now_epoch_ms().div_euclid(86_400_000),
            extra_headers: Vec::new(),
        }
    }

    /// 追加一条头部行（如 `Content-Type: text/plain; charset=utf-8`）。
    pub fn with_header(mut self, line: &str) -> Self {
        self.extra_headers.push(line.to_string());
        self
    }

    /// 附加 BODY[part] 部件（相关改进 附件下载链测试）。
    pub fn with_part(mut self, part_path: &str, bytes: Vec<u8>) -> Self {
        self.body_parts.push((part_path.to_string(), bytes));
        self
    }

    /// T2：指定 INTERNALDATE（IMAP 日期串 `d-Mon-yyyy`；SINCE 窗口裁剪测试用）。
    /// 解析失败保持默认（宁缺勿滥，测试里立刻会显形）。
    pub fn with_internaldate(mut self, date: &str) -> Self {
        if let Some(d) = crate::imap::imap_date_to_days(date) {
            self.internaldate_days = d;
        }
        self
    }
}

/// 开发阶段 F2（mock 补全）：COPYUID 响应形态（RFC 4315 §3.2）——与
/// `parse_copyuid` 6 形态纯单测对齐做协议级覆盖。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyUidStyle {
    /// 主流（QQ 等）：tagged OK 行内嵌 `[COPYUID …]`（开发阶段 既有默认行为）。
    Tagged,
    /// untagged `* OK [COPYUID …]` + tagged 行纯 OK（RFC 4315 允许的第二形态）。
    Untagged,
    /// 无 UIDPLUS 老服务器：纯 OK 无 COPYUID（客户端回退 UIDNEXT-1 推定）。
    Missing,
}

/// BODY[TEXT] literal 故障/慢速注入规格（P0：大 literal 进度型超时回归用）。
///
/// 默认把邮件正文按 `chunk_bytes` 分块、每块间隔 `chunk_delay` 发送（模拟大附件
/// 邮件慢速传输）；`stall_after` 发 N 字节后停住不推进也不断开（空闲超时场景）；
/// `drop_after` 发 N 字节后直接断开（截断/断线场景）；`declared` 覆盖声明长度
/// （畸形/超大声明场景）。
#[derive(Debug, Clone)]
pub struct LiteralFault {
    pub declared: Option<usize>,
    pub chunk_bytes: usize,
    pub chunk_delay: Duration,
    pub stall_after: Option<usize>,
    pub drop_after: Option<usize>,
}

impl LiteralFault {
    /// 慢速分块发送完整正文（不截断）。
    pub fn slow(chunk_bytes: usize, chunk_delay: Duration) -> Self {
        Self {
            declared: None,
            chunk_bytes: chunk_bytes.max(1),
            chunk_delay,
            stall_after: None,
            drop_after: None,
        }
    }
    /// 声明 `declared` 字节，发 `after` 字节后停止推进（保持连接）。
    pub fn stall(declared: usize, after: usize) -> Self {
        Self {
            declared: Some(declared),
            chunk_bytes: 64 * 1024,
            chunk_delay: Duration::ZERO,
            stall_after: Some(after),
            drop_after: None,
        }
    }
    /// 声明 `declared` 字节，发 `after` 字节后断开连接。
    pub fn drop_after(declared: usize, after: usize) -> Self {
        Self {
            declared: Some(declared),
            chunk_bytes: 64 * 1024,
            chunk_delay: Duration::ZERO,
            stall_after: None,
            drop_after: Some(after),
        }
    }
}

/// IMAP mock 配置。
#[derive(Debug, Clone)]
pub struct MiniImapConfig {
    pub username: String,
    pub password: String,
    pub uidvalidity: u32,
    pub messages: Vec<MockMessage>,
    /// 开发阶段 相关改进：LIST 响应行定制（P0 默认夹存活回归用）——
    /// None = 默认硬编码两行（INBOX + Sent Items）。
    pub list_lines: Option<Vec<String>>,
    /// 相关改进⑪（开发阶段 追加）：CREATE 失败注入预算——前 N 次 CREATE 回
    /// `NO [NONEXISTENT] Folder not exist!`（项目负责人 双副本传播窗口同构），耗尽后
    /// 回 OK。跨连接共享计数（Arc）——测试「父失败子等待重试」用。
    pub create_fail_budget: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    /// 开发阶段 F2：COPYUID 响应形态（默认 Tagged = 开发阶段 既有行为，零回归）。
    pub copy_uid_style: CopyUidStyle,
    /// 开发阶段 F2：UID COPY 拒绝注入——Some(uid) 时 COPY 该 uid 回 stale 文案
    /// `NO [NONEXISTENT] Mails not exist, maybe already deleted or filtered`
    /// （复现 QQ 反垃圾把源件服务端清理/过滤）。Arc 运行期可改——测试先首
    /// 同步拿到真实本地 uid 再注入。
    pub copy_reject_uid: Arc<Mutex<Option<u32>>>,
    /// 开发阶段 F2：UID SEARCH HEADER Message-ID 命中表注入（mid 小写键 → 命中
    /// uid 集）。键存在即覆盖真实表匹配：空集 = 服务端已清理零命中形态；
    /// [42] = 本地 uid 错位、服务端原件仍在真实 uid 形态。模拟「服务端在
    /// 首同步之后发生变化」——静态邮件表表达不了的时序。
    pub search_header_hits: Arc<Mutex<HashMap<String, Vec<u32>>>>,
    /// 相关改进：SELECT 断线故障注入——集合内文件夹名的每次 SELECT
    /// 都直接断开连接（不回任何响应，客户端读到 EOF/ConnectionClosed）。
    /// 跨连接共享（Arc<Mutex<…>>），用于验证引擎单夹隔离 + 重连继续。
    pub select_drop: Arc<Mutex<HashSet<String>>>,
    /// 同步慢 A+B 修复回归：每夹独立邮件表（键 = wire 夹名，如 mUTF-7
    /// "INBOX.&YqWIaA-"）。未列出的夹：INBOX 回落 `messages`，其余为空
    /// （保持旧 fixture 行为：非 INBOX 夹恒空）。
    pub folder_messages: HashMap<String, Vec<MockMessage>>,
    /// 6xm 形态畸形 literal 注入集合（(wire 夹名, uid)）。命中时服务端回
    /// `* {seq} FETCH (UID {uid} BODY[TEXT] {declared}\r\n BODY[TEXT] NIL)\r\n`
    /// ——声明 declared 字节却一字节不发（0 字节），客户端须 ≤3s 判协议错误
    /// 并重置连接，不得卡满 30s 或污染后续响应。
    pub malformed_literal: Arc<Mutex<HashSet<(String, u32)>>>,
    /// P0 大 literal：命中 (夹名, uid) 的 BODY[TEXT] 响应按 [`LiteralFault`] 注入
    /// （慢速分块 / 声明不发 / 截断）。
    pub literal_faults: Arc<Mutex<HashMap<(String, u32), LiteralFault>>>,
    /// SELECT 只断开一次（一次性故障注入：验证单夹自动重试一次后成功）。
    pub select_drop_once: Arc<Mutex<HashSet<String>>>,
    /// 命中该子串的命令行：mock 不回应任何数据也不断开（验证命令读空闲超时）。
    pub silent_command_contains: Arc<Mutex<Option<String>>>,
    /// 相关改进（Windows 后端）：UID COPY 硬失败注入——Some(uid) 时
    /// COPY 该 uid 回 `NO [OVERQUOTA] Mailbox is full`（区别于 stale 文案，走失败分支）。
    pub copy_fail_uid: Arc<Mutex<Option<u32>>>,
    /// 相关改进：UID COPY 响应延迟（毫秒；验证本地先行时后台仍未完成）。
    pub copy_delay_ms: Arc<Mutex<Option<u64>>>,
    /// 相关改进：APPEND 失败预算——前 N 次 APPEND 回
    /// `NO [OVERQUOTA] Mailbox is full`（跨连接共享）。
    pub append_fail_budget: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    /// 相关改进：APPENDUID 递增计数（跨连接共享；避免多次 APPEND 撞同一 uid）。
    pub append_uid_counter: std::sync::Arc<std::sync::atomic::AtomicU32>,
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
            select_drop: Arc::new(Mutex::new(HashSet::new())),
            folder_messages: HashMap::new(),
            malformed_literal: Arc::new(Mutex::new(HashSet::new())),
            literal_faults: Arc::new(Mutex::new(HashMap::new())),
            select_drop_once: Arc::new(Mutex::new(HashSet::new())),
            silent_command_contains: Arc::new(Mutex::new(None)),
            copy_fail_uid: Arc::new(Mutex::new(None)),
            copy_delay_ms: Arc::new(Mutex::new(None)),
            append_fail_budget: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            append_uid_counter: Arc::new(std::sync::atomic::AtomicU32::new(0)),
        }
    }

    /// 注入 BODY[TEXT] literal 故障/慢速规格（命中 (夹名, uid) 的 FETCH）。
    pub fn with_literal_fault(self, folder: &str, uid: u32, fault: LiteralFault) -> Self {
        self.literal_faults
            .lock()
            .expect("literal faults lock")
            .insert((folder.to_string(), uid), fault);
        self
    }

    /// 注入一次性 SELECT 断线（该夹第一次 SELECT 断开、之后正常）。
    pub fn with_select_drop_once(self, folder: &str) -> Self {
        self.select_drop_once
            .lock()
            .expect("select drop once lock")
            .insert(folder.to_string());
        self
    }

    /// 命中子串的命令不回任何数据（保持连接静默）。
    pub fn with_silent_command(self, contains: &str) -> Self {
        *self.silent_command_contains.lock().expect("silent command lock") =
            Some(contains.to_ascii_uppercase());
        self
    }

    /// 指定某夹的邮件表（如 6xm 形态的 INBOX.报表 / INBOX.保留）。
    pub fn with_folder_messages(mut self, folder: &str, messages: Vec<MockMessage>) -> Self {
        self.folder_messages.insert(folder.to_string(), messages);
        self
    }

    /// 注入畸形 literal（声明长度却 0 字节）故障：命中 (夹名, uid) 的 FETCH。
    pub fn with_malformed_literal(self, folder: &str, uid: u32) -> Self {
        self.malformed_literal
            .lock()
            .expect("malformed lock")
            .insert((folder.to_string(), uid));
        self
    }

    /// 当前夹的邮件表（borrow 不 clone）。
    fn messages_for(&self, folder: &str) -> &[MockMessage] {
        if let Some(v) = self.folder_messages.get(folder) {
            v.as_slice()
        } else if folder == "INBOX" {
            self.messages.as_slice()
        } else {
            &[]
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
    /// 关停开关（相关改进 离线路径测试：send(true) 后 listener 关闭）。
    pub shutdown_tx: tokio::sync::watch::Sender<bool>,
    /// 开发阶段 F2：UID COPY stale 拒绝注入句柄（运行期可改）。
    pub copy_reject_uid: Arc<Mutex<Option<u32>>>,
    /// 开发阶段 F2：UID SEARCH HEADER Message-ID 命中表注入句柄。
    pub search_header_hits: Arc<Mutex<HashMap<String, Vec<u32>>>>,
    /// 相关改进：COPY 硬失败注入句柄。
    pub copy_fail_uid: Arc<Mutex<Option<u32>>>,
    /// 相关改进：COPY 响应延迟（毫秒）句柄。
    pub copy_delay_ms: Arc<Mutex<Option<u64>>>,
    /// 相关改进：APPEND 失败预算句柄。
    pub append_fail_budget: Arc<std::sync::atomic::AtomicUsize>,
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
    /// 开发阶段 F2：注入 UID COPY stale 拒绝（Some(uid) = COPY 该 uid 回
    /// `Mails not exist` stale 文案；None = 不拒——开发阶段 既有行为）。
    pub fn set_copy_reject_uid(&self, uid: Option<u32>) {
        *self.copy_reject_uid.lock().expect("copy reject lock") = uid;
    }
    /// 开发阶段 F2：注入 SEARCH HEADER Message-ID 命中表（mid → uid 集；
    /// 空集 = 服务端已清理零命中；键存在即覆盖真实表匹配）。
    pub fn set_search_header_hits(&self, mid: &str, hits: Vec<u32>) {
        self.search_header_hits
            .lock()
            .expect("search hits lock")
            .insert(mid.to_ascii_lowercase(), hits);
    }
    /// 相关改进：注入 UID COPY 硬失败（Some(uid) → 该 uid 回
    /// `NO [OVERQUOTA] Mailbox is full`，连接保持；None = 不注入）。
    pub fn set_copy_fail_uid(&self, uid: Option<u32>) {
        *self.copy_fail_uid.lock().expect("copy fail lock") = uid;
    }
    /// 相关改进：注入 UID COPY 响应延迟（毫秒；None = 无延迟）。
    pub fn set_copy_delay_ms(&self, ms: Option<u64>) {
        *self.copy_delay_ms.lock().expect("copy delay lock") = ms;
    }
    /// 相关改进：注入 APPEND 失败预算（前 n 次 APPEND 被拒）。
    pub fn set_append_fail_budget(&self, n: usize) {
        self.append_fail_budget
            .store(n, std::sync::atomic::Ordering::SeqCst);
    }
}

/// 已启动的 mini IMAP server。
pub struct MiniImap {
    pub addr: SocketAddr,
    pub control: MiniImapControl,
}

/// 启动 mini IMAP server（detached 任务；`control.shutdown_tx` 可关停——
/// 相关改进 离线路径测试用：关停后 connect 被拒 → 客户端网络错误分支）。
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
        copy_fail_uid: cfg.copy_fail_uid.clone(),
        copy_delay_ms: cfg.copy_delay_ms.clone(),
        append_fail_budget: cfg.append_fail_budget.clone(),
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
        // 静默命令注入：不回任何数据也不断开（验证控制行空闲超时）。
        let silent_key: Option<String> = {
            cfg.silent_command_contains.lock().expect("silent command lock").clone()
        };
        if let Some(key) = silent_key {
            if line.to_ascii_uppercase().contains(&key) {
                tokio::time::sleep(Duration::from_secs(30)).await;
                return Ok(());
            }
        }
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
                let name = line
                    .splitn(3, ' ')
                    .nth(2)
                    .unwrap_or("")
                    .trim()
                    .trim_matches('"')
                    .to_string();
                // 相关改进：故障注入——命中集合的夹直接断开连接（EOF）。
                if cfg.select_drop.lock().expect("select drop lock").contains(&name) {
                    return Ok(());
                }
                // 一次性故障：该夹第一次 SELECT 断开，之后正常（自动重试一次场景）。
                if cfg.select_drop_once.lock().expect("select drop once lock").remove(&name) {
                    return Ok(());
                }
                selected = Some(name.clone());
                // 每夹独立邮件表：folder_messages 优先；未列出的非 INBOX 夹为空。
                let msgs = cfg.messages_for(&name);
                let exists = msgs.len() as u32;
                let uidnext = msgs.iter().map(|m| m.uid).max().unwrap_or(0) + 1;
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
                    // 开发阶段 F2：UID SEARCH HEADER Message-ID "<mid>"——按 Message-ID
                    // 复核真实 uid（相关改进⑤⑥ stale 复核链的 mock 侧）。命中表注入
                    // 优先（服务端首同步后变化：QQ 反垃圾清理 → 检索不见原件 /
                    // uid 错位 → 原件在真实 uid），无注入走邮件表真实匹配
                    // （大小写不敏感，RFC 3501 HEADER 检索语义）。零命中回 `* SEARCH` 空行。
                    let tokens: Vec<&str> = rest.split(' ').filter(|t| !t.is_empty()).collect();
                    let is_header_mid = tokens.len() >= 4
                        && tokens[1].eq_ignore_ascii_case("HEADER")
                        && tokens[2].eq_ignore_ascii_case("Message-ID");
                    // T2：UID SEARCH SINCE <d-Mon-yyyy>——按 INTERNALDATE 日比较
                    // （RFC 3501 §6.4.4：SINCE = 内部日期 >= 给定日）。窗口裁剪
                    // 首同步链的 mock 侧；日期不可解析 → 空命中（测试立刻显形）。
                    let is_since = tokens.len() >= 3 && tokens[1].eq_ignore_ascii_case("SINCE");
                    // A 修复：UID SEARCH ALL → 当前夹全部 UID（全量窗口 UID 集合）。
                    let is_all = tokens.len() >= 2 && tokens[1].eq_ignore_ascii_case("ALL");
                    let msgs = cfg.messages_for(selected.as_deref().unwrap_or(""));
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
                            None => msgs
                                .iter()
                                .filter(|m| m.message_id.eq_ignore_ascii_case(mid))
                                .map(|m| m.uid)
                                .collect(),
                        }
                    } else if is_since {
                        let since_days = crate::imap::imap_date_to_days(tokens[2]);
                        match since_days {
                            Some(days) => msgs
                                .iter()
                                .filter(|m| m.internaldate_days >= days)
                                .map(|m| m.uid)
                                .collect(),
                            None => Vec::new(),
                        }
                    } else if is_all {
                        msgs.iter().map(|m| m.uid).collect()
                    } else {
                        let mut v = Vec::new();
                        let max_uid = msgs.iter().map(|m| m.uid).max().unwrap_or(0);
                        if let Some(spec) = tokens.get(1) {
                            let ranges = parse_uid_set(spec, max_uid);
                            for m in msgs {
                                if uid_in_ranges(m.uid, &ranges) {
                                    v.push(m.uid);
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
                    // UID FETCH <uid-set> (...attrs...)（A 修复：支持 `3,5,6` 集合）
                    let tokens: Vec<&str> = rest.split(' ').collect();
                    let range = tokens.get(1).copied().unwrap_or("1:*");
                    let wants_text = upper.contains("BODY.PEEK[TEXT]") || upper.contains("BODY[TEXT]");
                    // 相关改进：BODY.PEEK[<part>] / BODY[<part>]（part 非 TEXT）→ 部件表直出
                    let part_req = extract_requested_part(&upper);
                    let folder_key = selected.clone().unwrap_or_default();
                    let msgs = cfg.messages_for(&folder_key);
                    let max_uid = msgs.iter().map(|m| m.uid).max().unwrap_or(0);
                    let ranges = parse_uid_set(range, max_uid);
                    for (i, m) in msgs.iter().enumerate() {
                        if !uid_in_ranges(m.uid, &ranges) {
                            continue;
                        }
                        let seq = i + 1;
                        // 6xm 畸形 literal 注入：声明 N 字节却 0 字节（实测原样形态，
                        // 只在 BODY[TEXT] 请求上出现——头部 FETCH 正常）。
                        let malformed = wants_text
                            && part_req.is_none()
                            && cfg
                                .malformed_literal
                                .lock()
                                .expect("malformed lock")
                                .contains(&(folder_key.clone(), m.uid));
                        if malformed {
                            let declared = 1077usize.max(m.body.len() + 512);
                            wr.write_all(
                                format!(
                                    "* {seq} FETCH (UID {} BODY[TEXT] {{{declared}}}\r\n BODY[TEXT] NIL)\r\n",
                                    m.uid
                                )
                                .as_bytes(),
                            )
                            .await?;
                            continue;
                        }
                        // P0 大 literal 故障/慢速注入：命中 (夹, uid) 的 BODY[TEXT]。
                        let literal_fault = if wants_text && part_req.is_none() {
                            cfg.literal_faults
                                .lock()
                                .expect("literal faults lock")
                                .get(&(folder_key.clone(), m.uid))
                                .cloned()
                        } else {
                            None
                        };
                        if let Some(f) = literal_fault {
                            let payload = m.body.as_bytes();
                            let declared = f.declared.unwrap_or(payload.len());
                            wr.write_all(
                                format!(
                                    "* {seq} FETCH (UID {} BODY[TEXT] {{{declared}}}\r\n",
                                    m.uid
                                )
                                .as_bytes(),
                            )
                            .await?;
                            let limit = f
                                .stall_after
                                .or(f.drop_after)
                                .unwrap_or(payload.len())
                                .min(payload.len());
                            let chunk = f.chunk_bytes.max(1);
                            let mut sent = 0usize;
                            while sent < limit {
                                let n = chunk.min(limit - sent);
                                wr.write_all(&payload[sent..sent + n]).await?;
                                wr.flush().await?;
                                sent += n;
                                if sent < limit && !f.chunk_delay.is_zero() {
                                    tokio::time::sleep(f.chunk_delay).await;
                                }
                            }
                            if f.drop_after.is_some() {
                                // 截断/断线：不发收尾行，直接关闭连接。
                                return Ok(());
                            }
                            if f.stall_after.is_some() {
                                // 声明未收齐且无进展：保持连接静默，等客户端空闲超时。
                                tokio::time::sleep(Duration::from_secs(15)).await;
                                return Ok(());
                            }
                            wr.write_all(b")\r\n").await?;
                            continue;
                        }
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
                        let mut header = format!(
                            "From: {}\r\nTo: {}\r\nSubject: {}\r\nMessage-ID: {}\r\n",
                            m.from, m.to, m.subject, m.message_id
                        );
                        for h in &m.extra_headers {
                            header.push_str(h);
                            header.push_str("\r\n");
                        }
                        header.push_str("\r\n");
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
                                    "* {seq} FETCH (UID {} FLAGS () INTERNALDATE \"{} 00:00:00 +0000\" {} BODY[HEADER] {{{}}}\r\n",
                                    m.uid,
                                    crate::imap::imap_date_from_days(m.internaldate_days),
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
                    // 开发阶段 sync_op 回放：UID STORE <uid> (FLAGS.SILENT (...))——
                    // mock 不维护远端 flags 态，记录命令即回 OK（断言走 commands() 命令序列）
                    wr.write_all(format!("{tag} OK STORE completed\r\n").as_bytes()).await?;
                } else if upper.starts_with("COPY") {
                    // 相关改进⑪（开发阶段 追加）：UID COPY <uid> "dst"——回 COPYUID
                    // （UIDPLUS；dst uid = uidvalidity*1000+序列，供回放 uid 回写断言）
                    // 开发阶段 F2 补全：① COPY 拒绝注入（copy_reject_uid 命中 → QQ 反垃圾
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
                    // 相关改进：COPY 响应延迟注入（本地先行验证后台未完成）。
                    let delay = *cfg.copy_delay_ms.lock().expect("copy delay lock");
                    if let Some(ms) = delay {
                        if ms > 0 {
                            tokio::time::sleep(Duration::from_millis(ms)).await;
                        }
                    }
                    // 相关改进：COPY 硬失败注入（区别于 stale 文案）。
                    let fail_uid = *cfg.copy_fail_uid.lock().expect("copy fail lock");
                    if fail_uid == Some(src_uid) {
                        wr.write_all(
                            format!("{tag} NO [OVERQUOTA] Mailbox is full\r\n").as_bytes(),
                        )
                        .await?;
                        continue;
                    }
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
                // 相关改进：APPEND 失败预算注入（服务器原文拒绝，连接保持）。
                let budget_ok = cfg
                    .append_fail_budget
                    .fetch_update(
                        std::sync::atomic::Ordering::SeqCst,
                        std::sync::atomic::Ordering::SeqCst,
                        |n| n.checked_sub(1),
                    )
                    .is_ok();
                if budget_ok {
                    wr.write_all(format!("{tag} NO [OVERQUOTA] Mailbox is full\r\n").as_bytes())
                        .await?;
                    continue;
                }
                // 相关改进：APPENDUID 递增（跨连接共享；每次 APPEND 唯一新 uid）。
                let seq = cfg.append_uid_counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let uid = cfg.uidvalidity * 1000 + 100 + seq + 1;
                wr.write_all(format!("{tag} OK [APPENDUID {} {uid}] APPEND completed\r\n", cfg.uidvalidity).as_bytes()).await?;
            }
            "CREATE" => {
                // 相关改进⑪（开发阶段 追加）：记录 + 失败注入预算（项目负责人 双副本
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
    /// RCPT 拒绝注入（共享句柄——运行期可改，开发阶段 重试链测试用；None = 不拒）。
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

/// 机制可配版本（相关改进：仅 LOGIN（QQ 式）/ 仅 PLAIN / 无 AUTH 三场景 fixture）。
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
        } else if upper.starts_with("AUTH XOAUTH2") {
            // RFC 7628 §3.2：单行 initial response `AUTH XOAUTH2 <b64>`；
            // 成功 235；失败必须先回 334 + base64 错误详情，等客户端送空行，再回 535。
            use base64::Engine as _;
            if !mechs.iter().any(|m| m == "XOAUTH2") {
                wr.write_all(b"504 5.5.4 mechanism not advertised\r\n").await?;
                continue;
            }
            let b64 = s.split_whitespace().nth(2).unwrap_or("");
            let payload = String::from_utf8_lossy(
                &base64::engine::general_purpose::STANDARD.decode(b64).unwrap_or_default(),
            )
            .into_owned();
            let ok = match &auth {
                None => !payload.is_empty(),
                Some((u, tok)) => payload == format!("user={u}\x01auth=Bearer {tok}\x01\x01"),
            };
            if ok {
                authed = true;
                wr.write_all(b"235 2.7.0 accepted\r\n").await?;
            } else {
                let err_b64 = base64::engine::general_purpose::STANDARD.encode(
                    br#"{"status":"401","schemes":"bearer","scope":"https://mail.google.com/"}"#,
                );
                wr.write_all(format!("334 {err_b64}\r\n").as_bytes()).await?;
                // 客户端须送空行终止 SASL 交换（RFC 7628 §3.2.3）
                let mut abort = Vec::new();
                reader.read_until(b'\n', &mut abort).await?;
                record(&commands, String::from_utf8_lossy(&abort).trim_end());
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

/// RFC 3501 sequence-set 子集 → 闭区间列表：`3,5,6` / `3:5` / `1:*` / `*`。
/// `*` 取该夹最大 UID（空夹按 1）。
fn parse_uid_set(spec: &str, max_uid: u32) -> Vec<(u32, u32)> {
    let star = if max_uid == 0 { 1 } else { max_uid };
    let mut out = Vec::new();
    for part in spec.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if let Some((a, b)) = part.split_once(':') {
            let (Some(a), Some(b)) = (parse_uid_token(a, star), parse_uid_token(b, star)) else {
                continue;
            };
            if a <= b {
                out.push((a, b));
            } else {
                out.push((b, a));
            }
        } else if let Some(u) = parse_uid_token(part, star) {
            out.push((u, u));
        }
    }
    out
}

fn parse_uid_token(tok: &str, star: u32) -> Option<u32> {
    let t = tok.trim();
    if t == "*" {
        Some(star)
    } else {
        t.parse::<u32>().ok()
    }
}

fn uid_in_ranges(uid: u32, ranges: &[(u32, u32)]) -> bool {
    ranges.iter().any(|(a, b)| uid >= *a && uid <= *b)
}

/// 便捷：创建带 2 封中文/英文混排 mock 邮件的标准 fixture。
pub fn default_mock_messages() -> Vec<MockMessage> {
    vec![
        MockMessage::new(1, "登录确认", "no-reply@example.test", "me@local.test", "您的验证码是482913"),
        MockMessage::new(2, "Weekly report", "boss@example.test", "me@local.test", "hello body"),
    ]
}

// ── POP3 mock（相关改进：POP3 客户端 / Pop3SyncEngine 联调）────────────
//
// 覆盖 RFC 1939 命令面：greeting / CAPA / USER / PASS / AUTH XOAUTH2 / STAT /
// LIST / UIDL / RETR / TOP / DELE / RSET / NOOP / QUIT。
// 多行响应一律按 §3 编码：行首 `.` 双写 + 单独一行 `.` 终止（客户端必须反转义）。
// TLS：mock 不做真握手（无证书）；STLS 只回协议文本，`stls_ok=true` 时回 `+OK`
// 随即关闭连接——客户端会照常发起 rustls 握手并失败，测试据此断言「升级发生在
// STLS 应答之后」。真实 TLS 链路由 `jmail-crypto::tls` 单测与真机验收覆盖。

/// mock 的一封 POP3 邮件（整封原文，含头）。
#[derive(Debug, Clone)]
pub struct MiniPop3Message {
    pub uidl: String,
    pub raw: Vec<u8>,
}

impl MiniPop3Message {
    /// 标准构造：头（From/To/Subject/Date/Message-ID/MIME）+ 空行 + 纯文本正文。
    pub fn new(uidl: &str, subject: &str, from: &str, to: &str, date: &str, body: &str) -> Self {
        let raw = format!(
            "Return-Path: <{from}>\r\n\
             From: {from}\r\n\
             To: {to}\r\n\
             Subject: {subject}\r\n\
             Date: {date}\r\n\
             Message-ID: <{uidl}@mock.local>\r\n\
             MIME-Version: 1.0\r\n\
             Content-Type: text/plain; charset=utf-8\r\n\
             Content-Transfer-Encoding: 8bit\r\n\
             \r\n\
             {body}\r\n"
        )
        .into_bytes();
        Self { uidl: uidl.to_string(), raw }
    }

    /// 任意自定义原文（dot-stuffing / 无正文 / 畸形头等边界用例）。
    pub fn with_raw(uidl: &str, raw: impl Into<Vec<u8>>) -> Self {
        Self { uidl: uidl.to_string(), raw: raw.into() }
    }

    pub fn size(&self) -> u64 {
        self.raw.len() as u64
    }
}

/// mini POP3 服务器配置。
#[derive(Debug, Clone)]
pub struct MiniPop3Config {
    pub username: String,
    /// PASS 接受的口令。
    pub password: String,
    /// AUTH XOAUTH2 接受的 access token（None = 仍宣告 XOAUTH2 但一律拒绝）。
    pub token: Option<String>,
    pub messages: Vec<MiniPop3Message>,
    /// CAPA 是否宣告 STLS。
    pub advertise_stls: bool,
    /// 收到 STLS 的应答：true = `+OK` 后关闭连接（客户端被迫真握手而失败）；
    /// false = `-ERR`（测「STLS 被拒」分支）。
    pub stls_ok: bool,
}

impl MiniPop3Config {
    pub fn new(username: &str, password: &str, messages: Vec<MiniPop3Message>) -> Self {
        Self {
            username: username.to_string(),
            password: password.to_string(),
            token: None,
            messages,
            advertise_stls: false,
            stls_ok: true,
        }
    }
    pub fn with_token(mut self, token: &str) -> Self {
        self.token = Some(token.to_string());
        self
    }
    pub fn with_stls(mut self, advertise: bool, ok: bool) -> Self {
        self.advertise_stls = advertise;
        self.stls_ok = ok;
        self
    }
}

/// mini POP3 服务器句柄。
pub struct MiniPop3 {
    pub addr: SocketAddr,
    /// 客户端命令记录（小写判定/顺序断言用；原文保留）。
    pub commands: Arc<Mutex<Vec<String>>>,
    /// AUTH XOAUTH2 收到的载荷（base64 解码后原文，逐字节校验用）。
    pub auth_payloads: Arc<Mutex<Vec<String>>>,
}

impl MiniPop3 {
    pub fn commands(&self) -> Vec<String> {
        self.commands.lock().expect("pop3 cmd lock").clone()
    }
    pub fn auth_payloads(&self) -> Vec<String> {
        self.auth_payloads.lock().expect("pop3 auth lock").clone()
    }
}

pub async fn spawn_mini_pop3(cfg: MiniPop3Config) -> MiniPop3 {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.expect("bind mock pop3");
    let addr = listener.local_addr().expect("local addr");
    let commands: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let payloads: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let commands_clone = commands.clone();
    let payloads_clone = payloads.clone();
    tokio::spawn(async move {
        loop {
            let Ok((sock, _)) = listener.accept().await else { break };
            let cfg = cfg.clone();
            let commands = commands_clone.clone();
            let payloads = payloads_clone.clone();
            tokio::spawn(async move {
                let _ = serve_pop3(sock, cfg, commands, payloads).await;
            });
        }
    });
    MiniPop3 { addr, commands, auth_payloads: payloads }
}

/// RFC 1939 §3 多行编码：行首 `.` 双写，末行后补单独 `.`。
fn pop3_encode_multiline(payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 8);
    for seg in payload.split_inclusive(|b| *b == b'\n') {
        if seg.first() == Some(&b'.') {
            out.push(b'.');
        }
        out.extend_from_slice(seg);
        if !seg.ends_with(b"\n") {
            out.extend_from_slice(b"\r\n");
        }
    }
    if !out.ends_with(b"\n") {
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(b".\r\n");
    out
}

/// 头段/正文段切分（mock 侧 TOP 用；与客户端 `pop3::split_header_body` 独立实现）。
fn pop3_split_header(raw: &[u8]) -> (&[u8], &[u8]) {
    if let Some(i) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
        return (&raw[..i], &raw[i + 4..]);
    }
    (raw, &raw[raw.len()..])
}

async fn serve_pop3(
    sock: TcpStream,
    cfg: MiniPop3Config,
    commands: Arc<Mutex<Vec<String>>>,
    payloads: Arc<Mutex<Vec<String>>>,
) -> std::io::Result<()> {
    let (rd, mut wr) = sock.into_split();
    let mut reader = BufReader::new(rd);
    wr.write_all(b"+OK Jmail mock POP3 ready\r\n").await?;
    let record = |c: &Arc<Mutex<Vec<String>>>, line: &str| {
        c.lock().expect("pop3 cmd lock").push(line.to_string());
    };
    let mut user_ok = false;
    let mut authed = false;
    let count = cfg.messages.len() as u32;
    let total: u64 = cfg.messages.iter().map(|m| m.size()).sum();
    loop {
        let mut line = Vec::new();
        if reader.read_until(b'\n', &mut line).await? == 0 {
            break;
        }
        let s = String::from_utf8_lossy(&line).trim_end().to_string();
        record(&commands, &s);
        let mut parts = s.split_whitespace();
        let cmd = parts.next().unwrap_or("").to_ascii_uppercase();
        let arg = parts.next().unwrap_or("");
        match cmd.as_str() {
            "CAPA" => {
                let mut caps = String::from("+OK capability list follows\r\nTOP\r\nUSER\r\nUIDL\r\n");
                if cfg.advertise_stls {
                    caps.push_str("STLS\r\n");
                }
                caps.push_str(".\r\n");
                wr.write_all(caps.as_bytes()).await?;
            }
            "USER" => {
                user_ok = arg == cfg.username;
                if user_ok {
                    wr.write_all(b"+OK user accepted\r\n").await?;
                } else {
                    wr.write_all(b"-ERR no such user\r\n").await?;
                }
            }
            "PASS" => {
                if user_ok && arg == cfg.password {
                    authed = true;
                    wr.write_all(b"+OK mailbox locked and ready\r\n").await?;
                } else {
                    wr.write_all(b"-ERR [AUTH] invalid credentials\r\n").await?;
                }
            }
            "AUTH" => {
                if !arg.eq_ignore_ascii_case("XOAUTH2") {
                    wr.write_all(b"-ERR unsupported mechanism\r\n").await?;
                    continue;
                }
                // RFC 5034：续行 `+ `，客户端送 base64 载荷
                wr.write_all(b"+ \r\n").await?;
                let mut pl = Vec::new();
                if reader.read_until(b'\n', &mut pl).await? == 0 {
                    break;
                }
                let b64 = String::from_utf8_lossy(&pl).trim_end().to_string();
                record(&commands, &b64);
                use base64::Engine as _;
                let decoded = base64::engine::general_purpose::STANDARD
                    .decode(b64.trim())
                    .unwrap_or_default();
                let text = String::from_utf8_lossy(&decoded).into_owned();
                payloads.lock().expect("pop3 auth lock").push(text.clone());
                let want = cfg
                    .token
                    .as_ref()
                    .map(|t| format!("user={}\x01auth=Bearer {t}\x01\x01", cfg.username));
                if want.as_deref() == Some(text.as_str()) {
                    authed = true;
                    wr.write_all(b"+OK authenticated\r\n").await?;
                } else {
                    wr.write_all(b"-ERR [AUTH] invalid token\r\n").await?;
                }
            }
            "STLS" => {
                if !cfg.advertise_stls {
                    wr.write_all(b"-ERR STLS not supported\r\n").await?;
                    continue;
                }
                if cfg.stls_ok {
                    // 回应后立刻关闭：客户端会在此发起 rustls 握手并失败（测试断言点）
                    wr.write_all(b"+OK begin TLS negotiation\r\n").await?;
                    wr.flush().await.ok();
                    return Ok(());
                }
                wr.write_all(b"-ERR TLS unavailable (mock)\r\n").await?;
            }
            "STAT" if authed => {
                wr.write_all(format!("+OK {count} {total}\r\n").as_bytes()).await?;
            }
            "LIST" if authed => {
                if arg.is_empty() {
                    let mut out = format!("+OK {count} messages ({total} octets)\r\n");
                    for (i, m) in cfg.messages.iter().enumerate() {
                        out.push_str(&format!("{} {}\r\n", i + 1, m.size()));
                    }
                    out.push_str(".\r\n");
                    wr.write_all(out.as_bytes()).await?;
                } else {
                    match arg.parse::<usize>().ok().and_then(|n| cfg.messages.get(n.wrapping_sub(1))) {
                        Some(m) => {
                            wr.write_all(format!("+OK {arg} {}\r\n", m.size()).as_bytes()).await?
                        }
                        None => wr.write_all(b"-ERR no such message\r\n").await?,
                    }
                }
            }
            "UIDL" if authed => {
                if arg.is_empty() {
                    let mut out = String::from("+OK unique-id listing follows\r\n");
                    for (i, m) in cfg.messages.iter().enumerate() {
                        out.push_str(&format!("{} {}\r\n", i + 1, m.uidl));
                    }
                    out.push_str(".\r\n");
                    wr.write_all(out.as_bytes()).await?;
                } else {
                    match arg.parse::<usize>().ok().and_then(|n| cfg.messages.get(n.wrapping_sub(1))) {
                        Some(m) => {
                            wr.write_all(format!("+OK {arg} {}\r\n", m.uidl).as_bytes()).await?
                        }
                        None => wr.write_all(b"-ERR no such message\r\n").await?,
                    }
                }
            }
            "RETR" if authed => {
                match arg.parse::<usize>().ok().and_then(|n| cfg.messages.get(n.wrapping_sub(1))) {
                    Some(m) => {
                        let mut out = format!("+OK {} octets\r\n", m.size()).into_bytes();
                        out.extend_from_slice(&pop3_encode_multiline(&m.raw));
                        wr.write_all(&out).await?;
                    }
                    None => wr.write_all(b"-ERR no such message\r\n").await?,
                }
            }
            "TOP" if authed => {
                let n = arg.parse::<usize>().ok();
                let lines: usize = parts.next().and_then(|k| k.parse().ok()).unwrap_or(0);
                match n.and_then(|i| cfg.messages.get(i.wrapping_sub(1))) {
                    Some(m) => {
                        let (head, body) = pop3_split_header(&m.raw);
                        let mut payload = head.to_vec();
                        payload.extend_from_slice(b"\r\n\r\n");
                        for (i, seg) in body.split_inclusive(|b| *b == b'\n').enumerate() {
                            if i >= lines {
                                break;
                            }
                            payload.extend_from_slice(seg);
                        }
                        let mut out = String::from("+OK top follows\r\n").into_bytes();
                        out.extend_from_slice(&pop3_encode_multiline(&payload));
                        wr.write_all(&out).await?;
                    }
                    None => wr.write_all(b"-ERR no such message\r\n").await?,
                }
            }
            "DELE" if authed => {
                wr.write_all(b"+OK message deleted (mock)\r\n").await?;
            }
            "RSET" if authed => {
                wr.write_all(b"+OK maildrop has been reset\r\n").await?;
            }
            "NOOP" => {
                wr.write_all(b"+OK\r\n").await?;
            }
            "QUIT" => {
                wr.write_all(b"+OK bye\r\n").await?;
                break;
            }
            _ => {
                wr.write_all(b"-ERR unsupported or unauthenticated command\r\n").await?;
            }
        }
    }
    Ok(())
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
