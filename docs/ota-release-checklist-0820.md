# Jmail 0.8.20 OTA 评审结论与前置清单

> 来源：`<内部记录>` 2026-12-19 21:26（ota-precheck 结论）/ 21:27（项目协调 OTA 评审结论）；`docs/ota-plan-xdownload-jmail-20261219.md` §2。
> 性质：文档落档（不改代码、不动发布树、不 commit）。记录人：ota-ruling-docs 子代理。
> 口径更新（2026-12-20，M3b 后）：评审结论②中「阶段 A 只检查 + 提示 + openLink、不做应用内下载」为 2026-12-19 原评审结论；同日 M3b 已按 项目负责人 要求扩展为「检查签名清单 → 验签/版本比较 → 提示 → 应用内下载（request.agent）→ 校验（size/SHA-256/HAP module）→ DocumentViewPicker 保存 → viewData best-effort/系统文件管理引导」。仍不做应用内直接安装；`updateManager` 未启用。

## 一、项目协调 OTA 4 项评审结论（2026-12-19 21:27）

| # | 评审结论项 | 内容 |
|---|---|---|
| ① | **切换 release keystore** | **0.8.20 起**切 release keystore（期望证书 SHA-256 `613272222baff00b5d555240d8fd9a2fe8ba71bb1d32052e961497c9024a7be0`，alias `jmail_release`）；**缺 jks / 签名失败硬失败，不得回退 debug**。 |
| ② | **Harmony 阶段 A（原评审结论）+ M3b 扩展** | 原评审结论：检查签名清单 → 版本比较/验签 → 提示 → `openLink` 官网，不做应用内 HAP 下载/导出/安装；**2026-12-20 M3b 已扩展**为：检查/验签 → 提示 → 应用内下载（`request.agent`）→ 校验（size/SHA-256/HAP module）→ `DocumentViewPicker` 保存 → `viewData` best-effort/系统文件管理引导；**仍不做应用内直接安装**；`updateManager` 预留，待上架后接入。 |
| ③ | **签名钥沿用现有** | 沿用现有 minisign raw Ed25519（**不新建钥**）：`.sig` = **64 字节 raw Ed25519**（对 `manifest.json` 精确 HTTP 响应字节签名）；公钥 32 字节 raw hex = `dff324bb833ef04f2d015bc9bdf2631d3ddeaef3b038ca537e27cf08bfc48a87`；清单 schema 写 `mobile` / `purpose` 域，防止与 Windows `latest.json` 混用。 |
| ④ | **keystore 离线备份/口令托管** | 待 项目负责人 确认：keystore 离线备份与口令由 **项目负责人** 保管；项目出**需求清单**转 项目负责人，**不接触口令、不入库**；口令严禁落文档/消息/仓库。 |

## 二、配套评审结论与工时

- **0.8.19 及更早 debug 用户**：一次性**导出/备份数据 → 卸载重装**（清数据）；因签名证书变更，无法覆盖安装。
- **M2 OTA 回归基线**：改为 **0.8.20 release → 0.8.21 候选**；**不得用 0.8.19 已安装包（debug 签名）当 release OTA 基线**。
- **0.8.20 开工顺序**：开工时拿不到 jks 先做其余；**发布前必须拿到**。
- **工时**：**10–13 人日**接受（M3 只做检查+提示+官网浏览器下载可精简为 **9–12 人日**）。
- **发布硬序**（同步写入 `docs/08-engineering-release.md §7.3.2` 与 `AGENTS.md` 发布闸门节）：先实测全部产物 URL 200 + 远端 sha256 与本地/清单一致，之后才切清单（`latest.json` / `latest-harmony.json` / mobile manifest）。

## 三、Harmony 阶段 A 范围（原评审结论② + M3b 扩展）

