// Windows 托盘未读态（相关改进）纯逻辑——设计 §1.1 / §2.2。
// 未读口径：各账号「收件箱」未读数之和。收件箱判定：
//   1) specialUse === "inbox"（且可选）；
//   2) specialUse 缺失（null/空）时回退 remoteName.trim().toUpperCase() === "INBOX"。
// 只做本地计算（listFolders + folder_unread_counts），不新增 core 接口。
import { translate, type Lang } from "./i18n";

export interface TrayAccountLike {
  id: number;
  email?: string;
}

export interface TrayFolderLike {
  id: number;
  accountId?: number;
  remoteName: string;
  specialUse: string | null;
  /** false = \Noselect 虚拟容器（不可选，不计入收件箱） */
  isSelectable?: boolean;
}

export type FolderUnreadMap = Readonly<Record<number, number>>;

export const TRAY_UNREAD_TOOLTIP_KEY = "tray.unreadTooltip";

function nonNegativeCount(v: unknown): number {
  const n = typeof v === "number" ? v : Number(v);
  return Number.isFinite(n) && n > 0 ? Math.floor(n) : 0;
}

function normalizedSpecialUse(folder: TrayFolderLike): string {
  return typeof folder.specialUse === "string" ? folder.specialUse.trim().toLowerCase() : "";
}

/** 是否收件箱（设计口径：specialUse == "inbox"，缺失时回退 remoteName == INBOX） */
export function isInboxFolder(folder: TrayFolderLike): boolean {
  if (folder.isSelectable === false) return false;
  const su = normalizedSpecialUse(folder);
  if (su) return su === "inbox";
  return typeof folder.remoteName === "string" && folder.remoteName.trim().toUpperCase() === "INBOX";
}

/** 账号的收件箱文件夹（找不到 = null；不误报其它文件夹）。
 *  重复口径对齐 store.normalizeFolders：同 specialUse 取首个 / 当前选中夹优先；
 *  specialUse 缺失的 remoteName=INBOX 回退仅在无显式 inbox 时生效（同为零/首个/选中优先）。 */
export function findInboxFolder<T extends TrayFolderLike>(
  folders: readonly T[],
  selectedFolderId?: number | null,
): T | null {
  if (!Array.isArray(folders)) return null;
  const usable = folders.filter((f) => f && isInboxFolder(f));
  if (usable.length === 0) return null;
  const explicit = usable.filter((f) => normalizedSpecialUse(f) === "inbox");
  const pick = (candidates: T[]): T | null => {
    if (candidates.length === 0) return null;
    if (selectedFolderId != null) {
      const selected = candidates.find((f) => f.id === selectedFolderId);
      if (selected) return selected;
    }
    return candidates[0];
  };
  if (explicit.length > 0) return pick(explicit);
  const fallback = usable.filter((f) => normalizedSpecialUse(f) === "");
  return pick(fallback);
}

/** 单账号收件箱未读数（无收件箱 / 无计数 = 0；selectedFolderId = 当前选中夹，重复夹优先） */
export function inboxUnreadForAccount(
  folders: readonly TrayFolderLike[],
  unread: FolderUnreadMap,
  selectedFolderId?: number | null,
): number {
  const inbox = findInboxFolder(folders, selectedFolderId);
  if (!inbox) return 0;
  return nonNegativeCount(unread[inbox.id]);
}

/** 托盘未读合计 = 各账号收件箱未读数之和（accounts 为空 = 0；selectedFolderId 全局唯一） */
export function inboxUnreadTotal(
  accounts: readonly TrayAccountLike[],
  foldersByAccount: Readonly<Record<number, readonly TrayFolderLike[]>>,
  unreadByAccount: Readonly<Record<number, FolderUnreadMap>>,
  selectedFolderId?: number | null,
): number {
  if (!Array.isArray(accounts)) return 0;
  let total = 0;
  for (const a of accounts) {
    if (!a || !Number.isFinite(a.id)) continue;
    total += inboxUnreadForAccount(
      foldersByAccount[a.id] ?? [],
      unreadByAccount[a.id] ?? {},
      selectedFolderId,
    );
  }
  return total;
}

/** 解析 folder_unread_counts 返回的 JSON 字符串（[{folderId, unread}]）→ folderId → 未读数 */
export function parseFolderUnreadCounts(json: string): Record<number, number> {
  const out: Record<number, number> = {};
  if (typeof json !== "string" || json.trim() === "") return out;
  try {
    const rows = JSON.parse(json) as unknown;
    if (!Array.isArray(rows)) return out;
    for (const row of rows) {
      if (!row || typeof row !== "object") continue;
      const r = row as { folderId?: unknown; unread?: unknown };
      const fid = Number(r.folderId);
      if (!Number.isFinite(fid) || !Number.isInteger(fid)) continue;
      const n = Number(r.unread);
      if (!Number.isFinite(n)) continue;
      out[fid] = Math.max(0, Math.floor(n));
    }
  } catch {
    /* 非法 JSON → 空投影（调用方保守处理） */
  }
  return out;
}

/** 未读合计 > 0 → 未读态图标；0（或非法）→ 普通态 */
export function shouldShowTrayUnread(count: number): boolean {
  return Number.isFinite(count) && count > 0;
}

/** 托盘 tooltip：未读态走 i18n（zh/zh-TW/en）；普通态沿用 Jmail v{version} */
export function trayTooltip(lang: Lang, count: number, version: string): string {
  const n = nonNegativeCount(count);
  if (n > 0) return translate(lang, TRAY_UNREAD_TOOLTIP_KEY, { n });
  const v = typeof version === "string" ? version.trim() : "";
  return v ? `Jmail v${v}` : "Jmail";
}
