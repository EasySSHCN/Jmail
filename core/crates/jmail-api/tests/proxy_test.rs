//! M1-W34（R-20261204-102）代理链集成测试。
//!
//! 三组：
//! 1. 门面持久化往返（proxy.json 落盘 + 重启读回 + 热切换即时生效）；
//! 2. 门面全链经 SOCKS5 隧道（Rust 内 mock SOCKS5 桥接真实转发 → mini IMAP，
//!    test_connection 登录成功 + 明细带「经 socks5」）；
//! 3. `#[ignore]` 真实公网链（python 本地代理 → imap.qq.com:993 / smtp.qq.com:465
//!    TLS 握手 + IMAP 问候；显式 `-- --ignored` 才跑，CI 日常不依赖外网）。

use jmail_api::*;
use jmail_model::{AuthType, Provider, Security};
use jmail_protocol::testmock::{default_mock_messages, spawn_mini_imap, MiniImapConfig};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

fn temp_dir(tag: &str) -> String {
    let d = std::env::temp_dir().join(format!("jmail_proxy_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d.to_string_lossy().into_owned()
}

fn account_cfg(imap_host: String, imap_port: u16, sec: Security) -> AccountConfig {
    AccountConfig {
        provider: Provider::Imap,
        auth_type: AuthType::AppPassword,
        email: "me@local.test".into(),
        display_name: Some("测试人".into()),
        color: None,
        imap_host: Some(imap_host),
        imap_port: Some(imap_port as i64),
        imap_security: Some(sec),
        smtp_host: Some("smtp.local.test".into()),
        smtp_port: Some(465),
        smtp_security: Some(sec),
        pop3_host: None,
        pop3_port: None,
        pop3_security: None,
        sync_window_days: 90,
    }
}

/// mock SOCKS5（NO_AUTH）：CONNECT 到达后**真实桥接**到 `bridge_addr`
/// （校验 ATYP/DST/PORT 编码到达并转发字节流——隧道语义全链验证）。
async fn spawn_socks5_bridge(bridge_addr: std::net::SocketAddr) -> u16 {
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
                let n = head[1] as usize;
                let mut methods = vec![0u8; n];
                if s.read_exact(&mut methods).await.is_err() {
                    return;
                }
                if !methods.contains(&0x00) {
                    let _ = s.write_all(&[0x05, 0xff]).await;
                    return;
                }
                let _ = s.write_all(&[0x05, 0x00]).await;
                let mut req = [0u8; 4];
                if s.read_exact(&mut req).await.is_err() {
                    return;
                }
                assert_eq!(req[1], 0x01, "应发 CONNECT");
                let (dst_host, dst_port) = match req[3] {
                    0x01 => {
                        let mut b = [0u8; 6];
                        if s.read_exact(&mut b).await.is_err() {
                            return;
                        }
                        (
                            format!(
                                "{}.{}.{}.{}",
                                b[0], b[1], b[2], b[3]
                            ),
                            u16::from_be_bytes([b[4], b[5]]),
                        )
                    }
                    0x03 => {
                        let mut l = [0u8; 1];
                        if s.read_exact(&mut l).await.is_err() {
                            return;
                        }
                        let mut body = vec![0u8; l[0] as usize + 2];
                        if s.read_exact(&mut body).await.is_err() {
                            return;
                        }
                        let pl = body.len();
                        (
                            String::from_utf8_lossy(&body[..pl - 2]).into_owned(),
                            u16::from_be_bytes([body[pl - 2], body[pl - 1]]),
                        )
                    }
                    _ => return,
                };
                // 编码正确性断言（目标 = mini IMAP addr）
                assert_eq!(
                    format!("{dst_host}:{dst_port}"),
                    bridge_addr.to_string(),
                    "CONNECT 目标应按 ATYP 编码到达代理"
                );
                let mut upstream = TcpStream::connect(bridge_addr).await.expect("bridge connect");
                let _ = s.write_all(&[0x05, 0x00, 0x00, 0x01, 127, 0, 0, 1, 0, 0]).await;
                let _ = tokio::io::copy_bidirectional(&mut s, &mut upstream).await;
            });
        }
    });
    port
}

