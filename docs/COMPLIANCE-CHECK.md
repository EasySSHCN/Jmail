# Jmail 合规自检（docs/08 §7.3 第 4 步）

## 0.8.20 合规自检（release-0820 · 2026-12-20，全 PASS）

> 范围：0.8.20 三端发布（桌面 0.8.19 修复延续 + 独立进程 updater/single-instance/old 清理 + 移动端 OTA M1–M3b）；构建树 M'=`d3e265c3385630637d4e6e7ececffcdddb95ffce`；证据 `evidence/release-0820/go-0820/s1-compliance.txt`、`s0-version-sync.txt` 与本日志 S1。

- **JMAILVIP1 激活码正则 0 命中**：在 `B:\jmail-0817` 执行 `git -C ... grep -I -nE 'JMAILVIP1\.[A-Za-z0-9_-]{60,}\.[A-Za-z0-9_-]{60,}' -- .`，0 命中、EXIT=1；范围为已跟踪文本文件，`reqpool/`、`evidence/`、`dist/`、`releases/` 等忽略目录不在扫描范围。
- **secret 不入仓（仓库范围）**：`git ls-files` 中 `.env/.pem/.key/.keystore/.p12/.pk8/.age/.jks/keys.php/download-secret` 0 命中；`website/api/download` 仅 `README.md`、`file.php`、`token.php` 3 件；服务器侧 secret 文件不在仓库范围，本轮未访问。
- **D-22 SDK 白名单零新增**：相对 v0.8.19（`1a79fa4`），`android/app/build.gradle.kts` 变更 120 行为 versionCode/versionName（80200/0.8.20-cn）+ release 签名硬失败校验 + OTA base URL BuildConfig 字段；`core/Cargo.toml` 仅版本号 0.8.20；`core/Cargo.lock`、`windows/src-tauri/Cargo.lock` 的 name/version 差异仅为内部 jmail-* crate 0.8.19→0.8.20；无新增第三方广告/统计/推送 SDK；Harmony OTA 使用系统 API `request.agent` / `DocumentViewPicker`，非第三方 SDK。SDK 清单无变更 ⇒ App 备案同步变更项不适用。
- **隐私政策 v1.1 + 存档页**：`website/privacy.html` title/description 等含 v1.1；`website/privacy/v1.0/index.html` 存在且 `noindex`；0.8.20 无新增数据项。
- **备案材料在办留档**：ICP 备案号待下发、软著材料在办，沿用 项目协调 2026-12-16 21:25 评审结论口径留档（非“已取得证号”）。
- **版本一致性**：`verify-version-sync.ps1 -RepoRoot B:\jmail-0817` → `[PASS] 四处版本一致：0.8.20`，EXIT=0（Android versionCode 80200 / Harmony versionCode 33）。
- **发布物脱敏三层**：Windows `check-desensitize` PASS（对照 Jmail=57）；Android so 两件 PASS、整包仅 MIT 版权行 `EasySSH`×1（0.8.17 起既有白名单口径，其余 10 串×双编码 0 残留）；Harmony HAP binding/desens/整包脱敏 PASS。详见 `docs/0.8.20-发布日志.md` S0。

---

## 0.8.16 合规自检（release-0816 · 2026-12-18，全 PASS）

> 范围：0.8.16 功能与修复批（R-20261217-010 关闭窗口行为三态 + close-exit / R-20261217-011 新邮件通知与点击聚焦 / R-20261218-001 Windows 单实例 + 托盘唯一性 / R-20261218-002 QQ 文件夹树旧库归一化）发布前合规自检；执行 release-0816b；证据 evidence/release-0816/s1-compliance.txt 与 docs/0.8.16-发布日志.md S1。

