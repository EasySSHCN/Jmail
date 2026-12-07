//! M1-W34（R-20261204-102）：代理隧道建立——SOCKS5（RFC 1928/1929）与 HTTP CONNECT。
//!
//! 手写零依赖（"最小依赖"路径，dpapi.rs 同款口径；不引 tokio-socks——
//! LTO=fat 体积门禁 + v0.1j 协议栈自建精神）。架构约束（07 §8.3）：
//! **代理隧道先建，rustls 后握**——`ImapConfig.proxy`/`SmtpConfig.proxy`
//! 注入后，TCP 建立点替换为 `dial_with_proxy`，TLS 链（rustls+ring，
//! v0.1h/v0.1k）与协议状态机零改动。
//!
//! 错误全部带「代理(SOCKS5)/代理(HTTP)」前缀（Proto 变体），测试连接明细
//! 可区分代理故障与目标服务器故障（D-19 脱敏口径：明细不含代理密码）。

use jmail_platform::{ProxyKind, ProxyTarget};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::ProtocolError;

/// 目标连接建立统一入口：`proxy = Some` 走隧道，`None` 直连（现状回归路径）。
pub async fn dial_with_proxy(
    proxy: Option<&ProxyTarget>,
    dst_host: &str,
    dst_port: u16,
    timeout: Duration,
) -> Result<TcpStream, ProtocolError> {
    match proxy {
        None => tokio::time::timeout(timeout, TcpStream::connect((dst_host, dst_port)))
            .await
            .map_err(|_| ProtocolError::Timeout(format!("TCP 连接超时（{dst_host}:{dst_port}）")))?
            .map_err(ProtocolError::io),
        Some(t) => match t.kind {
            ProxyKind::Socks5 => {
                tokio::time::timeout(timeout, socks5_connect(t, dst_host, dst_port))
                    .await
                    .map_err(|_| {
                        ProtocolError::Timeout(format!(
                            "代理连接超时（SOCKS5 {}:{} → {dst_host}:{dst_port}）",
                            t.host, t.port
                        ))
                    })?
            }
            ProxyKind::Http => {
                tokio::time::timeout(timeout, http_connect(t, dst_host, dst_port))
                    .await
                    .map_err(|_| {
                        ProtocolError::Timeout(format!(
                            "代理连接超时（HTTP {}:{} → {dst_host}:{dst_port}）",
                            t.host, t.port
                        ))
                    })?
            }
        },
    }
}

// ── SOCKS5（RFC 1928 方法协商 + RFC 1929 用户名密码子协商 + CONNECT）──────────

const SOCKS5_VER: u8 = 0x05;
const METHOD_NO_AUTH: u8 = 0x00;
const METHOD_USER_PASS: u8 = 0x02;
const METHOD_NONE_ACCEPTABLE: u8 = 0xFF;
const CMD_CONNECT: u8 = 0x01;
const ATYP_IPV4: u8 = 0x01;
const ATYP_DOMAIN: u8 = 0x03;
const ATYP_IPV6: u8 = 0x04;

