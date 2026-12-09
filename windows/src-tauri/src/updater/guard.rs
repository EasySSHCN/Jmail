// W42 D-08 updater · guard.rs —— 语义化版本比较 + min_version 强更线 + 下载面白名单。
//
// 版本比较修复 commands.rs 旧实现 `version <= current` 字符串序隐患（1.1.10 < 1.1.9
// 字典序误判——XDownload R-20261129-006 同款病灶，updater-research.md §2.3）。
// 三规则（对齐 XDownload compareVersion + 04 §6.2）：v 前缀容忍、逐段数值、缺段补 0、
// 非数字段截断到前导数字。防降级 = 严格 Greater 才提示（DEPLOY-UPDATE.md §4-3）。
use std::cmp::Ordering;

const UPDATE_HOSTS: [&str; 4] = ["jmail.cn", "www.jmail.cn", "jmail.vip", "www.jmail.vip"];

/// 解析 "v1.2.3-beta" → [1, 2, 3]（非数字段截断：'9.9.9-beta' 第三段取 9）。
fn parse_version(v: &str) -> Vec<u64> {
    v.trim()
        .trim_start_matches(|c| c == 'v' || c == 'V')
        .split('.')
        .map(|seg| {
            let digits: String = seg.chars().take_while(|c| c.is_ascii_digit()).collect();
            digits.parse::<u64>().unwrap_or(0)
        })
        .collect()
}

/// 语义化版本比较（缺段按 0 补齐：1.2 == 1.2.0）。
pub fn cmp_version(a: &str, b: &str) -> Ordering {
    let mut pa = parse_version(a);
    let mut pb = parse_version(b);
    let len = pa.len().max(pb.len());
    pa.resize(len, 0);
    pb.resize(len, 0);
    for i in 0..len {
        match pa[i].cmp(&pb[i]) {
            Ordering::Equal => continue,
            non_eq => return non_eq,
        }
    }
    Ordering::Equal
}

/// 是否有更新：清单版本严格大于当前版（防降级，回滚清单不拉人回旧版）。
pub fn needs_update(current: &str, manifest_version: &str) -> bool {
    cmp_version(manifest_version, current) == Ordering::Greater
}

/// 低于强更线：current < min_version → 升级动线不可关闭（04 §6.2-2）。
pub fn is_below_min_version(current: &str, min_version: &str) -> bool {
    if min_version.trim().is_empty() {
        return false;
    }
    cmp_version(current, min_version) == Ordering::Less
}

/// 下载 URL 白名单（DEPLOY-UPDATE.md §6：url 一律 https://jmail.cn/update/... 主域直链；
/// 保留 jmail.vip 官方镜像域）。非 https / 非白名单域 → false（fail-closed）。
pub fn url_allowed(url: &str) -> bool {
    let rest = match url.strip_prefix("https://") {
        Some(r) => r,
        None => return false,
    };
    let host = rest.split('/').next().unwrap_or_default();
    let host = host.split('@').next_back().unwrap_or(host); // 剥 user@ 反 spoof
    let host = host.split(':').next().unwrap_or(host); // 剥端口
    UPDATE_HOSTS.iter().any(|h| host.eq_ignore_ascii_case(h))
}

