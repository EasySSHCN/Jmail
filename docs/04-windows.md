# Jmail（捷妹儿）Windows 单文件绿色版技术方案（04）

> 版本 v0.1 · 2026-12-03 · 执行档（GLM-5.3-Flash）· 上游输入：brief.md、01-产品方案.md、02-技术架构.md（选型权威）、03-foxmail-rea-analysis.md
> 权威服从：02 §9.1 Windows 端约束 = D-05～D-08、D-16、D-19；本文仅做落地细化，冲突时以 02 为准（差异见 §12）。

## 0. 结论先行

1. **壳选型确认 = Tauri2 + WebView2（D-05）**：单 exe 裸产物即绿色；Rust 核心 `jmail-api` 以 staticlib 形式**同进程直链**进主程序（Windows 无需 cdylib），零 FFI。
2. **产物目标**：`target/release/Jmail.exe` ≤25MB（前端 dist + 图标全内嵌资源，`bundle.targets=["none"]`，不产 NSIS/MSI）。
3. **数据目录（D-07）**：`exe 同级 data\` 优先（`portable.flag` / `data\jmail.db` / 可移动盘自动判定）；便携模式**零注册表、零 AppData**，WebView2 用户数据目录强制 `data\webview2\`。
4. **WebView2（D-06）**：启动早期自检 → 失败弹原生 `MessageBoxW` 三选一 → 在线 Bootstrapper / 离线 Fixed Version（`runtime\` + `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER`）/ 企业说明页 jmail.cn/webview2。
5. **自更新（D-08）**：清单 `https://jmail.cn/update/latest.json`（version + sha256 + Ed25519 minisign 签名 + min_version）；校验链 = Ed25519 → SHA256 → `WinVerifyTrust` Authenticode；替换用 **rename-swap**（`jmail.old.exe` 留存回滚）。
6. **代码签名（D-20）**：EV 证书（SmartScreen 信誉即时建立），私钥按 CA/B 论坛新规入 HSM/云签名服务；CI 经托管机密签名，RFC 3161 时间戳。
7. **崩溃上报（D-19）**：自建接收端 jmail.cn/crash，minidump 生成于本地 `data\crash\`，**opt-in 默认关**，上传经用户确认；禁国内第三方 SDK。
8. **SmartScreen/杀软**：EV 签名 + 时间戳 + 官网直下 + SHA256 公示；更新写 `data\update\` 再 rename-swap（不原地覆写自身）降低误报；预留微软误报门户与国产杀软白名单提交通道。
9. **里程碑**：Windows 线在 M0（3 周）完成 4 项 POC，M1（12 周）按 W1–W12 拆分推进；验收门禁 = 01 §2.2 M1 硬指标 + 本文 §10.3 专项补充项。
10. **不推翻架构**：本文与 02 无选型级冲突；4 处实现级澄清（updater 插件边界、webviewInstallMode=skip、mailto 关联禁用、前端栈确认）记录于 §12。

---

## 1. 选型确认（对照 02 决策索引）

| D-ID | 决策 | 本文确认与细化落点 |
|---|---|---|
| D-05 | Tauri2 + WebView2；TS + React + Vite + TanStack Virtual；sandbox iframe + Rust 图片代理 | §2.3 工程结构、§3 配置、§3.3 自定义协议 `jmail-mail://` 与 `jmail-img://` |
| D-06 | WebView2 缺失三级引导 | §5 检测 API、三选一弹窗、Fixed Version 旁路细节 |
| D-07 | 便携数据策略：`--data-dir` > `JmailData` env > exe 旁 `data\` > 可移动盘自动 > `%APPDATA%\Jmail` | §4 判定顺序代码化 + 零残留保证清单 |
| D-08 | 自更新三重校验（Ed25519 minisign + SHA256 + Authenticode）+ rename-swap + 上一版回滚 | §6 清单格式、校验时序、回滚与失败延迟 |
| D-15 | Win 便携模式凭据 = 主密码 Argon2id → XChaCha20-Poly1305（`secrets.enc`） | §4.3 便携首启三选一交互约束 |
| D-16 | rustls 强校验硬下线，不可远程关闭 | 客户端侧无任何校验开关代码路径（CI 断言，§10.3） |
| D-19 | 崩溃统计 opt-in 默认关、自建接收端、地址脱敏、禁第三方 SDK | §8 crashpad 式 minidump 方案与隐私约束 |
| D-20 | EV 代码签名 + 时间戳 + 签名密钥离线 | §7 证书申请、云签名/HSM、CI 流程 |

---

## 2. 产物与目录/模块结构

### 2.1 单 exe 产物结构

```
Jmail.exe                          # 唯一分发物，≤25MB，x64，UTF-8 manifest + dpiAware
├─ PE 资源（tauri build 内嵌）
│  ├─ 前端 dist（React 构建产物，作为 tauri://localhost 资源）
│  ├─ icons/jmail.ico              # 多尺寸 16/24/32/48/64/128/256
│  ├─ VERSIONINFO                  # 主体名与签名证书 Subject 一致（防误报，§9）
│  └─ MANIFEST（请求执行级别 asInvoker；长路径感知；Win10/11 兼容声明 GUID）
└─ 静态链接段
   ├─ jmail_core（jmail-api 门面 staticlib：SQLite+FTS5+rustls+tokio 全内嵌）
   ├─ tauri/tauri-runtime-wry、tauri-plugin-dialog、tauri-plugin-shell
   └─ minidump 写入器（崩溃捕获，§8）
