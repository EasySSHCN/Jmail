# Jmail（捷妹儿）工程规范与发布流水线（08）

> 版本 v0.1 · 2026-12-03 · 执行档（GLM-5.3-Flash）· 上游输入：brief.md、01-产品方案.md、02-技术架构.md、03-foxmail-rea-analysis.md、技能 req-pool-release-pipeline
> 技术选型以 **02-技术架构.md（D-01～D-24）为唯一权威**；本文是工程与发布机制层文档，服从 §9.1 对"更新与发布专项"的约束（D-06～D-08、D-18、D-20、D-22），不推翻任何选型；差异见文末 §11。

## 0. 结论先行

1. **仓库**：单 monorepo 五顶层目录 `core/ android/ harmony/ windows/ website/`，Rust 核心（D-01/D-02）与三端 UI 同仓，跨端字段唯一来源 `core/crates/jmail-model`。
2. **版本号唯一来源**：`windows/src-tauri/tauri.conf.json`；构建前强制校验与 `core/Cargo.toml`、Android `build.gradle`、鸿蒙 `AppScope/app.json5` 四处一致，不一致先同步再构建（技能 Rule 7）。
3. **CI/CD**：三平台构建矩阵（Windows x64 / Android cn+global / HarmonyOS arm64）+ 三重签名（EV Authenticode、Play App Signing、AGC）+ 产物 SHA256 归档 + 更新清单 minisign 签名，全部对齐 D-08/D-20。
4. **需求池双轨**：人读池 `docs/需求变更记录池.md` 给人看；机器池 `reqpool/requirements-pool.json` 是巡检/发布**唯一数据源**，写入**只能经 `scripts/pool-add.ps1`**（禁手工/内联改 JSON，技能 Rule 1/2）。
5. **记录来源四分型**：官网反馈 / 反馈复审定时任务 / 用户会话需求 / 巡检安全审计发现，每型有入口、责任人、时效（§6）。
6. **自动发布**：每日巡检 `release-check.ps1`，待处理条目 ≥ **N=5（可配）** 自动触发「升版本 → README 版本历史 → 构建 → 发布推送 → 邮件通知 → 池状态回写」；发布是敏感操作，需求不清不强行发布（技能 Rule 8）。
7. **PS 5.1 兼容硬规则**：含中文 .ps1 必须 **UTF-8 带 BOM**；`$PSScriptRoot` 不可用于参数默认值，须脚本体内解析（§8，技能 Rule 6 两次踩坑）。
8. **发布节奏**：日常 patch 走池驱动自动发布；里程碑 M0→M4 保持 D-21 周期与 01 文档 Go/No-Go 门禁，门禁判定是**人工**行为，池流水线不越过门禁。

---

## 1. 选型确认（工程视角对 02 决策表逐项确认）

| 决策 | 工程落实 | 状态 |
|---|---|---|
| D-01/D-02 Rust 共享核心 + 门面 `jmail-api` | monorepo `core/crates/*` workspace；UI 层禁止直连协议/SQL，CR 红线检查项 | ✅ 确认 |
| D-04 SQLite+FTS5 `jmail` 分词（入库前预分词，02 §9.2 ADR v0.1g） | `jmail-store` 单一迁移入口；分词器 Rust 单测 + CJK 搜索集成测试入 CI | ✅ 确认 |
| D-05 Tauri2+WebView2 | `windows/` 目录；tauri.conf.json 为版本号唯一来源 | ✅ 确认 |
| D-08 更新三重校验（Ed25519+SHA256+Authenticode） | CI 发布阶段生成 `latest.json` 并 minisign 签名；签名密钥托管机密，私钥离线 | ✅ 确认 |
| D-09/D-11 UniFFI / NAPI 绑定 | `core/bindings/` 生成物**提交仓库**，CI 做"绑定与 idl 同步"校验防漂移 | ✅ 确认 |
| D-16 TLS 强校验硬下线 | CI 静态扫描：禁止出现校验开关的远程配置代码路径（Foxmail `CanVerifyCert=0` 避坑，03 避坑 4） | ✅ 确认 |
| D-18 中继零内容 / D-19 日志脱敏 | 发布前自动化检查：中继服务端代码禁止引入 MIME 正文解析依赖；日志脱敏单测覆盖 | ✅ 确认 |
| D-20 三端签名 / D-22 SDK 白名单 | CI 签名矩阵 §4；依赖变更走 `cargo audit` + SDK 白名单比对，新增第三方 SDK 必须 ADR | ✅ 确认 |

