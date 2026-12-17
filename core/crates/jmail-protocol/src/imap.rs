//! 自建 IMAP 客户端状态机（tokio + rustls 强校验，02 §1.1 兼容性完全掌控）。
//!
//! 命令面（M1-W1）：CAPABILITY / LOGIN / AUTHENTICATE XOAUTH2 / LIST / SELECT /
//! UID SEARCH / UID FETCH (ENVELOPE+BODY.PEEK[HEADER]) / BODY.PEEK[TEXT] / IDLE（DONE 收尾）/
//! APPEND / LOGOUT。29 分钟 IDLE 预算与重连退避由调用方（jmail-sync）编排（07 §3.3）。
//!
//! 字面量：读响应时遇行尾 `{n}` → 内联读 n 字节后继续拼行（"逻辑行"组装），解析器
//! （imap_parser）再把内联字节还原为 Literal 项。

use crate::imap_parser::{self, FetchAttrs, LineKind};
use crate::{
    proxy_tunnel::dial_with_proxy, sasl_xoauth2, Capabilities, Envelope, FetchedMessage, IdleEvent,
    MailProvider, ProtocolError, ProviderKind, RemoteFolder, SelectedFolder,
};
use async_trait::async_trait;
use jmail_crypto::tls::connector;
use jmail_model::Security;
use jmail_platform::ProxyTarget;
use rustls_pki_types::ServerName;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio_rustls::client::TlsStream;

/// 同步慢根因 B 修复：literal 读取独立短超时（≤3s，独立于 30s 命令读超时）。
///
/// 服务器声明 `{n}` 却一字节不发（实测 6xm 形态 `{1077}\r\n BODY[TEXT] NIL)`）
/// 时，旧实现 `read_exact(n)` 盲信长度，卡满 30s 并吃掉后续响应；现在 3s 内
/// 判协议错误并重置连接（丢弃已被错位污染的读流），由引擎重连。
pub const LITERAL_READ_TIMEOUT: Duration = Duration::from_secs(3);

/// 读一条逻辑行（含内联 literal）：读失败时返回协议错误。
async fn read_logical_line(conn: &mut BufReader<Stream>) -> Result<Vec<u8>, ProtocolError> {
    let mut out: Vec<u8> = Vec::with_capacity(512);
    loop {
        let mut line = Vec::new();
        conn.read_until(b'\n', &mut line).await.map_err(ProtocolError::from_io)?;
        if line.is_empty() {
            // R-20261216-004：对端 EOF 明确分类为 ConnectionClosed（可重连）。
            return Err(ProtocolError::ConnectionClosed("连接关闭（EOF）".into()));
        }
        out.extend_from_slice(&line);
        // 本行尾部 `\r\n` + 之前是否有 `{digits}`
        let end = line.len() - 1; // \n
        let end = if end > 0 && line[end - 1] == b'\r' { end - 1 } else { end };
        let mut brace = None;
        if end >= 2 && line[end - 1] == b'}' {
            let mut i = end - 2;
            while i > 0 && line[i].is_ascii_digit() {
                i -= 1;
            }
            if i < end - 2 && line[i] == b'{' {
                brace = Some(
                    std::str::from_utf8(&line[i + 1..end - 1])
                        .map_err(|_| ProtocolError::Proto("字面量长度非数字".into()))?
                        .parse::<usize>()
                        .map_err(|_| ProtocolError::Proto("字面量长度溢出".into()))?,
                );
            }
        }
        match brace {
            Some(n) => {
                let mut lit = vec![0u8; n];
                match tokio::time::timeout(LITERAL_READ_TIMEOUT, conn.read_exact(&mut lit)).await {
                    Ok(Ok(_)) => out.extend_from_slice(&lit),
                    Ok(Err(e)) => {
                        // 声明长度与收到不符（0 字节/截断/断线）→ 协议错误
                        return Err(ProtocolError::Proto(format!(
                            "字面量长度不符：声明 {n} 字节，读取中断（{e}）"
                        )));
                    }
                    Err(_) => {
                        return Err(ProtocolError::Proto(format!(
                            "字面量读取超时：声明 {n} 字节，{}ms 内未收齐",
                            LITERAL_READ_TIMEOUT.as_millis()
                        )));
                    }
                }
                // 字面量后继续读逻辑行余下部分（以 CRLF 结束）
            }
            None => return Ok(out),
        }
    }
}

/// 明文 / TLS 双态流。
pub enum Stream {
    Plain(TcpStream),
    Tls(TlsStream<TcpStream>),
}

impl AsyncRead for Stream {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        match &mut *self {
            Stream::Plain(s) => std::pin::Pin::new(s).poll_read(cx, buf),
            Stream::Tls(s) => std::pin::Pin::new(s).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for Stream {
    fn poll_write(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        match &mut *self {
            Stream::Plain(s) => std::pin::Pin::new(s).poll_write(cx, buf),
            Stream::Tls(s) => std::pin::Pin::new(s).poll_write(cx, buf),
        }
    }
    fn poll_flush(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        match &mut *self {
            Stream::Plain(s) => std::pin::Pin::new(s).poll_flush(cx),
            Stream::Tls(s) => std::pin::Pin::new(s).poll_flush(cx),
        }
    }
    fn poll_shutdown(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        match &mut *self {
            Stream::Plain(s) => std::pin::Pin::new(s).poll_shutdown(cx),
            Stream::Tls(s) => std::pin::Pin::new(s).poll_shutdown(cx),
        }
    }
}

/// IMAP 连接配置。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImapConfig {
    pub host: String,
    pub port: u16,
    pub security: Security,
    /// 连接超时（默认 15s）。
    pub connect_timeout: Option<Duration>,
    /// M1-W34（R-20261204-102）：代理隧道目标（None = 直连）。
    /// 隧道建立后再 TLS/STARTTLS 握手（07 §8.3 架构不变）。
    pub proxy: Option<ProxyTarget>,
}

impl ImapConfig {
    pub fn new(host: impl Into<String>, port: u16, security: Security) -> Self {
        Self { host: host.into(), port, security, connect_timeout: None, proxy: None }
    }

