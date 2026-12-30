//! # jmail-protocol
//!
//! 协议适配器层（协议栈）：`MailProvider` 统一"资源 + 变更流 + 批量变更"语义。
//! 开发阶段：自建 IMAP 客户端状态机（tokio + rustls 强校验，传输安全 无校验开关）+ 响应解析器
//! （字面量 `{n}`、多行）+ SMTP（EHLO/STARTTLS/AUTH 协商 LOGIN 优先于 PLAIN/SIZE/退避 ≤5 次，07 §5）+
//! XOAUTH2 SASL 构造（07 §6）。
//! 相关改进：补 POP3 兼容通道（`pop3.rs`，07 §4：隐式 TLS/STLS + UIDL/TOP/RETR）
//! 与 OAuth2 授权码 + PKCE + 刷新客户端（`oauth2.rs`，07 §6）。Gmail API/JMAP 为后续里程碑。
//!
//! TLS：`jmail-crypto::tls` 连接器（webpki-roots，强校验硬下线）；明文仅显式配置
//! （测试 fixture / 用户红色警示项），OAuth 账户在门面层硬禁明文（07 §8.3）。

pub mod imap;
pub mod imap_parser;
pub mod oauth2;
pub mod pop3;
pub mod proxy_tunnel;
pub mod smtp;
#[cfg(any(test, feature = "test-mocks"))]
pub mod testmock;
#[cfg(test)]
mod mock_tests;
#[cfg(test)]
mod pop3_mock_tests;


use async_trait::async_trait;
use jmail_model::{Address, Security, SpecialUse};
use std::time::Duration;

/// 服务器能力位（账户级缓存，07 §3.1）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Capabilities {
    pub condstore: bool,
    pub qresync: bool,
    pub idle: bool,
    pub special_use: bool,
    pub uidplus: bool,
    pub literal_plus: bool,
    pub starttls_seen: bool,
}

impl Capabilities {
    pub fn from_list(caps: &[String]) -> Self {
        let up = |s: &str| s.to_ascii_uppercase();
        Self {
            condstore: caps.iter().any(|c| up(c).contains("CONDSTORE")),
            qresync: caps.iter().any(|c| up(c).contains("QRESYNC")),
            idle: caps.iter().any(|c| up(c).contains("IDLE")),
            special_use: caps.iter().any(|c| up(c).contains("SPECIAL-USE")),
            uidplus: caps.iter().any(|c| up(c).contains("UIDPLUS")),
            literal_plus: caps.iter().any(|c| up(c).contains("LITERAL+")),
            starttls_seen: caps.iter().any(|c| up(c) == "STARTTLS"),
        }
    }
}

/// 提供方类别（TEXT 落库语义与 `jmail_model::Provider` 对齐）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderKind {
    Imap,
    Pop3,
    Smtp,
    GmailApi,
    Jmap,
}

/// 协议层错误（开发阶段：带类别的枚举；`last_error` 落库走 Display 文本）。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProtocolError {
    #[error("io: {0}")]
    Io(String),
    /// 相关改进：对端 EOF / 连接被重置/断开（区别于本地其它 io 错误）。
    /// 同步引擎据此及一般单夹错误重连后继续其余文件夹。
    #[error("连接已关闭: {0}")]
    ConnectionClosed(String),
    #[error("协议响应异常: {0}")]
    Proto(String),
    #[error("认证失败: {0}")]
    Auth(String),
    #[error("tls: {0}")]
    Tls(String),
    #[error("超时: {0}")]
    Timeout(String),
    #[error("不支持: {0}")]
    Unsupported(String),
    #[error("超过服务器限制: {0}")]
    Limit(String),
    #[error("目标不存在: {0}")]
    NotFound(String),
}

impl ProtocolError {
    pub fn io(e: impl std::fmt::Display) -> Self {
        Self::Io(e.to_string())
    }

    /// 相关改进：按 io::ErrorKind 区分 EOF/断线（ConnectionClosed）与
    /// 其它本地 io 错误（Io）。对端读 0 字节（UnexpectedEof）、连接重置/中止、
    /// 管道破裂、未连接均归为断线。
    pub fn from_io(e: std::io::Error) -> Self {
        use std::io::ErrorKind;
        match e.kind() {
            ErrorKind::UnexpectedEof
            | ErrorKind::ConnectionReset
            | ErrorKind::ConnectionAborted
            | ErrorKind::BrokenPipe
            | ErrorKind::NotConnected => Self::ConnectionClosed(e.to_string()),
            _ => Self::Io(e.to_string()),
        }
    }

    /// 是否为可经重连恢复的对端断线类错误。
    pub fn is_connection_closed(&self) -> bool {
        matches!(self, Self::ConnectionClosed(_))
    }
}

/// LIST 结果（文件夹；special_use 从属性推断）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteFolder {
    pub name: String,
    pub attrs: Vec<String>,
    pub special_use: Option<SpecialUse>,
    /// RFC 3501 LIST 返回的层级分隔符；`None` = NIL（无层级，全部为根夹）。
    /// 逐账号由 LIST 响应给出，不得写死 `.` 或 `/`。
    pub delimiter: Option<String>,
    /// LIST 返回的 `\Exists` 形态极少；多数服务器由 SELECT 给出，保持 Option。
    pub exists: Option<u32>,
}

impl RemoteFolder {
    /// `\Noselect`：节点保留在树中但不可 SELECT、不得参与抓取。
    pub fn is_selectable(&self) -> bool {
        !self
            .attrs
            .iter()
            .any(|a| a.eq_ignore_ascii_case("\\Noselect"))
    }

    /// `\Noinferiors`：不得再有子文件夹（仅提示/约束，仍可 SELECT）。
    pub fn is_noinferiors(&self) -> bool {
        self.attrs
            .iter()
            .any(|a| a.eq_ignore_ascii_case("\\Noinferiors"))
    }
}

/// SELECT 结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectedFolder {
    pub exists: u32,
    pub uidvalidity: u32,
    pub uidnext: u32,
    pub highest_modseq: Option<u64>,
    pub read_only: bool,
}

/// IMAP ENVELOPE 投影（地址复用 `jmail_model::Address`）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Envelope {
    pub date: Option<String>,
    pub subject: Option<String>,
    pub from: Vec<Address>,
    pub sender: Vec<Address>,
    pub reply_to: Vec<Address>,
    pub to: Vec<Address>,
    pub cc: Vec<Address>,
    pub bcc: Vec<Address>,
    pub in_reply_to: Option<String>,
    pub message_id: Option<String>,
}

/// UID FETCH 结果（先头后体：envelope/header 一批，body 单独拉）。
#[derive(Debug, Clone, Default)]
pub struct FetchedMessage {
    pub uid: u32,
    pub seq: u32,
    pub flags: Vec<String>,
    pub internal_date: Option<String>,
    pub envelope: Option<Envelope>,
    pub header: Option<Vec<u8>>,
    pub body: Option<Vec<u8>>,
    pub size: Option<u64>,
}