## 2. Monorepo 目录结构

```
jmail/
├─ core/                          # Rust 共享核心（唯一数据真源，D-01）
│  ├─ Cargo.toml                  # workspace 版本（与 tauri.conf.json 一致性校验）
│  ├─ crates/
│  │  ├─ jmail-model/             # DTO/枚举/schema_version（唯一字段定义源，D-24）
│  │  ├─ jmail-api/               # 门面：唯一对外接口（async 用例+事件流）
│  │  ├─ jmail-store/             # SQLite+FTS5+迁移+备份
│  │  ├─ jmail-sync/              # 同步引擎/sync_op/IDLE/冲突
│  │  ├─ jmail-protocol/          # 适配器 trait + imap/pop3/smtp/gmail-api/jmap(预留)
│  │  ├─ jmail-mail/              # MIME/净化/会话归并/反钓鱼
│  │  ├─ jmail-search/  jmail-rules/  jmail-crypto/  jmail-platform/  # trait 注入
│  ├─ bindings/                   # UniFFI 生成 Kotlin（提交仓库，CI 校验同步）
│  ├─ tests/                      # 集成测试 + fixtures（EML 样本库）
├─ windows/                       # Tauri2 壳（D-05~D-08）
│  ├─ src-tauri/                  # tauri.conf.json=版本号唯一来源；Rust 经门面同进程直调
│  ├─ src/                        # TS+React+Vite（设计 token 引 design/tokens.json）
├─ android/                       # Kotlin+Compose（D-09/D-10）；flavor: cn / global
├─ harmony/                       # ArkTS+Stage（D-11/D-12）；hms/ 模块动态加载隔离
├─ website/                       # jmail.cn：官网/下载页/隐私政策/更新清单发布目录
│  └─ update/latest.json          # 由 CI 生成+签名后推送
├─ design/tokens.json             # 三端视觉单一来源（01 §3.5）
├─ reqpool/                       # 需求池（机密：禁外泄、禁入库，见 .gitignore）
│  ├─ requirements-pool.json      # 机器池=唯一权威数据源
│  ├─ pending-items/  pending-items/done/   # 登记源文件与归档
│  ├─ release-request.json        # 巡检触发的发布标志（发布后删除）
│  └─ pool-add.log  release-check.log
├─ scripts/                       # 全部 PowerShell 脚本（UTF-8 BOM）
│  ├─ pool-add.ps1  release-check.ps1  next-version.ps1
│  ├─ build-windows.ps1  build-android.ps1  build-harmony.ps1
│  ├─ push-release.ps1  notify-email.ps1  verify-version-sync.ps1
├─ docs/                          # 01～09 专项文档 + 需求变更记录池.md（人读池）
└─ .github/workflows/             # ci-core.yml / ci-windows.yml / ci-android.yml / ci-harmony.yml / release.yml
```

- 跨目录依赖规则：`windows/android/harmony` 只依赖 `core/bindings` 产物或门面，不得反向 import；`website` 只消费 CI 产物。
- `reqpool/` 加入 `.gitignore`（机密），人读池 md 随仓库版本化，两轨经发布周期第 7 步强制对齐。

## 3. 代码规范与 CR 流程

**规范基线**（CI 强制，警告项不阻断、错误项阻断合并）：
- Rust：`rustfmt` + `clippy -D warnings`；`unsafe` 须注释安全论证；核心 crate 禁止直接依赖平台 API（经 `jmail-platform` trait，D-02）。
- TypeScript：`prettier` + `eslint`；禁 `any` 于跨端边界类型。
- Kotlin：`ktlint` + detekt；ArkTS：DevEco lint；均禁 UI 层直开 SQLite/直连 IMAP（D-01 红线）。
- 提交信息：Conventional Commits（`feat/fix/perf/docs/chore(scope):`）；scope ∈ core/win/android/harmony/web/infra。
- 每个 crate/模块必须带 `README.md` 一段式说明（职责+边界+不得做什么）。

**CR 流程**：
1. 分支：`main`（受保护）← `feat/<milestone>-<topic>`；里程碑分支 M1/M2 分裂合并。
2. 门禁：CI 全绿（构建+测试+lint+安全扫描）才可请求 review；≥1 人批准，`core/` 改动 ≥2 人且含核心 owner。
3. CR 检查单（按改动域裁剪）：选型符合 D-xx？UI 是否越层？凭据/日志是否脱敏（D-15/D-19）？新依赖是否在 D-22 白名单？schema 变更是否升 `schema_version` 且带迁移（D-23/D-24）？
4. 冲突裁决：实现与 02 文档冲突时停止合并，按 §9.2 ADR 流程登记后改代码或改文档，禁止静默偏离。

