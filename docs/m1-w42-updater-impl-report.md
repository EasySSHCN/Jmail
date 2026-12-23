# M1-W42 · D-08 updater 六模块落地报告（m1-w42-updater-impl-report.md）

> 执行档 jmail-updater-impl（GLM-5.3-Flash worker）· 2026-12-09 · 需求来源 R-20261209-004（主会话登记）
> 上游契约：docs/02 §2.5（D-08 权威）· docs/04 §6/§7.2 · docs/09 §4.1 · website/DEPLOY-UPDATE.md · docs/updater-research.md §4
> 本报告不含任何密钥内容（红线 6：私钥/口令只落 secrets-vault，报告只记路径/形态/指纹）。

---

## 1. 结论先行

1. **D-08 自更新六模块全部落地**：`windows/src-tauri/src/updater/{mod,verify,download,swap,log,guard}.rs`，检查→验签→下载→双重校验→rename-swap→分离重启全链编排，cargo test **47/47 全绿**（27 个 W42 新测试 + 既有壳侧 20 个），tsc 0 错误，vite build 通过，tauri build 冒烟通过（见 §5）。
2. **canonical 串与发布侧逐字节对齐**：`verify.rs::canonical_string` 镜像 `scripts/push-release.ps1` L88 实码（`url\nsha256\nversion\npub_date`，`\n` 分隔、无尾随换行、UTF-8 无 BOM）；签名值为完整 `.minisig` 文本（Trim 后入 `latest.json.signature`）。
3. **生产密钥自举完成**：minisign Ed25519 生产密钥对已生成并落 `secrets-vault/jmail/minisign/`（私钥口令加密 + ACL 收紧）；公钥 base64 行与文件 SHA-256 指纹已编入客户端常量。
4. **Authenticode 宽序时序决策已文档化**（非静默偏离）：EV 证书（手工清单 B5）就绪前无签名包跳过该层并记日志、签名存在则必须有效；`verify.rs::AUTHENTICODE_STRICT` 一键切强制，DEPLOY-UPDATE.md §7.2 同步补记。
5. **重要工程发现（CI 侧必读）**：minisign 2.x 默认 SLH-DSA（`.minisig2`），与 D-08 Ed25519 及 `minisign-verify` crate 不兼容；**签名 CLI 必须锁定经典版 minisign 0.11**（push-release.ps1 L106 无 `-E` 参数直调），DEPLOY-UPDATE.md §7.3 已写明。

## 2. 实现文件清单

### 2.1 Rust 壳侧（新增 updater/ 六模块 + 接线）