- **JMAILVIP1 激活码正则 0 命中**：已跟踪与 --untracked 均 0 命中（reqpool/evidence/dist/releases 等忽略目录不在扫描范围）。
- **secret 不入仓（仓内范围）**：git ls-files website/api/download 仅 README.md / file.php / token.php 3 件；download-secret 历史 0；.env/.pem/.key/.keystore/.p12/.pk8/.age/keys.php 已跟踪 0 件。
- **D-22 SDK 白名单变更核对**：与 v0.8.15 比 android/app/build.gradle.kts 仅 versionName/versionCode 2 增 2 删；windows/src-tauri/Cargo.toml +11 行（tauri-plugin-single-instance = "2" 及其 lock 新增 1 个 crate：tauri-plugin-single-instance 2.5.5，Tauri 官方插件，非第三方广告/统计/推送 SDK）。SDK 清单有变更 ⇒ 已核对 App 备案同步变更需求；备案材料在办（ICP 备案号待下发，软著材料在办），按 项目协调 2026-12-16 21:25 评审结论口径留档，不新增第三方 SDK。
- **隐私政策 v1.1 + 存档页**：website/privacy.html title/description/og:title 与 assets/i18n.js pv.title 三语均 v1.1；website/privacy/v1.0/index.html 存在；0.8.16 无新增数据项。
- **备案材料在办留档**：ICP/软著/登记号沿用 docs/COMPLIANCE-CHECK.md「备案材料在办（ICP 备案号待下发，软著材料在办）」留档口径（项目协调 2026-12-16 21:25 评审结论）。
- **版本一致性**：verify-version-sync.ps1 → [PASS] 四处版本一致：0.8.16（Android versionCode 80160 / 鸿蒙 versionCode 29）。
- **构建产物已按脱敏三层复扫**：三端 0 残留（Android 仅 classes.dex 命中既有 MIT 版权行 EasySSH×1，已留档）——详见 docs/0.8.16-发布日志.md S2。

---

## 0.8.15 合规自检（release-0815 · 2026-12-17，全 PASS）

> 范围：0.8.15 缺陷修复批（R-20261217-009 存量 base64 / R-006 自动检查更新 / R-007 进度条 / R-008 升级应用假成功）发布前合规自检；执行 release-0815；证据 evidence/release-0815/s1-compliance.txt 与 docs/0.8.15-发布日志.md S1。

- **JMAILVIP1 激活码正则 0 命中**：已跟踪与 --untracked（工作树 clean + ignored 构建资产）均 0 命中（-I 跳过二进制；reqpool/evidence/dist/releases 等忽略目录不在扫描范围）。
- **secret 不入仓（仓内范围）**：git ls-files website/api/download 仅 README.md / file.php / token.php 3 件；download-secret 历史 0；.env/.pem/.key/.keystore/.p12/.pk8/.age/keys.php 已跟踪 0 件。
- **D-22 SDK 白名单零新增**：与 0.8.14 比仅 ndroid/app/build.gradle.kts 4 行（versionName/versionCode 2 增 2 删）；core/Cargo.lock、windows/src-tauri/Cargo.lock 新增 name/source 0 行。SDK 清单无变更 ⇒ App 备案同步变更项不适用。
- **隐私政策 v1.1 + 存档页**：website/privacy.html title/description/og:title 与 ssets/i18n.js pv.title 三语均 v1.1；website/privacy/v1.0/index.html 存在；0.8.15 无新增数据项。
- **备案材料在办留档**：ICP/软著/登记号沿用 docs/COMPLIANCE-CHECK.md「备案材料在办（ICP 备案号待下发，软著材料在办）」留档口径（项目协调 2026-12-16 21:25 评审结论）。
- **版本一致性**：erify-version-sync.ps1 → [PASS] 四处版本一致：0.8.15（Android versionCode 80150 / 鸿蒙 versionCode 28）。
- **构建产物已按脱敏三层复扫**：三端 0 残留（Android 仅 classes.dex 命中既有 MIT 版权行 EasySSH×1，已留档）——详见 docs/0.8.15-发布日志.md S2。

---
# Jmail 合规自检（docs/08 §7.3 第 4 步）

## 0.8.14 合规自检（release-0814 · 2026-12-17，全 PASS）

> 范围：0.8.14 批（R-20261217-003 base64 正文乱码修复）发布前合规自检；执行 release-0814；证据 `evidence/release-0814/s1-compliance.txt` 与 `docs/0.8.14-发布日志.md` S1。