/// IDLE 通道事件（07 §3.3：EXISTS→增量拉取；FLAGS→modseq 校正；EXPUNGE→orphaned/删除）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdleEvent {
    Exists(u32),
    Expunge(u32),
    FlagsChanged,
    /// 达到 max_wait 无事件（服务器安静；29 分钟预算到点即此态，调用方重连）。
    Quiet,
}

/// IDLE 重连退避（07 §3.3：1s/5s/15s/1m，封顶 5 分钟）。
pub fn idle_reconnect_backoff_ms(failures: u32) -> u64 {
    match failures {
        0 => 0,
        1 => 1_000,
        2 => 5_000,
        3 => 15_000,
        4 => 60_000,
        _ => 5 * 60_000,
    }
}

/// IDLE 主动重连预算（07 §3.3：29 分钟 DONE → 重认证 → 重发 IDLE）。
pub const IDLE_MAX_DURATION: Duration = Duration::from_secs(29 * 60);

/// 邮件提供方适配器 trait（协议栈 抽象；async-trait 保持 dyn 兼容，同步引擎泛型/对象皆可）。
#[async_trait]
pub trait MailProvider: Send {
    fn kind(&self) -> ProviderKind;
    /// P0（0.8.21）：注入取消旗标（可选能力，默认 no-op）。IMAP 实现在
    /// literal 读循环每个 chunk / 每次等待前检查：置位即中止读取、丢弃连接
    /// 并返回 `协议错误（…取消…）`，不留半读状态；未实现的提供方行为不变。
    fn set_cancel_flag(&mut self, _flag: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>) {}
    /// 连接（TLS/STARTTLS 序列 + 握手后 CAPABILITY 探测，07 §3.1）。
    async fn connect(&mut self) -> Result<Capabilities, ProtocolError>;
    /// LOGIN（口令/授权码，07 §6.3）。
    async fn login(&mut self, username: &str, secret: &str) -> Result<Capabilities, ProtocolError>;
    /// AUTHENTICATE XOAUTH2（07 §6.1/6.2）。
    async fn login_xoauth2(&mut self, username: &str, access_token: &str)
        -> Result<Capabilities, ProtocolError>;
    async fn list_folders(&mut self) -> Result<Vec<RemoteFolder>, ProtocolError>;
    async fn select(&mut self, folder: &str) -> Result<SelectedFolder, ProtocolError>;
    /// T2（相关改进 收信窗口生效）：首同步按时间窗口裁剪——
    /// `UID SEARCH SINCE <d-Mon-yyyy>` 求窗口内最小 UID；`None` = 窗口内无邮件。
    ///
    /// **可选能力**：默认实现返回 `Unsupported`，引擎据此**不裁剪**（回退封数
    /// 窗口 `first_sync_limit`）——因此未实现该方法的提供方（含所有测试替身）
    /// 行为与改造前逐字节一致（向后兼容）。增量同步按 last_uid 续拉，永不经此处。
    async fn first_uid_since(
        &mut self,
        folder: &str,
        since: &str,
    ) -> Result<Option<u32>, ProtocolError> {
        let _ = (folder, since);
        Err(ProtocolError::Unsupported("该提供方不支持 SINCE 时间窗口裁剪".into()))
    }
    /// 同步慢根因 A 修复：首同步 `SINCE` 窗口命中的 **UID 全集**（`UID SEARCH SINCE`
    /// 结果原样返回），引擎据此用 `UID FETCH 3,5,6` 集合抓取，不再取 min 后按
    /// `[min..max]` 连续区间抓窗外旧邮件。默认 Unsupported → 引擎回退旧口径。
    async fn uids_since(
        &mut self,
        folder: &str,
        since: &str,
    ) -> Result<Vec<u32>, ProtocolError> {
        let _ = (folder, since);
        Err(ProtocolError::Unsupported("该提供方不支持 SINCE UID 集合".into()))
    }
    /// 首同步全量窗口（window=0/≥36500）：`UID SEARCH ALL` 全量 UID 列表。
    /// 默认 Unsupported → 引擎回退封数窗口连续区间。增量路径不经此处。
    async fn all_uids(&mut self, folder: &str) -> Result<Vec<u32>, ProtocolError> {
        let _ = folder;
        Err(ProtocolError::Unsupported("该提供方不支持 UID 全量列表".into()))
    }
    /// 按显式 UID 集合批量取信封+头（`UID FETCH 3,5,6 (...)`）。默认逐 UID 退化。
    async fn fetch_uid_set(
        &mut self,
        folder: &str,
        uids: &[u32],
    ) -> Result<Vec<FetchedMessage>, ProtocolError> {
        let mut out = Vec::new();
        for &uid in uids {
            let mut msgs = self.fetch_uid_range(folder, uid, uid).await?;
            out.append(&mut msgs);
        }
        Ok(out)
    }
    /// 按显式 UID 集合批量取正文（`UID FETCH 3,5,6 (UID BODY.PEEK[TEXT])`）。
    /// 默认逐 UID 退化：仅「响应无正文」按缺失跳过，协议/超时错误照常上抛。
    async fn fetch_body_set(
        &mut self,
        folder: &str,
        uids: &[u32],
    ) -> Result<Vec<(u32, Vec<u8>)>, ProtocolError> {
        let mut out = Vec::new();
        for &uid in uids {
            match self.fetch_body(folder, uid).await {
                Ok(b) => out.push((uid, b)),
                Err(ProtocolError::NotFound(_)) => {}
                Err(ProtocolError::Proto(m)) if m.contains("响应未含 BODY") => {}
                Err(e) => return Err(e),
            }
        }
        Ok(out)
    }
    /// UID 窗口批量取（信封+头；正文经 `fetch_body` 按需，02 §5.2 先头后体）。
    async fn fetch_uid_range(
        &mut self,
        folder: &str,
        from_uid: u32,
        to_uid: u32,
    ) -> Result<Vec<FetchedMessage>, ProtocolError>;
    async fn fetch_envelope(&mut self, folder: &str, uid: u32) -> Result<FetchedMessage, ProtocolError>;
    /// BODY.PEEK[TEXT]（正文按需补抓，fetch_state header_only → full）。
    async fn fetch_body(&mut self, folder: &str, uid: u32) -> Result<Vec<u8>, ProtocolError>;
    /// 相关改进：BODY.PEEK[{part}] 按部件拉取（附件下载；part 空 = TEXT 全段）。
    async fn fetch_body_part(
        &mut self,
        folder: &str,
        uid: u32,
        part: &str,
    ) -> Result<Vec<u8>, ProtocolError>;
    /// UID 窗口批量正文（开发阶段 首同步批量化，缺口 #9：500 封 500 RTT → 1 RTT/批）。
    /// 返回 (uid, BODY[TEXT] 字节) 列表；窗口内无正文的条目不出现在结果中。
    async fn fetch_body_range(
        &mut self,
        folder: &str,
        from_uid: u32,
        to_uid: u32,
    ) -> Result<Vec<(u32, Vec<u8>)>, ProtocolError>;
    /// 单轮 IDLE：等待 untagged 事件或超时；事件/超时后自动 DONE 收尾（07 §3.3）。
    async fn idle_once(&mut self, folder: &str, max_wait: Duration) -> Result<IdleEvent, ProtocolError>;
    /// APPEND（Sent 副本；UIDPLUS 返回 APPENDUID，失败后台重试不阻塞发送，07 §5）。
    async fn append(&mut self, folder: &str, mime: &[u8], flags: &str) -> Result<u32, ProtocolError>;
    /// 开发阶段 相关改进：CREATE 文件夹（远端；名称为完整路径 IMAP UTF-7 原样）。
    async fn create_folder(&mut self, folder: &str) -> Result<(), ProtocolError>;
    /// 开发阶段 相关改进：RENAME（远端）。
    async fn rename_folder(&mut self, from: &str, to: &str) -> Result<(), ProtocolError>;
    /// 开发阶段 相关改进：DELETE（远端；服务器侧拒绝为准）。
    async fn delete_folder(&mut self, folder: &str) -> Result<(), ProtocolError>;
    /// 开发阶段 相关改进：UID COPY（转移——源服务器复制到目标文件夹；返回是否成功）。
    async fn copy_uid(&mut self, from: &str, uid: u32, to: &str) -> Result<(), ProtocolError>;
    /// 相关改进⑪（开发阶段 追加）：UID COPY + COPYUID 解析（RFC 4315）——
    /// sync 回放 move/copy_message 意图用。默认实现退化 copy_uid（无 UIDPLUS
    /// 假设 → (0,0)，调用方回退 uid 不回写路径）；ImapClient 委托固有方法供
    /// 真实 (uidvalidity, uid)。
    async fn copy_uid_with_copyuid(
        &mut self,
        from: &str,
        uid: u32,
        to: &str,
    ) -> Result<(u32, u32), ProtocolError> {
        self.copy_uid(from, uid, to).await.map(|_| (0, 0))
    }
    /// 开发阶段 相关改进：EXPUNGE（CLOSE 语义——物理删除带 \Deleted 的消息并退出选中态）。
    async fn expunge_folder(&mut self, folder: &str) -> Result<(), ProtocolError>;
    /// 开发阶段 相关改进：UID STORE 批量置标志（如 `+FLAGS.SILENT (\Seen)`）——
    /// 全部已读 = `1:*`。返回受影响条数（服务器 UNSEEN 差值不可靠时返回 0 占位）。
    async fn store_flags(&mut self, folder: &str, uid_set: &str, query: &str) -> Result<(), ProtocolError>;
    async fn logout(&mut self) -> Result<(), ProtocolError>;
}

