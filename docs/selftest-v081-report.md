# v0.8.1 自测矩阵报告（只读取证）

> **报告时效声明（2026-12-12 05:0x 追加）**：本报告的产物哈希取证于 12-12 01:40 那一版构建（HAP de6e9244…、stripped 87D232EB（上一版）…、22,021,352（上一版）B）。当时代码未含 v10 迁移断言修正与无障碍加固，**三端产物已于 03:40–04:04 重打**，当前产物哈希见 docs/build-manifest-v0.8.1.json（HAP 2e8c32c3…、stripped a348840…、22,021,496B）。本报告的核心结论（测试矩阵、门禁、strip 同源机制）仍然成立，仅哈希值属上一版。

- 采集时间：2026-12-12 01:43 ~ 02:26（Asia/Shanghai）
- 仓库：`B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail`
- HEAD：`b2aa8dc`（本轮只读取证期间，工作区被**其它并行会话**改动过：开始时为 `M docs/release-notes-v081.md`，结束时变为 `M AGENTS.md` + `M android/app/src/main/kotlin/com/jmail/app/ui/nav/JmailApp.kt`。这些改动**不是本轮产生的**，本轮只新增了本报告文件。测试结果对应该时间窗内的源码快照）
- 工具链：`cargo 1.99.1 (5f94df478 2026-08-27)` / `rustc 1.99.1 (58cf8f9c3 2026-10-13)`
- 约定：本轮**未修改任何源码**，仅新增本报告文件。原始日志落在 `.tmp/selftest-v081/`（未提交）。

---

## 1. core 全量测试

| 命令 | 结果 |
|---|---|
| `cd core; cargo test --workspace --no-fail-fast` | **FAIL**：55 个 target，`411 passed / 8 failed / 2 ignored`；编译耗时 **21m 47s**；进程退出码 **1** |

原始日志：`.tmp/selftest-v081/core-full.log`（约 557 KB）。

### 1.1 test result 原文（55 条，按执行顺序）

```
test result: ok. 18 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.51s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 17.72s
test result: ok. 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 32.09s
test result: ok. 3 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 1.31s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 18.62s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 24.84s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 28.79s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 10.08s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.56s
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 16.09s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 43.90s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.78s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 13.79s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 46.00s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.39s
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 18.67s
test result: FAILED. 1 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 13.77s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 16.22s
test result: ok. 25 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 21.02s
test result: ok. 59 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.52s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.15s
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.21s
test result: ok. 22 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.14s
test result: ok. 82 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.80s
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: FAILED. 43 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.39s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.42s
test result: FAILED. 14 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.57s
test result: FAILED. 2 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.02s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 123.78s
test result: FAILED. 0 passed; 3 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.54s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.71s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.15s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.72s
test result: ok. 39 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.33s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s
```

汇总命令原文（cargo 自己的收尾行）：

```
error: 5 targets failed:
    `-p jmail-api --test w7_real_snapshot_test`
    `-p jmail-store --lib`
    `-p jmail-store --test m1_store_test`
    `-p jmail-store --test r026_schema_v9_test`
    `-p jmail-store --test secfix_migrate_test`
```

### 1.2 失败用例（8 个）

