# 写动作取证方法（可复用于所有"服务端上推类"验证）

> 2026-12-12 Jmail R-20260312-003 写侧取证成功后的方法论沉淀。
> 适用于任何"客户端本地操作 → 需要上推到服务端"的验证场景（IMAP flags、CalDAV、WebDAV 等）。

## 一、问题形态

客户端把操作**先作用在本地**，再通过队列/触发器异步上推服务端。因此：

- **看 UI 没用**：星标点了、图标变了，但服务端可能一个字都没收到
- **看本地 DB 不够**：DB 改了只证明"本地生效"
- **必须看到服务端侧的协议原文**才算取证

Jmail 的实际链路（代码级）：
```
点星标
  → MailRepository.setMessageFlags        (本地 DB 更新, UI 立即反映)
  → core lib.rs:2997 push_sync_op         (写 sync_ops 队列, payload 含 uid/uidvalidity/flags)
  → 下次 full_sync 末尾 engine.rs:413 replay_pending_ops()
  → engine.rs:1008 store_flags()          (发 UID STORE)
```

**关键**：中间隔着"等下一次同步"，不是点击即发。

## 二、四条死路（先排除，省时间）

| 方式 | 实测结论 | 原因 |
|---|---|---|
| `input swipe` × 8（模拟下拉刷新） | ❌ 不触发 `PullToRefreshBox` | Compose 的 nestedScroll 对合成事件不敏感 |
| `input keyevent 131`（F5） | ❌ 代码级禁用 | `JmailApp.kt:346 if (!desktopEq) return@handler false`；`desktopEq` 要求物理键盘 |
| Ctrl+K 命令面板 | ❌ 同一守卫 | 同上 |
| 冷启动（`force-stop` + `am start`） | ❌ 不触发首同步 | App 启动不自动 sync |

**这四条都试过并有实证，别再走一遍。**

## 三、有效方法：WorkManager 周期同步 + reverse 保活

### 3.1 核心三要素

```
① reverse 保活循环（20s 检查，掉线重建 + 重置计时 T0）
② 切后台 HOME（前台不触发 WorkManager）
③ 等 12-15 分钟（周期 15 分钟，从 App 首次启动算起）
```

### 3.2 保活循环为什么是关键

上一轮窗口失败的真因：`adb reverse` 在等待中被**另一个会话的 `adb reverse --remove-all`** 静默清掉，而我没有检查。

```
08:38  建 reverse
08:41  切后台开始等
08:50  发现 reverse 空（等了 9 分钟才发现）
      → WorkManager 若在 08:41-08:50 跑过，连接必然失败
      → 整轮作废，且无法判定 WorkManager 到底跑没跑
```

**修正后的循环**：
```powershell
while((Get-Date) -lt $deadline){
    $rl = @(& $Adb -s $S reverse --list 2>&1 | Where-Object { $_ -match $Port })
    if($rl.Count -eq 0){
        & $Adb -s $S reverse tcp:$Port tcp:$Port
        $t0 = Get-Date        # ★ 重置计时：掉线期间的同步必然失败
    }
    检查 mock 计数 / UID STORE
    Start-Sleep -Seconds 20
}
```

### 3.3 权限弹窗必须处理（两次）

debug 包首启必弹 `POST_NOTIFICATIONS`（`com.android.permissioncontroller` 抢前台），导致：
- 前台断言失败 → 脚本中止
- 中止后重装 → 再弹窗 → 循环

**修法**：`Dismiss-PermissionDialog` 在 `am start` **之前和之后各调用一次**，点掉"允许"再断言。

### 3.4 判据

```
主判据：mock 侧出现 UID STORE 原文
       UID STORE 4 FLAGS.SILENT (\Seen)
       UID STORE 4 FLAGS.SILENT (\Flagged)     ← 星标上推
次判据：CMD> A0001 计数 1 → 2（证明第二轮 full_sync 发生）
```

## 四、mock 侧的两个坑（都踩过）

