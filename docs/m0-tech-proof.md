# M0-2 四项技术验证报告（m0-tech-proof）

> 版本 v1.0 · 2026-12-03 · 执行档（GLM-5.3-Flash 子代理 m02-techproof）· 权威服从：docs/02 D-01～D-24、AGENTS.md 红线
> 结论：**四项验证全部 ✅ 通过（含两项超出 brief 的加验），未发现选型级阻断项**；产出 1 个规格级 FINDING（FTS5 `snippet` 列名冲突）需 M1 ADR 处置。

---

## 1. 结果总表

| # | 验证项 | 结果 | 核心证据 | 耗时（首次） | M1 后续工作项 |
|---|---|---|---|---|---|
| ① | SQLCipher + FTS5 共存 | ✅ | `PRAGMA cipher_version` 非空；落盘文件头非 SQLite 明文魔数；错误密钥在 `sqlite_master` 探测处被拒；FTS5 外部内容表+触发器+MATCH+snippet() 在加密库内可用；`cipher_page_size=4096` 生效。8/8 测试绿 | openssl+sqlcipher 源码编译 ~12min（此后增量 5s） | 注册 `jmail` 分词器（07 §12，jieba+bigram）；**ADR：FTS 第 5 列改名**（见 §5-F1）；50 万封基准库损耗实测（07 §10.3） |
| ② | Windows Tauri2 单文件工程 | ✅ | `npx tauri build` 产出 `windows/src-tauri/target/release/Jmail.exe` = **9,199,616 B ≈ 8.8MB**（门禁 ≤25MB）；前端 tsc+vite build 绿（71 pkgs，dist 225.6KB）；cargo check 壳工程绿 | npm install 2min + tauri release 2min18s | 便携判定（D-07）/WebView2 三级引导（D-06）/自更新（D-08）按 04 §4~§6 落地；`beforeBuildCommand` 恢复工作区脚本；identifier 对齐 04（见 §5-N2） |
| ③ | UniFFI Kotlin 绑定 | ✅ | uniffi 0.28.3 宏模式；`cargo run -p jmail-api --bin uniffi-bindgen -- generate --library target/debug/jmail_api.dll --language kotlin` 生成 `package uniffi.jmail_api` 绑定 **1024 行**，入库 `core/bindings/android/jmail.kt`；导出 `apiVersion(): String`（checksum 23113）与 `schemaVersion(): Long` | api cdylib 构建 1min08s，生成秒级 | 门面真实接口面导出（05 §3.2）；CI 校验绑定与 so 同步（08 §1）；`suspend` 异步与事件回调接口 |
| ④ | ohos target | ✅（超 brief：连 .so 链接都通过） | `cargo check -p jmail-api -p jmail-model --target aarch64/x86_64-unknown-linux-ohos` 双绿；`cargo build --release --target aarch64-unknown-linux-ohos -p jmail-api` 用 DevEco NDK clang 真实链接出 `libjmail_api.so` **335,720 B**，`llvm-readobj` 确认 **EM_AARCH64 / SharedObject / SystemV** | check 1min15s+34s；release 6min42s（lto=fat） | M3：ohos-rs 绑定 crate（06 §4.2）、真机 NAPI 加载验证、x86_64 ohos 真机/模拟器联动 |

硬门禁：`cargo check --workspace`（core 10 crates）**EXIT=0**；`cargo test --workspace` **30/30 全绿**（含 8 个 SQLCipher/FTS5 专项）；`windows/src-tauri` `cargo check` EXIT=0。

---

## 2. 工具链实测基线（2026-12-03）

| 项 | 实测值 |
|---|---|
| cargo/rustc | 1.99.1 stable-x86_64-pc-windows-msvc |
| ohos targets | aarch64-unknown-linux-ohos、x86_64-unknown-linux-ohos（Tier 2 std）已装 |
| Android NDK | r27c（ANDROID_HOME\ndk，M2 用） |
| OpenHarmony NDK | `C:\Program Files\Huawei\DevEco Studio\sdk\default\openharmony\native\{llvm\bin,sysroot}`；wrapper 语义 = `clang --target=aarch64-linux-ohos --sysroot=<sysroot> -D__MUSL__` |
| crates.io 镜像 | `~/.cargo/config.toml` 已配 rsproxy sparse（`sparse+https://rsproxy.cn/index/`），全程未遇到超时 |
| Node | v24.22.2（pnpm 缺 → 直接用 npm 11.19.1，registry 官方源未改） |
| docker/gradle | 缺（docker 影响本报告无关项；Android 构建留 gradle wrapper） |

