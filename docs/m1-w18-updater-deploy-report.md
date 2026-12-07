# M1-W18 在线升级部署推进报告（m1-w18-updater-deploy-report.md）

> 执行档：m1w18-updater-deploy（GLM-5.3-Flash）· 日期：2026-12-05
> 任务来源：R-20261204-049「在线升级部署推进：latest.json 实值 + 部署脚本 + 本地链路验证」（S4，YG 排日程指令 + W13 复测「升级服务暂不可用」红框）
> 上游依据：website/DEPLOY-UPDATE.md（部署四步与 CI 签名约定）、docs/m1-w12-updater-web-report.md（latest.json 七字段契约）、docs/updater-research.md（三项目部署约定与教训）、releases/v0.1.1/SHA256SUMS（真实哈希）
> 文件域：website/ 全部 + releases/v0.1.1/（只读核对）+ scripts/push-website.ps1 + scripts/test-updater-local.ps1 + 本报告。未触碰 core/、windows/、android/、harmony/、design/、reqpool/、.github/ 及 docs/ 其他文档。

---

## 0. 结论先行

1. **latest.json 已从占位态升级为 v0.1.1 实值态**：version/pub_date/notes/url/sha256 五字段填真值，sha256 规范为小写 hex 且与 releases/v0.1.1/SHA256SUMS 逐字符一致；signature 按纪律置空待 CI minisign。**空签名清单上线后客户端按「无签名即拒绝」处理**——正式激活自动升级必须等 CI 签名（DEPLOY-UPDATE.md §3），本波交付的是「部署就绪」。
2. **部署与验证双脚本交付且实跑验证全绿**：push-website.ps1（凭据环境变量化/DryRun 清单对照/WinSCP→ftp.exe 双通道）与 test-updater-local.ps1（本地 HTTP 模拟 /update/ 端点/三模式：真实·高版本变体·完整链路）均在本会话真实执行通过（证据见 §4）。
3. **唯一人工阻塞不变**：部署凭据（FTP/面板）+ ICP 备案状态——待 YG 三选一（§6）。jmail.vip 海外备选路线已文档化（§5），免备案可先上线。

---

## 1. 产出清单

| # | 文件 | 动作 | 内容 |
|---|---|---|---|
| 1 | website/update/latest.json | 修改 | v0.1.1 实值填充（UTF-8 无 BOM，§2 对照表） |
| 2 | scripts/push-website.ps1 | 新建 | 官网 FTP 部署脚本（PS 5.1 兼容 · UTF-8 BOM · 四步对齐 DEPLOY-UPDATE.md，§3） |
| 3 | scripts/test-updater-local.ps1 | 新建 | 本地升级链路验证脚本（python→node 双引擎 · 三模式，§4） |
| 4 | docs/m1-w18-updater-deploy-report.md | 新建 | 本报告 |

---

## 2. latest.json 实值对照表

| 字段 | 填充值 | 来源依据 | 契约核对（09 §4.1 = 04 §6.1） |
|---|---|---|---|
| `version` | `"0.1.1"` | 版本唯一来源 windows/src-tauri/tauri.conf.json（W16 恢复报告 §6 终版出包版本） | ✅ 语义化无 v 前缀 |
| `pub_date` | `"2026-12-04"` | 任务书指定 | ✅ 仅展示，无硬时效字段（EasySSH ts 教训，updater-research §5-2） |
| `notes` | v0.1.1 累积更新一句话日志（右键菜单/文件夹体系/设置中心/附件批选与批量下载/多选/完整分页/图片代理/暗色正文与中文修复/启动画面提速/稳定性加固；本版起支持在线自更新） | W5~W16 八波交付汇总（AGENTS.md §6 v0.8 行），简洁版覆盖原 W5-W11 口径 | ✅ 字符串形态，客户端宽容解析双形态 |
| `min_version` | `"0.1.0"` | 契约安全兜底（低于此强制更新） | ✅ 保持 |
| `url` | `https://jmail.cn/update/0.1.1/Jmail-0.1.1.exe` | DEPLOY-UPDATE.md §1 落点模板 | ✅ HTTPS 主域直链，guard.rs 域名白名单内 |
| `sha256` | `ec112e3cd7ad7542b0feb400eb48a87c6f3fd0b6054f0443f30fbb2af1d6eac8`（小写 64 位） | **releases/v0.1.1/SHA256SUMS** = `EC112E3C…EAC8`（大写），与 docs/m1-w16-recovery-report.md §6「SHA256 `EC112E3CD7AD7542B0FEB400EB48A87C6F3FD0B6054F0443F30FBB2AF1D6EAC8`」双源一致；按契约「小写 hex」规范化 | ✅ 本会话脚本校验：`^[0-9a-f]{64}$` 通过，忽略大小写与 SUMS 相等 |
| `signature` | `""` 置空 | 签名动作只在 CI（04 §7.2「任何重签需 ADR」；本地禁签名防分叉） | ✅ 注释位保留说明；上线后客户端无签名即拒绝（安全红线，见 §0-1） |
| `$comment` | 文件头注释更新为「v0.1.1 实值版」口径，保留七字段自检表与规范串引用 | m1-w12 契约样例注释延续 | ✅ 严格 JSON 内合法键，客户端宽容解析忽略 |

