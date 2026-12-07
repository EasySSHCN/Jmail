# 同仓三项目升级机制调研（供 Jmail D-08 自更新落地参考）

> 调研人：updater-research（GLM-5.3-Flash 只读调研）· 日期：2026-12-03
> 范围：EasyRDP / EasySSH / XDownload 三个同服务器部署项目的在线升级实现 + 部署脚本。
> 结论先行：三项目均已跑通「检查→下载→校验→替换→回滚」闭环；EasySSH/EasyRDP 走对称加密信封 + 清单 Ed25519 验签，XDownload 走明文清单 + SHA256+Ed25519。Jmail 按 04 §6 直接上非对称三重校验，直接复用三项目的替换/重试/日志/发布门禁成熟点。

## 1. 三项目升级机制对照表

| 维度 | EasyRDP（Rust/Tauri2） | EasySSH（Rust/Tauri2） | XDownload（Go 核心+Tauri 壳） |
|---|---|---|---|
| 检查触发 | 设置 autoUpdateCheck/updateFreq（settings.rs:23,288），Tauri 命令手动+启动自愈（lib.rs:1809-1822） | 启动 3s 一次 + 每 1h 自动（update_flow.rs:416-429）+ 设置中心手动 | 前端手动「立即检查」+ 设置 24h 自动开关（web/dist/index.html:226-228）；客户端缓存 10min（update.go:104-107） |
| 检查接口 | POST `https://easyrdp.cn/api/update/check.php`（updater.rs:43），请求/响应均 AES-256-GCM+HMAC 信封 | GET `https://easyssh.cn/api/update/check`（update_flow.rs:38），静态加密信封 + check.php 动态层 | GET `{base}/v1/update/check?channel=&os=windows&ver=`（update.go:112），明文 JSON |
| 清单格式 | latest.json 5 字段：latestVersion/file/notes/sha256/sig(Ed25519 b64)（updater.rs:15-16；实例 EasyRDP-site/api/update/latest.json:1） | manifest：latestVersion/releasedAt/notes[]/files[{file,encUrl,sha256,size,kind}]（update_flow.rs:89-101） | versions/latest.json：version/channel/full{url,sha256,size,signature(hex)}（XDownload/website/versions/latest.json:1-9；Delta/MinSupported 字段已定义 update.go:44-45） |
| 传输校验 | 下载加密包：HKDF 文件密钥解密 AES-CTR + HMAC（updater.rs:113-128,371+）+ 清单 Ed25519 规范串验签（updater.rs:321-335） | ESSHENC1 加密包 AES-256-CTR+HMAC 边下边校验 + 明文 SHA256 复核（updater.rs:371-434）+ 清单 Ed25519 强制验签（updater.rs:90-96,114-135） | 明文包：SHA-256 比对 + Ed25519（对「SHA256 摘要 hex 串」签名，update.go:255-285；公钥 ldflags 注入 update.go:26） |
| 版本比较 | cmp_version 逐段数值+字典序兜底，防降级严格 Greater（updater.rs:387；测试 1044-1050） | 同款 cmp_version + MIN_UPGRADE_VERSION=2.5.0 最低门槛（updater.rs:137-158；update_flow.rs:86-87） | compareVersion：v 前缀忽略/缺段补 0/非数字截断（update.go:327-370） |
| 替换策略 | 旧 exe→.bak → 新 exe 顶替（versioned 命名 EasyRDP-\<ver\>-portable.exe）→ 分离重启；跨卷走「同卷 .exe.new copy+rename 原子落位」→ 直接 copy 兜底（updater.rs:805-884） | 6×400ms rename 重试 → copy 兜底 → 延迟替换独立 .ps1（等旧进程≤30s+taskkill+move+启动+刷新快捷方式，全程写日志）（update_flow.rs:325-394,565-667） | 派生 `--apply-update` 独立进程 → taskkill /F /T 杀旧进程树 → rename→.old → copy 顶替 → 重启 → 5s 后删 .old（update.go:196-236） |
| 失败回滚 | 顶替失败 rename/copy 回滚到**原始路径**（OTA-LOOP 教训防僵尸名，updater.rs:808-811,906-912）；EBUSY 写 defer marker + 重启接力 self_heal（updater.rs:914-925；lib.rs:1809-1822） | rename 失败回滚 .bak→exe（update_flow.rs:372-375）；延迟脚本逐步写 update.log 可追因 | copy 失败回滚 .old→原名（update.go:225-226）；.old 5s 后删 |
| 更新通道 | 单通道（无 channel 字段） | 单通道 | channel=stable 查询参数 + Delta 预留（update.go:44,112） |
| UI 入口 | 事件 `update-progress{phase,percent,message}`（updater.rs:940-946）；设置项 autoUpdateCheck/updateFreq | 设置中心「🔄 检查更新」按钮（ui/js/updater.js:152-170）+ 顶部横幅两阶段「下载并校验→✅完成升级」（updater.js:172-199）+ 菜单 update.html（tooltip.js:35） | 设置「升级」分节（自动检查/自动下载/立即检查）+ 顶部横幅「立即升级」（web/dist/index.html:224-228；app.js:1323-1366） |
| 服务端 | check.php 动态信封 + updates-log 统计（EasyRDP-site/api/update/check.php:87-148） | 静态信封 + check.php 刷 ts 重签 + 下发 download_ticket（site/api/update/check.php:40-102） | Go API 读 releases/versions/latest.json，version==ver 短路（cmd/XDownload-api/main.go:60-77） |