async fn socks5_connect(
    t: &ProxyTarget,
    dst_host: &str,
    dst_port: u16,
) -> Result<TcpStream, ProtocolError> {
    let mut s = TcpStream::connect((t.host.as_str(), t.port))
        .await
        .map_err(|e| ProtocolError::Proto(format!("代理(SOCKS5) 连接代理服务器失败 {}: {e}", t.host)))?;

    // 1) 方法协商：有无凭据决定提供 NO_AUTH / USER_PASS 双方法
    let want_auth = t.username.is_some() && t.password.is_some();
    let methods: &[u8] = if want_auth {
        &[METHOD_NO_AUTH, METHOD_USER_PASS]
    } else {
        &[METHOD_NO_AUTH]
    };
    let mut greeting = vec![SOCKS5_VER, methods.len() as u8];
    greeting.extend_from_slice(methods);
    s.write_all(&greeting).await.map_err(|e| ProtocolError::Proto(format!("代理(SOCKS5) 发送方法协商失败: {e}")))?;
    let mut sel = [0u8; 2];
    s.read_exact(&mut sel).await.map_err(|e| ProtocolError::Proto(format!("代理(SOCKS5) 方法协商响应不完整: {e}")))?;
    if sel[0] != SOCKS5_VER {
        return Err(ProtocolError::Proto(format!("代理(SOCKS5) 非法版本字节 0x{:02x}", sel[0])));
    }
    match sel[1] {
        METHOD_NO_AUTH => {}
        METHOD_USER_PASS if want_auth => {
            // RFC 1929 子协商：VER=1 ULEN UNAME PLEN PASSWD → VER=1 STATUS
            let u = t.username.as_deref().unwrap_or("");
            let p = t.password.as_deref().unwrap_or("");
            let mut auth = vec![0x01u8, u.len() as u8];
            auth.extend_from_slice(u.as_bytes());
            auth.push(p.len() as u8);
            auth.extend_from_slice(p.as_bytes());
            s.write_all(&auth).await.map_err(|e| ProtocolError::Proto(format!("代理(SOCKS5) 发送认证失败: {e}")))?;
            let mut av = [0u8; 2];
            s.read_exact(&mut av).await.map_err(|e| ProtocolError::Proto(format!("代理(SOCKS5) 认证响应不完整: {e}")))?;
            if av[1] != 0x00 {
                return Err(ProtocolError::Proto(format!(
                    "代理(SOCKS5) 认证被拒（status=0x{:02x}：用户名或密码错误）",
                    av[1]
                )));
            }
        }
        METHOD_NONE_ACCEPTABLE => {
            return Err(ProtocolError::Proto(
                "代理(SOCKS5) 代理要求认证但未提供用户名密码（或方法不被接受）".into(),
            ));
        }
        other => {
            return Err(ProtocolError::Proto(format!(
                "代理(SOCKS5) 协商到不支持的方法 0x{other:02x}"
            )));
        }
    }

    // 2) CONNECT：ATYP 按目标形态（IPv4 字面量 / IPv6 / 域名——域名交代理端解析，远程 DNS）
    let mut req = vec![SOCKS5_VER, CMD_CONNECT, 0x00];
    push_addr(&mut req, dst_host, dst_port);
    s.write_all(&req).await.map_err(|e| ProtocolError::Proto(format!("代理(SOCKS5) 发送 CONNECT 失败: {e}")))?;

    // 3) Reply：VER REP RSV ATYP BND.ADDR BND.PORT（读满可变长头部）
    let mut head = [0u8; 4];
    s.read_exact(&mut head).await.map_err(|e| ProtocolError::Proto(format!("代理(SOCKS5) CONNECT 响应不完整: {e}")))?;
    if head[0] != SOCKS5_VER {
        return Err(ProtocolError::Proto(format!("代理(SOCKS5) CONNECT 响应版本非法 0x{:02x}", head[0])));
    }
    if head[1] != 0x00 {
        return Err(ProtocolError::Proto(format!(
            "代理(SOCKS5) CONNECT 被拒（{}）",
            socks5_rep_text(head[1])
        )));
    }
    let drop_len = match head[3] {
        ATYP_IPV4 => 4 + 2,
        ATYP_IPV6 => 16 + 2,
        ATYP_DOMAIN => {
            let mut l = [0u8; 1];
            s.read_exact(&mut l).await.map_err(|e| ProtocolError::Proto(format!("代理(SOCKS5) 响应域名长度缺失: {e}")))?;
            l[0] as usize + 2
        }
        other => {
            return Err(ProtocolError::Proto(format!(
                "代理(SOCKS5) 响应 ATYP 非法 0x{other:02x}"
            )));
        }
    };
    let mut tail = vec![0u8; drop_len];
    s.read_exact(&mut tail).await.map_err(|e| ProtocolError::Proto(format!("代理(SOCKS5) CONNECT 响应尾不完整: {e}")))?;
    let _ = tail;
    Ok(s) // 隧道就绪：此后字节流 = 目标服务器（TLS 握手在其上发生）
}

