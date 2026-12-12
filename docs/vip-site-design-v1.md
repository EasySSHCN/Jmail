# Jmail.VIP 官网 + VIP 授权系统 · 开发设计方案 v1.0

> 编写：vip-site-designer（子代理）· 2026-12-12
> 术语纪律：**对外一律 VIP**。代码内部标识符保留 `pro_*`（已有 ~30 处 FFI/命令/常量，改名收益为负），仅用户可见文案、官网、文档、许可码前缀做 VIP 化。

---

## 0. 结论摘要（先看这一页）

| # | 决策 | 结论 | 关键理由 |
|---|---|---|---|
| D1 | 两站分工 | **不合并**。`jmail.cn` = 品牌+下载+更新清单；`jmail.vip` = 会员/订单/发码/激活 | 备案与支付合规风险隔离；vip 已有独立 vhost 与库；PHP 故障不波及下载站 |
| D2 | 服务端要不要 | **要 DB，不要「校验服务」**。唯一不可省的服务端职责是「持有私钥并对已付款订单签名」 | 离线验签已把校验从服务端移除，但签名的发生地无法移除 |
| D3 | 发码架构 | **PHP 永不参与签名**。独立 Rust 签发器 `jmail-vip-signer` 直连 SQLite（只信 DB，不信 HTTP 请求）；一期 cron 批处理，二期 unix socket 实时 | 即使 web 被 RCE，攻击者也只能给「已付款且未发码」的订单发码，无法凭空造码 |
| D4 | 设备绑定 | **不做强制绑定**。做订阅短周期 + 激活记录 + 换机人工发新码 + 可选强绑定（P4） | 离线验签物理上无法计数；¥60/年 的产品做硬 DRM，ROI 为负 |
| D5 | 吊销 | 离线无法吊销 → 复用**已有的自动更新通道**下发 `revoke.json` 黑名单（SHA-256 前 16 hex），拉取失败不影响功能 | 项目已有 `latest.json` 探测链，边际成本≈0，不破坏「离线可用」承诺 |
| D6 | 技术栈 | **继续静态站 + PHP 8.2 + SQLite**（宝塔），不引 Next.js/Node；发码器用 Rust（复用 `pro.rs` 编码与 `ring`） | 站点已上线验证通过；**签名/编码只允许一份实现**，跨语言重写必然格式漂移 |
| D7 | 支付 | 一期：聚合支付 + 人工兜底（备案未完成，官方通道不可开）；二期：备案后直连微信 Native + 支付宝 | 页脚仍是「ICP 备案号占位」= 官方商户通道硬门禁 |
| D8 | 许可格式 | 前缀 `JMAILVIP1`，**同时接受** `JMAILPRO1`（同公钥同 payload）；`tier` 白名单 `{"vip","pro"}` | 双前缀零风险切换，未来停用旧前缀只删一项 |

### 五个必须立刻定格的事（顺序错了要付返工代价）

1. **先生成生产密钥对并物理冻结，再发第一张码**。当前 `PRODUCT_PUBLIC_KEY_B64` 仍是 `PLACEHOLDER_REPLACE_WITH_REAL_PUBLIC_KEY`，此状态下 App 一律拒绝验签——没有历史包袱，正是干净切换的窗口；一旦公钥入版对外发码，换钥=全部老码失效。
2. `users.vip_level` 现状默认值是 `'vip'`（注册即会员），必须先改成 `'free'`。
3. **`AccountWizard.tsx:48` 用硬编码常量 `FREE_ACCOUNT_LIMIT` 判超限，VIP 激活后 UI 仍会拦住第 6 个账户**（core 已放行，UI 未放行）。必须改接 `effective_account_limit`。
4. keystore key 从 `pro:license` 改 `vip:license` 需**双读迁移**，否则已激活用户静默掉档。
5. VIP 权益当前**只兑现了「不限账户数」一项**，其余（主题/规则/OpenPGP/生物识别）均未交付。官网文案必须逐项标注「已交付 / 开发中」，延续 R-051「零虚假宣传」纪律。

---

## 1. 现状盘点（实测事实）

### 1.1 客户端侧

| 位置 | 事实 |
|---|---|
| `core/crates/jmail-api/src/pro.rs:33` | `LICENSE_PREFIX = "JMAILPRO1"` |
| `pro.rs:40` | `PRODUCT_PUBLIC_KEY_B64 = "PLACEHOLDER_REPLACE_WITH_REAL_PUBLIC_KEY"` ← **未替换** |
| `pro.rs:44-53` | `LicensePayload { email, tier, issued_at, expires_at }` |
| `pro.rs:141-145` | `ring` 的 `UnparsedPublicKey(&ED25519, ...)` 验 **payload 原始字节**，签名 64 字节 base64url-no-pad |
| `pro.rs:154` | tier 只认 `"pro"` |
| `pro.rs:166-175` | 过期判定用系统时钟，`expired` 标志单独回传 |
| `pro.rs:123-127` | 占位公钥时返回专属文案「本构建未内置产品公钥」——此分支当前**就是线上行为** |
| `lib.rs:5834` | `PRO_LICENSE_KEY = "pro:license"` |
| `lib.rs:5839-5900` | FFI：`verify_license_ffi` / `activate_pro_ffi` / `pro_status_ffi` / `deactivate_pro_ffi` / `effective_account_limit_ffi`（-1=不限） |
| `lib.rs:1299` | `add_account` 已用 `effective_account_limit()` 做权威拦截 → **core 侧 VIP 解锁已生效** |
| `commands.rs:2807-2853` + `main.rs:608-612` | 5 个 Tauri 命令，全部已注册 |
| `client.ts:33-40` | `verifyLicense` / `activatePro` / `proStatus` / `deactivatePro` / `effectiveAccountLimit` |
| `SettingsView.tsx:1659,1712-1793` | `VipCard` 激活卡片（文案已 VIP 化） |
| `AccountWizard.tsx:48` | ⚠️ `overLimit = accounts.length >= FREE_ACCOUNT_LIMIT`（硬编码 5，未读 VIP 态） |
| `AccountWizard.tsx:139-148` | 超限拦截态 + 「⭐ 前往 jmail.vip 了解 Pro」按钮 |
| `store.ts:26,29` | `FREE_ACCOUNT_LIMIT = 5`、`VIP_DEVICE_LIMIT = 5`（后者是每账户 IMAP 设备注册上限，与许可绑定无关） |
| Android / HarmonyOS | `freeAccountLimit` 已导出；**无任何 VIP UI**，`effective_account_limit` 未被调用 |

> 结论：**授权主体链路（签名→验签→落盘→判上限）已闭环且单测覆盖 8 场景**；缺的是「发码方」与「三端 UI 收尾」。

### 1.2 站点侧（已部署上线）

| 项 | 事实 |
|---|---|
| 服务器 | `root@198.2.231.95`，Debian + 宝塔，nginx 1.30.7，PHP-FPM 8.2（`unix:/tmp/php-cgi-82.sock`） |
| `jmail.cn` | `/www/wwwroot/jmail.cn`，纯静态 20+ 页 + `api/{feedback,stats,visit,captcha}` + `update/latest.json` |
| `jmail.vip` | `/www/wwwroot/jmail.vip`，**已独立 vhost**（`website-vip/deploy/jmail.vip.conf`），静态 4 页 + PHP API 6 件 |
| VIP 库 | `/www/wwwroot/jmail_vip_data/jmail_vip.db`（**webroot 之外**，SQLite WAL，`users`/`tokens` 两表） |
| 已有 API | `captcha.php` / `register.php` / `login.php`（random_bytes(32) hex token，服务端只存 sha256，30 天）/ `me.php` / `logout.php` |
| ⚠️ 缺陷 | `config.php` 建表 `vip_level TEXT NOT NULL DEFAULT 'vip'` —— 注册即 VIP，权限语义错误 |
| 现状定位 | 两站**互不引用**（撤 Pro 时期临时口径）；`website/pro.html` 是 `noindex` 孤儿占位；`jmail.vip` 定价区全是「即将公布」；**零支付、零发码** |
| 备案 | 页脚 `<span data-i18n="footer.icp">ICP 备案号占位</span>` —— **未备案** |
| 定价草案 | `docs/01-产品方案.md:195-199`：年 ¥60（首年 ¥48）/ 月 ¥12 / 买断 ¥198（首年 ¥148，含 3 年更新）/ 学生 ¥30 年 / 家庭 ¥128（v2） |
| 前端约定 | `assets/i18n.js`（data-i18n 四类标记）、`vip.css` 双 tokens、`?theme=dark|light` 直控。**新页面必须沿用** |

---

## 2. 站点定位与信息架构

### 2.1 分工决策：不合并，但必须重新互链

