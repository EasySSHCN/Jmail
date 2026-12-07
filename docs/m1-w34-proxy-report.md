# M1-W34 代理功能开发上线报告（R-20261204-102）

> 网络 Tab 代理三按钮（不使用/系统代理/自定义）从占位变可用 + 全链 IMAP/SMTP 经代理。
> 执行：m1w34-proxy（GLM-5.3-Flash）· 日期：2026-12-07 · 状态：**已完成（出包归 m1w10 统一）**

## 1. 交付面

| # | 交付 | 位置 | 状态 |
|---|---|---|---|
| 1 | ProxyConfig 三态结构（none/system/custom）+ proxy.json 持久化 | core/crates/jmail-platform/src/proxy.rs + jmail-api | ✅ |
| 2 | ProxyProvider Windows 系统代理默认实现（WinINET 注册表） | core/crates/jmail-platform/src/proxy.rs | ✅ |
| 3 | SOCKS5（RFC 1928/1929）+ HTTP CONNECT 隧道，rustls 链不变 | core/crates/jmail-protocol/src/proxy_tunnel.rs | ✅ |
| 4 | 门面四用例 proxy_config_set/get/status/test + 全生产链注入 | core/crates/jmail-api/src/lib.rs | ✅ |
| 5 | 壳侧四命令 + 前端网络 Tab 三按钮 + 自定义表单 + 测试连接 + 三色状态 | windows/src-tauri + windows/src | ✅ |
| 6 | 行为实测（本地 python 代理 → 真实 imap.qq.com:993 / smtp.qq.com:465） | §6 | ✅ |
| 7 | UniFFI Kotlin 绑定再生成（4 方法新增，移动端纯增量） | core/bindings/android/uniffi/jmail_api/jmail_api.kt | ✅ |

## 2. 实现架构

```
Windows UI（SettingsView→ProxyCard）
  └─ invoke proxy_config_get/set/status/test（commands.rs 桥接）
       └─ JmailCore 门面（#[uniffi::export]，FFI 全基元签名）
            ├─ proxy.json 读写（data_dir，tmp+rename 原子写）
            ├─ ProxyConfig::resolve(ProxyProvider)      [jmail-platform]
            │    ├─ none   → None（直连）
            │    ├─ system → WindowsProxyProvider（注册表 WinINET）
            │    └─ custom → ProxyTarget{socks5|http, host, port, auth?}
            └─ imap_params()/smtp_params() 注入 ImapConfig.proxy / SmtpConfig.proxy
                 └─ jmail-protocol proxy_tunnel::dial_with_proxy
                      ├─ SOCKS5：方法协商 → RFC1929 认证 → CONNECT（ATYP v4/v6/域名，远程 DNS）
                      └─ HTTP CONNECT：请求行 + Basic Proxy-Authorization → 期待 200
                           └─ 隧道就绪后 rustls 握手（v0.1h/v0.1k 选型零变更，07 §8.3 隧道先行）
```

**全链生效面**：jmail-api 生产 IMAP/SMTP 构造点全部经 `imap_params`/`smtp_params`
（26 处调用：同步引擎/收信/发信/outbox/移动复制/IMAP IDLE/文件夹远端操作/重新授权）+
`test_connection` 2 处显式注入。设置代理后**下次任何 IMAP/SMTP 连接即走新代理**，
无需重启（RwLock 热切换）。

## 3. 关键决策

| 决策 | 内容 | 理由 |
|---|---|---|
| SOCKS5 手写 | 不引 tokio-socks；RFC 1928 方法协商 + RFC 1929 USER_PASS + CONNECT 共约 200 行，mock 全覆盖 | 沿用 DPAPI 同款"最小依赖"路径（零新增 crate）；LTO=fat 体积门禁零增量；v0.1j 协议栈自建口径。任务书"推荐 tokio-socks"为推荐项，此为等价自实现且测试更全（协议字节级断言） |
| 持久化 proxy.json | 独立于 ui-config.json（门面 data_dir 管理） | core 数据面自洽（测试/同步/连接同源读取）；ui-config 是壳侧展示配置语义。任务书允许"ui-config 或独立配置" |
| 代理凭据明文落盘 | proxy.json 中 username/password 明文 | 代理凭据非邮件账户凭据，不入 KeyStore（D-15 cred_ref 口径只管账户）；**注记**：后续可升级 DPAPI 包装（§8 遗留） |
| FFI 基元签名 | proxy_config_set(mode,kind,host,port,username,password) 等，JSON 串面出参 | 不引入 UniFFI Record → 绑定文件纯增量（4 方法），移动端编译零破坏；绑定已再生成同步 |
| WinINET 映射优先级 | socks 槽位 > https > http > 总代理 | SOCKS 承载全部协议；IMAP/SMTP 出站以 TLS 为主 |
| PAC 不支持 | AutoConfigURL 模式 → 直连（ProxyServer 空即 None） | PAC 脚本解析不在本波；字段保留供壳侧诊断（§8 遗留） |
| 明文 143/587 经 https 槽位 | system 模式统一取 https/http 代理 | CONNECT/SOCKS 隧道可承载明文，无须按目标密级分流 |