    /// M1-W34：带代理目标构造（test_connection / 门面注入用）。
    pub fn with_proxy(mut self, proxy: Option<ProxyTarget>) -> Self {
        self.proxy = proxy;
        self
    }
}

/// 自建 IMAP 客户端。
pub struct ImapClient {
    pub config: ImapConfig,
    conn: Option<BufReader<Stream>>,
    next_tag: u32,
    pub capabilities: Vec<String>,
    pub selected: Option<String>,
}

impl ImapClient {
    pub fn new(config: ImapConfig) -> Self {
        Self { config, conn: None, next_tag: 1, capabilities: Vec::new(), selected: None }
    }

    fn tag(&mut self) -> String {
        let t = format!("A{:04}", self.next_tag);
        self.next_tag += 1;
        t
    }

    async fn write_line(&mut self, line: &str) -> Result<(), ProtocolError> {
        let conn = self.conn.as_mut().ok_or_else(|| ProtocolError::Proto("连接未建立".into()))?;
        conn.get_mut().write_all(format!("{line}\r\n").as_bytes()).await.map_err(ProtocolError::from_io)?;
        conn.get_mut().flush().await.map_err(ProtocolError::from_io)
    }

    /// 读一行；行尾 `{n}` → 内联读 n 字节继续拼行（字面量内联，M1 解析器约定）。
    ///
    /// B 修复：任何读取错误（literal 3s 短超时 / 声明长度未收齐 / 截断 / 断线）
    /// 都意味着流已错位或不可用 → 丢弃连接（conn=None、selected=None），
    /// 调用方据此报错、引擎走 `reconnect_provider`；不再用 30s 盲等污染后续响应。
    async fn read_line_with_literals(&mut self) -> Result<Vec<u8>, ProtocolError> {
        let result = {
            let Some(conn) = self.conn.as_mut() else {
                return Err(ProtocolError::Proto("连接未建立".into()));
            };
            read_logical_line(conn).await
        };
        if result.is_err() {
            self.conn = None;
            self.selected = None;
        }
        result
    }

    async fn read_line_timeout(&mut self, timeout: Duration) -> Result<Vec<u8>, ProtocolError> {
        match tokio::time::timeout(timeout, self.read_line_with_literals()).await {
            Ok(r) => r,
            Err(_) => Err(ProtocolError::Timeout(format!("读行超时 {timeout:?}"))),
        }
    }

    /// 执行一条 tagged 命令，返回 (全部响应行, 最终状态, 状态行文本)。
    async fn command(&mut self, cmd: &str) -> Result<(Vec<Vec<u8>>, bool, String), ProtocolError> {
        let tag = self.tag();
        self.write_line(&format!("{tag} {cmd}")).await?;
        let mut lines = Vec::new();
        let final_kind = loop {
            let line = match self.read_line_timeout(Duration::from_secs(30)).await {
                Ok(l) => l,
                Err(e) => {
                    // 命令响应读超时：流可能停在行/字面量中途（已错位）→ 丢弃连接重连。
                    self.conn = None;
                    self.selected = None;
                    return Err(e);
                }
            };
            let kind = imap_parser::classify_line(&line);
            match &kind {
                LineKind::Tagged { tag: t, .. } if *t == tag => {
                    lines.push(line);
                    break kind;
                }
                _ => lines.push(line),
            }
        };
        let LineKind::Tagged { ok, bad, text, .. } = final_kind else {
            return Err(ProtocolError::Proto("命令终止行缺失".into()));
        };
        if bad {
            return Err(ProtocolError::Proto(format!("BAD: {text}")));
        }
        Ok((lines, ok, text))
    }

    async fn capability(&mut self) -> Result<Capabilities, ProtocolError> {
        let (lines, ok, text) = self.command("CAPABILITY").await?;
        if !ok {
            return Err(ProtocolError::Proto(format!("CAPABILITY 失败: {text}")));
        }
        let mut caps = Vec::new();
        for l in &lines {
            if let LineKind::Untagged(u) = imap_parser::classify_line(l) {
                if let Ok(items) = imap_parser::parse_items(&u) {
                    if matches!(items.first(), Some(i) if i.as_str().map(|s| s.eq_ignore_ascii_case("CAPABILITY")).unwrap_or(false)) {
                        for i in &items[1..] {
                            if let Some(s) = i.as_str() {
                                caps.push(s.to_string());
                            }
                        }
                    }
                }
            }
        }
        self.capabilities = caps;
        Ok(Capabilities::from_list(&self.capabilities))
    }

    /// TCP/TLS 建立（STARTTLS 在 connect 序列内完成升级，07 §8.3）。
    async fn establish(&mut self) -> Result<(), ProtocolError> {
        let cfg = &self.config;
        let timeout = cfg.connect_timeout.unwrap_or(Duration::from_secs(15));
        // M1-W34：代理经 dial_with_proxy（None = 直连回归路径）
        let tcp = dial_with_proxy(cfg.proxy.as_ref(), &cfg.host, cfg.port, timeout)
            .await
            .map_err(|e| match e {
                ProtocolError::Timeout(m) => ProtocolError::Timeout(format!("IMAP {m}")),
                other => other,
            })?;

        let starttls = cfg.security == Security::Starttls;
        let tls_now = cfg.security == Security::Tls;
        let mut stream = if tls_now {
            let sni = ServerName::try_from(cfg.host.clone())
                .map_err(|_| ProtocolError::Tls("SNI 主机名非法".into()))?;
            Stream::Tls(connector().connect(sni, tcp).await.map_err(|e| ProtocolError::Tls(e.to_string()))?)
        } else {
            Stream::Plain(tcp)
        };
        // 问候语
        let mut greeting = Vec::new();
        {
            let mut rd = BufReader::new(&mut stream);
            rd.read_until(b'\n', &mut greeting).await.map_err(ProtocolError::from_io)?;
        }
        if greeting.is_empty() {
            // R-20261216-004：连接建立后对端立即 EOF（无问候）——归为断线而非协议异常。
            return Err(ProtocolError::ConnectionClosed("问候前连接关闭（EOF）".into()));
        }
        let g = String::from_utf8_lossy(&greeting);
        if !g.starts_with("* OK") && !g.starts_with("* PREAUTH") {
            return Err(ProtocolError::Proto(format!("异常问候: {}", g.trim())));
        }
        self.conn = Some(BufReader::new(stream));
        if starttls {
            let caps = self.capability().await?;
            if !caps.starttls_seen {
                return Err(ProtocolError::Proto(
                    "服务器无 STARTTLS 能力（143 端口强校验口径应改用 993）".into(),
                ));
            }
            let (lines, ok, text) = self.command("STARTTLS").await?;
            if !ok {
                return Err(ProtocolError::Tls(format!("STARTTLS 被拒: {text}")));
            }
            let _ = lines;
            // 升级：取回底层流（读缓冲已排空）
            let br = self.conn.take().ok_or_else(|| ProtocolError::Proto("连接状态异常".into()))?;
            let plain = match br.into_inner() {
                Stream::Plain(tcp) => tcp,
                Stream::Tls(_) => return Err(ProtocolError::Proto("连接已是 TLS".into())),
            };
            let sni = ServerName::try_from(self.config.host.clone())
                .map_err(|_| ProtocolError::Tls("SNI 主机名非法".into()))?;
            let tls = connector()
                .connect(sni, plain)
                .await
                .map_err(|e| ProtocolError::Tls(e.to_string()))?;
            self.conn = Some(BufReader::new(Stream::Tls(tls)));
            // 升级后第二次 CAPABILITY：断言无降级剥离（07 §8.3）
            let _ = self.capability().await?;
        }
        Ok(())
    }

