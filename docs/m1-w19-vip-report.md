# M1-W19 专项报告：Jmail VIP 会员体系 + 官网重构多波次（R-20261204-050/051 + lead 追加指令族）

> 执行：m1w19-vip（GLM-5.3-Flash）· 2026-12-05 · 状态：**已部署上线 + 全流程验证通过**
> 服务器：198.2.231.95（Debian + 宝塔，nginx 1.30.7 + PHP-FPM 8.2）· 本报告为 R-050 验收与全部追加范围的合并交付记录。

## 1. 交付总览（按指令时序）

| # | 指令 | 交付 | 状态 |
|---|---|---|---|
| 1 | R-050 防假冒文案修正 | download.html 防假冒行只留「请只从 **jmail.cn** 下载 Jmail」；全站 9 处「jmail.vip 镜像」语义清除 | ✅ |
| 2 | R-050 pro.html → VIP 定稿 | 首版按 VIP 介绍页重写；随后被「撤 Pro」指令覆盖（见 #6） | ✅（被覆盖） |
| 3 | R-050 VIP 站四页 | website-vip/：index / register / login / member + vip.css + i18n.js，已部署 /www/wwwroot/jmail.vip/ | ✅ |
| 4 | R-050 PHP API | api/：config / captcha / register / login / me / logout，SQLite（库在 webroot 之外），已上线 | ✅ 全流程实测通过 |
| 5 | R-050 nginx 分流 + 部署 | jmail.vip.conf 新建 + jmail.cn.conf server_name 摘除 vip 域名（备份 bak-vip-split-20261205），nginx -t 通过后 reload | ✅ |
| 6 | lead：撤 Pro/两站互不引用 | 主站 Pro/VIP 入口全下架：导航无 Pro/VIP、footer 无 jmail.vip 链接、privacy 正文 Pro 句清除、sitemap 摘除 pro.html；pro.html 保留为「页面调整中」孤儿占位（noindex，URL 直访允许）；grep 验证 website/ 全目录 **零残留**（Pro/VIP/jmail.vip/pro.html 计 0 命中）；VIP 站无任何主站链接/域名字样 | ✅ |
| 7 | lead：R-051 对照表合规 | 修正版对照表（每勾选项与实现精确对齐、5 项标 🔄 开发中、定时发送免费列勾选撤除、表下免责小字）已完成；因 Pro 内容整体下架，该表**转为报告存档**（未上线——上线时无任何能力宣传=零虚假宣传，R-051 验收以「零虚假宣传」口径达成）。存档表见 §7 | ✅（口径调整） |
| 8 | lead：LOGO 双形态 | design/logo 渲染链（resvg）导出 logo-z12-inv.svg=LOGO1 红板白 J → assets/logo-light.png、logo-z12.svg=LOGO2 白板红 J → assets/logo-dark.png（64px=32px@2x，3.5KB/2.4KB）；11 页顶栏 inline SVG 全部替换为双 `<img>` CSS 显隐（html.dark 联动，主题按钮实时切换）；favicon 族保持现状 | ✅ |
| 9 | lead：中英双语 + 浅暗双皮肤 | 引擎：website/assets/i18n.js（data-i18n/-html/-ph/-doc 四类标记 + localStorage jmail-lang 记忆 + EN/中切换按钮，zh 默认）；主站 8 页全量标注（~160 键母语级双语字典）；site.js 主题标签/toast 走 JM_T 桥；VIP 站独立 i18n.js（~110 键）+ 4 页全量 + API 错误提示前端映射（SRV_MAP zh→本地化）；vip.css 改双 tokens（:root=light / html.dark=dark，VIP 默认暗色）；语言/主题均 localStorage 持久 | ✅ |
| 10 | lead：XDownload 结构基准 + 首页大图 | index.html 首页分节对齐 xdownload.cn 版式（hero → **真实界面截图大图区** → 卖点卡片 → 平台矩阵 → 故事 → FAQ）；大图双版 assets/app-light.png（107KB）/ app-dark.png（104KB）随 html.dark 切换；≤500KB 达标 | ✅ |
| 11 | lead：截图隐私红线（覆盖） | 全部截图改由**隔离实例 + 虚构数据**产出：YG 真实库 P:\ 零接触（曾误拷的副本与含真实数据的截图已即时清除）；本地 IMAP 桩服务器（127.0.0.1:143，明文）供 6 封自制虚构 EML（发件人 team/product/calendar/design/docs/security@**example.com**，收件人 Demo User <demo@outlook.com>）；路径脱敏 C:\jm-demo-data3（状态栏可见路径无用户名）；截图逐张目检：零真实邮箱/零真实主题正文/零个人痕迹 | ✅ |
| 12 | lead：报告 | 本文档 | ✅ |