/// 下载目标文件名白名单：必须 .exe 结尾、禁路径穿越（EasyRDP updater.rs:776-784 模式）。
pub fn download_name_allowed(name: &str) -> bool {
    let n = name.trim();
    !n.is_empty()
        && n.to_ascii_lowercase().ends_with(".exe")
        && !n.contains('/')
        && !n.contains('\\')
        && !n.contains("..")
        && !n.contains('\0')
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Ordering::*;

    // ── 语义版本比较族（矩阵⑥；1.1.10>1.1.9 为本次修复的核心回归点）──
    #[test]
    fn w42_semver_1_1_10_gt_1_1_9() {
        assert_eq!(cmp_version("1.1.10", "1.1.9"), Greater);
        assert_eq!(cmp_version("1.1.9", "1.1.10"), Less);
        assert!(needs_update("1.1.9", "1.1.10"), "字符串序病灶回归锁定");
    }
    #[test]
    fn w42_semver_1_2_gt_1_1_9() {
        assert_eq!(cmp_version("1.2", "1.1.9"), Greater);
        assert!(needs_update("1.1.9", "1.2"));
    }
    #[test]
    fn w42_semver_v_prefix_tolerated() {
        assert_eq!(cmp_version("v1.1.0", "1.1.0"), Equal);
        assert_eq!(cmp_version("V1.2.0", "1.2"), Equal);
        assert!(needs_update("1.1.0", "v1.2.0"));
    }
    #[test]
    fn w42_semver_missing_segments_zero_filled() {
        assert_eq!(cmp_version("1.2", "1.2.0"), Equal);
        assert_eq!(cmp_version("1", "1.0.0.0"), Equal);
        assert_eq!(cmp_version("0.4.0", "0.4.0"), Equal);
    }
    #[test]
    fn w42_semver_non_numeric_truncated() {
        assert_eq!(cmp_version("1.2.3-beta", "1.2.3"), Equal);
        assert_eq!(cmp_version("1.2.4", "1.2.3-beta"), Greater);
        assert_eq!(cmp_version("9.9.9-beta", "9.9.9"), Equal);
    }
    #[test]
    fn w42_semver_downgrade_never_updates() {
        // 回滚清单（服务端 §4 回滚 = 恢复上一版 latest.json）不得把已升级用户拉回
        assert!(!needs_update("1.2.0", "1.1.9"));
        assert!(!needs_update("1.2.0", "1.2.0"));
    }
    #[test]
    fn w42_semver_multi_digit_segments() {
        assert_eq!(cmp_version("0.1.10", "0.1.2"), Greater);
        assert_eq!(cmp_version("10.0.0", "9.99.99"), Greater);
    }

    // ── min_version 强更线判定（矩阵⑦）──
    #[test]
    fn w42_min_version_below_triggers_forced() {
        assert!(is_below_min_version("1.0.0", "1.1.0"));
        assert!(is_below_min_version("v0.9.9", "1.0.0"));
        assert!(!is_below_min_version("1.1.0", "1.1.0"), "等于强更线不算低于");
        assert!(!is_below_min_version("1.2.0", "1.1.0"));
    }
    #[test]
    fn w42_min_version_empty_means_no_line() {
        assert!(!is_below_min_version("0.0.1", ""));
        assert!(!is_below_min_version("0.0.1", "  "));
    }
    #[test]
    fn w42_min_version_line_is_semantic_not_lexical() {
        // 强更线 1.1.10，当前 1.1.9 → 低于（字符串序会误判为高于）
        assert!(is_below_min_version("1.1.9", "1.1.10"));
    }

    // ── URL / 文件名白名单 ──
    #[test]
    fn w42_url_whitelist() {
        assert!(url_allowed("https://jmail.cn/update/1.1.0/Jmail-1.1.0.exe"));
        assert!(url_allowed("https://jmail.cn/update/beta/1.1.0/Jmail-1.1.0.exe"));
        assert!(url_allowed("https://www.jmail.cn/update/1.1.0/Jmail-1.1.0.exe"));
        assert!(url_allowed("https://jmail.vip/update/1.1.0/Jmail-1.1.0.exe"));
        assert!(!url_allowed("http://jmail.cn/update/1.1.0/Jmail-1.1.0.exe"), "非 https 拒绝");
        assert!(!url_allowed("https://evil.example/update/Jmail.exe"), "非白名单域拒绝");
        assert!(!url_allowed("https://jmail.cn.evil.example/Jmail.exe"), "仿冒后缀域拒绝");
        assert!(!url_allowed("https://jmail-update.cn/Jmail.exe"), "相似域拒绝");
        assert!(!url_allowed("file:///C:/x.exe"), "file scheme 拒绝");
    }
    #[test]
    fn w42_download_name_whitelist() {
        assert!(download_name_allowed("Jmail-1.1.0.exe"));
        assert!(!download_name_allowed("Jmail-1.1.0"), "非 .exe 拒绝");
        assert!(!download_name_allowed("../evil.exe"), "穿越拒绝");
        assert!(!download_name_allowed("a/b.exe"), "斜杠拒绝");
        assert!(!download_name_allowed("a\\b.exe"), "反斜杠拒绝");
        assert!(!download_name_allowed(""), "空名拒绝");
    }
}