    fn selected_or_err(&self, folder: &str) -> Result<(), ProtocolError> {
        match &self.selected {
            Some(f) if f == folder => Ok(()),
            Some(f) => Err(ProtocolError::Proto(format!("当前 SELECT 的是 {f}，需先 SELECT {folder}"))),
            None => Err(ProtocolError::Proto("未 SELECT 文件夹".into())),
        }
    }
}

#[async_trait]
impl MailProvider for ImapClient {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Imap
    }

    async fn connect(&mut self) -> Result<Capabilities, ProtocolError> {
        self.establish().await?;
        self.capability().await
    }

    async fn login(&mut self, username: &str, secret: &str) -> Result<Capabilities, ProtocolError> {
        let quoted_user = format!("\"{}\"", username.replace('"', "\\\""));
        let quoted_secret = format!("\"{}\"", secret.replace('"', "\\\""));
        let (_, ok, text) = self
            .command(&format!("LOGIN {quoted_user} {quoted_secret}"))
            .await?;
        if !ok {
            return Err(ProtocolError::Auth(text));
        }
        Ok(Capabilities::from_list(&self.capabilities))
    }

    async fn login_xoauth2(
        &mut self,
        username: &str,
        access_token: &str,
    ) -> Result<Capabilities, ProtocolError> {
        let b64 = sasl_xoauth2(username, access_token);
        let (_, ok, text) = self.command(&format!("AUTHENTICATE XOAUTH2 {b64}")).await?;
        if !ok {
            return Err(ProtocolError::Auth(text));
        }
        Ok(Capabilities::from_list(&self.capabilities))
    }

    async fn list_folders(&mut self) -> Result<Vec<RemoteFolder>, ProtocolError> {
        // RFC 6154：服务器声明 SPECIAL-USE 能力时请求 SPECIAL-USE 属性，
        // 否则走普通 LIST（属性仍可能随服务器默认返回）。
        let special_use_cap = self
            .capabilities
            .iter()
            .any(|c| c.eq_ignore_ascii_case("SPECIAL-USE"));
        let cmd = if special_use_cap {
            r#"LIST "" "*" RETURN (SPECIAL-USE)"#
        } else {
            r#"LIST "" "*""#
        };
        let (lines, ok, text) = self.command(cmd).await?;
        if !ok {
            return Err(ProtocolError::Proto(format!("LIST 失败: {text}")));
        }
        let mut out = Vec::new();
        for l in &lines {
            if let LineKind::Untagged(u) = imap_parser::classify_line(l) {
                if let Some((attrs, delimiter, name)) = imap_parser::parse_list_response(&u) {
                    // R-20261216-004：attrs 优先；缺省时按解码后的名称精确回退
                    // （INBOX.* 不做标准识别，见 SpecialUse::resolve_special_use）。
                    let special_use =
                        jmail_model::SpecialUse::resolve_special_use(&attrs, &name);
                    out.push(RemoteFolder {
                        name,
                        special_use,
                        attrs,
                        delimiter,
                        exists: None,
                    });
                }
            }
        }
        Ok(out)
    }

    async fn select(&mut self, folder: &str) -> Result<SelectedFolder, ProtocolError> {
        let quoted = format!("\"{}\"", folder.replace('"', "\\\""));
        let (lines, ok, text) = self.command(&format!("SELECT {quoted}")).await?;
        if !ok {
            self.selected = None;
            return Err(ProtocolError::Proto(format!("SELECT 失败: {text}")));
        }
        let mut sel = SelectedFolder { exists: 0, uidvalidity: 0, uidnext: 0, highest_modseq: None, read_only: false };
        for l in &lines {
            let s = String::from_utf8_lossy(l);
            if let Some(rest) = s.strip_prefix("* ") {
                if let Some(n) = rest.split_whitespace().next().and_then(|x| x.parse::<u32>().ok()) {
                    if rest.contains("EXISTS") {
                        sel.exists = n;
                    } else if rest.contains("RECENT") {
                        // W2 计入未读统计
                    }
                }
                if let Some(idx) = s.find("[UIDVALIDITY ") {
                    sel.uidvalidity = s[idx + 13..]
                        .split(|c: char| !c.is_ascii_digit())
                        .next()
                        .and_then(|d| d.parse().ok())
                        .unwrap_or(0);
                }
                if let Some(idx) = s.find("[UIDNEXT ") {
                    sel.uidnext = s[idx + 9..]
                        .split(|c: char| !c.is_ascii_digit())
                        .next()
                        .and_then(|d| d.parse().ok())
                        .unwrap_or(0);
                }
                if let Some(idx) = s.find("[HIGHESTMODSEQ ") {
                    sel.highest_modseq = s[idx + 15..]
                        .split(|c: char| !c.is_ascii_digit())
                        .next()
                        .and_then(|d| d.parse().ok());
                }
            }
            if s.contains("[READ-ONLY") {
                sel.read_only = true;
            }
        }
        self.selected = Some(folder.to_string());
        Ok(sel)
    }

