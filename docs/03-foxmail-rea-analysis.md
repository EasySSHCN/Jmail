# Foxmail 7.2.25.592 受限静态逆向分析报告（REA）

- 分析对象：`P:\Program Files\Foxmail 7.2`（Foxmail 7.2.25.592，正在运行）
- 分析时间：2026-12-03（Asia/Shanghai）
- 分析边界：仅程序文件与配置结构；未读取任何邮件正文、地址簿内容、Account.cfg 内容；`Storage\` 与 `Global\Address\` 仅做目录/文件名级清点。
- 工具：REA 6.8.0（PE imports/certificates/load_config/exports/desktop-application + Ghidra 12.1.4 会话）+ PowerShell 只读清单（非 REA 证据处已标注）。
- 结论标注：**[O]=观察（有证据）/[I]=推断/[U]=未知**。

## ① 概览

| 项 | 值 | 依据 |
|---|---|---|
| 版本 | 7.2.25.592（File/Product 一致） | [O] pwsh VersionInfo（非 REA） |
| 厂商 | Tencent Inc. / 腾讯科技(深圳) | [O] VersionInfo + 签名证书 |
| 架构 | PE32 x86（32 位），Foxmail.exe 22,468,952 B，SHA256 `8e45b29639df…dc4e36a6` | [O] ev_664a5ff6、ev_62a2d4dd |
| 数字签名 | Authenticode PKCS#7（类型 2）：签发者 `Tencent Technology (Shenzhen) Company Limited`（粤 Private Organization，USN 9144030071526726XG），链：DigiCert Trusted G4 Code Signing RSA4096 SHA384 2021 CA1 ← DigiCert Trusted Root G4；有效 2026-04-08 ~ 2027-04-07；SHA256 摘要 + DigiCert 2026 时间戳；内嵌 5 张证书 | [O] ev_62a2d4dd5aaf883eb41e8d484cae13e2514f7ae4196254d2bba7a4ad52e84a6f |
| 自校验 | 导入 `wintrust!WinVerifyTrust` | [O] ev_664a5ff6 |
| 缓解措施 | libcurl.dll（样本）：/GS security cookie + SafeSEH 表(1 项)；PE32 无 CFG/GuardFlags | [O] ev_82d0ec93ddcd099ce11f7f83311f26946580acaf650eb727c526051ffc6a0087 |
| 主程序缓解 | `inspect_pe_load_config` 失败：`.rdata` 节仅 0x18 字节（BCB 布局），load-config 目录不可映射 → 主程序缓解声明 **[U]**；节表 9 节（CODE/.rdata/.reloc/.rsrc/.debug），节名 `CODE` + 布局正常（VSize≈RSize），无壳特征 | [O] 节表 pwsh 解析 + REA 错误记录 |
| 资源树 | `.rsrc` 0x5D0A00 (~5.8MB)，REA `inspect_pe_resources` 200/2000 条目预算均超限 → 未枚举 | [O] REA resource_constraint ×2 |
| 模块清单 | 根：Foxmail.exe、uninst.exe；`7.2.25.592\` 下 40+ DLL/EXE：网络/协议（libcurl、libssl-3、libcrypto-3、libeay32、ssleay32、caldav、exchange、FtnClient、libwbxml2、WLDAP32 消费）、安全（FoxCryptoPP、SSOCommon、SSOHelpSdk、SSOPlatform、ctLoginClient）、渲染（cef4delphi\libcef、pdfium、Rtf2Html[7]）、传输（FMZip、zlib1、libexpat、tinyxml、Pcre）、运维（Bugly/TxBugReport/crashpad、FoxmailUpdateHook、FoxmailUAC、dbgeng/dbghelp）、导入器（ImportOE/ImportOL/ImportPST/FMMAPI32/Export_Foxmail）、组件（FMPreview、FoxNote、FoxPrefetch、PrScrn、NoteDataConverter、client_extension） | [O] 目录树 pwsh + ev_fb029f8a |

## ② 技术栈判定

- **主程序框架 = C++Builder/Delphi RTL**：[I] 依据：首段导入表指纹（`RtlUnwind`/`GetStartupInfoA`/`LoadLibraryExA`/`lstrlenA`/`SysAllocStringLen` 等典型 Delphi CRT 导入，ev_664a5ff6）+ PE 节名 `CODE`（BCB 链接器）+ `cef4delphi\` 子目录（CEF4Delphi 为 Delphi/BCB 绑定库）。
- **UI**：Win32 原生 + GDI+（大量 `Gdip*` 导入）+ 自绘皮肤（Skin/PngImages 目录）[O ev_664a5ff6]。
- **内嵌 UI 栈 1：Qt 5.14.2**（Qt5Core/Gui/Network/Svg/Widgets + platforms/styles/translations 插件目录 + 辅助进程 `FoxmailExt.exe`）[O] pwsh VersionInfo + Qt\ 目录。
- **内嵌 UI 栈 2：CEF 126**（`cef4delphi\libcef.dll` = Chromium 126.0.6478.270；`Global\CEF\` 运行 profile：LevelDB、GPUCache、WidevineCdm 4.10.2891.0、拼写字典 .bdic）[O] pwsh VersionInfo + 目录树。HTML 邮件正文渲染走 CEF [I]。
- **网络库**：libcurl **8.15.0** + **OpenSSL 3.0.12**（libssl-3/libcrypto-3）；Qt 网络自带 **OpenSSL 1.1.1k**（libcrypto-1_1）——双版本并存 [O]。
- **TLS/认证通道**：SSPI/Schannel 泛型接口（secur32: `AcquireCredentialsHandleW`/`InitializeSecurityContextW`）、WinHttp 仅用于**代理自动发现**（`WinHttpGetProxyForUrl`/`WinHttpGetIEProxyConfigForCurrentUser`）[O ev_664a5ff6]。
- **RPC/目录**：rpcrt4（`RpcBindingSetAuthInfoExA`/`RpcMgmtSetComTimeout`）+ Ntdsapi `DsMakeSpnA` → Exchange MAPI over RPC 认证 SPN [O ev_664a5ff6]。
- **脚本/插件机制**：`Plugins\IM\`（企业微信/IM 集成目录）、CEF JS 拦截灰度 `CanUseJsIntercept=1`、Template\HtmlEditor（HTML 编辑模板）。未发现 Lua/JS 引擎 DLL [O 目录 + GrayConfig.ini]。
- **CRT 混杂**：msvcr80/100/120 + MSVCP140/VCRUNTIME140（caldav 用 VS2015+，libcurl 用 VS2013）[O ev_b483f22b、ev_fcf65e97]。

## ③ 协议能力矩阵

| 协议 | 状态 | 证据 |
|---|---|---|
| IMAP | ✅ 实现 | [O] `Global\Log\imap4.log`(3.8MB)、`ImapIdle.log`（IDLE 推送）、Foxmail.exe 字符串 `AUTH XOAUTH2 … user= … auth=Bearer …`（SASL 构造模板，pwsh 扫描，非 REA） |
| POP3 | ✅ 实现 | [O] 字符串 POP3×23/2（pwsh）；`sync\move.uidl` UIDL 同步文件 |
| SMTP | ✅ 实现 | [O] 字符串 SMTP×49/12（pwsh）；`Global\Log\smtp.log`；存在 SMTP 域名为 `<smtp_domain>` 的账户目录 |
| STARTTLS/加密协商 | ✅ | [O] 字符串 `STARTTLS` 相邻 `DIGEST-MD5/PLAIN/MAILCOMPRESS/SIZE`（pwsh）；libcurl TLS×44 |
| Exchange MAPI/RPC | ✅ 自研实现 | [O] exchange.dll 导出 `EcDoConnectEx/EcDoRpcExt2/EcDoAsyncWaitEx/EcRRegisterPushNotification/Nspi*(18 个)/RfrGetNewDSA/RfrGetFQDNFromServerDN`（ev_1f96bc25），即完整 emsmdb + NSPI 地址簿 + DS referral 客户端；主程序 `DsMakeSpnA`/`RpcBindingSetAuthInfoExA` |
| Exchange Autodiscover/EWS | ✅ | [O] Foxmail.exe 字符串 `AutodiscoverProtocolSet/AutodiscoverResponse`、`EWS`×48（pwsh，非 REA） |
| EAS (ActiveSync) | ✅ | [O] `Global\ActiveSync\ActiveSyncAppList.stg`、账户级 `ActiveSync\1\`、`libwbxml2.dll`（WBXML 编解码）、`ImportOL.dll`、System.ini `UpgradeQQMailActiveSyncToV7_2_7_Completed` |
| CalDAV | ✅ 独立模块 | [O] caldav.dll 单一导出 `CreateCalDavClientLib`（ev_9385d67a）；dll 内字符串 `REPORT/calendar/Bearer/https`（pwsh）；`mailCalendar\` 数据目录（ClndUID_ClndID.dat 等） |
| CardDAV / WebDAV | ⚠ 无直接证据 | [U] exe 与 caldav.dll 均无 CardDAV/WebDAV 字符串；地址簿走 NSPI/EAS/本地 |
| OAuth/OIDC | ✅ | [O] 字符串 OAuth×44/OAuth2×17/XOAUTH2×10 + `Bearer`（libcurl A6、caldav A1）；SSOPlatform.dll（腾讯 SSO）与 ctLoginClient.dll |
| LDAP | ✅（经 libcurl） | [O] libcurl.dll 导入 `WLDAP32.dll`（17 个序号导入，ev_b483f22b） |
| SSL pinning | ❓ | [U] 无 pinning 相关字符串/导入；GrayConfig.ini `CanVerifyCert=0` 灰度项暗示证书校验行为可被远程配置 [O]，存在弱化风险 [I] |

## ④ 本地存储与索引格式

全部为**自研二进制格式**，未见 SQLite 用于邮件库（Foxmail.exe 无 SQLite 字符串；`Global\CEF\` 下的 `Cookies`/`first_party_sets.db` 是 Chromium 组件的 SQLite）[O/I]。

```
Foxmail 7.2\
├─ FMStorage.list            # 账户目录清单（每行一个 Storage\<email>\）
├─ 7.2.25.592\               # 版本化程序目录（全部 DLL/EXE/资源/模板）
├─ FoxmailUpdate\Auto\       # 全量更新包 zip(181MB×5 历史版本) + config.json
├─ Global\                   # 全局层
│  ├─ Address\3.0\           # 地址簿库（ContactCombination.rec0 2MB + *.map + recent_contact.dat）【未读取内容】
│  ├─ AntiSpam\              # 贝叶斯反垃圾：Corpus.tre(2MB)/UniWord.tre(1MB)/mailMsgId.stg/black、white.lst
│  ├─ HugeAttach\            # 大附件映射：mailId2FileIdMap.key/.val .map(1MB 定长) + .kv + RelatedMailFiles.hea
│  ├─ CEF\                   # Chromium profile（LevelDB/Cache/Network\Cookies/WidevineCdm）
│  ├─ Bugly\                 # 崩溃上报（reports\*.dmp + metadata）
│  ├─ Config\                # System.ini/GrayConfig.ini/update.ini/…（程序配置）
│  └─ Log\                   # 子系统日志：imap4/ImapIdle/smtp/NetError/synclogic/syncTask/RequestProcessor/ActiveSync/HugeAttach/WXWorkIPC…
├─ Languages\                # 语言资源（空）
└─ Storage\<email>\          # 每账户一目录（本机 9 个账户目录）
   ├─ FMStorage.gid / 7_1.ver
   ├─ Accounts\              # Account.cfg(2~5.6KB 配置)/.htb/.rec0(2MB 记录堆)【未读取内容】
   ├─ Boxes\                 # 分箱：all/sent/draft/spam/headonly/unread/wait/replied/forward/topmost/scrollTip.box + mId_bId.map + box_unread_count.cache
   ├─ Mails\                 # 邮件体分片目录 0..31 + idList + Index(最大 2.9MB) + Index.key(16B) + DeletedMails.dat
   ├─ Indexes\               # 旁路索引：recvdate/senddate/size/ip/priority.ind + msgBody/subject/email/msgid/recipients/attach/contactId 语义索引目录 + rebuild.idl/removed.idl（账户 `<account_A>` 存在 *_bak 并行副本）
   ├─ Mime\                  # MIME 解码缓存 Decode.map + Decode.rec0(1~5MB)
   ├─ sync\                  # IMAP 增量同步：seen/answered/flag.chg + move.uidl
   ├─ mailCalendar\          # 日历索引（ClndUID_ClndID.dat 1MB 等）
   ├─ mailExt\               # 扩展关系：Tags/邮件加密 MailEncryption.dat.map/转发回复关系 map/提醒 mail_alarm.map/待发 TrySendMails
   └─ Tags\Tags.idx、ShortCut\、Filter\、AntiSpam\BayesStudyId.lst、Remote\（MailBox.Map/MailUID.Map）
