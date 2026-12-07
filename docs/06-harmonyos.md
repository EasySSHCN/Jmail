# Jmail 鸿蒙客户端技术方案（06）

> 版本 v0.1 · 2026-12-03 · 执行档（GLM-5.3-Flash）· 上游输入：brief.md、01-产品方案.md、02-技术架构.md（选型权威）、03-foxmail-rea-analysis.md
> 本文服从 02 文档 D-11 / D-12 / D-15 / D-18 / D-20 / D-22 / D-23；任何偏离已在 §12「与架构文档的差异」登记。

## 0. 结论先行（一页纸）

1. **选型即 D-11/D-12，零另起炉灶**：ArkTS + Stage 模型（UIAbility + Navigation + NavPathStack）+ ArkUI 状态管理 V2；Rust 核心 `jmail-api` 以 **NAPI .so**（target `aarch64-unknown-linux-ohos`，ohos-rs 优先、手写 NAPI 兜底）接入；开发基线 **API 26**（本机 hvigor 6 实测，ADR v0.1c）、最低兼容基线 API 12。
2. **数据真源唯一**：UI 层不碰协议与 SQL，一切经 `commons/core` 的 Repository（NAPI 封装）访问核心；偏好用 Preferences，首版不建 RDB 投影缓存（见 §12-2）。
3. **后台收信三层**：长时任务 DATA_TRANSFER 跑 IDLE（通知常驻，29 分钟主动重连）+ workScheduler 周期兜底（≥15 min）+ Push Kit 仅作唤醒信号（仅 opt-in 中继 + 支持 watch 的提供方，D-18 约束）。
4. **华为服务全部隔离在 `hms` 模块**：Push Kit / 华为账号（可选登录）/ IAP 动态加载，无 HMS 环境核心邮件功能必须可用（验收项）；OpenHarmony 兼容 = 只用公共 API + 双包发布（AGC HAP + OH HAP sideload）。
5. **凭据走 Asset Store**（`@ohos.security.asset`，HUKS 支撑，`DEVICE_FIRST_UNLOCKED`），DB 只存 `cred_ref`（D-15）。
6. **与 Android 的复用边界**：核心 crate 全复用（同一 schema_version，备份互导 D-23）；差异只在绑定层、后台调度壳、推送/账号接入与 UI。
7. **交付节奏**：M3 共 10 周（M2 后 6 周与本阶段并行，其余 4 周独立），0.5～1 名 Android 工程师转岗 + Rust 支持；门禁 = 01 文档 M3 硬指标。

---

## 1. 选型确认表（对齐 02 §4，逐项确认）

| 决策点 | 选定 | 对应 D-ID | 说明 |
|---|---|---|---|
| UI 语言/模型 | ArkTS + Stage（UIAbility） | D-11 | 否决 Flutter for OHOS（非官方）与纯 Web 壳，02 已定 |
| 页面导航 | Navigation + NavPathStack | — | 折叠屏/平板多栏与手机推入式共用一套页面栈 |
| 状态管理 | V2（`@ComponentV2` / `@Local` / `@Param` / `@ObservedV2` / `@Trace` / `@Monitor`） | — | API 12+；列表数据源用核心分页查询驱动 |
| Rust 接入 | NAPI .so（`crate-type=["cdylib"]`） | D-11 | ohos-rs 优先，成熟度 M0 验证 [需复核]；兜底手写 NAPI |
| Rust target | `aarch64-unknown-linux-ohos`（Tier 2，Rust 1.78+） | D-11 | linker 用 OHOS SDK 的 clang/lld；产物 `libs/arm64-v8a/libjmail_core.so` |
| 后台收信 | 长时任务 DATA_TRANSFER + workScheduler + Push Kit 唤醒 | D-12 | 三层调度，见 §5 |
| 凭据 | Asset Store（HUKS） | D-15 | `trait KeyStore` 的鸿蒙实现，经 NAPI 回调注入核心 |
| TLS | rustls + webpki-roots（核心内） | D-16 | 强校验无开关；CA 源支持 `rustls-native-certs` 兜底 |
| 推送/账号/IAP | hms 模块动态加载 | D-11/D-18/D-22 | 华为账号见 §6 与 §12-1 |
| 包/签名 | AGC 签名（发布证书 + Profile） | D-20 | 另出 OpenHarmony sideload 包（自签名），见 §8 |

