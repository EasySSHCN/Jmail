# jmail-store

**职责**：本地库层——SQLCipher 加密打开序列（07 §10.2：`PRAGMA key` → `cipher_page_size=4096` → `sqlite_master` 探测）、WAL、schema 迁移（meta/schema_version，D-23）、FTS5 外部内容表 DDL 与触发器、raw MIME 内容寻址路径（`blobs/<account>/<aa>/<bb>/<sha256>.zst`）、D-23 备份包结构（zip 密文库 + blobs + manifest.json）。

**边界**：
- 依赖 `jmail-model` + `rusqlite`（bundled-sqlcipher 链，D-04a）；`rand` 用于 db_key 生成。
- 备份 zip、逐文件 AEAD 原语由 `jmail-crypto` 提供；本层只组织文件结构。

**不得做什么**（红线）：
- 不得出现未加密的库文件写路径——任何打开库的代码路径必须先过 `PRAGMA key`（D-04a 默认开；降级关闭需设置项 + 首启强提示，07 §10.3）。
- 不得把 db_key/主密码写日志或存 DB（只存 `cred_ref`，D-15）。
- FTS 同步触发器不得缺（外部内容表 + 触发器同步，02 §5.1）；缺触发器 = 数据不一致事故。
- 不得在 store 里做协议/规则/搜索语法逻辑（各归各 crate）。