    /// T2（R-20261211-007）：首同步 `SINCE` 窗口 → 窗口内最小 uid。
    ///
    /// **R-20261211-021 补齐接线**：固有实现 `ImapClient::first_uid_since` 早已存在，
    /// 但此前没有转发到 trait 面 → `MailProvider` 的默认实现恒返回 `Unsupported`，
    /// 引擎（`apply_since_window`）据此**静默回退**「最近 N 封」口径，收信窗口在
    /// 真实 IMAP 路径上从未生效（`cargo test -p jmail-protocol` 的 dead_code 警告
    /// 「method first_uid_since is never used」即该缺口的显影）。此处一行转发修正；
    /// 未实现该方法的测试替身仍走 trait 默认（向后兼容）。
    async fn first_uid_since(
        &mut self,
        folder: &str,
        since: &str,
    ) -> Result<Option<u32>, ProtocolError> {
        ImapClient::first_uid_since(self, folder, since).await
    }

    /// A 修复：SINCE 命中 UID 全集（不再只回 min 让引擎按连续区间抓窗外旧信）。
    async fn uids_since(
        &mut self,
        folder: &str,
        since: &str,
    ) -> Result<Vec<u32>, ProtocolError> {
        ImapClient::uids_since(self, folder, since).await
    }

    /// A 修复：全量窗（window=0）UID 全集（`UID SEARCH ALL`）。
    async fn all_uids(&mut self, folder: &str) -> Result<Vec<u32>, ProtocolError> {
        ImapClient::all_uids(self, folder).await
    }

    /// A 修复：按 UID 集合 `UID FETCH 3,5,6 (...)` 批量取头/信封。
    async fn fetch_uid_set(
        &mut self,
        folder: &str,
        uids: &[u32],
    ) -> Result<Vec<FetchedMessage>, ProtocolError> {
        ImapClient::fetch_uid_set(self, folder, uids).await
    }

    /// A 修复：按 UID 集合 `UID FETCH 3,5,6 (UID BODY.PEEK[TEXT])` 批量取正文。
    async fn fetch_body_set(
        &mut self,
        folder: &str,
        uids: &[u32],
    ) -> Result<Vec<(u32, Vec<u8>)>, ProtocolError> {
        ImapClient::fetch_body_set(self, folder, uids).await
    }

    async fn fetch_uid_range(
        &mut self,
        folder: &str,
        from_uid: u32,
        to_uid: u32,
    ) -> Result<Vec<FetchedMessage>, ProtocolError> {
        self.selected_or_err(folder)?;
        let cmd = format!(
            "UID FETCH {from_uid}:{to_uid} (UID FLAGS INTERNALDATE ENVELOPE BODY.PEEK[HEADER])"
        );
        let (lines, ok, text) = self.command(&cmd).await?;
        if !ok {
            return Err(ProtocolError::Proto(format!("UID FETCH 失败: {text}")));
        }
        let mut out = Vec::new();
        for l in &lines {
            match imap_parser::classify_line(l) {
                LineKind::Untagged(_) => match imap_parser::parse_fetch_response(l) {
                    Ok(Some(attrs)) => out.push(attrs_to_message(attrs)),
                    Ok(None) => {
                        #[cfg(any(test, feature = "test-mocks"))]
                        eprintln!("[imap-debug] FETCH 行非 FETCH: {}", String::from_utf8_lossy(l));
                    }
                    Err(_e) => {
                        #[cfg(any(test, feature = "test-mocks"))]
                        eprintln!("[imap-debug] FETCH 解析失败 e={_e} 行={:?}", String::from_utf8_lossy(l));
                    }
                },
                _ => {}
            }
        }
        Ok(out)
    }

    async fn fetch_envelope(&mut self, folder: &str, uid: u32) -> Result<FetchedMessage, ProtocolError> {
        let msgs = self.fetch_uid_range(folder, uid, uid).await?;
        msgs.into_iter().next().ok_or_else(|| ProtocolError::NotFound(format!("UID {uid} 不存在")))
    }

    async fn fetch_body(&mut self, folder: &str, uid: u32) -> Result<Vec<u8>, ProtocolError> {
        self.selected_or_err(folder)?;
        let cmd = format!("UID FETCH {uid} (BODY.PEEK[TEXT])");
        let (lines, ok, text) = self.command(&cmd).await?;
        if !ok {
            return Err(ProtocolError::Proto(format!("取正文失败: {text}")));
        }
        for l in &lines {
            if let LineKind::Untagged(_) = imap_parser::classify_line(l) {
                if let Ok(Some(attrs)) = imap_parser::parse_fetch_response(l) {
                    if let Some(b) = attrs.body {
                        return Ok(b);
                    }
                }
            }
        }
        Err(ProtocolError::Proto("响应未含 BODY[TEXT]".into()))
    }

    /// UID 窗口批量正文（M1-W3 缺口 #9）：`UID FETCH {a}:{b} (UID BODY.PEEK[TEXT])`
    /// 单 RTT 拉整窗正文；逐行解析 FETCH 响应提取 (uid, body)。
    async fn fetch_body_range(
        &mut self,
        folder: &str,
        from_uid: u32,
        to_uid: u32,
    ) -> Result<Vec<(u32, Vec<u8>)>, ProtocolError> {
        self.selected_or_err(folder)?;
        let cmd = format!("UID FETCH {from_uid}:{to_uid} (UID BODY.PEEK[TEXT])");
        let (lines, ok, text) = self.command(&cmd).await?;
        if !ok {
            return Err(ProtocolError::Proto(format!("批量取正文失败: {text}")));
        }
        let mut out = Vec::new();
        for l in &lines {
            if let LineKind::Untagged(_) = imap_parser::classify_line(l) {
                if let Ok(Some(attrs)) = imap_parser::parse_fetch_response(l) {
                    if let (Some(uid), Some(b)) = (attrs.uid, attrs.body) {
                        out.push((uid, b));
                    }
                }
            }
        }
        Ok(out)
    }