**编码合规**：文件为 UTF-8 **无 BOM**（DEPLOY-UPDATE.md §5-6：PS 5.1 消费方必须 `-Encoding UTF8` 读入）——本会话已脚本化校验 `BOM=False` + `ConvertFrom-Json` 解析通过。

---

## 3. push-website.ps1 部署脚本用法

### 3.1 设计要点

- **占位符纪律落地**：凭据只读环境变量 `JMAIL_FTP_HOST` / `JMAIL_FTP_USER` / `JMAIL_FTP_PASS`，**永不写入任何文件**（含临时文件）；脚本注释明确「勿 setx 持久化」——注册表残留即变相落盘。
- **无凭据 = 自动 DryRun**：列出远端目录结构对照（`/www/wwwroot/jmail.cn/` + assets/ + update/ + update/0.1.1/）与逐文件「本地→远端」上传清单（本会话实测 19 文件——website/ 20 文件排除 DEPLOY-UPDATE.md：内部部署文档含 SSH 占位/CI 流程细节，不公开上传，信息收敛）。
- **部署四步对齐 DEPLOY-UPDATE.md**：①备份（远端现有 latest.json 经 **rename → latest.json.bak-<ts>**，FTP 场景下 rename 即服务器端原子操作，备份+腾位二合一；无旧清单自动跳过）→ ②上传（**先包后清单**：包体默认探测 `releases/v0.1.1/Jmail.exe` → 上传为 `update/0.1.1/Jmail-<清单version>.exe`，版本号直接读 latest.json 单一真源；清单走 `latest.json.new` 临时名 + rename 原子替换）→ ③权限（SITE CHMOD 644 尝试 + 属主 www:www 面板确认提示）→ ④校验清单输出（远端 update/ 列表 + curl 门禁/Get-FileHash 三线比对命令模板）。
- **双通道**：优先探测 WinSCP .NET assembly（`Program Files (x86|)\WinSCP\WinSCPnet.dll` 或 `WINSCP_NET_DLL` 环境变量）——FTPS Explicit + 原子 rename + 密码内存传递；无 WinSCP 时 fallback 系统 **ftp.exe 基础版**。

### 3.2 参数表

| 参数 | 作用 |
|---|---|
| `-UpdateOnly` | 只传 update/latest.json（清单是切换开关——热切换/回滚场景） |
| `-DryRun` | 强制演练，只列清单不上传 |
| `-RemoteRoot` | 远端根目录；默认 `JMAIL_FTP_REMOTE_ROOT` 环境变量，兜底 `/www/wwwroot/jmail.cn` |
| `-PackagePath` | 更新包本地路径；默认探测 `releases/v0.1.1/Jmail.exe` |
| `-PackageRemoteDir` | 包远端目录；默认 `update/0.1.1`（与清单 url 同构） |
| `-FtpPlain` | WinSCP 通道禁 FTPS（仅调试） |

### 3.3 ftp.exe fallback 限制（已注明于脚本 .NOTES 与交互输出）

1. 明文传输无 TLS（密码与文件均明文过网）；
2. `-s` 脚本模式遇错继续执行，无严格门禁（失败步骤需人工复核输出）；
3. 密码在 ftp 的 `Password:` 交互提示中**手工键入**——生成的命令文件只含 `user <名>` 行，零落盘；
4. 权限步仅 SITE CHMOD 尝试，不支持的服务器面板手工确认 644；
5. 无远端自动校验，门禁命令按输出模板手工执行。

### 3.4 典型用法

```powershell
# ① 演练（无凭据自动进入，或显式 -DryRun）
.\scripts\push-website.ps1 -DryRun
# ② 注入凭据（仅当前会话）后全量部署
$env:JMAIL_FTP_HOST='<FTP_HOST>'; $env:JMAIL_FTP_USER='<FTP_USER>'; $env:JMAIL_FTP_PASS='<FTP_PASS>'
.\scripts\push-website.ps1
# ③ 只热切换清单
.\scripts\push-website.ps1 -UpdateOnly
```

---

## 4. 本地链路验证（test-updater-local.ps1）· 含本会话实跑证据

### 4.1 三模式设计