---

## 2. 工程结构（DevEco Studio）与 Stage 模块划分

### 2.1 目录树

```
jmail-harmony/
├─ AppScope/                        # 应用级：app.json5（bundleName=cn.jmail.app、版本）、AGC 签名配置
├─ entry/                           # HAP 入口
│  └─ src/main/
│     ├─ module.json5               # 权限、abilities、extensionAbilities（见 2.2）
│     └─ ets/
│        ├─ entryability/EntryAbility.ets
│        ├─ pages/Index.ets          # 自适应壳（sm/md/lg 三态，见 §3）
│        └─ pages/work/WorkSchedulerView.ets   # 后台同步设置
├─ features/                        # HAR 静态共享包（编译期内联，包体可控）
│  ├─ maillist/                     # 聚合收件箱/单账户列表、会话行、批量操作条、虚拟列表
│  ├─ mailread/                     # 阅读窗格：会话头、邮件卡、引用折叠、附件条、反钓鱼横幅
│  ├─ compose/                      # 撰写（居中浮层→全屏）、附件、定时发送
│  └─ settings/                     # 账户向导、规则、主题、备份/导出、诊断日志
├─ commons/
│  ├─ design/                       # design/tokens.json → ArkUI 资源（与 Windows/Android 同源）
│  ├─ core/                         # ★ 唯一数据入口：JmailRepository（NAPI 封装）+ CoreEvent 管道
│  └─ ui/                           # 通用组件（Avatar、Badge、EmptyState、Toast）
├─ hms/                             # ★ 华为服务隔离模块：HSP 动态加载，缺失时全功能降级
│  ├─ push/                         # Push Kit token 生命周期 + 唤醒消息处理
│  ├─ account/                      # 华为账号可选登录（Login Kit），feature gate
│  └─ iap/                          # IAP（Pro 订阅），激活码兜底
├─ ohpack/                          # OpenHarmony 发行版包构建脚本（签名/不含 hms）
└─ rust/                            # NAPI 绑定 crate（jmail-core-ohos）+ 构建脚本，产物进 entry/libs/arm64-v8a/
```

模块类型决策：`features/commons` 用 **HAR**（静态、无 HSP 加载开销）；`hms` 用 **HSP + import 动态加载**（`import('...')` 运行时解析），满足 D-11"华为服务独立模块隔离、动态加载"。

### 2.2 module.json5 关键配置（节选）

```json5
// entry/src/main/module.json5
{
  "module": {
    "name": "entry",
    "type": "entry",
    "deviceTypes": ["phone", "tablet", "2in1", "foldable"],
    "requestPermissions": [
      { "name": "ohos.permission.INTERNET", "reason": "$string:perm_internet", "usedScene": { "abilities": ["EntryAbility"], "when": "always" } },
      { "name": "ohos.permission.KEEP_BACKGROUND_RUNNING", "reason": "$string:perm_bgrun", "usedScene": { "abilities": ["EntryAbility"], "when": "always" } }
    ],
    "abilities": [
      { "name": "EntryAbility", "srcEntry": "./ets/entryability/EntryAbility.ets", "exported": true,
        "startWindowIcon": "$media:icon", "startWindowBackground": "$color:start_bg" }
    ]
  }
}
```