| 维度 | jmail.cn | jmail.vip |
|---|---|---|
| 定位 | 品牌门面 + 下载站 + 更新清单 | 会员站 + 账户中心 + 订单/发码/激活 |
| 技术 | 纯静态（+ 三个运营 PHP 接口） | 静态页 + PHP API + SQLite |
| 是否碰钱 | **绝不** | 全部在此 |
| 是否碰私钥 | **绝不** | 不碰（私钥在签发器，签发器只连 DB） |
| 是否要求登录 | 否 | 是（仅会员中心/订单/码） |
| 门禁级别 | 高（发布周期自检） | 中（可独立迭代促销） |

**不合并的四条理由**：①合规隔离（备案/经营性判定不与在线收款耦合）②故障隔离（PHP 抖动不波及安装包分发）③发布节奏隔离（促销需小时级上线）④合并需重写 20+ 页导航/SEO/多语言，负 ROI。

**必须打通互链**：

| 位置 | 新增 |
|---|---|
| `jmail.cn` 全站导航（11 页） | 「VIP」→ `https://jmail.vip/` |
| `jmail.cn` 各页 footer | 「会员中心」→ `https://jmail.vip/member.html` |
| `jmail.cn/download.html` 底部 | 「需要不限账户数？了解 VIP →」 |
| `jmail.cn/pro.html` | **301 → `https://jmail.vip/`** |
| `jmail.vip` 全站 footer | 「下载客户端」→ `https://jmail.cn/download.html` |
| `jmail.vip` 激活成功页 | 「检查更新」→ `https://jmail.cn/download.html` |

### 2.2 页面清单

#### jmail.vip（新建 8 页 + 改造 4 页）

| 路由 | 用途 | 主要内容区 |
|---|---|---|
| `/` ✅已有 | 会员总览与转化 | Hero（VIP 徽章+双 CTA）/ 权益卡网格（**逐项标注交付状态**）/ 定价速览 / 三步激活 / FAQ 摘要 |
| `/pricing.html` | 定价与对照（投放落地页） | 三档卡片（含首年优惠与划线价）/ 免费 vs VIP 对照表 / 学生价入口 / 退款政策摘要 |
| `/register.html` ✅已有 | 注册 | 邮箱/密码/确认/图形验证码 |
| `/login.html` ✅已有 | 登录 | `?next=` 回跳（仅站内相对路径） |
| `/member.html` ✅已有 | 会员中心（三 tab） | 概览 / **我的激活码**（复制+重发+指引）/ **订单** / 退出 |
| `/activate.html` | 激活指引（不需登录） | 三步图 / 三端截图位 / 「码用不了」排查表 / 「换机怎么办」/ 错误文案对照 |
| `/order.html` | 订单查询（**未登录可用**） | 「邮箱+订单号」→ 状态与码。**这是「付款成功没收到码」的自助出口** |
| `/redeem.html` | 卡密兑换（一期预售） | 卡密 → 绑定邮箱 → 立即签码 |
| `/renew.html` | 续费/升级 | 当前到期日 + 叠加规则 `max(now, 到期) + 周期` |
| `/refund.html` | 退款政策与申请 | 政策全文 + 申请表单 |
| `/terms.html` | 会员服务协议 | 许可范围、设备数、禁止转售、免责、变更与终止 |
| `/faq.html` | 常见问题 | 20 条，按「购买/激活/换机/退款/隐私」分组 |
| `/admin/` | 运营后台 | IP 白名单 + 独立口令 + 审计 |
| `/404.html` | 兜底 | — |

**不做的页面**：`/status`（无 SLA 承诺不谈）、`/blog`（主站职责）、`/api-docs`、`/team`。

#### jmail.cn（改动 4 处，新增 0 页）

导航加 VIP 外链（11 页）/ `pro.html` 301 / `download.html` 底部引导 / `sitemap.xml` 移除 pro / 新增 `update/revoke.json`。

### 2.3 SEO 与内容纪律

- `pricing/activate/faq` 是自然流量入口，结构化数据用 `Product` + `Offer`。
- `/member*`、`/order*`、`/redeem*`、`/admin*` 一律 `noindex,nofollow` + nginx `X-Robots-Tag`。
- **权益表述纪律**（R-051 教训）：任何 VIP 权益必须带 `✅ 已交付` / `🔄 开发中` 标签；「开发中」项不得出现在 Hero 与定价卡卖点位置。**当前唯一 ✅ 的是「不限账户数」**。

---

## 3. VIP 授权系统服务端设计 ★

### 3.1 从离线验签严格推导「最小服务端」

| 职责 | 是否还需要服务端 | 说明 |
|---|---|---|
| 校验码是否有效 | ❌ **不需要** | App 内置公钥本地验签，零网络 |
| 判断是否过期 / 档位 | ❌ 不需要 | payload 自带 |
| **产生签名** | ✅ **必须有** | 私钥必须在某处存在，且只在「确认收款」后被使用 |
| 记录谁付了钱、发了几张码 | ✅ **必须有** | 否则无法对账、客服、退款、开票 |
| 交付码给用户 | ✅ 需要（可人工） | 邮件 / 站内页 / 客服口述 |
| 远程吊销 | ⚠️ 无法吊销已发出的码 | 只能靠短周期 + 黑名单旁路（§3.7） |
| 统计设备数 | ⚠️ 只能「自愿上报」 | 离线场景不可信 |

**三个不可约简的结论**：

1. **数据库不可省，校验 API 可省**。DB 是「钱↔码」的账本。
2. **签名器不可省，但它不需要是一个 HTTP 服务**。可以是一个 cron 跑的 CLI。
3. **「要不要 API」的正确问法是「支付回调需不需要 API」**——需要。所以：**支付回调 API 必须；授权校验 API 不需要；发码触发器可以是最简形态**。

### 3.2 三种服务端形态对比与推荐

| 形态 | 构成 | 发货时延 | 私钥暴露面 | 适用量级 |
|---|---|---|---|---|
| **L0 全人工** | 运营本地跑 `signer --mode cli` → 手工发码 | 分钟~小时 | **零**（私钥只在一台离线机器） | ≤5 单/日 |
| **L1 队列批签**（★一期） | PHP 收单落库 → cron 每分钟 `signer --mode batch` 直连 SQLite → 签 → 写回 → 发邮件 | 0~70 秒 | **低**（root 可读，PHP 无路径可达） | 5~200 单/日 |
| **L2 实时守护**（★二期） | 同上，但 `signer --mode daemon` 监听 unix socket | <200ms | 低 | >200 单/日 |

**推荐：一期 L1，二期升 L2。同一个二进制，同一套安全属性。**

**L1 的两个关键设计（本方案最重要的两点）**：

**① 签发器只信 DB，不信请求。**
签发的输入只有一个 `order_id`。`email`/`tier`/`expires_at` 全部由签发器**自己从 SQLite 读**，只接受 `status='paid' AND license_code IS NULL` 的订单。这样即使 PHP 层被完全 RCE，攻击者能做的上限是「给一笔真付了钱但还没发码的订单发码」——**无法凭空造出一张码**。这是把「web 攻击面」与「造码能力」彻底解耦。

**② PHP 进程的地址空间里不存在私钥，也不存在解密口令。**
私钥 `0600 root:root`，位于 webroot 之外，nginx 对 `keys/` 返回 404。签发器以 root 运行；`www` 用户对私钥目录无 `r` 权限。PHP 唯一能做的是「等一下 cron」。

**为什么不用 PHP 直接签名**（虽然 PHP 有 `sodium_crypto_sign_detached`）：
- 会导致**签名实现有两份**（Rust + PHP），格式漂移风险极高，测试无法覆盖跨语言一致性。
- PHP 读私钥 → 一次 LFI 就等于私钥泄露。
- 编码细节（base64url-no-pad、JSON 字段顺序、`expires_at: null` 序列化、原始字节签名）必须与 `pro.rs` **逐字节一致**——这类 bug 只在生产出现。

### 3.3 完整发码流程（一期 L1）

```
[用户]                  [jmail.vip PHP]              [SQLite]            [jmail-vip-signer]        [SMTP]
  │ 1 点「立即购买」          │                          │                      │                    │
  │─────────────────────────>│ POST /api/order/create   │                      │                    │
  │                          │─────────────────────────>│ INSERT orders        │                    │
  │<─────────────────────────│ order_no + pay_url/qr    │ status=created       │                    │
  │ 2 扫码/跳转支付           │                          │                      │                    │
  │──────────────────────────┼──────> [支付渠道]         │                      │                    │
  │                          │ 3 异步回调                │                      │                    │
  │                          │<─────────────────────────┼──── 渠道服务器         │                    │
  │                          │ 验签 + 幂等 CAS           │                      │                    │
  │                          │─────────────────────────>│ status=paid          │                    │
  │                          │                     4 cron * * * * *           │                    │
  │                          │                          │<─────────────────────│ --mode batch       │
  │                          │                          │ 逐单签名（同事务）     │ 读私钥(root only)  │
  │                          │                          │─────────────────────>│                    │
  │                          │                     5 发信（mail_queue）        │                    │
  │<─────────────────────────┼──────────────────────────┼──────────────────────┼──── 码+订单+指引
  │ 6 打开 App → 设置 → VIP 激活 → 粘贴 → 本地验签 → 落 keystore → 上限 -1（完全离线）
```