| 文件 | 摘要 |
|---|---|
| `windows/src-tauri/src/updater/mod.rs` | 编排层：`UpdateManifest` 宽容解析（notes 字符串/对象双形态，XDownload R-20261128-017 教训）；`check()`（语义比较+min_version forced 标志）；`run_update()` 全链编排（清单→白名单/防降级→验签→下载→sha256+Authenticode→swap），每步 `update-progress` 事件、终态 `update-result`（manualFallback 驱动前端回退）、失败清理临时物 |
| `windows/src-tauri/src/updater/verify.rs` | `PRIMARY_PUB_B64`/`PREV_PUB_B64`（轮换预留空串）/`PRIMARY_PUB_SHA256` 常量；`canonical_string`（push-release.ps1 L88 镜像）；`verify_manifest_signature`+`verify_with_keys`（双钥任一通过，签名缺失/空串/失败 fail-closed + 「请到 jmail.cn/download.html 手动下载」）；`sha256_file`（小写 hex）；`verify_authenticode`（WinVerifyTrustEx 宽序：TRUST_E_NOSIGNATURE(0x800B0100，实证 -2146762496)→SkippedUnsigned/Failed 分流，WTD_STATEACTION_CLOSE 释放验证态） |
| `windows/src-tauri/src/updater/download.rs` | 复用 core TLS 底座（`jmail-crypto::tls::connector`，rustls+webpki-roots，D-17 同源零新 HTTP 栈，core/** 禁写故流式接口在壳内实现并注明）；HTTP/1.1 分段读流（Content-Length/chunked 双解码）+ 64KB 进度回调；`<dst>.part` 临时名 + 原子改名；重试 3 次指数退避（1/2/4s）；连接 30s/读空闲 60s/128MB 硬顶/1MB 下限 |
| `windows/src-tauri/src/updater/swap.rs` | rename-swap 主链：当前 exe→`jmail.old.exe`（6×400ms）→新 exe 顶替（同卷 rename 重试；跨卷 copy→`.exe.new`→rename 原子落位，EasyRDP 防僵尸名口径）→顶替失败回滚**原始路径**→分离进程重启（DETACHED_PROCESS+CREATE_NEW_PROCESS_GROUP + `--upgraded <ver>` 回执）；EBUSY 转 `defer-upgrade.ps1`（运行时生成、纯 ASCII、等旧进程≤30s→taskkill 兜底→顶替→启动，逐步写 defer-upgrade.log）；`cleanup_stale_old` 启动自愈 |
| `windows/src-tauri/src/updater/log.rs` | `data_dir\updater\update.log` 环形 200KB（超限轮转 .1）；`[UTC ISO8601] [EVENT] detail` 时间线（civil_from_days 手算 UTC 零外部依赖）；事件常量 CHECK_OK/NONE/FAILED/FORCED、VERIFY_MANIFEST_OK/FAILED、DOWNLOAD_START/OK/FAILED、SHA_OK/MISMATCH、AUTHENTICODE、SWAP_*/COMPLETE_OK/OLD_CLEANED/UPGRADED_BOOT |
| `windows/src-tauri/src/updater/guard.rs` | `cmp_version` 语义化比较（v 前缀容忍/逐段数值/缺段补 0/非数字段截断——修复 commands.rs 旧字符串序 `1.1.10 < 1.1.9` 隐患，XDownload R-20261129-006 同款病灶）；`needs_update` 严格 Greater 防降级；`is_below_min_version` 强更线；`url_allowed`（https + jmail.cn/jmail.vip 白名单 + user@ 剥离反 spoof）；`download_name_allowed`（.exe 后缀 + 防穿越） |
| `windows/src-tauri/src/commands.rs` | `check_update` 改造（guard 语义比较 + forced/minVersion 字段，DTO camelCase 对齐前端）；`perform_update` 新增（编排全程事件推送；Err=`PHASE\|message`；成功后 1.2s 延迟 `app.exit(0)` 交接分离重启进程——EasySSH APP_FOR_QUIT 同款时序）；旧「跳浏览器手动下载」通道保留（openExternal 仍是验签失败回退与设置页手动入口） |
| `windows/src-tauri/src/main.rs` | `mod updater;` 声明；invoke_handler 注册 `perform_update`；setup 首段 `--upgraded` 启动回执（记 UPGRADED_BOOT 时间线 + `cleanup_stale_old` 清理 jmail.old.exe 残留，删除失败留待下次不阻断启动） |
| `windows/src-tauri/Cargo.toml` | 新依赖：`minisign-verify = "0.2"`（jedisct1 纯验证）；`jmail-crypto` path（TLS 底座复用）；tokio 补 `net,io-util`；`rustls-pki-types = "1"`；windows crate 补 `Win32_Security_WinTrust` + `Win32_Security_Cryptography`（WINTRUST_DATA 受该 feature 门控——实编发现）。版本号未 bump（边界遵守） |

### 2.2 前端（最小接线）

| 文件 | 摘要 |
|---|---|
| `windows/src/src/api/client.ts` | `checkUpdate` 返回类型扩 `forced/minVersion`；`performUpdate` 新增；`onUpdateProgress`/`onUpdateResult` 事件订阅 + payload 类型 |
| `windows/src/src/components/SettingsView.tsx` | 升级动线改造：立即升级按钮→`performUpdate`（旧跳浏览器通道保留为验签失败回退与手动通道）；进度条（download 段百分比，`var(--c-primary)`）；状态文案行；失败红态（`var(--c-danger)` + manualFallback 时「去官网手动下载」按钮→`openExternal(latest.url)`）；**forced 版本隐藏「稍后/忽略」**且无视 ignored 记忆（强更动线不可关闭）；升级中按钮禁用防重复触发 |
| `windows/src/src/i18n.ts` | 三语各 9 新键：`updater.upgradeNow/performing/performStarted/progressStart/progressLabel/statusLabel/forcedNote/manualDl`（+既有 started 保留）；zh/hant/en 三段同步插入，零既有键改动 |