1. 应用内检查**已签名**的移动清单 → 版本比较 / 验签（raw Ed25519，fail-closed）。
2. 有更新时展示版本与说明。
3. 用户确认后：**应用内下载 HAP**（`request.agent`，进度/暂停/恢复/取消/重试/Range 分片）→ **校验** size / SHA-256 / HAP `module.json`（bundleName/version/versionCode/buildMode=release/debug=false，失败 fail-closed）→ 校验通过后经 `DocumentViewPicker.save` 保存到用户目录 → `viewData` best-effort 打开 + 系统文件管理/系统确认引导。
4. **不做**：应用内直接安装、静默安装、保证调起系统安装器成功；普通应用不能代码安装 HAP。当前 HAP 为 **debug profile**（仅登记调试设备 UDID），普通设备安装受限；AppGallery 上架延后，In-house/上架另裁。
5. **预留**：`updateManager`（AppGallery Kit）待 AGC release 签名/上架后接入；阶段 B 范围另定。

## 四、移动清单与签名规格（评审结论③展开）

- **签名密钥**：沿用现有 minisign raw Ed25519，**不新建钥**。
- **`.sig` 格式**：**64 字节 raw Ed25519 签名**；对 `manifest.json` 的精确响应字节签名（不做 canonical JSON、不做换行/空白归一）。
- **公钥（32 字节 raw hex）**：`dff324bb833ef04f2d015bc9bdf2631d3ddeaef3b038ca537e27cf08bfc48a87`。
- **schema 隔离**：清单必须带 `mobile` 与 `purpose` 域，标明属移动端 OTA 清单，防止与 Windows `latest.json` 混用。
- **验签顺序**：拉取 `manifest.json` + `manifest.json.sig` → raw 公钥验 64 字节签名 → 解析 JSON → 校验平台/appId/ABI/`versionCode` 等 → 任一不满足 fail-closed。
- **生成/发布**：签名与清单生成按现有唯一路径（python `json.dumps` 组装 + 签名自验 + 上传回读复验）；发布顺序服从 §7.3.2 发布硬序。

## 五、keystore 需求清单（给 项目负责人，不含任何口令）

> 以下为**需求/期望值**，文档中不出现、不索取明文口令；口令由 项目负责人 离线保管并直接放置/注入到不入库的本地文件。

| 项 | 需求 |
|---|---|
| **期望路径 1** | `android/keystore/jmail-release.jks`（相对 Jmail 仓库根；`android/.gitignore` 已排除 `keystore/`、`*.jks`，不入库） |
| **期望路径 2** | `android/keystore/keystore.properties`（不入库） |
| **属性文件字段名** | 按 `android/app/build.gradle.kts:12-17` 实际读取方式，`Properties.load` 后经 `getProperty` 读取的键为：`storePassword`、`keyAlias`、`keyPassword`（见同文件 `signingConfigs` 约 L41-49；文件注释亦列三行 `storePassword/keyPassword/keyAlias`）。**字段值不在本文档记录。** |
| **alias** | `jmail_release`（对应 `keyAlias` 键的值） |
| **期望证书 SHA-256** | `613272222baff00b5d555240d8fd9a2fe8ba71bb1d32052e961497c9024a7be0`（构建后须用 `apksigner verify --print-certs` 实测断言一致） |
| **构建注入方式** | Gradle 直接读取 `rootProject.file("keystore/keystore.properties")`（`android/app/build.gradle.kts:12-17`），**无环境变量入口**；`storeFile` 固定指向 `keystore/jmail-release.jks`。 |
| **硬失败要求** | 评审结论①：缺 jks 或签名失败 → **硬失败**，不得回退 debug。当前 `build.gradle.kts` 在 `releaseSigningReady=false` 时会回退 `debug` 签名（约 L57-59），实现批须改为缺 jks/属性缺失/签名失败直接失败；且构建后必须验证 release APK 证书 SHA-256 = 期望值。 |
| **离线备份/口令保管** | 由 **项目负责人** 离线保管（含 jks 与口令）；项目侧只提供本清单，不接触口令。 |
| **红线** | 口令/私钥**严禁**写入文档、消息、仓库、日志或回执。 |

> 当前工作区观察（仅文件名/存在性，未读取口令）：`Jmail/android/keystore/` 下存在 `jmail-release.jks` 与 `keystore.properties`；`android/.gitignore` 已排除 `*.jks`、`keystore/`。0.8.19 构建工作树（`B:\jmail-0817`）曾无 jks 导致静默回退 debug，属需消除的行为。

