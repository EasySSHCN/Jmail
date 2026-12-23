# M1-W16 core/Cargo.toml 损坏恢复工程报告（m1-w16-recovery-report）

> 版本 v1.1 · 2026-12-05 · 执行档（GLM-5.3-Flash 子代理 m1w16-recovery · 编译器驱动恢复工程）· 权威服从：AGENTS.md、docs/02 D-01～D-24、docs/07、docs/m1-w13/w15-report.md
> 事故：项目协调 升版脚本缺陷导致 `core/Cargo.toml` 全文毁损（3 行 `System.Object[]`），cargo 任意 `-p` 报「key with no value」；连带损伤见 §1。恢复策略：**lock 为真值 + build output/machine evidence 考古 + 编译器裁判迭代**，零猜测字段。
> v1.1 补记：项目协调 修复 tauri.conf.json/app.json5 BOM（§1）+ 根因链闭环（§2）+ 终版出包数据（§4⑥）。

## 1. 事故与损伤面（含连带排查）

| 文件 | 损伤 | 状态 |
|---|---|---|
| `core/Cargo.toml` | 全文覆写为 3 行 `System.Object[]`（数组字符串化事故） | ✅ 本轮重建（§3） |
| `windows/src-tauri/tauri.conf.json` | 头部 **UTF-8 BOM**（EF BB BF，mtime 2026-12-05 00:20:56 与 Cargo.toml 毁损同分钟）→ serde_json `expected value at line 1 column 1` → jmail-win-bin build script exit 101 → 壳 check 炸 | ✅ 项目协调 亲自字节级去 BOM（内容零变更，ConvertFrom-Json 验证 version=0.1.1 通过）；本轮已字节级复核 `7B 0D 0A` 干净 |
| `harmony/AppScope/app.json5` | 同源 BOM 污染（json5 解析器不容忍） | ✅ 项目协调 同步去 BOM（versionName=0.1.1 解析通过，本轮复核 `7B 0A` 干净） |
| `windows/src-tauri/build.gradle.kts`（Android 同名链） | 项目协调 排查无 BOM | ✅ 无损 |

**JSON 内容语义核验**：tauri.conf.json 除 BOM 外 JSON 合法且语义完好——`app.windows: []`/`bundle.targets: []`/`assetProtocol.scope: []`/`plugins: {}` 空数组与壳侧事实一致（`main.rs` 四窗 splash/main/unlock/syncwin **全部 `WebviewWindowBuilder` 程序化构建**实证，config 窗口数组从未参与）；CSP（含 W15 `jmail-img:` 更新）与 `version 0.1.1` 均正确。残留痕迹 = ConvertTo-Json 化排版（冒号双空格/空数组多行展开），语义无害。

## 2. 事故复盘——三处脚本缺陷模式与防御规范（供 项目协调 后续脚本引用）

**缺陷 A（正则 `$N` 组引用陷阱）**：PS `-replace` 的**替换串**里 `$1`/`$2` 会被正则引擎二次求值（组号/变量名双语义），拼接路径/版本号时 `$1` 落空或吞字符——Cargo.toml 结构性毁损来源之一。

**缺陷 B（数组 Join/ToString 展平陷阱）**：数组整体进入字符串化上下文（`[string]$arr`、`"$arr"` 于模板、`Set-Content -NoEnumerate` 等）→ 整数组 `.ToString()` 得字面量 `System.Object[]` 覆写全文——Cargo.toml 3 行垃圾的直接形态（两段 `System.Object[]` + 空行 = 两次数组字面化写入）。

**缺陷 C（UTF8Encoding $true BOM 毒，项目协调 闭环）**：升版脚本以 `UTF8Encoding($true)`（带 BOM）写四处版本文件——tauri.conf.json/app.json5 中 BOM 使 JSON/json5 解析器首字符判断即炸；Cargo.toml/Rust 侧 cargo 容忍 BOM 与否不重要，结构已被 A/B 毁掉。

**防御规范（写脚本必守）**：
1. PS 写 TOML/JSON/json5 配置文件一律 **UTF-8 无 BOM**：`[System.IO.File]::WriteAllText($p, $s, [Text.UTF8Encoding]::new($false))`，或 开发环境 write 工具（红线 7 扩展）。
2. `-replace` 替换串**禁用 `$N` 组引用**——先 `-match` 取出组值到变量，再字符串拼接构造替换串（或 psescape）。
3. 数组落盘**必须显式 `-join` 或逐行管道**；禁止数组整体进字符串上下文；写入后做**非空/字节阈值校验**（Cargo.toml 应 ≥2KB，出现 `System.Object[]` 即熔断回滚）。
4. 写前 hash 快照 + 备份；写后冒烟校验（ConvertFrom-Json / `cargo metadata --no-deps` / `cargo check -p` 任一）。
5. `ConvertTo-Json` 显式 `-Depth 10`（AGENTS.md 红线 7 既有）。

