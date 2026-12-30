# jmail-crypto

**职责**：密钥体系（master_password → Argon2id → KEK → wrap → db_key）、blobs/ 逐文件 AEAD（XChaCha20-Poly1305）、主密码 KDF 参数、TLS（rustls）与 OpenPGP（rpgp）的接入位（设计决策 / 设计决策 / 设计决策 / 设计决策）。

**边界**：
- 只依赖 `jmail-model`（M0 骨架）；开发阶段 起接入 `argon2` / `chacha20poly1305` / `rustls` / `rpgp`（02 §1.1 依赖底座）。
- 与 `jmail-store` 的关系：store 持 db_key 打开 SQLCipher；本 crate 负责生成/包装/解包 db_key。

**不得做什么**（规范）：
- 不得实现自己的加密算法（只用标准库级 crate：XChaCha20-Poly1305、Argon2id、rustls）。
- TLS 校验不得提供任何"关闭开关"（设计决策 硬下线，仅允许按服务器 TOFU + 指纹展示）。
- 密钥材料不得打日志、不得写 DB 明文（配合 `jmail-platform::KeyStore` 注入）。
- 统一单一 TLS 实现，禁止引入 OpenSSL 双栈（避坑 03⑦-3）。
