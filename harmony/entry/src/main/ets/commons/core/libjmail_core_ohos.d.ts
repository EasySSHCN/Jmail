/**
 * libjmail_core_ohos.so Node-API 类型声明（M3 W1~W2 + core-cap 扩充 + VIP 许可）。
 * 与 harmony/rust/jmail-core-ohos/src/lib.rs napi_register_module_v1 导出面一一对应。
 * ID 全部 number（同源 SQLite rowid，D-24 口径）；DTO 为 JSON 字符串（ArkTS 侧 JSON.parse）。
 *
 * ⚠ **本文件是手写镜像**（hvigor API 26 不校验 .so 类型，没有生成器）：改
 * `harmony/rust/jmail-core-ohos/src/lib.rs` 的 `export_fn(...)` 名字/参数/返回类型，**必须同步改这里**，
 * 否则 ArkTS 侧拿到的是编译期「合法」、运行期 undefined 的接口（`.so` 里没有该符号）。
 * 反向同理：这里声明了而 Rust 未导出 = 调用期 TypeError（UI 只会看到 core 报错原文）。
 */

export const init: (dataDir: string, masterPassword?: string) => Promise<string>;
export const keystoreKind: () => Promise<string>;
export const apiVersion: () => Promise<string>;
export const freeAccountLimit: () => Promise<number>;
/**
 * VIP：验签（只验不存）。返回**扁平对象**，不是 JSON 字符串（Rust 侧展开 payload）。
 * - `email` / `expiresAt`：取自 payload；无 payload（格式错/验签失败）为 null。
 * - `expiresAt`：**unix 秒**；null 有两义 —— 无 payload，或永久（`valid === true && expiresAt === null`）。
 * - `message`：core 原文（含人话到期日），UI 直接展示，不自造文案。
 */
export const verifyLicense: (code: string) => Promise<{
  valid: boolean;
  message: string;
  expired: boolean;
  email: string | null;
  expiresAt: number | null;
}>;
/** VIP：激活（验签通过才写 keystore）；返回形状同 verifyLicense。 */
export const activatePro: (code: string) => Promise<{
  valid: boolean;
  message: string;
  expired: boolean;
  email: string | null;
  expiresAt: number | null;
}>;
/** VIP：当前状态（读 keystore + 验签；无码 → valid=false，message「未激活 VIP」）。 */
export const proStatus: () => Promise<{
  valid: boolean;
  message: string;
  expired: boolean;
  email: string | null;
  expiresAt: number | null;
}>;
/** VIP：解除激活（清 vip:license 与旧 pro:license；成功 resolve "ok"）。 */
export const deactivatePro: () => Promise<string>;
/** 有效账户上限：-1 = 不限（VIP 已激活），否则为免费档上限（当前 5）。 */
export const effectiveAccountLimit: () => Promise<number>;
/**
 * S11 §11.5④：撤销清单消费。壳侧把拉到的 revoke.json **原文**按标准 base64 传入
 * （ArkTS http 只给 string，二进制安全走 base64 桥）；解析/验签/合并全在 core。
 * 网络失败/404 时 ArkTS 侧不调用本方法（保留旧表，§11.3.7 非 fail-closed）。
 */
export const applyRevokeManifest: (bodyB64: string) => Promise<{
  accepted: boolean;
  generation: number;
  entries: number;
  reasonCode: string;
}>;
/**
 * 移动端 OTA 清单 raw Ed25519 验签（Jmail/docs/ota-mobile-manifest.md）。
 * - dataB64：manifest.json 精确响应字节（标准 base64）；sigB64：64 字节 raw 签名；
 *   pubkeyB64：32 字节 raw 公钥（空串 = core 内置生产公钥，传别的值仅测试用）。
 * - 长度不符 / 验签失败 → resolve(false)（不 reject）；base64 非法 → reject。
 */