    /// R-20261203-018：按需拉取指定 MIME 部件（附件下载）。
    /// `part` 为 RFC 3501 部件路径（"2"、"1.2"）；空串 = BODY[TEXT] 全段兜底。
    /// 发送 BODY.PEEK（不改 \Seen 标志）；响应 `BODY[2] {n}` 字面量进 attrs.body。
    async fn fetch_body_part(
        &mut self,
        folder: &str,
        uid: u32,
        part: &str,
    ) -> Result<Vec<u8>, ProtocolError> {
        self.selected_or_err(folder)?;
        let section = if part.is_empty() { "TEXT".to_string() } else { part.to_string() };
        let cmd = format!("UID FETCH {uid} (BODY.PEEK[{section}])");
        let (lines, ok, text) = self.command(&cmd).await?;
        if !ok {
            return Err(ProtocolError::Proto(format!("取附件部件失败: {text}")));
        }
        for l in &lines {
            if let LineKind::Untagged(_) = imap_parser::classify_line(l) {
                if let Ok(Some(attrs)) = imap_parser::parse_fetch_response(l) {
                    if let Some(b) = attrs.body {
                        return Ok(b);
                    }
                }
            }
        }
        Err(ProtocolError::Proto(format!("响应未含 BODY[{section}]")))
    }

    async fn idle_once(&mut self, folder: &str, max_wait: Duration) -> Result<IdleEvent, ProtocolError> {
        self.selected_or_err(folder)?;
        if !Capabilities::from_list(&self.capabilities).idle {
            return Err(ProtocolError::Unsupported("服务器无 IDLE 能力".into()));
        }
        let tag = self.tag();
        self.write_line(&format!("{tag} IDLE")).await?;
        // 等待 continuation
        let cont = self.read_line_timeout(Duration::from_secs(10)).await?;
        if !matches!(imap_parser::classify_line(&cont), LineKind::Continuation(_)) {
            return Err(ProtocolError::Proto(format!("IDLE 未进入等待态: {}", String::from_utf8_lossy(&cont))));
        }
        // 等事件（deadline = max_wait）
        let event = match self.read_line_timeout(max_wait).await {
            Ok(line) => match imap_parser::classify_line(&line) {
                LineKind::Untagged(u) => {
                    imap_parser::parse_untagged_event(&u).unwrap_or(IdleEvent::Quiet)
                }
                _ => IdleEvent::Quiet,
            },
            Err(ProtocolError::Timeout(_)) => IdleEvent::Quiet,
            Err(e) => return Err(e),
        };
        // DONE 收尾
        self.write_line("DONE").await?;
        loop {
            let line = self.read_line_timeout(Duration::from_secs(10)).await?;
            if let LineKind::Tagged { tag: t, ok, text, .. } = imap_parser::classify_line(&line) {
                if t == tag {
                    if !ok {
                        return Err(ProtocolError::Proto(format!("IDLE 结束异常: {text}")));
                    }
                    break;
                }
            }
        }
        Ok(event)
    }

    async fn append(&mut self, folder: &str, mime: &[u8], flags: &str) -> Result<u32, ProtocolError> {
        let quoted = format!("\"{}\"", folder.replace('"', "\\\""));
        let flags_part = if flags.is_empty() { String::new() } else { format!(" ({flags})") };
        let tag = self.tag();
        // APPEND 用字面量上传（等待 continuation）
        self.write_line(&format!("{tag} APPEND {quoted}{flags_part} {{{}}}", mime.len())).await?;
        let cont = self.read_line_timeout(Duration::from_secs(10)).await?;
        if !matches!(imap_parser::classify_line(&cont), LineKind::Continuation(_)) {
            return Err(ProtocolError::Proto("APPEND 未收到 continuation".into()));
        }
        let conn = self.conn.as_mut().ok_or_else(|| ProtocolError::Proto("连接未建立".into()))?;
        conn.get_mut().write_all(mime).await.map_err(ProtocolError::from_io)?;
        conn.get_mut().write_all(b"\r\n").await.map_err(ProtocolError::from_io)?;
        conn.get_mut().flush().await.map_err(ProtocolError::from_io)?;
        loop {
            let line = self.read_line_timeout(Duration::from_secs(60)).await?;
            if let LineKind::Tagged { tag: t, ok, text, .. } = imap_parser::classify_line(&line) {
                if t == tag {
                    if !ok {
                        return Err(ProtocolError::Proto(format!("APPEND 被拒: {text}")));
                    }
                    // APPENDUID <uidvalidity> <uid>（uid 可能带 `]` 后缀）
                    if let Some(idx) = text.find("APPENDUID ") {
                        let rest = &text[idx + 10..];
                        if let Some(uid_str) = rest.split_whitespace().nth(1) {
                            let digits: String =
                                uid_str.chars().take_while(|c| c.is_ascii_digit()).collect();
                            return digits
                                .parse()
                                .map_err(|_| ProtocolError::Proto("APPENDUID 不可解析".into()));
                        }
                    }
                    return Ok(0);
                }
            }
        }
    }

    async fn logout(&mut self) -> Result<(), ProtocolError> {
        if self.conn.is_some() {
            let _ = self.command("LOGOUT").await;
            self.conn = None;
            self.selected = None;
        }
        Ok(())
    }

    async fn create_folder(&mut self, folder: &str) -> Result<(), ProtocolError> {
        let quoted = format!("\"{}\"", folder.replace('"', "\\\""));
        let (_lines, ok, text) = self.command(&format!("CREATE {quoted}")).await?;
        if ok {
            Ok(())
        } else {
            Err(ProtocolError::Proto(format!("CREATE 被拒: {text}")))
        }
    }

    async fn rename_folder(&mut self, from: &str, to: &str) -> Result<(), ProtocolError> {
        let q = |s: &str| format!("\"{}\"", s.replace('"', "\\\""));
        let (_lines, ok, text) = self.command(&format!("RENAME {} {}", q(from), q(to))).await?;
        if ok {
            Ok(())
        } else {
            Err(ProtocolError::Proto(format!("RENAME 被拒: {text}")))
        }
    }