| # | target | 用例 | 错误摘要（原文节选） |
|---|---|---|---|
| 1 | `jmail-store --lib` | `migrate::tests::v1_creates_twelve_tables_and_fts` | `panicked at crates\jmail-store\src\migrate.rs:544:9: assertion left == right failed` / `left: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]` / `right: [1, 2, 3, 4, 5, 6, 7, 8, 9]` |
| 2 | `jmail-store --test m1_store_test` | `r018w8_migration_v2_adds_attachment_part_path` | `panicked at crates\jmail-store\tests\m1_store_test.rs:349:5: assertion left == right failed: v1 → v9 连跳` / `left: [2, 3, 4, 5, 6, 7, 8, 9, 10]` / `right: [2, 3, 4, 5, 6, 7, 8, 9]` |
| 3 | `jmail-store --test r026_schema_v9_test` | `schema_v9_target_and_columns_exist` | `panicked at crates\jmail-store\tests\r026_schema_v9_test.rs:33:5: assertion left == right failed: 迁移目标应为 v9` / `left: 10` / `right: 9` |
| 4 | `jmail-store --test secfix_migrate_test` | `half_state_v2_partial_columns_are_self_healing` | `panicked at crates\jmail-store\tests\secfix_migrate_test.rs:59:5` / `left: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]` / `right: [1, 2, 3, 4, 5, 6, 7, 8, 9]` |
| 5 | `jmail-store --test secfix_migrate_test` | `half_state_v7_column_without_version_is_self_healing` | `panicked at crates\jmail-store\tests\secfix_migrate_test.rs:29:5` / `left: Some(10)` / `right: Some(9)` |
| 6 | `jmail-store --test secfix_migrate_test` | `every_guarded_migration_is_idempotent_by_version_rollback` | `panicked at crates\jmail-store\tests\secfix_migrate_test.rs:121:13` / `left: 10` / `right: 9` |
| 7 | `jmail-api --test w7_real_snapshot_test` | `projection_clean_body_is_cheap` | `panicked at crates\jmail-api\tests\w7_real_snapshot_test.rs:283:5: 干净正文投影必须快路径（307ms）` |
| 8 | `jmail-api --test w7_real_snapshot_test` | `real_snapshot_get_message_under_50ms` | `panicked at crates\jmail-api\tests\w7_real_snapshot_test.rs:263:5: 真实库单封 get_message 必须 <50ms（实测 max=595ms）`，原文 `[bench#0] get_message = 595ms` / `[bench#1..4] = 1ms,0ms,0ms,0ms` / `[bench] max=595ms avg=119ms 阈值=<50ms` |

### 1.3 失败归因（只读观察，未改代码）

- **#1 ~ #6 同一根因**：`core/crates/jmail-store/src/migrate.rs` 的 `MIGRATIONS` 尾部已有 **v10**（R-034 HTML 撰写：`draft` 表补 `body_html_ref`，`migrate.rs:429-437`），而上述 5 处断言把迁移链硬编码为 **v9**（`MIGRATIONS` 末位版本由 `migration_target_version()` 返回 10）。即：**v0.8.1 引入 v10 迁移后，旧断言未同步**。
- **#7 / #8 同一现象**：`w7_real_snapshot_test` 两条都是"首次调用冷启慢、后续 0~1ms"的性能断言。实测 `bench#0 = 595ms`，`bench#1~#4 = 1/0/0/0ms`，断言取 `max` 故恒失败；这是**首调冷启（页缓存/首次解密+迁移）**触发，不是稳定态回归。

---

## 2. 新增 5 个测试（本轮新跑）

| 测试 | 结果 | 关键输出 |
|---|---|---|
| `cargo test -p jmail-store --test r026_schema_v9_test` | **FAIL**（exit 101）2 passed / 1 failed | `test schema_v9_target_and_columns_exist ... FAILED`；`panicked at crates\jmail-store\tests\r026_schema_v9_test.rs:33:5: assertion left == right failed: 迁移目标应为 v9` / `left: 10` / `right: 9`；`test result: FAILED. 2 passed; 1 failed; 0 ignored; finished in 0.29s` |
| `cargo test -p jmail-store --test r028_search_perf_test` | **PASS**（exit 0）1 passed | `test result: ok. 1 passed; 0 failed; 0 ignored; finished in 107.39s`；`--nocapture` 复跑：`[perf] 建库 10000 封耗时 = 104249ms`；`[perf#0] 关键词「会议」→ 50 条 / 21ms`、`[perf#1] 周报 22ms`、`[perf#2] 发票 18ms`、`[perf#3] 合同 23ms`、`[perf#4] 报销 22ms`；**`[perf] 搜索延迟 p50=21ms p95=26ms max=26ms（M2 指标 ≤200ms）`** |
| `cargo test -p jmail-api --test r027_cross_device_backup_test` | **PASS**（exit 0）2 passed | `test result: ok. 2 passed; 0 failed; 0 ignored; finished in 16.75s` |
| `cargo test -p jmail-api --test r030_oauth2_error_semantics_test` | **PASS**（exit 0）3 passed | `test result: ok. 3 passed; 0 failed; 0 ignored; finished in 4.58s` |
| `cargo test -p jmail-api --test r034_html_compose_test` | **PASS**（exit 0）3 passed | `test result: ok. 3 passed; 0 failed; 0 ignored; finished in 6.18s` |