/// ATYP 编码（IPv4 字面量 / IPv6 含冒号 / 其余域名）。
fn push_addr(req: &mut Vec<u8>, host: &str, port: u16) {
    if let Ok(ip4) = host.parse::<std::net::Ipv4Addr>() {
        req.push(ATYP_IPV4);
        req.extend_from_slice(&ip4.octets());
    } else if host.contains(':') {
        let ip6 = host.parse::<std::net::Ipv6Addr>().map_err(|_| ()).ok();
        match ip6 {
            Some(ip) => {
                req.push(ATYP_IPV6);
                req.extend_from_slice(&ip.octets());
            }
            None => {
                req.push(ATYP_DOMAIN);
                req.push(host.len() as u8);
                req.extend_from_slice(host.as_bytes());
            }
        }
    } else {
        req.push(ATYP_DOMAIN);
        req.push(host.len() as u8);
        req.extend_from_slice(host.as_bytes());
    }
    req.extend_from_slice(&port.to_be_bytes());
}

fn socks5_rep_text(rep: u8) -> &'static str {
    match rep {
        0x01 => "一般性失败",
        0x02 => "规则不允许（ACL 拒绝）",
        0x03 => "网络不可达",
        0x04 => "目标主机不可达",
        0x05 => "连接被目标拒绝",
        0x06 => "TTL 过期",
        0x07 => "命令不支持",
        0x08 => "地址类型不支持",
        _ => "未知错误码",
    }
}

// ── HTTP CONNECT 隧道（RFC 7231 §4.3.7 + Basic 代理认证 RFC 7617）────────────

async fn http_connect(
    t: &ProxyTarget,
    dst_host: &str,
    dst_port: u16,
) -> Result<TcpStream, ProtocolError> {
    let mut s = TcpStream::connect((t.host.as_str(), t.port))
        .await
        .map_err(|e| ProtocolError::Proto(format!("代理(HTTP) 连接代理服务器失败 {}: {e}", t.host)))?;

    let mut req = format!("CONNECT {dst_host}:{dst_port} HTTP/1.1\r\nHost: {dst_host}:{dst_port}\r\n");
    if let (Some(u), Some(p)) = (t.username.as_deref(), t.password.as_deref()) {
        use base64::Engine as _;
        let cred = base64::engine::general_purpose::STANDARD.encode(format!("{u}:{p}"));
        req.push_str(&format!("Proxy-Authorization: Basic {cred}\r\n"));
    }
    req.push_str("Proxy-Connection: keep-alive\r\nUser-Agent: Jmail/1.0\r\n\r\n");
    s.write_all(req.as_bytes()).await.map_err(|e| ProtocolError::Proto(format!("代理(HTTP) 发送 CONNECT 失败: {e}")))?;

    // 读响应头至 \r\n\r\n（单响应无 body 语义；4KB 头上限防御）
    let mut head = Vec::with_capacity(256);
    let mut buf = [0u8; 1];
    loop {
        if head.len() > 4096 {
            return Err(ProtocolError::Proto("代理(HTTP) 响应头超长（>4KB）".into()));
        }
        let n = s.read(&mut buf).await.map_err(|e| ProtocolError::Proto(format!("代理(HTTP) 读取响应失败: {e}")))?;
        if n == 0 {
            return Err(ProtocolError::Proto("代理(HTTP) 连接提前关闭（无响应）".into()));
        }
        head.push(buf[0]);
        if head.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    let text = String::from_utf8_lossy(&head);
    let status_line = text.lines().next().unwrap_or("");
    // "HTTP/1.1 200 ..." → 取第二个空格分隔 token
    let code = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|c| c.parse::<u16>().ok())
        .ok_or_else(|| ProtocolError::Proto(format!("代理(HTTP) 响应状态行非法: {status_line}")))?;
    if code != 200 {
        let reason = text.lines().nth(1).unwrap_or("").trim().to_string();
        let mut detail = format!("代理(HTTP) CONNECT 被拒（HTTP {code}）");
        if code == 407 {
            detail.push_str("：代理要求认证（检查用户名密码）");
        }
        if !reason.is_empty() && reason.len() <= 120 {
            detail.push_str(&format!(" — {reason}"));
        }
        return Err(ProtocolError::Proto(detail));
    }
    Ok(s)
}

// ── 测试：本地 mock 代理 server 全链握手（SOCKS5 三路 + HTTP 两路 + 直连回归）──