## 2. jmail.vip 站结构（部署后实际）

```
/www/wwwroot/jmail.vip/          ← nginx root（www:www）
├─ index.html                    会员介绍（VIP 徽章/权益卡/定价占位/注册登录双按钮）
├─ register.html                 注册（邮箱/密码/确认/图形验证码 → api/register.php，成功跳 login）
├─ login.html                    登录（→ api/login.php，token 存 localStorage，跳 member）
├─ member.html                   会员中心（Bearer 鉴权：邮箱/等级/有效期/权益占位/退出）
├─ vip.css                       双皮肤 tokens（默认暗色）+ LOGO 双形态 + 表单/卡片样式
├─ i18n.js                       中英字典+引擎（含 API 错误 SRV_MAP 前端本地化）
├─ logo-light.png / logo-dark.png / favicon.png / robots.txt（Disallow: /api/）
└─ api/
   ├─ config.php                 PDO+SQLite（建 users/tokens 表，幂等）；库文件在
   │                             /www/wwwroot/jmail_vip_data/jmail_vip.db（webroot 之外，750 www:www）
   ├─ captcha.php                GD 4 位验证码（session 一次性、易混字符剔除、随机干扰）
   ├─ register.php               验证码 hash_equals + filter_var 邮箱 + 密码≥8≤72 + UNIQUE 拒重
   │                             + password_hash(PASSWORD_DEFAULT) + 速率限制 3 次/10 分钟（session）
   ├─ login.php                  password_verify + random_bytes(32) hex token（服务端只存 sha256，
   │                             30 天）+ 速率限制 5 次/10 分钟
   ├─ me.php                     Authorization: Bearer → tokens.sha256 比对 + 过期校验 → 用户 JSON
   └─ logout.php                 删 token + 销毁会话
```

**API 端点清单**（全部 `Content-Type: application/json`、display_errors=0、异常仅 error_log 不回显）：

| 端点 | 方法 | 入参 | 出参 |
|---|---|---|---|
| /api/captcha.php | GET | - | PNG 图（答案在 session，一次性） |
| /api/register.php | POST(JSON) | email/password/captcha | {ok,msg}；429 限频 / 409 重名 |
| /api/login.php | POST(JSON) | email/password/captcha | {ok,token,user[]}；401 凭据错 |
| /api/me.php | GET | Authorization: Bearer | {ok,user{email,vip_level,expire_at,created_at}} |
| /api/logout.php | POST | Bearer（可选） | {ok}；token 服务端销毁 |

## 3. nginx 变更（diff 摘要）

