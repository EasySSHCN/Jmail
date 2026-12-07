# M1-W12 在线升级 · website 侧交付报告（m1-w12-updater-web-report.md）

> 执行档：m1w12-updater-web（GLM-5.3-Flash）· 日期：2026-12-04
> 任务来源：R-20261203-012 在线升级 website 侧拆分（客户端 updater 六模块由并行线执行，本线未触碰 windows/src-tauri）
> 上游依据：docs/04-windows.md §6（D-08）、docs/09-website-ops.md §4/§5-5、docs/updater-research.md（只读，部署约定来源）

---

## 1. 产出清单

| # | 文件 | 动作 | 内容 |
|---|---|---|---|
| 1 | website/update/latest.json | 精化 | 七字段契约样例 + `$comment` 文件头注释「CI push-release.ps1 签名覆盖，禁手改」+ 字段自检说明 |
| 2 | website/DEPLOY-UPDATE.md | 新建 | 部署四步（备份→上传→chown→校验）+ minisign 签名流程 + CI 私钥机密注入 + 回滚步骤（上一版清单保留） |
| 3 | website/download.html | 修改 | 新增「自动检查更新（客户端内完成）」说明区块（三卡：检查/校验/回滚）+ footer「升级公告」入口 |
| 4 | website/announcement.html | 新建 | 升级公告页骨架：v0.1.1 更新日志占位模板（版本号/日期/新增/修复/安全/下载链接与 SHA-256 占位）+ 历史公告占位 |
| 5 | website/sitemap.xml | 修改 | 公告页入图 + download lastmod 刷新 2026-12-04 |
| 6 | docs/m1-w12-updater-web-report.md | 新建 | 本报告 |

---

## 2. latest.json 契约字段核对表

契约唯一权威：docs/09-website-ops.md §4.1 = docs/04-windows.md §6.1（02 §2.5 转引用）。逐字段核对结果：

| 字段 | 契约要求 | 样例现值 | 核对 | 说明 |
|---|---|---|---|---|
| `version` | 本次发布版本号 | `"0.1.1"` | ✅ | v0.1.1 结构占位；CI 发布时重写 |
| `pub_date` | UTC ISO8601（仅展示，禁硬时效字段——updater-research §5-2 EasySSH ts 教训） | `"2026-12-03T08:00:00Z"` | ✅ | CI 覆写 |
| `notes` | 更新说明；客户端宽容解析字符串/对象双形态（updater-research §4.2 R-20261128-017 教训） | 字符串占位 | ✅ | CI 覆写 |
| `min_version` | 低于此版本强制更新（安全兜底，04 §6.1） | `"0.1.0"` | ✅ | CI 覆写 |
| `url` | HTTPS 主域直链 `https://jmail.cn/update/<ver>/Jmail-<ver>.exe` | `https://jmail.cn/update/0.1.1/Jmail-0.1.1.exe` | ✅ | 任务指定占位；CI 覆写 |
| `sha256` | 更新包 SHA-256 小写 hex 64 位 | `""` 置空 | ✅ | **待 CI**（push-release.ps1 计算） |
| `signature` | minisign Ed25519 对 [url+sha256+version+pub_date] 规范化串的签名 | `""` 置空 | ✅ | **待 CI**（签名位禁手改） |

补齐项：文件头 `$comment`（严格 JSON 内合法键；客户端宽容解析忽略未知字段）写明「CI push-release.ps1 签名覆盖，禁手改」+ 七字段自检口径 + 规范串引用。**结论：七字段齐全、占位纪律合规，可交 CI 接管。**

---

## 3. 部署文档要点（website/DEPLOY-UPDATE.md §2/§4）

**部署四步**（照搬 updater-research §3 三项目共用模式，落点 `/www/wwwroot/jmail.cn/update/`）：

1. 备份：`cp -a latest.json latest.json.bak-<ts>`（上一版清单保留 = 回滚点）；
2. 上传：**先包后清单**（`update/<ver>/Jmail-<ver>.exe` 先落位，清单用写临时文件 + 原子 `mv` 替换，杜绝半写清单被客户端拉到）；
3. 属主/权限：`chown www:www` + `chmod 644`（否则静态读失败，updater-research §5-1）；
4. 校验：线上 curl 门禁（版本一致性，远端 ≠ 本次版本即中止）+ 包 sha256 本地/远端比对 + minisign 验签（XDownload verify-site-release.ps1 三线一致模式）。