```

- **全文检索**：[I] 由 `Indexes\msgBody/subject/...` 自建索引目录实现；Foxmail.exe 仅 1 处 `FTS` UTF-16 字符串，具体引擎 [U]。
- **键值文件特征**：`.map` 均为 1MB/64KB 定长文件（预分配哈希桶），`.kv` 存记录，`.hea` 表头，`.rec0` 2MB 记录堆 [O 文件名+尺寸模式]。

## ⑤ 账户凭据与加密方式

- **注册表**：`HKCU/HKLM` 常见 `Foxmail`/`Tencent\Foxmail` 键**均不存在** → 配置全文件化 [O pwsh 只读键枚举]。
- **凭据载体**：每账户 `Accounts\Account.cfg/.htb/.rec0`（存在，尺寸 2~5.6KB/176~400B/2~3MB）——按边界**未读取内容**，内部加密方案 [U]；历史公开资料称 Account.cfg 含混淆口令，本报告不采信未验证说法 [U]。
- **加密组件链**：`FoxCryptoPP.dll`（Crypto++ 封装：AES×2/SHA×27 字符串）、libssl-3/libcrypto-3（OpenSSL 3.0.12）、`SSOPlatform.dll` 内 `CryptProtect`（A2/U7，即 CryptProtectData/DPAPI 线索）+ AES×39（pwsh 扫描，非 REA）[O/I]。
- **邮件级加密**：`mailExt\MailEncryption.dat.map` 文件存在（功能开关/映射），未读内容 [O]。
- **System.ini [Proxy]**：存在 `EmailProxyPassword` 字段（本实例值为空）——字段级明文设计痕迹 [O]。
- **杂项**：`SandboxStartupStatus=<base64 串，已脱敏>`（用途 [U]）。

## ⑥ 自动更新与生态组件

- **更新通道**：`FoxmailUpdate\Auto\` 保留 5 个历史全量 zip（7.2.25.528/542/563/587/592，各 ~181MB）+ `config.json`：版本号、逐文件 size/**md5**、整体 base64 `signature` 字段（更新清单校验）[O]。`Global\Config\update.ini`：`silentUpgarde upgradeSetp=susFinish / tryCount=2 / last=2026-11-28` → **静默升级**已运行 [O]。
- **升级钩子**：`FoxmailUpdateHook.exe`(804KB) + `FoxmailUAC.exe`（提权）；System.ini `AutoUpdate=1`、GrayConfig `CanSilentUpdate=1` [O]。
- **崩溃上报**：Bugly（`bugly_extra_handler.dll`、`Global\Bugly\4f2dece9d0_bugly_config`、reports\*.dmp ~3.4MB）+ `TxBugReport.exe` + Chromium crashpad_handler [O]。
- **腾讯生态**：
  - 企业微信/IM：`wxwork.ini`（ShowWXWorkButton）、`Global\Log\WXWorkIPC.log`、`Plugins\IM\` [O]
  - 大附件/中转：`FtnClient.dll`（ftn 字符串×160，pwsh）+ `HugeAttach\` 定长映射 + `AppMgrOption.ini`（Ftn=1，WeDrive/WeDoc=0）[O]
  - QQ 邮箱深度集成：`QQMailPerfection.dat`、`UseQQMailAntiSpam`、ActiveSync 升级项、favIcons（qq/126/163/outlook/gmail…）[O]
  - SSO：SSOCommon/SSOHelpSdk/SSOPlatform/ctLoginClient [O]
- **反垃圾**：全局贝叶斯语料 `Corpus.tre/UniWord.tre` + 每账户 `BayesStudyId.lst` + 黑白名单；System.ini `BayesFilterStrengthLevel=8` [O]。

## ⑦ Jmail 可借鉴设计点（≥8）与避坑点（≥4）

### 借鉴（每条附证据）

1. **版本化程序目录 + 薄壳主程序**：全部 DLL 放 `7.2.25.592\`，根目录仅 Foxmail.exe/uninst——升级时整目录原子替换、可回滚。[O 目录树]
2. **账户目录化存储**：`FMStorage.list` 注册 + `Storage\<email>\` 一户一目录，删除/迁移账户即删目录。[O 目录树]
3. **分箱 .box + 邮件体 0..31 分片 + idList**：读写热点分散，避免单一巨型 mbox 锁。[O Boxes/Mails 目录]
4. **旁路单列索引（.ind）与语义索引分离**：recvdate/senddate/size/ip/priority 走定长 .ind，msgBody/subject/email/msgid 走子目录索引，列表排序 O(1) 读列文件。[O Indexes 目录]
5. **MIME 解码缓存层**：`Mime\Decode.map/Decode.rec0` 把解析结果物化，重开客户端零重解析。[O Mime 目录]
6. **同步变更日志**：`sync\seen/answered/flag.chg + move.uidl`——IMAP 状态变更先落日志再批量上推，断线可恢复。[O sync 目录]
7. **更新清单三件套**：version + 逐文件 md5 + 整体 signature + 静默升级钩子进程（FoxmailUpdateHook.exe），历史全量包本地留存支持回滚。[O config.json/update.ini]
8. **协议能力 DLL 化 + 最小导出面**：caldav.dll 只导出 `CreateCalDavClientLib` 一个工厂函数，exchange.dll 只导出 RPC stub——协议实现可独立升级/裁剪。[O ev_9385d67a/ev_1f96bc25]
9. **灰度开关文件**：`GrayConfig.ini`（CanSilentUpdate/CanUseNewOpenSSL/CanUseJsIntercept…）服务端可控的功能开关落盘。[O GrayConfig.ini]
10. **反垃圾语料外置**：2MB Corpus.tre + 1MB UniWord.tre 独立于代码，可热更新；每账户学习记录分离。[O AntiSpam 目录]
11. **子系统化日志**：imap4/ImapIdle/smtp/NetError/synclogic/RequestProcessor 各自独立日志文件，排障定位快。[O Global\Log]
12. **大附件独立通道**：HugeAttach 定长 1MB `.map` 键值 + FtnClient 上传通道，邮件库只存引用。[O HugeAttach/FtnClient]

### 避坑（每条附证据）

1. **32 位 + C++Builder 式节布局**（`.rdata` 仅 0x18 字节、`CODE` 节 13.9MB）导致现代 PE 工具 load-config/资源树解析失败，也抬高逆向/审计门槛；新客户端应 64 位 + 标准节布局。[O REA load_config 错误 + pwsh 节表]
2. **CRT 版本混杂**（msvcr80/100/120/MSVC140 同进程装载）扩大攻击面与崩溃矩阵，统一到单一 UCRT。[O DLL 清单]
3. **OpenSSL 双版本并存**（Qt 链 1.1.1k，libcurl 链 3.0.12）：1.1.1 已 EOL，安全修复不一致；统一到 3.x。[O VersionInfo]
4. **证书校验存在灰度开关**（GrayConfig.ini `CanVerifyCert=0`）：开关项存在为 [O]，"值 0 = 校验被关闭"的语义未验证 [I]；无论原义如何，任何“可远程配置的校验开关”都必须保留硬下限，默认强校验。[O GrayConfig.ini]
5. **索引崩溃恢复用并行副本**（`*.ind_bak`/`Decode.map_bak` 同目录并存）：不如 WAL/双文件原子轮换，崩溃窗口内容易不一致。[O 账户 `<account_A>` 的 Indexes 目录]
6. **明文口令字段设计痕迹**（System.ini `[Proxy] EmailProxyPassword`）：敏感字段一律密文 + DPAPI 绑定用户。[O System.ini]

## ⑧ REA 证据清单与覆盖限制

**REA Evidence（target-free，observed/shipped-artifact）**

| Evidence ID | 操作 | 结论 |
|---|---|---|
| ev_fb029f8a…8848868（父 ev_049177d3） | inspect_desktop_application summary | 目录 9569 文件清点，2 个 .NET 候选（Rtf2Html[7].dll，未深入） |
| ev_664a5ff6…b96632 | inspect_pe_imports Foxmail.exe | 61 DLL/1270 导入（WinHttp/secur32/rpcrt4/Ntdsapi/wintrust/libcurl/WS2_32inet_*） |
| ev_62a2d4dd…e84a6f | inspect_pe_certificates Foxmail.exe | 腾讯 EV 签名链 + 时间戳（未做链验证） |
| ev_b483f22b…1b5618 | inspect_pe_imports libcurl.dll | OpenSSL3/WLDAP32/WS2_32/CRYPT32（Windows 证书库作 CA 源）/OCSP/ALPN/keylog |
| ev_fcf65e97…25647e | inspect_pe_imports caldav.dll | VS2015+ CRT，无外部网络库（自含 HTTP 栈） |
| ev_c34f4019…e5fab | inspect_pe_imports exchange.dll | 仅 RPCRT4!NdrClientCall2（MIDL stub） |
| ev_82d0ec93…c6a0087 | inspect_pe_load_config libcurl.dll | /GS+SafeSEH，无 CFG（PE32） |
| ev_1f96bc25…d60a39 | inspect_native_exports exchange.dll | 40 导出：EcDo*/Nspi*/Rfr* |
| ev_9385d67a…3ba126 | inspect_native_exports caldav.dll | 单导出 CreateCalDavClientLib |

**受限/失败项（如实记录）**

- `open_binary Foxmail.exe` + Ghidra 12.1.4：会话可开（`binary_session` available），但 `search_strings`（XOAUTH2/STARTTLS）两次**客户端超时**（22MB PE 自动分析未在 deadline 内完成）→ deep 文本检索未产出，**未重复第三次**；无伪代码级函数分析，**[U]**。
- `inspect_pe_load_config Foxmail.exe`：`.rdata` 0x18 字节不可映射，错误已记录；缓解声明以 libcurl.dll 样本外推到主程序则 **[U]**。
- `inspect_pe_resources Foxmail.exe`：200/2000 条目预算均超限（.rsrc 5.8MB），资源树未枚举；版本信息改由 pwsh VersionInfo 替代（非 REA 证据）。
- Foxmail.exe/CERT 校验（链验证）、签名对字节的覆盖：工具明确不做，**[U]**。
- `Account.cfg/.htb/.rec0`、`Global\Address\3.0`、一切邮件内容：按任务边界**未读取**，凭据加密方案 **[U]**。
- 运行时行为（Hook/流量/内存）：未做（静态边界）；"正在运行"进程未附加。
- pwsh 字符串扫描（XOAUTH2/STARTTLS/EWS/Autodiscover/CalDAV/DPAPI 等）：**非 REA 证据**，方法为 ASCII+UTF-16LE 双编码正则计数，已单独标注。

**总体覆盖度**：模块/协议/存储/更新维度证据充分；deep 反编译维度受限（Ghidra 超时）；用户数据维度按边界主动留空。