### 2.3 测试 fixtures（`windows/src-tauri/tests/fixtures/`，test-only 随仓提交供复签）

- `test-only-sec.key`/`test-only-pub.key`、`test-third-sec.key`/`test-third-pub.key`、`test-only-prev-sec.key`/`test-only-prev-pub.key`——**三把测试专用密钥对**（minisign 0.11 `-W` 无密码生成，文件名与 untrusted comment 均标注 test-only/never use in production）
- `test-canonical.txt`（canonical 样例）+ `test-canonical.txt.minisig`（主钥签）+ `test-canonical-third.txt.minisig`（第三方钥签）+ `test-canonical-prev.txt.minisig`（prev 钥签）
- `test-manifest.json`（七字段完整清单样例，signature=主钥签名实文）

### 2.4 文档

- `website/DEPLOY-UPDATE.md` §7 新增补记：§7.1 密钥落位表（路径/形态/指纹，零密钥值）；§7.2 Authenticode 宽序时序决策（明记非静默偏离 + EV 就绪切强制路径）；§7.3 minisign 2.x SLH-DSA 陷阱与 CI 锁版 0.11 要求；§7.4 六模块接口面对照表
- 本报告 `docs/m1-w42-updater-impl-report.md`；AGENTS.md §2 索引行/§6 完成行/§7 变更记录（v3.6，项目协调 授权代记）

## 3. 密钥自举记录（零密钥值）

| 项 | 结果 |
|---|---|
| 签名 CLI | **minisign 0.11（经典 Ed25519）**——`cargo install minisign` 实测 crates.io 0.10.0 为纯库无二进制；GitHub 2.0.1 实测默认 SLH-DSA 与 D-08/`minisign-verify` 不兼容；故取 jedisct1/minisign releases/0.11 win64 资产落 `<BUILD_ROOT>\tools\minisign-ed25519\minisign-win64\minisign.exe`（CI 侧需同版，DEPLOY-UPDATE §7.3） |
| 生产密钥对 | 已生成（`minisign -G`，**口令保护**——stdin pipe 喂强随机口令成功，未走 -W 退路） |
| 私钥落位 | `secrets-vault/jmail/minisign/minisign.key`（口令加密 + `icacls /inheritance:r /grant 当前用户:F` 收紧） |
| 口令文件 | `secrets-vault/jmail/minisign/MINISIGN_PASSWORD`（同 ACL；内容永不回显/入报告/入池） |
| 公钥 | `minisign.pub` base64 行已编入 `verify.rs PRIMARY_PUB_B64`；文件 SHA-256 指纹 `8c088f77…53bac6` 编入 `PRIMARY_PUB_SHA256` |
| CLI 签/验冒烟 | push-release.ps1 L88/L106 精确复刻：签 exit 0 → 正确 canonical 验签 PASS → 篡改一字节 FAIL ✓ |
| 双钥口径 | PRIMARY=新钥，PREV=空串（轮换时填旧钥即兼容，任一通过即 PASS——四项目统一「首版即双钥」） |

## 4. 测试矩阵结果（cargo test 47/47 全绿；W42 新增 27 项）

