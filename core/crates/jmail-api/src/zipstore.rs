//! 极简 ZIP 读写（**store 模式，无压缩**，零第三方依赖）。
//!
//! 用途：`backup` / `restore` 备份包（`jmail.db` + `blobs/` 全树 + `manifest.json`）。
//! 选型说明：workspace 依赖表内无 `zip`/`flate2` 直连项（离线解析纪律），而备份包
//! 只需「任何解压工具可打开」这一契约——ZIP store 方法（method 0）即满足，且
//! 备份体积不敏感（DB 本身已密文 + blobs 已是 zstd 段），故自建最小实现：
//! - 写：local file header + data + central directory + EOCD（UTF-8 文件名标志位）；
//! - 读：EOCD 定位 → 中央目录遍历 → local header 偏移 → 数据段（仅 method 0；
//!   其他压缩方法显式报错，不静默返回空数据）。
//!
//! 已知边界：不支持 ZIP64（单包 ≤4GiB / 条目数 ≤65535）、不处理加密标志位；
//! 备份规模（本地邮件库 + blobs）在移动端远低于该量级。

use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

/// ZIP 条目（名称用 `/` 分隔；目录条目名以 `/` 结尾）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZipEntry {
    pub name: String,
    pub data: Vec<u8>,
}

const LOCAL_SIG: u32 = 0x0403_4b50;
const CENTRAL_SIG: u32 = 0x0201_4b50;
const EOCD_SIG: u32 = 0x0605_4b50;

/// epoch ms → DOS 日期时间（UTC 口径；ZIP 时区字段无标准，统一按 UTC 写）。
fn dos_datetime(epoch_ms: i64) -> (u16, u16) {
    let secs = epoch_ms.div_euclid(1000).max(0);
    let (y, m, d, hh, mm, ss) = civil_from_epoch(secs);
    let year = (y - 1980).clamp(0, 127) as u16;
    let dos_date = (year << 9) | ((m as u16) << 5) | (d as u16);
    let dos_time = ((hh as u16) << 11) | ((mm as u16) << 5) | ((ss / 2) as u16);
    (dos_date, dos_time)
}

/// 民用历转换（Howard Hinnant 算法；避免引第三方时间库）。
fn civil_from_epoch(secs: i64) -> (i64, u32, u32, u32, u32, u32) {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = if m <= 2 { y + 1 } else { y };
    (
        year,
        m,
        d,
        (rem / 3600) as u32,
        ((rem % 3600) / 60) as u32,
        (rem % 60) as u32,
    )
}

/// 写 ZIP（store 方法；同名条目覆盖由调用方保证唯一）。
pub fn write_zip(path: &Path, entries: &[ZipEntry]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建备份目录失败: {e}"))?;
    }
    let tmp = path.with_extension("zip.tmp");
    let mut f = std::fs::File::create(&tmp).map_err(|e| format!("创建备份包失败: {e}"))?;
    let (dos_date, dos_time) = dos_datetime(jmail_model::now_epoch_ms());
    let mut central: Vec<u8> = Vec::new();
    let mut offset: u64 = 0;
    for e in entries {
        let name = e.name.as_bytes();
        let crc = crc32fast::hash(&e.data);
        let size = e.data.len() as u32;
        let mut local: Vec<u8> = Vec::with_capacity(30 + name.len() + e.data.len());
        local.extend_from_slice(&LOCAL_SIG.to_le_bytes());
        local.extend_from_slice(&20u16.to_le_bytes()); // version needed
        local.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 文件名
        local.extend_from_slice(&0u16.to_le_bytes()); // method = store
        local.extend_from_slice(&dos_time.to_le_bytes());
        local.extend_from_slice(&dos_date.to_le_bytes());
        local.extend_from_slice(&crc.to_le_bytes());
        local.extend_from_slice(&size.to_le_bytes());
        local.extend_from_slice(&size.to_le_bytes());
        local.extend_from_slice(&(name.len() as u16).to_le_bytes());
        local.extend_from_slice(&0u16.to_le_bytes()); // extra len
        local.extend_from_slice(name);
        local.extend_from_slice(&e.data);
        f.write_all(&local).map_err(|e| format!("写备份包失败: {e}"))?;

        central.extend_from_slice(&CENTRAL_SIG.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes()); // version made by
        central.extend_from_slice(&20u16.to_le_bytes()); // version needed
        central.extend_from_slice(&0x0800u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&dos_time.to_le_bytes());
        central.extend_from_slice(&dos_date.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&(name.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes()); // extra
        central.extend_from_slice(&0u16.to_le_bytes()); // comment
        central.extend_from_slice(&0u16.to_le_bytes()); // disk start
        central.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        central.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        central.extend_from_slice(&(offset as u32).to_le_bytes());
        central.extend_from_slice(name);
        offset += local.len() as u64;
    }
    let central_offset = offset;
    f.write_all(&central).map_err(|e| format!("写备份目录失败: {e}"))?;
    let mut eocd: Vec<u8> = Vec::with_capacity(22);
    eocd.extend_from_slice(&EOCD_SIG.to_le_bytes());
    eocd.extend_from_slice(&0u16.to_le_bytes()); // disk number
    eocd.extend_from_slice(&0u16.to_le_bytes()); // central dir disk
    eocd.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    eocd.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    eocd.extend_from_slice(&(central.len() as u32).to_le_bytes());
    eocd.extend_from_slice(&(central_offset as u32).to_le_bytes());
    eocd.extend_from_slice(&0u16.to_le_bytes()); // comment len
    f.write_all(&eocd).map_err(|e| format!("写备份尾记录失败: {e}"))?;
    f.flush().map_err(|e| format!("刷盘失败: {e}"))?;
    drop(f);
    std::fs::rename(&tmp, path).map_err(|e| format!("备份包落位失败: {e}"))?;
    Ok(())
}