**时序要点**：
- 步骤 2 与 3 之间用户可能关页面——**发货不依赖前端**，回调 + cron 是唯一真相。
- 步骤 4 失败 → 订单停留 `paid`，cron 每分钟重试；连续 10 次失败 → 告警。**paid 未 fulfilled 是最高优先级告警**。
- 步骤 5 发信失败不影响码的有效性（码已在 DB），用户可自助取码。

### 3.4 私钥管理

#### 生成（一次性，人在受控机器上做）

```powershell
.\jmail-vip-signer.exe keygen --out-dir "$env:USERPROFILE\.jmail-keys\prod-2026" --encrypt
# 输出：
#   vip-signing.pk8.age        age 加密私钥
#   vip-signing.pub.b64        公钥 base64url-no-pad（43 字符）
#   FINGERPRINT.txt            SHA-256(公钥) 前 16 hex，人工双人核对
```

#### 保管（四层）

| 层 | 措施 |
|---|---|
| 1 仓库 | **只有公钥进仓库**。`.gitignore` 追加 `*.pk8`/`*.pem`/`*.key`/`jmail-keys/`。CI 加 `git grep -nE 'BEGIN (PRIVATE\|ENCRYPTED) KEY'` 断言 0 命中 |
| 2 生产机 | `chmod 600 chown root:root`，目录 `700`。nginx 对 `.key/.pem/.db` 扩展名与 `/keys/` 路径 404 |
| 3 静态加密 | 落盘用 `age` 或 `openssl enc -aes-256-gcm`；口令只在签发器的 `EnvironmentFile`（`0600 root:root`），或用 systemd `LoadCredentialEncrypted=`（TPM 绑定） |
| 4 备份 | **2 份异地**：①加密 U 盘（口令分离保管）②纸面种子（32 字节 → 24 词助记词）。**每 6 个月做恢复演练**（隔离机器上签一张测试码并验证通过即成功） |

#### 泄露与丢失的处置

| 事件 | 影响 | 处置 |
|---|---|---|
| 私钥丢失且无备份 | **无法再发新码**（已发码仍有效） | 生成新密钥对 → 发新前缀 `JMAILVIP2` → App 内置双公钥字典 → 老用户不受影响。**这正是「公钥字典 + 前缀版本化」的存在理由** |
| 私钥泄露 | 可无限造码 | 同上切 `JMAILVIP2`；泄露期可疑订单的码批量入 `revoke.json`；对外公告 |
| 误发码给错误邮箱 | 单张泄漏 | 该码入吊销清单 + 给正确用户重发新码 |

### 3.5 数据库设计（SQLite DDL 要点）

```sql
PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;
PRAGMA busy_timeout = 5000;

-- 1. 用户（改造现有表：vip_level 默认 'free' ← 关键修正）
CREATE TABLE users_new (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  email TEXT NOT NULL UNIQUE,
  pass_hash TEXT NOT NULL,
  created_at TEXT NOT NULL,
  vip_level TEXT NOT NULL DEFAULT 'free',   -- free | vip
  expire_at TEXT,
  status TEXT NOT NULL DEFAULT 'active',    -- active | banned
  remark TEXT
);
INSERT INTO users_new (id,email,pass_hash,created_at,vip_level,expire_at)
  SELECT id,email,pass_hash,created_at,'free',expire_at FROM users;
DROP TABLE users; ALTER TABLE users_new RENAME TO users;

-- 2. 订单
CREATE TABLE orders (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  order_no TEXT NOT NULL UNIQUE,            -- JM20261215A7K3Q2（易口述）
  user_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
  email TEXT NOT NULL,                      -- 下单邮箱快照（未登录也可买）
  plan_code TEXT NOT NULL,                  -- vip_month|vip_year|vip_lifetime|vip_student
  amount_cents INTEGER NOT NULL,            -- 分；19800 = ¥198
  currency TEXT NOT NULL DEFAULT 'CNY',
  license_days INTEGER,                     -- NULL = 永久
  status TEXT NOT NULL DEFAULT 'created',
    -- created|pending|paid|fulfilled|refund_pending|refunded|closed|failed
  provider TEXT, provider_txn_id TEXT,
  paid_at TEXT, fulfilled_at TEXT, closed_at TEXT,
  client_ip_hash TEXT, remark TEXT,
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL
);
CREATE UNIQUE INDEX ux_orders_txn ON orders(provider, provider_txn_id)
  WHERE provider_txn_id IS NOT NULL;        -- 回调幂等第二道锁
CREATE INDEX ix_orders_pending ON orders(status, created_at);
CREATE INDEX ix_orders_email ON orders(email, created_at DESC);

-- 3. 许可码
CREATE TABLE licenses (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  order_id INTEGER NOT NULL REFERENCES orders(id),
  user_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
  email TEXT NOT NULL,
  tier TEXT NOT NULL DEFAULT 'vip',
  issued_at INTEGER NOT NULL,
  expires_at INTEGER,                       -- NULL = 永久
  prefix TEXT NOT NULL DEFAULT 'JMAILVIP1',
  code TEXT NOT NULL,                       -- 明文码（客服/自助复查必需）
  code_sha256 TEXT NOT NULL UNIQUE,         -- 吊销清单比对键
  bind_hint TEXT,                           -- 可选：设备指纹前 16 hex（P4）
  revoked_at TEXT, revoke_reason TEXT,
  created_at TEXT NOT NULL
);
CREATE INDEX ix_licenses_email ON licenses(email);
CREATE INDEX ix_licenses_order ON licenses(order_id);

-- 4. 许可事件（审计；只增不改）
CREATE TABLE license_events (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  license_id INTEGER REFERENCES licenses(id) ON DELETE CASCADE,
  order_no TEXT,
  kind TEXT NOT NULL,   -- issued|mailed|resent|activated_reported|rebind|revoked|refunded
  detail TEXT, actor TEXT,  -- system|cron|admin:<id>|user
  created_at TEXT NOT NULL
);

-- 5. 退款
CREATE TABLE refunds (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  order_id INTEGER NOT NULL REFERENCES orders(id),
  amount_cents INTEGER NOT NULL,
  reason TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'applied',   -- applied|approved|rejected|done
  decided_by TEXT, decided_at TEXT, note TEXT,
  created_at TEXT NOT NULL
);

-- 6. 卡密（一期预售/第三方渠道）
CREATE TABLE redeem_codes (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  code TEXT NOT NULL UNIQUE,               -- JMK-XXXX-XXXX-XXXX
  plan_code TEXT NOT NULL, batch TEXT,
  used_by INTEGER REFERENCES users(id) ON DELETE SET NULL,
  used_at TEXT, order_id INTEGER REFERENCES orders(id),
  created_at TEXT NOT NULL
);

-- 7. 邮件队列（幂等发送）
CREATE TABLE mail_queue (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  to_email TEXT NOT NULL, subject TEXT NOT NULL, body_text TEXT NOT NULL,
  kind TEXT NOT NULL,                      -- license|refund|rebind|receipt
  ref_id INTEGER, tries INTEGER NOT NULL DEFAULT 0,
  sent_at TEXT, last_error TEXT, created_at TEXT NOT NULL
);
CREATE INDEX ix_mail_pending ON mail_queue(sent_at, tries);

-- 8. 落库限流（替代 session 级限流；清 cookie 即可绕过）
CREATE TABLE rate_events (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  bucket TEXT NOT NULL,                    -- register|login|order|redeem|order_query
  key_hash TEXT NOT NULL,                  -- sha256(ip|email|token 分桶)
  created_at INTEGER NOT NULL
);
CREATE INDEX ix_rate ON rate_events(bucket, key_hash, created_at);

-- 9. 运营后台审计
CREATE TABLE admin_audit (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  admin TEXT NOT NULL, action TEXT NOT NULL,  -- issue|revoke|refund|resend|export
  target TEXT, detail TEXT, ip_hash TEXT, created_at TEXT NOT NULL
);

-- 10. 激活上报（P4 可选；离线场景只能「自愿上报」）
CREATE TABLE activations (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  license_id INTEGER NOT NULL REFERENCES licenses(id) ON DELETE CASCADE,
  device_fp TEXT NOT NULL,                 -- sha256(app_device_id + salt) 前 32 hex
  platform TEXT, client_ver TEXT,          -- windows|android|harmony
  first_seen TEXT NOT NULL, last_seen TEXT NOT NULL,
  UNIQUE(license_id, device_fp)
);
```