## 4. CI/CD：多平台构建矩阵 + 签名 + 产物归档

### 4.1 矩阵总览

| 流水线 | Runner | 触发 | 步骤链 |
|---|---|---|---|
| ci-core | ubuntu-latest | push/PR 涉 core | fmt→clippy→cargo test→集成测试（容器化邮件服务器，§5.3）→cargo audit |
| ci-windows | windows-latest | 涉 core/windows | cargo test → verify-version-sync → `tauri build` → EV 签名 → 产物+SHA256 |
| ci-android | ubuntu-latest | 涉 core/android | 绑定同步校验 → `gradle :app:assembleRelease`(cn+global) → Play App Signing(AAB)+各商店 APK |
| ci-harmony | ubuntu+ohos-sdk | 涉 core/harmony | ohos target .so → hvigor assembleHap → AGC 签名 |
| release | 上述按需 | release-request.json / 手动 tag | 全量构建 → 签名 → 归档 → latest.json 签名 → push-release → 通知 |

### 4.2 关键配置示例（GitHub Actions 摘录）

```yaml
# .github/workflows/release.yml（节选）
jobs:
  build-windows:
    runs-on: windows-latest
    steps:
      - uses: actions/checkout@v4
      - run: pwsh ./scripts/verify-version-sync.ps1        # 版本一致性硬门禁
      - run: pwsh ./scripts/build-windows.ps1              # 内含 tauri build + 单测
      - name: EV code signing (Azure Trusted Signing)
        uses: azure/trusted-signing-action@v0             # 密钥经托管机密，私钥不出 HSM
      - run: Get-FileHash dist\* -Algorithm SHA256 | Out-File dist\SHA256SUMS -Encoding utf8   # 先出校验和
      - run: pwsh ./scripts/push-release.ps1 -ArtifactDir dist -Channel stable                 # 再推送（含签名 latest.json）
      - uses: actions/upload-artifact@v4
        with: { name: windows-x64, path: dist/, retention-days: 90 }
```

- 版本一致性校验示例（`verify-version-sync.ps1` 核心逻辑）：读 `tauri.conf.json.version` → 与 `core/Cargo.toml[package.version]`、`android/app/build.gradle(.versionName)`、`harmony/AppScope/app.json5(versionName)` 逐一比对，任一不一致 `exit 1` 并输出待同步清单。
- 产物归档：`releases/v<版本>/<平台>/`（对象存储 + 仓库 Releases），附 `SHA256SUMS`；历史包保留策略：stable 全量保留，公测期保留最近 10 个版本（借鉴 03⑥ 更新包留存但以签名清单取代其 MD5：SHA256+Ed25519）。
- 更新清单生成：`latest.json` = `{version, pub_date, notes, min_version, url, sha256, signature}`，由 CI 用 minisign 私钥（托管机密）签名后推送 `website/update/`；签名公钥编译进 exe（D-08）。

### 4.3 密钥管理

| 密钥 | 保管 | 使用点 |
|---|---|---|
| EV 代码签名 | Azure Trusted Signing / 硬件 token（组织主体，D-20） | Windows exe/安装包 |
| 更新 minisign 私钥 | **离线保管**（D-20），CI 用临时注入 | latest.json 签名 |
| Play App Signing / AGC | 各商店托管 | AAB / HAP |
| 邮件通知账号 | 环境变量托管机密 | notify-email.ps1 |

## 5. 测试策略

### 5.1 分层

| 层 | 范围 | 工具/入口 | 门禁 |
|---|---|---|---|
| 单测 | 每 crate / 每模块 | cargo test / vitest / JUnit / ArkTS test | 覆盖率核心 crate ≥70%，增量不降 |
| 集成 | jmail-api 用例级（账户→同步→搜索→规则全链） | `core/tests/` + 容器化服务器 | 每次合并必跑 |
| E2E | Windows 壳启动→收发→搜索→更新 | Playwright（WebView2 driver）+ 冒烟包 | release 前必跑 |
| 性能基准 | 50 万封基准库（01 §5 风险项）冷启动/FTS P95/内存 | bench 脚本入 CI（夜间） | 回归 >10% 告警 |
| 安全 | TLS 强校验扫描 / 净化绕过样本库 / cargo audit | CI + 季度渗透自测 | 阻断级 |