```

- 关键点：**Windows 目标 `jmail-core` 以 `crate-type=["staticlib"]` 链入主程序**（Android/鸿蒙才用 cdylib/NAPI），符合 D-01"共享核心 + 三端各自 UI"且省去 DLL 分发。
- 全量依赖静态链（rusqlite bundled（+ SQLCipher feature，D-04a 全库加密）、zstd、argon2、chacha20poly1305（blobs 逐文件 AEAD 原语）、ring（rustls 加密后端 provider，02 §9.2 ADR v0.1h）、rpgp），**无任何运行时 DLL**；MSVC CRT 以 `/MT` 静态化（避坑 03⑦-2 CRT 混杂）。

### 2.2 运行时数据目录（exe 同级）

```
Jmail.exe
data\                          # 数据根（判定见 §4；不可写时回退 %APPDATA%）
├─ portable.flag               # 便携显式标记（空文件，首次判定后落盘）
├─ jmail.db / jmail.db-wal / -shm
├─ blobs\<account>\<aa>\<bb>\<sha256>.zst   # raw MIME 内容寻址（02 §5.1）
├─ secrets.enc                 # 便携模式主密码加密凭据（D-15）
├─ webview2\                   # WebView2 User Data Folder（强制重定向，零 %LOCALAPPDATA%）
├─ logs\                       # 子系统分文件日志（imap/smtp/sync/ui/crash，脱敏，D-19）
├─ update\                     # jmail.new.exe 下载与校验暂存（§6）
├─ crash\                      # 待上报 .dmp（用户可导出诊断包）
└─ runtime\                    # 可选：离线 Fixed Version 解压处（§5.3，官网包提供）
jmail.old.exe                  # 仅更新窗口期存在，重启成功后删除（§6.2）
```

### 2.3 仓库工程结构（Windows 线相关）

```
apps/win/                      # Tauri2 壳工程
├─ src-tauri/
│  ├─ Cargo.toml               # jmail-win-bin；依赖 jmail-api(staticlib 特性)
│  ├─ tauri.conf.json          # §3.1
│  ├─ capabilities/default.json# §3.2 最小权限
│  └─ src/
│     ├─ main.rs               # 数据目录判定 → WebView2 检测 → Builder
│     ├─ portable.rs           # D-07 判定逻辑（§4）
│     ├─ webview2_boot.rs      # D-06 引导（§5）
│     ├─ updater.rs            # D-08 下载/校验/rename-swap（§6）
│     ├─ crash.rs              # D-19 minidump（§8）
│     └─ protocols.rs          # jmail-mail:// 与 jmail-img://（§3.3）
├─ src/                        # React 19 + Vite + TanStack Virtual（02 §2.2）
└─ dist/                       # 构建产物，被 tauri 内嵌
crates/                        # jmail-api / jmail-core 各分层 crate（02 §1.1，不在本文展开）
scripts/ci/                    # build → sign → verify → publish 流水线（§7.2）
```

---

## 3. tauri.conf.json 关键配置

### 3.1 配置示例（含逐项决策理由）

```jsonc
{
  "$schema": "https://schema.tauri.app/config/2",
  "productName": "Jmail",
  "version": "1.0.0",
  "identifier": "cn.jmail.app",
  "build": {
    "beforeBuildCommand": "pnpm --filter win-ui build",
    "frontendDist": "../src/dist"
  },
  "app": {
    "windows": [{
      "title": "Jmail 捷妹儿",
      "width": 1280, "height": 800, "minWidth": 940, "minHeight": 600,
      // data_directory 不在此静态声明：main.rs 便携判定后以 API 传入（§4.1）
      "dragDropEnabled": true,       // 附件拖放（01 §3 撰写）
      "center": true
    }],
    "security": {
      // 应用壳 CSP：只允许自身资源；邮件正文走 jmail-mail: frame（其内另有更严 CSP，§3.3）
      "csp": "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' jmail-img: data: blob:; frame-src jmail-mail:; connect-src ipc: http://ipc.localhost",
      "dangerousRemoteDomainIpcAccess": [],   // 禁远程域 IPC（02 §2.2：禁远程域、禁 allowlist 通配）
      "assetProtocol": { "enable": false, "scope": [] }
    },
    "trayIcon": { "id": "main", "iconPath": "icons/tray.ico", "toolTip": "Jmail" }  // 托盘常驻（01 §2.1 后台收信）
  },
  "bundle": {
    "active": true,
    "targets": ["none"],             // 绿色版核心配置：不产 NSIS/MSI，取 target/release 单 exe
    "icon": ["icons/jmail.ico"],
    "windows": {
      "webviewInstallMode": { "type": "skip" },  // 关闭 Tauri 内置引导，由 D-06 自研三级引导接管（§12 澄清 b）
      "digestAlgorithm": "sha256",
      "timestampUrl": "http://timestamp.digicert.com",
      "nsis": null, "wix": null
    }
  },
  "plugins": {}                      // updater 插件不启用前端 API，校验链自研（§6 / §12 澄清 a）
}
```

### 3.2 最小权限 capability（capabilities/default.json）

```jsonc
{
  "identifier": "default",
  "windows": ["main"],
  "permissions": [
    "core:default",            // 事件与窗口基础
    "core:window:allow-minimize", "core:window:allow-maximize",
    "core:window:allow-set-title", "core:window:allow-close",
    "dialog:default",          // 文件选择（备份导入/附件）
    { "identifier": "shell:allow-open", "allow": [{ "url": "https://**" }] }
                              // 仅 open（系统浏览器打开链接，UI 确认后调用）；scope 限定 https:，禁止 file:/shell:
  ]
}
```

- 明确**不授予**：`fs` 全量、`http`（前端直连网络——一切出站走 Rust 核心，满足 P1 本地优先审计）、`shell:execute`。

### 3.3 邮件正文自定义协议（D-05 落地）

```rust
// protocols.rs：jmail-mail://<uuid> 返回 ammonia 净化后的 HTML，带响应头级 CSP
register_uri_scheme_protocol("jmail-mail", move |_app, request| {
    let uuid = request.uri().host().unwrap_or_default();
    let html = jmail_api::render_safe_html(uuid)?;      // ammonia 净化 + 相对化链接
    ResponseBuilder::new()
        .header("Content-Type", "text/html; charset=utf-8")
        .header("Content-Security-Policy",
            "default-src 'none'; img-src jmail-img: data:; style-src 'unsafe-inline'")
        .header("X-Frame-Options", "DENY")
        .body(html)
});
// jmail-img://<sha256>：远程图片经 Rust 代理下载/缓存后供图（默认不加载，白名单自动）
// 前端 iframe 属性：<iframe sandbox="">（无 allow-scripts、无 allow-same-origin）（02 §2.2）
```

---

## 4. 绿色便携数据目录策略（D-07 细化）

### 4.1 数据根判定（main.rs 早期执行，先于 Builder 创建窗口）

```rust
pub fn resolve_data_dir() -> (PathBuf, bool) {   // 返回 (data_dir, portable)，便携态由分支显式标记，不做路径字符串推断
    // 1) 命令行显式：Jmail.exe --data-dir=D:\mail
    if let Some(d) = cli::arg("--data-dir") { return (d.into(), true); }
    // 2) 环境变量 JmailData
    if let Ok(d) = env::var("JmailData") { if !d.is_empty() { return (d.into(), true); } }
    let exe_dir = std::env::current_exe().unwrap().parent().unwrap().to_path_buf();
    // 3) exe 旁已有 data\（便携标记或已建库）→ 便携模式
    let data = exe_dir.join("data");
    if data.join("portable.flag").exists() || data.join("jmail.db").exists() {
        return (data, true);
    }
    // 4) exe 位于可移动盘（GetDriveTypeW == DRIVE_REMOVABLE）→ 自动便携并落 portable.flag
    if win::drive_type_w(&exe_dir) == win::DRIVE_REMOVABLE {
        fs::create_dir_all(&data).ok();
        File::create(data.join("portable.flag")).ok();
        return (data, true);
    }
    // 5) 回退 %APPDATA%\Jmail（非便携；设置页可"迁移为便携"导出）
    let appdata = dirs::data_dir().unwrap_or_else(|| exe_dir.join("data")).join("Jmail");
    (appdata, false)
}
// 之后：WebviewWindowBuilder::data_directory(data_dir.join("webview2")) 强制重定向
```

### 4.2 零注册表 / 零 AppData 保证清单（便携模式）

| # | 保证项 | 实现 |
|---|---|---|
| 1 | 不写 HKCU/HKLM | 全程无 registry 调用；**便携模式禁用 mailto: 协议关联**（注册关联必须写注册表；设置页显示"便携模式下不可用"提示，§12 澄清 c） |
| 2 | WebView2 不写 %LOCALAPPDATA% | `data_directory()` 强制指向 `data\webview2\`（Tauri2 支持逐窗口指定）；CI 用 Procmon 抽查 |
| 3 | 单实例锁不占注册表 | 锁文件 `data\jmail.lock`（退出即删）；`plugin-single-instance` 的命名内核对象非注册表项，允许 |
| 4 | 日志/缓存/更新暂存全部收敛 | §2.2 目录树；无 Temp 散落（崩溃 dmp 也在 `data\crash\`） |
| 5 | 相对路径可迁移 | DB 内不存绝对路径；`blobs` 引用相对 data 根；换盘/换机整目录复制即迁移 |
| 6 | 验收度量 | Regshot 前/后 diff 注册表写入 = 0；AppData 目录 diff = 0（01 M1 硬指标） |

### 4.3 便携模式行为约束

- 可移动盘自动便携时：首启弹窗告知"检测到可移动磁盘，将以便携模式运行（数据存于 exe 旁 data\）"，用户可改存 `%APPDATA%`。
- 便携模式凭据走**主密码**（D-15：DPAPI 绑定本机用户，U 盘换机不可解密）：首启三选一——①设置主密码 ②不保存凭据（每次输入）③切回安装模式（数据迁移到 %APPDATA% 后用 DPAPI）。
- 退出流程：停 IDLE → flush WAL checkpoint → 删 `.lock` → 托盘退出才真正退出（防 U 盘拔出丢数据：写路径全部先 WAL）。

---

## 5. WebView2 检测与引导安装（D-06 细化）

### 5.1 启动早期自检（任何 UI 创建之前）

```rust
// Tauri 封装：tauri::webview_version() -> Result<String, Error>
// 底层 = WebView2GetAvailableCoreWebView2BrowserVersionString（不创建环境即可探测）
fn detect() -> Option<String> { tauri::webview_version().ok() }
```

- 探测顺序：① 显式环境变量 `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER`（用户自设）→ ② exe 旁 `runtime\` 存在则设为 Fixed Version 根（离线/U 盘场景）→ ③ 系统 Evergreen（注册表/目录探测由 WebView2 loader 完成）。
- 命中 `runtime\` 时：`env::set_var("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER", runtime_dir)` 后再创建 webview。

### 5.2 缺失时引导（原生 MessageBoxW，不依赖 WebView）

```
[检测到缺少 WebView2 运行时]
① 在线安装（推荐）  —— 下载 Evergreen Bootstrapper（go.microsoft.com/fwlink/p/?LinkId=2124703，约 2MB）
                       静默安装 /silent /install（per-user 免管理员），完成自动重启 Jmail
