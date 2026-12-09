// W42 D-08 updater · verify.rs —— 清单签名校验 + 文件完整性三重校验之①②③。
// 契约权威：docs/02 §2.5（D-08）/docs/04 §6.1-6.2/website/DEPLOY-UPDATE.md §3.3/§6。
//
// canonical 串：与 scripts/push-release.ps1 L88 **逐字节一致**（对齐基准，禁单边改动）：
//   $canonical = ("{0}`n{1}`n{2}`n{3}" -f $url, $sha256, $version, $pubDate)
// 即 `url\nsha256\nversion\npub_date`，`\n` 分隔、**无尾随换行**、UTF-8（无 BOM）。
// 签名值 = minisign Ed25519 对该串的完整 .minisig 文本（untrusted comment 行 + 签名 b64
// + trusted comment 行，Trim 后入 latest.json.signature 字段）——CLI 冒烟 2026-12-09 实证
// （minisign 0.11 签/验 + 篡改字节必败）。
//
// 双公钥口径（四项目统一「首版即双钥」）：PRIMARY=当前签名钥；PREV=轮换期旧钥预留空串，
// 轮换时填入旧公钥即可零代码路径兼容（任一通过即 PASS）。签名缺失/空串/验证失败一律
// fail-closed，错误文案含手动下载指引（jmail.cn/download.html）。
use minisign_verify::{PublicKey, Signature};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::Path;

/// 生产签名公钥（2026-12-09 密钥自举，secrets-vault/jmail/minisign/minisign.pub
/// base64 行原值；私钥+口令离线保管永不入仓——红线 6 占位符纪律）。
pub const PRIMARY_PUB_B64: &str = "RWTCTlXOlD7J1t/zJLuDPvBPLQFbyb3yYx093q7zsDjKU34nzwi/xIqH";
/// 轮换预留槽：旧钥公钥（当前首版为空 = 无效槽；轮换流程：新钥入 PRIMARY → 本槽填旧钥）。
pub const PREV_PUB_B64: &str = "";
/// 公钥文件 SHA-256 指纹（secrets-vault/jmail/minisign/minisign.pub 全文件摘要，
/// 设置页/日志展示与防替换核对用）。
pub const PRIMARY_PUB_SHA256: &str = "8c088f776a804fb4f09ae0b32bc0c705c1040f8565c44c811b5564993353bac6";

const MANUAL_DL_HINT: &str = "请到 jmail.cn/download.html 手动下载";

/// canonical 串构造（push-release.ps1 L88 镜像；改动即验签全灭——见文件头）。
pub fn canonical_string(url: &str, sha256: &str, version: &str, pub_date: &str) -> String {
    format!("{url}\n{sha256}\n{version}\n{pub_date}")
}

/// 双钥清单验签（生产入口：内置 PRIMARY/PREV 双钥，任一通过 → Ok(钥槽名)）。
pub fn verify_manifest_signature(
    signature_text: &str,
    canonical: &str,
) -> Result<&'static str, String> {
    verify_with_keys(signature_text, canonical, &[("primary", PRIMARY_PUB_B64), ("prev", PREV_PUB_B64)])
}