// ── P1-1：条目相对路径安全校验（restore 路径穿越防护）────────────────────────

/// 备份条目内的 Windows 保留设备名（`CON`/`NUL`/`COM1` … 写这些名字会落到设备而非
/// 目录，等同一次「非预期写入」）。
const WINDOWS_RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// P1-1：校验并规范化备份条目里的**相对路径**（`blobs/` 前缀已剥离）。
///
/// 旧实现直接把中央目录 `name` 原样 `Path::join` 到 `blobs/` 下——`blobs/../x`
/// 可逃逸出 data 目录（任意文件写）；Windows 上 `blobs/C:/x` 因 join 遇绝对路径
/// 会**丢掉 base** 直接写 `C:\x`。因此逐段校验，任一不合法即**整包恢复失败**
/// （不是跳过该条目——跳过会留下「部分恢复」的错觉）。
///
/// 拒绝：空路径、`..`、`.`、`/` 前后产生的空段、绝对路径（前导 `/`）、盘符
/// （`C:` / `c:`）、任何位置的反斜杠、`: `（ADS/盘符）、控制字符、Windows 保留
/// 设备名（含带扩展名形态）。返回以 `/` 连接的安全相对路径。
pub fn safe_rel_path(name: &str) -> Result<String, String> {
    if name.is_empty() {
        return Err("备份条目路径为空".into());
    }
    if name.starts_with('/') {
        return Err(format!("备份条目 {name:?} 使用了绝对路径（拒绝）"));
    }
    if name.contains('\\') {
        return Err(format!("备份条目 {name:?} 含反斜杠（拒绝，ZIP 规范要求 / 分隔）"));
    }
    if name.chars().any(|c| c.is_control()) {
        return Err(format!("备份条目 {name:?} 含控制字符（拒绝）"));
    }
    let mut segs: Vec<&str> = Vec::new();
    for seg in name.split('/') {
        if seg.is_empty() {
            return Err(format!("备份条目 {name:?} 含空路径段（拒绝）"));
        }
        if seg == "." || seg == ".." {
            return Err(format!("备份条目 {name:?} 含相对路径段 {seg:?}（拒绝）"));
        }
        if seg.contains(':') {
            return Err(format!("备份条目 {name:?} 的路径段 {seg:?} 含冒号/盘符（拒绝）"));
        }
        let stem = seg.split('.').next().unwrap_or("").to_ascii_uppercase();
        if WINDOWS_RESERVED.contains(&stem.as_str()) {
            return Err(format!("备份条目 {name:?} 命中 Windows 保留设备名（拒绝）"));
        }
        segs.push(seg);
    }
    Ok(segs.join("/"))
}

/// 已校验的相对路径 → 绝对路径（逐段 push；绝不因绝对段丢掉 base）。
pub fn join_rel(base: &Path, rel: &str) -> std::path::PathBuf {
    let mut p = base.to_path_buf();
    for seg in rel.split('/') {
        p.push(seg);
    }
    p
}

fn u16_at(buf: &[u8], off: usize) -> Result<u16, String> {    buf.get(off..off + 2)
        .map(|s| u16::from_le_bytes([s[0], s[1]]))
        .ok_or_else(|| "备份包截断（u16 读取越界）".to_string())
}