- **JMAILVIP1 激活码正则 0 命中**：已跟踪与 `--untracked`（未跟踪非 ignored）均 0 命中 EXIT=1（`-I` 跳过二进制；`reqpool/`、`evidence/`、`dist/`、`releases/` 等忽略目录不在扫描范围）。
- **secret 不入仓（仓内范围）**：`git ls-files website/api/download` 仅 README.md / file.php / token.php 3 件；`download-secret` 历史 0；`.env/.pem/.key/.keystore/.p12/.pk8/.age/keys.php` 0 命中。
- **D-22 SDK 白名单零新增**：与 `v0.8.13` 比仅 `android/app/build.gradle.kts` 4 行（versionName/versionCode 2 增 2 删）；`core/Cargo.lock`、`windows/src-tauri/Cargo.lock` 新增 name/source 0 行。SDK 清单无变更 ⇒ App 备案同步变更项不适用。
- **隐私政策 v1.1 + 存档页**：`website/privacy.html` title/description/og:title 与 `assets/i18n.js` pv.title 三语均 v1.1；`website/privacy/v1.0/index.html` 存在且 noindex；0.8.14 无新增数据项。
- **备案材料在办留档**：ICP/软著/登记号正则 0 命中 EXIT=1；沿用 `docs/COMPLIANCE-CHECK.md`「备案材料在办（ICP 备案号待下发，软著材料在办）」留档口径（项目协调 2026-12-16 21:25 评审结论）。
- **版本一致性**：`verify-version-sync.ps1` → `[PASS] 四处版本一致：0.8.14`（Android versionCode 80140 / 鸿蒙 versionCode 27）。
- **构建产物已按脱敏三层复扫**：三端 0 残留（Android 仅 classes.dex 命中既有 MIT 版权行 EasySSH×1，已留档）——详见 `docs/0.8.14-发布日志.md` S2。

---

## 0.8.13 合规自检（privacy-v11-fix · 2026-12-16）

> 执行：privacy-v11-fix（子代理）· 2026-12-16 21:2x（Asia/Shanghai）
> 范围：仅站点隐私文案、`/privacy/v1.0/` 存档页与本文档；未 commit/push/上传，未派子代理，未运行产品。
> 结论：**合规必修项已闭环**——隐私 v1.1 页面元信息/标题/i18n 统一、v1.0 历史存档补齐；ICP/App 备案/软著按 0.8.11 口径留档为「备案材料在办」；D-22 白名单零新增；JMAILVIP1 正则 0 命中；secret 不入仓（仓内范围）。

## 1. 隐私政策 v1.1 一致性（含存档页）

**判据**：`privacy.html` 的 `<title>`、description、og:title、正文版本行及 `assets/i18n.js` 的 `pv.title` / `pv.meta.html` 等版本标识统一为 v1.1；正文为 v1.1（2026-12-14 生效）；`/privacy/v1.0/` 存档页存在且可从现行页进入；全站其它引用无旧版本号。

**改动**：
- `website/privacy.html`：title v1.0→v1.1；meta description / og:title v1.0→v1.1；正文版本行去掉「存档页待建，上线前补」，加 `/privacy/v1.0/` 与「历史版本 v1.0」链接；i18n.js 缓存戳更新为 `v=20261216a`。
- `website/assets/i18n.js`：`pv.title` 简/繁/英三语统一 v1.1；`pv.meta.html` 三语补 `/privacy/v1.0/` 链接与「历史版本 v1.0」链接。
- `website/privacy/v1.0/index.html`：新建 v1.0 历史存档页（`noindex, follow`）。
- 其余页面（15 页页脚、`agreement.html`、`docs.html`、`sitemap.xml` 等）只引用 `privacy.html`，不携带版本号；`keywords` 无版本字段、`twitter:title` 无版本字段，均无旧版冲突。

**v1.0 原文来源**：Git 历史提交 `62273daf2e94804c5d9cb0e5bd40458784f0cfcb`（2026-12-10，`website/privacy.html`；即 v0.8.0/`9fbff23` 引入 v1.1 改动之前的版本）。存档页正文据该提交还原并去除用于当前 i18n 的 `data-i18n*` 属性；v1.0 原文的生效日期为占位符（`【生效日期占位】`），已在存档页注明「v1.0 原文未载明」。存档页不含 v1.1 新增的「应用锁 / 生物识别」「本机备份包」两行。

