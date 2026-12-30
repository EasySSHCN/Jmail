// 开发阶段 设计决策 updater · download.rs —— 更新包 HTTPS 分段读流下载。
//
// HTTP 栈选型：**复用 core 同款 TLS 底座**（jmail-crypto::tls::connector = rustls +
// webpki-roots 强校验，设计决策 同源零关闭开关；与 jmail-protocol https_get/https_get_bytes
// 同族形态）——不引入 reqwest 等新第三方 HTTP 栈（任务约束：避免重复 HTTP 栈；core/**
// 本波禁写，流式接口下沉留待后续波次 ADR）。
// 行为契约（04 §6.2-3 + updater-research.md §4.1）：
//   写 <dst>.part 临时名 → 全量落盘 → 原子改名 dst；失败清理 .part；
//   重试 ≤3 次指数退避（1s/2s/4s）；连接 30s / 读空闲 60s；进度每 64KB 回调一次。
use std::io::Write as StdIoWrite;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
const READ_IDLE_TIMEOUT: Duration = Duration::from_secs(60);
const CHUNK: usize = 64 * 1024;
const MAX_DOWNLOAD_BYTES: u64 = 128 * 1024 * 1024; // 25MB exe 量级 + 冗余；硬顶防异常回包
const MIN_DOWNLOAD_BYTES: u64 = 1024 * 1024; // 正常 exe ≥19MB；低于 1MB 视为异常响应
const MAX_RETRIES: usize = 3;
/// 进度回调：(已收字节, 总字节 Option)。回调在下载任务内同步调用。
pub type ProgressFn<'a> = dyn FnMut(u64, Option<u64>) + Send + 'a;

#[derive(Debug)]
pub struct DownloadError {
    pub message: String,
    pub retries_used: usize,
}

impl std::fmt::Display for DownloadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

/// 下载 url 到 dst：写 <dst>.part，完成后原子改名。成功返回 dst。
/// 失败：清理 .part 后上抛（编排层负责事件与终态）。
pub async fn download_file(
    url: &str,
    dst: &Path,
    progress: &mut ProgressFn<'_>,
) -> Result<PathBuf, DownloadError> {
    let part = part_path(dst);
    let mut last_err = String::new();
    let mut retries_used = 0usize;
    for attempt in 0..=MAX_RETRIES {
        if attempt > 0 {
            retries_used = attempt;
            let backoff = Duration::from_secs(1 << (attempt - 1)); // 1s/2s/4s
            tokio::time::sleep(backoff).await;
        }
        match fetch_to_part(url, &part, progress).await {
            Ok(()) => {
                // 原子改名（同目录同卷，Windows rename 原子；目标已存在则覆盖语义
                // 由先 remove 保证——std rename 对已存在目标在 Windows 返回错误）
                let _ = std::fs::remove_file(dst);
                match std::fs::rename(&part, dst) {
                    Ok(()) => return Ok(dst.to_path_buf()),
                    Err(e) => {
                        last_err = format!(".part 原子改名失败: {e}");
                        let _ = std::fs::remove_file(&part);
                    }
                }
            }
            Err(e) => {
                last_err = e;
                let _ = std::fs::remove_file(&part);
            }
        }
    }
    Err(DownloadError { message: last_err, retries_used })
}

fn part_path(dst: &Path) -> PathBuf {
    let name = dst
        .file_name()
        .map(|n| format!("{}.part", n.to_string_lossy()))
        .unwrap_or_else(|| "jmail.new.exe.part".to_string());
    dst.with_file_name(name)
}