红线：权限最小化（仅 INTERNET + KEEP_BACKGROUND_RUNNING）；不申请通讯录/存储全量类权限；`allowBackup` 类行为不开启（凭据由 Asset Store 自管，备份走核心导出包 D-23）。
- i18n：交付简中/繁中/英三语资源（resources/{base,zh_CN,en_US}/element/string.json 三份），验收标准含三语界面截图核对（对齐 01 §2.1 外观项）。

---

## 3. ArkTS 页面与状态管理：三栏在折叠屏/平板的自适应

### 3.1 断点策略

| 断点 | 设备 | 布局 | 实现 |
|---|---|---|---|
| sm | 手机竖屏、折叠屏折叠态 | 单栏：列表全屏，阅读/撰写经 NavPathStack 推入 | Navigation 默认 |
| md | 折叠屏展开态、平板竖屏 | 双栏：列表 + 阅读窗格（GridCol 占比切换） | GridRow/GridCol |
| lg | 平板横屏、2in1 | 三栏：左栏（账户/文件夹树，可折叠）+ 中栏列表 + 右栏阅读 | GridRow 三列 + 侧边栏折叠态保留 |

- 断点来源：窗口尺寸监听（`window.getWindowWidthBreakpoint` 语义）映射 sm(<600vp) / md(600–840vp) / lg(≥840vp)；窗口变化驱动 `@Local breakpoint` 触发 UI 重建，不重启页面。
- 三栏是同一组页面的三种摆放，非三套页面：列表页/阅读页组件化，在 lg 下直接内联渲染，sm 下推栈——与 01 §3.5 移动端 IA（底部导航 + 抽屉切账户）兼容。

### 3.2 代码骨架（V2 状态管理 + Repository）

```ts
// entry/src/main/ets/pages/Index.ets
import { Breakpoint, MailListPane, MailReadPane, FolderSidebar } from 'features';
import { JmailRepository, CoreEventBus } from 'commons_core';

@Entry
@ComponentV2
struct Index {
  @Local bp: string = 'sm';                       // sm | md | lg，由窗口监听更新
  @Local selectedThreadId: number | null = null;
  navStack: NavPathStack = new NavPathStack();

  aboutToAppear(): void {
    JmailRepository.init();                        // 加载 .so、启动核心事件流
    CoreEventBus.on(ev => this.refresh(ev));       // napi threadsafe → emitter → V2 响应
  }

  build() {
    Navigation(this.navStack) {
      GridRow({ columns: { sm: 4, md: 8, lg: 12 }, gutter: 12 }) {
        if (this.bp === 'lg') {                    // 左栏：账户树，可折叠（对应 01 §3.1 Ctrl+\）
          GridCol({ span: { lg: 3 } }) { FolderSidebar() }
        }
        GridCol({ span: { sm: 4, md: 4, lg: this.bp === 'lg' ? 5 : 8 } }) {
          MailListPane({ onOpen: id => this.openThread(id) })   // LazyForEach + 核心分页
        }
        if (this.bp !== 'sm') {
          GridCol({ span: { md: 4, lg: this.bp === 'lg' ? 4 : 0 } }) {
            MailReadPane({ threadId: this.selectedThreadId })
          }
        } else {
          // sm：阅读页由 NavPathStack.pushPath('read') 承载
        }
      }
    }.mode(NavigationMode.Stack)                   // sm 推栈；md/lg 内联渲染不受影响
  }

  openThread(id: number): void {
    this.selectedThreadId = id;
    if (this.bp === 'sm') { this.navStack.pushPathByName('read', id); }
  }
}
```

### 3.3 状态规则

- **列表数据源**：`MailListPane` 持有 `@Local` 页游标，滚到底部向 Repository 拉下一页（核心查询直接返回 DTO 数组，无本地投影库）；核心 `CoreEvent`（新邮件/标志变更）经 `CoreEventBus` 定向失效对应游标段。
- **会话视图/聚合收件箱**：与 Windows 同语义，由核心 `jmail-api` 返回 thread 流（归并规则在 Rust 侧，端不复刻）。
- **UI 偏好**（主题/布局/通知）：Preferences 存储，键与 Android DataStore 同名，导出迁移脚本共用 design tokens。
- **轻量内存模式**：折叠态窗口切换后仅保列表页，阅读页由栈回收；中栏宽度/断点记忆写 Preferences。