② 打开官网离线指引   —— 系统浏览器打开 https://jmail.cn/webview2（MSI/离线包 + LTSC 组策略说明）
③ 退出
```

- 下载走 PowerShell `Invoke-WebRequest` 或 WinHTTP（壳进程此时无 webview）；安装完成探测到版本后 `Command::new(current_exe).spawn()` 重启自身。
- 备选提示文案附 `winget install Microsoft.EdgeWebView2Runtime`。
- 检测结果与所选分支写 `data\logs\webview2.log`（若 data 可写；不可写则跳过日志，不阻断）。

### 5.3 离线 Fixed Version（官网"离线包"路线）

- Fixed Version 运行时（约 180–300MB，随版本）**不内嵌** exe（体积红线），官网单独提供 `jmail-runtime.zip`：解压到 exe 旁 `runtime\` 即被 §5.1 ② 自动识别。
- 官网下载页按 WebView2 版本 → Jmail 版本兼容矩阵给出对应运行时版本（Tauri/wry 对运行时版本有最低要求，发布说明固化）。

---

## 6. 更新 API 与签名校验（D-08 细化）

### 6.1 清单格式（02 §2.5 权威格式，服务端静态文件）

```jsonc
// GET https://jmail.cn/update/latest.json（仅 GET，无设备标识、无 cookie —— 01 P1）
{
  "version": "1.1.0",
  "pub_date": "2027-01-20T08:00:00Z",
  "notes": "修复 IMAP IDLE 断线重连；新增繁中界面",
  "min_version": "1.0.0",            // 低于此版本必须强更（安全修复兜底）
  "url": "https://jmail.cn/update/1.1.0/Jmail-1.1.0.exe",
  "sha256": "<更新包 SHA-256，小写 hex>",
  "signature": "<minisign Ed25519 对 [url+sha256+version+pub_date] 规范化串的签名>"
}
```

### 6.2 客户端校验与替换时序（updater.rs）

```
检查（默认启动后 30s + 每 6h；可关静默；内网模式"仅检查不下载"）
1. GET latest.json（reqwest + rustls，走系统代理；无任何设备指纹头）
2. version 比较当前；< min_version → 强制提示不可跳过
3. 下载到 data\update\jmail.new.exe（断点续传；失败重试 ≤3，指数退避）
4. 校验① minisign Ed25519（公钥编译进 exe；私钥离线保管，D-20）
5. 校验② SHA-256 与清单比对（防 CDN 篡改）
6. 校验③ WinVerifyTrust 校验新 exe Authenticode：签名有效 + 主体 = 我方 EV 主体 + 时间戳在有效链
   （借鉴 03① Foxmail 自校验 wintrust 导入；任何一步失败 → 删除暂存 + 记日志 + 通知）
