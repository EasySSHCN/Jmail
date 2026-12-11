# M2-W4 需求池全量收口 + v0.7.0 发布报告

> 会话：Jmail 移动端线（LB 2026-12-10 17:00 指令：推进需求池全部记录完成 → 自行内测-复审 → 正式发布，非必要零人工介入）
> 结论：池 166 条全量终态（148 完成发布 / 17 已关闭 / 1 记录发布日志 / **非终态 0**）；v0.7.0 三产物构建归档；双真机内测全 PASS；官网+jmail.vip+Gitee 全绿；GitHub 因 443 网络阻断自动重试中。

## 1. 需求池全量收口（15 条 + 8 条历史）

### 1.1 完成发布回写（4 条）
| 条目 | releaseVersion | 依据 |
|---|---|---|
| R-20261203-012 在线升级功能落地 | v0.6.0 | W42 D-08 六模块（check_update 语义比较/min_version/SettingsView 动线）；**note 安全语义经复审纠正**：signature 空 = fail-closed 拒装（verify.rs:50-52），宽序跳过仅限 Authenticode 层 |
| R-20261209-004 D-08 updater 六模块 | v0.6.0 | 47/47 测试绿 + 生产 minisign 密钥自举 + canonical 与 push-release.ps1 逐字节一致 |
| R-20261209-017 鸿蒙 NAPI init 修复 | v0.6.0 | commit a7ecc25 三层修复（libace_napi NEEDED / napi_module_register / #[used] ctor），真机 API26 实证 |
| R-20261204-073 jmail.vip 按钮样式 | web-20261210b | 见 §3 二修 |

### 1.2 关闭（11 条）
- 决策关闭：R-20261207-104（ADR v0.2c 正式采纳 C 基线，B/A 否决）、R-20261207-105（维持 thread 聚合口径）、R-20261208-107（lead 已补注记：v0.1.2=8cdb1354 / v0.1.4=7a439867，与归档 SHA256SUMS 逐位一致）
- 复审归一：R-20261204-100（status=完成发布 与末条 history=已关闭 断裂 → 归一已关闭，LB 裁决「接受现状关闭此项」）
- 历史记录收口（8 条）：R-20261203-001/-003/-027、R-20261207-106、R-20261208-108/109/110/111（发布/授权/基线事实记录，核对无待办）

### 1.3 工具与数据治理
- **新增 `scripts/pool-status-update.ps1`**（受控回写：备份→幂等跳过→statusHistory 追加→落盘 BOM→读回校验→日志；PS5.1/7 双兼容）
- 踩坑沉淀：PowerShell 变量名**大小写不敏感**——`$Updates`（参数）被 `$updates`（解析结果）覆盖致 ReadAllText 收到数组报「路径非法」；PS5.1 无三元运算符
- 数据现状（复审指出、不阻塞）：13 条 history 的 at 无时区后缀、8 条缺 note、1 条 epoch 毫秒裸值（R-20261209-003）——属存量，挂下次治理

## 2. 独立复审（v070-audit 子代理，只读）

6 项 P0 全返工闭环：
1. **P0-1/2 VIP 首修空转**：`.site-nav .theme-btn` 后代选择器匹配不到任何元素（button 是 `.header-inner` 直接子元素、nav 兄弟）→ 二修 `.header-inner .theme-btn` + line-height/1px border 收口 + 四页缓存戳 `?v=20261210b`（本地仓库同步，非仅服务器）→ 重新部署 + 线上实证命中
2. **P0-3** 池 R-073 note/releaseVersion 按二修实况重写
3. **P0-4** 池 R-012 note「signature 空跳过验签」安全语义写反 → fail-closed 口径纠正
4. **P0-5/6** README 12→15 条处置；0.7.0 产物声明与 releases/v0.7.0 一致
5. **P1-1** R-100 池 status/history 断裂归一（口径 148/17）
6. **P1-2** R-017 note 内测项数 9→10
7. **P1-6** 人读池 §7 同步（17 处变更一一对应）

## 3. jmail.vip 按钮样式统一（R-20261204-073）

- 根因：`.theme-btn`（EN/🌙深色两按钮）无 CSS 定义 = 浏览器裸默认样式，与 `.site-nav a` 视觉割裂
- 首修（15:xx）：选择器 `.site-nav .theme-btn` —— 复审证明**空转未生效**
- 二修（17:4x）：`.header-inner .theme-btn`（normal/hover/focus-visible 三条）+ `line-height:1.2` + `1px solid var(--border)`；四页 html `?v=191→?v=20261210b`
- 部署：fleet 二版（备份 `/root/bak-jmail-vipfix2-<ts>`），双端 SHA 一致 `fc6a56b8…`，线上 HTTP 200 + `.header-inner .theme-btn` 命中 + 四页新戳实证

