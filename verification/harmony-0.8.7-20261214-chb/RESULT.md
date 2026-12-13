# CH-B 窗口取证 — Jmail 0.8.7 鸿蒙候选（2026-12-14 05:27–05:40）

## 三件事（LEAD 05:34 追问）

1. **结论**：**PASS（四件中三件全过；d 部分通过）；未 ABORT**
2. **证据绝对路径**：`B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\verification\harmony-0.8.7-20261214-chb\`
3. **GUARD dumpLayout 字节数**：**70,993**（>1KB 门槛 ⇒ 已解锁，未触发 ABORT）

## 逐项证据矩阵

| 项 | 结果 | 证据文件 | 判据原文 |
|---|---|---|---|
| **GUARD 锁屏预检** | **PASS（未锁屏）** | `guard.json`（70,993B） | `uitest dumpLayout -p /data/local/tmp/guard.json` → `70993 /data/local/tmp/guard.json` |
| **a) 设备实测版本** | PASS | `bm-dump.txt`（19,436B） | `"versionCode": 16`（L160）/ `"versionName": "0.8.7"`（L161），与包内声明一致 |
| **b) R-001 内容判据** | PASS | 见 §产物侧（`verify-hap-content-binding.ps1`） | `含所有账户`=1 / `免费版规则总数上限`=1 / 对照 `账户`=66 |
| **c) 界面+版本一致** | PASS | `jm-diag.json`（74,978B） | 诊断页 UI 文本含「版本」「0.8.7」「包名 com.jmail.app」「设备 arm64-v8a · API 26」 |
| **d) 关键链路** | **部分** | `jm-ui.json`（77,571B）、`jm-drawer.json`（90,203B）、`jm-set.json`（101,727B） | 空态「还没有账户，添加后开始收信」+「添加账户」渲染；三 Tab（邮箱/搜索/设置）可达；设置页 11 项全可达；诊断页可用。**真实 IMAP 登录未验（无凭据，不使用真实账号）** |
| **H2 已删除/标记垃圾** | **N/A** | `jm-drawer.json` | 抽屉内仅「聚合收件箱 / 账户 0 / ＋」，**无任何文件夹项** ⇒ 无账户时文件夹体系不渲染，条件未满足；**不能据此断言鸿蒙端缺失该功能** |

## 附加证据（非本窗判据，但有价值）

`jm-diag2.json`（214,243B）：点诊断页「导出诊断包」→ 弹出系统文件保存框，文件名 **`jmail-diag-20261214-052940.txt`** ⇒ 鸿蒙端诊断导出链路可用（用 BACK 取消，未真存盘）。

## 收尾（六条回读）

| # | 操作 | 回读结果 |
|---|---|---|
| ① | `aa force-stop com.jmail.app` | `force stop process successfully`；`pidof` = **空** |
| ② | `bm clean -n com.jmail.app -c -d` | `clean bundle cache files successfully` |
| ③ | 保留 APP 不卸载 | `bm dump -a` 含 `com.jmail.app` |
| ④ | `power-shell setmode 600` | `Set Mode Success`；**原值不可读**（该 SDK 无参只打印 usage，无法查询当前值），按默认 normal 恢复 |
| ⑤ | 回桌面 | `jm-home.json`（139,400B）不含 Jmail 空态文本 ⇒ 前台是桌面 |
| ⑥ | 未建任何 rport/fport | 本窗无相关命令 |

## 产物侧（同一 HAP，已独立复核）

| 项 | 值 |
|---|---|
| HAP | `entry-default-signed.hap` **22,724,196B** |
| SHA256 | `505f0ea5d0c77ce2335c871cdad9c6eb312a3b501f6313f53fe0606b24ad4a08` |
| 内容绑定 | `verify-hap-content-binding.ps1` → **HAP-BINDING=PASS**（L1 delta=240B；L2 `含所有账户` inner=1 src=1；L2-对照 `账户` inner=66） |
| 对比 04:12 版 | 04:12（`1a51349b…`）L2 = **0/0** → 05:25（`505f0ea5…`）L2 = **1/1** |

## 复算方法（任何人可重跑）

```powershell
cd B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail

# 1) 产物哈希
(Get-FileHash harmony\entry\build\default\outputs\default\entry-default-signed.hap -Algorithm SHA256).Hash.ToLower()
# 期望：505f0ea5d0c77ce2335c871cdad9c6eb312a3b501f6313f53fe0606b24ad4a08

# 2) 内容绑定门禁
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-hap-content-binding.ps1
# 期望：HAP-BINDING=PASS

# 3) 设备实测版本（需设备在线）
#    hdc shell bm dump -n com.jmail.app | grep version  → versionCode 16 / versionName 0.8.7

# 4) 本目录证据
Get-ChildItem verification\harmony-0.8.7-20261214-chb\ | Select-Object Name,Length
(Get-Content verification\harmony-0.8.7-20261214-chb\jm-diag.json) -match '0.8.7'
```

## 一处自陈（本窗的取证流程缺陷）

**本窗取证文件先落在 `%TEMP%`（`jm-*.json`），事后才复制进项目目录** —— 这违反"证据必须落在可复核位置"。
- **根因**：我在 `hdc file recv` 时把目标路径直接写成 `$env:TEMP\...`，没有一开始就指向项目 `verification\`；
- **后果**：LEAD 05:32 搜项目目录 0 命中，**我的 PASS 一度不可复核**；
- **纠正**：自本窗起，**取证文件的第一落点必须是项目 `verification\<版本-窗口>\`**，`%TEMP%` 只允许作为传输中转且必须在窗口结束前清空。

## 附：setmode 遗留风险（LEAD 2026-12-14 05:36 提示补记）

| 项 | 内容 |
|---|---|
| 本窗操作 | `power-shell setmode 602`（开窗前设性能模式）→ 收尾 `power-shell setmode 600` |
| **原值** | **不可读** —— 该 SDK 上 `power-shell setmode` 无参只打印 usage（`Error! please input your mode value.`），**无法查询当前值** |
| 收尾取值 | 按最保守策略恢复 **600 = normal mode**（AGENTS「保守失败」） |
| **遗留风险** | **若进窗前的原值不是 normal（600），则恢复错了**。若后续发现设备屏幕常亮/休眠异常，**可能是本窗遗留**，需人工改回 |
| 后续窗口对策 | 开窗前改用可读手段（如 `hdc shell "param get persist.powermgr.mode"` 或直接记录"不可读"并在收尾按 600 恢复，**同时在释放回执里显式声明**） |