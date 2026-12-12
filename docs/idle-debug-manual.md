# IDLE 调试手册（2026-12-12 R-006 窗口产出）

> 别人再碰这条线，照这份走能省半天。

---

## 一、先理解链路（否则会误判）

```
SettingsScreen.kt:268  开关切换 → IdleForegroundService.start(context)
IdleForegroundService  前台服务，ACTION_START 启动 → 循环
engine.rs:1159         run_idle_loop(&mut self, folder_name, shutdown)
  engine.rs:1169         let budget = if failures == 0 { IDLE_MAX_DURATION } else { 5s };
  engine.rs:1085         idle_step(folder, budget)
    imap.rs:528            idle_once(folder, max_wait)
      :534                   write_line("{tag} IDLE")
      :536                   read_line_timeout(10s)   ← 等 "+ idling"，失败就 Err
      :537-539               若不是 Continuation → Err("IDLE 未进入等待态: {实际行}")
      :541                   read_line_timeout(max_wait)  ← 等事件；Timeout 时返回 Ok(Quiet)
      :552                   write_line("DONE")
      :554-563               read_line_timeout(10s) 等 tagged OK
  engine.rs:1180         Ok(_) => failures = 0        ← 注意：Quiet 也是 Ok！
  engine.rs:1187-1196    Err => failures++ → idle_reconnect_backoff_ms(failures) 退避
```

**退避阶梯**（`lib.rs:154` 附近）：
```rust
match failures {
    0 => 0,  1 => 1_000,  2 => 5_000,  3 => 15_000,  4 => 60_000,
    _ => 5 * 60_000,      // 失败 >=5 次 → 5 分钟
}
```

---

## 二、三个必踩的坑（本窗口逐个踩过）

### 坑 1：「实时收信」开关是开的，服务不启动

```kotlin
// SettingsScreen.kt:268
onCheckedChange = { v ->
    realtimeOn = v
    PrefsStore.setRealtimeEnabled(context, v)
    if (v) IdleForegroundService.start(context) else IdleForegroundService.stop(context)
}
```

**只在"切换到开启"时启动**。如果开关已经是 `checked=true`，点它是"关闭"，不会触发 `start()`。

**正确做法**：关掉 → 打开（两次 onChange）。

**验证**：`dumpsys activity services cn.jmail.app.debug | grep -i idle` 应出现 `ServiceRecord{... IdleForegroundService}` + `isForeground=true`。

### 坑 2：reverse 掉线后服务不自动重连

`IdleForegroundService` 的连接是**启动时建立**的。reverse 掉线后即使重建，服务也不会重连。

**正确做法**：重建 reverse **之后必须重启服务**（关→开开关）。

### 坑 3：mock 的 IDLE 行为直接影响判据可验性

演进过程（三次）：

| 版本 | mock 行为 | 结果 |
|---|---|---|
| v1 | `+ idling` 后**立即** `* n EXISTS` | 客户端秒级重连（`A0290`–`A0293` 一秒内跑完），日志爆炸 |
| v2 | `+ idling` 后 `sleep(30)` 再推 EXISTS | 仍 30 秒一轮 |
| **v3（正确）** | `+ idling` 后**绝不推 EXISTS**，`deadline_seconds = 3600` | 连接纯保持，让客户端自己数到 29 分钟 |

**关键**：推 EXISTS 会让客户端 `DONE → SELECT → FETCH → 再 IDLE`，连接永远是新的，**29 分钟预算永远触发不了**——那个判据就废了。

---

## 三、怎么读日志判断"IDLE 到底成没成"

### mock 侧（`scripts/mock_imap.py` 的 stdout）

```
# IDLE 会话建立成功
CMD> A0005 SELECT "INBOX"
CMD> A0006 IDLE
（保持 29 分钟）
CMD> DONE
（mock 应回 "<tag> OK IDLE terminated"）

# IDLE 握手失败（本窗口实际情况）
CMD> A0006 IDLE
CMD> DONE          ← 立即，说明 idle_once 在 +idling 检查处失败后仍发了 DONE
connection from ...  ← 重连
CMD> A0007 CAPABILITY ... A0010 IDLE → DONE   ← 循环
```

### 会话间隔能反推 failures 累积

本窗口实测：`61s / 5m03s / 5m04s / 5m01s`

对照退避阶梯 → **第 5 档（5 分钟）** → 说明 `failures ≥ 5`，即**每次 `idle_once` 都在失败**。

**注意**：不要看到"5 分钟间隔"就以为"5 分钟预算"。`budget` 只有 `29min` 或 `5s` 两档，5 分钟是**退避睡眠**。

---

## 四、一个容易搞错的地方（我自己搞错过）

**`IdleEvent::Quiet` 是 `Ok` 不是 `Err`**。

```rust
// imap.rs:548
Err(ProtocolError::Timeout(_)) => IdleEvent::Quiet,
```

所以 `budget = 5s` 那轮 `Timeout` → `Quiet` → `Ok(_)` → `failures = 0` → **下一轮 budget 回到 29 分钟**。

**budget 是可恢复的。** 我看到"5 分钟间隔"就推断"budget 降级不可恢复"是错的——真因是 `idle_once` 在 `+idling` 检查处失败，`failures` 一路累积到退避顶档。

---

## 五、下一步定位（v0.8.2）

### 路线 A：真实 Dovecot（推荐）

mock 的协议细节本身就是变量。用真实 IMAP 服务器能把"IDLE 是否保持 29 分钟"直接测出来，绕开 `+ idling` 格式的所有嫌疑。

```
① 本机起 Dovecot（或 docker）
② 建测试账户 + 4 封邮件
③ adb reverse 到 Dovecot 端口
④ 建账户（Security.NONE 或 STARTTLS，视 Dovecot 配置）
⑤ 重复本手册的验证流程
```

### 路线 B：让 Rust 日志可见

`IDLE 未进入等待态: {实际行}` 这个文本是关键线索（能直接看到客户端读到了什么）。

但注意：**`eprintln!` / 放宽 `cfg!(debug_assertions)` 这类改动不能带进发布包**，需单独评估（或只在 debug build 里开）。

---

## 六、R-006 的三段式口径（结项用）

```
IDLE 机制启动：      ✅ 已验证（1h 窗口内：服务 present / isForeground=true / IDLE 命令已发出）
IDLE 会话建立：      ❌ 失败（idle_once 在 +idling 检查处返回 Err，failures 累积到退避顶档）
29 分钟预算：        ❌ 无法验证（前提不成立——会话没建立）
4h 持续稳定性：      未验证（需长驻窗）
```

**不阻塞 v0.8.1。**