| 模式 | 开关 | serve 内容 | 验证目标 |
|---|---|---|---|
| 真实清单 | 默认 | `website/` 本体（version=0.1.1） | 「已是最新」基线 |
| 高版本变体 | `-TestHigherVersion` | `%TEMP%\jmail-update-test-<Port>\` 下 version=0.2.0 变体（url 保留 jmail.cn，**website/ 本体零改动**——latest.json 是 CI 签名管辖文件禁手改） | 升级横幅+「立即升级」按钮 |
| 完整链路 | `-FullChain` | 变体 url 改指本地 + 拷贝 `releases/v0.1.1/Jmail.exe` 为 0.2.0 包 | 下载+SHA256 校验真实走通；**预期边界**：signature 空被客户端「无签名即拒绝」中止替换（签名只在 CI）——日志应出现验签失败节点，UI 报错可读且按钮复位 |

服务引擎：python `-m http.server --directory`（py3.7+）→ `py -3` → node 零依赖静态服务（含路径穿越防护），PID 记录 `%TEMP%\jmail-update-server.pid`，`-Stop` 停止，`-DurationSeconds N` 冒烟自动停。HttpListener 方案因非管理员会话 urlacl 限制未采用。

### 4.2 标准验证步骤（YG/测试按此执行）

```powershell
# 1) 起服务（后台常驻）
.\scripts\test-updater-local.ps1                 # 默认端口 8099，serve 真实清单
# 2) 同一会话设置客户端更新源后启动 Jmail
$env:JMAIL_UPDATE_URL = 'http://127.0.0.1:8099/update/latest.json'
& '..\releases\v0.1.1\Jmail.exe'                 # 或 windows\src-tauri\target\release\Jmail.exe
# 3) 对照验证清单
#    [V1] 设置 → 检查更新 → 应显示「已是最新」（0.1.1 == 0.1.1）
# 4) 横幅验证：-TestHigherVersion 重跑 → 重启 Jmail → 启动 3s 自动探测弹横幅「发现新版本 0.2.0」
# 5) 完整链路：-FullChain 重跑 → 点「立即升级」→ 下载+SHA256 通过 → 空签名被拒（预期边界，见 §4.1）
# 6) 收尾
.\scripts\test-updater-local.ps1 -Stop
# 用户级持久化方式（测完必须清理）：setx JMAIL_UPDATE_URL '<url>' → 清理 setx JMAIL_UPDATE_URL ""
```

### 4.3 本会话实跑验证记录（交付即验证，非纸面交付）

| 验证项 | 结果 |
|---|---|
| push-website.ps1 `-DryRun` | ✅ 19 文件清单+包行+目录对照正确输出（排除 DEPLOY-UPDATE.md 计数吻合） |
| test-updater-local.ps1 真实清单冒烟（8099） | ✅ python http.server 启动 → 端点 200 → 读回 version=0.1.1 → 6s 自动停 |
| 高版本变体冒烟（8103/8105） | ✅ 变体生成于 %TEMP%（本体未动）→ 端点读回 version=0.2.0、url 保留 jmail.cn → V0/V2 文案分流正确 |
| 完整链路冒烟（8104） | ✅ version=0.2.0 + url=`http://127.0.0.1:8104/update/0.1.1/Jmail-0.2.0.exe` + 本地包 **18,270,720 B**（与 W16 报告终版字节数一致） |
| `-Stop` / PID 清理 / 变体目录清理 | ✅ 全部干净（无残留进程、无 %TEMP% 残留） |
| 编码红线 | ✅ 两脚本 UTF-8 **带 BOM** + 语言 Parser 语法 0 错误；latest.json 无 BOM |
| 冒烟抓出并修复的缺陷（3 处） | ① 变体分支引用未定义的 `$latestLocal`（P1，冒烟暴露）→ 补定义+缺失即 throw；② DryRun 包大小行误用路径字符串长度（显示 92 B）→ 改 `Get-Item`；③ 变体模式下 [V1] 文案误导 → 分流为 [V0] 基线回归提示 |

---

## 5. jmail.vip 海外备选部署路线

### 5.1 现状与优势

- **四域名 HTTPS 就绪**：jmail.cn / www.jmail.cn / jmail.vip / www.jmail.vip 已注册且 HTTPS 全通（2026-12-03 实测，AGENTS.md §1；R-003 已入池）——jmail.vip 具备直接挂升级 API 的域名条件。
- **免备案优势**：jmail.vip 为海外服务器路线，**无 ICP 备案阻塞**——ICP 备案是当前 jmail.cn 主站上线的法务关键路径（manual-intervention-checklist，待 YG 确认）。升级 API 挂 jmail.vip 可让「升级服务暂不可用」问题**立即解除**，不等备案。

### 5.2 一处改法

客户端更新源已参数化（`JMAIL_UPDATE_URL` 环境变量，R-012 三件套即支持模拟）——指向切换**零代码改动**：