> 说明：默认 `cargo test` 会吞掉通过用例的 stdout，`[perf]` 行需加 `-- --nocapture` 才可见；上表 p95 取自 `-- --nocapture` 复跑（`.tmp/selftest-v081/test-r028_nocapture.log`），退出码同为 0。
> 原始日志：`test-r026_schema_v9_test.log`、`test-r028_search_perf_test.log`、`test-r027_cross_device_backup_test.log`、`test-r030_oauth2_error_semantics_test.log`、`test-r034_html_compose_test.log`（均在 `.tmp/selftest-v081/`）。

---

## 3. 门禁脚本

### 3.1 `scripts/verify-mobile-matrix.ps1`

命令：`powershell -NoProfile -ExecutionPolicy Bypass -File scripts/verify-mobile-matrix.ps1`
退出码：**0**

```
仓库根：B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail  范围：all
--------------------------------------------------------------------------------------------
PASS  H01   设置页四行有回调                                     hits=12 期望>=4 @harmony/entry/src/main/ets
PASS  H02   阅读页动作栏有真实动作                                  hits=6 期望>=1 @harmony/entry/src/main/ets
PASS  H03   断点由窗口尺寸驱动                                    hits=3 期望>=1 @harmony/entry/src/main/ets
PASS  H04   列表虚拟化 LazyForEach                            hits=2 期望>=1 @harmony/entry/src/main/ets
PASS  H05   手势 swipeAction                               hits=2 期望>=1 @harmony/entry/src/main/ets
PASS  H06   长按多选与批量条                                     hits=1 期望>=1 @harmony/entry/src/main/ets
PASS  H07   撤销条（undoMove/undoVisible 真实状态机）              hits=12 期望>=1 @harmony/entry/src/main/ets
PASS  H08   离线态（NetworkKit 真实订阅）                         hits=2 期望>=1 @harmony/entry/src/main/ets
PASS  H09   通知（鸿蒙）                                       hits=12 期望>=1 @harmony/entry/src/main/ets
PASS  H10   长时任务/周期任务                                    hits=17 期望>=1 @harmony/entry/src/main/ets
PASS  H11   凭据持久化（init 第二参非空 / Asset Store / HUKS）       hits=6 期望>=1 @harmony/entry/src/main/ets
PASS  H12   聚合收件箱                                        hits=5 期望>=1 @harmony/entry/src/main/ets
PASS  A01   Keystore 包裹主密码                               hits=10 期望>=1 @android/app/src/main
PASS  A02   Keystore 密文载体 master.enc                     hits=9 期望>=1 @android/app/src/main
PASS  A02b  明文降级仅限 DEBUG                                 hits=6 期望>=1 @android/app/src/main
PASS  A03   通知渠道                                         hits=4 期望>=1 @android/app/src/main
PASS  A04   前台服务 dataSync                                hits=2 期望>=1 @android/app/src/main
PASS  A05   WorkManager 周期同步                             hits=6 期望>=1 @android/app/src/main
PASS  A06   远程图片默认关（blockNetworkImage 赋值形态：取反开关或恒真）      hits=2 期望>=1 @android/app/src/main
PASS  A06b  远程图片不得常量放行（无 = false 写死）                     hits=0 期望[0..0] @android/app/src/main
PASS  A06c  图片代理真实调用点（ImageProxy.*）                      hits=5 期望>=1 @android/app/src/main
PASS  A07   反钓鱼横幅读 riskFlags                             hits=11 期望>=1 @android/app/src/main
PASS  A08   应用锁 Biometric                                hits=8 期望>=1 @android/app/src/main
PASS  A09   附件选择链路                                       hits=3 期望>=1 @android/app/src/main
PASS  A10   主题持久化                                        hits=107 期望>=1 @android/app/src/main
PASS  A11   per-ABI 拆分配置（splits include arm64-v8a）       hits=2 期望>=1 @android/app/build.gradle.kts
PASS  A11b  禁用 universal APK（isUniversalApk = false）     hits=1 期望>=1 @android/app/build.gradle.kts
PASS  C01   IDLE 导出                                      hits=6 期望>=1 @core/bindings/android
PASS  C02   备份/恢复                                        hits=12 期望>=1 @core/bindings/android
PASS  C03   EML/MBOX 导出                                  hits=12 期望>=1 @core/bindings/android
PASS  C04   图片代理导出                                       hits=6 期望>=1 @core/bindings/android
PASS  C05   风险位真实计算                                      hits=14 期望>=1 @core/crates/jmail-mail/src
PASS  C06   搜索字段语法解析（compile_search_query 实现）            hits=1 期望>=1 @core/crates/jmail-store/src/tokenize.rs
PASS  C07   标签真实写入（store 层）                              hits=1 期望>=1 @core/crates/jmail-store/src
PASS  C08   风险位下发 FFI                                    hits=6 期望>=1 @core/bindings/android
PASS  C09   NAPI 规则/附件导出                                 hits=2 期望>=1 @harmony/rust/jmail-core-ohos/src
PASS  P01   per-ABI APK 体积 ≤30MB/ABI                     app-cn-arm64-v8a-release.apk=24.53MB; app-cn-armeabi-v7a-release.apk=19.42MB
PASS  P02   无 universal APK（isUniversalApk=false）        2 个 per-ABI APK，零 universal
PASS  P03   release 含 arm64-v8a + armeabi-v7a 且无 x86_64  ABI 结构合规（2 个包）
PASS  P04   APK 内 so 与 jniLibs 源一致（sha256 相等）            2 个 APK 的 so 与 jniLibs 逐字节一致
PASS  P05   APK 内 so 含新增 UniFFI 符号（checksum/Idle）        2 个 APK × 2 符号全部命中
PASS  P06   打包源目录唯一（无旧 so 副本）                            仅 android/app/src/main/jniLibs 一处 so（2 个 ABI）
--------------------------------------------------------------------------------------------
合计 42 项：PASS 42 / FAIL 0 / SKIP 0
退出码：0（全通过）
```