## 3. 重建对照（core/Cargo.toml）

**完好恢复源四件套**：① `core/Cargo.lock`（v4 格式，279 包）② 10 个 `crates/*/Cargo.toml`（零损，`.workspace = true` 引用面完整）③ `core/target/debug/build/*/output`（libsqlite3-sys `cargo:include=…/sqlcipher` + `rerun-if-changed=sqlcipher/sqlite3.c` 实证 SQLCipher bundled）④ docs/m1-w13/w15-report.md（feature/配方考古）。

**版本归属考古方法**：lock v4 依赖数组为「名 + 空格 + 版本」去重格式（多版本同名以 `名 版本` 消歧，如 `"getrandom 0.4.3"`）——以 lock 行号区间反查 17 个多版本名的真实归属：`rand 0.8.8`（store/crypto 共用，且 `thread_rng()` API 为 0.8 独有铁证）、`zstd 0.13.6`（store）、`webpki-roots 0.26.11`（protocol+crypto 共用）、`rand_chacha 0.3.1`/`rand_core 0.6.4`（rand 0.8 同源对）、`siphasher 1.0.4`（jieba-rs 对）、`syn 2.0.119` 等；同名其余版本（rand 0.9.5/zstd 0.14.5/webpki-roots 1.0.12/getrandom×3/hashbrown×3/phf×0.14/windows-sys 多版等）均为第三方传递共存，在表注记。

**features 机器实证**（registry 缓存 `rustls-0.23.47` 等四份 Cargo.toml + lock 依赖集反推，非凭记忆）：
- `rusqlite 0.32.1` = `["bundled-sqlcipher", "bundled-sqlcipher-vendored-openssl"]`（D-04a；build output 实证；lock 内 openssl-src 300.6.1+3.6.3/openssl-sys 0.9.118 同源印证）
- `rustls 0.23.47` = `default-features = false, features = ["logging","ring","std","tls12"]`——lock rustls 依赖集恰为 log/once_cell/ring/rustls-pki-types/rustls-webpki/subtle/zeroize，**无 aws-lc-rs、无 zlib-rs**（ADR v0.1h ring 锁实证）
- `tokio-rustls 0.26.6` = `default-features = false, features = ["ring"]`——lock 依赖恰为 rustls+tokio
- `uniffi 0.28.3` = `features = ["cli","tokio"]`（default cargo-metadata）——lock uniffi 依赖 anyhow/camino/cargo_metadata/clap/uniffi_bindgen/core/macros，**无 uniffi_build**（UDL build.rs 流未用；derive 宏经 uniffi_macros 恒可用；`uniffi::export(async_runtime="tokio")` 需 tokio feature）
- `serde` + derive；`tokio = ["fs","io-util","macros","net","rt-multi-thread","sync","time"]`——**按用定格**：先试 `full` 触发 lock 增包 errno/signal-hook-registry（经 process/signal→mio/os-ext 链），与 lock 真值矛盾 → 对照代码用面（tokio::fs/io-util/net/time/sync/spawn/select!/Builder::new_multi_thread；process/signal 零命中）收窄 → cargo 自动剪除两包归原态
- 直连默认档：ammonia/argon2/async-trait/base64/chacha20poly1305/encoding_rs/hex/jieba-rs(default-dict)/mail-parser/once_cell/rustls-pki-types/serde_json/sha2/thiserror/ulid/webpki-roots/zeroize/zstd

**段结构（重建后）**：头部中文注释 2 行（恢复原文）→ `[workspace]` resolver="2" + members 10 → `[workspace.package]` version **0.1.1**（版本红线 5 对齐 tauri.conf.json）/ edition 2021 / license LicenseRef-Proprietary → `[workspace.dependencies]` **25 直连**（含 features 与注释）+ **224 传递锁定**（249 唯一名全收录；269 行去 17 名 20 个重复版本行）+ **10 个 jmail-\* path** → `[profile.release]` 尾部 lto="fat"/codegen-units=1/panic="abort"/strip=true（W10 收口，与壳侧镜像）。

**lock 保真**：重建后 `cargo` 解析 lock **279 包 = 269 第三方零增量 + 10 成员**；唯一 delta = 10 个 jmail-\* 成员版本 `0.1.0 → 0.1.1`（版本同步所需，path 依赖离线安全）。

## 4. 验证门禁（全部真实执行）