## 2. 关键实现文件与核心代码摘录

### 2.1 EasySSH（最完整，首选借鉴）

- 客户端：`EasySSH/src-tauri/src/updater.rs`（437 行，协议/密钥/验签/下载解密）、`update_flow.rs`（667 行，检查/下载/替换/延迟兜底/快捷方式）、`update_guard.rs`、`bin/essh-sign.rs`（离线签名工具）
- 签名规范：`EasySSH/crates/easyssh-core/src/ota_sign.rs`

清单 Ed25519 规范串（ota_sign.rs:15-45）——签名对象是**协议版本行 + 固定顺序字段行**，签名工具与客户端逐字节一致：

```rust
pub const OTA_SIG_PROTOCOL: &str = "ESSH-UPDATE-MANIFEST-SIG-V1";
pub const OTA_SIG_FIELD: &str = "ed25519";
pub struct OtaManifestFields {
    pub latest_version: String, pub released_at: String,
    pub file: String, pub sha256: String, pub size: u64, pub enc_url: String,
}
pub fn canonical_message(&self) -> Vec<u8> {
    format!("{}\nlatestVersion={}\nreleasedAt={}\nfile={}\nsha256={}\nsize={}\nencUrl={}\n",
        OTA_SIG_PROTOCOL, self.latest_version, self.released_at,
        self.file, self.sha256.to_ascii_lowercase(), self.size, self.enc_url).into_bytes()
}
```

强制验签（updater.rs:90-96,114-135）：公钥编译期嵌入、指纹展示给用户、v5 起无签名/验签失败一律拒绝；双密钥轮换 masterPrevBase64（updater.rs:171-200，exe 同目录 update-keys.json 优先、构建期嵌入兜底）。

替换主链（update_flow.rs:325-394）：rename 重试 6×400ms → copy 兜底 → 失败回滚旧版并转延迟替换；v5.0.11 延迟脚本（update_flow.rs:565-667）用独立 .ps1 `-File` 执行（免引号转义、不弹 GUI 错误框），等旧进程≤30s → taskkill → move → `Start-Process --upgraded <ver>` → 刷新桌面/快速启动栏 .lnk，每步写 update.log（环形 200KB，update_flow.rs:179-200）。

自动检查节奏（update_flow.rs:416-429）：启动 3s 首检 + 每 3600s 循环；弱网下载超时放宽 1200s、连接 30s（updater.rs:325-330），进度每 256KB 上报一次（updater.rs:354-360）。

### 2.2 EasyRDP（替换细节最扎实）

- 客户端：`EasyRDP/easyrdp-client/src-tauri/src/updater.rs`（1096 行）、`lib.rs`、`settings.rs`
- 服务端：`EasyRDP/EasyRDP-site/api/update/check.php`（170 行）+ `latest.json` + `keys.php`

清单验签规范串为紧凑 JSON（updater.rs:310-335），教训 R-20261117-008：**字段顺序错乱导致验签必败**，故固定 latestVersion→file→notes→sha256 顺序并加回归测试（updater.rs:349-357）。

跨卷落位 + 防僵尸名（updater.rs:856-884,906-912）：

