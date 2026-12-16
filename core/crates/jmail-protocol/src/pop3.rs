//! 自建 POP3 客户端（RFC 1939 基本命令 + RFC 2449 CAPA + RFC 2595 STLS +
//! RFC 5034 AUTH XOAUTH2）。
//!
//! 定位（docs/02 D-03「IMAP/POP3/SMTP 现有」+ docs/07 §4）：POP3 是**兼容通道**，
//! 只有 INBOX 一个夹、无标志上推、无按需正文——语义落点为「TOP 0 头占位 /
//! RETR 全文」两态（07 §4）。同步编排见 `jmail-sync::engine::Pop3SyncEngine`。
//!
//! 连接口径与 `imap.rs` **逐项对齐**（07 §8.3 单一 TLS 实现）：
//! - 隐式 TLS（995，`Security::Tls`）：先 rustls 握手再读问候；
//! - 明文 + STLS（110，`Security::Starttls`）：问候 → CAPA 断言 STLS 能力 →
//!   `STLS` → `+OK` → 在**同一 TCP 之上**升级 rustls → 二次 CAPA（断言无降级剥离）；
//! - 证书源 webpki-roots only、强校验硬下线（ADR v0.1k / D-16，复用
//!   `jmail_crypto::tls::connector`）；
//! - 代理隧道先建、TLS 后握（07 §8.3）：复用 `proxy_tunnel::dial_with_proxy`。
//!
//! 多行响应（RFC 1939 §3）：以单独一行的 `.` 终止；**行首 `.` 双写**（dot-stuffing）
//! ——收侧必须去掉第一个 `.`，否则正文会多出点号与截断（`retr` 单测覆盖）。
//!
//! 错误映射（复用既有 `ProtocolError` 变体，不新增）：
//! - `-ERR` 于 USER/PASS/AUTH → `Auth`（携带服务器原文）；
//! - 读行/连接超时 → `Timeout`；连接提前关闭 → `Io`；状态行/字段畸形 → `Proto`；
//! - TLS 握手/STLS 能力缺失 → `Tls`；
//! - 本客户端不具备的 POP3 能力（多夹/SELECT/IDLE 等）→ `Unsupported`。

use crate::imap::Stream;
use crate::proxy_tunnel::dial_with_proxy;
use crate::{
    Capabilities, Envelope, FetchedMessage, MailProvider, ProtocolError, ProviderKind, RemoteFolder,
    SelectedFolder,
};
use async_trait::async_trait;
use jmail_crypto::tls::connector;
use jmail_model::{Address, Security};
use jmail_platform::ProxyTarget;
use rustls_pki_types::ServerName;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

/// POP3 隐式 TLS 默认端口（995）。
pub const POP3_TLS_PORT: u16 = 995;
/// POP3 明文/STLS 默认端口（110）。
pub const POP3_PLAIN_PORT: u16 = 110;

/// POP3 只有 INBOX 一个邮箱（RFC 1939 §2）。
pub const POP3_INBOX: &str = "INBOX";

/// POP3 无 UIDVALIDITY 概念（RFC 1939 只有 UIDL）——INBOX 恒为第 1 代，
/// 与 `jmail_model::Provider::Pop3` 账户的 `folder.uidvalidity` 落库值一致。
/// 稳定标识由 `uid_from_uidl()`（UIDL 哈希）承担，见 docs/07 §4「无 sync_op 上推」。
pub const POP3_UIDVALIDITY: i64 = 1;

/// 单行读超时（与 IMAP 读行 30s 同口径）。
const POP3_READ_TIMEOUT: Duration = Duration::from_secs(30);

/// POP3 连接配置（字段面与 `ImapConfig` 对齐，便于门面统一注入）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pop3Config {
    pub host: String,
    pub port: u16,
    pub security: Security,
    /// 连接超时（默认 15s）。
    pub connect_timeout: Option<Duration>,
    /// 代理隧道目标（None = 直连；07 §8.3）。
    pub proxy: Option<ProxyTarget>,
}

impl Pop3Config {
    pub fn new(host: impl Into<String>, port: u16, security: Security) -> Self {
        Self { host: host.into(), port, security, connect_timeout: None, proxy: None }
    }

    /// 995 隐式 TLS 便捷构造。
    pub fn implicit_tls(host: impl Into<String>) -> Self {
        Self::new(host, POP3_TLS_PORT, Security::Tls)
    }

    /// 110 明文 + STLS 便捷构造（07 §4：110 端口 STLS 强制）。
    pub fn starttls(host: impl Into<String>) -> Self {
        Self::new(host, POP3_PLAIN_PORT, Security::Starttls)
    }

    /// 代理目标注入（test_connection / 门面）。
    pub fn with_proxy(mut self, proxy: Option<ProxyTarget>) -> Self {
        self.proxy = proxy;
        self
    }
}

/// 一条 POP3 状态行（RFC 1939：`+OK` / `-ERR`；SASL 续行为 `+`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pop3Line {
    /// `+OK <text>`
    Ok(String),
    /// `-ERR <text>`
    Err(String),
    /// SASL 续行 `+ <b64/challenge>`（RFC 5034）。
    Continue(String),
}