---

## 4. Rust 核心 NAPI .so 接入（abi arm64）

### 4.1 构建链

```
rustup target add aarch64-unknown-linux-ohos      # Tier 2（含 Host Tools，Rust 1.78+），官方预编译 std，无需 build-std/nightly
export OHOS_NDK_HOME=<DevEco SDK>/default/openharmony
cargo build --release --target aarch64-unknown-linux-ohos   # Cargo profile: panic="abort"、lto="fat"、strip
产物: rust/target/aarch64-unknown-linux-ohos/release/libjmail_core.so
落位: entry/libs/arm64-v8a/libjmail_core.so
```

- linker：OHOS SDK 自带 `aarch64-unknown-linux-ohos-clang`/lld（cargo config `[target.aarch64-unknown-linux-ohos] linker` 指定）。
- 绑定 crate：`jmail-core-ohos`（本仓库 rust/ 下）依赖工作区 `jmail-api`；对外仅导出 D-02 门面所需子集。

### 4.2 绑定层（ohos-rs 优先）

```rust
// rust/jmail-core-ohos/src/lib.rs
use napi_derive_ohos::{napi};
use napi_ohos::{Result, JsFunction, threadsafe_function::ThreadsafeFunction};

#[napi]
pub async fn list_threads(account_id: i64 /* NAPI 侧映射 number，同源 SQLite rowid（D-24） */, page: u32) -> Result<ThreadPageDto> {
    let api = jmail_api::shared();                 // 进程内单例（tokio 运行时核心自管）
    Ok(api.list_threads(account_id, page).await?.into())
}

#[napi]
pub fn subscribe_event(callback: JsFunction) -> Result<()> {
    // napi_create_threadsafe_function → ArkTS 侧 emitter；事件保序、合并高频变更
    let tsfn: ThreadsafeFunction<CoreEvent> = callback.create_threadsafe_function(0, ...)?;
    jmail_api::shared().subscribe(move |ev| { tsfn.call(Ok(ev.into())); Ok(()) });
    Ok(())
}
```

### 4.3 ArkTS 侧消费

```ts
// commons/core/JmailRepository.ets
import jmail from 'libjmail_core.so';

export class JmailRepository {
  static async init(): Promise<void> { await jmail.init({ dataDir: context.filesDir + '/jmail' }); }
  static async listThreads(accountId: number, page: number) { return jmail.listThreads(accountId, page); }  // ID 统一 number（同源 SQLite rowid，D-24）
  static async sendMail(draft: DraftDto) { return jmail.sendMail(draft); }       // Promise 直通
  static onEvent(cb: (ev: CoreEvent) => void) { jmail.subscribeEvent(cb); }
}
```

### 4.4 线程与生命周期规则

- Rust 侧 tokio 自管线程池；NAPI 导出全部 async/Promise，UI 线程零阻塞。
- 事件经 threadsafe function 投递 ArkTS emitter，高频变更（IMAP 标志批改）由核心合并后下发。
- 兜底路径：若 ohos-rs 在 M0 验证不达标（宏展开/异步/Promise 缺口），手写 NAPI（`libace_napi.z.so`：`napi_create_promise` + `napi_create_threadsafe_function`），绑定 crate 接口签名保持不变，上层无感。
- 兜底路径 B：仅手写同步子集 + ArkTS 升 Promise 包装，禁阻塞 UI 线程调用。

---

## 5. 后台收信（D-12 落地）

### 5.1 三层调度