```rust
let mut placed = std::fs::rename(&out, &exe).is_ok();          // 同卷原子
if !placed {                                                    // 跨卷：同卷临时名 copy+rename
    let tmp = exe.with_extension("exe.new");
    for i in 0..6 {
        if std::fs::copy(&out, &tmp).is_ok()
            && std::fs::rename(&tmp, &exe).is_ok() { placed = true; let _ = std::fs::remove_file(&out); break; }
        let _ = std::fs::remove_file(&tmp);
        std::thread::sleep(std::time::Duration::from_millis(400));
    }
}
// 顶替失败回滚到 original_exe（而非新版本文件名），避免「名新实旧」僵尸名 OTA 无限循环
```

文件名白名单防路径穿越（updater.rs:776-784）：必须 .exe 结尾、禁 `/\\..`。启动自愈（lib.rs:1809-1822）：读 defer marker → 完成顶替 → 拉起新版 → 清理 updates/ 残留。

服务端动态层（check.php）：请求信封校验（ts±15min，check.php:23,76）→ 读发布流程生成的 latest.json → 响应再加密（check.php:150-170）；轻量统计写 **webroot 外** easyrdp-data/stats/updates-log.json，IP 哈希脱敏（check.php:114-148）。

### 2.3 XDownload（清单契约与发布门禁最贴近 Jmail）

- 客户端：`XDownload/XDownload/internal/update/update.go`（372 行）、RPC hook `internal/rpc/rpc.go:648-653`
- 服务端：`XDownload/XDownload/cmd/XDownload-api/main.go`
- 前端：`XDownload/XDownload/web/dist/index.html` + `app.js`
- 发布：`XDownload/XDownload/scripts/{release.ps1,regen-ota.ps1,deploy-website.ps1,verify-site-release.ps1,build.ps1}`

明文清单 + 双校验（update.go:255-285）：SHA-256 比对 + Ed25519 验「SHA256 摘要 hex 串」；开发构建无公钥则跳过验签（update.go:270-272）。语义版本比较（update.go:327-370，R-20261129-006：修复 `1.1.10 < 1.1.9` 字符串序误判）。

两个可移植的健壮性修复：
- notes 宽容解析（update.go:40-61，R-20261128-017）：服务器历史 notes 从字符串 URL 变对象，旧客户端强类型解码失败 → **整份清单解析失败静默"无更新"**；改 `json.RawMessage` 宽容取文本。
- 缓存命中返回完整清单（update.go:86-89，CACHEFIX-20261129）：此前缓存分支返回 (nil,true) → RPC 层 nil panic，首检成功后 10 分钟内二次检查必崩。

发布九节点流水线（release.ps1:3-22）：凭据预检→冒烟→资产定稿（8 件套白名单+SHA256SUMS+Ed25519 签名）→OTA 清单→官网门禁（本地/线上）→GitHub/Gitee→回写；`xd-tools.exe sign`（release.ps1:108）生成签名，写 latest.json 后三处同步（release.ps1:124-134）；网关清单原子替换（regen-ota.ps1:57-60：`cp -a latest.json latest.json.bak-<ts>; mv /tmp/… latest.json; chmod 644`）；线上门禁实测 latest.json version/sha/size 三线一致（verify-site-release.ps1:108-114）。

## 3. 服务器部署约定提炼（Jmail 同服务器可直接复用）

三项目与 jmail.cn 同一台（或同批）服务器，webroot 均为宝塔布局 `/www/wwwroot/<域名>/`，nginx + PHP-FPM（EasySSH/EasyRDP）或 systemd Go API（XDownload 网关）：

