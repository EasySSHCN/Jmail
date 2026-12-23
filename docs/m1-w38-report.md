# M1-W38 波次报告：动画大图 v0.1.5 重制 + 8 缺失页面上线

> 版本 v1.0 · 2026-12-08 · 执行：w38-shot / w38-pages 双线 + 项目协调 裁决与实证
> commit：`8ed9acd`（大图 8 资产 + index 缓存戳）/ `89416db`（8 页 + 页脚互链 + i18n）——双仓

## 1. 动画大图 v0.1.5 重制（w38-shot）

- **原生分辨率直出策略**（项目负责人 指令）：1x=1161×778 纯原生零缩放；2x=屏内最大 2149×1440 原生截（比例偏差 0.005%）+ Lanczos 放大 2322 档（超屏 PrintWindow 截不全实证，回退路径 项目协调 预批，汇报注明）
- **2 帧动画 webp 70~88KB 全达标**（项目负责人 几十 KB 口径；旧 4-5 帧 82-117KB → 减帧+q70）：帧 1=欢迎邮件选中态、帧 2=点击第 3 行会议邀请（徽章 2→1 真实交互反馈），2200ms 循环
- **脱敏自检表 8 帧全过**：demo@outlook.com / 全虚构 *@example.com / 无真实 IP/人名/凭据/日志 / 正文均带「虚构示例」标注 / 未读徽章「2」入图（v0.1.5 特性展示）
- **v0.1.5 三个截图新坑配方沉淀**：①R-083 启动空态守卫（账号行双击+手风琴重展开）②应用退出重写 ui-config readerHeight（每会话前强制重写）③小窗虚拟化行不进 UIA 树 → 改 CDP 路线（Runtime.evaluate DOM click 100% 可靠；W20 崩溃坑已消失）
- diag_seed 清理域扩展入库（v0.1.5 库 FK 依赖序清 8 引用表，注释注明根因）

## 2. 8 缺失页面上线（w38-pages）

changelog（五版日志+JSON-LD SoftwareRelease）/ manual（9 节锚点+侧栏目录）/ migration（Foxmail/Outlook/TB 对照）/ compare（九维度，Foxmail 列 docs/03 实证+标注）/ contributing / agreement（公测条款横幅）/ code-of-conduct / security（72h 响应+加密架构摘要）——**16 URL 全 200**、页脚互链 8 条闭环、i18n 三语 +247 键（357→604 键族零缺失）、sitemap 15 URL、每页品牌撞色+og-brand+缓存戳。哈希口径遵守 R-107（按归档实发值公示）。

## 3. hotfix 联动（同日）

项目负责人 公测实测浅色皮肤邮件列表暗黑块 → tokens.ts 修正（R-20261208-108）+ hotfix 全链替换发布（SHA256 6f5b8d2e…59d05）→ 本波大图即按 hotfix 界面重截（浅色列表已呈正常浅灰蓝）。

## 4. 暗色撞色「疑反」澄清（项目协调 CDP 实证裁决）

w38-shot 上报暗色顶栏「J 偏红+mail 白」疑与红线 8 相反——**代码实证（TopBar 结构+CSS 全段）+ demo 实例 CDP 实测双确认**：暗色 `.bw-j`=rgb(255,255,255) 白、`.bw-mail`=rgb(239,83,80) 红，与红线 8 完全一致。误读根因=紧邻文字的红色 LogoMark 图形被视觉并入文字 J。无需 hotfix，结论记入本报告防复发（后续观察撞色以 CDP computed color 为准，不以目测截图为准）。

## 5. 状态

- 双仓同步：8ed9acd / 89416db / 367b08f（diag_seed 扩展）均落地 origin+gitee
- 池 133 条（R-104 ADR v0.2c 待拍板 / R-107 哈希口径 / R-108 hotfix 记录）
- 线上：动画大图 4 webp 200（73/88/70/88KB）+ 8 新页 + 16 既有 URL 全 200

——报告完（v1.0 · 2026-12-08 · 项目协调）