### 5.2 兼容性矩阵（发布前人工抽测 + 自动化冒烟）

| 维度 | 取值 |
|---|---|
| 邮箱提供方 | QQ / 163 / 126（授权码）、Gmail（API+测试模式）、Outlook（OAuth PKCE）、企业自建 Dovecot、Exchange（EWS 预留） |
| Windows | Win10 21H2 / Win11；有/无 WebView2（触发 D-06 分级引导）；便携/安装双模式 |
| Android | 10/12/14/15 × 中端机（冷启 ≤2s 基准机型）；cn/global 双 flavor |
| 鸿蒙 | HarmonyOS NEXT 5.0 / OpenHarmony 5.0（公共 API，hms 隔离，02 §4 验收项） |
| TLS | 1.2 / 1.3；STARTTLS 143/110；TOFU 与企业 CA 导入路径 |

### 5.3 邮件服务器容器化测试

- `core/tests/docker-compose.yml`：Dovecot（IMAP+POP3，开启 IDLE/CONDSTORE/QRESYNC）+ Postfix（SMTP，587 STARTTLS）+ 自签 CA fixture；测试内等待端口就绪后注入种子邮件（EML 样本库 `fixtures/maildir/`）。
- 异常注入：断连（IDLE 29 分钟重连，02 §5.2）、UIDVALIDITY 变更（generation 切换）、限频 4xx、超长行/非 UTF8 头——各配专用 fixture。
- Gmail API / Outlook OAuth：录放（mock server 回放 OAuth+REST 序列），不直连生产；JMAP 预留接口仅编译门 + trait 存根测试（D-03，不露 UI）。

## 6. 需求池双轨登记与记录来源分型（技能 Workflow 第 2 步）

### 6.1 双轨与唯一数据源（技能 Rules 1-2）

- 人读池：`docs/需求变更记录池.md`——编号规则、状态字典（记录/待开发/已开发未发布/完成发布/暂缓/已关闭）、维护规则，给人看。
- 机器池：`reqpool/requirements-pool.json`——巡检与发布**只认此文件**的 `status` 字段；**任何写入必须经 `scripts/pool-add.ps1`**（条目先写成 JSON 文件 → 脚本校验 → 追加 → 读回复核 → 源文件归档 `pending-items/done/` → 写 `pool-add.log`）。禁止手工编辑、禁止内联 pwsh 拼 JSON（中文转义踩坑教训）。
- 条目 schema：`{ id:"R-<yyyymmdd>-<nnn>", type, title, source, sourceRef, detail, createdAt, statusHistory:[{status,at,note}], status }`，发布后追加 `releaseVersion`。"已开发未发布"补录条目的 `detail` 必须含【开发状态】（改了哪些文件、验证结论）与【剩余工作】，发布时直接跳过开发（技能 Rule 4）。
- 校验规则（pool-add，技能 Rule 5）：id 格式与唯一、必填字段、待处理 = status ∈ {待开发, 已开发未发布}（参与计数）；`status=记录` 仅入池，不参与计数、不触发发布，且禁带 `releaseVersion`（防过期护栏）；statusHistory 首条与 status/createdAt 一致；不过不入池。

### 6.2 记录来源四分型（产品开发手册记录来源设计）

| # | 来源分型 | 入口 | 登记责任人 | 登记时效 |
|---|---|---|---|---|
| S1 | **官网反馈** | jmail.cn/feedback 表单 / 官网邮箱 → 汇总为待复审清单 | 产品负责人 | 反馈产生后 ≤72h 进入 S2 |
| S2 | **反馈复审定时任务** | schedule_create 每日任务：拉取 S1 新反馈，判定真需求/伪需求/重复，判定通过者写条目 JSON → pool-add 入池 | 产品负责人（或当班运维代理） | 复审当日入池；暂不采纳的记 `sourceRef` 备注并关闭 |
| S3 | **用户会话需求** | 与用户（用户）工作会话中口头/书面提出的变更 → 会话内当场写条目 JSON → pool-add 入池 | 当值代理 | 会话结束前入池 |
| S4 | **巡检安全审计发现** | CI 安全扫描、cargo audit 高危、每日巡检中发现的缺陷/兼容性问题 → 写条目 JSON（type=缺陷）→ pool-add 入池 | 当值代理 | 高危当日、其余 ≤48h 入池 |

