# ADR v0.3b：`message.risk_flags` 采用 **5 位口径**（punycode 并入位 0，SPF/DKIM/DMARC 合为位 2）

> 状态：**已采纳（Accepted · 2026-12-11）**· 触发原因：独立安全复审 P1-9（实现 5 位 vs docs/07 §12 的 9 位）
> 影响面：`core/crates/jmail-mail`（位定义与判定）、`core/crates/jmail-store`（risk_flags 列）、阅读页横幅三态
> 关联：docs/07 §12（已加单行口径提示）、docs/02 §5.1（`message.risk_flags` INTEGER 位掩码）

## 1. 冲突事实

- **实现**（`core/crates/jmail-mail/src/lib.rs` `mod risk`）：5 位。
- **docs/07 §12.1**（历史口径）：9 位，且 §12.2 写「bit0/1/3 置位即红」。
- 二者三位映射不同，UI 若按 docs 实现会读错位（例如把 `1<<2` 当 Reply-To 不匹配，实际是认证失败）。

## 2. 决策：以 5 位为准（实现不改，文档归一）

| bit | 含义（现行） | 与 9 位历史口径的对应 |
|---|---|---|
| 0 | 显示名/域名仿冒（**含 Punycode 与同形字**） | 9 位 bit0 + bit1 合并 |
| 1 | Reply-To 与 From 域不一致 | 9 位 bit2 |
| 2 | **Authentication-Results 失败（SPF/DKIM/DMARC 任一 fail/softfail/permerror）** | 9 位 bit5+6+7 合并 |
| 3 | 链接文本与真实 URL 不一致 | 9 位 bit3 |
| 4 | 危险附件类型 | 9 位 bit4 |

### 2.1 合并理由

1. **Punycode 不是独立风险信号**：`is_punycode_domain` 的命中语义 = "From 域是 punycode（可能是同形字伪装）"，与 bit0 的判定在同一处、同一输入上完成（`analyze_risk` 中「显示名仿冒 / From 域 punycode」两分支都在算 `SPOOFED_DISPLAY`）。拆成两位只会让 UI 需要处理「两位同真」的冗余态。
2. **SPF/DKIM/DMARC 对用户是同一个结论**：「这封邮件的发件域认证没过」。拆三位＝UI 必须为 `000/001/010/100/…` 8 种组合各写一套文案，而阅读页只有三态横幅（绿/黄/红）。合并成位 2 后，`auth_results` 原文仍逐项存库（`message.auth_results`），头详情面板照旧展示三行明细 —— 信息不丢，只是**风险位**收敛为一个布尔判断。
3. **位宽收益**：5 位留出 bit5~ 给后续信号（如首次联系人、附件双击执行），不必再动映射。

### 2.2 三态横幅阈值（按 5 位重写）

| 横幅 | 条件（`flags` = `message.risk_flags`） |
|---|---|
| 🔴 红（仿冒风险，谨慎操作） | `flags & (bit0 | bit1 | bit3) != 0`（显示名仿冒 / Reply-To 不匹配 / 链接文字与目标不一致） |
| 🟡 黄（无法验证 / 部分未通过） | 红条件不成立，且 `flags & (bit2 | bit4) != 0`（认证失败 / 危险附件）；或 `auth_results` 缺失/none/softfail |
| 🟢 绿（已验证） | 红黄条件均不成立，且 `auth_results` 三项全 pass |

> 注：docs/07 §12.2 现有文案「任一 fail 或 bit0/1/3 置位即红」在 5 位口径下会把「认证失败」判成红。按本 ADR 的口径应为：认证失败（位 2）进**黄**（"无法确认发件人身份"），`bit0/1/3` 才进红。若 UI 已按 9 位实现，需按上表改判定函数（改动点集中在横幅阈值一处）。

## 3. 落地要求

1. `docs/07` §12 顶部已加单行提示（本 ADR 为现行口径），**其余正文不动**（历史表格保留作为沿革证据）。
2. 三端 UI 的横幅阈值判定统一引用 `jmail_mail::risk` 常量（禁止裸写字面量 `1<<n`）。
3. 新增风险位必须走 ADR：位号分配、`RiskInput` 输入项、`analyze_risk` 判定、docs/07 口径四处同时改。
