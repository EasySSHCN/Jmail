# R-006 IDLE 4h 保活验证方案（夜间长驻窗用）

> 状态：**未验证**（需 ≥4h 连续窗口）
> 不阻塞 v0.8.1 发布，但 objective 第三批的最后一项
> 本文是执行预案，窗口批下来即可照跑

---

## 一、要验什么

`IdleForegroundService` 维持 IMAP IDLE 长连接的能力：

| 判据 | 说明 |
|---|---|
| **连接存活 ≥4h** | mock 侧应看到持续的长连接，无异常断开 |
| **29 分钟预算生效** | IMAP 服务端通常 30 分钟无操作断开；代码里应有主动重发 IDLE（`imap.rs:528 idle_once` + `run_idle_loop` 29 分钟预算） |
| **断线自动重连** | 若 mock 侧主动断开，服务应在退避后重连 |
| **无进程死亡** | 4 小时内 `pid` 不变 |
| **crash 0** | 全程 logcat 无 crash |

## 二、前置条件

```
① 账户已建（IMAP 127.0.0.1:1143 + 明文开关）
② 设置页开「实时收信」（IdleForegroundService 启动）
③ adb reverse tcp:1143 全程保活（关键！4 小时内会掉无数次）
④ 通知权限已授予（IDLE 收到新邮件时会发通知，与本项无关但会影响日志）
```

## 三、代码依据（先读清楚再验）

```
IdleForegroundService.kt       前台服务，ACTION_START 启动
  → 循环 run_idle_loop
engine.rs:1149  pub async fn run_idle_loop(...)
imap.rs:528     async fn idle_once(&mut self, folder: &str, max_wait: Duration)
imap.rs:530     if !Capabilities::from_list(&self.capabilities).idle { ... }   ← 需服务端声明 IDLE
```

**关键**：`imap.rs:530` 检查 `CAPABILITY` 里有没有 `IDLE`。**我的 mock 目前只回 `* CAPABILITY IMAP4rev1 AUTH=PLAIN` —— 没有 IDLE！**

所以跑之前**必须先修 mock**：
```python
# 当前
self.send("* CAPABILITY IMAP4rev1 AUTH=PLAIN")
# 应为
self.send("* CAPABILITY IMAP4rev1 AUTH=PLAIN IDLE")
```

并实现 `IDLE` / `DONE` 命令处理：
```
C: A0010 IDLE
S: + idling
   （等待，或超时后服务端主动发 * n EXISTS）
C: DONE
S: A0010 OK IDLE terminated
```

## 四、mock 侧需要补的三件事

| # | 缺什么 | 影响 |
|---|---|---|
| 1 | `CAPABILITY` 里加 `IDLE` | 不加则 App 直接跳过 IDLE（`imap.rs:530` 守卫） |
| 2 | `IDLE` / `DONE` 命令处理 | 不加则 App 发出 IDLE 后收不到 `+ idling` 会超时 |
| 3 | 定期推送 `* n EXISTS`（模拟新邮件） | 可选，用于验"IDLE 收到新邮件 → 拉取 → 通知" |

## 五、执行步骤（4 小时窗口）

```
T+0:00   修好 mock（含 IDLE）→ 启动 → reverse → 装 debug → 过三屏
T+0:10   建账户（IMAP 127.0.0.1:1143 + 明文开关）→ 出 4 封
T+0:15   设置页开「实时收信」→ 确认 IdleForegroundService 起来
           dumpsys activity services | grep -i idle
T+0:20   记录基线：pid / mock 连接数 / logcat 清空
T+0:20→  ★ 保活循环（每 60s）：
           - reverse --list 校验，掉了重建（4 小时会掉很多次）
           - 记录 pid（应不变）
           - 每 15 分钟抓一次 mock 侧连接状态
           - 每 30 分钟抓一次 logcat 里 IDLE 相关行
T+4:20   验收：
           - mock 侧连接是否连续（或按 29 分钟预算重发）
           - pid 是否始终不变
           - crash 0
           - 若有新邮件推送：IDLE 是否即时拉取
```

## 六、判据

| 结果 | 结论 |
|---|---|
| 4h 内 pid 不变 + mock 连接按 29 分钟周期重发 + crash 0 | ✅ **PASS** |
| pid 变了（服务被系统杀） | ❌ 记录"进程被回收"，附 `dumpsys activity services` 与 logcat |
| mock 连接持续但 App 无重发（>30 分钟静默） | ❌ 记录"29 分钟预算未生效" |
| reverse 掉线导致连接断 | 环境问题，重建后重置该段计时 |

## 七、风险与注意事项

1. **4 小时窗口是硬约束**——中途不能释放，否则作废
2. **设备休眠**：EMUI 省电策略可能杀后台服务。需先 `settings put global stay_on_while_plugged_in 3` 保屏幕常亮（或用 `dumpsys deviceidle` 查 Doze 状态）
3. **reverse 会掉很多次**——4 小时内可能有几十次，保活循环必须可靠
4. **mock 必须先支持 IDLE**，否则 App 直接跳过（这是最容易漏的前置）

## 八、结论

**这项验证的前置工作量不小**（改 mock 支持 IDLE + DONE），而且需要 4 小时连续窗口。

**建议**：
- 若 v0.8.1 已可发布，此项**留到 v0.8.2 或专门的稳定性测试轮**
- 若要做，先花 30 分钟把 mock 的 IDLE 支持做好并离线验证（用 Python imaplib 或手工 socket），再申请窗口

**不应在没准备 mock 的情况下直接开 4 小时窗口**——那是 4 小时白占。
---

## 九、前置完成情况（2026-12-12 11:02 更新）

**mock 的 IDLE 支持已完成并验证**：

```python
# CAPABILITY 现在包含 IDLE
self.send("* CAPABILITY IMAP4rev1 AUTH=PLAIN IDLE")

# IDLE / DONE 处理
def handle_idle(self, tag, line):
    self.send("+ idling")
    self.send("* %d EXISTS" % len(MESSAGES))   # 模拟空闲期新邮件
    # select 等待 DONE，收到则回 "OK IDLE terminated"，超时则 "OK IDLE timeout, session kept"
```

**imaplib 实测**：
```
capabilities: ('IMAP4REV1', 'AUTH=PLAIN', 'IDLE')
has IDLE: True
idle response: b'+ idling'
done response: b'* 4 EXISTS'
```

**所以第四节列的三个前置，第 1、2 项已完成**（第 3 项"定期推送 EXISTS"已顺带实现——每次 IDLE 会话推一次）。

**现在只差 4 小时窗口。**