    /// R-20261204-100⑤：删除文件夹（幂等语义）——远端返回 NONEXISTENT（夹已
    /// 不存在：此前删过远端已生效但本地残留，或从未同步上去）时**视为删除成功**，
    /// 调用方（jmail-api delete_folder）继续本地级联清理，不再对用户弹错。
    /// 其余拒绝（NO/BAD 非幂等错误）照常报错。
    async fn delete_folder(&mut self, folder: &str) -> Result<(), ProtocolError> {
        let quoted = format!("\"{}\"", folder.replace('"', "\\\""));
        let (_lines, ok, text) = self.command(&format!("DELETE {quoted}")).await?;
        if ok {
            return Ok(());
        }
        // 幂等分支：夹不存在 = 删除目标态已达成（RFC 9051 NONEXISTENT 响应码；
        // 兼容服务器文案变体 "Folder not exist" / "doesn't exist" / "No such mailbox"）
        let lower = text.to_ascii_lowercase();
        if lower.contains("nonexistent")
            || lower.contains("not exist")
            || lower.contains("doesn't exist")
            || lower.contains("does not exist")
            || lower.contains("no such mailbox")
            || lower.contains("no such folder")
        {
            return Ok(());
        }
        Err(ProtocolError::Proto(format!("DELETE 被拒: {text}")))
    }

    async fn store_flags(&mut self, folder: &str, uid_set: &str, query: &str) -> Result<(), ProtocolError> {
        self.selected_or_err(folder)?;
        let (_lines, ok, text) = self.command(&format!("UID STORE {uid_set} {query}")).await?;
        if ok {
            Ok(())
        } else {
            Err(ProtocolError::Proto(format!("STORE 被拒: {text}")))
        }
    }

    /// W14 R-048：UID COPY（转移；先 SELECT 源再 COPY）。
    /// R-20261204-103⑤⑥：实现转调固有 `copy_uid_with_copyuid` 并丢弃 COPYUID
    /// 返回值——trait 签名保持原样（既有调用面零变化），真实 (uidvalidity, uid)
    /// 由固有方法供新调用面使用。
    async fn copy_uid(&mut self, from: &str, uid: u32, to: &str) -> Result<(), ProtocolError> {
        self.copy_uid_with_copyuid(from, uid, to).await.map(|_| ())
    }

    /// R-20261204-103⑪：trait 面委托固有方法——sync 回放 move/copy 意图经
    /// MailProvider 泛型调用时同样拿到真实 COPYUID。
    async fn copy_uid_with_copyuid(
        &mut self,
        from: &str,
        uid: u32,
        to: &str,
    ) -> Result<(u32, u32), ProtocolError> {
        ImapClient::copy_uid_with_copyuid(self, from, uid, to).await
    }

    /// W14 R-048：CLOSE（隐式 EXPUNGE + 退出选中态；无 untagged 响应）。
    async fn expunge_folder(&mut self, folder: &str) -> Result<(), ProtocolError> {
        self.selected_or_err(folder)?;
        let (_lines, ok, text) = self.command("CLOSE").await?;
        self.selected = None;
        if ok {
            Ok(())
        } else {
            Err(ProtocolError::Proto(format!("CLOSE 被拒: {text}")))
        }
    }
}

// ── R-20261204-103⑤⑥：UIDPLUS 扩展原语（固有方法，非 MailProvider 面）──────
// 调用方（jmail-api move/copy 路径）均持具体 ImapClient，不走 trait 对象；
// trait copy_uid 签名保持原样（上方 impl 已转调本块方法，行为零变化）。

/// 解析响应行集合中的 `[COPYUID <uidvalidity> <src-uids> <dst-uids>]` 响应码
/// （RFC 4315 §3.2）：主流服务器（QQ 等）把它附在 tagged OK 行，untagged
/// `* OK [COPYUID …]` 形态同样兼容——逐行找 COPYUID 子串即可。dst 为 uid-set
/// 时取**最后一个**（与 src-set 逐位对应；单目标即其本身）。
/// 全部行均无 COPYUID → None（老服务器无 UIDPLUS，调用方回退 UIDNEXT 推定）。
fn parse_copyuid(lines: &[Vec<u8>]) -> Option<(u32, u32)> {
    for l in lines {
        let s = String::from_utf8_lossy(l);
        let up = s.to_ascii_uppercase();
        // 本行不含 COPYUID → 继续下一行（? 会整体返回 None，不可用）
        let Some(p) = up.find("COPYUID") else { continue };
        let rest = s[p + "COPYUID".len()..].trim();
        // 防御性截断：`<uv> <src> <dst>]<可选文案>` → 只取 `]` 前的三段
        let rest = rest.split(']').next().unwrap_or(rest);
        let mut it = rest.split_whitespace();
        let uv: u32 = it.next()?.parse().ok()?;
        let _src = it.next()?;
        let dst = it.next()?;
        // dst-set 形如 `99` 或 `99:101`（多目标区间）→ 取最后一个 uid
        let last = dst.split(':').next_back()?.parse::<u32>().ok()?;
        return Some((uv, last));
    }
    None
}

impl ImapClient {
    /// R-20261204-103⑤⑥：UID COPY（同 trait copy_uid 语义），额外解析 COPYUID
    /// 响应码 → `(new_uid_validity, new_uid)`（多目标取 dst 最后一个）。服务器未
    /// 回 COPYUID（无 UIDPLUS 老服务器）→ `(0, 0)`，调用方回退 UIDNEXT-1 推定。
    pub async fn copy_uid_with_copyuid(
        &mut self,
        from: &str,
        uid: u32,
        to: &str,
    ) -> Result<(u32, u32), ProtocolError> {
        self.selected_or_err(from)?;
        let q = |s: &str| format!("\"{}\"", s.replace('"', "\\\""));
        let (lines, ok, text) = self.command(&format!("UID COPY {uid} {}", q(to))).await?;
        if ok {
            Ok(parse_copyuid(&lines).unwrap_or((0, 0)))
        } else {
            Err(ProtocolError::Proto(format!("UID COPY 被拒: {text}")))
        }
    }

