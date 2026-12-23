# M2-W3 波次报告：移动端四语言 + 品牌区双态对齐（v0.6.0）

> 波次：M2-W3（项目负责人 指令 2026-12-10）· 执行：项目协调（实现双 Flash 子代理并行 + 评审三子代理 + GLM-5.4 独立终审）· 发布：v0.6.0 全渠道（项目负责人 授权自主闭环）

## 1. 交付概览

| 需求 | Android | 鸿蒙 |
|---|---|---|
| 品牌色与 Windows 端一致（浅/暗双主色调） | Tokens.kt/Theme.kt 对齐 tokens v0.2.0（W1-W2 已基线，本波全源码审计零散落） | base/dark color.json 对齐 + 9 处 Color.White token 化（c_on_brand 新派生槽位） |
| 品牌区 LOGO+字符对齐（项目负责人 真机反馈②） | logo_plate 双态（drawable/drawable-night）+ JmailBrandRow 拆字四色 | logo_plate 双态（base/dark·media）+ BrandHeader 拆字四色 |
| 四语言（简中/繁中/英/韩） | values-ko 157 键×4 文件 + PrefsStore AppLanguage 枚举 + attachBaseContext wrapLocale + 设置页语言行 AlertDialog | ko_KR 63 键×4 + AppScope ko_KR + LocalePrefs + setAppPreferredLanguage + 语言行 summary + bindSheet 半模态 |
| 英韩文长度适配 | SettingRow summary/批量条/向导/抽屉 maxLines=1+Ellipsis | tabItem/SettingsRow/ThreadListPane/向导 constraintSize 弹性 |
| 项目负责人 真机反馈①（鸿蒙无账户显「已同步」绿点） | —（Android 原本正确 Idle→return） | ThreadListPane idle 分支删除（完成消失口径对齐） |

## 2. 质量闭环

- simplify-review 三视角（复用/质量/效率）11 发现 → 裁决修复 10（enum 化/判重/unwrap/dispose/死信号转消费信号/hilog/sheet 高度 token/ALL 单源/`!!`/注释修正）、跳过 1（LocaleOption class 风格类）
- GLM-5.4 独立终审：10 项修复逐项 PASS + 回归扫描全绿 + 3 必改返工（鸿蒙向导国际化 17 键×4 / 无主题键 read_no_subject×4 / 鸿蒙语言行 summary）全落地
- 资源机检：Android 157 键×4 零缺失 / 鸿蒙 63 键×4 零 diff / 占位符 %1$s×%1$d 四端零漂移 / 语言自名键四文件同值

## 3. 真机内测（证据 <内部证据>*）

- Android Mate40Pro（adb Android 真机）：7 项全 PASS——装机冷启 1236ms 零 FATAL / 语言行+对话框五项自名 / English·한국어 即时全页切换 / 长摘要 ellipsis / 杀进程语言保持 / 暗色品牌区白板红 J+J白mail红 / 恢复原状
- 鸿蒙 Mate60Pro（hdc 鸿蒙真机）：10 项全 PASS——装机零 crash / 空态无「已同步」绿点（项目负责人 反馈①实证）/ 品牌区红板白 J（项目负责人 反馈②）/ 语言行 summary / 半模态五项无裁切 / English·繁體中文·한국어 全页切换（繁中 zh-Hant→zh_TW 命中 R1 实证）/ 重启语言保持 / 恢复跟随系统
- 通道合规：监管令 v3 后零真机操作；存量使用经真 项目协调 批复追认（批复记录 2026-12-10 08:45）

## 4. v0.6.0 发布

- 版本四处一致 PASS（tauri.conf.json / core Cargo.toml / android versionCode 60000·versionName 0.6.0 / app.json5 versionCode 6）
- 合规自检：COMPLIANCE-CHECK.md（①SDK 零变更 ②隐私无变更 ③软著备案挂账沿用惯例 ④D-22 零变化）
- 三产物（releases/v0.6.0/）：
  - Jmail-0.6.0.exe 20,663,296B · SHA256 bbd763f9983710959f1c85d9f5a41a869f6b511a4a373ed5e59cd84db89680b9（脱敏复扫零残留+启动冒烟 PASS）
  - Jmail-0.6.0-cn.apk 59,849,110B · SHA256 0bdd653cece8e1a61e40c840b264b420e0ccc36b83b91a69c17f17911a1dce00
  - Jmail-0.6.0-harmony-signed.hap 38,045,100B · SHA256 9aab0833320f792e7f73f9f13e2dac16f267ca47c11dea1e6227be7a7635df3f
- latest.json 0.6.0 实值（signature 置空 CI 纪律）· 官网 downloads/changelog/版本串部署 · GitHub/Gitee Release · 双仓 tag v0.6.0
- 池收口：R-20261210-001/002 完成发布入池（165 条）

## 5. 教训沉淀

1. **PE 补丁禁用 ASCII 有损编码**：`[System.Text.Encoding]::ASCII.GetString(bytes)` 对 >0x7F 字节有损（全变 `?`），写回毁掉整个 PE。产物层等长替换必须用 Latin1（ISO-8859-1，字节-字符 1:1 双射）。
2. **cargo Windows hardlink 陷阱**：target\release\<bin> 与 deps\<bin> 是 hardlink 同一数据流——写坏其一即双损；删除单名字后 cargo 会从损坏的 deps 副本重新 hardlink（1m34s 假完成）。修复须同时删两名字 + 清 fingerprint 强制真链接（本波真链接 16m57s）。
3. **fat LTO 主 crate 单线程编译 15-40 分钟属正常**（CPU 低增长 + WS 数 GB 爬升为内存绑定型工作模式，勿误判卡死强杀）。
4. **PowerShell 5.1 管道调 ps1 的 stderr 假绿**：native stderr（npm/hvigor WARN）经 2>&1 管道会抛 RemoteException 终止；改用 `powershell -NoProfile -File` + cmd 重定向日志。
5. **真机自动化在用户活跃设备上的干扰面**：闹钟锁屏/前台服务抢占会打断 UI 自动化；内联单次 hdc 调用压缩点击窗口期是有效手段；监管令台账审批制（v3）为此类冲突提供仲裁框架。
