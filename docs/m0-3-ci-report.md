# M0-3 CI 与发布脚本交付报告

> 2026-12-03 · 执行档（GLM-5.3-Flash）· 上游规格：docs/08 §4/§5/§7.3/§8/§9、docs/04 §6/§7、docs/09 §4、AGENTS.md 红线 5/6/7
> 本报告只覆盖本专项文件域：`scripts/` 六脚本 + `.github/workflows/` 五条 yml + 本报告。

## 1. 交付文件清单

| 文件 | 职责 | 关键设计 |
|---|---|---|
| scripts/verify-version-sync.ps1 | 四处版本一致性校验（红线 5） | 唯一来源 tauri.conf.json；Cargo.toml 只取 `[package]` 段；json5 键名引号可选；不一致 exit 1 + 待同步清单；文件缺失 exit 2 降级不误报 |
| scripts/build-windows.ps1 | Windows 构建 | pnpm 优先/npm 回退 → `npx tauri build`（bundle.targets=[none] 单 exe）→ core cargo test → 产物复制 + Get-FileHash SHA256SUMS（UTF-8 BOM 落盘）；本地不签名（docs/04 §7.2） |
| scripts/build-android.ps1 | Android 构建 | gradlew 探测 + 缺失指引；cn/global 双 flavor `assembleCnRelease/GlobalRelease`；productFlavors/splits abi 声明探测提示；APK 清单 + SHA256 汇总 |
| scripts/build-harmony.ps1 | HarmonyOS 构建 | hvigor 四级探测（DEVECO_SDK_HOME → DevEco 安装目录 → 工程内 hvigorw → PATH）；探测不到明确指引 exit 1；本机实测可命中 npm hvigor shim |
| scripts/push-release.ps1 | 发布推送 | latest.json 七字段（04 §6.1/09 §4.1 契约）；canonical=`url\nsha256\nversion\npub_date`；minisign 签名（MINISIGN_SECRET_KEY 注入）；**密钥缺失 → signature 置空 + 警告，绝不伪造**；推送 website/update/[beta/] |
| scripts/notify-email.ps1 | 版本通知邮件 | SMTP_HOST/PORT/USER/PASS + NOTIFY_TO 环境变量；任一缺失 → 日志跳过 exit 0；.NET SmtpClient（PS5.1/pwsh7 双兼容，Send-MailMessage 已弃用） |

全部脚本：UTF-8 带 BOM、`$PSScriptRoot` 脚本体内解析（未用于参数默认值）、`ConvertTo-Json -Depth 10`、UTC ISO8601 自拼（`ToString('yyyy-MM-ddTHH:mm:ss')+'Z'`）、占位符纪律（凭据只走环境变量/CI 机密）、支持 `-Help`/`-DryRun`。

## 2. GitHub Actions 五条流水线