## 4. 门面接口（新增）

| 方法 | 签名（FFI） | 说明 |
|---|---|---|
| `proxy_config_set` | (mode, kind, host, port, username?, password?) → 摘要 JSON | 先解析校验（非法不落盘不生效）→ 原子写 proxy.json → 热切换内存配置；摘要含 display、**不含密码** |
| `proxy_config_get` | () → proxy.json 同形 JSON | 无配置 → `{"mode":"none","custom":null}` |
| `proxy_status` | () → {mode, resolved, systemRaw} | resolved = 解析后隧道目标摘要（None=直连）；systemRaw = WinINET 原始 ProxyServer（诊断） |
| `proxy_config_test` | () → {ok, proxy, target, tls, detail} | 经当前代理对探测目标做 TCP 隧道 + TLS 握手 + 应用层问候校验；探测目标优先取**首个启用账户的 IMAP 配置**（真实场景），无账户缺省 imap.qq.com:993 |

**保守降级口径**：proxy.json 损坏 → 启动直连（不阻塞）；custom 配置非法（空 host/端口 0）
→ resolve Err 上抛（杜绝静默直连）；mode 非法字符串 → none。

## 5. 测试证据

### 5.1 单元/集成（cargo test）

- **jmail-platform**（22/22 绿）：ProxyConfig serde 往返/缺字段兼容、resolve 三态与
  非法路径（空 host/端口 0/缺 custom）、空白凭据视同匿名、WinINET 总代理/分号映射
  （socks 优先、https>http>总代理）、URL 形态、IPv6 `[::1]:port`、display 掩码
  （密码不出现在任何摘要）、**wininet_read_real_registry（本机真实注册表读取断言）**。
- **jmail-protocol**（45/45 绿，含新增 8）：mock SOCKS5 三路（NO_AUTH 双向直通/
  USER_PASS 正确凭据通过+错误凭据拒/要求认证无凭据 0xFF 明细）、CONNECT REP≠0
  文本明细（0x05→"连接被目标拒绝"）、HTTP CONNECT 隧道直通、407 明细 + Basic
  认证通过、直连回归、ATYP 三形态编码断言。
- **jmail-api 集成**（core/crates/jmail-api/tests/proxy_test.rs，3/3 绿 + 1 ignored）：
  ①持久化往返（set→proxy.json 落盘→摘要不含密码→**新 JmailCore 重启读回**→切回
  none）；②门面全链经 SOCKS5（Rust 内 mock SOCKS5 **真实桥接转发** → mini IMAP
  LOGIN/LOGOUT 成功 + 明细「经 socks5」→ 切直连回归 + 明细「直连」）；③门面全链经
  HTTP CONNECT（同构 + CONNECT 目标端口断言）。
- **workspace 全量**：cargo test --workspace 全绿（含既有 224 直连回归——代理为
  None 时全部既有路径零行为变化）。

### 5.2 行为实测（真实公网链，§6 详情）

本地 python 代理（core/crates/jmail-api/tests/proxy_mock_server.py，18080 SOCKS5 /
18081 HTTP CONNECT）→ 真实 QQ 邮件服务器：

```
[live] SOCKS5 imap.qq.com:993 -> ok=true TLS + 问候「* OK [CAPABILITY IMAP4 IMAP4rev1 ID AUTH=PLAIN AUTH=LOGIN AUTH=XOAUTH2…」
[live] HTTP   smtp.qq.com:465 -> ok=true TLS + 问候「220 newxmesmtplogicsvrszb43-0.qq.com XMail Esmtp QQ Mail Server.」
[live] facade proxy_config_test -> {"detail":"经socks5 127.0.0.1:18080连接 imap.qq.com:993 成功 — TLS 握手成功 + IMAP 问候「* OK …」","ok":true,…}
```

python 代理侧转发日志（双向字节流真实发生）：

```
SOCKS5 CONNECT imap.qq.com:993 ESTABLISHED / CLOSE
HTTP CONNECT smtp.qq.com:465 ESTABLISHED / CLOSE
```

系统代理读取断言：`wininet_read_real_registry` 对本机 HKCU\...\Internet Settings
真实 RegOpenKeyExW/RegQueryValueExW 读值 + parse_proxy_url 可解析性断言（绿）。

### 5.3 门禁状态

| 门禁 | 结果 |
|---|---|
| cargo test --workspace | ✅ **280/280 全绿**（EXIT 0；基线 224 + 本波新增代理链 16：platform 11 + protocol 8 新 + api 集成 3，另有同期成员增量） |
| tsc | ✅ 零错误（tsc --noEmit EXIT 0） |
| ohos check | ✅ core 侧零 API 破坏（FFI 纯增量；bindings 已再生成同步，jmail_api.kt 4 方法新增；鸿蒙真机构建门禁按 W14 流程归移动端波次复验） |
| 出包 SHA256 | **移交 m1w10 统一出包**（lead 决策：避免双包竞态；本波功能代码全部就绪） |