| 层 | 机制 | 参数 | 作用 |
|---|---|---|---|
| 实时层 | 长时任务 `backgroundTaskManager.startBackgroundRunning(DATA_TRANSFER)` | 通知栏常驻「正在收取邮件」；IDLE 29 分钟主动重连（02 §5.2） | 在线新信 ≤5s 可见；目标保活 ≥4h（01 M3 硬指标） |
| 兜底层 | `workScheduler.startWork` 周期 | 默认 15 min，用户可调；条件含网络 | 长时任务被系统回收后的周期拉取 |
| 唤醒层 | Push Kit（仅 opt-in 中继 + watch 类提供方） | 服务端只推「账户 X 有变化」，设备收到后自行拉取 | 省电唤醒；零邮件内容经中继（D-18） |

### 5.2 关键代码

```ts
// 实时层：进入前台常驻同步时
const wantAgent = await wantAgent.getWantAgent({ wantAgent: { abilityName: 'EntryAbility' } });
backgroundTaskManager.startBackgroundRunning(ctx, backgroundTaskManager.BackgroundMode.DATA_TRANSFER, wantAgent);
JmailRepository.startIdle(accountId);              // 核心 IMAP IDLE 循环

// 兜底层：workScheduler（独立 WorkSchedulerExtensionAbility 收到触发后启动短同步）
workScheduler.startWork({ workId: 1001, isRepeat: true,
  repeatCycleTime: 15 * 60 * 1000, isPersisted: true, networkType: workScheduler.NetworkType.NETWORK_TYPE_ANY });

// 唤醒层：hms/push 模块内（动态加载，无 HMS 时整层跳过）
const token = await pushService.getToken();
await JmailRepository.registerPushToken(token);     // 存核心 sync_state；opt-in 后经中继注册
pushService.getRemoteNotificationEnabled();        // 引导用户开启通知
```

### 5.3 约束与降级

- 系统回收长时任务 → 自动切兜底层并在通知中提示"实时模式已暂停"；回到前台自动恢复。
- QQ/163/126 等无 watch 能力的提供方：只有实时层 + 兜底层（同 02 §7.1 口径，推送仅服务支持者）。
- 通知按账户/会话聚合；隐私弹窗同意前不启动任何网络活动（01 PIPL §13）。

---

## 6. 华为账号可选登录（Pro 权益载体，opt-in）

- **定位**：不是应用必需身份。邮箱凭据与 Pro 激活主通道仍是 jmail.cn/activate（邮箱 + 订单号，02 §7.1）；华为账号仅作为鸿蒙端的**便捷权益载体**：一键登录 → 与 Pro 权益绑定/恢复、IAP 支付闭环。
- **实现**：`hms/account` 模块（Login Kit / Account Kit），运行时动态加载；未安装 HMS 或用户拒绝授权时入口整体隐藏，全功能可用（验收项）。
- **数据边界（PIPL/D-18 对齐）**：仅获取 openid/unionid 昵称头像（用户授权范围），不申请任何邮件权限；openid 与订单号映射仅存服务端激活服务；设备端不落明文，映射关系本地也不持久化邮件内容。
- **支付双轨**：IAP（hms/iap）主通道；官网激活码输入为兜底（免费层不受影响）。
- **ADR 状态**：D-22 白名单已扩入 Login Kit（02 §9.2 v0.1b，理由：权益核销需要可信身份，保留激活码兜底）；feature gate 随 ADR 通过开放，非必需登录（§12-1）。

---

## 7. AGC 上架流程与隐私清单 / 个人信息标签

### 7.1 流程（时点对齐 01 §2.2 / 02 §7.3，前置项 M1.5 已取得）