impl Pop3Line {
    pub fn is_ok(&self) -> bool {
        matches!(self, Self::Ok(_))
    }
    pub fn text(&self) -> &str {
        match self {
            Self::Ok(t) | Self::Err(t) | Self::Continue(t) => t,
        }
    }
}

/// 自建 POP3 客户端。
pub struct Pop3Client {
    pub config: Pop3Config,
    conn: Option<BufReader<Stream>>,
    /// CAPA 宣告的能力原文（大写保序；STLS 升级后二次探测刷新）。
    pub caps: Vec<String>,
    /// 是否已通过 USER/PASS 或 AUTH XOAUTH2 认证。
    pub authed: bool,
    /// 最近一次 UIDL 快照条数（诊断用；同步编排直接取 `uidl()` 返回值）。
    pub last_count: u32,
}

impl Pop3Client {
    pub fn new(config: Pop3Config) -> Self {
        Self { config, conn: None, caps: Vec::new(), authed: false, last_count: 0 }
    }

    fn conn_mut(&mut self) -> Result<&mut BufReader<Stream>, ProtocolError> {
        self.conn
            .as_mut()
            .ok_or_else(|| ProtocolError::Proto("POP3 连接未建立".into()))
    }

    async fn write_cmd(&mut self, line: &str) -> Result<(), ProtocolError> {
        let conn = self.conn_mut()?;
        conn.get_mut()
            .write_all(format!("{line}\r\n").as_bytes())
            .await
            .map_err(ProtocolError::io)?;
        conn.get_mut().flush().await.map_err(ProtocolError::io)
    }

    /// 读一行原始字节（含行尾 CRLF；空读 = 连接关闭）。
    async fn read_line_raw(&mut self) -> Result<Vec<u8>, ProtocolError> {
        let conn = self.conn_mut()?;
        let mut line = Vec::new();
        let n = tokio::time::timeout(POP3_READ_TIMEOUT, conn.read_until(b'\n', &mut line))
            .await
            .map_err(|_| ProtocolError::Timeout(format!("POP3 读行超时 {POP3_READ_TIMEOUT:?}")))?
            .map_err(ProtocolError::io)?;
        if n == 0 || line.is_empty() {
            return Err(ProtocolError::Io("POP3 连接被服务器关闭".into()));
        }
        Ok(line)
    }

    /// 分类一条状态行（不吞错误；畸形行 → `Proto`）。
    async fn read_line_classified(&mut self) -> Result<Pop3Line, ProtocolError> {
        let line = self.read_line_raw().await?;
        classify_status_line(&line)
    }

    /// 读一条**必须**为 `+OK` 的状态行；`-ERR` → `Proto`（认证类由调用方另行映射）。
    async fn read_status(&mut self) -> Result<String, ProtocolError> {
        match self.read_line_classified().await? {
            Pop3Line::Ok(t) => Ok(t),
            Pop3Line::Err(e) => Err(ProtocolError::Proto(format!("POP3 -ERR: {e}"))),
            Pop3Line::Continue(t) => {
                Err(ProtocolError::Proto(format!("POP3 意外续行（需要 +OK/-ERR）: {t}")))
            }
        }
    }

    /// 读多行响应（RFC 1939 §3）：`.` 单独一行终止；行首 `.` 去一件（dot-stuffing）。
    ///
    /// 行界按 CRLF 还原，**保留最后一行的 CRLF**——终止点那一行的 CRLF 是最后一行
    /// 的**行终止符**，因此 RETR 的字节与服务器原文逐字节一致（POP3 无法表达
    /// 「末行不带换行」的报文，此类畸形邮件会多一个 CRLF，已在文档注明）。
    async fn read_multiline(&mut self) -> Result<Vec<u8>, ProtocolError> {
        let mut out: Vec<u8> = Vec::new();
        loop {
            let line = self.read_line_raw().await?;
            let body = strip_crlf(&line);
            if body == b"." {
                break;
            }
            // dot-stuffing 反转义：`..foo` → `.foo`（只在有两个以上点时去一个）
            let payload: &[u8] = if body.starts_with(b"..") { &body[1..] } else { body };
            out.extend_from_slice(payload);
            out.extend_from_slice(b"\r\n");
        }
        Ok(out)
    }