**新增** `/www/server/panel/vhost/nginx/jmail.vip.conf`（部署副本存仓 website-vip/deploy/jmail.vip.conf）：
- `listen 80; listen 443 ssl http2;` + `server_name jmail.vip www.jmail.vip;` + `root /www/wwwroot/jmail.vip;`
- 80→443 跳转（.well-known 例外）；证书复用 `/www/server/panel/vhost/cert/jmail.cn/fullchain.pem`（SAN 实测含 jmail.vip / www.jmail.vip，TrustAsia LiteSSL，至 2027-03-03）；TLSv1.2/1.3；HSTS
- PHP location：`fastcgi_pass unix:/tmp/php-cgi-82.sock` + `include fastcgi.conf` + **显式 `fastcgi_param HTTP_AUTHORIZATION $http_authorization`**（宝塔默认 fastcgi.conf 不透传该头——Bearer 鉴权必需）
- 加固：隐藏文件 404（.well-known 例外）、db/sqlite/log/bak/old/ini/sql/env/sh 扩展 404

**修改** `jmail.cn.conf`：`server_name` 由 `jmail.cn www.jmail.cn jmail.vip www.jmail.vip` 改为 `jmail.cn www.jmail.cn`（摘除 vip 两域名→独立 server 接管；此前 vip 域名落主站=镜像行为，即本次分流核心）。其余行零改动。
**备份**：jmail.cn.conf.bak-vip-split-20261205（改前）；主站 11 文件改前打包 `/www/wwwroot/jmail.cn-backup-vipfix-20261205.tgz`（webroot 外）。
**流程**：php -l 六文件全过 → nginx -t 通过（仅 `listen ... http2` deprecated 警告，功能正常）→ reload。多站零影响实测见 §5。

## 4. 部署验证数据（2026-12-05 实测）

- 页面：jmail.cn `/`、`/download.html`、`/pro.html`（孤儿占位）与 jmail.vip 四页 **全 200**
- 验证码：`/api/captcha.php` → `200 image/png`
- **全流程实测**（服务端 session 文件提取验证码答案后 curl 走真实 HTTPS）：注册 `test-vip@jmail.vip` → `{ok:true}` → 登录 → `{ok:true, token(64hex), user{vip_level:vip}}` → me → `{ok:true,...}` → logout → `{ok:true}` → 再 me → **401** ✓
- 库：`/www/wwwroot/jmail_vip_data/jmail_vip.db` users 表 1 行（test-vip@jmail.vip | vip）✓
- 证书：jmail.vip 出示 CN=www.jmail.cn 多域证书（SAN 含 jmail.vip），有效期至 2027-03-03 ✓
- 主站零影响：easyrdp.cn / xdownload.cn / bbs.trae.show / jmail.cn/update/latest.json **全 200** ✓
- 主站残留复查：线上+服务器本地 grep `Pro|VIP|jmail.vip|pro.html` = **0 命中**；首页 app-light.png 引用=1 ✓
- 大图资产：app-light.png 107,145B / app-dark.png 103,970B（均 ≤500KB）✓

## 5. 截图获取过程与数据来源声明

- 方式：`--data-dir=C:\jm-demo-data3` 隔离实例（YG 真实库 P:\Program Files (x86)\Jmail\data 零接触；曾误拷副本与含真实数据的截图已即时清除）+ 本地 IMAP 桩（Python，127.0.0.1:143 明文）按标准 IMAP 对话（CAPABILITY/LOGIN/LIST/SELECT/UID FETCH ENVELOPE+BODY[]）供 6 封自制虚构 EML；PrintWindow(PW_RENDERFULLCONTENT) 截窗。
- 数据来源：全部为手工构造的虚构内容——发件人 team/product/calendar/design/docs/security@**example.com**，收件人 Demo User <demo@**outlook.com>，正文为产品向示例文案并带「（虚构）」标注。
- 脱敏：数据目录命名 C:\jm-demo-data3（状态栏可见路径无用户名）；成品截图逐张目检=零真实邮箱/零真实邮件内容/零个人痕迹。
- 资产清单：website/assets/app-light.png（浅色三栏+6 封列表+阅读窗头部卡）、website/assets/app-dark.png（同内容暗色）。

## 6. 实测发现的缺陷与遗留（本专项只记录不动 core）