1. AGC 控制台创建应用：包名 `cn.jmail.app`、应用分类（效率）、设备类型（phone/tablet/2in1/foldable）。
2. 签名：AGC 发布证书 + Provisioning Profile（D-20）；CI 用托管机密签名，Profile 与证书离线备份。
3. 隐私与合规材料填写：
   - **App 备案号**（工信部，包名/签名公钥/SDK 清单——M2 前已取得）与 **软著证书**；
   - **隐私政策 URL**（jmail.cn/privacy）+ 应用内首启弹窗（同意前不联网）；
   - **个人信息标签**：收集清单 = 无（更新检查零设备标识、无 cookie）；但 opt-in 功能（Push Kit token、华为账号 openid）与 Pro 激活（jmail.cn/activate：邮箱 + 订单号，02 §7.1）属个人信息处理，须在标签与隐私政策中如实申报，不得整体勾选"不收集任何个人信息"；第三方共享清单列 Push Kit（opt-in 时）、Login Kit（ADR 通过后）；
   - **权限用途说明**：INTERNET（收发邮件）、KEEP_BACKGROUND_RUNNING（后台收信）逐条中文说明。
4. 构建上传：AGC 签名 HAP（release），附版本说明与测试账号（QQ/163/Gmail/Outlook 各一，供审核收发验证）。
5. 审核重点自检：隐私弹窗时机、后台权限演示、Notification 引导、IAP 商品信息、应用内无诱导外部支付文案（激活码入口保持中性）。
6. 发布：先灰度（按设备/比例），监测崩溃率 <0.5% 后全量；版本回滚 = AGC 下架 + 上传修复版（HAP 无自更新通道，更新走商店）。

### 7.2 个人信息标签口径表（商店填写）

| 项 | 口径 |
|---|---|
| 是否收集个人信息 | 否（默认状态） |
| 可选功能引入的收集 | Push Kit token（opt-in）、华为账号 openid（opt-in，ADR 后） |
| 数据存储位置 | 全部本地（data 目录），可导出/一键删除 |
| 出站连接 | 用户邮件服务器 + jmail.cn/update（无标识 GET）+ opt-in 中继 |
| 第三方 SDK | Push Kit（opt-in）；无统计/广告 SDK（D-19/D-22） |

---

## 8. OpenHarmony 兼容差异表（最低兼容基线 API 12，公共 API only；开发基线 API 26 见 ADR v0.1c）

| 能力 | HarmonyOS NEXT 5.0 | OpenHarmony 5.0 发行版 | 处理 |
|---|---|---|---|
| Rust target/工具链 | `aarch64-unknown-linux-ohos` Tier 2 | 同 | 一致，无需分叉 |
| ArkUI/Navigation/状态管理 V2 | ✅ | ✅（5.0 同代） | 公共 API，基线内 |
| `backgroundTaskManager` 长时任务 | ✅ | ✅ | 同一调用；各发行版回收策略差异 → workScheduler 兜底已覆盖 |
| `workScheduler` | ✅ | ✅ | 同上 |
| `@ohos.security.asset`（Asset Store） | ✅ HUKS | ✅ | 一致（D-15） |
| Push Kit | ✅ HMS | ❌ | `hms/push` 动态加载；缺失时降级实时层+兜底层 |
| 华为账号 Login Kit / IAP | ✅ HMS | ❌ | `hms` 模块隔离；激活码兜底 |
| 应用签名/分发 | AGC | 发行版自签 | 双包：AGC HAP（NEXT 商店）+ ohpack/ 自签 HAP（sideload） |
| WebView / Web 组件 | ✅ | ✅ | 正文渲染策略与 02 §2.2 不同：移动端正文净化后用 RichText/Web 组件白名单渲染，禁 JS，远程图片走核心代理 |

验收红线（02 §4）：**核心邮件功能（收发/搜索/备份）在无 HMS 环境必须可用**；每次 NEXT 大版本发布后执行回归（API deprecation 扫描 + 真机冒烟）。

---

## 9. 与 Android 共享 Rust 核心的复用边界