| # | 矩阵项 | 测试 | 结果 |
|---|---|---|---|
| ① | 正确签名 PASS | `w42_sig_valid_manifest_passes`（fixture 钥注入同构验证） | PASS |
| ② | 篡改 url → FAIL | `w42_sig_tampered_url_fails` | PASS |
| ② | 篡改 sha256 → FAIL | `w42_sig_tampered_sha_fails` | PASS |
| ② | 篡改 version（尾随换行=不同字节串）→ FAIL | `w42_sig_tampered_version_fails` | PASS |
| ③ | 空签名 FAIL（fail-closed + 手动下载提示） | `w42_sig_empty_fails_closed_with_manual_hint` | PASS |
| ④ | 第三方钥签名 FAIL | `w42_sig_third_party_key_fails` | PASS |
| ⑤ | prev 钥通过（轮换双槽注入） | `w42_sig_prev_slot_rotation_passes` | PASS |
| ⑥ | 1.1.10 > 1.1.9（字符串序病灶回归锁定） | `w42_semver_1_1_10_gt_1_1_9` | PASS |
| ⑥ | 1.2 > 1.1.9 | `w42_semver_1_2_gt_1_1_9` | PASS |
| ⑥ | 前导 v 容忍（v/V/等值/缺段补 0/非数字截断/多位段/防降级） | `w42_semver_*` 六项 | PASS |
| ⑦ | min_version 判定（低于触发/等于不触发/空线不触发/1.1.9 vs 1.1.10 语义线） | `w42_min_version_*` 三项 | PASS |
| — | canonical 形状锁定（4 字段 3 分隔无尾换行） | `w42_canonical_shape_locked` | PASS |
| — | sha256 小写 hex + 文件摘要 | `w42_sha256_*` 两项 | PASS |
| — | Authenticode 宽序（未签名本体不误杀 + STRICT 开关锁定） | `w42_authenticode_wide_order_unsigned_skip` | PASS |
| — | URL/文件名白名单（https/白名单域/仿冒域/穿越/反斜杠） | `w42_url_whitelist`、`w42_download_name_whitelist` | PASS |
| — | manifest 宽容解析（全字段/notes 对象形态/v 前缀/缺 version 拒绝非 JSON 拒绝） | `w42_manifest_*` 五项 | PASS |
| — | fixture 清单↔预签 canonical 全链一致性 | `w42_manifest_fixture_matches_signed_canonical` | PASS |
| — | 下载 URL 解析/.part 形态/仅 https | `w42_parse_https_url`、`w42_part_path_shape`、`w42_download_rejects_non_200_fast` | PASS |
| — | 日志追加/轮转/ISO8601 形态 | `w42_log_*` 两项 | PASS |
| — | swap 路径计划/defer 脚本纯 ASCII 形态/old 残留清理 | `w42_plan_paths_shape`、`w42_defer_ps1_pure_ascii_and_shape`、`w42_cleanup_stale_is_safe_on_missing` | PASS |

覆盖范围如实声明：**真实升级链 e2e（真签名清单 + 真下载 + 真替换重启）未在本轮执行**（需服务端已上线签名清单与重启窗口），以「单测矩阵 + 预签 fixture 驱动 + CLI 签/验冒烟（生产钥）」替代；下载网络栈与 swap 真机链路属 verify-change 冒烟与后续 W43+ 实测范围。

## 5. 构建验证

| 步骤 | 结果 |
|---|---|
| tsc（`node typescript/bin/tsc`） | 0 错误（`npm run build` 的 exit 1 为 npm wrapper 在本 pwsh 会话的环境问题，语义级 tsc 与 vite 均 green） |
| vite build | ✓ built in 6.68s，dist 12 资产产出（含 i18n 新键 bundle） |
| cargo check --tests | 0 error 0 warning（windows crate WINTRUST_DATA 需 `Win32_Security_Cryptography` feature——实编发现已补） |
| cargo test | **47/47 全绿** |
| tauri build（release） | 见 §5.1 |

### 5.1 tauri build 冒烟

构建路径：`windows/src-tauri`（tauri.conf.json 所在目录；`windows/src` 是前端兄弟目录，tauri-cli 从 src 起找不到 conf——两次试跑实证，正确入口是 src-tauri 或先跑前端门禁再从 src-tauri 构建）。前端两步门禁（tsc→vite build）已先行独立通过，dist 产物就位（`beforeBuildCommand` 空 = W35 口径：前端门禁在 tauri build 前独立执行）。

- **tauri build release：BUILD SUCCESSFUL（10m44s）**，产物 `windows/src-tauri/target/release/Jmail.exe` · **19.65MB** · SHA256 `9B53EDA8FF91CC792F1AFCC44E5FBBF1CA6F253F647585451CD4CBBFAC645B07`（较 W41 19.52MB +130KB ≈ updater 六模块 + minisign-verify + TLS 流式栈增量，25MB 门禁内）；编译期 4 个 dead-code 级 warning（SwapPaths.current_exe 字段语义保留 / sha256_hex 仅测试消费，非错误）
- **启动冒烟 PASS**：exe 启动 → 6s 进程存活（内存 62.4MB，≤250MB 门禁内）→ 单实例正常 → 干净关闭
- 覆盖范围如实声明：设置页升级区块的**视觉渲染**未在本轮可视验证（本机远程会话无 GUI 视窗），以 tsc 类型对齐 + vite build + 事件 payload 类型（camelCase 与 Rust serde rename_all 对齐）+ 启动存活作为覆盖证据；升级区块完整交互（真签名清单→下载→替换）待 W43+ 服务端签名清单上线后 e2e。