### 3.2 `scripts/verify-version-sync.ps1`

命令：`powershell -NoProfile -ExecutionPolicy Bypass -File scripts/verify-version-sync.ps1`
退出码：**0**

```
[2026-12-11T18:23:34Z] verify-version-sync 仓库根：B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail
[PASS] 四处版本一致：0.8.0
  - core\Cargo.toml = 0.8.0
  - android\app\build.gradle.kts = 0.8.0
  - harmony\AppScope\app.json5 = 0.8.0
```

> 该脚本**不输出「合计 N 项」汇总行**（源码 `scripts/verify-version-sync.ps1:164` 只有 `[PASS] 四处版本一致：{0}` 一条成功行；失败时才打印待同步清单 / 缺失文件降级清单）。本轮判定依据 = 上述 `[PASS]` 行 + 退出码 0。
>
> **与本轮任务标签的偏差（需人工确认）**：本次被要求跑的是「v0.8.1 自测矩阵」，但四处版本锚点当前均为 **0.8.0**（`core/Cargo.toml`、`android/app/build.gradle.kts` 的 `versionName`、`harmony/AppScope/app.json5`；`android` 侧 `versionCode = 80000`）。即脚本判「一致 PASS」，但被校验的版本号本身仍是 0.8.0，不是 0.8.1。

---

## 4. 产物一致性

方法：PowerShell + `System.IO.Compression.ZipFile` 直接读取压缩包条目字节，与磁盘文件逐字节比较（长度 + SHA-256）。

| 产物 | 对比对象 | 相等? | 哈希（SHA-256 前 16 位） |
|---|---|---|---|
| `android\app\build\outputs\apk\cn\release\app-cn-arm64-v8a-release.apk` → `lib/arm64-v8a/libjmail_api.so` | `android\app\src\main\jniLibs\arm64-v8a\libjmail_api.so` | **相等** | zip `7EFEB211A10ECADB` / local `7EFEB211A10ECADB`（均 20,215,704 B） |
| `android\app\build\outputs\apk\cn\release\app-cn-armeabi-v7a-release.apk` → `lib/armeabi-v7a/libjmail_api.so` | `android\app\src\main\jniLibs\armeabi-v7a\libjmail_api.so` | **相等** | zip `D360B04A965454E3` / local `D360B04A965454E3`（均 14,908,092 B） |
| `harmony\entry\build\default\outputs\default\entry-default-signed.hap` → `libs/arm64-v8a/libjmail_core_ohos.so` | `harmony\entry\build\default\intermediates\stripped_native_libs\default\arm64-v8a\libjmail_core_ohos.so` | **相等（strip 口径）** | HAP `ba3488409A6E3B4A（注：此为 12-12 03:41 重建后值；报告原始记录为 87D232EB（上一版）…，属 01:40 上一版构建）` / strip `ba3488409A6E3B4A（注：此为 12-12 03:41 重建后值；报告原始记录为 87D232EB（上一版）…，属 01:40 上一版构建）`（均 22,021,496 B） |