**迁 MySQL 的触发条件**：多机部署 / 并发报表 / 订单表 > 200 万行。迁移注意：部分索引 → 生成列 `txn_key` + 唯一索引；`BEGIN IMMEDIATE` → `SELECT ... FOR UPDATE`。

### 3.6 设备绑定论证：不做强制绑定

**物理前提**：离线验签意味着 App 无法知道「这张码在别处被用过几次」。所有限制只能发生在**码的内容**里或**发码时**。

| 策略 | 成本 | 防共享 | 用户代价 | 客服成本 | 结论 |
|---|---|---|---|---|---|
| A 不绑定（一码多机） | 0 | 无 | 无 | 低 | ✅ **默认** |
| B payload 内嵌设备指纹（硬绑定） | 中 | 强 | **高**（换机=重买） | **高** | ❌ 拒绝 |
| C 软绑定（只提示不拦） | 低 | 无 | 低 | 低 | ⚠️ 无意义 |
| D 订阅短周期 + 到期降级 | 低 | 中 | 无 | 低 | ✅ **主防线** |

**推荐：A + D + 换机人工发新码 + 可选 B（P4 作为「企业/团队版」卖点）**。

**理由**：
1. **经济学**：¥60/年 的产品，硬 DRM 的工程投入 > 潜在漏损。真愿意共享的人本来就付不起；而误伤（换机/重装）的是真实付费用户，赶走一个损失 20 倍于一次共享。
2. **产品定位一致**：本产品核心承诺是「本地优先、不联网可用、不上传数据」。硬绑定必然要求联网激活，与承诺冲突。
3. **盗版门槛已足够高**：Ed25519 私钥在离线机器上，没有「注册机」的可行路径。真正威胁不是破解，而是「一码传给朋友」——属社会行为，靠条款和价格解决。
4. **兜底保留**：`revoke.json` 黑名单能处理「公开贴出激活码」这种最坏情况。

**重要澄清**：`core` 里已有的 `device` 表 + `VIP_DEVICE_LIMIT = 5` **不是许可绑定**，而是**每账户的 IMAP 设备注册表**（多设备同步态管理）。与「一张码能装几台机」无关。

**待修的语义缺陷**：当前 `register_device` 对所有用户都套用 `VIP_DEVICE_LIMIT`，即免费用户也是 5 台——这不是分级权益。建议一期采用「设备注册视为所有用户的基础能力（5 台/账户），VIP 权益文案不要把它写成差异化项」，避免在「VIP 只兑现一项」的时期再引入第二个分级点。

### 3.7 吊销机制（离线验签的现实解）

**硬事实**：已签发的码在用户机器上永远有效（除非到期）。任何「远程作废」都是假话。

**三级缓解**：

**① 时间维度收敛损失**（主防线）
- 月付 30 天、年付 365 天；到期后 `verify_license` 返回 `expired=true` → `effective_account_limit` 回落 5。
- **降级是软降级**：`add_account` 只在新增时拦截，**已有账户不会被删除、不会停止收发**。这一行为必须在 `terms.html` 与到期提醒邮件里写清。

**② 「灰名单」旁路：复用已有的自动更新通道下发 `revoke.json`**

```json
// https://jmail.cn/update/revoke.json   —— 与 latest.json 同目录
{
  "version": 1,
  "generated_at": 1766300000,
  "entries": ["a3f1c9d20b7e4418", "5c8e01b47f2a9d33"]
}
```

- 生成：运营在后台勾选 → `api/admin/build-revoke.php` 输出（`code_sha256` 前 16 hex）。1000 条 ≈ 19KB，gzip 后 8KB。
- 消费：App 在**用户主动检查更新**时顺带 GET（3s 超时，失败静默），缓存到 `data/revoke.json`；`verify_license` 增加一步：`sha256(code)[0:16]` 命中 → `valid=false`，文案「该激活码已被停用（可能因退款或共享），请联系客服」。
- **不破坏离线承诺**：拉取是可选的、纯下载、不上传任何东西；离线用户功能完全不受影响。

**③ 服务端信誉记录**：同一 `email` 反复退款、同一 `client_ip_hash` 批量下单 → 后台标红，转人工审核。

### 3.8 密钥轮换：用前缀版本化，不加 `kid` 字段

标准做法是 payload 加 `kid` 指向公钥表。但**payload 加字段需要 App 先发版支持**，且 `pro.rs` 的 serde 会因未知字段失败。

更优雅的做法是**利用已有的前缀版本化**：

```rust
pub const PREFIX_V1: &str = "JMAILVIP1";   // 当前生产
pub const PREFIX_V0: &str = "JMAILPRO1";   // 历史，继续接受（同公钥同 payload）
pub const ACCEPTED_PREFIXES: [&str; 2] = [PREFIX_V1, PREFIX_V0];

/// 公钥字典：前缀 → 公钥。轮换 = 新增一项 + 新前缀。
pub const PUBLIC_KEYS: &[(&str, &str)] = &[
    (PREFIX_V1, "<PROD_PUBKEY_B64>"),
    (PREFIX_V0, "<PROD_PUBKEY_B64>"),
    // 未来：(PREFIX_V2, "<NEW_PUBKEY_B64>"),
];
```

- 轮换流程：`keygen` 新钥 → 词典新增 `JMAILVIP2` → App 发版内置新旧两把 → 稳定 1 个版本后签发器切新前缀 → **旧前缀永不删除**。
- 避免了 payload schema 变更，也避免「用户手里的码突然不认」。

---

## 4. 支付与订单 ★

### 4.1 渠道现实（国内，2026 年）

| 渠道 | 所需资质 | 费率 | 结论 |
|---|---|---|---|
| 微信支付 Native | 企业/个体户执照 + **已备案网站** + 商户号 | 0.6% | 二期主力 |
| 支付宝当面付 | 个体户可申请；**需备案域名** | 0.6% | 二期主力 |
| **聚合支付**（虎皮椒/PayJS 等） | 个人可接入（借用其商户号） | 2%~3.5% | **一期过渡** |
| 第三方卡密（淘宝/爱发电） | 无 | 平台抽成 1%~5% | **一期预售** |
| 微信个人收款码 + 人工 | 无 | 0 | 一期兜底 |
| 商店 IAP | 开发者账号 | 15%~30% | 三期 |

**硬门禁**：页脚仍是 `ICP 备案号占位` → **官方微信/支付宝通道现在开不了**（申请时需填已备案的支付授权目录域名）。这不是选择，是约束。

### 4.2 推荐路径（三期渐进）

**一期（备案前）**：主通道聚合支付（2~3.5% 换「今天就能收钱」）+ 卡密兑换 + 人工兜底。

**关键设计：`PaymentProvider` 适配层**，渠道切换不改订单逻辑、不改前端：

```php
interface PaymentProvider {
    public function create(array $order): array;          // ['kind'=>'qr','payload'=>'weixin://...']
    public function verifyNotify(array $post, array $headers): NotifyResult;   // 验签失败必须抛异常
    public function query(string $orderNo): ?NotifyResult;                     // 回调丢失补偿
}
```

**二期**（备案 + 主体就位后）：微信 Native + 支付宝直连；聚合支付保留为备用通道（费率高的那条留着当熔断）。

**三期**：商店 IAP（收据验证后调同一套发码链）。

### 4.3 订单状态机

```
   [created] ──30min 未付──> [closed]
      │ 用户发起支付
      ▼
  [pending] ──渠道失败/取消──> [failed]
      │ 回调验签通过 + 金额匹配 + CAS 成功
      ▼
   [paid] ──> cron 签码成功（建 licenses 行，同事务）──> [fulfilled]
                                                            │ 用户申请/运营主动退
                                                            ▼
                                        [refund_pending] ──批准──> [refunded] ──> 码入吊销清单
```

**不变量（写进代码注释与测试）**：
1. `fulfilled` 是**不可逆**状态；退款不删除许可，只 `revoked_at` 打标 + 进黑名单。
2. `paid → fulfilled` 必须与 `INSERT licenses` 在同一事务（`BEGIN IMMEDIATE`），否则会出现「有码无订单」或「付款后卡在 paid」。
3. 金额校验：`NotifyResult.amountCents === orders.amount_cents`，不等则拒绝并告警（防「1 分钱买年卡」）。

### 4.4 回调幂等（三把锁）

1. **验签**：失败即 400 并记日志（绝不信未验签的入参）。
2. **状态机 CAS**：`UPDATE ... WHERE order_no=? AND status IN ('created','pending') AND amount_cents=?`。
3. **唯一索引**：`ux_orders_txn(provider, provider_txn_id)`，命中 UNIQUE 冲突即已处理，直接返回 success。

