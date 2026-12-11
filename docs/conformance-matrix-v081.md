# Jmail v0.8.1 方案逐条对照表

> 依据：`docs/01-产品方案.md` §2.1 功能矩阵（`:61` 表头起）与 §2.2 硬指标
> 口径（LEAD 裁定）：分母含厂商推送/Push Kit（M2=26 / M3=27）；B 档须能说出"只差哪一项"否则降 C
> 审计来源：`docs/audit-android-m2-v2.md`、`docs/audit-harmony-m3-v2.md`（第三方子代理产出，非实现方自述）

## 一、完成率（两数并报）

```
A 完成率        M2  23/26 = 88.5%       M3  21/27 = 77.8%
A+B 可用率      M2  25/26 = 96.2%       M3  22/27 = 81.5%
```

| 端 | A | B | C | D | 分母 |
|---|---|---|---|---|---|
| M2 Android | 23 | 2 | 0 | 1 | 26 |
| M3 鸿蒙 | 21 | 1 | 2 | 3 | 27 |

## 二、M2 未达标项（B/C/D）

| 档 | 项 | 具体缺什么 | 影响面 |
|---|---|---|---|
| **B** | OAuth2 授权登录（Gmail/Outlook） | ①门面导出（我方，1–2 天）②**Google/Microsoft CLIENT_ID + SECRET** | 用户不能用 OAuth2 登录；IMAP/POP3 + 应用专用密码可用 |
| **B** | Pro 账号/激活码/许可 | ①激活码校验服务端 ②UI 面（方案允许 ◐ 预留） | Pro 功能未启用；免费版 5 账户限制已可见 |
| **D** | 厂商推送（华为/小米/OPPO/vivo） | **零代码**（grep 0 命中）+ 四家凭据与签名指纹登记 | 进程被回收后靠周期同步（最短 15 分钟），达不到「新信 ≤5 分钟」 |

## 三、M3 未达标项（B/C/D）

| 档 | 项 | 具体缺什么 | 影响面 |
|---|---|---|---|
| **B** | OAuth2（鸿蒙） | 同 M2 + 浏览器授权页与回调 scheme 回填 | 同上 |
| **C** | JMAP 预留 | 仅到枚举层（`dto.rs`），无门面 | 方案标 ◐，符合预留口径 |
| **C** | 应用锁/生物识别 | 仅弹「本期挂起」说明（`TabPanes.ets`） | 鸿蒙侧无应用锁 |
| **D** | 自更新 | 方案标「商店」，未上架 | 无 |
| **D** | Pro 账号 | 三侧皆无 | 无 |
| **D** | Push Kit | **零代码** + AGC 推送服务未开通 | 同 M2 推送 |

## 四、§2.2 硬指标实测

| 端 | 指标 | 要求 | 实测/状态 | 证据 |
|---|---|---|---|---|
| M2 | 功能对齐 M1 | ≥95% | 88.5%（A）/ 96.2%（A+B） | 本表 §一 |
| M2 | 冷启动 | ≤2s | **343–498ms** | 多轮真机实测 |
| M2 | 搜索延迟 | ≤200ms | **p95=23–53ms**（不同负载下；1 万封库） | `r028_search_perf_test` |
| M2 | 包体 | ≤30MB/ABI | arm64 **25.7MB** / armv7 **20.4MB** | `build-manifest-v0.8.1.json` |
| M2 | 国内通道新信 ≤5 分钟 | — | **未达标**（厂商推送 S-01 为 D 档） | 见 §二 |
| M2 | 离线可读/可搜/可写草稿 | — | ✅ | SQLCipher 本地库 + 草稿表 |
| M2 | 五大商店 + Google Play | — | **未上架**（缺开发者账号与资质） | 外部条件清单 |
| M3 | 功能对齐 Android | ≥90% | 77.8%（A）/ 81.5%（A+B） | 本表 §一 |
| M3 | 冷启动 | ≤2s | ✅ 冷启无 panic（`hilog` 0 命中）；启动耗时未单独计时 | CH-B 实测 |
| M3 | 长时任务 IDLE 保活 ≥4h | — | **未实测** | 需 4 小时窗口 |
| M3 | 备份包互导（同 schema） | — | ✅ 实现 + 2 项端到端测试 | `r027_cross_device_backup_test` |
| M3 | API 12 基线下 HAP sideload | — | ✅ | HAP 装机 + 冷启通过 |
| M3 | HarmonyOS NEXT 应用市场上架 | — | **未上架** | 外部条件 |

## 五、已验证 vs 未取证（诚实分层）

### 5.1 真机取证（有证据文件或命令原录）

| 项 | 证据 |
|---|---|
| 向导三档可见（IMAP/POP3/OAuth2） | `docs/evidence/r026-wizard-pop3.png` |
| POP3 档文案为「POP3 服务器」 | `docs/evidence/r029-pop3-label.png` |
| 鸿蒙冷启无 panic | `hilog -x \| grep -iE 'panic\|undefined symbol\|checksum'` = 0 命中（命令原录见 manifest） |
| HAP 装机 + 启动成功 | `install bundle successfully` / `start ability successfully` |

### 5.2 真机观测但**未落盘**（如实标注，不计为已取证）

| 项 | 说明 |
|---|---|
| R-032 `imapHost=null` | CH-A 21:26–21:36 窗打出该日志，**但未存为证据文件** |
| F-28 「添加并同步」按钮可点 | 同窗观测 `bounds=[740,2173][935,2219]` 点击后保存成功，**截图未落盘** |

### 5.3 仅代码级

| 项 | 证据 |
|---|---|
| 正文按需补拉 | `ReadScreen.kt` 接线 + `MailRepository.messageBody`；真机验需 mock IMAP（成本 >30min，按裁定退 B） |
| HTML 撰写 | `r034_html_compose_test` 断言发出 `multipart/alternative` 含 `text/html` |
| F-37 语言菜单连开两次 | `bindSheet($$…)` 双向绑定；hvigor BUILD SUCCESSFUL |
| F-38 通知开关椭圆滑拨 | `.width(40).height(22)` 四处；hvigor BUILD SUCCESSFUL |
| 无障碍（底部 Tab 非零 bounds） | `contentDescription` + `testTag` + `semantics`；编译通过，真机复验待窗口 |

### 5.4 未取证

| 项 | 原因 |
|---|---|
| IDLE 保活 ≥4h | 需 4 小时无干扰窗口 |
| 鸿蒙长时任务/通知真机行为 | CH-B 窗口时间不足 |
| 阅读页五动作/手势/附件真机回归 | 同上 |

## 六、结论

- **代码与产物层面**：M2 88.5%/96.2%、M3 77.8%/81.5%，三端产物同源可证，core 全量测试 55 target 全绿
- **缺口性质**：2 个 B 档（OAuth2、Pro）均"只差外部件+薄接线"；3 个 D 档（厂商推送×2、Pro）为**未开工**
- **不夸大**：§5.2 两项是真机看过但无证据，§5.3 五项只有代码级，§5.4 四项未取证 —— 均不计入"已通过"
