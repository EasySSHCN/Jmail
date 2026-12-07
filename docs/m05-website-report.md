# M5 官网 website/ 页面建设报告（m05-website）

> 版本 v1.0 · 2026-12-03 · 执行档（GLM-5.3-Flash，m05-website 子代理）
> 上游输入：Jmail/AGENTS.md、docs/09-website-ops.md（§1 结构 / §2 合规 / §3 下载 / §4 更新 API / §6 反馈→需求池 / §7 SEO / §8 门禁）、docs/01-产品方案.md（§1 定位差异化、§4 商业化）、docs/07-protocol-security.md §14（隐私数据清单口径）、design/tokens.json（色板/圆角单一来源）
> 文件域：仅 `website/` 全部 + 本报告。未触碰 core/、windows/、android/、harmony/、scripts/、reqpool/、.github/、design/、docs/ 其他文档。

## 1. 结论先行

1. **纯静态站点 12 个文件全部完成**（7 页 HTML + 2 资产 + 1 更新契约 + sitemap/robots），零构建依赖，相对路径引用，**file:// 直开可用**。
2. 全部验收通过：UTF-8 严格解码 ✅ / 关键锚点全中 ✅ / HTML 标签配对 ✅ / latest.json 合法 JSON ✅ / 占位符纪律抽查无真实凭据 ✅。
3. 视觉与三端对齐：色板、圆角逐项取自 `design/tokens.json`（深浅两套 CSS 变量，darkMode: class）。
4. **部署阻塞项：服务器凭据 YG 尚未提供**（与 XDownload/EasyRDP 同机，当前为面板默认页）。部署方式与服务器侧配置见 §4 待办清单。
5. M1.5 门禁 G1–G5：**0/5 可判全过**——G1 等备案号、G3 等真实签名产物、G5 等真实证书指纹；G2/G4 仓库侧已就绪，服务器侧待部署配置。对照表见 §5。

## 2. 页面清单树

```
website/
├─ index.html          首页：品牌区「Jmail 捷妹儿」+「邮件，快如闪电」+ 信任区
│                      （本地优先/永不广告/不卖数据/邮件不经 Jmail 服务器中转）
│                      + 三大卖点卡（单文件绿色便携 / 本地毫秒搜索 / 三端同核心）
│                      + 平台矩阵 + 下载按钮（锚 download.html）+ 品牌故事（快捷·轻盈·贴心）
│                      + FAQ 短版（免费？数据在哪？与 Foxmail 关系——只讲自身优点）
├─ download.html       下载页：三平台卡（Windows 绿色 exe ≤25MB v0.1.1 / Android APK /
│                      鸿蒙 HAP；链接全部 # 占位 + data-download「构建中·公测报名」）
│                      + SHA256 校验说明（certutil / shasum 示例格式）
│                      + stable/beta 双通道表（beta 清单 /update/beta/latest.json，
│                      内测数据目录 --data-dir 隔离，对齐 09 §3.2）
│                      + 历史版本归档占位区（首个正式版后 CI 填充）
├─ privacy.html        隐私政策 v1.0：生效日期占位；四条基本承诺；数据清单表
│                      （邮件仅存本机/凭据系统级加密/更新检查零标识/推送与崩溃 opt-in
│                      默认关/遥测不存在——按 07 §14 清单口径）；第三方共享
│                      （厂商推送 SDK/FCM/Push Kit/WebView2，opt-in）；诊断数据不传
│                      第三方；用户权利（导出 EML/MBOX、删除、注销）；版本存档说明
├─ feedback.html       反馈表单：昵称 / 邮箱选填 / 类型下拉（功能建议·缺陷·兼容问题）/
│                      内容 textarea；提交动作 mailto:support@jmail.cn 占位（site.js
│                      拼 subject/body）；注明「正式提交接口部署后启用，反馈将进入
│                      需求池复核流程（S1→S2→入池）」（09 §6）；公测报名提示
├─ pro.html            Pro 页：¥60/年（主推，公测首年 ¥48）与 ¥198 买断定价卡；
│                      免费 vs Pro 对照表（5 账户 vs 不限 / 10 条单条件 vs 不限正则 /
│                      2 主题 vs 全部 / E2E 等，按 01 §4.1 全表）；购买按钮占位
│                      data-coming-soon「公测后开放」；「安全与隐私基线永远免费」原则
├─ docs.html           文档中心入口：使用手册 / 更新日志 / 隐私政策（真链）/
│                      安全白皮书占位 + GitHub 仓库占位；文档将覆盖清单（09 §1.3）
├─ 404.html            404 页（noindex）
├─ assets/
│  ├─ style.css        tokens.json 派生 CSS 变量（light :root + dark html.dark）+
│                      页头导航/卡片/表格/表单/Toast/响应式
│  └─ site.js          ① 导航高亮（body[data-page]↔nav[data-nav]）
│                      ② 主题切换（localStorage + class，<head> 内联预置防闪烁）
│                      ③ data-download→「构建中·公测报名」toast；
│                         data-coming-soon→「公测后开放」toast；feedback mailto 提交
├─ update/
│  └─ latest.json      09 §4.1 契约示例（version 0.1.1 / pub_date UTC / notes /
│                      min_version 0.1.0 / url / sha256 占位 / signature ""）；
│                      文件内 $comment 注明：由 CI push-release.ps1 签名覆盖，
│                      禁止手改 signature/sha256 位
├─ sitemap.xml         6 URL，主域 https://www.jmail.cn（404 不收录）
└─ robots.txt          Allow / + Disallow /update/（机器文件不进索引）+ Sitemap 指向 www
```

共用页头导航（首页/下载/文档/反馈/Pro）与页脚（© 2026 Jmail · `<!-- ICP备案号占位：待备案后替换 -->` · 隐私政策链接 · jmail.vip 镜像链接）已注入全部 7 页。