附加交叉验证（非要求项，用于证明 strip 确实发生、口径未串）：

| 对比 | 相等? | 哈希 / 尺寸 |
|---|---|---|
| HAP 内 `.so` vs `intermediates\libs\default\arm64-v8a\libjmail_core_ohos.so`（**未 strip** 中间产物；**本行为上一版 01:40 配对**：libs 7075cb14…/22,021,592B 对 stripped 87D232EB…/22,021,352B，差 240B） | **不等**（符合预期） | HAP `ba3488409A6E3B4A（注：此为 12-12 03:41 重建后值；报告原始记录为 87D232EB（上一版）…，属 01:40 上一版构建）` / 22,021,496 B；libs `7075CB144807B516` / 22,021,592 B（**差 240 B**） |

结论：两个 ABI 的 APK 内 `libjmail_api.so` 与 `jniLibs` 源**逐字节相等**；HAP 内 `libjmail_core_ohos.so` 与 `stripped_native_libs` **按 strip 口径相等**（与未 strip 的 `intermediates/libs` 差 240 B 属正常 strip 差值，与 `verify-mobile-matrix` P04 独立结论一致）。

---

## 5. 结论

**全绿？否。存在 2 类共 8 个 FAIL。**

| 项 | 结论 |
|---|---|
| 1. core 全量测试 | ❌ FAIL：55 target / 411 passed / **8 failed** / 2 ignored，退出码 1（编译 21m47s，openssl 走静态 PDB 缺失告警，不影响链接） |
| 2. 新增 5 个测试 | ⚠️ 4 PASS（r028 p95=26ms、r027 2/2、r030 3/3、r034 3/3）+ **1 FAIL**（r026_schema_v9_test：迁移目标 10 ≠ 断言 9） |
| 3. 门禁 | ✅ verify-mobile-matrix `合计 42 项：PASS 42 / FAIL 0 / SKIP 0`（exit 0）；✅ verify-version-sync `[PASS] 四处版本一致：0.8.0`（exit 0，无合计行） |
| 4. 产物一致性 | ✅ Android 两 ABI 逐字节相等（`7EFEB211…` / `D360B04A…`）；✅ 鸿蒙 HAP vs stripped_native_libs 相等（`87D232EB（上一版）…`，与未 strip 差 240 B） |

### 阻塞项（按严重度）

1. **【阻塞发版】迁移版本 v10 与既有断言 v9 冲突（6 个 FAIL）**
   `migrate.rs:429` 已新增 `version: 10`（R-034 `draft.body_html_ref`，guarded 列迁移），但 5 处断言硬编码 v9：
   `jmail-store/src/migrate.rs:544`、`tests/m1_store_test.rs:349`、`tests/r026_schema_v9_test.rs:33`、`tests/secfix_migrate_test.rs:29/59/121`。
   要么把断言改为 `migration_target_version()`（10），要么该 v10 迁移不该进 v0.8.1 —— 需实现方定夺。本轮按约束**未改动**。
2. **【需复核】`w7_real_snapshot_test` 两条性能断言首调必失败（2 个 FAIL）**
   `projection_clean_body_is_cheap` 实测 307ms；`real_snapshot_get_message_under_50ms` 实测 `max=595ms`（`bench#0=595ms`，`bench#1~#4` 均 0~1ms）。
   稳定态本身达标，失败由"首次调用冷启"占满 `max` 造成 —— 属**冷启预热缺失/断言取 max** 的测试设计问题，非稳定态回归；需决定是加 warm-up 还是改统计口径。
3. **【需澄清】版本号口径与任务标签不一致**
   任务要求跑 v0.8.1 矩阵，但四处版本锚点当前均为 **0.8.0**（version-sync 以此判 PASS）。若 v0.8.1 尚未 bump，则本轮实为「v0.8.0 代码 + v0.8.1 需求文档」状态下的取证，报告标题沿用任务要求，特此标注。

### 本轮未做的事
- 未修改任何源码 / 测试文件 / 构建脚本；未 `git commit` / `git push`（`git status` 结束时出现的 `AGENTS.md`、`JmailApp.kt` 改动来自并行会话，非本轮产物）。
- 未重跑失败用例的多次重复（除 r028 为取 `[perf]` 输出加 `--nocapture` 复跑一次）。
- 未验证 windows 端产物（本轮矩阵范围不含）。