**判据命令与结果**（在 `Jmail/` 执行）：
```powershell
Select-String -Path website\privacy.html -Pattern 'v1\.0|v1\.1'
# → title/description/og:title 均已为 v1.1；正文行 = 版本 v1.1 + 生效日期 2026-12-14 + 存档链接
Select-String -Path website\assets\i18n.js -Pattern '"pv\.title"'
# → zh/hant/en 均为 v1.1
Test-Path website\privacy\v1.0\index.html
# → True
Select-String -Path website\privacy\v1.0\index.html -Pattern 'noindex|版本：v1\.0'
# → name="robots" content="noindex, follow"；版本：v1.0
```

**结果：PASS**。页面标题/meta/i18n 与正文 v1.1 一致，存档页补齐并可回溯。

## 2. ICP / App 备案 / 软著材料状态（照 0.8.11 留档）

**口径来源**：`docs/0.8.11-发布日志.md` S1（2026-12-15 23:27）——SDK 清单无变更无需 App 备案同步；隐私 v1.1；软著/备案号按内测豁免口径（用户 2026-12-04 授权，R-20261203-027，官网直发内测分发不上商店）跳过，正式上架前恢复全量（manual-intervention A3/B1）。`docs/08-engineering-release.md` §7.3 同口径。

**当前状态**：
- **备案材料在办**；**ICP 备案号待下发**（尚无实际备案号）。
- 软著登记材料：按 0.8.11 记录留档，未取得登记号；App 备案：本版 SDK 清单零新增，无同步变更项。
- 页脚 ICP：`website/api/site/site-config.example.json` 为 `icp.enabled=false`、`icp.text="<ICP备案号占位>"`（默认不启用真实备案号）；`website/assets/site.js::initIcpSlot()` 仅在 `icp.enabled && icp.text` 时替换 `#icp-slot` 文案，未配置/接口异常时保留静态占位文案。备案号下发后配置 `enabled=true` + `text` 即可展示。
- 正式公开分发前须按 §7.3 恢复全量合规自检并取得软著/ICP/App 备案（manual-intervention A3/B1）。

**判据命令与结果**：
```powershell
git grep -I -n -E 'ICP备[0-9]{4}|软著登字第|软件著作权登记号|登记号[：:]' -- website windows android harmony
# → 0 命中，EXIT=1（当前仓库/页面/产物元数据无实际备案号/软著号）
Get-Content website\api\site\site-config.example.json
# → icp.enabled=false，icp.text="<ICP备案号占位>"
```

**结果：按留档口径 PASS，状态标注「备案材料在办」**（非“已取得证号”）。

## 3. D-22 SDK 白名单零新增

**判据**：与 `v0.8.11` 对比，0.8.13 不新增第三方 SDK；D-22 白名单仅推送 SDK（厂商/FCM/Push Kit）、WebView2，其余需 ADR 审批（ADR v0.1b 已加入华为 Login Kit）。

**判据命令与结果**：
```powershell
git diff --stat v0.8.11 -- android/app/build.gradle.kts android/gradle/libs.versions.toml harmony/oh-package.json5 harmony/entry/oh-package.json5 windows/src-tauri/Cargo.toml windows/package.json
# → 仅 android/app/build.gradle.kts | 4 ++--（2 insertions/2 deletions，versionCode/versionName）
git diff v0.8.11 -- core/Cargo.lock windows/src-tauri/Cargo.lock | Select-String -Pattern '^[+-]\s*(name|version|source) '
# → 仅内部 crate version 0.8.11 → 0.8.13；无新增 name/source
```
依赖面（当前工作树）：Android = androidx 系 + `jna:5.14.0@aar` + `kotlinx-coroutines-android:1.9.0` + `junit:4.13.2`；华为/小米/FCM 推送三项均为注释 `PLACEHOLDER` 未启用；Harmony 两个 `oh-package.json5` 的 `dependencies` 均为 `{}`；Windows 仍为 Tauri2/WebView2 等既有依赖。

**结果：PASS（白名单零新增）**；SDK 清单无变更 ⇒ App 备案同步变更项不适用。

## 4. JMAILVIP1 激活码正则 0 命中