## 3. 验收结果（pwsh 真实执行，2026-12-03）

| 检查项 | 结果 |
|---|---|
| UTF-8 严格解码（UTF8Encoding throwOnInvalid） | 10/10 文件 PASS |
| 关键锚点存在（每页 2–14 个，共 84 个断言） | 全 PASS（sitemap 锚点以 `<urlset xmlns=…>` 带属性形态复核 PASS） |
| HTML 标签配对（html/head/body/header/nav/main/footer/section/div/table/thead/tbody/tr/form/details/select 共 15 类） | 7/7 页 PASS |
| latest.json 合法 JSON（ConvertFrom-Json） | PASS，version=0.1.1，signature=""（空，占位） |
| 占位符纪律抽查（无 PASSWORD=/API_KEY= 等真实凭据词） | PASS |
| 备案号占位注释覆盖 | 7/7 页均含 `<!-- ICP备案号占位：待备案后替换 -->` |

设计对齐说明：色板 13 色 ×2 套 + 圆角 4 档逐项来自 design/tokens.json；页面未引入任何外部 CDN 依赖（字体走系统栈），file:// 直开无跨域请求。

## 4. 部署待办清单（YG / 服务器侧）

| # | 待办 | 说明 |
|---|---|---|
| 1 | **提供部署凭据/方式**（FTP 或面板） | 与 XDownload/EasyRDP 同机；仓库内 `website/` 上传至站点根（上传后建议删除面板默认页） |
| 2 | 备案号挂载点 | 7 页页脚均有 `<!-- ICP备案号占位 -->` 注释 + 占位 span，备案号下发后全局替换并链接工信部 beian.miit.gov.cn |
| 3 | jmail.cn → www.jmail.cn 301 | 搜索引擎主域收敛到 www（sitemap/robots/canonical 已统一 www）；HSTS 建议同步开启（09 §2.3） |
| 4 | jmail.vip 用途定版 | 当前页脚标注「jmail.vip 镜像」（https://www.jmail.vip/）；AGENTS.md v0.3 口径为国际镜像/短链——建议同目录部署同一静态站或 301 跳 www.jmail.cn，由 YG 定夺 |
| 5 | latest.json 交由 CI 接管 | 发布时 `push-release.ps1` 覆盖 version/pub_date/url/sha256/signature（签名位禁手改已写入文件 $comment）；同时创建 `/update/beta/`（beta 清单）与 `/download/archive/`（SHA256SUMS）目录（09 §3.2/§3.3） |
| 6 | 更新包落地路径 | latest.json url 指向 `https://jmail.cn/update/0.1.1/…`（契约示例域）；若最终主域收敛 www，CI 生成时需统一（一处配置） |
| 7 | HTTPS 证书续期策略 | 四域名当前 HTTPS 有效；确认自动续期（09 §2.3，证书与 EV 代码签名证书相互独立） |
| 8 | 反馈正式接口 | 替换 mailto:support@jmail.cn 占位为表单 API（人机验证 + 频控，数据最小化：邮箱选填 + 内容，无设备指纹，09 §5.1） |
| 9 | 崩溃/推送/激活端点 | /crash/v1/upload、/push/v1/*、/activate 均未在本期露出，随各自里程碑部署 |
| 10 | privacy 生效日期 | 法务复核通过后替换「【生效日期占位】」并起 `/privacy/v1.0/` 存档（09 §2.4） |
| 11 | SEO 收尾 | 结构化数据（SoftwareApplication/FAQPage）与三语 hreflang 未做（09 §7.1），首版中文上线后补；docs/blog 教程内容占位 |

## 5. M1.5 官网上线门禁 G1–G5 对照（09 §8.2）

| 门禁 | 要求 | 当前状态 | 阻塞点 |
|---|---|---|---|
| G1 备案号可查 | 页脚备案号工信部可核验 | ❌ 未达 | ICP 备案未下发（页脚已留挂载点）；备案状态待 YG 确认 |
| G2 全站 HTTPS | HTTPS 强制 + HSTS | ◐ 部分 | 四域名 HTTPS 证书有效（实测）；HSTS 头与 301 跳转属服务器侧配置（待办 #3） |
| G3 下载校验和可验证 | 下载页 SHA256 = 实际文件；latest.json minisign 验签过 | ❌ 未达 | 无真实发布产物；页面 SHA256 公示框架、校验指引、双通道与 latest.json 契约示例已就绪 |
| G4 隐私政策可访问 | /privacy 200 + 法务复核 + 历史版本可回溯 | ◐ 部分 | privacy.html 已交付可访问；法务复核与生效日期占位、v1.0 存档目录待办 #10 |
| G5 签名/隐私联动 | 公示证书指纹 = 实际 exe 指纹；更新检查无 cookie/指纹 | ❌ 未达 | 无真实签名 exe；页内已预留「签名证书指纹公示」位（download.html 每卡） |

判定口径：G2/G4 仓库侧交付完成，剩余均为部署/法务动作；G1/G3/G5 需外部输入（备案号、发布产物、签名证书），不阻塞本期仓库内验收。

## 6. 契约与红线遵守声明

- 未推翻 D-01～D-24；website 只消费 CI 产物（latest.json 由 push-release.ps1 覆盖的约定已写入文件注释）。
- 占位符纪律：下载链接 `#`、备案号注释占位、support@ 占位、生效日期占位、GitHub 仓库占位、证书指纹「发布后公示」占位。
- 措辞纪律：FAQ 与首页文案只讲自身优点，无贬损竞品表述；品牌故事用 09 §1.1 权威文本。
- 未执行 git commit/push；未触碰文件域外任何目录。

（完）