**回调补偿**：`api/admin/pay-recheck.php` 用 `provider->query(orderNo)` 主动查单，处理「回调丢失但用户已付款」。**这是必须有的功能**。

### 4.5 退款策略对已发码的影响

**核心矛盾**：码不能远程作废。

| 场景 | 政策 | 对码的处理 |
|---|---|---|
| 付款后未收到码（技术故障） | 全额退或补发 | 码不存在或已发但用户可见 → 补发新码 |
| 已发码，用户**从未激活** | 7 日内全额退 | `revoked_at` 打标 → 进 `revoke.json` |
| 已激活使用 | **不退**（虚拟商品，激活即消耗） | 不处理 |
| 订阅未到期要求比例退 | 不支持；改为「到期不续费」 | 不处理，自然到期 |
| 产品质量问题（权益未兑现） | 按剩余天数比例退，运营审批 | 打标 + 黑名单 |
| 未成年人误购 / 支付争议 | 全额退（避免投诉升级） | 打标 + 黑名单 |
| 渠道拒付（chargeback） | 强制退 | 打标 + 黑名单 + 拉黑 email |

**实现约束**：
- 退款**永不删除** `licenses` 行（否则无法对账），只写 `revoked_at`。
- 退款金额校验：`refunds.amount_cents <= orders.amount_cents - 已退金额`。
- 退款必须在渠道侧真实执行，本站只记录状态。
- `refund.html` 必须明确写「虚拟商品已激活不退」，这是争议处理的必备免责依据。

### 4.6 发票

一期：**不提供**（页脚写「如需发票请联系客服，将按实际可开具类型提供」）。二期：一般纳税人后接入电子发票服务。

---

## 5. 用户侧流程

### 5.1 正常链路（七步）

| # | 用户动作 | 页面 | 系统行为 | 失败兜底 |
|---|---|---|---|---|
| 1 | 看到 VIP 入口 | `jmail.cn` 导航 / `AccountWizard` 超限页 ⭐按钮 / App 设置页 VIP 卡 | 外链跳 `jmail.vip/pricing.html` | `openExternal` 失败 → 提示手动访问 |
| 2 | 选套餐下单 | `/pricing.html` | 未登录也可下单（只需邮箱） | 邮箱格式错→行内红字；频率超限→429 |
| 3 | 支付 | 内嵌二维码/跳转收银台 | `order/create` 落库 → 返回支付参数 | 30 分钟未付自动 closed |
| 4 | 支付成功 | 渠道回跳 `/order.html?no=JM...` | 轮询 `order/query`（2s×30）显示「正在生成激活码…」 | 60s 未 fulfilled → 「已收到付款，正在处理」+ 告警 |
| 5 | 收到码 | 邮件 + `/member.html#license` + `/order.html` | cron 签码 → `mail_queue` → 发送 | 邮件进垃圾箱 → 会员中心/订单查询自助取码 |
| 6 | 激活 | App → 设置 → VIP 激活 → 粘贴 | `verify_license_ffi` 本地验签 → 落 keystore → 上限 -1 | 见 5.2 |
| 7 | 验证生效 | 设置页显示「VIP 已激活」 | `effective_account_limit` 返回 -1 | **`AccountWizard` 需已改接** |

### 5.2 异常路径（必须逐条设计）

| 异常 | 用户看到 | 系统处理 | 自助出口 |
|---|---|---|---|
| **付款成功没收到码** | 订单页「处理中」 | `order/query` 无需登录可查；`paid` 超 10 分钟未 fulfilled → 后台告警 | `/order.html` 自助查询直接显示码 + 「一键催单」 |
| **码提示「格式不对」** | 「应为 JMAILPRO1.<payload>.<signature> 三段」（需文案 VIP 化） | — | `/activate.html` 排查表：检查空格/换行/邮件里的破折号；提供「一键复制」 |
| **提示「签名校验失败」** | 「码可能被篡改或不是本产品」 | 双前缀已接受，真实原因通常是复制不全 | 排查表：码长应 ~120 字符 |
| **提示「本构建未内置产品公钥」** | 专属文案 | **说明客户端是占位公钥构建**（当前所有已发布版本） | **上线前必须清零** |
| **提示「已于 X 过期」** | 当前文案是裸 unix 秒（需改成人话日期） | `expired=true` | `/renew.html` 一键续费 |
| **换机后旧码还能用吗** | — | 政策：一码可多机，**直接在新机激活** | `/activate.html` 明确写「无需解绑」 |
| **重复购买** | 订单页两条 | 检测「已有未到期许可」→ 提示「续费将叠加时长」 | `/renew.html` 显示叠加公式 |
| **续费后旧码显示旧到期日** | App 仍显示旧到期 | **正常**：App 只存一张码 | 「续费后请用新码再激活一次，会自动覆盖」 |
| **企业/团队批量采购** | — | 一期不支持；人工 `signer --mode cli` 生成 CSV | `/faq.html` 留联系方式 |

### 5.3 关键交互细节

- **码的展示**：等宽 `<code>` + 「复制」按钮（`navigator.clipboard`，失败回退 `execCommand`）+「显示/隐藏」切换（防肩窥）。
- **防重复点击**：按钮点击后立即 disable + 60s 冷却。
- **未登录下单的邮箱归属**：下单时若 email 已在 `users` 且未登录 → 仍允许；用户之后注册/登录同邮箱 → 自动关联历史订单。
- **到期提醒**：到期前 7/3/1 天 cron 发提醒；到期后发「已降级」说明（强调不删账户）。

---

## 6. 技术选型 ★

### 6.1 前端：继续纯静态 + 原生 JS ✅

| 方案 | 判断 |
|---|---|
| **A. 纯静态 + 原生 JS**（现状） | ✅ **采纳**（零构建零依赖，宝塔直接托管；`i18n.js`/`vip.css` 双主题已就绪） |
| B. Next.js（SSR/SSG） | ❌ 需 Node 运行时 + 常驻进程；20+ 页迁移成本 |
| C. Vite + React SPA | ❌ SEO 不友好（本产品靠自然搜索获客） |
| D. Astro | ⚠️ 备选（页面 > 25 个时再评估） |

**A 的工程化补丁**（去掉三个技术债）：
1. 抽出 `assets/vip-api.js`：统一 `fetch`、Bearer 注入、401 统一跳登录、错误码→中文映射。
2. 抽出 `assets/vip-form.js`：统一表单校验/提交态/防重复提交。
3. **CSRF 与幂等**：现有 API 全用 Bearer（`localStorage` 存 token），不受传统 CSRF 影响，**但要防 XSS 窃 token** → 加 CSP + 去掉内联脚本。

### 6.2 后端：继续 PHP 8.2 + SQLite ✅

| 方案 | 判断 |
|---|---|
| **A. PHP 8.2 + SQLite**（现状） | ✅ **采纳**（已上线验证；宝塔一键；运维成本≈0） |
| B. Node/Express | ❌ 新增运行时；与现状并存=两套会话/鉴权 |
| C. Go | ❌ 开发慢；重写已验证接口 |
| D. Rust（axum） | ⚠️ 仅用于签发器 |
| E. Serverless | ❌ 「国内可达性 + 支付回调固定 IP + 备案域名」三条全踩雷 |

**A 的迁移纪律**：手写轻量迁移器 `api/migrate.php`（读 `api/migrate/NNN_*.sql`，`schema_version` 表记录版本，事务包裹）。这是让 SQLite 长期可维护的最小成本方案。

### 6.3 签发器：必须 Rust，且必须独立

**必须复用的三个东西**：`LicensePayload` 结构体、`URL_SAFE_NO_PAD` 编码、`LICENSE_PREFIX`。**禁止**在 CLI 里重新定义 payload 结构——否则字段顺序/可选字段序列化差异会让所有码验签失败（`ring` 验的是原始字节，JSON 字节有一丝不同就废）。

**推荐直接抽轻 crate `jmail-license`**（只依赖 `ring`/`base64`/`serde`），由 `jmail-api` 与 CLI 共同依赖。它同时解决「Android/Harmony 侧只需许可代码」的分层问题。