7. rename-swap：RenameFile(Jmail.exe → jmail.old.exe)（Windows 允许重命名运行中文件）
   → MoveFile(jmail.new.exe → Jmail.exe) → 弹"重启更新"或下次启动生效
8. 新版首启校验自身签名通过后删除 jmail.old.exe；
   删除失败（占用）→ MoveFileEx(MOVE_DELAY_UNTIL_REBOOT) 延迟删除
9. 失败回滚：新 exe 启动即崩（连续 3 次异常退出）→ 自动用 jmail.old.exe 还原 + 通知
设置页提供"回滚到上一版"手动入口（D-08）。
```

### 6.3 服务端要求

- jmail.cn 静态对象存储 + CDN（HTTPS 强制）；清单与更新包同源发布；发布流水线自动生成 sha256 与 minisign 签名（§7.2 CI）。
- 官网下载页公示每个版本的 SHA-256 与证书指纹（01 §5 风险"下载站假冒"对策）。

---

## 7. 代码签名证书申请与 CI 签名流程（D-20 细化）

### 7.1 证书选型

| 项 | 决策 |
|---|---|
| 类型 | **EV 代码签名证书**（OV 仅作后备）：EV 使 SmartScreen 信誉即时建立，OV 需数月下载量积累（01 §5 合规风险已列高概率项） |
| 主体 | 公司/个体工商户全称，与 PE VERSIONINFO `CompanyName`、官网 ICP 主体**三者一致** |
| 私钥托管 | 遵循 CA/B Forum（2023-06 起）代码签名私钥必须 HSM：首选**云签名服务**（DigiCert KeyLocker / SSL.com eSigner / Azure Trusted Signing 国内可用性择优），备选本地签名机 + USB 令牌（FIPS 140-2 Level 2+，如 YubiKey FIPS / SafeNet eToken） |
| 时间戳 | RFC 3161（DigiCert/GlobalSign TSA），双时间戳冗余；证书过期后签名仍被信任 |
| 周期与预算 | 申请 1–2 周（含主体资质核验）；约 ¥6k–1 万/年（02 §8）；**M1 中段（约 W7）启动申请**，留 M1.5 前缓冲 |

### 7.2 CI 签名流水线（scripts/ci/release.yml）

```
触发：tag v* 推送（受保护分支，仅 maintainer）
1. cargo build --release --target x86_64-pc-windows-msvc   # 产物 Jmail.exe
2. 元数据注入：tauri.conf version 同步 VERSIONINFO（CI 断言二者一致）
3. 签名（托管机密调用云签名服务，私钥不出 HSM）：
   signtool sign /fd SHA256 /td SHA256 /tr http://timestamp.digicert.com ^
     /dlib AzureTrustedSigning.dll /dip <account> /dsc <cert-profile> Jmail.exe
   # KeyLocker 等价：smctl sign --keypair-alias jmail-ev --input Jmail.exe