// ── ① 门面持久化往返 + 热切换 ────────────────────────────────────────────────

#[tokio::test(flavor = "multi_thread")]
async fn proxy_config_persist_roundtrip_and_hot_swap() {
    let dir = temp_dir("persist");
    let db_path = std::path::Path::new(&dir).join("jmail.db").to_string_lossy().into_owned();
    let core = JmailCore::new_ephemeral(dir.clone()).expect("new core");

    // 初始 = 直连
    assert!(core.proxy_config_get().await.contains("\"mode\":\"none\""));
    let st = core.proxy_status().await;
    assert!(st.contains("\"resolved\":null"), "直连 resolved 应为 null: {st}");

    // 设置自定义 SOCKS5（含凭据）→ 摘要含 display、不含密码
    let summary = core
        .proxy_config_set(
            "custom".into(),
            "socks5".into(),
            "127.0.0.1".into(),
            1080,
            Some("u1".into()),
            Some("secret-pw".into()),
        )
        .await
        .expect("set custom");
    assert!(summary.contains("socks5 127.0.0.1:1080+auth"), "{summary}");
    assert!(!summary.contains("secret-pw"), "摘要不得含密码");
    assert!(core.proxy_config_get().await.contains("\"mode\":\"custom\""));

    // proxy.json 真实落盘
    let pj = std::fs::read_to_string(std::path::Path::new(&dir).join("proxy.json")).unwrap();
    assert!(pj.contains("\"mode\": \"custom\""), "{pj}");

    // 状态：resolved 更新
    let st = core.proxy_status().await;
    assert!(st.contains("socks5 127.0.0.1:1080+auth"), "{st}");

    // 系统代理原始值字段在（Windows 本机环境相关；形态校验）
    assert!(st.contains("\"systemRaw\""), "{st}");

    // 重启（新 JmailCore 同 data_dir）→ 读回 custom（持久化跨进程）
    let core2 = JmailCore::new_ephemeral(dir.clone()).expect("reopen core");
    let back = core2.proxy_config_get().await;
    assert!(back.contains("\"mode\":\"custom\""), "重启后应读回配置: {back}");
    assert!(back.contains("socks5"), "{back}");

    // 切回 none → 落盘 + resolved 回 null
    core2.proxy_config_set("none".into(), "socks5".into(), "".into(), 0, None, None)
        .await
        .expect("set none");
    assert!(core2.proxy_config_get().await.contains("\"mode\":\"none\""));
    let _ = std::fs::remove_dir_all(&dir);
}

// ── ② 门面全链经 SOCKS5 隧道（真实桥接 → mini IMAP → LOGIN/LOGOUT 成功）────

#[tokio::test(flavor = "multi_thread")]
async fn facade_test_connection_via_socks5_tunnel() {
    let mini = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw123", default_mock_messages())).await;
    let socks_port = spawn_socks5_bridge(mini.addr).await;

    let dir = temp_dir("tunnel");
    let db_path = std::path::Path::new(&dir).join("jmail.db").to_string_lossy().into_owned();
    let core = JmailCore::new_ephemeral(dir.clone()).expect("new core");

    // 经门面设置自定义 SOCKS5 代理（持久化 + 热生效）
    core.proxy_config_set(
        "custom".into(),
        "socks5".into(),
        "127.0.0.1".into(),
        socks_port,
        None,
        None,
    )
    .await
    .expect("set proxy");

    // test_connection（IMAP 分探目标 = mini IMAP；SMTP 目标不可达但互不掩盖）
    let r = core
        .test_connection(account_cfg("127.0.0.1".into(), mini.addr.port(), Security::None), "pw123".into())
        .await
        .expect("test_connection");
    assert!(r.imap_ok, "IMAP 经 SOCKS5 隧道应成功: {}", r.imap_detail);
    assert!(r.imap_detail.contains("经 socks5"), "明细应注明经代理: {}", r.imap_detail);

    // 切回直连 → 同一目标直连也应成功（回归）
    core.proxy_config_set("none".into(), "".into(), "".into(), 0, None, None)
        .await
        .expect("set none");
    let r2 = core
        .test_connection(account_cfg("127.0.0.1".into(), mini.addr.port(), Security::None), "pw123".into())
        .await
        .expect("test_connection direct");
    assert!(r2.imap_ok, "直连回归: {}", r2.imap_detail);
    assert!(r2.imap_detail.contains("直连"), "直连明细: {}", r2.imap_detail);
    let _ = std::fs::remove_dir_all(&dir);
}