| 层 | Android | 鸿蒙 | 复用 |
|---|---|---|---|
| 核心 crate（jmail-api/-sync/-store/-protocol/-search/-mail/-crypto/-model/-rules） | ✅ | ✅ 同一编译产物（各自 target） | **100% 源码复用**；`jmail-model` 唯一字段源 |
| KeyStore trait 实现 | Android Keystore（AES-GCM） | Asset Store（经 NAPI 回调注入） | trait 不变，实现各端 |
| 绑定层 | UniFFI → Kotlin（suspend/Flow） | NAPI → ArkTS（Promise/emitter） | 不共享代码，接口由 jmail-model 生成，同源 rowid、类型映射不同（UniFFI i64 / NAPI number，D-24） |
| 后台调度壳 | WorkManager + 前台服务 dataSync | 长时任务 + workScheduler | 各端独有（OS 能力不同） |
| 推送接入 | FCM/厂商 SDK（双 flavor） | Push Kit（hms 模块） | 中继协议相同（token 级元数据） |
| UI 投影缓存 | Room `ui.db`（可丢弃） | 首版无（直接核心查询，§12-2） | 权威均在核心 |
| 备份互导 | zip(db+blobs+manifest) | 同格式同 schema_version | **可互导**（D-23，M3 硬指标） |

红线：两端不得各自复刻协议/SQL/归并逻辑；端侧仅消费 DTO 与事件；任何新字段先进 `jmail-model`。
- 本地数据分级加密（D-04a）：两端 `jmail.db` 走 SQLCipher，`blobs/`（raw MIME）逐文件 AEAD（XChaCha20-Poly1305），密钥由 KEK 派生；默认开启，性能敏感设备可整体降级关闭（降级时首启强提示）——与 Windows/Android 同口径。

---

## 10. 里程碑与验收标准（M3 · 10 周，M2 后 6 周与本阶段并行、其余 4 周独立；对齐 D-21）

| 周 | 交付 | 验收 |
|---|---|---|
| W1–2 | 工程骨架；cargo→.so 出包真机调用；Repository/事件流打通 | `aarch64-unknown-linux-ohos` .so 真机 list/send 跑通；事件流延迟 <100ms |
| W3–4 | 自适应壳 + 列表/阅读/聚合收件箱；sm/md/lg 三态 | 三态切换无重启、无丢状态；列表滚动 60fps（中端平板实测） |
| W5–6 | 账户向导（QQ/163 授权码 + Gmail/Outlook OAuth）；同步引擎联调；长时任务 + workScheduler | 4 家邮箱收发通；IDLE 在线新信 ≤5s；长时任务保活 ≥4h 无冻结（Mate 实测） |
| W7–8 | 撰写/规则/搜索/备份互导；Asset Store 凭据；反钓鱼横幅；远程图片代理 | 搜索 P95 ≤200ms；Android↔鸿蒙备份互导成功（同 schema_version）；data 目录明文口令扫描 = 0 |
| W9 | Push Kit（opt-in）；华为账号 feature gate（ADR 后）；性能调优；无 HMS 环境降级验证 | Push 唤醒→新信到达（watch 账户）平均 ≤1 分钟；无 HMS 下核心功能全绿 |
| W10 | AGC 材料 + 提审；ohpack sideload 双包验证；门禁评审 | **M3 门禁（01 文档）**：NEXT 应用市场上架；功能对齐 Android ≥90%；冷启动 ≤2s；备份互导 ✅；API 12 最低兼容 HAP 在 OpenHarmony 发行版 sideload 可运行 |

人力：0.5～1 名 Android 工程师转岗（ArkTS 上手成本低）+ Rust 核心 0.5 人支持；与 02 §8 合计一致。

---

## 11. 风险与应对