```rust
// core/crates/jmail-license/src/lib.rs —— 许可码的唯一实现（约 120 行）
pub const PREFIX_V1: &str = "JMAILVIP1";
pub const PREFIX_V0: &str = "JMAILPRO1";
pub const ACCEPTED_PREFIXES: [&str; 2] = [PREFIX_V1, PREFIX_V0];
pub const ACCEPTED_TIERS: [&str; 2] = ["vip", "pro"];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LicensePayload {
    pub email: String,
    pub tier: String,
    pub issued_at: i64,
    pub expires_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bind: Option<String>,   // P4 可选软绑定
}

/// 编码 + 签名。**payload 序列化必须走 serde_json::to_vec，禁止手工拼字符串**。
pub fn sign(kp: &Ed25519KeyPair, payload: &LicensePayload, prefix: &str) -> String {
    let json = serde_json::to_vec(payload).expect("payload 序列化");
    let sig = kp.sign(&json);
    format!("{prefix}.{}.{}", URL_SAFE_NO_PAD.encode(&json), URL_SAFE_NO_PAD.encode(sig.as_ref()))
}

pub fn parse(code: &str) -> Result<(String, Vec<u8>, Vec<u8>), String> {
    let t = code.trim();
    let parts: Vec<&str> = t.split('.').collect();
    if parts.len() != 3 { return Err(format!("应为三段，实际 {} 段", parts.len())); }
    if !ACCEPTED_PREFIXES.contains(&parts[0]) {
        return Err(format!("前缀不是 {}（可能是别的产品）", ACCEPTED_PREFIXES.join("/")));
    }
    let p = URL_SAFE_NO_PAD.decode(parts[1].as_bytes()).map_err(|e| format!("payload base64 非法: {e}"))?;
    let s = URL_SAFE_NO_PAD.decode(parts[2].as_bytes()).map_err(|e| format!("签名 base64 非法: {e}"))?;
    Ok((parts[0].to_string(), p, s))
}

pub fn verify_with_key(code: &str, pubkey_b64: &str) -> Result<LicensePayload, String> {
    let (_pfx, payload_bytes, sig) = parse(code)?;
    let key = URL_SAFE_NO_PAD.decode(pubkey_b64.as_bytes()).map_err(|e| format!("公钥 base64 非法: {e}"))?;
    if key.len() != 32 { return Err(format!("公钥应为 32 字节，实际 {}", key.len())); }
    UnparsedPublicKey::new(&ED25519, &key)
        .verify(&payload_bytes, &sig)
        .map_err(|_| "签名校验失败（码可能被篡改或不属于本产品）".to_string())?;
    let p: LicensePayload = serde_json::from_slice(&payload_bytes)
        .map_err(|e| format!("payload 不是合法 JSON: {e}"))?;
    if !ACCEPTED_TIERS.contains(&p.tier.as_str()) {
        return Err(format!("档位 `{}` 不被接受", p.tier));
    }
    Ok(p)
}
```

### 6.4 部署形态（一期：宝塔直挂）

```
/www/wwwroot/
├── jmail.cn/                    静态 + 三个运营接口 + update/{latest.json,revoke.json}
├── jmail.vip/                   静态 12 页 + api/（PHP）
│   ├── api/{config,register,login,logout,me,captcha}.php      ← 已有
│   ├── api/{order,pay,license,redeem,refund,admin}/*.php       ← 新增
│   └── api/migrate/{001_vip_core.sql,...}                      ← 新增
└── jmail_vip_data/              0700 www:www（webroot 之外）
    ├── jmail_vip.db             SQLite WAL
    └── keys/                    0700 root:root（PHP 用户不可读）
        └── vip-signing.pk8.age  age 加密私钥

/etc/jmail-vip/
├── signer.env                   0600 root:root  ← age 解密口令
└── smtp.env                     0600 www:www    ← SMTP 凭据

/usr/local/bin/jmail-vip-signer  单二进制（musl 静态编译）
```

**一期只需一条 crontab**：

```cron
* * * * * root /usr/local/bin/jmail-vip-signer --mode batch \
    --db /www/wwwroot/jmail_vip_data/jmail_vip.db \
    --key /www/wwwroot/jmail_vip_data/keys/vip-signing.pk8.age \
    --queue-mail >> /var/log/jmail-vip/signer.log 2>&1
```

**选型结论一句话**：**站点留 PHP，发码用 Rust，密钥不上服务器路径可达，部署走宝塔，Docker 只在规模需要时再说。**

---

## 7. 安全设计

### 7.1 私钥保管验收项

- [ ] 仓库 `git grep -E 'BEGIN.*PRIVATE KEY'` = 0 命中（CI 断言）
- [ ] `.gitignore` 含 `*.pk8` `*.pem` `*.key` `jmail-keys/` `*.db-wal` `*.db-shm`
- [ ] 生产机私钥 `600 root:root`，目录 `700`，`nginx` 对 `keys/` 返回 404
- [ ] 静态加密（age/systemd-creds），口令不在任何 PHP 可读文件
- [ ] **两份异地备份**（加密 U 盘 + 纸面种子）
- [ ] 6 个月恢复演练记录
- [ ] 公钥指纹双人核对并归档

### 7.2 发码接口的鉴权与防刷

| 措施 | 说明 |
|---|---|
| 不监听 TCP | 只 `AF_UNIX`，`0660 root:www-data`。外部无法从网络触达 |
| 只信 DB | 入参只有 `order_id`；payload 字段全由签发器从 DB 读 |
| 状态白名单 | 只签 `status='paid' AND license_code IS NULL` |
| 幂等 | 同 `order_id` 二次请求返回首次结果 |
| 速率 | 单进程串行 + 每分钟最多 300 单 |
| 审计 | 每次签发写 `license_events` + syslog（不含明文码） |
| 一期 cron | 一期没有对外接口，攻击面 = 0（只有 root 能跑 cron） |

**入库侧防刷**（PHP）：

| 端点 | 限制 |
|---|---|
| `/api/register.php` | `rate_events` 表，1 小时 5 次 / 1 天 20 次 |
| `/api/login.php` | 10 分钟 5 次；连续失败 20 次锁该 email 1 小时 |
| `/api/order/create` | 1 小时 10 单；同 email 未支付订单 > 3 → 拒绝 |
| `/api/redeem.php` | 10 分钟 5 次；卡密连续错误 10 次 → 锁 IP 1 小时 |
| `/api/order/query` | 10 分钟 10 次（防枚举） |
| 全部 | 图形验证码下沉到「第 3 次起」再要求 |

### 7.3 许可码泄露后的缓解

| 形态 | 缓解 |
|---|---|
| 单张码被朋友拿去用 | 不处理（§3.6 决策） |
| 单张码被公开发到论坛 | 客服确认后入 `revoked_at` → `revoke.json`；给原主发新码 |
| 批量码泄露（DB 泄露） | 逐张打标 + 黑名单；同时切 `JMAILVIP2` 新前缀；对外公告并给受影响用户换码 |
| 码在邮件中泄露 | 邮件正文不写「可直接使用」；二期可改为「点击查看」需登录 |

### 7.4 日志与数据最小化

- **绝不**把明文码写入任何日志。nginx 对 vip 站的 `log_format` 不含 `$args`。
- API 响应统一 `Cache-Control: no-store`。
- 订单查询不区分「订单不存在」与「邮箱不匹配」，统一返回「未找到匹配订单」（防枚举）。
- 密码 `password_hash(PASSWORD_DEFAULT)`；二期加 `ARGON2ID`。
- token 服务端只存 `sha256`；30 天过期；改密码/登出全部失效。

### 7.5 官网自身防护（nginx 加固要点）

```nginx
limit_req_zone  $binary_remote_addr zone=vip_all:10m  rate=10r/s;
limit_req_zone  $binary_remote_addr zone=vip_api:10m  rate=3r/s;
limit_conn_zone $binary_remote_addr zone=vip_conn:10m;

server {
    limit_conn vip_conn 30;
    limit_req  zone=vip_all burst=30 nodelay;

    location ~* \.(css|js|png|webp|svg|woff2)$ { expires 7d; add_header Cache-Control "public, immutable"; }

    location ^~ /api/ {
        limit_req zone=vip_api burst=10 nodelay;
        add_header X-Content-Type-Options nosniff always;
        add_header X-Frame-Options DENY always;
        add_header Referrer-Policy no-referrer always;
        add_header Content-Security-Policy "default-src 'none'; frame-ancestors 'none'" always;
        location ~ \.php$ {
            try_files $uri =404;
            fastcgi_pass unix:/tmp/php-cgi-82.sock;
            include fastcgi.conf;
            fastcgi_param HTTP_AUTHORIZATION $http_authorization;   # Bearer 必需
        }
    }

    # 支付回调：只放行渠道 IP 段，且不限速（渠道会重试）
    location = /api/pay/notify.php {
        limit_req off;
        allow 203.0.113.0/24;   # 一期填聚合支付出口 IP
        deny  all;
        fastcgi_pass unix:/tmp/php-cgi-82.sock;
        include fastcgi.conf;
    }

    # 后台：IP 白名单 + Basic Auth
    location ^~ /admin/ {
        allow  <运营固定 IP>;
        deny   all;
        auth_basic           "Jmail VIP Admin";
        auth_basic_user_file /www/wwwroot/jmail_vip_data/htpasswd.admin;
    }

    # 私钥目录与敏感扩展
    location ~* /(keys|migrate)/ { return 404; }
    location ~* \.(db|sqlite3?|db-wal|db-shm|pk8|age|pem|key|log|bak|old|ini|sql|env|sh|htpasswd)$ { return 404; }
    location ~ /\.(?!well-known) { return 404; }
}
```

