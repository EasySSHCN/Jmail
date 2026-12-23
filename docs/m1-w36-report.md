# M1-W36 波次报告：公测发布收口（反馈链 P0 + mock 回归 + 绑定复核 + ADR v0.2c）

> 版本 v1.0 · 2026-12-07 · 执行：项目协调 + w36-feedback / w36-mock 双线并行
> 触发：项目负责人 指令「执行 M1-W36 候选清单」（公测发布后 45 分钟）

## 1. 四线交付

| 线 | 交付 | 关键结果 |
|---|---|---|
| **W36-a 反馈 API 移植（P0）** | jmail.cn 反馈链全链闭环 | 公测发布即发现 feedback.html 有表单但服务器无 api/（反馈必失败）→ 移植同机 EasyRDP 成熟机制：`api/feedback/{common,submit,admin,envkey,keys.example}.php` + `api/captcha/img.php` + `admin.html` 反馈后台 + 数据目录 `<WEBROOT>/`（webroot 外 www:www 2775）+ nginx geo 白名单+auth_basic（备份 .bak-feedback-20261207）+ DDNS 白名单 cron。**端到端 4 用例**：合法信封 200 `fb-xxx` / 限流 429 / 超长 400 / 非 JSON 400；admin 非白名单 404 隐身、白名单 200+401 兜底；php -l 六文件全绿。**凭据纪律**：keys.php 服务器 random_bytes 现场生成零入库（.gitignore +git ls-files 复核）；admin 初始凭据 `<DEPLOY_HOME>/jmail-admin-credentials.txt`（root:600，项目负责人 阅后建议 rm） |
| **W36-b mock 回归补全** | core 315/0/1 全绿 | testmock.rs 补三缺口：UID SEARCH HEADER 真实匹配语义（原 HEADER 形态碰巧零命中）/ COPYUID 三形态（Tagged/Untagged/Missing）/ COPY stale 拒绝注入（运行期 setter）——**此前只靠 项目负责人 实测的 stale 复核重试/COPYUID 回写/SEARCH 复核三条链全部纳入 cargo 回归**（5 新用例，含命令序严格断言 COPY拒→SEARCH→COPY重试） |
| **W36-c Android 绑定复核** | 零漂移 ✅ | jmail_api.kt 81 方法 ↔ 8 个 export 块全一致；folder_unread_counts_json 移出生效（两边皆无）；代理四件齐全；两"多出"项为跨行签名 regex 假阳性 |
| **W36-d ADR v0.2c 草案** | docs/adr-draft-v0.2c.md | 三方案对比：C 现状固化+建夹前置校验（推荐立即）/ B QQ 专属挂载改道「其他文件夹」（W37+ 候选，前置探针「其他文件夹」嵌套上限）/ A 平铺映射（否决）。**两个决策点待 项目负责人 拍板** |

## 2. 仓库状态

- commit 链：d0af788（站点）→ 72d66a8（反馈 API，+1212/-19 十一文件）→ 364ab50（mock）→ 94d8a29（ADR+索引）——Gitee 全部同步 ✅；GitHub 推送遇家宽 443 抖动，后台间隔重推中（挂账：94d8a29 待推 GitHub）。
- keys.php 零入库（git ls-files 复核）；反馈数据落 webroot 外 jmail-data。

## 3. 遗留与待 项目负责人

1. admin 后台首次登录 `<DEPLOY_HOME>/jmail-admin-credentials.txt`（阅后 rm），登录后改密+绑邮箱（邮件通道需先在服务器 keys.php 配 HTTP 邮件网关）。
2. ADR v0.2c 两个决策点（C 基线确认 / B 探针+实施批准）。
3. Jmail 反馈采集定时任务（参照 EasySSH/EasyRDP 每日 harvest）——项目负责人 开口即建。
4. GitHub 重推结果核对（若后台重试仍失败改日网络恢复再推）。

——报告完（v1.0 · 2026-12-07 · 项目协调）