1. **[缺陷·core] EML 导入全量失败**：`insert_imported_eml`（jmail-store/dao.rs:786）的 INSERT 列清单缺 `thread_id`，而 message 表 `thread_id INTEGER NOT NULL REFERENCES thread(id)`（migrate.rs:120，W13 引入）→ NOT NULL 约束必败、六文件全 failed。诊断链：mail-parser 独立解析 6 封全 OK（临时 example 已删，core 零改动）。建议：INSERT 补 thread 路由或 thread_id 默认值迁移（排期入池）。
2. **[缺陷·壳] 暗色纯文本阅读正文不可见**：经同步入库的 text/plain 正文在暗色主题阅读窗不渲染（浅色正常；放大取样确认无字）。HTML 邮件走「显示 HTML 邮件」净化渲染则主题着色正常。建议 ReaderPane 纯文本路径按 s.theme 注色（排期入池）。
3. nginx `listen 443 ssl http2` deprecated 警告（nginx 1.30 推荐 `http2 on;` 独立指令）——功能正常，下次改 vhost 时顺手规范化。
4. 应用对外部 IMAP 依赖 LIST/SELECT/ENVELOPE/BODY[HEADER]/BODY[TEXT] 形态（本次桩已按此实现，可供后续联调测试复用思路）。

## 7. 存档：R-051 修正版能力对照表（未上线，供后续复用）

| 能力 | 免费版（已交付） | VIP 会员（规划） |
|---|---|---|
| 多账户聚合 | ✅ 已支持 | 🔄 账户数分级门控开发中 |
| 过滤规则 | 🔄 部分交付：核心规则引擎已支持，过滤 UI 开发中（W15 排期） | 🔄 多条件多动作 / 正则开发中 |
| 主题 | ✅ 亮 / 暗 2 套（已交付） | 🔄 全部主题 + 自定义色开发中 |
| 端到端加密（OpenPGP + Autocrypt） | — | 🔄 开发中 |
| 应用锁 / 生物识别 | ✅ 便携主密码（已交付） | 🔄 生物识别（Windows Hello）开发中 |
| 智能通知 / 追踪像素报告 | — | 🔄 开发中 |
| 定时发送 / 稍后发送 | 🔄 开发中（原勾选撤除，W15 排期兑现） | 🔄 开发中 |
| 设备数 | ✅ 不限（本地无账号体系） | 🔄 设备绑定能力开发中 |
| 支持 | ✅ 社区 / 文档 / 反馈表单（已交付） | 🚀 专属客服通道随 VIP 上线开放 |

> 对照表反映当前已交付能力，标注开发中的能力随版本更新逐步兑现。

## 8. 遗留与移交

- **关联决策待 YG**：VIP 测试通过后是否在主站挂 VIP 入口（当前两站互不引用，主站导航无任何 Pro/VIP 入口）；关联时需同步恢复 pro.html 正式内容（现孤儿占位）。
- 定价/支付/权益定义：待产品（页内均为「即将公布」占位，无支付/无第三方 key）。
- 语言包扩充：i18n 键按页面命名空间组织，新增页面照抄键结构即可；VIP 站引擎与主站同源复制维护（静态站零构建取舍）。
- 需求池：本专项不直接写池（reqpool 红线）；§6 两条缺陷建议由 lead 走 pool-add.ps1 登记。

## v1.1 补记（2026-12-05 · 复测五点返工 + 部署核验）

**根因澄清（返工点 1/3a/3d）**：主站 CSS/HTML 服务端自首版起即正确（live grep 验证规则在位）；YG 复测所见「双 LOGO 并排 + 大图溢出」= 浏览器缓存旧版 style.css（jmail.cn.conf 对 css/js 发 `expires 12h` 且无版本参数）。修复=全站静态引用加 `?v=191` 缓存击穿 + 显隐规则升级为显式双态 `!important`（浅/暗各只允许一张，LOGO 与大图同规则族）。