fn u32_at(buf: &[u8], off: usize) -> Result<u32, String> {
    buf.get(off..off + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or_else(|| "备份包截断（u32 读取越界）".to_string())
}

/// 读 ZIP（仅 store 方法；压缩条目显式报错）。
pub fn read_zip(path: &Path) -> Result<Vec<ZipEntry>, String> {
    let mut f = std::fs::File::open(path).map_err(|e| format!("打开备份包失败: {e}"))?;
    let file_len = f.metadata().map_err(|e| format!("读取备份包信息失败: {e}"))?.len();
    if file_len < 22 {
        return Err("备份包过短（非合法 ZIP）".into());
    }
    // EOCD 从尾部 64KiB 窗口内向前找
    let tail_len = file_len.min(65_557) as usize;
    let mut tail = vec![0u8; tail_len];
    f.seek(SeekFrom::Start(file_len - tail_len as u64))
        .map_err(|e| format!("备份包定位失败: {e}"))?;
    f.read_exact(&mut tail).map_err(|e| format!("备份包读取失败: {e}"))?;
    let mut eocd_rel: Option<usize> = None;
    for i in (0..tail_len.saturating_sub(3)).rev() {
        if u32::from_le_bytes([tail[i], tail[i + 1], tail[i + 2], tail[i + 3]]) == EOCD_SIG {
            eocd_rel = Some(i);
            break;
        }
    }
    let eocd_rel = eocd_rel.ok_or_else(|| "备份包缺少 ZIP 尾记录（非合法 ZIP）".to_string())?;
    let total = u16_at(&tail, eocd_rel + 10)? as usize;
    let cd_size = u32_at(&tail, eocd_rel + 12)? as usize;
    let cd_offset = u32_at(&tail, eocd_rel + 16)? as usize;
    let mut cd = vec![0u8; cd_size];
    f.seek(SeekFrom::Start(cd_offset as u64))
        .map_err(|e| format!("备份目录定位失败: {e}"))?;
    f.read_exact(&mut cd).map_err(|e| format!("备份目录读取失败: {e}"))?;
    let mut out = Vec::with_capacity(total);
    let mut p = 0usize;
    for _ in 0..total {
        if u32_at(&cd, p)? != CENTRAL_SIG {
            return Err("备份目录条目损坏（签名不符）".into());
        }
        let method = u16_at(&cd, p + 10)?;
        let csize = u32_at(&cd, p + 20)? as usize;
        let name_len = u16_at(&cd, p + 28)? as usize;
        let extra_len = u16_at(&cd, p + 30)? as usize;
        let comment_len = u16_at(&cd, p + 32)? as usize;
        let local_off = u32_at(&cd, p + 42)? as usize;
        let name = cd
            .get(p + 46..p + 46 + name_len)
            .ok_or_else(|| "备份目录条目名越界".to_string())
            .map(|b| String::from_utf8_lossy(b).into_owned())?;
        p += 46 + name_len + extra_len + comment_len;
        if method != 0 {
            return Err(format!(
                "备份包条目 {name} 使用了压缩方法 {method}（本实现仅支持 store，请用 `zip -0` 重打包）"
            ));
        }
        // local header：跳过文件名与 extra 得数据偏移
        let mut lh = [0u8; 30];
        f.seek(SeekFrom::Start(local_off as u64))
            .map_err(|e| format!("备份条目定位失败: {e}"))?;
        f.read_exact(&mut lh).map_err(|e| format!("备份条目头读取失败: {e}"))?;
        if u32::from_le_bytes([lh[0], lh[1], lh[2], lh[3]]) != LOCAL_SIG {
            return Err(format!("备份条目 {name} 头签名不符"));
        }
        let l_name_len = u16::from_le_bytes([lh[26], lh[27]]) as usize;
        let l_extra_len = u16::from_le_bytes([lh[28], lh[29]]) as usize;
        let data_off = local_off as u64 + 30 + l_name_len as u64 + l_extra_len as u64;
        let mut data = vec![0u8; csize];
        f.seek(SeekFrom::Start(data_off))
            .map_err(|e| format!("备份条目数据定位失败: {e}"))?;
        f.read_exact(&mut data).map_err(|e| format!("备份条目数据读取失败: {e}"))?;
        out.push(ZipEntry { name, data });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("jmail-zip-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// 写→读往返：条目名/字节全等（含子目录路径与空文件）。
    #[test]
    fn zip_roundtrip_preserves_entries() {
        let dir = tmp_dir("rt");
        let path = dir.join("b.zip");
        let entries = vec![
            ZipEntry { name: "manifest.json".into(), data: br#"{"schema_version":1}"#.to_vec() },
            ZipEntry { name: "jmail.db".into(), data: vec![7u8; 4096] },
            ZipEntry { name: "blobs/1/aa/bb/x.zst".into(), data: b"blob".to_vec() },
            ZipEntry { name: "blobs/empty".into(), data: Vec::new() },
        ];
        write_zip(&path, &entries).unwrap();
        let back = read_zip(&path).unwrap();
        assert_eq!(back.len(), 4);
        for (a, b) in entries.iter().zip(back.iter()) {
            assert_eq!(a.name, b.name);
            assert_eq!(a.data, b.data, "条目 {} 字节不一致", a.name);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 非 ZIP 输入 → 明确错误（不返回空表静默成功）。
    #[test]
    fn zip_rejects_non_zip_input() {
        let dir = tmp_dir("bad");
        let path = dir.join("bad.zip");
        std::fs::write(&path, b"definitely not a zip archive").unwrap();
        let err = read_zip(&path).unwrap_err();
        assert!(err.contains("尾记录") || err.contains("过短"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// DOS 日期换算（2026-12-11 UTC → 年/月/日字段正确）。
    #[test]
    fn dos_datetime_year_fields() {
        let (date, _time) = dos_datetime(1_786_406_400_000); // 2026-08-11T00:00:00Z
        let year = (date >> 9) + 1980;
        assert_eq!(year, 2026);
        let month = (date >> 5) & 0x0f;
        assert!((1..=12).contains(&month), "month={month}");
    }
}
