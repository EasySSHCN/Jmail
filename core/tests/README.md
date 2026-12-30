# core/tests —— 集成测试与样例库（规划位，开发阶段 起填充）

本目录承载跨 crate 集成测试与 EML 样本库：

- `fixtures/maildir/`：EML 样本库（开发阶段 建库，含 CJK 主题、附件、仿冒样本等分类；来源仅用自造样本与公开语料，禁止真实用户邮件入库）。
- `docker-compose`：Dovecot/Postfix 本地收发联调环境（开发阶段 接入；M0 阶段本机无 docker，四家邮箱真实收发按 07 §15 于 M0 后半段人工执行）。

M0 阶段状态：**空**。单项技术验证位于各 crate 内：
- SQLCipher + FTS5 共存：`crates/jmail-store/tests/sqlcipher_fts5_test.rs`
- UniFFI 绑定生成：`crates/jmail-api`（产物 `bindings/android/jmail.kt`）
- ohos 交叉编译：workspace 级 `cargo check/build --target *-ohos`

验证结论与证据见 `docs/m0-tech-proof.md`。
