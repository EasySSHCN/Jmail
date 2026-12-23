# ADR v0.3c：鸿蒙应用锁 Plan B —— 自研本地 PIN 应用锁（脱离系统 userAuth widget）

> 状态：**草案（Draft · 2026-12-16）· 待 项目负责人 拍板**（本文只做方案定型，不含实现）
> 影响面：仅 `harmony/entry/src/main/ets/` 约 4 文件 · **不动 core/** · 关联缺陷：R-20261216-002（池 227 条）
> 关联决策：docs/02 **D-15**（凭据/KDF 权威）、**D-11**（鸿蒙 ArkTS+Stage）、D-04a（分级加密）
> 登记：docs/02 §9.2 ADR 表（**注意：编号原任务指定 v0.3b 已被 2026-12-11「反钓鱼风险位 5 位」ADR 占用，本条按序取 v0.3c**）

---

## 1. 背景与动机（缺陷链条实况，2026-12-16 四窗实测）

### 1.1 系统方案两阶段缺陷，第一阶段已修，第二阶段 App 侧无法修

| 阶段 | 现象 | 定性 | 可修性 |
|---|---|---|---|
| ① 时序竞态 | gate 点击事务内 `instance.start()` 同步立即发起，与窗口焦点切换重叠 → auth widget 输入框未建立焦点（`PasswordAuthComponent onTextValueChange length:0`）→ 输入被捕获为空 | **已修**（四修：`AUTH_START_DELAY_MS=300` 延迟发起 + widget 就绪事件日志；复证窗 4 实证降级链按设计逐条生效） | 已闭环 |
| ② SA→App 结果回传 | 生物识别本体成功（SysUI hilog：`FaceAuthComponent face success`、`USER_AUTH_FINAL_CHOICE authType:2/1 authResult:0`），App 同毫秒回调一律 **12500000 GENERAL_ERROR**；组合[FACE,FP,PIN]+ATL1、单类型+ATL2 全部复现；token=yes/no 诊断已加（vc24 待复证窗实锤） | **平台缺陷嫌疑成立**（App 侧契约已穷尽：challenge 恒定合规、WidgetParam 为 d.ts 全部字段、ATL1/ATL2 均实测仍败、GetResultCodeV10 为系统内部转换 App 无接触点） | **App 侧无权修**（需华为工单/系统侧修复） |

证据链：`Jmail/evidence/applock-chb-cf-20261216/`、`applock-chb-cf2-20261216/`（窗 3/4 取证 18+ 件）、inbox 2026-12-16 14:17 窗 4 补充归因条目。

### 1.2 为什么选"自研 PIN"而不是继续等系统修复

- 应用锁是**安全功能**：0.8.12 若带伤发布（gate 弹出但永远解不开），用户会被**锁死在数据之外**，比没有应用锁更糟；
- 系统缺陷修复节奏不受控（华为工单无明确时限），且历史四窗已消耗大量真机窗口与 项目负责人 到场配合；
- 本地优先（D-01）的产品定位下，应用锁语义本质是"进 App 前的门"，用**本地凭据**实现与产品哲学一致；
- PIN 本地校验不触碰 `userAuth` 任何 API，**不依赖平台任何契约层行为**——缺陷面归零。

## 2. 方案：仅 PIN 本地校验应用锁

### 2.1 凭据存储（复用 D-15 同源 crypto，不新增格式）

- **PIN 哈希**经 core crypto 现有 hashing 复用（`jmail-crypto` Argon2id 参数表与 `secrets.enc` v1 / KEK 派生同源），产物 = salt(16B) + hash；存入鸿蒙 **preferences**（键 `applock.pin.v1`），不进 `secrets.enc`（无 AEAD 必要——PIN 本身就是验证因子，哈希比对即可）；
- 格式：`v1 | kdf(m,t,p) | salt | hash`，与 `secrets.enc` 头部风格同源，预留版本号便于后续升级；
- **校验纯逻辑（hasher）落在 ArkTS 侧不可行**——Argon2id 在 core。接线方案：`jmail-api` 新增两个轻方法 `applock_set_pin(pin)` / `applock_verify_pin(pin) -> bool`（或复用平台 trait 注入口，D-02 红线内），门面扩面属既有 ADR v0.1n 同模式；**此为唯一 core 触点，属"接口面扩充"非实现改动**。
- 开关与回读：沿既有 `AppLock.isEnabled(ctx)` preferences 通道（0.8.12 二修已接线的 `@StorageLink` gate 遮罩、EntryAbility 生命周期、TabPanes 回读**全部保留复用**），仅把"gate→userAuth"替换为"gate→PIN 输入页→verify"；开关置 ON 时强制要求设置 PIN（4~8 位数字）。

### 2.2 gate 自绘 PIN 输入页（ArkTS，DESIGN.md 口径）

- 复用现有 `AppLockGate` 组件壳（@StorageLink 原始布尔 STATE_KEY、authFailed 红色提示——均已实证有效），内容替换为 PIN 数字键盘/输入框 + 验证按钮；
- 验证走 `applock_verify_pin`；失败显示重试提示（四 locale 文案沿用二修模式）；
- 首次开启流程：设置页行点击 → 自绘"设置 PIN"页（输入+确认两次一致才落库）→ 开关 ON；不做"PIN 提示问题/找回"（本地锁语义，忘记 PIN = 重装/清数据，与系统锁屏 PIN 忘记的兜底一致，文案须明示）。

### 2.3 防暴力：自实现错误次数限制 + 递增延迟

- **规则（定格）**：连续错误 **5 次 → 延迟 30s**；再错 5 次（累计 10）→ **60s**；此后每 5 次 ×2（120s 封顶 900s）；
- 计数器与"最近失败时间戳"同存 preferences（`applock.attempts` / `applock.lockuntil`），**重启不清零**（保守失败：时间源用系统单调时间戳落盘，读不到按最保守策略=仍锁定，对齐工作区「保守失败」判据）；
- 延迟期 gate 显示剩余秒数，不提供任何绕过；成功解锁即清零；
- 排除项（已评估并排除的替代）：纯内存计数=重启即绕过（排除）；本地擦除式数据锁（wipe after N 次）=本地优先产品语义下误伤成本过高，不在本 ADR 范围。

## 3. 与 Android 口径差异：跨端一致性取舍

| 维度 | Android（维持不变） | 鸿蒙（本 ADR 提案） |
|---|---|---|
| 凭据类型 | 系统凭据（BiometricPrompt：生物+锁屏知识因素，ATL 语义由平台保证） | 自研 PIN（4~8 位数字，本地哈希校验） |
| 生物识别 | 可用 | **失去**（PIN-only） |
| 防暴力 | 系统级（限流/指数退避由 OS 承担） | **自实现**（§2.3 规则） |
| 依赖面 | 平台凭据契约（Android 侧实测工作正常） | 零平台依赖（回传缺陷免疫） |
| 忘记凭据兜底 | 系统（Google/锁屏重置） | 文案明示"忘记 PIN 需重装清数据" |

**取舍说明**：这是**有意的降维**而非疏漏——安全语义上，PIN-only 弱于"生物+系统防暴力"；但鸿蒙系统链路当前**功能性不可用**（解不开=锁死），"不可用的强安全"劣于"可用的弱安全"。跨端口径在 docs/02 §10/06 专项以"平台凭据可用性分端策略"一句话记清：**Android=系统凭据（生物可用），鸿蒙=自研 PIN（平台缺陷规避）**；后续华为工单修复实锤后，可按本 ADR §6 条件回切系统方案，届时本 ADR 标记 Superseded。

## 4. 影响面 / 升级路径 / 风险清单

### 4.1 影响面（约 4~5 文件，不动 core 除门面两方法）

| 文件 | 变更 |
|---|---|
| `harmony/entry/src/main/ets/security/AppLock.ets` | userAuth 编排替换为 PIN 验证编排；防暴力计数器；保留 gate 壳与 STATE_KEY |
| `harmony/entry/src/main/ets/pages/Index.ets`（gate 挂载，已接线不动） | 仅 gate 内容换 PIN 输入组件 |
| `harmony/entry/src/main/ets/components/TabPanes.ets` | 开关流程改"设置 PIN 页"；aboutToAppear 回读沿既有 |
| （可选新增）`security/PinPadGate.ets` | 自绘 PIN 输入组件独立成文件便于单测 |
| `core/crates/jmail-api` | +`applock_set_pin` / `applock_verify_pin` 两方法 + bindings regen（v0.1n 同模式，UniFFI/NAPI） |

core 其余、Windows、Android **零改动**；单测沿 `harmony/tests/applock-hotfix.test.mjs` 扩防暴力纯函数用例。

### 4.2 升级路径二选一（供 项目负责人 拍板）

- **A：0.8.12 内切换**（vc 再 bump，vc24 未发布可直接替换）——优点：不发"带伤版本"；缺点：0.8.12 已四轮 hotfix，口径上"单 hotfix 内两次方案切换"需要在池条目与 CHANGELOG 注记清楚；
- **B：0.8.13**——优点：0.8.12 作为"权限+接线修复"干净收口、PIN 锁独立发布便于归因；缺点：若 vc24 复证窗 token=no 实锤赶不及，0.8.12 要么跳发要么带缺陷。
  **建议**：若复证窗（req-mxpquzuf-j11n1c）token=no 实锤 → 走 A（0.8.12 内切换）；若 token=yes（说明 300ms 延迟已治好时序竞态且回传恢复）→ 本 ADR 归档为备而不启用，0.8.12 正常发。

### 4.3 风险清单

| # | 风险 | 缓解 |
|---|---|---|
| R1 | PIN 哈希被离线暴力（preferences 可被 root 提取） | Argon2id 高 cost 参数；明示"应用锁≠数据锁"——数据本体仍有 D-04a 分级加密兜底 |
| R2 | 忘 PIN 锁死 | 开启时强提示文案；风险评估为"与系统锁屏忘记同型" |
| R3 | 门面扩面触发 bindings/so 全链重生成（与 0.8.12 HAP 流程叠加） | 按 v0.1n 既有模式；HAP 脱敏三层判据照走 |
| R4 | 用户从"系统生物"心智迁移到"PIN"的体验落差 | 设置文案+CHANGELOG 说明；华为修复后回切（§6） |
| R5 | 防暴力时间戳时间源不一致导致误判 | 落盘绝对时间戳+读不到按最保守锁定（保守失败纪律） |

## 5. 触发条件（启用判定，按 项目负责人 拍板口径）

1. **主触发**：vc24 复证窗 token 诊断 = **no**（SA 回传缺 token 嫌疑实锤）→ App 侧修无望 → 启用 Plan B；
2. **次触发**：token 诊断不可判但华为工单提交后 **无果/超时**（无明确修复时间线）→ 启用；
3. **不触发**：vc24 复证通过（回传恢复正常）→ 本 ADR 归档备案，系统方案维持。

## 6. 回切路径（华为修复后）

AppLock.ets 保留 userAuth 编排为可选实现（feature flag 或直接回切），PIN 路径作为兜底逐步下线；届时另立 ADR 记录回切并撤销本条的鸿蒙 PIN 口径。