## 6. simplify-review 结论

深度限制声明：本会话 subagent 派发深度余量为 0，三视角评审由执行代理在本会话内逐视角完成（复用/质量/效率），非子代理并行形态。

图谱对账：trail grep `check_update` 影响面 3 处（commands.rs 定义/main.rs 注册/client.ts 消费）与改动面完全吻合，无未知消费者；`perform_update`/`performUpdate` 全链（commands.rs 定义 → invoke_handler → client.ts → SettingsView → 按钮 onClick）图谱闭环确认。🌱 本轮 trail 查询累计节省 ~114,288 tokens。

| 视角 | 发现 | 处置 |
|---|---|---|
| 复用 | download.rs URL 解析与 core jmail-protocol https_get 同族 | 保留（core 禁写、门面无流式接口、注释已注明复用 TLS 底座） |
| 复用 | utc_iso8601/sha256_file 未复用 core 现成实现 | 保留（core 对应实现非 pub 或专用形态；不为 15 行手写引入 chrono） |
| 质量 | **CHECK_FORCED 常量被误用于「清单拉取失败」（stringly-typed 语义错位）** | **已修复**：新增 CHECK_FAILED 常量，CHECK_FORCED 归位为 min_version 强更线触发日志 |
| 质量 | **forced 版本若曾被「忽略此版本」记忆吞掉则强更动线消失** | **已修复**：checkUpdate 中 forced 无视 ignored 记忆（04 §6.2-2 升级动线不可关闭） |
| 质量 | mod.rs 死函数 current_version()/下载段占位变量 | 已在落地过程中清理（check() 改 current 注入参数） |
| 效率 | verify_manifest_signature 每次重解码内置公钥 | 误报（单次 base64 解码 <1µs，升级动线低频，无需缓存） |
| 效率 | swap 重试 6×400ms 串行 | 设计如此（杀软扫描期占用等待，EasySSH/EasyRDP 成熟口径） |
| 复验 | 修复后 cargo test **47/47** + tsc 0 错误 | 通过 |

## 6.1 verify-change 端到端结论（运行时证据清单）

| 行为断言 | 结果 | 运行时证据 |
|---|---|---|
| ① 清单签名/篡改/轮换矩阵按预期分诊 | **通过** | cargo test 47/47（真 ED prehashed 签名 fixture 驱动，非桩）+ minisign 0.11 CLI 生产钥签/验冒烟（签 exit 0→PASS→篡改一字节 FAIL） |
| ② 语义版本比较修复 1.1.10<1.1.9 并防降级 | **通过** | cargo test w42_semver_* 七项（真断言运行） |
| ③ release 产物可启动且资源占用正常 | **通过** | tauri build SUCCESSFUL（10m44s，19.65MB SHA256 9B53EDA8…45B07）+ 启动冒烟：6s 进程存活 62.4MB/单实例/干净关闭 |
| ④ 前端升级动线类型与构建正确 | **通过** | tsc 0 错误 + vite build 绿（dist 12 资产） |
| ⑤ 升级区块视觉渲染与完整交互（点按钮→进度→替换重启） | **未测（如实声明）** | 需真签名清单 + GUI 视窗 + 重启窗口；依赖服务端首签上线（W43+ e2e 挂账，报告 §7-5） |
| ⑥ 本地 http 模拟清单驱动 perform_update | **未测** | core https_get 仅支持 https（D-17 webpki-roots 强校验设计使然）；本地自签 https 服务超出本轮最小验证收益，④的 tsc/vite 与①②的矩阵已覆盖逻辑面 |

## 7. 遗留与接续点（人工接线清单）

1. **GitHub Secrets 人工录入**（repo: EasySSHCN/Jmail，仅 release environment 可读）：
   - `MINISIGN_SECRET_KEY` ← `secrets-vault\jmail\minisign\minisign.key` 文件全文
   - `MINISIGN_PASSWORD` ← `secrets-vault\jmail\minisign\MINISIGN_PASSWORD` 文件内容（trim 后单行）
   - 录入后删除剪贴板/临时载体；Secrets 轮换走 EasySSH masterPrev 同思路（DEPLOY-UPDATE §3.2-4）