**判据命令与结果**（在 `Jmail/` 执行）：
```powershell
git grep -I -nE 'JMAILVIP1\.[A-Za-z0-9_-]{60,}\.[A-Za-z0-9_-]{60,}' -- .
# → 0 命中，EXIT=1（已跟踪工作树）
git grep --untracked -I -nE 'JMAILVIP1\.[A-Za-z0-9_-]{60,}\.[A-Za-z0-9_-]{60,}' -- .
# → 0 命中，EXIT=1（已跟踪 + 未跟踪非 ignored 文件）
```
范围说明：`-I` 跳过二进制；`.gitignore` 忽略目录（`reqpool/`、`jmail_vip_data/`、`dist/`、`releases/`、`evidence/` 等）不在扫描范围。

**结果：PASS（0 命中）**。

## 5. secret 不入仓（仓库范围）

**判据命令与结果**：
```powershell
git ls-files website/api/download
# → website/api/download/README.md, file.php, token.php（3 件）
Get-ChildItem website\api\download -Recurse -Force
# → 仅上述 3 件；本地工作树无 download-secret.txt
git log --all --name-only --format= -- '*download-secret*'
# → 无输出
git ls-files | Select-String -Pattern '\.env|\.pem$|\.key$|\.keystore$|\.p12$|\.pk8$|\.age$|keys\.php$'
# → 0 命中
```
代码证据：`website/api/download/token.php` 中下载数据目录指向 webroot 外 `<WEBROOT>`，secret 路径为 `<WEBROOT>/download-secret.txt`；`website/api/download/README.md` 明确 secret 不入仓。**仓内 PASS**；服务器侧 secret 文件不在仓库范围，本次未访问/未校验。

## 6. 本次校验结果（对应任务步骤 4）

在 `Jmail/` 执行：
```powershell
python .tmp\validate_privacy.py
# → privacy.html: balanced=YES errors=0 links=42 bad_links=0
# → privacy/v1.0/index.html: balanced=YES errors=0 links=19 bad_links=0
# → 8 项版本/存档断言全部 PASS；VALIDATE_EXIT=0
node --check website\assets\i18n.js
# → NODE_CHECK_EXIT=0
```
HTML 配平使用 Python `html.parser`（`HTMLParser` 开闭标签栈）；链接存在性检查覆盖 `privacy.html` 与存档页全部本地 `href/src`（排除 http(s)/mailto/#），本地链接缺失 0；`node --check` 通过。

## 7. 结论与遗留

- 必修项 **PASS**：隐私 v1.1 统一（title/meta/og/i18n/正文）+ `/privacy/v1.0/` 存档页 + 从现行页链接进入；合规文档落盘。
- **仍待后续处理（不属本子代理范围）**：0.8.13 正式公开分发前的软著/ICP/App 备案证号取得（当前「备案材料在办」，ICP 备案号待下发）；服务器侧 secret 文件核验；fix-hierarchy 等既有改动入库/发布由主会话按流程处理。

---

## 0.8.21 发布合规自检小节（2026-12-21，release-0821 执行线）

- 1) JMAILVIP1 激活码模式：`git -C B:\jmail-0817 grep -I -nE 'JMAILVIP1\.[A-Za-z0-9_-]{60,}\.[A-Za-z0-9_-]{60,}' -- .` → **0 命中（EXIT=1）**。
- 2) secret 不入仓：`git ls-files` 过滤 `.env/.pem/.key/.keystore/.p12/.pk8/.age/keys.php/download-secret/.jks` → **0 行**。
- 3) D-22 SDK 白名单：`git diff --stat v0.8.20..5db59e0 -- android/app/build.gradle.kts harmony/oh-package.json5 harmony/entry/oh-package.json5 windows/src-tauri/Cargo.toml windows/src-tauri/Cargo.lock core/Cargo.toml core/Cargo.lock` → 仅 4 文件版本串与 lock 内部版本号（0.8.20→0.8.21），**无新增第三方 SDK**。
- 4) 隐私 v1.1 + `/privacy/v1.0/` 存档页在位；S7 回读 privacy 标题/存档链接 PASS；0.8.21 无新增数据项。
- 5) 四处版本一致性 `verify-version-sync.ps1` PASS（0.8.21）；Android 80201 / Harmony vc34。
- 证据：`evidence/release-0821/go-0821/s1-compliance-0821.txt`、`s0-freeze-0821.txt`。
- 结论：**S1-COMPLIANCE-0821=PASS**。