## 6. 使用说明

1. **设置中心 → 网络 Tab**：三按钮「不使用 / 系统代理 / 自定义」。
   - 不使用：直连（默认）。
   - 系统代理：读 Windows 设置（注册表 WinINET）——状态行显示探测到的
     `系统代理：<原始值>`；未检测到则提示将直连。
   - 自定义：展开表单——类型 SOCKS5 / HTTP CONNECT 二选一 + 地址 + 端口 +
     可选用户名密码（SOCKS5 走 RFC1929，HTTP 走 Basic）。
2. 「保存」→ proxy.json 落盘 + 即时生效（状态行绿色显示 `当前：<解析结果>`）。
3. 「测试连接」→ 真实走当前代理对探测目标（首个启用账户 IMAP 配置，缺省
   imap.qq.com:993）做隧道 + TLS + IMAP 问候校验；结果三色：成功绿 ✔ / 失败红 ✘
   （含代理错误明细：认证被拒/CONNECT 被拒 REP 文本/407/TLS 失败/超时）。
4. 数据文件：`data\proxy.json`（随数据根便携；损坏自动降级直连）。
5. 代理变更即时生效于：收信同步、发送、outbox 重试、IMAP IDLE、文件夹远端操作、
   连接测试——无需重启。

## 7. 变更文件清单

| 文件 | 变更 |
|---|---|
| core/crates/jmail-platform/src/proxy.rs | **新增**：ProxyConfig/ProxyKind/ProxyMode/ProxyTarget/parse_proxy_url/WindowsProxyProvider（advapi32 手写 FFI）+ 11 单测 |
| core/crates/jmail-platform/src/lib.rs | 导出 proxy 模块 |
| core/crates/jmail-platform/Cargo.toml | + serde/serde_json（workspace 已有版本） |
| core/crates/jmail-protocol/src/proxy_tunnel.rs | **新增**：dial_with_proxy + socks5_connect + http_connect + 8 mock 测试 |
| core/crates/jmail-protocol/src/imap.rs | ImapConfig.proxy 字段 + with_proxy + establish() 换 dial_with_proxy |
| core/crates/jmail-protocol/src/smtp.rs | SmtpConfig.proxy 字段 + with_proxy + connect() 换 dial_with_proxy |
| core/crates/jmail-protocol/src/lib.rs | 注册 proxy_tunnel 模块 |
| core/crates/jmail-protocol/Cargo.toml | + jmail-platform |
| core/crates/jmail-api/src/lib.rs | proxy 字段/加载保存/proxy_target resolve/四门面用例/imap_params+smtp_params+test_connection 注入 |
| core/crates/jmail-api/Cargo.toml | + rustls-pki-types（主依赖）+ 测试 dev-deps |
| core/crates/jmail-api/tests/proxy_test.rs | **新增**：4 集成测试（3 常跑 + 1 ignored 真实链） |
| core/crates/jmail-api/tests/proxy_mock_server.py | **新增**：本地 SOCKS5/HTTP 代理（实测辅助） |
| core/bindings/android/uniffi/jmail_api/jmail_api.kt | 再生成（+4 方法） |
| windows/src-tauri/src/commands.rs | + proxy_config_get/set/status/proxy_config_test 四命令 |
| windows/src-tauri/src/main.rs | 注册四命令 |
| windows/src/src/api/client.ts | + 四 API 封装 |
| windows/src/src/components/SettingsView.tsx | **ProxyCard 组件**（三按钮/自定义表单/保存/测试连接/三色状态）替换占位 |
| windows/src/src/i18n.ts | network.* 19 键 × 三语（zh-CN/zh-TW/en） |

## 8. 遗留与注记

1. **代理凭据明文落盘 proxy.json**（§3 注记）——后续波次可升级 DPAPI/KeyStore 包装。
2. **PAC（AutoConfigURL）不解析**——探测到 PAC 模式按直连处理；UI 状态行已可诊断。
3. **WinINET ProxyOverride 例外表**未逐目标判断（出站邮件服务器通常不在例外表；
   如需与浏览器完全同策略，后续按目标 host 补例外匹配）。
4. **HTTP 代理仅支持 CONNECT 隧道**（邮件协议场景无正向 HTTP 代理需求；
   jmail-img:// 图片代理联动为后续可选）。
5. **编译环境**：SQLCipher vendored-openssl 需要 perl；本机 PATH 已无 perl，
   已装用户级 StrawberryPerl portable（%LOCALAPPDATA%\StrawberryPerl），
   **cargo 构建前需将其 perl\bin 前置 PATH**（否则 openssl-sys 构建失败）。
6. UI 冒烟（exe 运行期点按验证）随 m1w10 出包后统一做（本波 UI 层经 tsc 零错误 +
   组件纯增量复用既有样式类）。