/// SASL PLAIN（IMAP/SMTP 共用）：base64("\0user\0pass")。
pub fn sasl_plain(username: &str, password: &str) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD
        .encode(format!("\x00{username}\x00{password}"))
}

/// SASL XOAUTH2（07 §6.1）：base64("user=<email>\x01auth=Bearer <tok>\x01\x01")。
pub fn sasl_xoauth2(username: &str, access_token: &str) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(format!(
        "user={username}\x01auth=Bearer {access_token}\x01\x01"
    ))
}

/// 开发阶段 相关改进：极简 HTTPS GET（rustls webpki-roots 强校验，端到端加密 同源；
/// 升级探测 latest.json 拉取专用——只读、单请求、HTTP/1.1、无重定向）。
/// 非 200 或网络失败 → Err（前端静默降级口径）。
pub async fn https_get(url: &str) -> Result<String, ProtocolError> {
    https_get_with_tls_policy(url, false).await
}

/// debug 私网 TLS 例外（项目评审）：仅当 `allow_insecure_debug_tls=true`
/// **且**目标 host 解析出的**全部**地址落在私网/回环段（RFC1918/127.0.0.1/::1 等，
/// 判定复用 `ip_is_private`）时，走跳过证书校验的 rustls danger verifier（联测
/// 自签证书端点专用）。非私网目标即使 true 也**拒绝**（防滥用）；`false` 与
/// `https_get` 完全同路径（release 字节语义零变化；传输安全/v0.1k 选型不推翻）。
pub async fn https_get_with_tls_policy(
    url: &str,
    allow_insecure_debug_tls: bool,
) -> Result<String, ProtocolError> {
    use jmail_crypto::tls::connector as tls_connector;
    use rustls_pki_types::ServerName;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| ProtocolError::Proto("升级探测仅支持 https".into()))?;
    let (host, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let host = host.split('@').next().unwrap_or(host);
    let (host_only, port) = match host.rsplit_once(':') {
        Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) => {
            (h, p.parse::<u16>().unwrap_or(443))
        }
        _ => (host, 443),
    };
    // debug 例外门控：解析后逐地址判私网/回环（任一地址为公网即整轮拒绝；
    // 解析结果直接传递给连接阶段，不做二次 DNS）
    let tcp = if allow_insecure_debug_tls {
        let addrs = debug_tls_resolve_all(host_only, port).await?;
        if !addrs.iter().all(|a| ip_is_private(a.ip())) {
            return Err(ProtocolError::Proto(format!(
                "debug TLS 例外被拒：目标 {host_only} 含非私网/回环地址（防滥用门控）"
            )));
        }
        let mut last: Option<ProtocolError> = None;
        let mut got: Option<tokio::net::TcpStream> = None;
        for a in addrs {
            match tokio::net::TcpStream::connect(a).await {
                Ok(s) => {
                    got = Some(s);
                    break;
                }
                Err(e) => last = Some(ProtocolError::io(e)),
            }
        }
        got.ok_or_else(|| {
            last.unwrap_or_else(|| ProtocolError::Proto("私网目标无可用地址".into()))
        })?
    } else {
        tokio::net::TcpStream::connect((host_only, port))
            .await
            .map_err(ProtocolError::io)?
    };
    let sni = ServerName::try_from(host_only.to_string())
        .map_err(|_| ProtocolError::Tls("SNI 主机名非法".into()))?;
    let mut tls = if allow_insecure_debug_tls {
        jmail_crypto::tls::debug_insecure_connector()
            .connect(sni, tcp)
            .await
            .map_err(|e| ProtocolError::Tls(e.to_string()))?
    } else {
        tls_connector()
            .connect(sni, tcp)
            .await
            .map_err(|e| ProtocolError::Tls(e.to_string()))?
    };
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host_only}\r\nUser-Agent: Jmail-Updater\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    );
    tls.write_all(req.as_bytes()).await.map_err(ProtocolError::io)?;
    tls.flush().await.map_err(ProtocolError::io)?;
    let mut buf = Vec::new();
    tls.read_to_end(&mut buf).await.map_err(ProtocolError::io)?;
    let text = String::from_utf8_lossy(&buf);
    // 拆头/体（\r\n\r\n）；chunked 简化：静态 CDN 通常 identity——报告注明
    let body = text
        .split("\r\n\r\n")
        .nth(1)
        .ok_or_else(|| ProtocolError::Proto("HTTP 响应缺 body".into()))?
        .to_string();
    Ok(body)
}