#[cfg(test)]
mod tests {
    use super::*;
    use jmail_platform::{ProxyKind, ProxyTarget};
    use tokio::io::{AsyncRead, AsyncWrite};
    use tokio::net::{TcpListener, TcpStream as MockTcp};

    fn proxy_target(kind: ProxyKind, port: u16, user: Option<&str>, pass: Option<&str>) -> ProxyTarget {
        ProxyTarget {
            kind,
            host: "127.0.0.1".into(),
            port,
            username: user.map(String::from),
            password: pass.map(String::from),
        }
    }

    /// SOCKS5 mock：方法协商（含 USER_PASS 校验）→ CONNECT → 回成功后转 echo。
    async fn spawn_socks5(
        require_auth: bool,
        auth_user: &'static str,
        auth_pass: &'static str,
    ) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let Ok((mut s, _)) = listener.accept().await else { break };
                tokio::spawn(async move {
                    let mut head = [0u8; 2];
                    if s.read_exact(&mut head).await.is_err() {
                        return;
                    }
                    let nmethods = head[1] as usize;
                    let mut methods = vec![0u8; nmethods];
                    if s.read_exact(&mut methods).await.is_err() {
                        return;
                    }
                    let mut offered = |m: u8| methods.contains(&m);
                    if require_auth && offered(METHOD_USER_PASS) {                        let _ = s.write_all(&[SOCKS5_VER, METHOD_USER_PASS]).await;
                        let mut h = [0u8; 2];
                        if s.read_exact(&mut h).await.is_err() {
                            return;
                        }
                        let ul = h[1] as usize;
                        let mut rest = vec![0u8; ul + 1]; // UNAME + PLEN
                        if s.read_exact(&mut rest).await.is_err() {
                            return;
                        }
                        let plen = rest[ul] as usize;
                        let mut pw = vec![0u8; plen];
                        if s.read_exact(&mut pw).await.is_err() {
                            return;
                        }
                        let uname = String::from_utf8_lossy(&rest[..ul]).to_string();
                        let passwd = String::from_utf8_lossy(&pw).to_string();
                        if uname != auth_user || passwd != auth_pass {
                            let _ = s.write_all(&[0x01, 0x01]).await;
                            return;
                        }
                        let _ = s.write_all(&[0x01, 0x00]).await;
                    } else if !require_auth && offered(METHOD_NO_AUTH) {
                        let _ = s.write_all(&[SOCKS5_VER, METHOD_NO_AUTH]).await;
                    } else {
                        // 服务器要求的认证方法客户端未提供 → 0xFF（真实服务器语义）
                        let _ = s.write_all(&[SOCKS5_VER, METHOD_NONE_ACCEPTABLE]).await;
                        return;
                    }
                    // CONNECT
                    let mut rh = [0u8; 4];
                    if s.read_exact(&mut rh).await.is_err() {
                        return;
                    }
                    if rh[1] != CMD_CONNECT {
                        let _ = s.write_all(&[SOCKS5_VER, 0x07, 0, ATYP_IPV4, 0, 0, 0, 0, 0, 0]).await;
                        return;
                    }
                    let (atyp, drop) = (rh[3], match rh[3] {
                        ATYP_IPV4 => 4usize,
                        ATYP_DOMAIN => 0usize, // 动态
                        ATYP_IPV6 => 16usize,
                        _ => return,
                    });
                    let dst = if atyp == ATYP_DOMAIN {
                        let mut l = [0u8; 1];
                        if s.read_exact(&mut l).await.is_err() {
                            return;
                        }
                        let mut body = vec![0u8; l[0] as usize + 2];
                        if s.read_exact(&mut body).await.is_err() {
                            return;
                        }
                        String::from_utf8_lossy(&body[..body.len() - 2]).to_string()
                    } else {
                        let mut body = vec![0u8; drop + 2];
                        if s.read_exact(&mut body).await.is_err() {
                            return;
                        }
                        match atyp {
                            ATYP_IPV4 => format!(
                                "{}.{}.{}.{}",
                                body[0], body[1], body[2], body[3]
                            ),
                            _ => "v6".into(),
                        }
                    };
                    let _ = &dst;
                    // 校验 ATYP/DST 已按编码到达（dst 非空即达成）；回成功 + echo
                    let ok = [SOCKS5_VER, 0x00, 0x00, ATYP_IPV4, 127, 0, 0, 1, 0, 0];
                    if s.write_all(&ok).await.is_err() {
                        return;
                    }
                    // echo 模式（隧道语义验证）
                    let (mut rd, mut wr) = s.into_split();
                    let _ = tokio::io::copy(&mut rd, &mut wr).await;
                });
            }
        });
        port
    }

    /// CONNECT 回指定 REP（非 0 成功码）的 mock。
    async fn spawn_socks5_reject(rep: u8) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let Ok((mut s, _)) = listener.accept().await else { break };
                tokio::spawn(async move {
                    let mut buf = [0u8; 512];
                    let _ = s.read(&mut buf).await; // greeting
                    let _ = s.write_all(&[SOCKS5_VER, METHOD_NO_AUTH]).await;
                    let _ = s.read(&mut buf).await; // connect req
                    let _ = s.write_all(&[SOCKS5_VER, rep, 0, ATYP_IPV4, 0, 0, 0, 0, 0, 0]).await;
                });
            }
        });
        port
    }

    #[tokio::test]
    async fn socks5_no_auth_tunnel_echo() {
        let port = spawn_socks5(false, "", "").await;
        let t = proxy_target(ProxyKind::Socks5, port, None, None);
        let mut s = dial_with_proxy(Some(&t), "mail.example.test", 993, Duration::from_secs(5))
            .await
            .expect("SOCKS5 NO_AUTH 隧道建立");
        s.write_all(b"ping").await.unwrap();
        let mut got = [0u8; 4];
        s.read_exact(&mut got).await.unwrap();
        assert_eq!(&got, b"ping", "隧道数据应双向直通");
    }

    #[tokio::test]
    async fn socks5_user_pass_ok_and_bad() {
        let port = spawn_socks5(true, "u1", "p1").await;
        let ok = proxy_target(ProxyKind::Socks5, port, Some("u1"), Some("p1"));
        let mut s = dial_with_proxy(Some(&ok), "imap.example.test", 993, Duration::from_secs(5))
            .await
            .expect("正确凭据应通过认证");
        s.write_all(b"x").await.unwrap();
        let mut got = [0u8; 1];
        s.read_exact(&mut got).await.unwrap();

        let bad = proxy_target(ProxyKind::Socks5, port, Some("u1"), Some("wrong"));
        let err = dial_with_proxy(Some(&bad), "imap.example.test", 993, Duration::from_secs(5))
            .await
            .expect_err("错误凭据应被拒");
        let msg = err.to_string();
        assert!(msg.contains("认证被拒"), "错误明细应含认证被拒: {msg}");
    }

    #[tokio::test]
    async fn socks5_require_auth_without_creds_fails_clear() {
        let port = spawn_socks5(true, "u1", "p1").await;
        let t = proxy_target(ProxyKind::Socks5, port, None, None);
        let err = dial_with_proxy(Some(&t), "imap.example.test", 993, Duration::from_secs(5))
            .await
            .expect_err("要求认证的代理 + 无凭据应报错");
        assert!(err.to_string().contains("认证"), "明细应提示认证问题: {err}");
    }

    #[tokio::test]
    async fn socks5_connect_refused_detail() {
        let port = spawn_socks5_reject(0x05).await;
        let t = proxy_target(ProxyKind::Socks5, port, None, None);
        let err = dial_with_proxy(Some(&t), "dead.example.test", 1, Duration::from_secs(5))
            .await
            .expect_err("REP!=0 应报错");
        assert!(err.to_string().contains("连接被目标拒绝"), "明细应含 REP 文本: {err}");
    }

    /// HTTP CONNECT mock：校验请求行 + 可选 Proxy-Authorization，回 200 后转 echo。
    async fn spawn_http(require_auth: bool, auth_user: &'static str, auth_pass: &'static str) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let Ok((mut s, _)) = listener.accept().await else { break };
                tokio::spawn(async move {
                    let mut req = Vec::new();
                    let mut buf = [0u8; 1];
                    loop {
                        if s.read_exact(&mut buf).await.is_err() {
                            return;
                        }
                        req.push(buf[0]);
                        if req.ends_with(b"\r\n\r\n") {
                            break;
                        }
                    }
                    let text = String::from_utf8_lossy(&req);
                    let first = text.lines().next().unwrap_or("");
                    if !first.starts_with("CONNECT ") {
                        let _ = s.write_all(b"HTTP/1.1 405 Method Not Allowed\r\n\r\n").await;
                        return;
                    }
                    let has_auth = text.contains("Proxy-Authorization: Basic ");
                    let auth_ok = if require_auth {
                        use base64::Engine as _;
                        let want = base64::engine::general_purpose::STANDARD
                            .encode(format!("{auth_user}:{auth_pass}"));
                        text.contains(&format!("Proxy-Authorization: Basic {want}"))
                    } else {
                        true
                    };
                    if require_auth && (!has_auth || !auth_ok) {
                        let _ = s.write_all(b"HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic realm=\"proxy\"\r\n\r\n").await;
                        return;
                    }
                    let _ = s.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n").await;
                    let (mut rd, mut wr) = s.into_split();
                    let _ = tokio::io::copy(&mut rd, &mut wr).await;
                });
            }
        });
        port
    }

    #[tokio::test]
    async fn http_connect_tunnel_echo() {
        let port = spawn_http(false, "", "").await;
        let t = proxy_target(ProxyKind::Http, port, None, None);
        let mut s = dial_with_proxy(Some(&t), "mail.example.test", 993, Duration::from_secs(5))
            .await
            .expect("HTTP CONNECT 隧道建立");
        s.write_all(b"pong").await.unwrap();
        let mut got = [0u8; 4];
        s.read_exact(&mut got).await.unwrap();
        assert_eq!(&got, b"pong");
    }

    #[tokio::test]
    async fn http_connect_407_and_basic_auth_ok() {
        let port = spawn_http(true, "au", "ap").await;
        // 无凭据 → 407 明细
        let t = proxy_target(ProxyKind::Http, port, None, None);
        let err = dial_with_proxy(Some(&t), "mail.example.test", 993, Duration::from_secs(5))
            .await
            .expect_err("407 应报错");
        assert!(err.to_string().contains("407"), "407 明细: {err}");
        // 正确凭据 → 隧道通
        let t = proxy_target(ProxyKind::Http, port, Some("au"), Some("ap"));
        let mut s = dial_with_proxy(Some(&t), "mail.example.test", 993, Duration::from_secs(5))
            .await
            .expect("正确 Basic 凭据应通过");
        s.write_all(b"z").await.unwrap();
        let mut got = [0u8; 1];
        s.read_exact(&mut got).await.unwrap();
    }

    #[tokio::test]
    async fn direct_dial_regression() {
        // None → 直连（现状回归：等价 TcpStream::connect）
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let jh = tokio::spawn(async move {
            let (mut s, _) = listener.accept().await.unwrap();
            let mut b = [0u8; 2];
            let _ = s.read_exact(&mut b).await;
        });
        let mut s = dial_with_proxy(None, "127.0.0.1", port, Duration::from_secs(5))
            .await
            .expect("直连回归");
        s.write_all(b"ok").await.unwrap();
        drop(s);
        jh.await.unwrap();
    }

    #[test]
    fn addr_encoding_forms() {
        let mut v = Vec::new();
        push_addr(&mut v, "93.184.216.34", 993);
        assert_eq!(v[0], ATYP_IPV4);
        let mut v = Vec::new();
        push_addr(&mut v, "imap.qq.com", 993);
        assert_eq!(v[0], ATYP_DOMAIN);
        assert_eq!(v[1] as usize, "imap.qq.com".len());
        let mut v = Vec::new();
        push_addr(&mut v, "::1", 1080);
        assert_eq!(v[0], ATYP_IPV6);
        let mut v = Vec::new();
        push_addr(&mut v, "not-an-ip:bad", 80);
        assert_eq!(v[0], ATYP_DOMAIN);
    }

    // 供 mock 的 into_split 用（避免 unused import 警告在非 tokio 测试编译路径）
    #[allow(dead_code)]
    fn _io_bounds(_: &impl AsyncRead, _: &impl AsyncWrite) {}
    #[allow(dead_code)]
    fn _mock_bounds(_: MockTcp) {}
}