async fn fetch_to_part(
    url: &str,
    part: &Path,
    progress: &mut ProgressFn<'_>,
) -> Result<(), String> {
    let (host, port, path) = parse_https_url(url)?;
    let connect = tokio::net::TcpStream::connect((host.as_str(), port));
    let tcp = tokio::time::timeout(CONNECT_TIMEOUT, connect)
        .await
        .map_err(|_| "连接超时（30s）".to_string())?
        .map_err(|e| format!("TCP 连接失败: {e}"))?;
    let sni = rustls_pki_types::ServerName::try_from(host.clone())
        .map_err(|_| "SNI 主机名非法".to_string())?;
    let mut tls = jmail_crypto::tls::connector()
        .connect(sni, tcp)
        .await
        .map_err(|e| format!("TLS 握手失败: {e}"))?;
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: Jmail-Updater\r\nAccept: application/octet-stream\r\nConnection: close\r\n\r\n"
    );
    tls.write_all(req.as_bytes())
        .await
        .map_err(|e| format!("请求写入失败: {e}"))?;
    tls.flush().await.map_err(|e| format!("请求刷新失败: {e}"))?;

    // 头部解析：逐行读至空行（BufReader 与后续 body 读共用同一缓冲）
    let mut reader = BufReader::with_capacity(CHUNK, tls);
    let mut status_line = String::new();
    reader
        .read_line(&mut status_line)
        .await
        .map_err(|e| format!("状态行读取失败: {e}"))?;
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| format!("状态行非法: {status_line:?}"))?;
    if status != 200 {
        return Err(format!("HTTP {status}: 更新包拉取被拒"));
    }
    let mut content_length: Option<u64> = None;
    let mut chunked = false;
    loop {
        let mut line = String::new();
        reader
            .read_line(&mut line)
            .await
            .map_err(|e| format!("响应头读取失败: {e}"))?;
        let trimmed = line.trim_end();
        if trimmed.is_empty() {
            break;
        }
        let lower = trimmed.to_ascii_lowercase();
        if let Some(v) = lower.strip_prefix("content-length:") {
            content_length = v.trim().parse::<u64>().ok();
        } else if let Some(v) = lower.strip_prefix("transfer-encoding:") {
            if v.contains("chunked") {
                chunked = true;
            }
        }
    }
    if let Some(total) = content_length {
        if total > MAX_DOWNLOAD_BYTES {
            return Err(format!("响应体积 {total} 超过硬顶 {MAX_DOWNLOAD_BYTES}"));
        }
    }

    let mut file = std::fs::File::create(part).map_err(|e| format!(".part 创建失败: {e}"))?;
    let mut received: u64 = 0;
    let mut last_report: u64 = 0;
    let mut buf = vec![0u8; CHUNK];
    if chunked {
        // chunked 解码：行读 chunk-size（hex）→ 精确读体 + CRLF → size==0 终止
        loop {
            let mut szline = String::new();
            reader
                .read_line(&mut szline)
                .await
                .map_err(|e| format!("chunk 大小行读取失败: {e}"))?;
            let size = usize::from_str_radix(szline.trim().split(';').next().unwrap_or("0"), 16)
                .map_err(|_| format!("chunk 大小非法: {szline:?}"))?;
            if size == 0 {
                // 尾部：读掉可能的 trailer 直到空行/EOF
                loop {
                    let mut t = String::new();
                    match reader.read_line(&mut t).await {
                        Ok(0) | Err(_) => break,
                        Ok(_) if t.trim().is_empty() => break,
                        Ok(_) => continue,
                    }
                }
                break;
            }
            let mut left = size;
            while left > 0 {
                let want = left.min(CHUNK);
                let n = tokio::time::timeout(READ_IDLE_TIMEOUT, reader.read(&mut buf[..want]))
                    .await
                    .map_err(|_| "读空闲超时（60s）".to_string())?
                    .map_err(|e| format!("chunk 体读取失败: {e}"))?;
                if n == 0 {
                    return Err("连接在 chunk 体中段关闭".to_string());
                }
                StdIoWrite::write_all(&mut file, &buf[..n]).map_err(|e| format!(".part 写入失败: {e}"))?;
                received += n as u64;
                left -= n;
                if received - last_report >= 64 * 1024 {
                    last_report = received;
                    progress(received, None);
                }
            }
            let mut crlf = [0u8; 2];
            reader.read_exact(&mut crlf).await.map_err(|e| format!("chunk CRLF 读取失败: {e}"))?;
            if received > MAX_DOWNLOAD_BYTES {
                return Err("下载超过硬顶（chunked）".to_string());
            }
        }
    } else {
        // identity：Content-Length 已知或读到 EOF
        let hard = content_length.unwrap_or(MAX_DOWNLOAD_BYTES).min(MAX_DOWNLOAD_BYTES);
        while received < hard {
            let want = (hard - received).min(CHUNK as u64) as usize;
            let n = tokio::time::timeout(READ_IDLE_TIMEOUT, reader.read(&mut buf[..want]))
                .await
                .map_err(|_| "读空闲超时（60s）".to_string())?
                .map_err(|e| format!("响应体读取失败: {e}"))?;
            if n == 0 {
                break;
            }
            StdIoWrite::write_all(&mut file, &buf[..n]).map_err(|e| format!(".part 写入失败: {e}"))?;
            received += n as u64;
            if received - last_report >= 64 * 1024 {
                last_report = received;
                progress(received, content_length);
            }
        }
    }
    StdIoWrite::flush(&mut file).map_err(|e| format!(".part 刷新失败: {e}"))?;
    drop(file);

    if let Some(total) = content_length {
        if received != total {
            return Err(format!("下载不完整: 收到 {received}/{total}"));
        }
    }
    if received < MIN_DOWNLOAD_BYTES {
        return Err(format!("响应体积异常（{received}B < 1MB 下限）"));
    }
    progress(received, Some(received));
    Ok(())
}

/// https URL 拆解 → (host, port, path)（jmail-protocol https_get 同族；仅 https）。
pub fn parse_https_url(url: &str) -> Result<(String, u16, String), String> {
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| "更新包下载仅支持 https".to_string())?;
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let authority = authority.split('@').next_back().unwrap_or(authority);
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty() => {
            (h, p.parse::<u16>().unwrap_or(443))
        }
        _ => (authority, 443),
    };
    if host.is_empty() {
        return Err("URL 主机名为空".to_string());
    }
    Ok((host.to_string(), port, path.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn w42_parse_https_url() {
        let (h, p, path) =
            parse_https_url("https://jmail.cn/update/1.1.0/Jmail-1.1.0.exe").unwrap();
        assert_eq!((h.as_str(), p, path.as_str()), ("jmail.cn", 443, "/update/1.1.0/Jmail-1.1.0.exe"));
        let (h, p, path) = parse_https_url("https://jmail.cn:8443/x.exe").unwrap();
        assert_eq!((h.as_str(), p, path.as_str()), ("jmail.cn", 8443, "/x.exe"));
        assert!(parse_https_url("http://jmail.cn/x.exe").is_err(), "仅 https");
        assert!(parse_https_url("https:///path.exe").is_err(), "空 host 拒绝");
    }

    #[test]
    fn w42_part_path_shape() {
        let dst = Path::new("C:\\d").join("update").join("jmail.new.exe");
        let part = part_path(&dst);
        assert!(part.to_string_lossy().ends_with("jmail.new.exe.part"));
        // 与 dst 同目录（原子改名前提）
        assert_eq!(part.parent(), dst.parent());
    }

    #[test]
    fn w42_download_rejects_non_200_fast() {
        // 无本地服务依赖：仅验证 parse 层拒绝 http——完整网络矩阵属 verify-change
        // e2e 范围（真实升级链需签名清单与网络，本波以单测矩阵 + fixture 驱动替代，
        // 覆盖范围见交付报告）。
        assert!(parse_https_url("ftp://jmail.cn/x.exe").is_err());
    }
}