    /// 连接（隐式 TLS / 明文 + STLS 两形态）+ 握手后 CAPA 探测。
    pub async fn connect(&mut self) -> Result<Vec<String>, ProtocolError> {
        let cfg = &self.config;
        let timeout = cfg.connect_timeout.unwrap_or(Duration::from_secs(15));
        // 07 §8.3：代理隧道先建（None = 直连回归路径）
        let tcp = dial_with_proxy(cfg.proxy.as_ref(), &cfg.host, cfg.port, timeout)
            .await
            .map_err(|e| match e {
                ProtocolError::Timeout(m) => ProtocolError::Timeout(format!("POP3 {m}")),
                other => other,
            })?;
        let mut stream = if cfg.security == Security::Tls {
            let sni = ServerName::try_from(cfg.host.clone())
                .map_err(|_| ProtocolError::Tls("SNI 主机名非法".into()))?;
            Stream::Tls(
                connector()
                    .connect(sni, tcp)
                    .await
                    .map_err(|e| ProtocolError::Tls(e.to_string()))?,
            )
        } else {
            Stream::Plain(tcp)
        };
        // 问候语（+OK；-ERR 表示服务器拒绝服务）
        let mut greeting = Vec::new();
        {
            let mut rd = BufReader::new(&mut stream);
            rd.read_until(b'\n', &mut greeting).await.map_err(ProtocolError::io)?;
        }
        if greeting.is_empty() {
            return Err(ProtocolError::Io("POP3 无问候语（连接关闭）".into()));
        }
        match classify_status_line(&greeting)? {
            Pop3Line::Ok(_) => {}
            Pop3Line::Err(e) => return Err(ProtocolError::Proto(format!("POP3 问候被拒: {e}"))),
            Pop3Line::Continue(_) => {
                return Err(ProtocolError::Proto("POP3 问候语非法（续行）".into()))
            }
        }
        self.conn = Some(BufReader::new(stream));
        if self.config.security == Security::Starttls {
            let caps = self.capa().await?;
            if !caps.iter().any(|c| c.eq_ignore_ascii_case("STLS")) {
                return Err(ProtocolError::Tls(
                    "服务器无 STLS 能力（110 端口强校验口径应改用 995 隐式 TLS）".into(),
                ));
            }
            self.write_cmd("STLS").await?;
            self.read_status()
                .await
                .map_err(|e| ProtocolError::Tls(format!("STLS 被拒: {e}")))?;
            // 升级：取回底层流（读缓冲已排空——STLS 应答按行读完）
            let br = self
                .conn
                .take()
                .ok_or_else(|| ProtocolError::Proto("POP3 连接状态异常".into()))?;
            let plain = match br.into_inner() {
                Stream::Plain(tcp) => tcp,
                Stream::Tls(_) => return Err(ProtocolError::Proto("POP3 连接已是 TLS".into())),
            };
            let sni = ServerName::try_from(self.config.host.clone())
                .map_err(|_| ProtocolError::Tls("SNI 主机名非法".into()))?;
            let tls = connector()
                .connect(sni, plain)
                .await
                .map_err(|e| ProtocolError::Tls(e.to_string()))?;
            self.conn = Some(BufReader::new(Stream::Tls(tls)));
            // 升级后二次 CAPA：断言无降级剥离（07 §8.3）
            let caps = self.capa().await?;
            return Ok(caps);
        }
        self.capa().await
    }

    /// `CAPA`（RFC 2449）：多行能力清单。服务器不实现 CAPA（-ERR）→ 空清单
    /// （不视为致命：USER/PASS 仍可用，只是 STLS 判定会失败）。
    pub async fn capa(&mut self) -> Result<Vec<String>, ProtocolError> {
        self.write_cmd("CAPA").await?;
        let resp = self.read_line_classified().await?;
        match resp {
            Pop3Line::Err(_) => {
                self.caps = Vec::new();
                Ok(Vec::new())
            }
            Pop3Line::Continue(_) => Err(ProtocolError::Proto("POP3 CAPA 响应非法（续行）".into())),
            Pop3Line::Ok(_) => {
                let body = self.read_multiline().await?;
                let text = String::from_utf8_lossy(&body);
                let caps: Vec<String> = text
                    .lines()
                    .map(|l| l.trim())
                    .filter(|l| !l.is_empty())
                    .map(|l| l.split_whitespace().next().unwrap_or("").to_ascii_uppercase())
                    .collect();
                self.caps = caps.clone();
                Ok(caps)
            }
        }
    }

    pub fn has_cap(&self, cap: &str) -> bool {
        self.caps.iter().any(|c| c.eq_ignore_ascii_case(cap))
    }

    /// `USER`（RFC 1939 §4：仅接受不含 CRLF 的单行参数）。
    pub async fn user(&mut self, username: &str) -> Result<(), ProtocolError> {
        let u = arg_single_line(username, "USER")?;
        self.write_cmd(&format!("USER {u}")).await?;
        match self.read_line_classified().await? {
            Pop3Line::Ok(_) => Ok(()),
            Pop3Line::Err(e) => Err(ProtocolError::Auth(format!("USER 被拒: {e}"))),
            Pop3Line::Continue(t) => {
                Err(ProtocolError::Proto(format!("POP3 USER 响应非法（续行）: {t}")))
            }
        }
    }

    /// `PASS`（口令/授权码；错误 → `Auth`）。
    pub async fn pass(&mut self, password: &str) -> Result<(), ProtocolError> {
        let p = arg_single_line(password, "PASS")?;
        self.write_cmd(&format!("PASS {p}")).await?;
        match self.read_line_classified().await? {
            Pop3Line::Ok(_) => {
                self.authed = true;
                Ok(())
            }
            Pop3Line::Err(e) => Err(ProtocolError::Auth(format!("认证失败: {e}"))),
            Pop3Line::Continue(t) => {
                Err(ProtocolError::Proto(format!("POP3 PASS 响应非法（续行）: {t}")))
            }
        }
    }

    /// `USER` + `PASS` 两段式认证（07 §4）。
    pub async fn login(&mut self, username: &str, password: &str) -> Result<(), ProtocolError> {
        self.user(username).await?;
        self.pass(password).await
    }

