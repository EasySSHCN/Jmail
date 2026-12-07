# YG 手工介入清单（Jmail 立项自动化推进的边界交接）

> 原则：代理自动推进一切可自动化事项；凡涉及**花钱、实名主体、外部平台人工审核、真机操作**的事项需要 YG 介入。
> 本清单按紧急度排序。✅=已可立即办理，⏳=到达某阶段时才需要。

## A. 立即办理（关键路径，拖延直接卡发布）

| # | 事项 | 为什么急 | 入口/方式 | 预计周期 |
|---|---|---|---|---|
| A1 | ~~jmail.cn 域名注册~~ **✅ 已完成（2026-12-03）**：jmail.cn / www.jmail.cn / jmail.vip / www.jmail.vip 四域名注册 + HTTPS 全通（lead 实测 200）；真实页面建设中（m05-website），部署待 YG 提供 FTP/面板方式 | — | — | — |
| A2 | **主体决策**：个人开发者 vs 注册公司/个体户 | 决定软著著作权人、备案主体、商店企业账号、EV 证书主体 | YG 拍板；如注册公司需 3-7 天 | 拍板即可 |
| A3 | **ICP 备案**（jmail.cn） | 09 官网/更新 API 必须备案后才能国内接入 | 阿里云/腾讯云备案系统（服务器已就绪：与 XDownload/EasyRDP 同服）；**待 YG 确认：该服务器是否在境内 + 备案是否已办**——境内则 .cn 必须备案（接入商检查），页脚需挂备案号 | 2~4 周 |
| A4 | **Gmail OAuth 审核提交**（Google Cloud 项目 + OAuth consent screen） | 隐私政策上线前只能走"测试模式"；正式审核周期数周~数月，是全项目最阴险的坑 | console.cloud.google.com 建项目 → OAuth consent → 提交 verification（CLIENT_ID 形成后回填代码占位符） | 提交后数周 |
| A5 | **Microsoft Entra 应用注册**（Outlook OAuth PKCE） | M1 的 Outlook 接入 | portal.azure.com → App registrations | 1~2 周 |

## B. 随 M0/M1 进度办理

| # | 事项 | 触发点 | 说明 |
|---|---|---|---|
| B1 | 软件著作权登记 | core 代码骨架出来（M0-2 后）| 提供源码前后各 30 页 + 说明书；代理可代为整理材料，YG 提交（著作权人按 A2 决策） |
| B2 | 商标「Jmail/捷妹儿」第 9 类 + 第 42 类 | 立项后尽早 | 商标局网申或代理机构；受理即可用™ |
| B3 | App 备案 | M2 前（Android 包名确定后） | 随 ICP 主体在同一个备案系统 |
| B4 | 商店开发者账号：华为 AGC / 小米 / OPPO / vivo / 应用宝 / Google Play | M1.5~M2 | 企业认证按 A2 主体；AGC 需要时开通 Login Kit / Push Kit |
| B5 | Windows 代码签名证书（EV） | M1 发布前 | Azure Trusted Signing（推荐，CI 直接集成）或 SSL.com/Certum EV；需 A2 主体资质 |
| B6 | ~~jmail.cn 服务器 + HTTPS 证书~~ **✅ 服务器就绪（2026-12-03）**：官网空间已创建（同 XDownload/EasyRDP 服务器），HTTPS 有效；**待 YG 提供**：部署方式（FTP 账号或面板操作方式），页面构建完成后代理推送 | 官网上线前（M1.5） | 真实页面由 m05-website 产出至 website/ 仓库 |
| B7 | 通知邮箱 | 需求池巡检邮件通知启用时 | 提供 SMTP_HOST/PORT/USER/PASS 环境变量给代理（或写本地机密文件，不入库） |
| B8 | GitHub 仓库 + secrets | M0-3 完成后首次 CI 运行 | 建私有仓库 push；配 CI secrets（清单见 docs/m0-3-ci-report.md） |

## C. 安装类（一次性环境，可授权代理代办或自行装）

| # | 事项 | 用途 | 备注 |
|---|---|---|---|
| C1 | Docker Desktop（Windows） | 容器化邮件服务器测试（Dovecot/Postfix）、ci-core 集成测试 | 不装则集成测试降级为 mock 录放，E2E 真实收发留到真机阶段 |
| C2 | Android 真机一台（USB 调试） | M2 真机验证 | adb 在 Android SDK platform-tools 内 |
| C3 | 鸿蒙真机/模拟器 | M3 真机验证 | DevEco Studio 已装（含模拟器能力） |
| C4 | pwsh 7（可选） | CI 双解释器冒烟（08 §8-5）的本地复现 | 本机宿主现为 PS5.1 引擎（实测 `-AsByteStream` 不支持）；Parser 0 错误已证明脚本无 7-only 语法，非阻塞 |

## D. 测试确认（全部自动化阶段的终点，YG 手工介入点）

到达此点时，代理会交付：可安装产物（或构建指引）+ 测试步骤清单 + 回滚方式。YG 执行：

1. **Windows 绿色版冒烟**：拷贝 Jmail.exe 到任意目录（含 U 盘）→ 双击 → 首启向导 → 添加一个真实邮箱账户（QQ 邮箱授权码最简单）→ 收信/搜索/发信 → 杀进程重开验证离线缓存 → 删除 data\ 目录验证便携零残留。
2. **Android 安装包真机冒烟**（M2 后）：安装 → 后台收信推送 → 通知点开。
3. **鸿蒙 HAP 真机冒烟**（M3 后）：AGC 证书签名包安装 → 三栏折叠屏 → Push Kit 唤醒。
4. **更新链路验证**：旧版本 → 官网 latest.json 检测更新 → 三重校验通过 → 升级成功（需 B5/B6 就绪）。

## E. 明确交给代理、无需 YG 操心的事项

- 需求池流水线 + 每日巡检定时任务（代理搭建并演练，最终随 D 一起验收）
- core Rust workspace / 四项技术验证 / CI 五条流水线 / 全部构建与发布脚本
- M1 起的产品代码实现、UI 骨架、测试与演练
- 每日巡检发现的缺陷（S4 来源）自动入池；满 N=5 待处理的日常 patch 自动发布周期（里程碑门禁期除外）

---
*维护：lead · 2026-12-03 · A 组四项（域名/主体/备案/OAuth）请在收到本清单后尽快启动。*