/// 极简 HTTPS POST（JSON 体；统计/反馈上报专用——单请求、HTTP/1.1、无重定向，
/// TLS 策略与 [`https_get`] 完全同源：rustls + webpki-roots 强校验，v0.1k 不推翻）。
/// 非 2xx 或网络失败 → Err（调用方 fail-silent 口径）。
pub async fn https_post_json(url: &str, json_body: &str) -> Result<String, ProtocolError> {
    use jmail_crypto::tls::connector as tls_connector;
    use rustls_pki_types::ServerName;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| ProtocolError::Proto("上报仅支持 https".into()))?;
    let (host, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let host = host.split('@').next().unwrap_or(host);
    let (host_only, port) = match host.rsplit_once(':') {
        Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) => {
            (h, p.parse::<u16>().unwrap_or(443))
        }
        _ => (host, 443),
    };
    let tcp = tokio::net::TcpStream::connect((host_only, port))
        .await
        .map_err(ProtocolError::io)?;
    let sni = ServerName::try_from(host_only.to_string())
        .map_err(|_| ProtocolError::Tls("SNI 主机名非法".into()))?;
    let mut tls = tls_connector()
        .connect(sni, tcp)
        .await
        .map_err(|e| ProtocolError::Tls(e.to_string()))?;
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: {host_only}\r\nUser-Agent: Jmail-Stats\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{json_body}",
        json_body.len()
    );
    tls.write_all(req.as_bytes()).await.map_err(ProtocolError::io)?;
    tls.flush().await.map_err(ProtocolError::io)?;
    let mut buf = Vec::new();
    tls.read_to_end(&mut buf).await.map_err(ProtocolError::io)?;
    let text = String::from_utf8_lossy(&buf);
    let (head, body) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| ProtocolError::Proto("HTTP 响应缺 body".into()))?;
    let status = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    if !(200..300).contains(&status) {
        return Err(ProtocolError::Proto(format!("HTTP {status}")));
    }
    Ok(body.to_string())
}

/// debug 例外：host → 全部解析地址（字面量 IP 直接可解析，不依赖 DNS 服务）。
async fn debug_tls_resolve_all(
    host: &str,
    port: u16,
) -> Result<Vec<std::net::SocketAddr>, ProtocolError> {
    let host = strip_brackets(host);
    let addrs: Vec<std::net::SocketAddr> = tokio::net::lookup_host((host, port))
        .await
        .map_err(ProtocolError::io)?
        .collect();
    if addrs.is_empty() {
        return Err(ProtocolError::Proto(format!(
            "debug TLS 例外：域名解析无结果（{host}）"
        )));
    }
    Ok(addrs)
}

/// debug 私网 TLS 例外目标判定（纯门控，单测锚点）：host 解析出的**全部**地址
/// 均在私网/回环段（`ip_is_private`，含 RFC1918/127/8/::1/IPv4-mapped）才返回
/// true；任一地址为公网 → false（解析失败 → false，保守拒绝）。
pub async fn debug_tls_target_is_private(host: &str, port: u16) -> bool {
    match debug_tls_resolve_all(host, port).await {
        Ok(addrs) => !addrs.is_empty() && addrs.iter().all(|a| ip_is_private(a.ip())),
        Err(_) => false,
    }
}

/// 开发阶段 开发阶段#4：图片代理限额（07 §13：10MB/15s；UA `Jmail/1.0 (+https://jmail.cn)`）。
pub const IMAGE_MAX_BYTES: usize = 10 * 1024 * 1024;
pub const IMAGE_TIMEOUT: Duration = Duration::from_secs(15);
pub const IMAGE_MAX_REDIRECTS: usize = 3;
pub const IMAGE_USER_AGENT: &str = "Jmail/1.0 (+https://jmail.cn)";

/// P1-12①：私网/保留地址判定（SSRF 第一道防线）。
///
/// 命中即拒：IPv4 10/8、172.16/12、192.168/16（`is_private`）、127/8（`is_loopback`）、
/// 169.254/16（`is_link_local`，云元数据 169.254.169.254 在此段）、0.0.0.0/8 与
/// 未指定地址、广播/文档/组播段、100.64/10（CGNAT）；IPv6 ::1、::、组播、
/// fc00::/7（ULA）、fe80::/10（链路本地）以及 IPv4-mapped 形式（`::ffff:127.0.0.1`）。
pub fn ip_is_private(ip: std::net::IpAddr) -> bool {
    use std::net::IpAddr;
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_documentation()
                || v4.is_multicast()
                || o[0] == 0
                || (o[0] == 100 && (64..=127).contains(&o[1]))
        }
        IpAddr::V6(v6) => {
            if let Some(m) = v6.to_ipv4_mapped() {
                return ip_is_private(IpAddr::V4(m));
            }
            let seg = v6.segments();
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (seg[0] & 0xfe00) == 0xfc00 // fc00::/7
                || (seg[0] & 0xffc0) == 0xfe80 // fe80::/10
        }
    }
}

/// 主机名 → 端口的上界（防止 URL 里塞进奇怪端口去探内网服务；非强制白名单）。
fn strip_brackets(host: &str) -> &str {
    host.strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(host)
}

/// P1-12①：解析主机 → 全部地址并**逐个**判私网（任一段命中即整轮拒绝，
/// 不做「取首个放行」——否则 DNS 轮询即可绕过）。字面量 IP 不走 DNS。
///
/// `allow_loopback` 仅供 `#[cfg(test)]` 的本地 fixture 服务器使用；生产入口
/// 恒为 false（回环地址同样拒绝——127/8 是 SSRF 的经典落点）。
async fn resolve_public_addrs(
    host: &str,
    port: u16,
    allow_loopback: bool,
) -> Result<Vec<std::net::SocketAddr>, ProtocolError> {
    let host = strip_brackets(host);
    let addrs: Vec<std::net::SocketAddr> = tokio::net::lookup_host((host, port))
        .await
        .map_err(ProtocolError::io)?
        .collect();
    if addrs.is_empty() {
        return Err(ProtocolError::Proto(format!("图片代理域名解析无结果: {host}")));
    }
    for a in &addrs {
        let ip = a.ip();
        let permitted = allow_loopback && ip.is_loopback();
        if !permitted && ip_is_private(ip) {
            return Err(ProtocolError::Proto(format!(
                "图片代理拒绝内网/保留地址（{host} → {ip}）：疑似 SSRF"
            )));
        }
    }
    Ok(addrs)
}