    /// `AUTH XOAUTH2`（RFC 5034；07 §6.1 同构）——先发机制名，服务器回续行 `+`，
    /// 再送 `base64("user=<email>\x01auth=Bearer <tok>\x01\x01")`。
    /// 载荷构造复用 `crate::sasl_xoauth2`（与 IMAP/SMTP 同一编码口径）。
    pub async fn auth_xoauth2(
        &mut self,
        username: &str,
        access_token: &str,
    ) -> Result<(), ProtocolError> {
        self.write_cmd("AUTH XOAUTH2").await?;
        let first = self.read_line_classified().await?;
        match first {
            // 少数服务器先回答 +OK（已认证）——按成功处理
            Pop3Line::Ok(_) => {
                self.authed = true;
                return Ok(());
            }
            Pop3Line::Err(e) => return Err(ProtocolError::Auth(format!("AUTH XOAUTH2 被拒: {e}"))),
            Pop3Line::Continue(_) => {}
        }
        let payload = crate::sasl_xoauth2(username, access_token);
        self.write_cmd(&payload).await?;
        match self.read_line_classified().await? {
            Pop3Line::Ok(_) => {
                self.authed = true;
                Ok(())
            }
            Pop3Line::Err(e) => Err(ProtocolError::Auth(format!("认证失败: {e}"))),
            Pop3Line::Continue(t) => {
                // 服务器要求在错误后追加空行收尾（RFC 5034 §4）——送空行再读结果
                let _ = self.write_cmd("").await;
                let tail = self.read_line_classified().await?;
                Err(ProtocolError::Auth(format!(
                    "认证失败: {}（续行提示: {t}）",
                    tail.text()
                )))
            }
        }
    }

    /// `STAT` → (邮件数, 总字节)。
    pub async fn stat(&mut self) -> Result<(u32, u64), ProtocolError> {
        self.write_cmd("STAT").await?;
        let text = self.read_status().await?;
        let toks: Vec<&str> = text.split_whitespace().collect();
        if toks.len() < 2 {
            return Err(ProtocolError::Proto(format!("STAT 响应字段不足: {text}")));
        }
        let count = toks[0]
            .parse::<u32>()
            .map_err(|_| ProtocolError::Proto(format!("STAT 邮件数非数字: {text}")))?;
        let size = toks[1]
            .parse::<u64>()
            .map_err(|_| ProtocolError::Proto(format!("STAT 总字节非数字: {text}")))?;
        self.last_count = count;
        Ok((count, size))
    }

    /// `LIST`（多行）→ [(邮件序号, 字节数)]。
    pub async fn list(&mut self) -> Result<Vec<(u32, u64)>, ProtocolError> {
        self.write_cmd("LIST").await?;
        let _ = self.read_status().await?;
        let body = self.read_multiline().await?;
        let text = String::from_utf8_lossy(&body);
        let mut out = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            out.push(parse_index_size(line)?);
        }
        Ok(out)
    }

    /// `LIST n`（单行）→ 字节数。
    pub async fn list_one(&mut self, msg: u32) -> Result<u64, ProtocolError> {
        self.write_cmd(&format!("LIST {msg}")).await?;
        let text = self.read_status().await?;
        let toks: Vec<&str> = text.split_whitespace().collect();
        let size = toks
            .last()
            .ok_or_else(|| ProtocolError::Proto(format!("LIST {msg} 响应为空")))?;
        size.parse::<u64>()
            .map_err(|_| ProtocolError::Proto(format!("LIST {msg} 字节数非数字: {text}")))
    }

    /// `UIDL`（多行）→ [(邮件序号, UIDL)]。UIDL 是 POP3 唯一稳定标识（07 §4）。
    pub async fn uidl(&mut self) -> Result<Vec<(u32, String)>, ProtocolError> {
        self.write_cmd("UIDL").await?;
        let _ = self.read_status().await?;
        let body = self.read_multiline().await?;
        let text = String::from_utf8_lossy(&body);
        let mut out: Vec<(u32, String)> = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let mut it = line.splitn(2, char::is_whitespace);
            let idx = it.next().unwrap_or("");
            let uidl = it.next().unwrap_or("").trim();
            let n = idx
                .parse::<u32>()
                .map_err(|_| ProtocolError::Proto(format!("UIDL 行序号非数字: {line}")))?;
            if uidl.is_empty() {
                return Err(ProtocolError::Proto(format!("UIDL 行缺唯一标识: {line}")));
            }
            out.push((n, uidl.to_string()));
        }
        self.last_count = out.len() as u32;
        Ok(out)
    }

    /// `UIDL n`（单行）→ 该邮件 UIDL。
    pub async fn uidl_one(&mut self, msg: u32) -> Result<String, ProtocolError> {
        self.write_cmd(&format!("UIDL {msg}")).await?;
        let text = self.read_status().await?;
        let uidl = text.split_whitespace().nth(1).unwrap_or("").to_string();
        if uidl.is_empty() {
            return Err(ProtocolError::Proto(format!("UIDL {msg} 响应缺唯一标识: {text}")));
        }
        Ok(uidl)
    }

    /// `RETR n` → 整封原文（含头；dot-stuffing 已反转义）。
    pub async fn retr(&mut self, msg: u32) -> Result<Vec<u8>, ProtocolError> {
        self.write_cmd(&format!("RETR {msg}")).await?;
        self.read_status().await?;
        self.read_multiline().await
    }

    /// `TOP n lines`（RFC 1939 §5 可选命令）→ 头 + 前 N 行正文。
    /// `TOP n 0` 即「仅头占位」（07 §4 的超大邮件/first-pass 口径）。
    pub async fn top(&mut self, msg: u32, lines: u32) -> Result<Vec<u8>, ProtocolError> {
        self.write_cmd(&format!("TOP {msg} {lines}")).await?;
        match self.read_line_classified().await? {
            Pop3Line::Ok(_) => self.read_multiline().await,
            Pop3Line::Err(e) => Err(ProtocolError::Unsupported(format!(
                "服务器不支持 TOP（RFC 1939 可选命令）: {e}"
            ))),
            Pop3Line::Continue(t) => {
                Err(ProtocolError::Proto(format!("POP3 TOP 响应非法（续行）: {t}")))
            }
        }
    }

    /// `DELE n`（标记删除；QUIT 才真正生效——07 §4 默认「保留副本」，DELE 仅用户显式开启）。
    pub async fn dele(&mut self, msg: u32) -> Result<(), ProtocolError> {
        self.write_cmd(&format!("DELE {msg}")).await?;
        self.read_status().await.map(|_| ())
    }

    /// `RSET`（撤销本轮全部删除标记）。
    pub async fn rset(&mut self) -> Result<(), ProtocolError> {
        self.write_cmd("RSET").await?;
        self.read_status().await.map(|_| ())
    }

    /// `NOOP`（保活）。
    pub async fn noop(&mut self) -> Result<(), ProtocolError> {
        self.write_cmd("NOOP").await?;
        self.read_status().await.map(|_| ())
    }

    /// `QUIT`（提交删除标记并结束会话）。
    pub async fn quit(&mut self) -> Result<(), ProtocolError> {
        self.write_cmd("QUIT").await?;
        let r = self.read_status().await;
        self.conn = None;
        self.authed = false;
        r.map(|_| ())
    }
}