    /// R-20261204-103⑤⑥：`UID SEARCH HEADER Message-ID "<mid>"`——源夹内按
    /// Message-ID 复核真实 uid。QQ 反垃圾把原件服务端清理/过滤后本地 uid 失联，
    /// COPY 被拒 `[NONEXISTENT] Mails not exist` 时先复核：命中 = 服务端仍有
    /// 原件（本地 uid 错位），可改真实 uid 重试 COPY；零命中 = 确已清理。
    /// 返回全部命中 uid（常规 0 或 1 个；`* SEARCH` 空响应 = 零命中）。
    pub async fn search_uid_message_id(
        &mut self,
        folder: &str,
        mid: &str,
    ) -> Result<Vec<u32>, ProtocolError> {
        self.selected_or_err(folder)?;
        let safe = mid.replace('"', "\\\"");
        let (_lines, ok, text) = self
            .command(&format!("UID SEARCH HEADER Message-ID \"{safe}\""))
            .await?;
        if !ok {
            return Err(ProtocolError::Proto(format!("UID SEARCH 被拒: {text}")));
        }
        let mut hits = Vec::new();
        for l in &_lines {
            if let LineKind::Untagged(u) = imap_parser::classify_line(l) {
                hits.extend(imap_parser::parse_search_response(&u));
            }
        }
        Ok(hits)
    }

    /// T2（R-20261211-007 收信窗口）：`UID SEARCH SINCE <d-Mon-yyyy>` → 窗口内
    /// 最小 UID（`None` = 该文件夹窗口内无邮件）。
    ///
    /// 只用于**首同步**裁剪（引擎在非增量路径调用）；增量路径按 last_uid 续拉，
    /// 不经此处。`since` 已由调用方按 RFC 3501 §9 格式化（英文月缩写恒不本地化），
    /// 此处再做一次字符白名单校验，杜绝命令拼接注入。
    async fn first_uid_since(
        &mut self,
        folder: &str,
        since: &str,
    ) -> Result<Option<u32>, ProtocolError> {
        Ok(self.uids_since(folder, since).await?.into_iter().min())
    }

    /// A 修复：`UID SEARCH SINCE <d-Mon-yyyy>` → 窗口内 **UID 全集**。
    ///
    /// 引擎据此按 UID 集合抓取（`UID FETCH 3,5,6`），不再只取 min 后按
    /// `[min..max]` 连续区间抓取窗外旧邮件（6xm 服务器对旧邮件回畸形 literal）。
    pub async fn uids_since(
        &mut self,
        folder: &str,
        since: &str,
    ) -> Result<Vec<u32>, ProtocolError> {
        self.selected_or_err(folder)?;
        if since.is_empty() || !since.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err(ProtocolError::Proto(format!("非法 SINCE 日期: {since:?}")));
        }
        let (lines, ok, text) = self.command(&format!("UID SEARCH SINCE {since}")).await?;
        if !ok {
            return Err(ProtocolError::Proto(format!("UID SEARCH SINCE 被拒: {text}")));
        }
        Ok(collect_search_hits(&lines))
    }

    /// A 修复：全量窗口（window=0）`UID SEARCH ALL` → 该夹全部 UID。
    pub async fn all_uids(&mut self, folder: &str) -> Result<Vec<u32>, ProtocolError> {
        self.selected_or_err(folder)?;
        let (lines, ok, text) = self.command("UID SEARCH ALL").await?;
        if !ok {
            return Err(ProtocolError::Proto(format!("UID SEARCH ALL 被拒: {text}")));
        }
        Ok(collect_search_hits(&lines))
    }

    /// A 修复：按显式 UID 集合批量取信封+头（`UID FETCH 3,5,6 (...)`，单 RTT）。
    pub async fn fetch_uid_set(
        &mut self,
        folder: &str,
        uids: &[u32],
    ) -> Result<Vec<FetchedMessage>, ProtocolError> {
        self.selected_or_err(folder)?;
        if uids.is_empty() {
            return Ok(Vec::new());
        }
        let set = uid_set_to_string(uids)?;
        let cmd = format!(
            "UID FETCH {set} (UID FLAGS INTERNALDATE ENVELOPE BODY.PEEK[HEADER])"
        );
        let (lines, ok, text) = self.command(&cmd).await?;
        if !ok {
            return Err(ProtocolError::Proto(format!("UID FETCH 失败: {text}")));
        }
        let mut out = Vec::new();
        for l in &lines {
            if let LineKind::Untagged(_) = imap_parser::classify_line(l) {
                if let Ok(Some(attrs)) = imap_parser::parse_fetch_response(l) {
                    out.push(attrs_to_message(attrs));
                }
            }
        }
        Ok(out)
    }

    /// A 修复：按显式 UID 集合批量取正文（`UID FETCH 3,5,6 (UID BODY.PEEK[TEXT])`）。
    pub async fn fetch_body_set(
        &mut self,
        folder: &str,
        uids: &[u32],
    ) -> Result<Vec<(u32, Vec<u8>)>, ProtocolError> {
        self.selected_or_err(folder)?;
        if uids.is_empty() {
            return Ok(Vec::new());
        }
        let set = uid_set_to_string(uids)?;
        let cmd = format!("UID FETCH {set} (UID BODY.PEEK[TEXT])");
        let (lines, ok, text) = self.command(&cmd).await?;
        if !ok {
            return Err(ProtocolError::Proto(format!("批量取正文失败: {text}")));
        }
        let mut out = Vec::new();
        for l in &lines {
            if let LineKind::Untagged(_) = imap_parser::classify_line(l) {
                if let Ok(Some(attrs)) = imap_parser::parse_fetch_response(l) {
                    if let (Some(uid), Some(b)) = (attrs.uid, attrs.body) {
                        out.push((uid, b));
                    }
                }
            }
        }
        Ok(out)
    }
}

/// `UID SEARCH` 响应行集合 → 命中 UID 列表（`* SEARCH 1 3 5`）。
fn collect_search_hits(lines: &[Vec<u8>]) -> Vec<u32> {
    let mut hits: Vec<u32> = Vec::new();
    for l in lines {
        if let LineKind::Untagged(u) = imap_parser::classify_line(l) {
            hits.extend(imap_parser::parse_search_response(&u));
        }
    }
    hits
}