**CI 接管（§3）**：tag `v*` 触发 release 流水线；`MINISIGN_SECRET_KEY` / `MINISIGN_PASSWORD` 经 GitHub Actions Secrets（release environment 级）注入，Authenticode 走云签名服务机密，**清单 minisign 与包 Authenticode 双密钥独立**（04 §7.2-5）；CI 内 `sha256 → 回填全字段 → minisign -S`，规范串固定 [url+sha256+version+pub_date] 字段顺序并与客户端 verify.rs 共用签名 crate（EasyRDP R-20261117-008 字段顺序验签必败教训）；签名动作只在 CI，本地不签名；重签需 ADR（04 §7.2 纪律）。

**回滚（§4）**：恢复最近一份 `latest.json.bak-<ts>`（原子 mv + chown + curl 门禁确认 version 回旧版）；回滚目标是**上一版已签名清单**，缺失备份必须走 CI 重签禁手填；旧版包目录永久保留保证 url 可达；客户端 cmp_version 严格 Greater 防降级（已升级用户不被拉回）；beta 清单独立备份独立回滚。

---

## 4. 与客户端 updater 六模块的接口对齐确认

客户端模块清单依据 updater-research §4.1（windows/src-tauri/src/updater/，并行线实现，本线未触碰）。website 侧承诺逐模块核对：

| 客户端模块 | 消费 website 侧 | 对齐结果 |
|---|---|---|
| `mod.rs` 检查 | GET latest.json 整份 JSON；version/min_version；缓存命中返回完整清单 | ✅ 七字段齐全静态可达；DEPLOY-UPDATE §5-1 约定 `Cache-Control: max-age=60` |
| `verify.rs` 三重校验 | signature（规范串 [url+sha256+version+pub_date]）、sha256 小写 hex、Authenticode 包本体 | ✅ 规范串顺序在 DEPLOY-UPDATE §3.3 固化并承诺与 verify.rs 共用 crate；sha256 口径一致 |
| `download.rs` 下载 | url HTTPS 直链 + Range 断点续传 | ✅ nginx 静态默认 Range；url 一律主域直链 |
| `swap.rs` 替换/回滚 | 回滚依赖旧版清单可恢复 | ✅ DEPLOY-UPDATE §4 备份保留 + 恢复流程 |
| `log.rs` 日志 | 无 website 侧消费 | ✅ 不涉及 |
| `guard.rs` 防护 | url 域名白名单（jmail.cn） | ✅ url 模板固定 `https://jmail.cn/update/...` |

**零标识红线确认**（09 §4.1 / 04 A6）：清单仅 GET、无 cookie/设备标识；服务端 v1 不加任何统计注入（DEPLOY-UPDATE §5-4）。**硬时效字段确认**：清单无 ts/expiry（pub_date 仅展示）。**双通道确认**：`update/latest.json`（stable）+ `update/beta/latest.json`（beta，同格式同签名密钥），与 download.html 双通道表、DEPLOY-UPDATE §1/§4 一致。

---

## 5. 用户体验侧改动核对（DESIGN.md 合规）

- download.html 新区块复用现有类（`.section/.container/.cards/.card/.muted/.lead/.code/.inline`），**零新色值、零新 CSS**，light/dark 双主题自动生效（全部走 CSS 变量）；
- `.btn-primary` 未新增（区块为纯说明，无动作按钮）；字重未引入 700+（strong 沿用浏览器默认 bold 仅用于关键词，标题层级走 h2/h3 既有样式）；
- announcement.html 同构现有页面骨架（header/nav/footer/theme 预置脚本/OG 元信息），SVG LOGO 渐变 id 改为 `jm-z13` 避免与页面内其他实例冲突；占位内容全部 `<占位>` 标注，符合占位符纪律；
- sitemap/robots 无失效链接；新增页均为相对路径引用，file:// 直开可用（site.js 零依赖模式不变）。

## 6. 遗留与移交

1. `sha256` / `signature` 置空待 CI：push-release.ps1（scripts 线，非本文件域）接管后首发布即覆写——部署文档 §2 第 4 步门禁会拦住「空签名清单」上线（minisign 验签不过即中止）。
2. announcement.html 的发布日期/日志内容为占位模板：约定随 CI 发布流程填充（页内注释已标注「随 CI 生成内容替换，禁止手填已发布版本」）；如 CI 暂不接管公告页填充，需在发布 checklist 中加人工步骤（本线建议：并入 push-release.ps1 第 6 步产出物同步）。
3. `<SSH_HOST>/<SSH_PORT>/<DEPLOY_KEY_PATH>/<MINISIGN_PUB_KEY>` 等部署凭据全部占位，由 maintainer 填入部署机密位；禁入仓库（AGENTS.md §3-6 占位符纪律）。
4. beta 通道（`update/beta/latest.json`）目录尚未建占位文件：beta 清单首版由 CI 生成，本线未预置空壳（避免未签名空清单被误部署），已在部署文档标注。