// ── 协议文本工具（纯函数，单测直测）────────────────────────────────────────

/// 去掉行尾 `\r\n` / `\n`（返回借用，零拷贝）。
pub fn strip_crlf(line: &[u8]) -> &[u8] {
    let mut end = line.len();
    if end > 0 && line[end - 1] == b'\n' {
        end -= 1;
    }
    if end > 0 && line[end - 1] == b'\r' {
        end -= 1;
    }
    &line[..end]
}

/// 状态行分类（`+OK` / `-ERR` / SASL 续行 `+`）；畸形 → `Proto`。
pub fn classify_status_line(line: &[u8]) -> Result<Pop3Line, ProtocolError> {
    let body = strip_crlf(line);
    let text = String::from_utf8_lossy(body).into_owned();
    if body.len() >= 4 && body[..4].eq_ignore_ascii_case(b"-ERR") {
        return Ok(Pop3Line::Err(text.get(4..).unwrap_or("").trim().to_string()));
    }
    if body.len() >= 3 && body[..3].eq_ignore_ascii_case(b"+OK") {
        return Ok(Pop3Line::Ok(text.get(3..).unwrap_or("").trim().to_string()));
    }
    if body.first() == Some(&b'+') {
        return Ok(Pop3Line::Continue(text.get(1..).unwrap_or("").trim().to_string()));
    }
    Err(ProtocolError::Proto(format!(
        "POP3 状态行异常（既非 +OK 也非 -ERR）: {}",
        truncate_for_error(&text)
    )))
}

/// 单行参数注入防御：命令参数不得含 CR/LF/NUL（POP3 无引号转义机制）。
fn arg_single_line<'a>(v: &'a str, what: &str) -> Result<&'a str, ProtocolError> {
    if v.is_empty() {
        return Err(ProtocolError::Proto(format!("{what} 参数为空")));
    }
    if v.contains('\r') || v.contains('\n') || v.contains('\0') {
        return Err(ProtocolError::Proto(format!(
            "{what} 参数含控制字符（拒绝命令注入）"
        )));
    }
    Ok(v)
}

fn truncate_for_error(s: &str) -> String {
    let t = s.trim();
    if t.chars().count() <= 160 {
        return t.to_string();
    }
    let cut: String = t.chars().take(160).collect();
    format!("{cut}…")
}

/// `LIST` 行 `n size` → (n, size)。
pub fn parse_index_size(line: &str) -> Result<(u32, u64), ProtocolError> {
    let mut it = line.split_whitespace();
    let n = it
        .next()
        .ok_or_else(|| ProtocolError::Proto(format!("LIST 行缺序号: {line}")))?
        .parse::<u32>()
        .map_err(|_| ProtocolError::Proto(format!("LIST 行序号非数字: {line}")))?;
    let size = it
        .next()
        .ok_or_else(|| ProtocolError::Proto(format!("LIST 行缺字节数: {line}")))?
        .parse::<u64>()
        .map_err(|_| ProtocolError::Proto(format!("LIST 行字节数非数字: {line}")))?;
    Ok((n, size))
}