### 4.1 缺 UID 前缀命令
Jmail 全程用 UID 语义（`imap.rs` L423/456/792/661），而原 mock 只实现无前缀 `FETCH/SEARCH/STORE`。
→ 必须实现 `UID FETCH / UID SEARCH / UID STORE / UID COPY`。

### 4.2 `FLAGS` 的替换语义
```
UID STORE 4 FLAGS.SILENT (\Flagged)    ← 没有 + 号 = 替换整个集合
UID STORE 4 +FLAGS.SILENT (\Flagged)   ← 有 + 号 = 追加
```
原 mock 只写了 `+FLAGS`（add）和 `-FLAGS`（remove）分支，**缺 `else`（替换）**，导致回读 `flags=[]`，看起来像"客户端发了空 FLAGS"。

## 五、完整操作序列（可照抄）

```
0. mock 启动（含 UID 命令 + 替换语义 + 可观测 flags）
1. adb reverse tcp:1143 tcp:1143；reverse --list 确认
2. 装 debug APK（含 Dismiss-PermissionDialog，启动前后各一次）
3. 过三屏 → 建账户（含"明文/无加密"开关）→ 同步出 N 封
4. 做要验的操作（如点星标）
5. 切后台 HOME
6. ★ 保活等待循环（20s 检查 reverse + 计数），等 12-15 分钟
7. 看到 UID STORE 原文 → 取证成立
8. 收尾：pm clear / uninstall debug / 恢复 release / reverse --remove <自己的端口>
```

## 六、一句话总结

**这类验证的难点不在"操作"，在"等对时机"和"别让通路在等待中断掉"。**
前五轮的失败全部是这两条，不是产品问题。

---

## 附：本轮实证数据（2026-12-12）

```
09:04:49  fields: email=True imap=True port=True pass=True      （建账户）
09:05:08  mailbox has mock messages = True                      （4 封，A0001=1）
09:05     点星标成功
09:08     冷启动测试 → A0001 仍 = 1                              （死路④实证）
09:06:04  ★ reverse 掉了 → 保活循环重建 #1，重置 T0
09:17:55  ★ A0001=2 UID STORE=4                                 （12 分钟后 WorkManager 触发）
09:24     结束，reverse 重建 1 次
```

证据文件：
- `docs/evidence/pending-merge/v081-write-action-VERIFIED.log`
- `docs/evidence/pending-merge/w17-mock-imap.log`
---

## 七、附带机会：同一次 WorkManager 触发可同时验"后台同步 + 新邮件通知"

写动作取证那次（09:17:55 WorkManager 触发）**其实还顺带跑通了后台同步**——只是我当时只盯着 `UID STORE`，没看通知栏。

### 代码依据
```
SyncWorker.doWork()                     ← WorkManager 每 15 分钟调用
  → 隐私门禁 → core 初始化 → 遍历启用账户 syncAccount
  → 新邮件 → SyncWorker.kt:81 NotifyHelper.newMail(...)      ← 通知在这里发
  → 失败命中 TLS 关键词 → NotifyHelper.notifyTlsOnce(...)     ← 安全提醒
IdleForegroundService.kt:212 NotifyHelper.newMail(...)         ← IDLE 通道也发
```

### 所以一次等待可验三件事
| 判据 | 观测点 |
|---|---|
| 后台同步发生 | mock `CMD> A0001` 计数 +1 |
| 写动作上推 | mock `UID STORE` 原文 |
| **新邮件通知** | `dumpsys notification --noredact \| grep -i jmail` 或通知栏 dump |

**下次跑 WriteManager 等待窗口时，第 6 步（保活循环）里应同时记录通知状态**：
```powershell
$notif = (& $adb -s $S shell "dumpsys notification --noredact 2>/dev/null | grep -i 'pkg=cn.jmail'" 2>&1) -join ' '
# 有输出 = 通知已发
```

### 注意
- 通知只在**后台通道**发（前台手动同步不弹），所以必须处于后台状态
- `NotifyHelper.newMail` 内部有 `allowed(context, accountId)` 门禁（通知总开关 + 账户静音）
- 首次启动会弹 `POST_NOTIFICATIONS` 权限框，**必须点"允许"**，否则通知发不出来（`notificationsGranted` 为 false）