4. 验签自检：signtool verify /pa /v Jmail.exe（CI 必须绿）
5. minisign 签清单：计算 sha256 → 更新 latest.json → minisign -S -k <离线私钥经一次性解封>
   （清单签名密钥独立于 Authenticode，双密钥离线保管；CI 仅持有云签名凭据）
6. 产出物：Jmail.exe、latest.json → 上传对象存储 → 官网下载页自动刷新 SHA256 公示
7. 冒烟：全新 Win10 21H2 / Win11 虚机：启动 → 检测签名 → 模拟更新 → 回滚演练
```

- 纪律：签名动作**只在 CI**，本地构建不签名（防内部分叉版本流出）；任何重签需 ADR 记录原因（频繁重签伤杀软信誉，§9）。

---

## 8. 崩溃上报（D-19 细化）

| 项 | 方案 |
|---|---|
| 捕获层 | Rust 侧 `crash-handler` + `minidump-writer` 挂 SEH 矢量异常处理器 → 写 `data\crash\<ts>.dmp`；前端 JS 错误经 tauri command 汇总到 `data\crash\js-<ts>.json`；panic hook 记 Rust panic 栈到 `logs\crash.log` |
| 符号化 | CI 构建产出 `.pdb` 上传**私有符号服务**（jmail.cn 内网），服务端 `minidump-stackwalk` 离线解析；客户端永不上传符号 |
| 上报策略 | **opt-in 默认关**（D-19；PIPL §13）：首次崩溃弹窗"上传匿名崩溃报告帮助改进"（勾选"总是"记忆）；上传前展示 dmp 内字符串抽样摘要（用户知情） |
| 隐私红线 | dmp 含进程内存可能带邮件正文片段（WebView2 渲染进程）——因此：①opt-in 硬约束 ②上传走 jmail.cn/crash 自建端（无第三方）③报告绑定**随机匿名安装 ID**（可在设置重置），无设备指纹 ④日志地址脱敏（D-19）⑤设置页可"清除全部崩溃数据" |
| 禁用项 | 禁 Bugly/腾讯 TMF/友盟等国内第三方崩溃 SDK（D-19 + 03⑥ 对照：Foxmail 用 Bugly，Jmail 明确差异化） |
| 诊断包 | 设置页"导出诊断包"= zip(logs 脱敏 + 崩溃列表 + 版本信息)，用户主动提交客服，不经网络自动外发 |

---

## 9. SmartScreen 与杀软误报应对

### 9.1 SmartScreen

- 原理：基于下载量、签名信誉、文件年龄的云端信誉分；**EV 签名即时获得信誉**（微软官方口径，近年实际效果有波动 [需复核]），OV/无签名需累积期且新版每次重置。
- 落地动作：① EV 证书 + 双时间戳（§7）② 官网直下 HTTPS，下载 URL 稳定域名 jmail.cn（域名信誉也计入）③ 首个公测版发布前 2 周将样本提交 **Microsoft 安全智能误报门户**预审 ④ 主体名/公司名全生命周期不变 ⑤ 官网"安装说明"页演示 SmartScreen 弹窗处理路径（缓存期兜底 UX）。

### 9.2 国产杀软（360/腾讯管家/火绒/金山）

- 高发误报原因对照本方案：加壳/压缩（→**禁用 UPX**，Tauri 体积本可控）、原地覆写自身（→ rename-swap，新 exe 先落 `data\update\`）、无签名（→ EV）、写注册表驻留（→ 零注册表，行为天然干净）。
- 提交通道：360 开放平台白名单申请、腾讯电脑管家误报申诉、火绒空中吊唁（提交样本）——**M1.5 期间集中提交**（公测前 4 周），全版本同主体同签名路径积累信任。
- 行为纪律：更新器仅做"下载→校验→重命名→重启"，无进程注入、无驱动加载、无计划任务驻留（后台收信是应用内托盘常驻，非系统服务）；这些设计从源头压低误报面。

---

## 10. 里程碑与验收标准

### 10.1 Windows 线里程碑（嵌入 02 §8 总里程碑）

| 阶段 | 周 | Windows 线交付 |
|---|---|---|
| M0-W1 | 1 | Tauri2 骨架 + 便携判定 POC（Regshot 验证零残留）+ 单 exe ≤25MB 基线 |
| M0-W2 | 2 | WebView2 三级引导 POC（干净 LTSC 虚机实测）；更新 rename-swap POC（自签测试证书） |
| M0-W3 | 3 | CI 签名通路打通（测试证书）；冷启动 ≤1.5s 空库基线；启动 EV 证书主体资质办理 |
| M1-W1–2 | 2 | 壳完备：三栏窗口、托盘常驻、单实例、深浅主题、三语切换 |
| M1-W3–4 | 2 | data 目录与核心接入：jmail-api staticlib 直链、主密码三选一、secrets.enc |
| M1-W5–6 | 2 | 搜索/列表/阅读/撰写主流程 + `jmail-mail://` 净化管线 + 图片代理 |
| M1-W7–8 | 2 | 更新闭环联调（真证书）；**EV 证书提交申请**（周期缓冲） |
| M1-W9–10 | 2 | 崩溃上报 + 日志子系统 + 性能专项（冷启动 ≤2.5s/10 万封、搜索 P95 ≤100ms、60fps） |
| M1-W11 | 1 | 签名生效版构建；微软误报门户预审提交；杀软白名单提交 |
| M1-W12 | 1 | 全量验收（§10.2/10.3）+ 回滚演练 + 发布候选 RC |