**前端 CSP**（所有 vip 页面 `<head>` 内）：

```html
<meta http-equiv="Content-Security-Policy"
      content="default-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline';
               script-src 'self'; connect-src 'self'; frame-ancestors 'none';
               base-uri 'none'; form-action 'self'">
```

> `script-src 'self'` 要求**去掉页面内联脚本**。现状 `index.html` 有内联主题切换脚本，需改成 `assets/theme-boot.js` 外链。这是本期唯一需要改动的既有页面结构。

**防爬**：安装包不在 vip 站（无大文件被爬价值）；价格与权益是公开信息（SEO 需要）；真正要防的是①卡密枚举（限流）②订单号枚举（双因子+限流）③后台（IP 白名单）。**不引入 WAF/滑块**（成本 > 收益）。

---

## 8. 实施计划

### 8.1 分期与交付物

| 期 | 时间（假设 12-15 启动） | 交付物 | 验收门禁 | 阻塞依赖 |
|---|---|---|---|---|
| **P0 密钥与代码收口** | 12-15 ~ 12-17（3 天） | ①`jmail-license` 轻 crate ②`gen-vip-keypair` 生成生产密钥对 + 公钥入仓 ③`pro.rs`→`vip.rs` 改名（双前缀 + tier 白名单 + `vip:license` 双读）④`jmail-vip-signer` CLI ⑤三端各验一张真码 | `cargo test --workspace` 全绿；**同一个码在三端均激活成功**；`git grep PLACEHOLDER` = 0；私钥未入仓 | 无（可立即开工） |
| **P1 能收钱（人工发码）** | 12-18 ~ 12-22（5 天） | ①建表迁移 ②`pricing/order/activate/faq` 四页 ③`order/create` + 订单查询 ④聚合支付或收款码 + 人工置 paid ⑤`admin` 最小后台 ⑥`vip_level` 默认值修正 | 真实小额（¥1 测试价）走通全链 | ①聚合支付账号（1~3 天）②SMTP 凭据 |
| **P2 自动发货** | 12-23 ~ 12-30（7 天） | ①支付回调（验签+幂等+CAS）②`pay-recheck` 补偿 ③`mail_queue` ④`member.html` 三 tab ⑤`/redeem.html` ⑥`/renew.html` | 回调重复 10 次仅发货 1 次；关页面不影响发货；金额篡改被拒 | 聚合支付回调配置 |
| **P3 售后与治理** | 12-31 ~ 2027-01-08（8 天） | ①`/refund.html` + 退款流 ②`revoke.json` + App 侧消费 ③换机/重发流程 ④`/terms.html` ⑤后台审计 ⑥落库限流 | 退款后 `revoke.json` 命中；App 检查更新后码被判停用；限流清 cookie 不再绕过 | 无 |
| **P4 三端补齐** | 2027-01-09 ~ 01-20 | ①Windows `AccountWizard` 改接 `effectiveAccountLimit` ②Android/Harmony VIP 激活 UI + 到期提示 ③可选硬绑定 ④设备数分级 | 三端激活后第 6 个账户可加；到期降级不删账户 | App 发版窗口 |
| **P5 合规与直连** | 备案 + 主体就位后 | ①ICP 备案号上页脚 ②微信 Native + 支付宝直连 ③电子发票 ④MySQL 迁移（如需） | 支付成功率 > 95%；对账差异 = 0 | **ICP 备案 · 营业执照 · 商户号审核 1~2 周（均外部）** |

### 8.2 外部依赖清单（会卡住进度的）

| # | 依赖 | 影响期 | 提前量 | 现状 |
|---|---|---|---|---|
| E1 | **个体工商户/公司主体** | P5 | 注册 5~15 工作日 | 未见记录，需确认 |
| E2 | **ICP 备案** | P5 | 20~30 工作日 | 页脚仍是占位 → **未完成** |
| E3 | 聚合支付账号 | P1 | 1~3 天 | 未开通 |
| E4 | SMTP / 邮件推送 | P2 | 即时（QQ 邮箱授权码可起步） | 未配置 |
| E5 | 微信/支付宝商户号 | P5 | 审核 1~2 周（需 E1+E2） | 未申请 |
| E6 | 客服邮箱（`support@jmail.vip`） | P1 | 即时 | 占位 |
| E7 | 软著 | P5 | 30~60 工作日 | 未办理 |

### 8.3 风险与对策

| 风险 | 概率 | 对策 |
|---|---|---|
| 备案拖延导致官方支付长期不可用 | 高 | 一期聚合支付先跑；把「费率差」当获客成本 |
| 聚合支付服务商跑路/风控 | 中 | 适配层已隔离；准备 2 家备用 + 卡密 + 人工；**每日自动对账** |
| 公钥替换漏发版 → 用户拿到占位构建 | 中 | 发布门禁加断言 `grep -c PLACEHOLDER vip.rs == 0` |
| 「付款成功没收到码」集中爆发 | 中 | `/order.html` 自助查询 + 自动催单 + `paid` 停留 > 10 分钟告警 |
| 「VIP 只兑现不限账户数」被质疑虚假宣传 | 中高 | 文案纪律（§2.3）；权益表逐项标注；定价页明确「当前核心权益为不限账户数」 |
| SQLite 写冲突 | 低 | WAL + `busy_timeout=5000` + `BEGIN IMMEDIATE` 短事务 |
| 私钥丢失 | 低 | 双异地备份 + 6 个月恢复演练 + 前缀轮换方案已就绪 |

---

## 9. 与现有代码的衔接点

### 9.1 文件级改动清单

| 文件 | 动作 | 具体内容 | 风险 |
|---|---|---|---|
| `core/crates/jmail-license/`（新） | **新增 crate** | `LicensePayload`/`sign`/`parse`/`verify_with_key`/前缀与档位白名单 | 低 |
| `core/crates/jmail-api/src/pro.rs` | **改名 → `vip.rs`** | ①实现搬到 `jmail-license`，本文件仅 re-export + 内置公钥 ②`PRODUCT_PUBLIC_KEY_B64` → `PRODUCT_VIP_PUBLIC_KEY_B64`（**值必须替换**）③`LICENSE_PREFIX` → `PREFIX_V1`，接受 `PREFIX_V0` ④tier 白名单 ⑤错误文案 VIP 化 | **高**：前缀文案变更影响 8 条单测断言 |
| `lib.rs:5834` | 改 | `PRO_LICENSE_KEY = "pro:license"` → `VIP_LICENSE_KEY = "vip:license"`；**新增双读**：先读新 key，空则回退旧 key | **高**：不做双读 → 已激活用户静默掉档 |
| `lib.rs:5838-5900` FFI | **名字不变** | 5 个函数全保留（UniFFI 重生成会波及 Android Kotlin 绑定 5000+ 行，改名零收益） | 低 |
| `commands.rs:2807+` | 微改 | 注释「Pro」→「VIP」；**函数名不动** | 低 |
| **`AccountWizard.tsx:48`** | **必修** | `overLimit = accounts.length >= FREE_ACCOUNT_LIMIT` → 改用 store 新增的 `effectiveLimit`（启动时拉一次，激活/解除后刷新） | **高**：不改则 VIP 激活后 UI 仍拦第 6 个账户 |
| `AccountWizard.tsx:139-148` | 文案 | 「⭐ 前往 jmail.vip 了解 Pro」→「⭐ 了解 VIP 会员」 | 低 |
| `store.ts` | 新增 | `effectiveLimit: number`（默认 5）+ `refreshVipState()` action | 中 |
| `i18n*` | 新增键 | `vip.title`/`vip.activated`/`vip.expired`/`vip.limitHint`，中英双语 | 低 |
| `android/` `harmony/` | P4 | 调 `effectiveAccountLimit`；加激活页 | 中 |
| `website-vip/api/config.php` | **必修** | `vip_level` 默认 `'vip'` → `'free'` | **高**：注册即会员 |
| `website-vip/api/*.php` | 新增 | `order/*` `pay/*` `license/*` `redeem` `refund` `admin/*` `migrate.php` | 中 |
| `website-vip/*.html` | 改造 4 + 新增 8 | 见 §2.2 | 中 |
| `website-vip/deploy/jmail.vip.conf` | 追加 | §7.5 的限速/安全头/后台白名单/敏感扩展 | 中（改后必 `nginx -t`） |
| `website/`（jmail.cn） | 小改 | 导航加 VIP 外链（11 页）、`pro.html` → 301、`download.html` 底部引导、`sitemap.xml`、新增 `update/revoke.json` | 中 |
| `scripts/gen-vip-keypair.ps1` | 新增 | 调 `jmail-vip-signer keygen` | 低 |
| `.gitignore` | 追加 | `*.pk8` `*.pem` `*.key` `jmail-keys/` `*.db-wal` `*.db-shm` | 低 |

