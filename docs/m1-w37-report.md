# M1-W37 波次报告：官网全站梳理改版（参照 EasySSH/EasyRDP/XDownload）

> 版本 v1.0 · 2026-12-08 · 执行：w37-revamp（GLM-5.3-Flash）+ 项目协调 抽验 · 触发：项目负责人 公测首批实测反馈（toast 居中/升级文案纠错/全站梳理三连）+ 品牌统一方案指令
> commit **`2a10f3d`**（origin + gitee 双确认）· 线上 15 URL 全 200 · 8 页内容断言全 PASS

## 1. P0 快修（项目协调 直修，先于改版部署）

1. **下载 toast 移页面正中央**（原底部易忽略）——style.css `.toast` 视口 44% 居中 + 缩放动效 + 投影。
2. **「自动检查更新」文案纠错三处**：「每 6 小时」→ 默认 24h（store 实证）；补「间隔可在设置 → 常用自定义」（R-097/R-099⑯）；「设置 → 关于」→「设置 → 常用」（按钮实际位置实证）。zh/en 双语 + 内联 fallback 同改。
3. **品牌双皮肤统一方案升格永久强制**：AGENTS.md 红线 8 + DESIGN.md §4 品牌区 + 学习库 alwaysFollow；官网 7 页页头「Jmail」改 bw-j/bw-mail 双 span 撞色（浅 J#ef5350+mail 正文 / 暗 J#fff+mail#ef5350，对齐软件端 TopBar）。
4. **tab title 颜色不可改**（浏览器硬限制）→ 品牌落位改走 favicon（已红 J）+ **og 品牌分享卡**（1200×630 撞色字样，og:image+twitter:card 接入，线上 200）。

## 2. 全站改版（12 文件 +1410/−488）

- **参照骨架落地**：JSON-LD @graph（SoftwareApplication+WebSite+Organization，alternateName 捷妹儿）、OG/twitter 全套、hero 版本徽章（v0.1.5 公测版·20.30MB）、changelog 时间线（v0.1.1~v0.1.5 五版 SHA 逐版公示）、功能卡带 feat-chip 版本标注、四列页脚+三站友情互链、缓存戳 ?v=20261208、sitemap/robots 更新（robots 增 Disallow /api/ 与 /admin.html）。
- **孤儿页复活**：pro.html「页面调整中」→ 真 Pro 定价页（¥0/¥60 年·首年¥48/¥12 月/¥198 买断 + 免费 vs Pro 八行对照 + 隐私红线三承诺，与 docs/01 §4 逐项核对）。
- **占位全灭**：docs.html 三处假链接、announcement 占位 changelog、download 状态徽章——全部替换真值。
- **i18n 三语化**：zh/繁/EN 引擎循环 + 357 键零缺失（脚本互检）；品牌双 span 在全部变更中保持。
- **品牌红线 §3-8 全程遵守**：12 文件无一破坏 bw-j/bw-mail 拆分与 logo 双图切换。

## 3. 文案失实修正清单（8 项，详见 §2 agent 汇报归档）

状态徽章「构建中」→已发布 / Android 卡 i18n 覆盖 bug（verval 旧键）/ 截图注记 v0.1.1→v0.1.5 / announcement 占位 → 五版日志 / docs 假链接 → 真仓库 / pro 孤儿页 → 定价页 /「设置 → 关于」残留 →常用 / SHA 命令示例假文件名 → 真名。

## 4. 项目协调 抽验（线上 HTTPS）

index JSON-LD ✅ 捷妹儿别名 ✅ bw-j ✅ 版本徽章 ✅；pro ¥60/¥198 ✅ 零「调整中」残留；download 历史表 ✅ 已发布徽章 ✅ 零「构建中」残留；announcement 时间线 ✅。

## 5. 挂账（R-20261208-107 已登记）

**波次报告哈希 vs releases 归档哈希不一致**（v0.1.2 报告 D9D14E68 vs 归档 8cdb1354；v0.1.4 报告 B08B5150 vs 归档 7a439867）——归档为实发版本，报告值疑为中间重打包记录；下波核对后回写文档（官网 changelog 已按归档实发值公示）。

——报告完（v1.0 · 2026-12-08 · 项目协调；改版 commit 2a10f3d）