- 流转：S1→S2→入池；S3/S4 直接入池。所有条目 `source` 字段取值 `S1|S2|S3|S4`，`sourceRef` 指向原始凭证（反馈编号/会话日期/扫描报告路径），保证可追溯。
- 无来源不登记：任何需求入池必须能回答"从哪型入口进来、谁登记、凭证在哪"。

## 7. 每日巡检与自动发布流水线（技能 Workflow 第 3-4 步设计）

### 7.1 三个参数化脚本（全部 UTF-8 BOM + PS5.1/pwsh 双兼容）

- `pool-add.ps1`：参数 `-ItemFile <path>`；执行 §6.1 全部校验 → 追加机器池 → ConvertFrom-Json 读回复核 → 日志 → 归档源文件。
- `release-check.ps1`：参数 `-Threshold 5 -RepoRoot <path>`；逻辑：读机器池 → 防过期护栏（`status=待开发` 却带 `releaseVersion` 的条目排除并告警）→ 待处理计数（status ∈ {待开发, 已开发未发布}；`记录` 仅入池不参与计数、不触发发布）≥ 阈值且无未处理标志 → 调 `next-version.ps1` 计算下一版本（patch+1，满 10 进位）→ 写 `release-request.json` `{createdAt, currentVersion, nextVersion, pendingIds, status:'requested'}` → 邮件通知。干跑判据：未达阈值时输出"未达阈值不触发"且日志落盘。
- `next-version.ps1`：读 tauri.conf.json 现版本，输出 nextVersion；不落盘（落盘在发布周期内由发布会话完成，保持幂等）。

### 7.2 每日定时任务（schedule_create，技能 Workflow 第 4 步）

- 触发：每日 09:30（Asia/Shanghai），target=this_session。
- prompt 要点：① 读 `reqpool/release-request.json`——存在 → 按 `pendingIds` 逐条执行 §7.3 发布周期；不存在 → 跑一次 `release-check.ps1` 并汇报结果；② `reqpool/` 为机密目录：内容禁止外泄、禁止入 git；③ 发布属敏感操作：条目需求不清、需产品决策、或处于里程碑门禁期（M0/M1/M2/M3/M4 Go/No-Go 判定中）→ 不强行发布，汇报等确认（技能 Rule 8）。
- 人工确认点：机制上线前向 用户 汇报脚本清单/任务时间/阈值 N/来源分型，验收后才算搭建完成。

### 7.3 发布周期七步（release-request.json 存在时）

1. **开发/核对**：逐条 pendingIds——`待开发`先开发；`已开发未发布`按 detail 核对后直接进工序。
2. **升版本**：`verify-version-sync.ps1` 确认四处一致 → 同步升 nextVersion（tauri.conf.json 为源）。
3. **README**：`docs` 侧 README 追加 `### vX.Y.Z` 版本历史小节（含本批需求标题清单）。
4. **合规自检（失败即停）**：① SDK 清单有变更 → 核对 App 备案是否需同步变更；② 隐私政策版本同步核对（有变更须先更新发布）；③ 软著号/备案号存在于产物元数据校验；④ D-22 SDK 白名单比对结果记录（写入发布日志）。任一项不过 → 停止发布，汇报等处理。
   **内测期豁免（用户 2026-12-04 授权，R-20261203-027）**：备案号/软著号审查项（上①③中涉及 App 备案/软著的部分）内测期（exe 直发测试，不上商店/官网正式分发）**跳过**；其余自检项（隐私政策版本同步、D-22 SDK 白名单比对）保留全量执行。**恢复条件：正式发布（应用商店上架 / 官网公开分发）前必须恢复全量合规自检并取得软著/ICP/App 备案**（manual-intervention-checklist A3/B1）。