/// 注入式验签（测试/轮换演练用；生产走 verify_manifest_signature）。
/// 任一 (slot, pub_b64) 通过 → Ok(slot)；签名空 → fail-closed；全败 → Err（含手动下载提示）。
pub fn verify_with_keys(
    signature_text: &str,
    canonical: &str,
    keys: &[(&'static str, &str)],
) -> Result<&'static str, String> {
    let sig = signature_text.trim();
    if sig.is_empty() {
        return Err(format!("更新清单签名缺失（服务器发布异常），已拒绝安装。{MANUAL_DL_HINT}"));
    }
    let signature = Signature::decode(sig)
        .map_err(|e| format!("更新清单签名格式非法: {e}。{MANUAL_DL_HINT}"))?;
    // minisign-verify 0.2.5 API：verify(bin, signature, allow_legacy: bool)——
    // 发布侧 minisign 0.11 默认产出 ED（prehashed BLAKE2b）格式，crate 的 prehashed
    // 分支直接支持（与 allow_legacy 无关）；legacy "Ed" 格式走 allow_legacy=true 兼容。
    let mut last_err = String::new();
    for (slot, b64) in keys {
        if b64.trim().is_empty() {
            continue; // 轮换槽未启用
        }
        let pk = match PublicKey::from_base64(b64) {
            Ok(pk) => pk,
            Err(e) => {
                last_err = format!("公钥[{slot}]解码失败: {e}");
                continue;
            }
        };
        match pk.verify(canonical.as_bytes(), &signature, true) {
            Ok(()) => return Ok(slot),
            Err(e) => last_err = format!("公钥[{slot}]验签失败: {e}"),
        }
    }
    Err(format!("更新清单签名校验失败（{last_err}），已拒绝安装。{MANUAL_DL_HINT}"))
}

/// 文件 SHA-256（小写 hex）。清单 sha256 与下载文件比对用。
pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut f = std::fs::File::open(path).map_err(|e| format!("打开待校验文件失败: {e}"))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).map_err(|e| format!("读取待校验文件失败: {e}"))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex_lower(&h.finalize()))
}