---

## 3. 验证①明细：SQLCipher + FTS5（D-04a / 07 §10）

### 3.1 依赖与启用方式（实测确认）
- `rusqlite 0.32.1`，features = **`bundled-sqlcipher` + `bundled-sqlcipher-vendored-openssl`**（libsqlite3-sys 源码编译 SQLCipher，codec 走静态 OpenSSL）。
- **FTS5 在 bundled-sqlcipher 构建中默认已启用**：无需追加 `-DSQLITE_ENABLE_FTS5`，`CREATE VIRTUAL TABLE ... USING fts5` 直接成功（07 §10.1 的"追加宏"在当前 libsqlite3-sys 版本为默认行为，实测覆盖该假设）。
- OpenSSL 源码构建在 MSVC 下**自动 no-asm**（Configure 参数含 `no-asm`），本机无 nasm 亦通过。

### 3.2 测试证据（`core/crates/jmail-store/tests/sqlcipher_fts5_test.rs`，4 用例全绿）
1. `cipher_version_present`：`PRAGMA cipher_version` 返回非空 → codec 生效。
2. `fts5_virtual_table_works_inside_encrypted_db`：加密内存库内建 message 表 → FTS5 外部内容表（02 §5.1 形状）→ INSERT/DELETE 触发器同步 → `MATCH 'code'` 命中 → 外部内容表计数一致性通过。
3. `on_disk_file_is_actually_encrypted`：临时库落盘 → 文件头**不是** `SQLite format 3\0`；WAL 落位；正确密钥重开读回数据；**错误密钥在 07 §10.2 打开序列探测处失败**（"库损坏/密钥错误"口径成立）。
4. `cipher_page_size_pragma_applies`：`PRAGMA cipher_page_size` 读回 4096（注意 PRAGMA 返回 TEXT，需解析——已在测试内处理）。

### 3.3 FINDING（规格级，需 M1 ADR）
见 §5-F1：02 §5.1 的 FTS5 DDL 第 5 列名 `snippet` 与 FTS5 内建 aux 函数 `snippet()` 同名，调用即报 `SQL logic error`；改名后函数正常输出 `Your [verification] code is 482913...`。

---

## 4. 验证②③④明细与关键命令

### 4.2 Tauri2（D-05/D-06/D-07 骨架）
- 结构：`windows/src-tauri/{Cargo.toml, build.rs, tauri.conf.json, capabilities/default.json, src/main.rs}` + `windows/src/{package.json, vite.config.ts, tsconfig.json, index.html, src/main.tsx, src/App.tsx}`；窗口标题「Jmail 捷妹儿」；CSP/权限按 04 §3.1~3.2 最小化。
- 实测配置差异（当前 CLI 2.13 schema）：`bundle.targets` 不再接受 `"none"`/`["none"]` → **用 `"targets": []`**（零打包器 = 只出单 exe，语义等价 04 §3.1）；`dangerousRemoteDomainIpcAccess` 已从 v2 配置移除（v1 概念）；`webviewInstallMode: skip` 保留（04 §12-b）；补 `mainBinaryName: "Jmail"` 使产物名对齐 04 §2.1。
- tauri-build 强制要求 `icons/icon.ico`（Windows 资源编译）——已用 Pillow 生成 16~256 多尺寸 ico 入库。
- 产物：`Jmail.exe` 8.8MB，含内嵌 dist + 图标，无安装器（AGENTS.md 红线 5 版本号源：`tauri.conf.json version=0.1.0` = `core/Cargo.toml workspace.version=0.1.0`，一致）。

### 4.3 UniFFI（05 §3.1 流水线）
```powershell
cargo build -p jmail-api
cargo run -p jmail-api --bin uniffi-bindgen -- generate `
  --library target\debug\jmail_api.dll --language kotlin --out-dir bindings\android