5. **构建**：`build-windows.ps1`（含测试），产物 + SHA256。
5b. **跨版本应用内升级回归（发布闸门必过项，2026-12-18 起）**：Windows 测试机 用 **N-1、N-2 两版已发布 exe 安装态**跑应用内升级（检查更新→下载→替换→校验→自动拉起→版本串→旧版清理）及失败回滚；缺项/UNVERIFIED 不进入第 6 步。判据、证据与判定见 §7.3.1。
6. **发布（硬序：先产物回读，后切清单）**：先上传并逐一实测全部产物 URL `HEAD`/`GET` 200 且远端 sha256 与本地/清单一致（四产物：exe / apk64 / apkv7 / hap，或 mobile 版本）→ 才允许切换/上传清单（`latest.json` / `latest-harmony.json` / mobile `manifest.json`+`.sig`）→ `notify-email.ps1` 发版本通知（版本号+需求清单）。**硬序判据与回执要求见 §7.3.2；任一项未通过即停，不得继续切清单。**
7. **回写**：机器池条目 → `status=完成发布` + `releaseVersion`（statusHistory 追加留痕）→ 删除 release-request.json → 人读池同步改为"已实现/完成发布"+实施版本 → 手册修订记录追加一行。
   成功判据：产物存在且带 SHA256、池状态回写、标志文件已删、通知邮件发出（失败留日志并汇报，技能 Rule 9）。

#### 7.3.1 发布闸门必过项：跨版本应用内升级回归（项目协调 2026-12-18 19:41 评审结论）

> **适用范围**：每版（含 hotfix）发布前、项目协调 批准前。**Windows 测试机 用 N-1、N-2 两版已发布 exe 的安装态**跑应用内升级回归；缺项、缺基线或 UNVERIFIED ⇒ **不批发布**。
> **基线取件**：`releases/v<oldver>/Jmail-<oldver>.exe`（或官网同 SHA 件）；SHA256 必须与发布归档 `SHA256SUMS` / 当版 `latest.json` 一致，**不得用验证件、未脱敏件或临时构建件**。
> **事故来源**：`docs/incident-0.8.14-0.8.16-upgrade-20261218.md`（0.8.14 假成功 → 0.8.15 校验误判 → 0.8.16 仍不可自动升级；根因=闸门从未把「已发布旧版→新版应用内升级」列必过项）。

**检查单（每个基线一份，逐项打勾；成功链 + 失败回滚各一轮）**