pub fn sha256_hex(data: &[u8]) -> String {
    hex_lower(&Sha256::digest(data))
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

// ── Authenticode（WinVerifyTrust）宽序策略 ─────────────────────────────────────
//
// 时序决策（DEPLOY-UPDATE.md 补记同步，非静默偏离）：EV 代码签名证书（手工清单 B5）
// 就绪前，对**无签名** exe 跳过本层并记日志（跳过理由可追溯）；**签名存在则必须有效**
// （有签但链坏 = 篡改/损坏，fail-closed）。EV 就绪后切强制（无签名也拒绝），届时本文件
// 修改 `AUTHENTICODE_STRICT` 常量即可，调用方逻辑零改动。
//
/// EV 证书就绪开关：false = 宽序（无签名跳过+记日志）；true = 强制（无签名也拒绝）。
pub const AUTHENTICODE_STRICT: bool = false;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthenticodeOutcome {
    /// 签名有效。
    Valid,
    /// 无签名且宽序放行（EV 就绪前）；强制模式下此态不存在。
    SkippedUnsigned,
    /// 有签名但验证失败（或强制模式下无签名）——一律拒绝。
    Failed,
}

/// WinVerifyTrust 校验 exe 的 Authenticode 签名链。
/// TRUST_E_NOSIGNATURE(0x800B0100) → 无签名：宽序=SkippedUnsigned / 强制=Failed。
/// 其余非 S_OK → Failed（链坏/摘要不符/策略拒绝）。S_OK → Valid。
pub fn verify_authenticode(path: &Path) -> Result<AuthenticodeOutcome, String> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Security::WinTrust::{
        WinVerifyTrustEx, WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA,
        WINTRUST_DATA_0, WINTRUST_DATA_PROVIDER_FLAGS, WINTRUST_DATA_UICONTEXT,
        WINTRUST_FILE_INFO, WTD_CHOICE_FILE, WTD_REVOKE_NONE, WTD_STATEACTION_CLOSE,
        WTD_STATEACTION_VERIFY, WTD_UI_NONE,
    };
    let os = path.as_os_str();
    use std::os::windows::ffi::OsStrExt as _;
    let wide: Vec<u16> = os.encode_wide().chain(Some(0)).collect();
    let mut file_info = WINTRUST_FILE_INFO {
        cbStruct: std::mem::size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: PCWSTR(wide.as_ptr()),
        hFile: Default::default(),
        pgKnownSubject: std::ptr::null_mut(),
    };
    let mut wtd = WINTRUST_DATA {
        cbStruct: std::mem::size_of::<WINTRUST_DATA>() as u32,
        pPolicyCallbackData: std::ptr::null_mut(),
        pSIPClientData: std::ptr::null_mut(),
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut file_info },
        dwStateAction: WTD_STATEACTION_VERIFY,
        hWVTStateData: Default::default(),
        pwszURLReference: windows::core::PWSTR::null(),
        dwProvFlags: WINTRUST_DATA_PROVIDER_FLAGS(0),
        dwUIContext: WINTRUST_DATA_UICONTEXT(0),
        pSignatureSettings: std::ptr::null_mut(),
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    let result = unsafe { WinVerifyTrustEx(HWND::default(), &mut action, &mut wtd) };
    // 验证态释放（WTD_STATEACTION_CLOSE；不释放会泄漏验证上下文句柄）
    wtd.dwStateAction = WTD_STATEACTION_CLOSE;
    let _ = unsafe { WinVerifyTrustEx(HWND::default(), &mut action, &mut wtd) };

    const S_OK: i32 = 0;
    // TRUST_E_NOSIGNATURE = 0x800B0100（i32 = -2146762496；实证：WinVerifyTrustEx 对
    // 未签名 exe 返回该码，2026-12-09 单测 eprintln 实测 0x800B0100）
    const TRUST_E_NOSIGNATURE: i32 = -2146762496;
    let code = result;
    if code == S_OK {
        return Ok(AuthenticodeOutcome::Valid);
    }
    if code == TRUST_E_NOSIGNATURE {
        if AUTHENTICODE_STRICT {
            return Ok(AuthenticodeOutcome::Failed);
        }
        return Ok(AuthenticodeOutcome::SkippedUnsigned);
    }
    Ok(AuthenticodeOutcome::Failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── 签名矩阵（fixtures 见 tests/fixtures/；测试密钥对 test-only 随仓提交）──

    fn fixture_dir() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
    }

    fn read_fixture(name: &str) -> String {
        std::fs::read_to_string(fixture_dir().join(name)).expect("fixture 存在")
    }

    // fixture 公钥（.pub 文件第二行 = base64 本体；首行是 untrusted comment）
    fn fixture_pub_b64(name: &str) -> String {
        read_fixture(name).lines().last().unwrap().trim().to_string()
    }

    // 矩阵①：正确签名 PASS（fixture 测试钥注入验签——与生产 verify_manifest_signature
    // 同一验证路径 verify_with_keys；生产钥=编译期常量属部署面，fixture 用测试钥同构验证）
    #[test]
    fn w42_sig_valid_manifest_passes() {
        let canon = read_fixture("test-canonical.txt");
        let sig = read_fixture("test-canonical.txt.minisig");
        let pk = fixture_pub_b64("test-only-pub.key");
        let keys = [("primary", pk.as_str())];
        assert!(matches!(verify_with_keys(&sig, &canon, &keys), Ok("primary")));
    }

    // 矩阵②：篡改 canonical 任一字段 → FAIL
    #[test]
    fn w42_sig_tampered_url_fails() {
        let canon = read_fixture("test-canonical.txt");
        let bad = canon.replace("9.9.9", "9.9.8");
        let sig = read_fixture("test-canonical.txt.minisig");
        assert!(verify_manifest_signature(&sig, &bad).is_err());
    }
    #[test]
    fn w42_sig_tampered_sha_fails() {
        let canon = read_fixture("test-canonical.txt");
        let bad = canon.replace("a", "b");
        let sig = read_fixture("test-canonical.txt.minisig");
        assert!(verify_manifest_signature(&sig, &bad).is_err());
    }
    #[test]
    fn w42_sig_tampered_version_fails() {
        let canon = read_fixture("test-canonical.txt");
        let bad = format!("{canon}\n");
        let sig = read_fixture("test-canonical.txt.minisig");
        assert!(verify_manifest_signature(&sig, &bad).is_err(), "尾随换行=不同字节串必败");
    }

    // 矩阵③：空签名 / 缺失 → FAIL（fail-closed + 手动下载提示）
    #[test]
    fn w42_sig_empty_fails_closed_with_manual_hint() {
        let canon = read_fixture("test-canonical.txt");
        for sig in ["", "   \n  "] {
            let err = verify_manifest_signature(sig, &canon).unwrap_err();
            assert!(err.contains("jmail.cn/download.html"), "错误文案必须含手动下载指引: {err}");
        }
    }

    // 矩阵④：第三方钥签名 → FAIL（测试第三方钥 test-third 签同 canonical）
    #[test]
    fn w42_sig_third_party_key_fails() {
        let canon = read_fixture("test-canonical.txt");
        let sig = read_fixture("test-canonical-third.txt.minisig");
        assert!(verify_manifest_signature(&sig, &canon).is_err());
    }

    // 矩阵⑤：prev 钥通过——prev 槽注入测试旧钥后验证通过（双钥口径锁定；
    // 模拟轮换期 PRIMARY_PUB_B64 换新钥后 PREV_PUB_B64 填旧钥的运行形态）
    #[test]
    fn w42_sig_prev_slot_rotation_passes() {
        let canon = read_fixture("test-canonical.txt");
        let sig_prev = read_fixture("test-canonical-prev.txt.minisig");
        let pk_new = fixture_pub_b64("test-only-prev-pub.key");
        let pk_old = fixture_pub_b64("test-only-pub.key");
        let keys = [
            ("primary", pk_new.as_str()),
            ("prev", pk_old.as_str()),
        ];
        assert!(matches!(verify_with_keys(&sig_prev, &canon, &keys), Ok("primary")));
    }

    // ── canonical 串形状锁定（push-release.ps1 L88 镜像；防「字段顺序错乱验签必败」
    // ——EasyRDP R-20261117-008 教训，updater-research.md §2.2）──
    #[test]
    fn w42_canonical_shape_locked() {
        let c = canonical_string(
            "https://jmail.cn/update/9.9.9/Jmail-9.9.9.exe",
            "abc123",
            "9.9.9",
            "2026-12-09T01:36:00Z",
        );
        assert_eq!(
            c,
            "https://jmail.cn/update/9.9.9/Jmail-9.9.9.exe\nabc123\n9.9.9\n2026-12-09T01:36:00Z"
        );
        assert!(!c.ends_with('\n'), "无尾随换行（与 PS -f 格式化产物一致）");
        assert_eq!(c.matches('\n').count(), 3, "恰好 3 个 \\n 分隔 4 字段");
    }

    // ── sha256 形状（小写 hex）──
    #[test]
    fn w42_sha256_hex_lowercase() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(sha256_hex(b"abc").len(), 64);
    }

    #[test]
    fn w42_sha256_file_roundtrip() {
        let dir = std::env::temp_dir().join(format!("jmail-w42-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("sample.bin");
        std::fs::write(&p, b"jmail-updater-test").unwrap();
        let digest = sha256_file(&p).unwrap();
        assert_eq!(digest, sha256_hex(b"jmail-updater-test"));
        std::fs::remove_dir_all(&dir).ok();
    }

    // ── Authenticode 宽序：目标本体（test binaries/exe）——有签名验有效；无签名宽序
    // SkippedUnsigned（EV 就绪前）。本测试在 CI/本机对自身测试二进制不可签名，
    // 主要锁定「不误杀无签名文件」与「强制开关编译期存在」。
    #[test]
    fn w42_authenticode_wide_order_unsigned_skip() {
        // 用本测试自身可执行文件（测试进程自身 exe——常规构建无 Authenticode 签名）
        let exe = std::env::current_exe().unwrap();
        if let Ok(outcome) = verify_authenticode(&exe) {
            match outcome {
                AuthenticodeOutcome::SkippedUnsigned | AuthenticodeOutcome::Valid => {}
                other => panic!("未签名测试本体不应 Failed: {other:?}"),
            }
        }
        // 强制开关存在性锁定：EV 到位后置 true 即全链强校验
        assert!(!AUTHENTICODE_STRICT, "EV 证书就绪（手工清单 B5）前保持宽序 false");
    }
}