# 产物 uniffi\jmail_api\jmail_api.kt → 复制入库为 core\bindings\android\jmail.kt（1024 行）
```
- 宏模式（无 UDL）：`#[uniffi::export]` + `uniffi::setup_scaffolding!()`；`crate-type = ["lib", "cdylib"]`。
- ktlint 未装 → 生成器跳过自动格式化（仅提示，产物可用）。

### 4.4 ohos（D-11 / 06 §4.1）
- 链接器试配：`core/.cargo/config.toml` 将两 ohos target 的 `linker` 指到 DevEco `llvm\bin\clang.exe`，rustflags 注入 `--target=<triple>` + `--sysroot=<native\sysroot>`（与官方 wrapper 参数一致）。** brief 预期"缺链接器失败"，实测 DevEco Studio 自带 NDK 齐全，直接打通并产出 .so**。
- 环境变量要求（M3 正式化）：无需 OHOS_NDK_HOME 即可链接（config 已固化绝对路径）；迁 CI 时改用 `OHOS_NDK_HOME=<DevEco SDK>\default\openharmony` + 配置模板生成。

---

## 5. FINDING / 备注（含 M1 ADR 输入）

| ID | 级别 | 内容 | 处置 |
|---|---|---|---|
| F1 | 规格 | **02 §5.1 `message_fts` 第 5 列名 `snippet` 与 FTS5 aux 函数 `snippet()` 同名冲突**：`SELECT snippet(message_fts, ...)` 报 `SQL logic error`；无冲突列名表复测函数正常。M0 已用双探针测试钉死 | **M1 ADR：DDL 第 5 列改名**（建议 `snippet_text` 或 `highlight`），02 §5.1 与 07 §12 同步修订；`jmail-store::MESSAGE_FTS_DDL` 常量待改名后对齐。**已处置（M1-W1 终审）**：02 §9.2 v0.1d 登记改名、v0.1f 定格六列形状；07 对应节实为 §1/§10（已同步引用 v0.1g）；`MESSAGE_FTS_DDL`/`V1_SQL` 已对齐 |
| N1 | 实现 | ohos release 用 `[profile.release] lto=fat + codegen-units=1`，首次 6min42s；CI 可按 crate 缓存规避 | CI yml（M0-3）注明 |
| N2 | 规格 | brief 指定 `identifier com.jmail.app`，与 04 §3.1 示例 `cn.jmail.app` 不一致；CLI 亦警告 `.app` 后缀（macOS bundle 语义冲突） | M1 统一为发布口径（04 建议 `cn.jmail.app`），M0 骨架按 brief 保留 |
| N3 | 实现 | `targets:[]` 与 04 §3.1 `targets:["none"]` 差异源于 tauri CLI schema 演进，语义等价 | 04 §9.2 ADR 收编时更新示例 |
| N4 | 环境 | 本机 Git msys perl 缺 `Locale/Maketext` 模块链；便携 Strawberry Perl 5.40.5.1（304MB，经 ghfast.top 镜像）解压至 `%TEMP%\sp-perl`，构建时前置 PATH | CI 用 `choco`/`winget` 装 Strawberry Perl 或缓存 vendored openssl 产物 |

---

## 6. 交付物清单（行数统计）

### core/（workspace：10 crates，Rust 源码约 1,003 行）
| 文件 | 行数 | | 文件 | 行数 |
|---|---|---|---|---|
| crates/jmail-model/src/lib.rs | 294 | | crates/jmail-rules/src/lib.rs | 102 |
| crates/jmail-store/src/lib.rs | 79 | | crates/jmail-sync/src/lib.rs | 90 |
| crates/jmail-store/tests/sqlcipher_fts5_test.rs | 135 | | crates/jmail-protocol/src/lib.rs | 64 |
| crates/jmail-mail/src/lib.rs | 60 | | crates/jmail-platform/src/lib.rs | 53 |
| crates/jmail-search/src/lib.rs | 42 | | crates/jmail-crypto/src/lib.rs | 38 |
| crates/jmail-api/src/lib.rs | 35 | | crates/jmail-api/bin/uniffi-bindgen.rs | 11 |
| 每 Crate：Cargo.toml（8~15）+ README.md（职责/边界/红线，共 10 份） | ~92/~140 | | core/.cargo/config.toml（ohos 链接器） | 17 |
| **core/bindings/android/jmail.kt（UniFFI 生成，入库）** | 1024 | | core/tests/README.md（M1 规划位） | 14 |