export const verifyOtaSignature: (dataB64: string, sigB64: string, pubkeyB64: string) => Promise<boolean>;
export const testConnection: (cfgJson: string, secret: string) => Promise<string>;
export const addAccount: (cfgJson: string, secret: string) => Promise<number>;
export const listAccounts: () => Promise<string>;
/** 删除账户（R-20261214-002）：purge=true 硬删本机（不影响服务器邮件），resolve AccountDeleteReport JSON。 */
export const deleteAccount: (accountId: number, purge?: boolean) => Promise<string>;
export const listFolders: (accountId: number) => Promise<string>;
export const listThreads: (accountId: number, folderId?: number, offset?: number, limit?: number) => Promise<string>;
export const listThreadsCount: (accountId: number, folderId?: number) => Promise<number>;
export const listThreadMessages: (threadId: number, offset?: number, limit?: number) => Promise<string>;
export const getMessage: (messageId: number) => Promise<string>;
export const searchThreads: (query: string, offset?: number, limit?: number, accountId?: number) => Promise<string>;
export const searchThreadsCount: (query: string, accountId?: number) => Promise<number>;
/** R-20261221-003「会话聚合开关」off 态：逐封平铺（行身份 = message.id） */
export const listThreadsFlat: (accountId: number, folderId?: number, offset?: number, limit?: number) => Promise<string>;
export const listThreadsFlatCount: (accountId: number, folderId?: number) => Promise<number>;
export const searchThreadsFlat: (query: string, offset?: number, limit?: number, accountId?: number) => Promise<string>;
export const searchThreadsFlatCount: (query: string, accountId?: number) => Promise<number>;
export const saveDraft: (composeJson: string) => Promise<number>;
/** 草稿就地更新（同 id 覆盖 subject/正文/to/cc/bcc/scheduledAt/encrypt；草稿不存在 → reject） */
export const updateDraft: (draftId: number, composeJson: string) => Promise<number>;
/** 草稿清单（DraftRecord[] JSON；正文/收件人已由核心自 blob+JSON 还原，R-20261211-008） */
export const listDrafts: (accountId: number) => Promise<string>;
/** 删除草稿（幂等：已不存在也 resolve） */
export const deleteDraft: (draftId: number) => Promise<string>;
export const sendMail: (composeJson: string, attachmentsJson?: string) => Promise<string>;
export const processOutbox: (accountId: number, maxItems?: number) => Promise<number>;
export const syncAccount: (accountId: number, callback: (progressJson: string) => void) => Promise<string>;
export const setMessageFlags: (messageId: number, flags: number) => Promise<string>;
export const moveMessage: (messageId: number, targetFolderId: number) => Promise<string>;
export const markFolderRead: (folderId: number) => Promise<string>;
export const cancelSync: (accountId: number) => Promise<boolean>;
export const isSyncing: (accountId: number) => Promise<boolean>;

// ── core-cap 新增（12 项能力）────────────────────────────────────────────────