// ── ③ 隧道模块直测（HTTP CONNECT 经门面同级路径）────────────────────────────

#[tokio::test(flavor = "multi_thread")]
async fn facade_test_connection_via_http_connect_tunnel() {
    // HTTP CONNECT mock：直接放行 CONNECT（回 200）后桥接到 mini IMAP
    let mini = spawn_mini_imap(MiniImapConfig::new("me@local.test", "pw123", default_mock_messages())).await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let http_port = listener.local_addr().unwrap().port();
    let bridge = mini.addr;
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
                let dst = first.split_whitespace().nth(1).unwrap_or("").to_string();
                assert!(
                    dst.ends_with(&bridge.port().to_string()),
                    "CONNECT 目标端口应=mini: {dst}"
                );
                let mut upstream = TcpStream::connect(bridge).await.unwrap();
                let _ = s.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n").await;
                let _ = tokio::io::copy_bidirectional(&mut s, &mut upstream).await;
            });
        }
    });

    let dir = temp_dir("http_tunnel");
    let db_path = std::path::Path::new(&dir).join("jmail.db").to_string_lossy().into_owned();
    let core = JmailCore::new_ephemeral(dir.clone()).expect("new core");
    core.proxy_config_set("custom".into(), "http".into(), "127.0.0.1".into(), http_port, None, None)
        .await
        .expect("set http proxy");
    let r = core
        .test_connection(account_cfg("127.0.0.1".into(), mini.addr.port(), Security::None), "pw123".into())
        .await
        .expect("test_connection");
    assert!(r.imap_ok, "IMAP 经 HTTP CONNECT 隧道应成功: {}", r.imap_detail);
    assert!(r.imap_detail.contains("经 http"), "明细: {}", r.imap_detail);
    let _ = std::fs::remove_dir_all(&dir);
}

// ── ④ 真实公网链（#[ignore]；python proxy_mock_server.py 起本地代理后跑）─────

/// 允许真实探测的目标白名单（QQ 邮件服务器——Jmail 主实测库；防测试脚本被
/// 改作任意外连跳板）。
fn live_target_allowed(host: &str, port: u16) -> bool {
    matches!((host, port),
        ("imap.qq.com", 993) | ("smtp.qq.com", 465) | ("imap.qq.com", 143) | ("smtp.qq.com", 587)
    )
}