/// 逐地址尝试连接（全部已过私网判定；首个成功即用）。
async fn connect_public(addrs: &[std::net::SocketAddr]) -> Result<tokio::net::TcpStream, ProtocolError> {
    let mut last: Option<ProtocolError> = None;
    for a in addrs {
        match tokio::net::TcpStream::connect(a).await {
            Ok(s) => return Ok(s),
            Err(e) => last = Some(ProtocolError::io(e)),
        }
    }
    Err(last.unwrap_or_else(|| ProtocolError::Proto("图片代理无可用地址".into())))
}

/// URL scheme（http/https；其余 → Err）。
pub fn scheme_of(url: &str) -> Result<&'static str, ProtocolError> {
    if url.starts_with("https://") {
        Ok("https")
    } else if url.starts_with("http://") {
        Ok("http")
    } else {
        Err(ProtocolError::Proto("仅支持 http/https".into()))
    }
}

/// P1-12③：重定向目标解析 + **协议一致性**校验（纯函数，单测锚点）。
///
/// 只允许 http→http / https→https；`https → http` 降级与交叉升级一律拒绝。
/// 相对 Location 按当前 URL 的 scheme+host 拼绝对地址。
pub fn resolve_redirect(current: &str, location: &str) -> Result<String, ProtocolError> {
    let cur_scheme = scheme_of(current)?;
    let loc = location.trim();
    // 形如 `<scheme>://…` 但又不是 http(s) 的绝对目标（file://、gopher://、
    // javascript:// 等）**不得**按相对路径拼接（否则会被当成
    // `http://host/file:///etc/passwd` 这类怪路径继续请求），直接拒绝。
    if let Some((scheme, _)) = loc.split_once("://") {
        let s = scheme.to_ascii_lowercase();
        if s != "http" && s != "https" {
            return Err(ProtocolError::Proto(format!(
                "重定向目标协议不受支持（{s}://）：仅允许 http/https"
            )));
        }
    }
    let next = if loc.starts_with("http://") || loc.starts_with("https://") {
        loc.to_string()
    } else {
        let (scheme_host, _) = split_url(current)?;
        format!(
            "{scheme_host}{}",
            if loc.starts_with('/') { loc.to_string() } else { format!("/{loc}") }
        )
    };
    let next_scheme = scheme_of(&next)?;
    if next_scheme != cur_scheme {
        return Err(ProtocolError::Proto(format!(
            "重定向协议变更被拒（{cur_scheme} → {next_scheme}）：禁止降级/交叉跳转"
        )));
    }
    Ok(next)
}

/// 开发阶段 开发阶段#4：极简 HTTP(S) GET 字节版（图片代理专用）。http 明文 / https TLS
/// （rustls webpki-roots 强校验，端到端加密 同源，无关闭开关）；无 cookie jar；
/// Content-Length 与流式双限 10MB；整体 15s 超时；Location 重定向 ≤3。
/// 非 200 → Err（含状态码）；缺 Content-Length 时按流式上限兜底。
///
/// P1-12（SSRF 硬化，四道防线）：
/// ① 每跳解析出的**每个** IP 判私网/保留段（10/8、172.16/12、192.168/16、127/8、
///    169.254/16、::1、fc00::/7、fe80::/10、0.0.0.0/8 …）→ 命中直接拒，不发起连接；
/// ② 重定向**每跳**重新执行①（`open_http_target` 内部统一入口）；
/// ③ 只允许 http→http / https→https，禁 https→http 降级；
/// ④ DNS 解析 + TCP 连接 + TLS 握手全部纳入同一 15s deadline（旧实现只包了读写）。
pub async fn https_get_bytes(
    url: &str,
    max_bytes: usize,
    timeout: Duration,
) -> Result<Vec<u8>, ProtocolError> {
    get_bytes_with_policy(url, max_bytes, timeout, false).await
}

/// 测试专用入口（`#[cfg(test)]` 编译期存在，release 无此符号）：仅额外放行
/// **回环**地址，用于本地 fixture 服务器验证正常拉取 / 限额 / 重定向路径。
#[cfg(test)]
pub async fn https_get_bytes_fixture(
    url: &str,
    max_bytes: usize,
    timeout: Duration,
) -> Result<Vec<u8>, ProtocolError> {
    get_bytes_with_policy(url, max_bytes, timeout, true).await
}

async fn get_bytes_with_policy(
    url: &str,
    max_bytes: usize,
    timeout: Duration,
    allow_loopback: bool,
) -> Result<Vec<u8>, ProtocolError> {
    let mut current = url.to_string();
    for _redirect in 0..=IMAGE_MAX_REDIRECTS {
        // ④ 连接阶段（含 DNS 解析与 TLS 握手）与读写共享同一 deadline
        let opened = tokio::time::timeout(timeout, open_http_target(&current, allow_loopback)).await;
        let (stream, host_only, path) = match opened {
            Err(_) => return Err(ProtocolError::Proto("图片拉取超时（15s，连接阶段）".into())),
            Ok(Ok(v)) => v,
            Ok(Err(e)) => return Err(e),
        };
        let req = format!(
            "GET {path} HTTP/1.1\r\nHost: {host_only}\r\nUser-Agent: {IMAGE_USER_AGENT}\r\nAccept: image/*,*/*;q=0.8\r\nConnection: close\r\n\r\n"
        );
        let resp = fetch_one_round(stream, &req, max_bytes, timeout).await?;
        // 3xx Location 跟随（≤3 跳；每跳重新过 SSRF 判定 + 协议一致性校验）
        if resp.status >= 300 && resp.status < 400 {
            let loc = resp
                .headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("location"))
                .map(|(_, v)| v.clone())
                .ok_or_else(|| ProtocolError::Proto(format!("HTTP {0} 缺 Location", resp.status)))?;
            current = resolve_redirect(&current, &loc)?;
            continue;
        }
        if resp.status != 200 {
            return Err(ProtocolError::Proto(format!("HTTP {0}: 图片拉取被拒", resp.status)));
        }
        return Ok(resp.body);
    }
    Err(ProtocolError::Proto("重定向超过 3 跳".into()))
}