/// 显式 UID 集合 → IMAP sequence-set 的逗号列表（`3,5,6`）。
/// 集合为空时由调用方短路；空集合不发起 FETCH。
fn uid_set_to_string(uids: &[u32]) -> Result<String, ProtocolError> {
    if uids.is_empty() {
        return Err(ProtocolError::Proto("UID 集合为空".into()));
    }
    let mut out = String::new();
    for (i, u) in uids.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&u.to_string());
    }
    Ok(out)
}

/// RFC 3501 §9 日期格式的月份缩写（**恒为英文**，不随 locale 变化）。
const IMAP_MONTHS: [&str; 12] =
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// UTC epoch **日数** → RFC 3501 §9 日期串 `d-Mon-yyyy`（日不补零）。
///
/// `SEARCH SINCE/BEFORE/ON` 的日期参数就是这个格式；用纯整数构日（Howard
/// Hinnant `civil_from_days`），不引入 chrono 依赖（workspace 选型未被推翻）。
pub fn imap_date_from_days(days_since_epoch: i64) -> String {
    let z = days_since_epoch + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365; // [0, 399]
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    let year = if m <= 2 { y + 1 } else { y };
    format!("{d}-{}-{year}", IMAP_MONTHS[(m - 1) as usize])
}

/// RFC 3501 §9 日期串 `d-Mon-yyyy` → UTC epoch **日数**（非法/月名错 = None）。
/// 与 [`imap_date_from_days`] 互逆；测试 fixture 与 mock 服务端比对用。
pub fn imap_date_to_days(date: &str) -> Option<i64> {
    let mut it = date.trim().split('-');
    let d: i64 = it.next()?.trim().parse().ok()?;
    let mon = it.next()?.trim();
    let y: i64 = it.next()?.trim().parse().ok()?;
    if it.next().is_some() {
        return None; // 多余段（如带时间戳）→ 不认
    }
    if !(1..=31).contains(&d) || !(1970..=9999).contains(&y) {
        return None;
    }
    let m = IMAP_MONTHS.iter().position(|x| x.eq_ignore_ascii_case(mon))? as i64 + 1;
    // days_from_civil
    let yy = if m <= 2 { y - 1 } else { y };
    let era = if yy >= 0 { yy } else { yy - 399 } / 400;
    let yoe = yy - era * 400; // [0, 399]
    let mp = if m > 2 { m - 3 } else { m + 9 }; // [0, 11]
    let doy = (153 * mp + 2) / 5 + d - 1; // [0, 365]
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy; // [0, 146096]
    Some(era * 146097 + doe - 719468)
}

#[cfg(test)]
mod r103_copyuid_tests {
    use super::parse_copyuid;

    fn lines(v: &[&str]) -> Vec<Vec<u8>> {
        v.iter().map(|s| s.as_bytes().to_vec()).collect()
    }

    /// tagged OK 行内嵌 COPYUID（QQ/主流形态）：单目标 → (uidvalidity, dst)。
    #[test]
    fn r103_copyuid_tagged_single_target() {
        let ls = lines(&["* 5 EXISTS", "a2 OK [COPYUID 4242 7 99] COPY completed"]);
        assert_eq!(parse_copyuid(&ls), Some((4242, 99)));
    }

    /// 多目标 uid-set：dst 取最后一个（`99:101` → 101）。
    #[test]
    fn r103_copyuid_multi_target_takes_last() {
        let ls = lines(&["a3 OK [COPYUID 77 5,9 201:203] done"]);
        assert_eq!(parse_copyuid(&ls), Some((77, 203)));
    }

    /// untagged `* OK [COPYUID …]` 形态同样兼容（防御性）。
    #[test]
    fn r103_copyuid_untagged_form() {
        let ls = lines(&["* OK [COPYUID 4242 7 99]"]);
        assert_eq!(parse_copyuid(&ls), Some((4242, 99)));
    }

    /// 大小写混排（小写 copyuid 变体）不漏解析。
    #[test]
    fn r103_copyuid_case_insensitive() {
        let ls = lines(&["a4 Ok [copyuid 10 3 8]"]);
        assert_eq!(parse_copyuid(&ls), Some((10, 8)));
    }

    /// 无 UIDPLUS 老服务器（无 COPYUID 行）→ None；空集 → None。
    #[test]
    fn r103_copyuid_missing_yields_none() {
        assert_eq!(parse_copyuid(&lines(&["a5 OK COPY completed"])), None);
        assert_eq!(parse_copyuid(&[]), None);
    }

    /// 多行中首个含 COPYUID 的行生效（tagged 前 push 的 untagged 亦覆盖）。
    #[test]
    fn r103_copyuid_first_matching_line_wins() {
        let ls = lines(&["* OK [COPYUID 5 1 50]", "a6 OK [COPYUID 6 1 60] done"]);
        assert_eq!(parse_copyuid(&ls), Some((5, 50)));
    }
}

fn attrs_to_message(attrs: FetchAttrs) -> FetchedMessage {
    let envelope: Option<Envelope> = attrs.envelope;
    FetchedMessage {
        uid: attrs.uid.unwrap_or(attrs.seq),
        seq: attrs.seq,
        flags: attrs.flags,
        internal_date: attrs.internal_date,
        envelope,
        header: attrs.header,
        body: attrs.body,
        size: attrs.size,
    }
}

/// 便捷构造：LOGIN 会话（connect → login → 返回能力缓存）。
pub async fn connect_and_login(
    config: ImapConfig,
    username: &str,
    secret: &str,
) -> Result<(ImapClient, Capabilities), ProtocolError> {
    let mut c = ImapClient::new(config);
    c.connect().await?;
    let caps = c.login(username, secret).await?;
    Ok((c, caps))
}

/// 便捷构造：XOAUTH2 会话。
pub async fn connect_and_login_xoauth2(
    config: ImapConfig,
    username: &str,
    access_token: &str,
) -> Result<(ImapClient, Capabilities), ProtocolError> {
    let mut c = ImapClient::new(config);
    c.connect().await?;
    let caps = c.login_xoauth2(username, access_token).await?;
    Ok((c, caps))
}

// AUTH PLAIN 通道（AUTHENTICATE PLAIN b64）由 SMTP 侧与 M1-W2 IMAP 扩展复用 crate 根的 sasl_plain。