| yml | Runner | 触发 | 链路（docs/08 §4.1） |
|---|---|---|---|
| ci-core.yml | ubuntu | push/PR 涉 core/** | fmt → clippy `-D warnings` → cargo test → integration job（services 起 Dovecot/Postfix 容器，镜像占位，注释指明本地 compose 在 core/tests/docker-compose.yml）→ cargo audit |
| ci-windows.yml | windows-latest | 涉 core/windows | **verify-version-sync 硬门禁** → build-windows.ps1 → azure/trusted-signing-action@v0（secrets 注入）→ signtool verify /pa → push-release.ps1 → upload-artifact（90 天） |
| ci-android.yml | ubuntu | 涉 core/android | bindings-check job（UniFFI 重新生成 diff，漂移阻断；命令占位待 core/bindings 入口就绪）→ gradle cn+global → per-ABI APK 归档 |
| ci-harmony.yml | ubuntu | 润 core/harmony | rustup ohos target → NAPI .so 构建（占位待 OHOS SDK 基建）→ hvigor assembleHap → AGC 签名占位（CI 出未签名 HAP）→ HAP 归档 |
| release.yml | 三平台 | tag `v*` + workflow_dispatch(channel/notes) | Windows 门禁+签名+latest.json / Android 双 flavor / HarmonyOS HAP → GitHub Release 归档 → notify-email → **出口硬校验：signature 为空则 stable 禁止上线 exit 1** |

## 3. CI 机密清单（GitHub 仓库 Settings → Secrets 待配置）

| Secret | 用途 | 使用流水线 |
|---|---|---|
| `AZURE_TENANT_ID` / `AZURE_CLIENT_ID` / `AZURE_CLIENT_SECRET` | Azure Trusted Signing 凭据（私钥不出 HSM） | ci-windows / release |
| `AZURE_TRUSTED_SIGNING_ACCOUNT` / `AZURE_CERT_PROFILE_NAME` | 签名账户与证书 profile 名 | ci-windows / release |
| `MINISIGN_SECRET_KEY` | latest.json 签名私钥（离线保管，CI 临时注入，D-20） | ci-windows / release |
| `MINISIGN_PASSWORD` | minisign 私钥口令（如密钥加密存储） | release |
| `SMTP_HOST` / `SMTP_PORT` / `SMTP_USER` / `SMTP_PASS` / `NOTIFY_TO` | 版本通知邮件 | release |
| `AGC_KEY_STORE_B64` / `AGC_KEY_PASSWORD` / `AGC_CERT_PATH` / `AGC_PROFILE_PATH`（占位） | AGC HAP 签名材料 | ci-harmony / release（启用后） |

## 4. 冒烟结果（真实执行，2026-12-03）

| # | 判据 | 方式 | 结果 |
|---|---|---|---|
| 1 | 6 个 ps1 BOM 前 3 字节 = EF BB BF | ReadAllBytes 逐字节校验；缺失则 `[System.IO.File]::WriteAllText + UTF8Encoding($true)` 重写 | ✅ 6/6（3 个经重写补齐后复检通过） |
| 2 | Parser 语法错误数 = 0 | `[Parser]::ParseFile` 逐脚本 | ✅ 6/6 = 0 错误（修复 notify-email 动态 `$env:$k` → GetEnvironmentVariable） |
| 3 | PS5.1 双跑入口 | `powershell.exe -NoProfile -File <脚本> -Help / -DryRun` | ✅ 6/6 按设计退出码（0/0/1/1/1/0）+ 明确指引文案 |
| 4 | pwsh 7 侧 | 本机未装 PowerShell 7（仅 5.1.19041 Desktop） | ⚠️ 降级口径：Parser 0 错误证明无 7-only 语法（`&&`/`?:`/`??` 等会被 5.1 Parser 拒绝）+ 人工兼容审查（无 `$IsWindows`、无 `-AsUTC`、用 .NET SmtpClient）；遗留事项 #4 |
| 5 | verify-version-sync PASS 路径 | 临时 fixture 四处 0.1.0 | ✅ exit 0，输出 `[PASS] 四处版本一致：0.1.0` |
| 6 | verify-version-sync 不一致路径 | fixture harmony=0.2.0 | ✅ exit 1，清单输出 `期望 0.1.0，实际 0.2.0`（mismatch 优先于 missing，语义正确） |
| 7 | verify-version-sync 缺失降级路径 | fixture 三齐一缺 / 真实仓库全缺 | ✅ exit 2（两情形均验证），警告输出不误报 PASS |
| 8 | 5 条 yml 结构合法 | npm 临时安装 js-yaml 1.x，node 结构化解析 | ✅ 5/5 YAML-OK（jobs/on 键齐全，缩进合法）；检查方式=js-yaml load |

真实仓库现状实跑：scripts 可全部干跑通过；verify-version-sync exit 2（windows/src-tauri、core、android、harmony 四处文件未建，与并行 agent 建树并行，不误报）。

## 5. 遗留事项（移交 lead / 后续专项）

1. **仓库骨架未就绪项**：windows/package.json+tauri.conf.json、core/Cargo.toml、android/app+gradlew.bat、harmony/hvigor 工程、core/tests/docker-compose.yml 均未落地；就绪后按 §3 用法直跑，脚本无需改动（占位注释处需校正：UniFFI 生成命令、jmail-platform NAPI crate 名、hvigor product 名、集成测试 feature 名）。
2. **docs/04「三重校验/EV 签名节」与 docs/09「更新 API 契约节」**：本专项受文件域约束未改动这两份文档；实现已逐字段对齐 04 §6.1/§7.2 与 09 §4.1（latest.json 七字段、canonical 签名串、stable/beta 双通道 URL、只签名不伪造）。建议文档 owner 补记：canonical 串的精确格式（`url\nsha256\nversion\npub_date` 换行拼接）与 signature 字段存放 minisign 签名文件全文。
3. **CI 镜像基建**：ci-core 的 Dovecot/Postfix 测试镜像、ci-harmony 的 OHOS SDK 安装 action 均为占位（`<DOVECOT_TEST_IMAGE占位>` 等），待 M0-2 POC 后由基建固化。
4. **pwsh 7 冒烟补跑**：本机无 PowerShell 7，建议安装后对 6 个脚本补跑 `pwsh -NoProfile -File <脚本> -Help`（预期全部 exit 0）；CI 侧 ci-windows 已含 pwsh shell 步骤等效覆盖。
5. **AGC 签名与 Play App Signing**：材料（keystore/profile）申请后按 §3 机密清单配置并在 release.yml 启用签名步骤（当前占位注释）。
6. 本专项未执行 git commit/push（约束遵守）；未触碰 core/、windows/、reqpool/、scripts/pool-add.ps1、release-check.ps1、next-version.ps1 及 docs/ 其他文档。

（完）