### 9.2 许可码改名的精确影响面

| 位置 | 现状 | 目标 |
|---|---|---|
| 前缀常量 | `LICENSE_PREFIX = "JMAILPRO1"` | `PREFIX_V1 = "JMAILVIP1"` + `PREFIX_V0 = "JMAILPRO1"` 双接受 |
| 格式错误文案（`pro.rs:97`） | 「应为 `JMAILPRO1.<payload>.<signature>` 三段」 | 「应为 `JMAILVIP1.<payload>.<signature>` 三段」 |
| 前缀错误文案（`pro.rs:102`） | 「激活码前缀不是 JMAILPRO1」 | 「激活码前缀不是 JMAILVIP1（旧版 JMAILPRO1 码仍可激活）」 |
| 档位错误文案（`pro.rs:155`） | 「本版只认 `pro`」 | 「本版只认 `vip`（旧版 `pro` 码仍可激活）」 |
| 成功/过期文案 | `exp` 是裸 unix 秒 | **格式化**为 `到期 2027-12-15`（UTC+8） |
| 单测（8 条） | 断言含 `JMAILPRO1`/`pro` | 跟随更新；**新增 2 条**：①旧前缀仍验签通过 ②tier=`pro` 仍接受 |
| keystore key | `"pro:license"` | `"vip:license"`（双读兼容） |

### 9.3 公钥替换流程（发布门禁）

```
1. 受控机器：jmail-vip-signer keygen --out-dir <仓库外路径> --encrypt
2. 记录 FINGERPRINT.txt（双人核对：一人念、一人核）
3. 公钥 b64 粘进 vip.rs 的 PUBLIC_KEYS 与 PRODUCT_VIP_PUBLIC_KEY_B64
4. cargo test -p jmail-license -p jmail-api    ← 必须全绿
5. 自检：signer sign --email selfcheck@jmail.vip --days 1 --quiet
        → 用 App 真机激活该码 → 必须成功
6. 发版门禁（扩展 verify-version-sync.ps1）：
   - grep -c "PLACEHOLDER" vip.rs  == 0
   - grep -c "JMAILPRO1"  同上（应只剩兼容常量 1 处）
   - cargo test --workspace 全绿
   - 三端构建产物各激活一张自检码
7. 私钥备份：加密 U 盘 + 纸面种子，分别存放；归档 docs/vip-key-fingerprint.md
```

### 9.4 三端差异与 P4 收尾要点

| 端 | 现状 | P4 要做 |
|---|---|---|
| Windows | 激活 UI 完整（`VipCard`），命令全注册 | 仅修 `AccountWizard` 的 `overLimit` 判据 + store 加 `effectiveLimit` |
| Android | `freeAccountLimit` 已导出但未调用；无 VIP UI | 新增「设置 → VIP」页（复用三态：未激活/已激活/已过期）；账户计数改用 `effectiveAccountLimit` |
| HarmonyOS | NAPI 只导出 `freeAccountLimit` | ①先补 `effectiveAccountLimit` 的 NAPI 导出 ②ArkTS 侧 VIP 页 ③`JmailRepository` 加方法 |

**到期降级的三端统一文案**（必须写在 i18n 里）：
> 「你的 VIP 已于 2027-12-15 到期。已有 8 个账户**继续正常使用**，但暂时无法新增账户。续费后立即恢复不限。→ 续费」

---

## 10. 附录

### 10.1 API 定义（全部 JSON + `Cache-Control: no-store`）

| 方法 | 路径 | 鉴权 | 入参 | 出参 |
|---|---|---|---|---|
| POST | `/api/order/create` | 无/Bearer | `{plan_code, email?, coupon?}` | `{ok, order_no, amount_cents, pay:{kind,qr_text?,pay_url?}, expires_in}` |
| GET | `/api/order/query` | 无 | `?no=&email=` | `{ok, order:{no,status,amount_cents,plan_code}, license?:{code,expires_at}}` |
| POST | `/api/order/close` | 无 | `{no,email}` | `{ok}` |
| POST | `/api/pay/notify.php` | 渠道签名 | 渠道原始表单 | `success` / `fail` |
| GET | `/api/license/mine` | Bearer | — | `{ok, licenses:[...]}` |
| POST | `/api/license/resend` | Bearer | `{license_id}` | `{ok}` |
| POST | `/api/license/rebind` | Bearer | `{license_id, reason}` | `{ok, new_license?}` |
| POST | `/api/redeem` | 无+验证码 | `{code, email}` | `{ok, license:{code,expires_at}}` |
| POST | `/api/refund/apply` | Bearer | `{order_no, reason}` | `{ok, refund_id}` |
| GET | `/admin/` | Basic+IP | — | 后台页 |
| POST | `/admin/api/order/mark-paid` | Basic+IP | `{no, provider_txn_id}` | `{ok}` |
| POST | `/admin/api/license/issue` | Basic+IP | `{order_no, days?}` | `{ok, code}` |
| POST | `/admin/api/license/revoke` | Basic+IP | `{license_id, reason}` | `{ok}` |
| POST | `/admin/api/revoke/build` | Basic+IP | — | `{ok, count, url}` |

**统一响应外壳**：`{ok: bool, msg: string, ...}`。**错误码**：400/401/403/404/409/422/429/500。

### 10.2 `revoke.json` 与 App 侧消费（P3）

```rust
pub fn is_revoked(code: &str, revoke_entries: &[String]) -> bool {
    let h = hex16(&sha256(code.as_bytes()));
    revoke_entries.iter().any(|e| e.eq_ignore_ascii_case(&h))
}
```

调用点：`verify_license()` 验签通过后插入一次检查 → 命中则 `valid=false, message="该激活码已被停用（可能因退款或共享），请联系客服"`。

### 10.3 上线前检查清单（P1 放行门禁）

- [ ] 生产密钥对已生成，公钥入仓，`PLACEHOLDER` 零残留，指纹双人核对归档
- [ ] 私钥 `600 root:root`，目录 `700`，`/keys/` nginx 404，两份异地备份完成
- [ ] 同一个码在 Windows / Android / HarmonyOS 三端激活成功
- [ ] Windows：VIP 激活后能加第 6 个账户（`AccountWizard` 已改接）
- [ ] 旧 keystore key `pro:license` 双读生效
- [ ] `users.vip_level` 默认 `'free'`（新注册用户 `me.php` 返回 `free`）
- [ ] 迁移脚本可重复执行（幂等），`schema_version` 表就位
- [ ] 小额真实支付走通全链
- [ ] 重复回调 10 次仅 1 张码；关浏览器不影响发货
- [ ] 金额篡改被拒
- [ ] `paid` 停留 > 10 分钟触发告警
- [ ] `/order.html` 未登录可查码
- [ ] `nginx -t` 通过，多站点零影响
- [ ] 全站文案「Pro」零残留（除代码标识符与兼容提示）；权益项逐条标注交付状态
- [ ] `git grep -E 'BEGIN.*PRIVATE KEY'` = 0

### 10.4 待拍板清单（建议值已给，供决策者确认）

| # | 议题 | 建议 | 备选 |
|---|---|---|---|
| 1 | 首发定价 | 沿用草案：年 ¥60（首年 ¥48）/ 月 ¥12 / 买断 ¥198（首年 ¥148）/ 学生 ¥30 | 首年降价拉新；或全线上调 20% |
| 2 | 一期支付通道 | 聚合支付 + 卡密 + 人工兜底 | 只做卡密（最保守）；或只做人工（最慢） |
| 3 | 商家主体 | 个体工商户（成本最低，可开微信/支付宝商户号） | 有限公司（便于开票/软著/融资） |
| 4 | 是否保留「月付」 | 保留（12 元档是转化漏斗低门槛入口） | 取消月付（减少退款与续费客服） |
| 5 | 退款窗口 | 未激活 7 日全退；已激活不退 | 3 日；或一律不退 |
| 6 | 是否启用 P4 硬绑定 | 不启用（仅保留字段能力） | 作为「企业版」卖点启用 |
| 7 | 设备数分级 | 方案甲：设备注册为所有用户基础能力，不写入 VIP 权益 | 方案乙：免费 2 台 / VIP 5 台（需 core+三端改动） |

---

**一句话总结**：离线 Ed25519 验签已经把「授权系统」压缩成「一个只信数据库的签名器 + 一本钱码账 + 一套站点」，所以本方案的核心不是加服务，而是**把服务减到只剩不可省的三件事，并且让 web 层在架构上永远拿不到造码能力**。真正的工作量不在后端，在三件容易被忽略的事上：**公钥必须在发第一张码之前冻结、Windows 的 UI 判据必须改接 `effective_account_limit`、官网文案必须逐项标注权益兑现状态**。