| 项目 | 服务器/路径 | 更新文件落点 | 发布动作 |
|---|---|---|---|
| EasySSH | root@la.trae.show:4685 → `/www/wwwroot/easyssh.cn`（deploy-easyssh-dl-url.sh:7-9） | `api/update/check`（静态加密信封，sync.js 用 tools/update-keys.json 密封）+ `api/update/check.php`（动态层）；Ed25519 私钥 `/opt/dsh/home/secrets/update-sign-private.key`（updater.rs:93-95） | 先 `cp -a` 备份 → scp → `chown www:www`+`chmod 644` → `php -l`（deploy-easyssh-dl-url.sh:12-15）；rsync 每 5 分钟 la→sv 热备（官网更新历史记录.md:557） |
| EasyRDP | root@198.2.231.95 → `/www/wwwroot/easyrdp.cn`（deploy-easyrdp-download-hide.sh:7-8） | `api/update/{check.php, latest.json, keys.php}`（keys.php 带 `<?php exit(0);` 退出守卫，check.php:41-51）；统计写 webroot 外 `/…/easyrdp-data/stats/` | 同上备份→scp→chown→php -l 模式（deploy-easyrdp-download-hide.sh:11-14） |
| XDownload | 官网 deploy-website.ps1（deploy-website.ps1:2-31）+ 网关 systemd xdownload-api | 官网 `versions/latest.json` + `downloads/`；网关 `releases/versions/latest.json` + `releases/<ver>/`（regen-ota.ps1:4,50-57） | 版本一致性门禁（远端 `cat latest.json` ≠ 本次版本即中止，deploy-website.ps1:50-53）→ 备份 → scp → chown/chmod → 线上门禁（verify-site-release.ps1:108-114） |
| 共用 | 三项目发布脚本共用同一把 SSH 部署私钥 `P:\Program Files (x86)\EasySSH\keys\id_ed25519_easyssh`（deploy-easyssh-dl-url.sh:5；deploy-website.ps1:10） | — | 通用模式：**备份 → 上传 → 属主/权限 → 语法校验 → 门禁实测** |

Jmail 落点建议：`/www/wwwroot/jmail.cn/update/latest.json` + `update/<ver>/Jmail-<ver>.exe`（对齐 09-website-ops.md:94-110 的双通道 stable/beta）；发布脚本沿用同一 SSH 私钥与备份→上传→chown→校验模式。

## 4. Jmail updater 推荐实现方案（对齐 04-windows.md D-08）

**契约不动**：清单 `GET https://jmail.cn/update/latest.json`（version+sha256+minisign signature+min_version+pub_date），校验链 Ed25519→SHA256→WinVerifyTrust，rename-swap `jmail.old.exe`（04-windows.md:12,262-296）。三项目教训证明 04 的非对称选型优于 EasySSH/EasyRDP 的对称信封（EasySSH 自己已在 UPGRADE-PLAN.md:80-83 承认"单一 HMAC 无法抵抗服务端沦陷"并计划迁 Ed25519——Jmail 直接到位）。

### 4.1 客户端模块清单（windows/src-tauri/src/）

| 模块 | 职责 | 借鉴来源 |
|---|---|---|
| `updater/mod.rs` | check_update：GET 清单 → compare_version（严格 Greater 才提示）→ min_version 阻断 → 结果缓存（命中时**返回完整清单对象**） | EasySSH update_flow.rs:45-132 + XDownload update.go:104-143（CACHEFIX） |
| `updater/verify.rs` | 三重校验：minisign Ed25519（公钥+指纹编译期嵌入，**规范串 = 协议版本行+固定字段顺序**，无签名即拒绝）→ SHA-256 → WinVerifyTrust（EV 到位前 Authenticode 校验编译开关降级并打日志） | EasySSH ota_sign.rs:33-45 + updater.rs:90-135；EasyRDP updater.rs:310-357（字段顺序回归测试） |
| `updater/download.rs` | reqwest+rustls 流式下载，Range 断点续传（.part 文件），指数退避重试 3 次，连接 30s/总超时 1200s，进度每 256KB emit `update-progress` | EasySSH updater.rs:310-369 + XDownload 自家分段引擎思路；超时参数 EasySSH updater.rs:325-330 |
| `updater/swap.rs` | rename-swap：旧 exe→jmail.old.exe（6×400ms 重试）→ 新 exe 顶替（同卷 rename；跨卷同卷临时名 copy+rename 原子落位）→ 分离重启（wait-then-start .cmd 或延迟 .ps1 兜底）→ 失败回滚**原始路径** | EasySSH update_flow.rs:325-394,565-667 + EasyRDP updater.rs:856-912（防僵尸名） |
| `updater/log.rs` | cfgDir/update.log 环形 200KB：CHECK_OK/DOWNLOAD_OK/VERIFY_FAILED/COMPLETE_OK/BAK_RENAME_RETRY 全节点 | EasySSH update_flow.rs:179-200 |
| `updater/guard.rs` | 文件名/URL 白名单防穿越；启动自愈（defer marker 兜底顶替）；`--upgraded <ver>` 启动参数回执 | EasyRDP updater.rs:776-784,914-925 + lib.rs:1809-1822 |
| `menu`/设置页 | 菜单「检查新版本…」；设置：自动检查开关+频率（每 24h/仅手动）、更新通道 stable/beta、公钥指纹展示 | XDownload web/dist/index.html:224-228 + EasySSH updater.js:152-199 + updater.rs:90-92 |