- [ ] **B1 基线身份**：旧 exe SHA256、FileVersion = OldVersion，安装态落位 `Jmail.exe` + 既有 `data\`；记录升级前版本串 / SHA / 进程。
- [ ] **B2 清单**：真 `latest.json` 或**生产私钥签名的 mock 清单**（`version=TargetVersion`、`sha256` = 实际下载件、`url` ∈ `https://jmail.cn`/`https://jmail.vip`、`min_version` 合法）；Windows 测试机 可读到该 URL，`JMAIL_UPDATE_URL` 注入已记录。
- [ ] **B3 检查更新**：应用内触发（设置→检查更新 / 自动检查）；`data\updater\update.log` 出现 `CHECK_OK version=TargetVersion`。
- [ ] **B4 下载 / 校验**：`VERIFY_MANIFEST_OK` → `DOWNLOAD_OK` → `SHA_OK`；`data\update\jmail.new.exe` 落位且 SHA = 清单。
- [ ] **B5 替换 / 校验 / 自动拉起**：`SWAP_VERIFY_OK` → `COMPLETE_OK`（或 `SWAP_DEFERRED` + `defer-upgrade.log result=ok`）；新进程 PID≠旧 PID、exe 为安装路径新件；`UPGRADED_BOOT version=Target actual=Target`。
- [ ] **B6 版本串正确**：UI（设置/关于）显示 TargetVersion（截图 + UIA/文本记录）；**独立进程**读目标 exe 的 FileVersion = TargetVersion，且磁盘 SHA256 = 清单 sha256。**不接受旧进程同路径 PE 读数作为通过条件。**
- [ ] **B7 旧版清理**：`jmail.old.exe`、`jmail.new.exe`（含 `.part`）不存在；`OLD_CLEANED` 在日志；旧 `data\` 可读（账户/库未被破坏）。
- [ ] **B8 失败路径回滚**：另跑 `-FailureCase ShaMismatch` 或 `SwapVerifyMismatch`：`SHA_MISMATCH` 或 `SWAP_VERIFY_FAILED` → `SWAP_ROLLED_BACK` → `SWAP_FAILED`；目标 exe 恢复旧版（SHA + 版本），**不拉起新版**，旧进程仍可用，无 `UPGRADED_BOOT`/`COMPLETE_OK` 误记。
- [ ] **B9 证据路径**：`Jmail/evidence/chd-<TargetVersion>-upgrade-regression-<yyyymmdd>/<OldVersion>/` 含 `result.json` / `result.txt`、`update.log`、`defer-upgrade.log`（如走 delayed）、截图、升级前后 SHA/版本串/UIA 文本、旧版清理与回滚回读；Windows 测试机 窗口台账有开工/释放行与时间。
- [ ] **B10 闸门汇总**：所有基线预期项 PASS（旧 updater 基线按下方 KNOWN-DEBT 口径记 `FAIL+回滚 PASS`，不得冒充自动升级 PASS）；任一 UNVERIFIED ⇒ 闸门 FAIL，不提交 项目协调 批准。

**判定口径**

| 结果 | 含义 | 发布闸门 |
|---|---|---|
| PASS | 成功链全项 PASS | 通过 |
| KNOWN-DEBT（仅限内置 updater 早于修复的已发布基线，如 0.8.15/0.8.16 → 0.8.17） | 应用内自动升级失败 + 回滚完整证据 | 记录后可通过；**必须如实标注，不得写成"自动升级成功"** |
| FAIL / UNVERIFIED | 任一项失败 / 未验证 | **不批发布** |

- 已知债务说明：内置 updater 属于「旧版」自身，修复版发布后不会改变旧版行为；0.8.15/0.8.16 用户需手动覆盖 0.8.17 一次，之后自动升级链恢复。真正的成功链从「含修复 updater 的已发布版」起算（0.8.17 安装态 → 0.8.18）。
- **判据红线**：**禁止旧进程对自身原路径做 PE 版本判定作为通过条件**；**SHA256 为主判据**，PE 版本仅作辅助且必须由独立进程 / 独立路径副本读取（新版自身 `--upgraded` 启动回执须是新进程读当前 exe）。
- **工具**：`scripts/verify-upgrade-regression.ps1` —— 默认仅静态校验并输出计划（不启动/不修改设备）；Windows 测试机 验证窗加 `-Execute`。参数：`-TargetVersion -OldVersion -OldExePath -NewExePath -PayloadExePath -MockManifestPath -UpdateUrl -InstallDir -DataDir -FailureCase -ExpectLegacyRollback -TriggerMode -TriggerScript -UiVersionTextFile -TimeoutSec -EvidenceDir`。脚本输出逐项 `CHECK name status=PASS|FAIL|UNVERIFIED` 与 `UPGRADE-REGRESSION RESULT=...`，退出码 0/1/2。
- **与结构加固的关系**：独立进程 deferred updater（主进程下载→写状态→退出；独立进程校验 SHA+磁盘版本→替换→回滚→启动→boot-ok 健康确认；新版启动失败自动回滚）排 0.8.18；闸门加项不等待结构加固，先行生效。

#### 7.3.2 发布硬序硬判据（项目协调 2026-12-19 21:27 评审结论；永久硬规则）

> **硬序（不可颠倒）**：**必须先实测全部产物 URL 200 且远端 sha256 与本地/清单一致 → 才允许切换/上传清单。**

- [ ] **H1 产物实测**：四产物（`exe` / `apk64`（arm64-v8a）/ `apkv7`（armeabi-v7a）/ `hap`，或 mobile 版本）逐个取线上 URL 做 `HEAD`（200）与 `GET`/Range（206），并计算远端 sha256，与本地产物及待发清单 `sha256` 逐项一致。
- [ ] **H2 清单切换**：仅在 H1 全部通过后，才允许上传/切换清单：`latest.json` / `latest-harmony.json` / mobile `manifest.json` + `manifest.json.sig`。
- [ ] **H3 回执逐项实测**：发布回执逐项写明每个产物的 URL、HTTP 状态（HEAD/GET/Range）、远端 sha256、与本地/清单一致性（PASS/FAIL），以及清单切换前后时刻；只写"已上线"不视为通过。
- **反例教训（2026-12-19 0.8.19 发布）**：发布过程中曾出现**清单已切 0.8.19 而 4 产物 404 约 2 分钟**（21:23:40 抽样 HAP 仍 404 → 21:25:37 复核四产物 200），与 §2.2「先传包回读再传清单」顺序相反；该窗口内客户端会看到"发现新版本→下载 404"。
- **门禁**：清单切换前必须实测产物 200 + 远端 sha256 对齐；未全部通过即中止，不得先切清单后补产物。

## 8. Windows PowerShell 5.1 兼容注意（硬规则）

1. **UTF-8 BOM**：所有含中文的 `.ps1` 保存为**带 BOM 的 UTF-8**；无 BOM 时 PS5.1 按 ANSI 读，中文字符串/注释乱码甚至解析失败。写文件后用前 3 字节校验（`EF BB BF`）。
2. **`$PSScriptRoot` 时序**：在参数默认值求值阶段不可用（PS3.0+ 才注入，且默认值先于其可用）。默认路径一律脚本体内解析：
   ```powershell
   param([string]$RepoRoot)
   $ScriptRoot = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
   if (-not $RepoRoot) { $RepoRoot = (Resolve-Path (Join-Path $ScriptRoot '..')).Path }
   ```
3. JSON：PS5.1 `ConvertTo-Json -Depth` 默认 2，写池文件显式 `-Depth 10`；读回校验用 `ConvertFrom-Json`；条目 JSON 落盘用 `[System.IO.File]::WriteAllText($p, $text, (New-Object System.Text.UTF8Encoding $true))` 保证 BOM 且避免 `Out-File` 默认编码坑。
4. 日期：`Get-Date -Format 'yyyy-MM-ddTHH:mm:ssK'` 自行拼 ISO8601（PS5.1 无 `-AsUTC`）；统一 UTC 存储（D-24）。
5. 双执行兼容：`scripts/*.ps1` 在 Windows PowerShell 5.1 与 pwsh 7 均需通过；CI 增加 `powershell -File` 冒烟一步。

## 9. 发布节奏

| 通道 | 节奏 | 触发方 |
|---|---|---|
| 日常 patch（池驱动） | 满 N=5 条待处理即发布；巡检每日一次兜底 | release-check.ps1 → 定时任务执行周期 |
| 里程碑版本 | 按 D-21：M0 3周 / M1 12周 / M1.5 4周 / M2 10周 / M3 10周 / M4 8周；**门禁 Go/No-Go 人工判定**（01 §2.2 硬指标） | 项目负责人手动 tag `v<M>.0.0` 触发 release 流水线 |
| 紧急 hotfix | 安全/崩溃级：池中 type=缺陷 高危条目可由 S4 入口显式触发，阈值豁免（N=1），需用户确认 | 用户或值班代理（人工确认后） |
| 公测后稳态 | 双周车 + 池驱动 patch 并行 | 产品负责人排期 |

- 版本语义：`<major>.<minor>.<patch>`；平台同步升级同一版本号（三端同源，D-23 精神）；商店渠道（Play/AGC/国内五大）build 号单独递增，不回退。

## 10. 风险与应对

| # | 风险 | 应对 |
|---|---|---|
| R1 | 手工改机器池 JSON 导致数据漂移 | pool-add 唯一写入口 + 读回复核 + `.gitignore` 隔离 + 每日巡检比对两轨（§6.1） |
| R2 | PS5.1 编码/时序踩坑复发 | §8 硬规则 + CI 双解释器冒烟 |
| R3 | UniFFI/NAPI 绑定与 idl 漂移 | bindings 生成物入库 + CI 同步校验（§1） |
| R4 | 签名密钥泄漏/误用 | 托管机密 + minisign 私钥离线 + 发布操作仅 release 流水线可执行（D-20） |
| R5 | 池条目需求不清导致自动发布会话盲发 | Rule 8 护栏：需求不清/门禁期不发布，汇报等确认 |
| R6 | 长尾邮箱兼容回归成本高 | 容器化 fixture 常驻 CI + 兼容矩阵发布前抽测（§5.2/5.3） |
| R7 | 50 万封基准性能回归 | 夜间基准任务 + 回归 >10% 阻断合并 |
| R8 | 供应链投毒（更新通道） | 三重校验（D-08）+ SHA256SUMS 归档比对 + latest.json 只由 release 流水线签名写入 |

## 11. 与架构文档的差异

逐条对照 02 决策表后，**无推翻性矛盾**；以下两点为本文新增的机制层约束，属对 D-21 的补充而非偏离，建议后续以 ADR 形式在 02 §9.2 补登记：

1. **版本号唯一来源指定为 `tauri.conf.json`**：02 未显式指定版本号文件（D-08 只约束更新清单）。本文按技能 Rule 7 将其定为唯一来源并要求与 Cargo.toml/gradle/app.json5 四处同步校验。理由：Windows 先行交付（brief §1 路线 1），tauri.conf.json 是首个发布面的版本事实源。
2. **需求池满 N 条自动发布叠加于 D-21 里程碑之上**：D-21 定义周期与人力，01 §2.2 定义门禁。本文的池驱动自动发布只作用于**里程碑内部**的日常 patch 通道，不越权替代 Go/No-Go 人工门禁（§7.2 prompt 已含门禁期豁免条款）。

（完，本文行数 ≤350）