| # | 门禁 | 命令/口径 | 结果 |
|---|---|---|---|
| ① | workspace 编译 | `cargo check --workspace --offline` | ✅ **EXIT=0**（首跑 33.53s 全新解析+编译；feature 收窄复跑 9.61s） |
| ② | workspace 回归 | `cargo test --workspace --offline` | ✅ **EXIT=0 ×3 次独立全绿；逐组计数 31 个 result 组求和 = 205 passed / 0 failed，与 W15 基线 205 精确一致**（snapshot 性能组在出包并行负载下亦绿） |
| ③ | ohos 交叉 | `cargo check --target aarch64-unknown-linux-ohos -p jmail-api -p jmail-model`（W7/W15 配方：msys+llvm PATH 前置、CC/AR/CFLAGS 8.3 短路径正斜杠、RANLIB=true.exe 正斜杠 no-op、MSYS2_ARG_CONV_EXCL） | ✅ **EXIT=0（18.91s）**——openssl/sqlite C 产物**全缓存命中零重编**（env 指纹与 W15 成功态咬合） |
| ④ | 壳编译 | `cargo check`（windows/src-tauri，Strawberry 双层 perl env） | ✅ **EXIT=0**（tauri.conf.json BOM 修复后；壳→core 0.1.1 直链编译通过） |
| ⑤ | UniFFI 绑定核对 | `cargo build -p jmail-api` + `uniffi-bindgen generate --library target/debug/jmail_api.dll --language kotlin`（产物落 core/.tools/uniffi-regen-w16/ 比对，不动提交物） | ✅ BINDGEN_EXIT=0；**jmail_api.kt 4177 行 = W15 基线 4177 行，SHA256 逐字节一致**（EF8DF1EB92CE3DFF…）；jmail_model.kt 同一致（85EFD425…）；ktlint 缺失跳过 = W15 同口径 |
| ⑥ | 终版出包 | `node …/@tauri-apps/cli/tauri.js build`（CI=true，W9 配方；Strawberry perl env） | ✅ BUILD_EXIT=0；**18,270,720B（17.42MB）= W15 基线字节数完全一致**（依赖图/feature 零漂移的最强保真信号；≤25MB 门禁内）；SHA256 `EC112E3CD7AD7542B0FEB400EB48A87C6F3FD0B6054F0443F30FBB2AF1D6EAC8`（与 W15 hash 不同 = 构建路径/时间戳非确定性，属正常） |

**恢复时间线**：接入考古（read lock/manifests/build-output/W 报告 ≈6 轮机器取证）→ 一次成型写入（`write` 工具，UTF-8 无 BOM）→ check 首跑即绿（唯一迭代点 = tokio full→按用收窄）→ 五门禁串并行 ~35 分钟收口。

## 5. 遗留与交接

1. **注释风格说明**：重建文件为「可考古重建版」——原文已毁，按 lock 真值+机器证据链重建，语义 100% 咬合（编译/测试/ohos/绑定/出包五门禁实证）；注释含 feature 考古依据，后续维护可直接引用。
2. `core/.tools/uniffi-regen-w16/`：绑定再生成证据留存（比对通过后可删）。
3. tauri.conf.json/app.json5 的 ConvertTo-Json 化排版残留（语义无害）：项目协调 可选恢复手写排版（属 windows//harmony 域，本轮未触碰）。
4. 防御规范（§2 五条）建议并入 `scripts/` 升版脚本改造与 docs/08 §8（项目协调 域）。
5. 用户 侧无需任何复测动作——五门禁 + 出包均绿；如需 D 组冒烟可沿用 W15 §8 清单（boot-log 计量设施在 data 目录常驻）。

## 6. 遵循声明

- 选型权威未推翻（D-01～D-24 全服从；features = lock 真值+ADR 实证复原，零新增依赖、零版本漂移）。
- 禁 pwsh 写 TOML/中文源码：Cargo.toml/报告全部经 write/edit 工具（UTF-8 无 BOM）；pwsh 仅构建/测量/hash/字节级核验。
- 真实库快照机密纪律：零触碰（测试走 mock/内存库与存量 fixtures）。
- 禁 git commit/push：全部改动停留工作区。
- 文件域：core/Cargo.toml（重建主体）+ core/.tools/（证据留存）+ docs/m1-w16-recovery-report.md；禁触清单（windows/、website/、scripts/、reqpool/、.github/、android/、harmony/、design/、docs/ 其他文档）零写入（windows/ 仅只读排查 + cargo 构建，BOM 修复由 项目协调 亲自执行）。

——报告完（v1.1 · 2026-12-05 · m1w16-recovery；五门禁全绿 · 205/205 · ohos/壳/出包 EXIT=0 · exe 17.42MB = W15 字节级同尺寸）