2. **release.yml 接线点**（.github/workflows/release.yml 属本轮禁写区，人工三步）：
   - ① runner 安装 **minisign 0.11**（锁定 `jedisct1/minisign releases/0.11` 的 win64 资产；2.x SLH-DSA 陷阱见 DEPLOY-UPDATE §7.3）
   - ② 签名步骤注入两个 Secrets 环境变量后调用 `scripts/push-release.ps1`（现有 L88/L106 逻辑零改动即可消费）
   - ③ CI 首跑加「签→验回环」冒烟门禁（签 canonical→minisign -V 验→篡改字节必须 FAIL），防 runner 误装 2.x 回归
3. **首次签名清单流程**（下一个版本发布时）：CI 构建产物 → `push-release.ps1 -ArtifactDir <产物目录>`（读 tauri.conf 版本 → 算 sha256 → 生成 canonical → minisign 签名 → 落 website/update/latest.json + 包目录）→ 部署四步（DEPLOY-UPDATE §2）→ 线上门禁 curl version/sha/签名三线一致。**上一版客户端（无验签逻辑的 v0.4.0 及更早）不受签名清单影响**（它们只读 version/url/sha256 字段），新客户端从带验签的下一版起全链生效。
4. **Authenticode 强制切换时点**：EV 证书（手工清单 B5）签出首个签名包后，`verify.rs::AUTHENTICODE_STRICT` 置 `true` + 跑一遍 cargo test（w42_authenticode 测试将自然翻转预期）→ ADR 登记切换原因 → 发布。切换前无签名包一律宽序放行并记日志。
5. **真实升级链 e2e**（W43+）：待服务端上线首个签名清单后，用 Jmail 旧版实测「检查→升级→`--upgraded` 回执→old 清理」全链 + 回滚演练（04 §10.3 A3 门禁）。
6. **本轮 CLI 工具落位**（供复现）：minisign 0.11 `<BUILD_ROOT>\tools\minisign-ed25519\`；便携 perl 5.32（openssl vendored 编译依赖，`<BUILD_ROOT>\tools\perl\perl\bin` 需在 PATH——历史构建会话已装但未入 PATH，本次实证补链）。

## 8. 偏离与 ADR 建议

- **无选型偏离**：六模块实现与 D-08/04 §6/09 §4.1/DEPLOY-UPDATE 契约逐条一致（canonical 串、三重校验顺序、rename-swap、jmail.old.exe 回滚、min_version 强更线、零设备标识）。
- **Authenticode 宽序 = 过渡态非偏离**：04 §6.2-6 的第③重校验在 EV 证书缺位期按 updater-research.md §5-7「feature-flag 降级」口径执行（无签名跳过+记日志、有签必验），切换路径与理由已固化 DEPLOY-UPDATE §7.2；建议随首个 EV 签名包发布一并入 ADR（v0.2d 候选：Authenticode 宽序→强制的时序决策）。
- **download.rs 流式下载在壳侧实现**而非 core 门面扩展：因本轮 core/** 禁写；TLS 底座严格复用 jmail-crypto（D-17 同源，零新 HTTP 依赖栈）。若后续波次希望统一 HTTP 面（如断点续传 Range），建议以「core 门面新增流式接口」立项（小改，无选型冲突）。
- **测试密钥对随仓提交**：任务书明示「测试密钥对也提交在 fixtures 内供复签」；三把测试钥均 -W 无密码 + 文件名/comment 标注 test-only，与生产密钥（口令保护、secrets-vault、ACL）物理隔离，无外泄面。

## 9. 变更文件总账

新增：`src-tauri/src/updater/`（6 文件）+ `tests/fixtures/`（11 文件：10 密钥/签名 fixture + test-manifest.json）+ 本报告。
修改：`Cargo.toml`（依赖）· `commands.rs`（check_update 改造 + perform_update）· `main.rs`（mod/注册/--upgraded）· `client.ts` · `SettingsView.tsx` · `i18n.ts` · `DEPLOY-UPDATE.md`（§7 补记）· `AGENTS.md`（§2/§6/§7 三处）。
未动：reqpool/（只读红线）· core/** · website/**（除 DEPLOY-UPDATE.md）· .github/** · scripts/**（push-release.ps1 对齐基准零改动）· tauri.conf.json 版本号（未 bump）。全程零 git commit/push。
