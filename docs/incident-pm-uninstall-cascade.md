# 事故记录：`pm uninstall <pkg>.debug` 连带删除 release 包

> 状态：**现象已复现一次，机制未明**（不当作已解决）
> 首次记录：2026-12-12 19:11

---

## 一、现象

| 时间 | 动作 | 回读结果 |
|---|---|---|
| 19:07:37 | 操作前基线 | `cn.jmail.app` 存在，`versionName=0.8.1-cn`，firstInstall 18:58:07 |
| 19:07:51 | `install -r app-cn-arm64-v8a-debug.apk` | **`cn.jmail.app` ✓ / `cn.jmail.app.debug` ✓（两个都在，已确认）** |
| 19:10:14 | 建账户、跑验证 | 正常 |
| 19:11:18 | `pm clear cn.jmail.app.debug` → `Success`<br>`pm uninstall cn.jmail.app.debug` → `Success` | **`pm list packages \| grep -i jmail` 返回空**<br>`pm path cn.jmail.app` 返回空<br>`pm path cn.jmail.app.debug` 返回空 |
| 19:11:32 | `install -r Jmail-0.8.1-cn-arm64.apk`（25,722,102B） | `Success`，`versionName=0.8.1-cn` |
| 19:11:41 | `teardown-verify.ps1` | `TEARDOWN-RESULT=PASS` |

**关键事实**：`install -r` debug 之后**确实两个包并存**（有回读证据），`pm uninstall <debug>` 之后**两个都没了**。

## 二、机制：未确定

已排查但无结论：

| 排查项 | 结果 |
|---|---|
| logcat 里的 PackageManager 卸载记录 | 未找到（只有 `RcsPackageManagerUtils: onReceive packageName:cn.jmail.app`，是监听不是卸载） |
| 是否 `pm uninstall` 匹配了前缀 | 不确定（命令给的是精确包名 `cn.jmail.app.debug`） |
| 是否 sharedUserId 导致 | 未验证 |
| 是否 HarmonyOS PackageManager 特有行为 | **怀疑但未证实**（设备是 `com.huawei.android.launcher` 的 HarmonyOS） |

**结论：现象真实存在，机制不明。不要假设"下次不会发生"。**

## 三、防护

1. **收尾第 4 步**（写进 `AGENTS.md`）：卸载 debug 后必须回读 release
2. `teardown-verify.ps1 -AlsoRequireRelease <包名>`：脚本内置校验
3. 恢复包固定放 `releases/v0.8.1/Jmail-0.8.1-cn-arm64.apk`（已验证可装）

## 四、待查方向（若再次发生）

```
① 复现时抓完整 logcat（不过滤）
② 查 dumpsys package 的 sharedUserId / 安装来源
③ 用 adb shell pm uninstall --user 0 明确指定用户
④ 对比 AOSP 设备上同样操作是否复现
```