### 4.2 契约细节建议

- 清单字段固定且**一次性定型**：客户端用宽容解析（enum/Option+RawMessage 思路），防止服务器历史形状变更导致旧客户端静默"无更新"（XDownload R-20261128-017 实证）。
- 版本比较函数三规则（XDownload update.go:327-370）：v 前缀忽略、缺段补 0、非数字段截断——Jmail `0.1.0`→`0.1.10` 场景必需；配套防降级单元测试（EasyRDP updater.rs:1044-1050 模式）。
- 双通道：stable=`update/latest.json`，beta=`update/beta/latest.json`，同格式同签名密钥（09-website-ops.md:79-80,240）；channel 作为查询参数仅影响取哪个静态文件，客户端默认 stable。
- UI 状态机两阶段：「下载并校验」→「✅ 完成升级」，失败事件独立类型（failed≠warning）确保按钮复位可重试（EasySSH updater.js:172-199 + R-20261115-004 教训）。

### 4.3 发布侧（website/scripts）

- CI 第 5 步 minisign 签清单：sha256 → 更新 latest.json → minisign -S（04-windows.md:328-330）；规范串与客户端 verify.rs 共用一个 crate（EasySSH ota_sign.rs「客户端与离线签名工具共用同一实现」模式）。
- 上传动作照搬 deploy-website.ps1：版本一致性门禁（远端 latest.json ≠ 本次版本即中止）→ 备份 → scp → `chown www:www`+`chmod 644` → 线上门禁 curl 实测 version/sha256/size 三线一致。
- 清单与包同目录、同事务上传：先包后清单（清单是切换开关）；原子替换 latest.json（regen-ota.ps1:57-60 的 `cp -a bak + mv` 模式）。

## 5. 风险与注意

1. **服务器路径权限**：webroot 文件属主必须 www:www/644，否则 PHP/静态读失败；密钥文件放 webroot 外（EasySSH `/www/wwwroot/data/update-keys.json` 0600，check.php:51-54）且 Jmail 私钥一律离线（D-20，04:328-329）。
2. **清单时效陷阱**：EasySSH 静态信封 ts 烤死导致客户端"响应过期"全军覆没，服务端被迫加动态刷新层（check.php:15-19,40-85）。Jmail 静态清单**不要做硬时效字段**；pub_date 仅展示用。
3. **清单缓存**：客户端缓存命中必须返回完整清单（nil panic 教训）；服务端 Cache-Control 建议 max-age=60（XDownload main.go:67）而非常量 no-store 折腾 CDN；注意 CDN/对象存储回源 TTL。
4. **弱网重试**：总超时放宽（EasySSH 1200s）+ 断点续传 + 失败独立事件复位状态机；下载目录与安装目录**可能跨卷**，落位必须走 EasyRDP 的跨卷原子策略。
5. **杀软/占用锁定**：rename 6×400ms 重试 → copy 兜底 → 延迟替换脚本（等待杀软扫描完成），全程逐步日志（EasySSH v5.0.8/v5.0.11 三连实战教训，update_flow.rs:346-349,382-385）。
6. **防降级与僵尸名**：替换前、安装前双重 cmp_version 复查；回滚必须回**原始文件路径**（EasyRDP OTA-LOOP HOTFIX，updater.rs:808-811）；Jmail rename-swap 单文件形态无版本化命名分叉，比 EasySSH 更简单，jmail.old.exe 即回滚点 + 设置页手动回滚入口（04:295）。
7. **Authenticode 缺位期**：Jmail v0.1.0 未签名（EV 待手工清单 B5）；三重校验中第③重需 feature-flag 降级（仅 Ed25519+SHA256）并在 EV 到位后强制开启，避免更新成功率门禁（04:385 更新成功率 ≥99%）被自家校验卡死。
8. **notes 字段形状**：多语言更新说明建议结构化（`{zh,en}` 或 notes[]），但客户端必须宽容解析字符串/对象双形态。
9. **禁 cookie/指纹**：检查请求仅 GET、无设备标识（01 P1，04:267）——EasySSH 的 download_ticket 归因机制属营销增强，Jmail v1 不引入，保持零标识红线。