## 六、0.8.20 前置清单（开工/发布前核对）

- [ ] 项目负责人 确认 keystore 离线备份/口令托管（评审结论④）。
- [ ] `android/keystore/jmail-release.jks` + `keystore.properties` 在构建环境就位（字段：`storePassword` / `keyAlias` / `keyPassword`；alias `jmail_release`）。
- [ ] 实现批把 Android release 构建改为缺 jks/签名失败硬失败（消除 debug 回退）。
- [ ] 构建后 `apksigner verify --print-certs` 断言证书 SHA-256 = `613272222baff00b5d555240d8fd9a2fe8ba71bb1d32052e961497c9024a7be0`。
- [ ] 移动清单 schema 写入 `mobile` / `purpose` 域；`.sig` = 64B raw Ed25519；公钥 hex = `dff324bb833ef04f2d015bc9bdf2631d3ddeaef3b038ca537e27cf08bfc48a87`。
- [x] Harmony 0.8.20 实装以 M3b 扩展口径为准：检查/验签 → 提示 → 应用内下载（request.agent）→ 校验 → DocumentViewPicker 保存 → viewData best-effort/引导；不做应用内直接安装。
- [x] 0.8.19 及更早 debug 用户升级提示已写入官网 0.8.20 发布说明与移动 manifest notes：导出/备份 → 卸载重装（清数据）；Harmony 无 OTA 需官网下载。
- [ ] M2 OTA 回归基线锁定 **0.8.20 release → 0.8.21 候选**。
- [ ] 发布前按 `docs/08-engineering-release.md §7.3.2` 执行发布硬序并逐项回执实测结果。

## 七、引用证据

- `<内部记录>`：2026-12-19 21:26（ota-precheck 结论）、21:27（项目协调 OTA 评审结论）
- `docs/ota-plan-xdownload-jmail-20261219.md` §2（Jmail 移动端 OTA 方案/现状）
- `Jmail/android/app/build.gradle.kts:12-17, 41-59`
- `Jmail/android/.gitignore`
- `Jmail/docs/08-engineering-release.md §7.3 / §7.3.2`

## 八、0.8.20 已知问题 / 未验项（如实披露）

- **Harmony 断点续传 用例8 NOT_RUN**：本次真机仅验证单 Range 任务覆盖剩余段（暂停/恢复/取消/重试链路）；进程被杀/中断后的跨进程续传另窗验证，不记 PASS。
- **Harmony 强制更新态 NOT_RUN**：minVersion 强制态（不可关闭、无忽略/稍后）未在本次真机窗口执行。
- **Harmony 断网负路径 NOT_RUN**：受 WiFi hdc 红线约束，未在真机关 WiFi 验证断网失败路径（不记 PASS）。
- **Windows 测试机 失败态 WM_CLOSE 20s NOTE/UNVERIFIED**：Windows 升级失败回滚后发送 WM_CLOSE，20s 内 jmail=1 / webview2=6 未退出（外部计划重启终止复测）；失败态 app 仍可用、无数据损坏，原因待查，后续版本修复。
- **Windows 测试机 SWAP_VERIFY_FAILED 回滚路径 NOT_RUN**：本次失败回滚已验 SHA_MISMATCH 路径；SWAP_VERIFY_FAILED → SWAP_ROLLED_BACK → SWAP_FAILED 未跑。
- **Harmony HAP 调试签名 profile**：当前 HAP 为 debug profile（仅登记 UDID），普通设备安装受限；普通用户需通过系统文件管理/系统确认安装（应用不能代码安装）；AppGallery 上架延后，In-house/上架另裁。
- **移动端旧版升级**：Harmony 0.8.19 及更早无 OTA 逻辑，需从官网下载安装；Android 0.8.19 及更早为 debug 签名，切 release 签名（0.8.20）需备份数据 → 卸载旧版 → 重装（清数据）；0.8.20 起 Android OTA 可复用 release 证书在应用内升级。