// ── UIDL → 稳定本地 uid ───────────────────────────────────────────────────

/// UIDL → 稳定本地 uid（i64 正数，62 位 FNV-1a）。
///
/// 设计（07 §4：POP3 用 UIDL 作稳定标识，且无 sync_op 上推）：
/// - **确定性**：同一 UIDL 每次同步得到同一 uid → `insert_message` 的
///   `(folder_id, uid, uidvalidity)` 去重直接生效，无需额外 UIDL 快照表；
/// - **不落额外状态**：POP3 没有 UIDVALIDITY/UIDNEXT 游标，消息序号 `n` 在
///   服务器删除邮件后会整体前移，绝不可当身份用；
/// - 62 位空间（4.6e18）下万级邮箱碰撞概率 < 1e-12；即使极端碰撞，同步链的
///   `Message-ID` 预检（TOP 0）也不会把两封不同邮件误判为同一封后丢件。
pub fn uid_from_uidl(uidl: &str) -> i64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in uidl.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let v = (h & 0x3fff_ffff_ffff_ffff) as i64;
    if v == 0 {
        1
    } else {
        v
    }
}

// ── RFC 5322 头解析（POP3 无 ENVELOPE，必须自己从原文头段投影）────────────

/// 头段/正文段切分（首个空行；兼容 CRLF 与裸 LF）。
/// 返回 (头段（不含分隔空行）, 正文段)；无分隔空行 → (raw, 空)。
pub fn split_header_body(raw: &[u8]) -> (&[u8], &[u8]) {
    let mut i = 0usize;
    while i < raw.len() {
        // 空行：CRLF CRLF
        if raw[i] == b'\r' && raw.get(i + 1) == Some(&b'\n') && raw.get(i + 2) == Some(&b'\r') && raw.get(i + 3) == Some(&b'\n') {
            return (&raw[..i], &raw[i + 4..]);
        }
        // 空行：LF LF
        if raw[i] == b'\n' && raw.get(i + 1) == Some(&b'\n') {
            return (&raw[..i], &raw[i + 2..]);
        }
        i += 1;
    }
    (raw, &raw[raw.len()..])
}

/// 头段 → 有序 (名, 值) 列表；续行（行首 SP/HTAB）折叠进上一项（RFC 5322 §2.2.3）。
/// 名保持原文大小写（比较时大小写不敏感）。
pub fn parse_headers(header: &[u8]) -> Vec<(String, String)> {
    let text = String::from_utf8_lossy(header);
    let mut out: Vec<(String, String)> = Vec::new();
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.is_empty() {
            continue;
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            if let Some(last) = out.last_mut() {
                let cont = line.trim();
                if !last.1.is_empty() && !cont.is_empty() {
                    last.1.push(' ');
                }
                last.1.push_str(cont);
            }
            continue;
        }
        if let Some((name, value)) = line.split_once(':') {
            out.push((name.trim().to_string(), value.trim().to_string()));
        }
        // 无冒号行（畸形/畸形分隔）：忽略，绝不 panic
    }
    out
}

/// 取首个同名头值（大小写不敏感）。
pub fn header_get<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

/// 地址列表解析（`a@x, "Doe, John" <b@y>`）：
/// - 顶层逗号分隔（引号内与尖括号内的逗号不分隔）；
/// - `Name <addr>` → name 去引号/去空白；裸地址 → email 原样；
/// - 解析不出 email 的片段直接丢弃（畸形头不致命）。
pub fn parse_address_list(value: &str) -> Vec<Address> {
    let mut parts: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut in_quote = false;
    let mut angle_depth = 0i32;
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                in_quote = !in_quote;
                cur.push(c);
            }
            '<' if !in_quote => {
                angle_depth += 1;
                cur.push(c);
            }
            '>' if !in_quote => {
                angle_depth -= 1;
                cur.push(c);
            }
            ',' if !in_quote && angle_depth <= 0 => {
                // 组语法 `Group: a@x, b@y;` 的收尾分号一并清掉
                parts.push(std::mem::take(&mut cur));
            }
            _ => cur.push(c),
        }
    }
    if !cur.trim().is_empty() {
        parts.push(cur);
    }
    let mut out = Vec::new();
    for p in parts {
        let p = p.trim().trim_matches(';').trim();
        if p.is_empty() {
            continue;
        }
        if let (Some(lt), Some(gt)) = (p.find('<'), p.rfind('>')) {
            if lt < gt {
                let email = p[lt + 1..gt].trim().to_string();
                if email.is_empty() {
                    continue;
                }
                let raw_name = p[..lt].trim().trim_matches('"').trim();
                // 组名前缀 `Group:` 剥掉
                let name = raw_name.rsplit(':').next().unwrap_or(raw_name).trim();
                out.push(Address {
                    name: if name.is_empty() { None } else { Some(name.to_string()) },
                    email,
                });
                continue;
            }
        }
        // 裸地址（可能带组前缀）
        let bare = p.rsplit(':').next().unwrap_or(p).trim();
        if bare.contains('@') {
            out.push(Address { name: None, email: bare.to_string() });
        }
    }
    out
}