## 4. v0.7.0 构建与产物

| 产物 | 大小 | SHA-256 |
|---|---|---|
| Jmail-0.7.0.exe | 20,663,296B | c83328b1e3961c118e9321cfdfb2c8f2fc9c3e383e29e42e574ca2b682d67490 |
| Jmail-0.7.0-cn.apk | 59,849,110B | 79148177c9ef5b9671f2d6fa462017ddc0eda8c0f5923ddd3a202c088d7ed393 |
| Jmail-0.7.0-harmony-signed.hap | 38,045,107B | ddd86de80809843308d8b8b5fffc73d68378ce8b1d02eee672077a2df12bd99f |

- 版本四处一致：tauri.conf.json / core Cargo.toml 0.7.0；android versionCode 70000·versionName 0.7.0-cn；app.json5 versionCode 7·versionName 0.7.0（verify-version-sync PASS）
- 构建：hvigor 6s967ms（HAP）/ gradle R8（APK）/ cargo release **24m27s**（exe，fat LTO 单线程；首次因外部中断 exit=-1 已重跑）
- exe 脱敏：复扫 24 处本机路径 → Latin1 等长 patch（**PATCH_OK**、零残留）→ 启动冒烟 alive
- 归档：`releases/v0.7.0/`（三产物 + SHA256SUMS.txt + COMPLIANCE-CHECK.md）

## 5. 双真机内测（全 PASS，均按规范收尾+释放）

| 通道 | 窗口 | 结果 | 收尾 |
|---|---|---|---|
| CH-A（Mate40Pro） | 18:17–18:20（lead 批 18:01 窗口内） | install -r APK Success（versionName **0.7.0-cn**）/ 冷启 544ms / 四语切换 English·한국어·**繁體全页** + 恢复跟随系统 / 品牌区红板白J / logcat FATAL 零命中 | force-stop+KEYCODE_HOME→pm clear Success→cn.jmail.app 保留 ✓ |
| CH-B（Mate60Pro） | 18:2x（lead 批 18:25 窗口内） | install -r HAP Success / aa start ok / 四语 English·**繁體**·**한국어** + 恢复跟随系统 / hilog 零 crash | aa force-stop + bm clean -c/-d Success→com.jmail.app 保留 ✓ |

- Windows 内测：版本徽章 0.7.0 / 三栏+空态正常（截图 `docs/evidence/itest6-win-v070.png`）
- 证据：`docs/evidence/itest6-android-v070-01~06`、`itest6-harmony-v070-01~05`

## 6. 发布渠道

| 渠道 | 状态 |
|---|---|
| jmail.cn | ✅ latest.json 0.7.0（cab17613…）+ downloads 三产物（线上 exe 下载 SHA 与公示一致）+ 14 页全链（备份 /root/bak-jmail-v070-20261210182709） |
| jmail.vip | ✅ 按钮二修上线 |
| Gitee | ✅ Release v0.7.0（四附件 id 4082139/40/44/45）+ tag v0.7.0 + main 62273da |
| GitHub | ⏳ 443 网络阻断（20 分钟 5 次重试失败；后台每 5min 自动重试，恢复即完成 push+Release） |

## 7. 教训沉淀

1. **PowerShell 变量名大小写不敏感**：`$Updates` 参数 vs `$updates` 解析结果同名互覆盖——跨函数/参数命名必须加语义后缀（`*File`/`*List`）
2. **PS5.1 无三元运算符**（`?:` 是 PS7 语法），整段脚本 ParseError 不执行
3. **CSS 后代选择器必须对照真实 DOM**：假定结构与实际 DOM 不一致会静默空转——修样式必须同一提交内核对 DOM 层级
4. **缓存戳要落在仓库源文件**：只改服务器 html 会让本地仓库与线上分叉，复审/下次部署会回退
5. **独立复审价值**：自测"看起来完成"的首修（VIP 选择器）被只读复审一击命中，说明「自测通过 ≠ 生效」，复审必须对照真实 DOM/线上证据

## 8. 遗留（非阻塞）

1. GitHub push/Release 待网络恢复（自动重试中）
2. latest.json `signature` 空——待 CI minisign 签名链路启用
3. 池存量数据质量（13 条 at 无时区/8 条缺 note/1 条 epoch 值）——挂下次治理
4. 法务（ICP 备案/软著/EV 证书）仍挂 LB 手工清单