/// URL 拆解 → (scheme://host[:port], path)；仅 http/https。
fn split_url(url: &str) -> Result<(String, String), ProtocolError> {
    let (scheme, rest) = if let Some(r) = url.strip_prefix("https://") {
        ("https", r)
    } else if let Some(r) = url.strip_prefix("http://") {
        ("http", r)
    } else {
        return Err(ProtocolError::Proto("仅支持 http/https".into()));
    };
    let (hostport, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let hostport = hostport.rsplit_once('@').map(|(_, h)| h).unwrap_or(hostport);
    Ok((format!("{scheme}://{hostport}"), path.to_string()))
}

async fn open_http_target(
    url: &str,
    allow_loopback: bool,
) -> Result<(HttpStream, String, String), ProtocolError> {
    let (scheme_host, path) = split_url(url)?;
    let rest = scheme_host.split_once("://").map(|(_, h)| h).unwrap_or("");
    let (host_only, port) = match rest.rsplit_once(':') {
        Some((h, p))
            if p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty() =>
        {
            (h, p.parse::<u16>().unwrap_or(80))
        }
        _ => (rest, if scheme_host.starts_with("https") { 443 } else { 80 }),
    };
    // P1-12①：解析后**每个** IP 逐个判私网（任一段命中 → 不发起任何连接）
    let addrs = resolve_public_addrs(host_only, port, allow_loopback).await?;
    let tcp = connect_public(&addrs).await?;
    let bare_host = strip_brackets(host_only);
    let stream = if scheme_host.starts_with("https") {
        use jmail_crypto::tls::connector as tls_connector;
        use rustls_pki_types::ServerName;
        let sni = ServerName::try_from(bare_host.to_string())
            .map_err(|_| ProtocolError::Tls("SNI 主机名非法".into()))?;
        let tls = tls_connector()
            .connect(sni, tcp)
            .await
            .map_err(|e| ProtocolError::Tls(e.to_string()))?;
        HttpStream::Tls(Box::new(tls))
    } else {
        HttpStream::Plain(tcp)
    };
    Ok((stream, rest.to_string(), path.to_string()))
}

enum HttpStream {
    Plain(tokio::net::TcpStream),
    Tls(Box<tokio_rustls::client::TlsStream<tokio::net::TcpStream>>),
}

struct HttpBytesResponse {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

/// 单轮请求/响应（读至连接关闭或流达上限；Content-Length 精确读）。
async fn fetch_one_round(
    mut stream: HttpStream,
    req: &str,
    max_bytes: usize,
    timeout: Duration,
) -> Result<HttpBytesResponse, ProtocolError> {
    let io = async {
        hs_write(&mut stream, req.as_bytes())
            .await
            .map_err(ProtocolError::io)?;
        let mut head = Vec::new();
        let mut buf = [0u8; 8192];
        // 读到 \r\n\r\n 头结束
        loop {
            let n = hs_read(&mut stream, &mut buf).await.map_err(ProtocolError::io)?;
            if n == 0 {
                return Err(ProtocolError::Proto("连接提前关闭（无响应头）".into()));
            }
            head.extend_from_slice(&buf[..n]);
            if find_head_end(&head).is_some() {
                break;
            }
            if head.len() > 64 * 1024 {
                return Err(ProtocolError::Proto("HTTP 响应头过大".into()));
            }
        }
        let end = find_head_end(&head).unwrap_or(head.len());
        let head_text = String::from_utf8_lossy(&head[..end]).into_owned();
        let mut lines = head_text.split("\r\n");
        let status_line = lines.next().unwrap_or_default();
        let status = status_line
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse::<u16>().ok())
            .ok_or_else(|| ProtocolError::Proto(format!("HTTP 状态行异常: {status_line}")))?;
        let mut headers = Vec::new();
        for l in lines {
            if let Some((k, v)) = l.split_once(':') {
                headers.push((k.trim().to_string(), v.trim().to_string()));
            }
        }
        let mut body = head[end + 4..].to_vec();
        let content_len = headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
            .and_then(|(_, v)| v.parse::<usize>().ok());
        if let Some(cl) = content_len {
            if cl > max_bytes {
                return Err(ProtocolError::Proto(format!(
                    "图片超过限额（{cl} > {max_bytes} 字节）"
                )));
            }
            while body.len() < cl {
                let n = hs_read(&mut stream, &mut buf).await.map_err(ProtocolError::io)?;
                if n == 0 {
                    break;
                }
                body.extend_from_slice(&buf[..n]);
            }
            body.truncate(cl);
        } else {
            // 无 Content-Length：读到关闭，流式限长兜底
            loop {
                if body.len() > max_bytes {
                    return Err(ProtocolError::Proto(format!(
                        "图片超过限额（> {max_bytes} 字节）"
                    )));
                }
                let n = hs_read(&mut stream, &mut buf).await.map_err(ProtocolError::io)?;
                if n == 0 {
                    break;
                }
                body.extend_from_slice(&buf[..n]);
            }
        }
        if body.len() > max_bytes {
            return Err(ProtocolError::Proto(format!("图片超过限额（> {max_bytes} 字节）")));
        }
        Ok(HttpBytesResponse { status, headers, body })
    };
    tokio::time::timeout(timeout, io)
        .await
        .map_err(|_| ProtocolError::Proto("图片拉取超时（15s）".into()))?
}

/// HttpStream 统一写（plain/TLS 分派；独立 async fn 规避闭包生命周期）。
async fn hs_write(s: &mut HttpStream, bytes: &[u8]) -> std::io::Result<()> {
    use tokio::io::AsyncWriteExt;
    match s {
        HttpStream::Plain(t) => t.write_all(bytes).await,
        HttpStream::Tls(t) => t.write_all(bytes).await,
    }
}

/// HttpStream 统一读（plain/TLS 分派）。
async fn hs_read(s: &mut HttpStream, buf: &mut [u8]) -> std::io::Result<usize> {
    use tokio::io::AsyncReadExt;
    match s {
        HttpStream::Plain(t) => t.read(buf).await,
        HttpStream::Tls(t) => t.read(buf).await,
    }
}

fn find_head_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

/// IMAP 明文禁用策略判定（传输安全：明文仅显式开启；门面层 OAuth 账户再硬禁一次）。
pub fn plaintext_allowed(security: Security, is_oauth: bool) -> bool {
    match security {
        Security::Tls | Security::Starttls => true,
        Security::None => !is_oauth,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capabilities_from_list() {
        let caps = Capabilities::from_list(&[
            "IMAP4rev1".into(),
            "IDLE".into(),
            "CONDSTORE".into(),
            "QRESYNC".into(),
            "UIDPLUS".into(),
            "SPECIAL-USE".into(),
        ]);
        assert!(caps.idle && caps.condstore && caps.qresync && caps.uidplus && caps.special_use);
        assert!(!caps.literal_plus);
        assert!(!caps.starttls_seen);
    }

    #[test]
    fn sasl_plain_shape() {
        use base64::Engine as _;
        let s = sasl_plain("u@x.com", "pw");
        let dec = base64::engine::general_purpose::STANDARD.decode(s).unwrap();
        assert_eq!(dec, b"\x00u@x.com\x00pw");
    }

    #[test]
    fn sasl_xoauth2_shape() {
        use base64::Engine as _;
        let s = sasl_xoauth2("u@x.com", "tok");
        let dec = String::from_utf8(base64::engine::general_purpose::STANDARD.decode(s).unwrap()).unwrap();
        assert_eq!(dec, "user=u@x.com\x01auth=Bearer tok\x01\x01");
    }

    #[test]
    fn plaintext_policy() {
        assert!(plaintext_allowed(Security::Tls, true));
        assert!(plaintext_allowed(Security::None, false));
        assert!(!plaintext_allowed(Security::None, true), "OAuth 硬禁明文");
    }

    #[test]
    fn idle_backoff_ladder() {
        assert_eq!(idle_reconnect_backoff_ms(0), 0);
        assert_eq!(idle_reconnect_backoff_ms(1), 1_000);
        assert_eq!(idle_reconnect_backoff_ms(2), 5_000);
        assert_eq!(idle_reconnect_backoff_ms(3), 15_000);
        assert_eq!(idle_reconnect_backoff_ms(4), 60_000);
        assert_eq!(idle_reconnect_backoff_ms(9), 5 * 60_000, "封顶 5 分钟");
    }

    // ── 开发阶段 开发阶段#4：图片代理字节版（http 明文链路 + 限额 + URL 拆解）──────────

    #[test]
    fn w15_split_url_shapes() {
        let (h, p) = split_url("https://cdn.mail.test/img/a.png?x=1").unwrap();
        assert_eq!(h, "https://cdn.mail.test");
        assert_eq!(p, "/img/a.png?x=1");
        let (h, p) = split_url("http://127.0.0.1:8099/x.png").unwrap();
        assert_eq!(h, "http://127.0.0.1:8099");
        assert_eq!(p, "/x.png");
        assert!(split_url("ftp://x/y").is_err());
    }

    /// 本地 HTTP 服务器回环：拉取 PNG 字节逐位一致；404 报错；超限拒绝。
    #[tokio::test]
    async fn w15_https_get_bytes_http_roundtrip_and_limits() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let png: Vec<u8> = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3, 4];
        let big: Vec<u8> = vec![0xAB; 64];
        let png_srv = png.clone();
        let srv = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else { break };
                let png = png_srv.clone();
                let big = big.clone();
                tokio::spawn(async move {
                    let mut buf = [0u8; 4096];
                    let _ = sock.read(&mut buf).await;
                    let req = String::from_utf8_lossy(&buf);
                    if req.contains("/ok.png") {
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            png.len()
                        );
                        let _ = sock.write_all(resp.as_bytes()).await;
                        let _ = sock.write_all(&png).await;
                    } else if req.contains("/big.bin") {
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            big.len()
                        );
                        let _ = sock.write_all(resp.as_bytes()).await;
                        let _ = sock.write_all(&big).await;
                    } else {
                        let _ = sock
                            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                            .await;
                    }
                });
            }
        });
        let base = format!("http://{addr}");
        // 正向：字节一致（P1-12 后生产入口拒回环 → 走 fixture 专用入口）
        let got = https_get_bytes_fixture(&format!("{base}/ok.png"), IMAGE_MAX_BYTES, Duration::from_secs(5))
            .await
            .expect("拉取成功");
        assert_eq!(got, png);
        // 404 → 错误
        assert!(https_get_bytes_fixture(&format!("{base}/missing.png"), IMAGE_MAX_BYTES, Duration::from_secs(5))
            .await
            .is_err());
        // 超限（64B 内容 vs 32B 上限）→ 拒绝
        let err = https_get_bytes_fixture(&format!("{base}/big.bin"), 32, Duration::from_secs(5)).await;
        assert!(err.is_err(), "超限必须拒绝");
        srv.abort();
    }

    // ── P1-12：图片代理 SSRF 硬化 ──────────────────────────────────────────

    /// 纯函数：私网/保留段判定表（含公网对照，防误杀）。
    #[test]
    fn secfix_ip_is_private_table() {
        use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
        let deny: &[IpAddr] = &[
            IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1)),
            IpAddr::V4(Ipv4Addr::new(10, 255, 255, 254)),
            IpAddr::V4(Ipv4Addr::new(172, 16, 0, 1)),
            IpAddr::V4(Ipv4Addr::new(172, 31, 255, 254)),
            IpAddr::V4(Ipv4Addr::new(10, 20, 30, 40)),
            IpAddr::V4(Ipv4Addr::new(172, 16, 5, 6)),
            "127.0.0.1".parse().unwrap(),
            "127.1.2.3".parse().unwrap(),
            "169.254.169.254".parse().unwrap(), // 云元数据端点
            "0.0.0.0".parse().unwrap(),
            "100.64.0.1".parse().unwrap(), // CGNAT
            "::1".parse().unwrap(),
            "fc00::1".parse().unwrap(),
            "fd12:3456::1".parse().unwrap(),
            "fe80::1".parse().unwrap(),
            "::ffff:127.0.0.1".parse().unwrap(), // IPv4-mapped
            "::".parse().unwrap(),
        ];
        for ip in deny {
            assert!(ip_is_private(*ip), "{ip} 必须判私网");
        }
        let allow = ["1.1.1.1", "8.8.8.8", "104.16.0.1", "2606:4700::1111"];
        for s in allow {
            let ip: IpAddr = s.parse().expect(s);
            assert!(!ip_is_private(ip), "{s} 是公网地址，不得误判");
        }
        // 构造对照：Ipv4Addr/Ipv6Addr 直接解析路径覆盖
        assert!(ip_is_private(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 1))));
        assert!(!ip_is_private(IpAddr::V6(Ipv6Addr::new(0x2606, 0x4700, 0, 0, 0, 0, 0, 0x1111))));
    }

    /// P1-12③：重定向协议一致性（禁 https→http 降级；相对地址同 scheme 放行）。
    #[test]
    fn secfix_redirect_scheme_policy() {
        // 降级/交叉一律拒
        assert!(resolve_redirect("https://a.test/x", "http://b.test/y").is_err(), "https→http 必须拒");
        assert!(resolve_redirect("http://a.test/x", "https://b.test/y").is_err(), "http→https 交叉跳转拒");
        // 同 scheme 放行
        assert_eq!(
            resolve_redirect("https://a.test/x", "https://c.test/i.png").unwrap(),
            "https://c.test/i.png"
        );
        assert_eq!(
            resolve_redirect("http://a.test/x", "/i.png").unwrap(),
            "http://a.test/i.png"
        );
        assert_eq!(resolve_redirect("https://a.test/x", "i.png").unwrap(), "https://a.test/i.png");
        // 非 http(s) 目标直接拒
        assert!(resolve_redirect("http://a.test/x", "file:///etc/passwd").is_err());
        assert!(resolve_redirect("http://a.test/x", "gopher://127.0.0.1:6379/_x").is_err());
    }

    /// P1-12 主用例：私网 / 云元数据地址一律返回拒绝错误，且**不发起连接**。
    /// 回环监听器作为「是否真的连了」的探针：若实现先连后判，accept 会命中。
    #[tokio::test]
    async fn secfix_image_proxy_rejects_private_targets_without_connecting() {
        // 探针：回环端口，期望零连接
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();

        let cases = [
            "http://127.0.0.1/x".to_string(),
            format!("http://127.0.0.1:{port}/secret.png"),
            "http://169.254.169.254/latest/meta-data/".to_string(),
            format!("http://{}/", std::net::Ipv4Addr::new(10, 20, 30, 40)),
            format!("http://{}/i.png", std::net::Ipv4Addr::new(10, 1, 2, 3)),
            format!("http://{}/i.png", std::net::Ipv4Addr::new(172, 20, 0, 9)),
            "https://[::1]/x".to_string(),
            "http://0.0.0.0:8080/x".to_string(),
        ];
        for url in &cases {
            let err = https_get_bytes(url, IMAGE_MAX_BYTES, Duration::from_secs(5))
                .await
                .expect_err("内网/保留地址必须拒绝");
            let text = err.to_string();
            assert!(
                text.contains("内网") || text.contains("SSRF"),
                "{url} 的错误须明确为 SSRF 拒绝: {text}"
            );
        }
        // 不发起连接：探针端口在 250ms 内不得收到任何 ACCEPT
        let accepted = tokio::time::timeout(Duration::from_millis(250), listener.accept()).await;
        assert!(accepted.is_err(), "被判私网的地址不得产生 TCP 连接");
    }

    // ── debug 私网 TLS 例外（项目评审：联测辅助开关）────────────

    /// 自签测试证书（tests/fixtures，openssl 现场生成的 fixture 数据，非凭据）。
    fn debug_fixture_cert_and_key() -> Option<(rustls_pki_types::CertificateDer<'static>, rustls_pki_types::PrivatePkcs8KeyDer<'static>)> {
        use base64::Engine as _;
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");
        let cert_path = format!("{dir}/debug-selfsigned.crt");
        let key_path = format!("{dir}/debug-selfsigned.key");
        if !std::path::Path::new(&cert_path).is_file() || !std::path::Path::new(&key_path).is_file() {
            return None;
        }
        let pem_to_der = |p: &str| -> Vec<u8> {
            let body: String = std::fs::read_to_string(p)
                .expect("fixture 存在")
                .lines()
                .filter(|l| !l.trim_start().starts_with("-----"))
                .collect();
            base64::engine::general_purpose::STANDARD.decode(body.trim()).expect("PEM 可解码")
        };
        let cert = rustls_pki_types::CertificateDer::from(pem_to_der(&cert_path));
        let key = rustls_pki_types::PrivatePkcs8KeyDer::from(pem_to_der(&key_path));
        Some((cert, key))
    }

    /// 回环自签 TLS fixture 服务器：握手后对 /ok 返回 200 + "OK-FIXTURE"。
    async fn spawn_debug_tls_fixture() -> Option<(std::net::SocketAddr, tokio::task::JoinHandle<()>)> {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let Some((cert, key)) = debug_fixture_cert_and_key() else { return None; };
        let cfg = rustls::ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(vec![cert], key.into())
            .expect("fixture 证书/密钥可用");
        let acceptor = tokio_rustls::TlsAcceptor::from(std::sync::Arc::new(cfg));
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let h = tokio::spawn(async move {
            loop {
                let Ok((sock, _)) = listener.accept().await else { break };
                let acceptor = acceptor.clone();
                tokio::spawn(async move {
                    let Ok(mut tls) = acceptor.accept(sock).await else { return };
                    let mut buf = [0u8; 4096];
                    let _ = tls.read(&mut buf).await;
                    let req = String::from_utf8_lossy(&buf);
                    let resp = if req.contains("/ok") {
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\nOK-FIXTURE",
                            "OK-FIXTURE".len()
                        )
                    } else {
                        "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
                    };
                    let _ = tls.write_all(resp.as_bytes()).await;
                    let _ = tls.flush().await;
                    let _ = tls.shutdown().await; // 发送 TLS close_notify，客户端 read_to_end 才干净收尾
                });
            }
        });
        Some((addr, h))
    }

    /// 门控表：私网/回环字面量放行、公网字面量拒绝（不走 DNS，离线可复算）。
    #[tokio::test]
    async fn debug_tls_gate_literal_targets() {
        let private_hosts = [
            std::net::Ipv4Addr::new(10, 0, 0, 5).to_string(),
            std::net::Ipv4Addr::new(172, 16, 9, 9).to_string(),
            std::net::Ipv4Addr::new(10, 20, 30, 40).to_string(),
            "127.0.0.1".to_string(),
            "::1".to_string(),
        ];
        for h in &private_hosts {
            assert!(debug_tls_target_is_private(h, 443).await, "{h} 应判私网/回环");
        }
        for h in ["1.1.1.1", "8.8.8.8", "2606:4700::1111"] {
            assert!(!debug_tls_target_is_private(h, 443).await, "{h} 是公网，门控必须拒");
        }
        // 解析失败 → 保守拒绝
        assert!(!debug_tls_target_is_private("definitely.not.a.real.host.jmail.invalid", 443).await);
    }

    /// 公网目标 + true：门控在**连接前**拒绝（错误为防滥用门控文案）。
    #[tokio::test]
    async fn debug_tls_public_target_rejected_even_when_allowed() {
        let err = https_get_with_tls_policy("https://1.1.1.1/latest.json", true)
            .await
            .expect_err("公网目标即使 true 也必须拒");
        let text = err.to_string();
        assert!(text.contains("debug TLS 例外被拒"), "须为门控拒绝文案: {text}");
    }

    /// 私网（回环）+ true + 自签证书端点：**可连**（跳过证书校验，拿到响应体）。
    #[tokio::test]
    async fn debug_tls_private_true_connects_selfsigned() {
        let Some((addr, srv)) = spawn_debug_tls_fixture().await else {
            eprintln!("SKIP: debug-selfsigned fixture missing");
            return;
        };
        let url = format!("https://127.0.0.1:{}/ok", addr.port());
        let body = https_get_with_tls_policy(&url, true).await.expect("私网+true 须可连自签端点");
        assert_eq!(body, "OK-FIXTURE");
        srv.abort();
    }

    /// 默认 false（`https_get` 旧签名路径）：同一自签端点**仍强校验**拒绝——
    /// 证明默认行为/字节语义零变化。
    #[tokio::test]
    async fn debug_tls_default_false_stays_strict() {
        let Some((addr, srv)) = spawn_debug_tls_fixture().await else {
            eprintln!("SKIP: debug-selfsigned fixture missing");
            return;
        };
        let url = format!("https://127.0.0.1:{}/ok", addr.port());
        let err = https_get(&url).await.expect_err("默认链路必须保持证书强校验");
        assert!(err.to_string().to_lowercase().contains("cert") || err.to_string().contains("Tls"), "须为 TLS 校验失败: {err}");
        srv.abort();
    }
}