/// 头段 → `Envelope` 投影（语义对齐 IMAP ENVELOPE：Message-ID 保留尖括号原文，
/// 与 `to_new_message` 落库口径一致；显示名/主题的 RFC 2047 解码由同步链
/// `decode_envelope_rfc2047` 统一处理，此处只做结构投影）。
pub fn envelope_from_headers(headers: &[(String, String)]) -> Envelope {
    let take = |n: &str| header_get(headers, n).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let addrs = |n: &str| header_get(headers, n).map(parse_address_list).unwrap_or_default();
    Envelope {
        date: take("Date"),
        subject: take("Subject"),
        from: addrs("From"),
        sender: addrs("Sender"),
        reply_to: addrs("Reply-To"),
        to: addrs("To"),
        cc: addrs("Cc"),
        bcc: addrs("Bcc"),
        in_reply_to: take("In-Reply-To"),
        message_id: take("Message-ID").or_else(|| take("Message-Id")),
    }
}

/// 整封原文 → `FetchedMessage`（uid 由调用方按 UIDL 决定，此处置 0 占位：
/// `FetchedMessage.uid` 是 u32，而 POP3 稳定 uid 为 62 位——同步链
/// `pop3_to_new_message` 在 `to_new_message` 之后覆盖 `NewMessage.uid`）。
pub fn message_from_raw(raw: &[u8], seq: u32) -> FetchedMessage {
    let (header, body) = split_header_body(raw);
    let headers = parse_headers(header);
    FetchedMessage {
        uid: 0,
        seq,
        flags: Vec::new(), // 07 §4：POP3 标志仅本地（入库即未读）
        internal_date: header_get(&headers, "Date").map(|s| s.to_string()),
        envelope: Some(envelope_from_headers(&headers)),
        header: Some(header.to_vec()),
        body: Some(body.to_vec()),
        size: Some(raw.len() as u64),
    }
}

/// RFC 5322 `Date:` → 头段键值对之外的单值版本（同步链窗口裁剪用）。
pub fn header_date_days(headers: &[(String, String)]) -> Option<i64> {
    header_get(headers, "Date").and_then(rfc5322_date_to_days)
}

/// RFC 5322 date-time → UTC **日数**（与 `imap::imap_date_to_days` 同一坐标系）。
///
/// POP3 没有 IMAP `SINCE`（07 §4），首同步窗口只能在客户端按 `Date:` 判断；
/// 判定粒度与 IMAP SINCE 一致取**日**（时区偏移不参与，最多 ±1 天误差，注释明示）。
pub fn rfc5322_date_to_days(s: &str) -> Option<i64> {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mut day: Option<i64> = None;
    let mut month: Option<&'static str> = None;
    let mut year: Option<i64> = None;
    for raw in s.split_whitespace() {
        let tok = raw.trim_matches(',');
        if tok.is_empty() {
            continue;
        }
        // 时间片段（含 ':'）与带时区符号的片段（`+0800`）直接跳过
        if tok.contains(':') {
            continue;
        }
        if tok.contains('+') || tok.contains('-') {
            continue;
        }
        if day.is_none() && tok.len() <= 2 && tok.chars().all(|c| c.is_ascii_digit()) {
            day = tok.parse::<i64>().ok();
            continue;
        }
        if month.is_none() {
            if let Some(m) = MONTHS.iter().find(|m| m.eq_ignore_ascii_case(tok)) {
                month = Some(*m);
                continue;
            }
        }
        if year.is_none() && tok.chars().all(|c| c.is_ascii_digit()) {
            match tok.len() {
                4 => year = tok.parse::<i64>().ok(),
                2 => year = tok.parse::<i64>().ok().map(|y| if y < 70 { 2000 + y } else { 1900 + y }),
                _ => {}
            }
        }
    }
    let (day, month, year) = (day?, month?, year?);
    if !(1..=31).contains(&day) || !(1970..=9999).contains(&year) {
        return None;
    }
    crate::imap::imap_date_to_days(&format!("{day}-{month}-{year}"))
}

/// UIDL 快照与本地集合的差集（纯函数，07 §4「与本地 uidl_set 对比」）：
/// 返回 (新增 UIDL, 本地已消失 UIDL)。`remote`/`local` 均为无序集合语义。
pub fn uidl_diff(remote: &[String], local: &[String]) -> (Vec<String>, Vec<String>) {
    let remote_set: std::collections::HashSet<&String> = remote.iter().collect();
    let local_set: std::collections::HashSet<&String> = local.iter().collect();
    let added = remote
        .iter()
        .filter(|u| !local_set.contains(*u))
        .cloned()
        .collect::<Vec<_>>();
    let gone = local
        .iter()
        .filter(|u| !remote_set.contains(*u))
        .cloned()
        .collect::<Vec<_>>();
    (added, gone)
}

// ── MailProvider 适配（D-03 抽象；门面 test_connection / 统一口令通道可复用）──