| # | 风险 | 概率 | 影响 | 应对 |
|---|---|---|---|---|
| 1 | ohos-rs 成熟度不足（异步/Promise/TSF 缺口，02 已标 [需复核]） | 中 | 中 | M0 即验证；兜底手写 NAPI（接口签名不变，§4.4 路径 B）；绑定层隔离在 jmail-core-ohos 内 |
| 2 | OHOS SDK clang/lld 与 Rust stable 工具链版本配对失配（Tier 2 预编译 std，无需 build-std/nightly） | 低 | 中 | 锁定 stable 工具链版本进 CI；M0 固化构建脚本与 SDK 版本对 |
| 3 | 长时任务被系统提前回收 → 保活 <4h | 中 | 中 | 通知常驻 + 29min 重连 + workScheduler 兜底 + 回前台恢复；保活实测纳入 W6 验收 |
| 4 | 模拟器 ABI 与真机差异（模拟器 x86_64 需额外 target `x86_64-unknown-linux-ohos`） | 中 | 低 | CI 双 target（debug 模拟器 / release 真机 arm64）；生产包仅 arm64-v8a（§12-3） |
| 5 | NEXT 大版本 API deprecation | 中 | 中 | 每次大版本回归 + deprecation 扫描进 CI（02 §4 既定） |
| 6 | Push Kit 送达率/频控不稳定 | 中 | 低 | 定位仅"加速唤醒"，送达失败自动退化为周期兜底；不承诺实时（通知文案明确） |
| 7 | OpenHarmony 各发行版 API 覆盖差异 | 低 | 中 | 公共 API 严格基线 + ohpack 在 ≥2 个发行版 sideload 实测后才出包 |
| 8 | 折叠屏断点切换导致列表状态丢失 | 中 | 中 | 状态全部在 V2 @Local + Preferences，切换不销毁列表组件（W3 验收覆盖） |
| 9 | D-22 白名单不含 Login Kit（合规） | — | — | ADR 审批前 feature gate 关闭（§12-1），不阻塞 M3 主线 |
| 10 | AGC 审核驳回（隐私弹窗时机/后台权限说明） | 中 | 低 | W10 预审 checklist + 测试账号齐备；参考 M2 商店过审经验 |

---

## 12. 与架构文档的差异

1. **D-22 第三方 SDK 白名单扩充（ADR 已通过，02 §9.2 v0.1b）**：02 文档白名单原为"仅推送 SDK（厂商/FCM/Push Kit）、WebView2"。本文新增"华为账号 Login Kit"（§6，opt-in，仅作 Pro 权益载体，不取邮件内容；理由：权益核销需要可信身份，保留激活码兜底）。已按 02 §9.2 以 ADR 登记通过；feature gate 随 ADR 通过开放，非必需登录（华为账号不在 M3 硬指标内，不阻塞 M3 验收）。
2. **鸿蒙侧首版不建 RDB 投影缓存**：02 §3 的 Room 边界明确写的是 Android 专项（D-09），未约束鸿蒙端实现方式。本文选择"列表直接以核心分页查询为数据源、偏好用 Preferences"（§3.3），与 D-09 的权威原则（核心是唯一数据真源、投影可丢弃）完全一致；若 W3–4 实测滚动/事件失效性能不达标，再按 Android 同款模式引入可丢弃 RDB 投影。此为**补充说明**，非偏离。
3. **模拟器调试 target 补充**：02 §4 只定义生产 ABI `libs/arm64-v8a`。DevEco 模拟器运行于 x86_64，调试需额外编译 `x86_64-unknown-linux-ohos`（仅 debug 工件，不入生产包）。属**工程补充**，不改变 D-11 的生产 ABI 决策。
4. **Push Kit 唤醒与 D-18 的对齐口径明确化**：02 §4 与 §7.1 分别提到 Push Kit 与"中继 opt-in 默认关"，本文将其固化为一条落地规则：Push Kit 仅在「用户 opt-in 中继」且「账户提供方支持 watch（Gmail/Outlook 类）」时启用；QQ/163/126 类账户永不产生推送流量。与 D-12/D-18 无矛盾，为消歧说明。