### 10.2 验收门禁（引用 01 §2.2 M1 硬指标，全部 Go/No-Go）

单文件 ≤25MB；Regshot 注册表/AppData diff = 0；双击到首屏 ≤1.5s（空库）；10 万封冷启动 ≤2.5s；搜索 P95 ≤100ms；60fps 滚动；空闲内存 ≤250MB；IDLE 新邮件 ≤5s；1 万封首同步 ≤10 分钟；崩溃率 <0.5%；更新成功率 ≥99%；WAL + 自动备份下库损坏 0；data 明文口令扫描 = 0；TLS 校验无关闭开关；Authenticode 签名有效。

### 10.3 Windows 专项补充验收项（本文新增，不与上游冲突）

| # | 项 | 通过标准 |
|---|---|---|
| A1 | 便携零残留 | Regshot + Procmon 双工具：HKCU/HKLM 写入 0、%LOCALAPPDATA%\Microsoft\WebView2 写入 0（webview2 数据全在 `data\webview2\`） |
| A2 | WebView2 三场景 | Win11（预装）/ Win10 21H2（在线装 Bootstrapper）/ LTSC 虚机（Fixed Version 旁路）三场景全通 |
| A3 | 更新闭环 | 模拟旧版→新版：三重校验全过、rename-swap 成功、old 清理、断电中断后可恢复、回滚入口可用 |
| A4 | 签名链 | `signtool verify /pa` 通过；主体与 VERSIONINFO、官网一致；无时间戳也能在证书有效期内验证 |
| A5 | 崩溃链路 | 强制 panic/SEH → dmp 生成 → opt-in 弹窗 → 上传 → 服务端符号化出栈 |
| A6 | 更新 API 行为 | latest.json 仅 GET 无 cookie/指纹头（抓包验证）；min_version 阻断生效 |
| A7 | 邮件渲染安全 | sandbox iframe 无脚本执行；远程图片默认不加载；链接经确认才出系统浏览器 |

---

## 11. 风险与应对

| 风险 | 概率 | 影响 | 应对 |
|---|---|---|---|
| LTSC/老机 WebView2 缺失且无法联网安装 | 中 | 中 | §5 Fixed Version 官网离线包 + 企业页；`runtime\` 旁路零配置识别 |
| Fixed Version 与 Tauri 运行时版本不匹配 | 低 | 高 | 兼容矩阵固化进发布说明；CI 用对应运行时冒烟（§10.3 A2） |
| EV 证书申请延期（主体资质/核验慢） | 中 | 中 | M1-W7 提前启动（早于 02 的 M1.5 时点）；期间测试证书走内测渠道 |
| 更新时 exe 被杀软锁定导致 rename 失败 | 中 | 中 | 重试 + `MOVE_DELAY_UNTIL_REBOOT` 兜底 + 用户提示；更新前若检测杀软占用先请求退出 |
| SmartScreen 缓存期拦截（EV 未生效/主体变更） | 低 | 中 | 官网引导文案；误报门户申诉；主体永不变更纪律 |
| 杀软误报爆发 | 中 | 中 | §9.2 白名单预提交 + 禁 UPX + rename-swap 行为纪律 + 版本回滚 |
| 崩溃 dmp 隐私争议（PIPL） | 低 | 高 | opt-in 默认关 + 摘要展示 + 匿名 ID + 一键清除（§8 红线五条） |
| Tauri2 大版本 breaking change | 中 | 中 | Cargo 锁定 + 升级走独立分支 + CI 全量冒烟后才合入 |
| 单 exe 更新下载中断产生半包 | 低 | 低 | 断点续传 + sha256 校验前置 + 暂存区隔离（`data\update\`） |
| 可移动盘 FAT32 4GB 文件限制（大库迁移） | 低 | 低 | blobs 内容寻址天然分片；备份 zip 分卷提示 |

---

## 12. 与架构文档的差异

本文**无选型级推翻**，以下为实现级澄清，均在 02 语义内，建议 02 §9.2 下轮 ADR 时收编：

1. **D-08 "Tauri updater" 的实现边界**：tauri-plugin-updater 在 Windows 的默认更新物是 NSIS/MSI 安装器，且其原生清单格式（`platforms.<target>` + 裸 minisign signature）与 02 §2.5 权威清单字段（含 `min_version`、`sha256`、规范化签名串）不一致。故**清单/下载/三重校验/rename-swap 按本文 §6 自研实现**（Ed25519 minisign 算法族与 updater 插件相同），不引入 NSIS 安装器路径。D-08 的三重校验 + rename-swap + 回滚语义原样保留。
2. **`bundle.windows.webviewInstallMode` 必须设为 `skip`**：Tauri 默认 `downloadBootstrapper` 会在缺 WebView2 时静默联网下载，违反 D-06"检测→用户三选一知情决策"的交互约束，故关闭内置引导，由自研 §5 接管。
3. **mailto: 协议关联在便携模式禁用**：注册协议关联必须写注册表，与 D-07 便携模式"零注册表"互斥；安装模式（未来如有，需 ADR）方可开启。
4. **前端栈确认服从 02 §2.2**（React 19 + Vite + Tailwind + TanStack Virtual + Zustand），无偏离；本文 §2.3 工程结构为其落位。

——以上，04-windows.md 完。
