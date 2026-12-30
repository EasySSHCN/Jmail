/**
 * 邮件动作编排（会话级 → 消息级：docs/10 §5.1/§5.2/§5.6 手势、批量、撤销的共用底座）。
 *
 * 架构位置：UI → commons/MailActions → commons/core/JmailRepository → NAPI so。
 * 核心只导出「消息级」原语（setMessageFlags / moveMessage），会话批量动作必须先在本地
 * 展开成消息集合再逐条调用——本文件是这层展开的单一实现处（列表 ⋯、阅读动作栏、
 * 滑动手势、批量条、撤销全部复用，避免五处各写一份）。
 *
 * 撤销语义（docs/10 §5.6 设计项 + ADR v0.2b 本地先行模式）：move 返回每封邮件的原文件夹
 * 引用 MovedRef，UI 5s 内可反向 move 回原位（真反向 op，不是视觉回滚）。
 */

import { JmailRepository, MsgFlags } from './core/JmailRepository';
import { FolderDto, MessageDto } from './core/JmailDtos';

/** 单封邮件的移动前位置（撤销用）。 */
export class MovedRef {
  messageId: number = -1;
  fromFolderId: number = -1;

  constructor(messageId: number, fromFolderId: number) {
    this.messageId = messageId;
    this.fromFolderId = fromFolderId;
  }
}

/** 特殊用途文件夹名（与核心 dto specialUse 小写值域一致）。 */
export class SpecialUse {
  static readonly INBOX: string = 'inbox';
  static readonly SENT: string = 'sent';
  static readonly DRAFTS: string = 'drafts';
  static readonly TRASH: string = 'trash';
  static readonly JUNK: string = 'junk';
  static readonly ARCHIVE: string = 'archive';
}

/** 账户 → 文件夹列表缓存（一次会话内复用；建/删文件夹后由调用方 invalidate）。 */
const folderCache: Map<string, FolderDto[]> = new Map<string, FolderDto[]>();

export async function foldersOf(accountId: number, force: boolean = false): Promise<FolderDto[]> {
  const key = `${accountId}`;
  if (!force) {
    const hit = folderCache.get(key);
    if (hit !== undefined) {
      return hit;
    }
  }
  const rows = await JmailRepository.listFolders(accountId);
  folderCache.set(key, rows);
  return rows;
}

export function invalidateFolders(accountId: number): void {
  folderCache.delete(`${accountId}`);
}

/** 在文件夹列表内按 specialUse 查找（大小写不敏感；缺失返回 null）。 */
export function findSpecial(folders: FolderDto[], specialUse: string): FolderDto | null {
  for (const f of folders) {
    if (f.specialUse !== null && f.specialUse !== undefined && f.specialUse.toLowerCase() === specialUse) {
      return f;
    }
  }
  return null;
}

/** 账户内解析特殊文件夹（缓存优先；未命中时强制重查一次，避免旧空缓存长期挡住）。 */
export async function resolveSpecialFolder(accountId: number, specialUse: string): Promise<FolderDto | null> {
  let rows = await foldersOf(accountId);
  let hit = findSpecial(rows, specialUse);
  if (hit === null) {
    rows = await foldersOf(accountId, true); // 仅重查一次（非循环）
    hit = findSpecial(rows, specialUse);
  }
  return hit;
}

/** 会话内全部消息（0..200；移动/标志类动作的展开面）。 */
export async function messagesOfThread(threadId: number): Promise<MessageDto[]> {
  return await JmailRepository.listThreadMessages(threadId, 0, 200);
}

/** 会话级已读/未读（逐封 setMessageFlags；返回实际改动封数）。
 *  相关改进：onlyMid 给定时 = 平铺口径单封展开（threadId 槽位即 message.id）。 */
export async function setThreadSeen(threadId: number, seen: boolean, onlyMid?: number): Promise<number> {
  const rows = onlyMid !== undefined ? await JmailRepository.getMessage(onlyMid).then((m: MessageDto): MessageDto[] => [m])
    : await messagesOfThread(threadId);
  let changed = 0;
  for (const m of rows) {
    const has = (m.flags & MsgFlags.SEEN) !== 0;
    if (has !== seen) {
      await JmailRepository.setMessageFlags(m.id, seen ? (m.flags | MsgFlags.SEEN) : (m.flags & ~MsgFlags.SEEN));
      changed++;
    }
  }
  return changed;
}

/** 会话级星标（FLAGGED 位；返回实际改动封数）。
 *  相关改进：onlyMid 给定时 = 平铺口径单封展开。 */
export async function setThreadStarred(threadId: number, starred: boolean, onlyMid?: number): Promise<number> {
  const rows = onlyMid !== undefined ? await JmailRepository.getMessage(onlyMid).then((m: MessageDto): MessageDto[] => [m])
    : await messagesOfThread(threadId);
  let changed = 0;
  for (const m of rows) {
    const has = (m.flags & MsgFlags.FLAGGED) !== 0;
    if (has !== starred) {
      await JmailRepository.setMessageFlags(m.id,
        starred ? (m.flags | MsgFlags.FLAGGED) : (m.flags & ~MsgFlags.FLAGGED));
      changed++;
    }
  }
  return changed;
}

/** 会话级移动到目标文件夹（返回撤销引用集）。
 *  相关改进：onlyMid 给定时 = 平铺口径单封移动。 */
export async function moveThreadTo(threadId: number, targetFolderId: number,
  onlyMid?: number): Promise<MovedRef[]> {
  const rows = onlyMid !== undefined ? await JmailRepository.getMessage(onlyMid).then((m: MessageDto): MessageDto[] => [m])
    : await messagesOfThread(threadId);
  const refs: MovedRef[] = [];
  for (const m of rows) {
    if (m.folderId === targetFolderId) {
      continue; // 已在目标文件夹：不重复搬，也不纳入撤销集
    }
    await JmailRepository.moveMessage(m.id, targetFolderId);
    refs.push(new MovedRef(m.id, m.folderId));
  }
  return refs;
}

/** 撤销一次（或多次）move：逐条搬回原文件夹，返回成功封数。 */
export async function undoMove(refs: MovedRef[]): Promise<number> {
  let ok = 0;
  for (const r of refs) {
    await JmailRepository.moveMessage(r.messageId, r.fromFolderId);
    ok++;
  }
  return ok;
}

/** 批量把多封消息移到同一文件夹（批量条/多选移动用）。 */
export async function moveMessages(messageIds: number[], targetFolderId: number,
  fromFolderId: number): Promise<MovedRef[]> {
  const refs: MovedRef[] = [];
  for (const id of messageIds) {
    await JmailRepository.moveMessage(id, targetFolderId);
    refs.push(new MovedRef(id, fromFolderId));
  }
  return refs;
}