/** ① IDLE：启动实时通道（内部 spawn；false = 已在运行） */
export const startIdle: (accountId: number) => Promise<boolean>;
/** ① IDLE：停止实时通道（false = 本未运行） */
export const stopIdle: (accountId: number) => Promise<boolean>;
/** ① IDLE：通道是否仍在运行（自然退出 → false） */
export const isIdleRunning: (accountId: number) => Promise<boolean>;
/** ② 按需取正文：header_only 时补拉一次并落库；`"null"` = 邮件不存在 */
export const getMessageBody: (messageId: number) => Promise<string>;
/** ③ 图片代理：http/https，≤10MB / 15s，返回 base64 字节 */
export const fetchRemoteImage: (url: string) => Promise<string>;
/** ④ 备份：生成 zip（jmail.db + blobs/ + manifest.json），返回备份包路径 */
export const backup: (dir: string) => Promise<string>;
/** ④ 恢复：同 schema 校验，失败回滚（RestoreReport JSON） */
export const restore: (zipPath: string) => Promise<string>;
/** ⑤ 导出 EML：messageIdsJson = "[1,2]"；返回写出的文件路径 JSON 数组 */
export const exportEml: (messageIdsJson: string, dir: string) => Promise<string>;
/** ⑤ 导出 MBOX：返回条数 */
export const exportMbox: (folderId: number, path: string) => Promise<number>;
/** ⑥ 标签清单（LabelRecord[] JSON） */
export const listLabels: (accountId: number) => Promise<string>;
/** ⑥ 新建标签（同名幂等；LabelRecord JSON） */
export const createLabel: (accountId: number, name: string, color?: string) => Promise<string>;
/** ⑥ 删除标签（返回清除的关联数） */
export const deleteLabel: (labelId: number) => Promise<number>;
/** ⑥ 整封覆写标签集（labelIdsJson = "[1,2]"；空数组 = 清空） */
export const setMessageLabels: (messageId: number, labelIdsJson: string) => Promise<number>;
/** ⑥ 某封邮件的标签 id（number[] JSON） */
export const messageLabels: (messageId: number) => Promise<string>;
/** ⑥ 按标签列邮件（MessageRecord[] JSON） */
export const listMessagesByLabel: (labelId: number, offset?: number, limit?: number) => Promise<string>;
/** ⑦ 稍后处理：until = UTC epoch ms（到期前从会话列表隐藏） */
export const snoozeThread: (threadId: number, until: number) => Promise<string>;
/** ⑦ 取消稍后处理（立即回归） */
export const unsnoozeThread: (threadId: number) => Promise<string>;
/** ⑦ 稍后处理清单（SnoozeRecord[] JSON） */
export const listSnoozed: () => Promise<string>;
/** ⑩ 冲突清单（ConflictRecord[] JSON） */
export const listConflicts: (offset?: number, limit?: number) => Promise<string>;
/** ⑩ 冲突裁决：keepLocal=true 保本地（重推），false 保远端（丢弃本地意图） */
export const resolveConflict: (opId: number, keepLocal: boolean) => Promise<boolean>;
/** ⑪ 身份清单（IdentityRecord[] JSON） */
export const listIdentities: (accountId: number) => Promise<string>;
/** ⑪ 新建/更新身份（identityJson camelCase；IdentityRecord JSON） */
export const upsertIdentity: (identityJson: string) => Promise<string>;
/** ⑪ 删除身份 */
export const deleteIdentity: (identityId: number) => Promise<string>;
/** ⑫ 定时发送（scheduledAt = UTC epoch ms；SendReceipt JSON） */
export const scheduleSend: (composeJson: string, scheduledAt: number) => Promise<string>;
/** ⑫ 撤销定时发送（draftId 优先按 outbox id，回退按草稿 id） */
export const cancelScheduled: (draftId: number) => Promise<boolean>;
/** ⑫ 待投递定时清单（ScheduledRecord[] JSON） */
export const listScheduled: () => Promise<string>;
/** 附件字节直出：返回 JSON `{ name, mime, size, base64 }`（阅读页附件条） */
export const getAttachment: (messageId: number, attachmentId: number) => Promise<string>;
/** 过滤规则清单（accountId 缺省/0 = 全局 + 各账号；RuleRecord[] JSON） */
export const listRules: (accountId?: number) => Promise<string>;
/** 新建规则（ruleJson：{accountId,name,priority,trigger,conditions[],actions[],stopProcessing}） */
export const createRule: (ruleJson: string) => Promise<string>;
/** 更新规则（ruleId + ruleJson，字段语义同 createRule） */
export const updateRule: (ruleId: number, ruleJson: string) => Promise<string>;
/** 删除规则 */
export const deleteRule: (ruleId: number) => Promise<string>;
/** 规则启停开关（enabled 缺省 = true；true = 已切换） */
export const setRuleEnabled: (ruleId: number, enabled: boolean) => Promise<boolean>;

/** 项目负责人 探针线：NAPI 符号作用域取证 ROUND2（同步；返回 verdict 代码 0~3，证据全文走 hilog JPROBE）。 */
export const jprobeRun: () => number;

// ── 匿名设备统计上报（R-20261214-004 · 0.8.22 批次；fail-silent，全部逻辑在 core stats.rs）──
/** 开关（关 ⇒ core 立即清空队列且不外发一字节）。 */
export const statsSetEnabled: (enabled: boolean) => Promise<string>;
/** 开关当前状态。 */
export const statsEnabled: () => Promise<boolean>;
/** 本机匿名设备 ID（32 hex，本地随机，与账户数据零关联）。 */
export const statsAnonId: () => Promise<string>;
/** 记录统计事件（fieldPairs 交替 k,v 对；白名单在 core stats.rs 内）。 */
export const statsReportEvent: (fieldPairs: string[]) => Promise<boolean>;
/** 刷新离线队列：返回本轮成功条数（-1 = 开关关闭）。 */
export const statsFlush: () => Promise<number>;