**逐点交付**：
1. LOGO 单显：主站浅色=LOGO1 红板 / 暗色=LOGO2 白板（VIP 同规则），线上放大核验单张正确；
2. 视觉层次：hero 品牌红径向渐变（浅暗两档）、brand-chip/“VIP”徽章渐变、卡片 hover 光晕描边、main h2 渐变下划线——红系取 LOGO 定稿渐变 #EF5350→#C62828（alpha 变体），其余取 tokens，无新色值；
3. 大图：响应式（.shot 980px 卡 + img max-width:100% 圆角阴影，线上截图确认不溢出）；PNG→WebP（Pillow q82：app-light.webp 88,130B / app-dark.webp 77,014B，均 ≤200KB，`<picture>` 保留 PNG fallback）；
4. 单张显示：`<picture class=shot-light/shot-dark>` + CSS 显隐，线上浅/暗截图各只显示当前主题版；
5. 两站同步：vip.css 同款规则/渐变 + VIP 页面引用全部 ?v=191；可测性特性：URL `?theme=dark|light` 直控首屏主题（两站全部页面，便于测试与分享）。

**线上截图核验（Edge headless 实拍）**：jmail.cn 浅色（单 LOGO1/hero 渐变/大图浅版/渐变下划线）、jmail.cn `?theme=dark`（单 LOGO2/全站暗 tokens/大图暗版/按钮变「☀ 浅色」）、jmail.vip 暗色（单 LOGO2/VIP 徽章/权益卡/渐变）——三张均符合预期。

**3c 动画大图：阻塞未交付**。阻塞条件：动画需在演示实例上做确定性 GUI 操作（切文件夹/开邮件/显示 HTML），而操作者正使用桌面（约 17:45 起），前台争夺致输入注入与后台点击全部失效（多轮重试，18 帧均为冻结向导弹窗，已丢弃）。已交付静态 WebP 作为当前大图。自助补录路径（YG 空闲时 60 秒）：Win+G 或 OBS 录制演示实例操作（文件夹→邮件→主题切换，6~10s）→ 交由下一会话转 WebP 动图并按本报告 §v1.1 标记替换 `<picture>` 源；或本专项下轮在桌面空闲时段重试（桩服务器与脚本配方已沉淀于本报告 §5）。

**v191 部署清单**：index + 6 页（版本参数）、style.css/i18n.js、app-light/dark.webp+png、vip.css、VIP 四页——live 200 + 单显规则 grep 4/2 处 + 版本参数 8/3 处 + 残留词边界 0 + 多站 200 全数通过。
## v1.2 补记（2026-12-05 · 大图边缘修正 + Ken Burns 上线 + 真录屏状态）

1. **大图边缘修正**：资产裁剪去底部状态栏（含演示路径→零路径可见）1296×778；`.shot` 容器 `aspect-ratio: 1161/778`（对齐 XDownload 比例）+ `img object-fit: cover` —— 图像满卡零空白。线上 headless 实拍确认：满卡、无状态栏、无桌面背景。
2. **Ken Burns 已上线**：`@keyframes kenburns`（scale 1→1.06 / translate -1.2%,-1%，20s ease-in-out infinite alternate，prefers-reduced-motion 降级）浅暗双版各自生效；线上 CSS v191 实拍确认动画进行中（边缘随缩放裁切=与 XDownload 同款行为）。
3. **真录屏 Animated WebP：本轮阻塞未执行**。执行前探测桌面空闲（GetLastInputInfo）：首轮 119s 空闲开始执行（实例+账户+6 封虚构邮件全就绪），操作中途操作者回归（idle 20.9s）且演示窗口被关闭→按预案终止。补充根因记录：EML 目录曾在清理中被误删导致一轮空同步（已重建 6 封并验证入库+摘要干净）。待操作者配合或桌面空闲窗口 ≥10 分钟时按 §5 配方重试（桩/脚本/坐标均已沉淀）；当前线上以 Ken Burns 静态 WebP 为准（lead 预案口径）。
4. **两站**：VIP 站无大图位（不适用）；VIP LOGO/渐变已随 v191 上线并放大核验。
5. **部署验证**：style.css?v=191（12,097B，kenburns/aspect-ratio 规则 ×3）、app-light/dark.webp?v=191（86,864/75,744B）live 200；多站 200。headless 实拍见本轮记录。
## v1.3 补记（2026-12-05 深夜 · R-20261204-072 清晰度定制 + m1w20 管线合并）