#[async_trait]
impl MailProvider for Pop3Client {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Pop3
    }

    async fn connect(&mut self) -> Result<Capabilities, ProtocolError> {
        let caps = Pop3Client::connect(self).await?;
        Ok(pop3_capabilities(&caps))
    }

    async fn login(&mut self, username: &str, secret: &str) -> Result<Capabilities, ProtocolError> {
        Pop3Client::login(self, username, secret).await?;
        Ok(pop3_capabilities(&self.caps))
    }

    async fn login_xoauth2(
        &mut self,
        username: &str,
        access_token: &str,
    ) -> Result<Capabilities, ProtocolError> {
        self.auth_xoauth2(username, access_token).await?;
        Ok(pop3_capabilities(&self.caps))
    }

    /// POP3 只有 INBOX（07 §4：仅 INBOX 语义）。
    async fn list_folders(&mut self) -> Result<Vec<RemoteFolder>, ProtocolError> {
        let (count, _) = self.stat().await?;
        Ok(vec![RemoteFolder {
            name: POP3_INBOX.to_string(),
            attrs: Vec::new(),
            special_use: Some(jmail_model::SpecialUse::Inbox),
            delimiter: None,
            exists: Some(count),
        }])
    }

    async fn select(&mut self, folder: &str) -> Result<SelectedFolder, ProtocolError> {
        if !folder.eq_ignore_ascii_case(POP3_INBOX) {
            return Err(ProtocolError::Unsupported(format!(
                "POP3 仅支持 INBOX（请求: {folder}），无多文件夹语义"
            )));
        }
        let (count, _) = self.stat().await?;
        Ok(SelectedFolder {
            exists: count,
            uidvalidity: POP3_UIDVALIDITY as u32,
            uidnext: count.saturating_add(1),
            highest_modseq: None,
            read_only: false,
        })
    }

    async fn fetch_uid_range(
        &mut self,
        _folder: &str,
        _from_uid: u32,
        _to_uid: u32,
    ) -> Result<Vec<FetchedMessage>, ProtocolError> {
        Err(ProtocolError::Unsupported(
            "POP3 无 uid 区间语义——同步链走 Pop3SyncEngine（UIDL → TOP/RETR）".into(),
        ))
    }

    async fn fetch_envelope(&mut self, _folder: &str, _uid: u32) -> Result<FetchedMessage, ProtocolError> {
        Err(ProtocolError::Unsupported("POP3 请用 top()/retr() + message_from_raw()".into()))
    }

    async fn fetch_body(&mut self, _folder: &str, _uid: u32) -> Result<Vec<u8>, ProtocolError> {
        Err(ProtocolError::Unsupported("POP3 请用 retr()".into()))
    }

    async fn fetch_body_part(
        &mut self,
        _folder: &str,
        _uid: u32,
        _part: &str,
    ) -> Result<Vec<u8>, ProtocolError> {
        Err(ProtocolError::Unsupported("POP3 无 BODY[part] 语义".into()))
    }

    async fn fetch_body_range(
        &mut self,
        _folder: &str,
        _from_uid: u32,
        _to_uid: u32,
    ) -> Result<Vec<(u32, Vec<u8>)>, ProtocolError> {
        Err(ProtocolError::Unsupported("POP3 无 uid 区间语义".into()))
    }

    async fn idle_once(
        &mut self,
        _folder: &str,
        _max_wait: Duration,
    ) -> Result<crate::IdleEvent, ProtocolError> {
        Err(ProtocolError::Unsupported(
            "POP3 无 IDLE（轮询期限见 07 §3.3 降级口径）".into(),
        ))
    }

    async fn append(&mut self, _folder: &str, _mime: &[u8], _flags: &str) -> Result<u32, ProtocolError> {
        Err(ProtocolError::Unsupported("POP3 无 APPEND（Sent 副本需 IMAP/SMTP 通道）".into()))
    }

    async fn create_folder(&mut self, _folder: &str) -> Result<(), ProtocolError> {
        Err(ProtocolError::Unsupported("POP3 无文件夹概念".into()))
    }

    async fn rename_folder(&mut self, _from: &str, _to: &str) -> Result<(), ProtocolError> {
        Err(ProtocolError::Unsupported("POP3 无文件夹概念".into()))
    }

    async fn delete_folder(&mut self, _folder: &str) -> Result<(), ProtocolError> {
        Err(ProtocolError::Unsupported("POP3 无文件夹概念".into()))
    }

    async fn copy_uid(&mut self, _from: &str, _uid: u32, _to: &str) -> Result<(), ProtocolError> {
        Err(ProtocolError::Unsupported("POP3 无 COPY".into()))
    }

    async fn expunge_folder(&mut self, _folder: &str) -> Result<(), ProtocolError> {
        Err(ProtocolError::Unsupported("POP3 无 EXPUNGE（删除由 DELE + QUIT 完成）".into()))
    }

    async fn store_flags(&mut self, _folder: &str, _uid_set: &str, _query: &str) -> Result<(), ProtocolError> {
        Err(ProtocolError::Unsupported(
            "POP3 标志仅本地（07 §4：无 sync_op 上推）".into(),
        ))
    }

    async fn logout(&mut self) -> Result<(), ProtocolError> {
        self.quit().await
    }
}

/// CAPA 原文 → 统一能力位（POP3 无 IMAP 能力位语义，仅映射 STLS）。
fn pop3_capabilities(caps: &[String]) -> Capabilities {
    Capabilities {
        starttls_seen: caps.iter().any(|c| c.eq_ignore_ascii_case("STLS")),
        ..Default::default()
    }
}