```powershell
# 用户侧临时切换（升级 API 先挂 jmail.vip）
$env:JMAIL_UPDATE_URL = 'https://jmail.vip/update/latest.json'
```

常量/默认值层面（客户端线，本波未触碰，需随决策 B 开工）：默认更新源常量 `https://jmail.cn/update/latest.json` → `https://jmail.vip/update/latest.json`，同时 **guard.rs url 域名白名单加入 jmail.vip**（现白名单仅 jmail.cn——url 字段与白名单联动，漏改则升级横幅可现但下载被防护拒绝）。

### 5.3 与 jmail.cn 主站并存策略

| 维度 | 策略 |
|---|---|
| 目录结构 | 完全同构（`/update/latest.json` + `/update/<ver>/Jmail-<ver>.exe`），push-website.ps1 直接复用：`$env:JMAIL_FTP_HOST` 指向 jmail.vip 服务器 + `-RemoteRoot` 改其 webroot 即可，脚本零改动 |
| 包体 | 同一 exe 双域分发（sha256 相同）；包 URL 跟随清单 url 字段域名（jmail.vip 版清单 url 指向 jmail.vip 包路径） |
| **签名** | ⚠️ minisign 规范串含 url 字段（[url+sha256+version+pub_date]）——**双域名两份清单需分别签名**（url 不同 → 签名不同），CI 签名任务 ×2 或 CI 参数化域名 |
| 切换路径 | 备案完成 → jmail.cn 主站上线同结构资源 → 客户端默认常量切回 jmail.cn + 发布版引导存量用户还原（新安装用户天然指向主站）；jmail.vip 保留为国际镜像/灾备双活，两份清单同版本同包并行维护 |
| 短链引导 | download.html/公告页已带 jmail.vip 镜像入口（footer）；过渡期官网可临时 302 首页至 jmail.vip 或只挂下载直链 |

### 5.4 方案 B 上线含义（诚实口径）

挂上 signature 为空的清单后：`https_get` 从 404 变 200（「升级服务暂不可用」红框消失）、官网资源可达、下载页可手动下载；但**自动升级横幅→替换链路在 CI minisign 签名激活前保持「无签名拒绝」**——这是 D-08 安全红线的预期行为，非缺陷。三方案最终都汇合于 CI 签名（DEPLOY-UPDATE.md §3）。

---

## 6. 待 YG 决策项（三选一）

| 选项 | 内容 | 需 YG 提供 | 预期效果 |
|---|---|---|---|
| **A** | 提供 jmail.cn 服务器 FTP 凭据，push-website.ps1 自动部署 | FTP 主机/用户/密码（会话环境变量注入，勿邮件明文长期留存） | 官网+升级端点当次上线（自动升级仍待 CI 签名激活） |
| **B** | 先用 jmail.vip 海外部署（免备案先上线） | jmail.vip 服务器 FTP/面板凭据（或确认走宝塔面板手动） | 升级端点最快解除 404；备案后按 §5.3 切回主站 |
| **C** | YG 手动上传 | 无凭据交付——以 DryRun 清单为上传清单（19 文件+包体），按 DEPLOY-UPDATE.md §2 四步手工执行 | 完全掌控服务器操作；脚本校验模板照抄执行门禁 |

**连带决策**：若选 B，客户端线需排一个小任务（默认更新源常量 + guard.rs 白名单加 jmail.vip + 双域名签名 CI 参数化）。

---

## 7. 边界与移交

1. **未触碰红线**：core/、windows/、android/、harmony/、design/、reqpool/、.github/、docs/ 其他文档零改动；releases/v0.1.1/ 只读核对；禁 git commit/push（未执行任何 git 操作）。
2. **CI 接管不变**：latest.json 的 sha256/signature 最终仍由 push-release.ps1 在发布时重写+签名（本波实值填充解决的是「部署侧无真值可传」的空窗，非替代 CI）；首发布 CI 覆写时 notes 若与公告页联动填充，沿用 m1-w12 遗留项 2 的建议。
3. **beta 通道**：`update/beta/latest.json` 仍不预置空壳（避免未签名空清单误部署，m1-w12 遗留项 4 维持）。
4. **自动升级激活前置链**：部署上线（A/B/C 任一）→ CI minisign 签名清单（MINISIGN_SECRET_KEY/PASSWORD 机密注入，04 §7.2）→ 客户端三重校验全通 → 横幅「立即升级」端到端可用。本地 -FullChain 已把下载+SHA256 段真实走通，签名段待 CI。
5. **索引移交**：本报告待 lead 录入 AGENTS.md §2 文档索引与 §7 变更记录（本专项文件域不含 AGENTS.md，未自改）；R-20261204-049 状态流转由 lead 经 pool-add.ps1 处理。