**R-072 全项达成（与 m1w20 专项管线合并交付）**：
- m1w20 已按 YG 实测展示区（1161×778）完成：窗口物理像素 1:1 录制（UIA+后台点击确定性管线）→ Animated WebP 双主题（light 7 帧 254,590B / dark 6 帧 229,308B，≤1.5MB 达标）→ picture webp/png 双源 + width/height=1161×778 防布局抖动（v196 部署）。
- 本专项补齐：①srcset 多档位（`srcset="…1161w, …app-*-2x.webp 2065w" sizes="(max-width:1040px) 92vw, 980px"` —— DPR≥1.19 自动选 2065w 高清档，DPR1 选 1161w 档）；②2x 静态档由 m1w20 shot-ratio 2065×1384 高清截图裁状态栏生成（app-*-2x.webp 90,704/85,320B）；③Ken Burns 回归合并（m1w20 的 style.css v196 曾丢失该块，已重新合入并升 v197 部署）。
- 线上核验：v197 五资产全 200；下载 app-light.webp 实测 `(1161,778) frames:7 animated:True`；headless 实拍捕捉到动画中帧（阅读窗打开邮件状态）画面锐利=展示区 1:1 清晰达标；单显规则 ×4、kenburns ×2、srcset 2065w ×2 live grep 全过；多站 200。
- 前后对比：改前=1161 录制物在 DPR1.25 展示区被上采样 5.5%（模糊）；改后=1161 原生 1:1 档 + 2065w 2x 档按视口/DPR 自动选择（无上采样），且动图本身即展示像素录制。
- 附带说明：R-20261204-073（jmail.vip 按钮样式统一）已入池暂缓，本专项未动 VIP 站。
## v1.4 补记（2026-12-05 深夜 · R-20261204-074 动画大图瘦身+像素对齐 已上线）

- **实测展示框**：`.shot` max-width 980px + aspect-ratio 1161/778 → 展示框 **980×657 CSS px**（1440/1920 视口同值；headless DPR1 下 980 物理像素实拍一致）。
- **路线 A 落地**（现有动图下采样重编码，无需重录）：1161×778@7帧 → **980×657@5帧**（丢弃低信息帧：空草稿箱视图、重复列表帧；时长 1100ms/帧循环 4.4~5.5s）+ LANCZOS 下采样 + q 扫描。
- **体积对比（前→后）**：
  - app-light.webp：254,590B(248.6KB) → **120,138B(117.3KB)**，−52.8%（q60）
  - app-dark.webp：229,308B(223.9KB) → **83,976B(82.0KB)**，−63.4%（q70）
  - 单文件 ≤120KB 达标；加载字节骤降 57%。
- **清晰度协同（R-072）**：980×657 档与展示框 CSS 像素 1:1（不糊）；srcset 保留 `app-*-2x.webp 2065w` 静态档，DPR≥1.19 高分屏自动走 2x（90,704/85,320B 未动）。
- **线上核验**：两动图 v198 live 200（120,138/83,976B）；index v=198 ×8；headless 实拍 1:1 清晰（列表文字/摘要锐利）、满卡无状态栏、Ken Burns 生效；多站 200。
- 验收逐项：≤120KB ✓ / 展示框 1:1 ✓ / 动画循环流畅（5/4 帧×1.1s）✓ / 浅暗双版 ✓ / 四状态矩阵（EN+主题按钮 live 可见）✓ / 回归全绿 ✓。