### windows/ + design/
| 文件 | 行数/产物 |
|---|---|
| windows/src-tauri/{tauri.conf.json 38, Cargo.toml 13, src/main.rs 9, build.rs 3, capabilities/default.json 7, icons/icon.ico 12.5KB(16~256)} | — |
| windows/src/{App.tsx 71, main.tsx 12, index.html 12, package.json 24, vite.config.ts 15, tsconfig.json 19} | dist/ 225.6KB 构建绿 |
| **windows/src-tauri/target/release/Jmail.exe** | **9,199,616 B（8.8MB）** |
| design/tokens.json（色板深浅两套/字号/间距/圆角，三端单一来源） | 67 |
| core/target/aarch64-unknown-linux-ohos/release/**libjmail_api.so** | 335,720 B（EM_AARCH64） |

---

## 7. 遇坑与解法（复现路径留档）

| # | 坑 | 解法 |
|---|---|---|
| 1 | openssl-sys vendored 构建报 `Command 'perl' not found` | Git msys perl 在 PATH 也不行——其缺 `Locale/Maketext(.Simple).pm`；改用便携 Strawberry Perl 5.40.5.1 前置 PATH（坑 4 的镜像下载） |
| 2 | `cargo build` 期间 GitHub 直连 reset | curl 断点续传 + ghfast.top / gh-proxy.com 镜像轮询 |
| 3 | tauri CLI `Couldn't recognize the current folder as a Tauri project` | CLI 要求运行目录含 `src-tauri/` 子目录 → 从 `windows/` 根用 `node windows/src/node_modules/@tauri-apps/cli/tauri.js build`；`beforeBuildCommand` 置空（dist 手工先建）消除 cwd 歧义 |
| 4 | `targets:["none"]`、`"none"` 均被新 CLI schema 拒绝；`dangerousRemoteDomainIpcAccess` 非法 | `"targets": []`；删除 v1 遗留字段；记录 N3 待 ADR 收编 |
| 5 | tauri-build 报 `icons/icon.ico not found`（Windows 资源编译强制） | Pillow 生成多尺寸 ico |
| 6 | `PRAGMA cipher_page_size` 返回 TEXT 而非 int | 测试内按 String 读取再 parse |
| 7 | FTS5 `snippet()` 报 SQL logic error | F1 列名冲突；双探针测试定位 + M1 ADR |
| 8 | 外部内容表 `count(*)` 报 `no such column: T.recipients` | 外部内容表按**列名**回读 content 表——content 表必须覆盖 FTS 全部列 |
| 9 | jmail-rules/jmail-search 用 serde 未声明 | 硬门禁 check 拦下，补 workspace 依赖 |
| 10 | jmail-sync 退避测试断言越界（30s×32=960s > 900s 封顶） | 断言改为封顶等值校验 |
| 11 | LNK4099 `ossl_static.pdb` 缺失告警 | 静态 OpenSSL 无 PDB 的已知噪音，不影响产物；CI 可 `/IGNORE:4099` |

---

## 8. Go/No-Go 输入（对 docs/01 §2.2 M0 门禁）

- 三端工具链全通：Windows ✅（Tauri2 exe 产出）、Android 工具面 ✅（UniFFI 绑定管线 + NDK r27c + 三 ABI target 已装，so 出包留 M2 首项）、鸿蒙 ✅（ohos 双 target check + 真实 aarch64 .so 链接）。
- SQLCipher+FTS5 编译链 POC ✅（07 §15 M0 项）；加密搜索 P95 基准（50 万封）留 M0 后半段/M1 W5。
- 四家邮箱收发（07 §15 M0 项）不在本子代理范围（需 docker/真账户，M0-W3 处理）。