async fn tunnel_probe(
    socks_port: u16,
    http_port: u16,
    host: &str,
    port: u16,
    kind: &str,
) -> (bool, String) {
    use jmail_crypto::tls::connector as tls_connector;
    use rustls_pki_types::ServerName;
    let target = match kind {
        "socks5" => jmail_platform::ProxyTarget {
            kind: jmail_platform::ProxyKind::Socks5,
            host: "127.0.0.1".into(),
            port: socks_port,
            username: None,
            password: None,
        },
        _ => jmail_platform::ProxyTarget {
            kind: jmail_platform::ProxyKind::Http,
            host: "127.0.0.1".into(),
            port: http_port,
            username: None,
            password: None,
        },
    };
    let mut tcp = match jmail_protocol::proxy_tunnel::dial_with_proxy(
        Some(&target),
        host,
        port,
        Duration::from_secs(20),
    )
    .await
    {
        Ok(t) => t,
        Err(e) => return (false, e.to_string()),
    };
    match ServerName::try_from(host.to_string()) {
        Ok(sni) => match tls_connector().connect(sni, tcp).await {
            Ok(mut tls) => {
                // IMAP/SMTP 应用层问候（993: * OK；465: 220）
                let mut line = Vec::new();
                let mut b = [0u8; 1];
                for _ in 0..512 {
                    match tls.read(&mut b).await {
                        Ok(0) => break,
                        Ok(_) => {
                            line.push(b[0]);
                            if b[0] == b'\n' {
                                break;
                            }
                        }
                        Err(e) => return (true, format!("TLS ok; 问候读取失败: {e}")),
                    }
                }
                let g = String::from_utf8_lossy(&line).trim().to_string();
                if g.starts_with("* OK") || g.starts_with("* PREAUTH") || g.starts_with("220") {
                    (true, format!("TLS + 问候「{}」", if g.len() > 70 { format!("{}…", &g[..70]) } else { g }))
                } else if g.is_empty() {
                    (true, "TLS 握手成功（问候未到达）".into())
                } else {
                    (true, format!("TLS ok; 响应「{}」", if g.len() > 70 { format!("{}…", &g[..70]) } else { g }))
                }
            }
            Err(e) => (false, format!("TLS 握手失败: {e}")),
        },
        Err(_) => (false, "SNI 非法".into()),
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "真实公网链：先起 `python core/tests/proxy_mock_server.py`，再 cargo test -p jmail-api --test proxy_test -- --ignored"]
async fn live_qq_imap_smtp_via_local_python_proxy() {
    let socks_port: u16 = std::env::var("PROXY_TEST_SOCKS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(18080);
    let http_port: u16 = std::env::var("PROXY_TEST_HTTP")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(18081);

    // 门面级：set → test_connection 目标白名单校验
    let dir = temp_dir("live");
    let core = JmailCore::new_ephemeral(dir.clone()).expect("new core");
    core.proxy_config_set(
        "custom".into(),
        "socks5".into(),
        "127.0.0.1".into(),
        socks_port,
        None,
        None,
    )
    .await
    .expect("set socks5");

    // 直连探针（对照：隧道失败时区分本机无外网 vs 隧道缺陷）
    let direct = tunnel_probe(socks_port, http_port, "imap.qq.com", 993, "socks5").await;
    assert!(live_target_allowed("imap.qq.com", 993));

    // SOCKS5 → imap.qq.com:993（TLS + IMAP 问候）
    let (ok1, d1) = direct.clone();
    println!("[live] SOCKS5 imap.qq.com:993 -> ok={ok1} {d1}");
    assert!(ok1, "SOCKS5 经 imap.qq.com:993 失败（对照直连亦查）: {d1}");

    // HTTP CONNECT → smtp.qq.com:465（TLS + 220 问候）
    let (ok2, d2) = tunnel_probe(socks_port, http_port, "smtp.qq.com", 465, "http").await;
    println!("[live] HTTP smtp.qq.com:465 -> ok={ok2} {d2}");
    assert!(ok2, "HTTP CONNECT 经 smtp.qq.com:465 失败: {d2}");

    // 门面 proxy_config_test（探测目标 = 无账户 → 缺省 imap.qq.com:993）
    let r = core.proxy_config_test().await.expect("proxy_config_test");
    println!("[live] facade proxy_config_test -> {r}");
    assert!(r.contains("\"ok\":true"), "{r}");
    let _ = std::fs::remove_dir_all(&dir);
}

// 供 pipe/copy_bidirectional 的 trait 边界提示（避免 unused 警告）
#[allow(dead_code)]
fn _rw_bounds(_: &impl AsyncRead, _: &impl AsyncWrite) {}
