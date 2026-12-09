/**
 * libjmail_core_ohos.so Node-API 类型声明（M3 W1~W2）。
 * 与 harmony/rust/jmail-core-ohos/src/lib.rs napi_register_module_v1 导出面一一对应。
 * ID 全部 number（同源 SQLite rowid，D-24 口径）；DTO 为 JSON 字符串（ArkTS 侧 JSON.parse）。
 */

export const init: (dataDir: string, masterPassword?: string) => Promise<string>;
export const keystoreKind: () => Promise<string>;
export const apiVersion: () => Promise<string>;
export const freeAccountLimit: () => Promise<number>;
export const testConnection: (cfgJson: string, secret: string) => Promise<string>;
export const addAccount: (cfgJson: string, secret: string) => Promise<number>;
export const listAccounts: () => Promise<string>;
export const listFolders: (accountId: number) => Promise<string>;
export const listThreads: (accountId: number, folderId?: number, offset?: number, limit?: number) => Promise<string>;
export const listThreadsCount: (accountId: number, folderId?: number) => Promise<number>;
export const listThreadMessages: (threadId: number, offset?: number, limit?: number) => Promise<string>;
export const getMessage: (messageId: number) => Promise<string>;
export const searchThreads: (query: string, offset?: number, limit?: number, accountId?: number) => Promise<string>;
export const searchThreadsCount: (query: string, accountId?: number) => Promise<number>;
export const saveDraft: (composeJson: string) => Promise<number>;
export const sendMail: (composeJson: string, attachmentsJson?: string) => Promise<string>;
export const processOutbox: (accountId: number, maxItems?: number) => Promise<number>;
export const syncAccount: (accountId: number, callback: (progressJson: string) => void) => Promise<string>;
export const setMessageFlags: (messageId: number, flags: number) => Promise<string>;
export const moveMessage: (messageId: number, targetFolderId: number) => Promise<string>;
export const markFolderRead: (folderId: number) => Promise<string>;
export const cancelSync: (accountId: number) => Promise<boolean>;
export const isSyncing: (accountId: number) => Promise<boolean>;
/** LB 探针线：NAPI 符号作用域取证 ROUND2（同步；返回 verdict 代码 0~3，证据全文走 hilog JPROBE）。 */
export const jprobeRun: () => number;
