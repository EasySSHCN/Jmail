// R-20261216 层级文件夹：Sidebar 树构建的唯一口径。
// 只按 parent_id 建树，不按 remoteName/displayName 的 "/" 前缀或组名归类。
import { decodeImapUtf7 } from "./format";
import type { FolderDto } from "../api/types";

export interface FolderTree {
  /** 顶层节点（parent_id 为 null、父不在本批或成环时回退为根）。 */
  roots: FolderDto[];
  /** parent_id → 直接子夹（保持输入顺序）。 */
  childrenOf: Map<number, FolderDto[]>;
}

/** parent_id 建树（含成环保护：环内节点回退为根，避免渲染无限递归）。 */
export function buildFolderTree(folders: FolderDto[]): FolderTree {
  const ids = new Set(folders.map((f) => f.id));
  const parentOf = new Map<number, number | null>(folders.map((f) => [f.id, f.parentId]));
  const cyclic = new Set<number>();
  for (const f of folders) {
    const seen = new Set<number>([f.id]);
    let cur = f.parentId;
    while (cur != null && ids.has(cur)) {
      if (seen.has(cur)) {
        cyclic.add(f.id);
        break;
      }
      seen.add(cur);
      cur = parentOf.get(cur) ?? null;
    }
  }
  const childrenOf = new Map<number, FolderDto[]>();
  const roots: FolderDto[] = [];
  for (const f of folders) {
    const pid = f.parentId;
    if (!cyclic.has(f.id) && pid != null && pid !== f.id && ids.has(pid)) {
      const arr = childrenOf.get(pid) ?? [];
      arr.push(f);
      childrenOf.set(pid, arr);
    } else {
      roots.push(f);
    }
  }
  return { roots, childrenOf };
}

/** \Noselect/虚拟容器不可选；缺省（旧桩）按可选处理。 */
export function isSelectableFolder(f: FolderDto): boolean {
  return f.isSelectable !== false;
}

/** 按账号 LIST delimiter 逐段解码 wire 全名（仅展示/title 用）。 */
export function decodeFolderPath(remoteName: string, delimiter: string | null): string {
  if (!delimiter) return decodeImapUtf7(remoteName);
  return remoteName
    .split(delimiter)
    .map((seg) => decodeImapUtf7(seg))
    .join(delimiter);
}

/** 展示用叶名：只取 wire 全名按 delimiter 的最后一段并解码。 */
export function folderLeafName(remoteName: string, delimiter: string | null): string {
  if (!delimiter) return decodeImapUtf7(remoteName);
  const parts = remoteName.split(delimiter);
  return decodeImapUtf7(parts[parts.length - 1] ?? remoteName);
}

/** 映射候选等下拉用：按 parent_id 拼层级路径（每段为叶名/本地化名），
 * 仅用于展示；绑定值仍用 folder.id，协议/映射落完整 remote_name。 */
export function folderPathLabel(folders: FolderDto[], f: FolderDto): string {
  const byId = new Map(folders.map((x) => [x.id, x]));
  const chain: FolderDto[] = [];
  const seen = new Set<number>();
  let cur: FolderDto | undefined = f;
  while (cur && !seen.has(cur.id)) {
    seen.add(cur.id);
    chain.unshift(cur);
    cur = cur.parentId != null ? byId.get(cur.parentId) : undefined;
  }
  return chain
    .map((x) => decodeImapUtf7(x.displayName) || decodeImapUtf7(x.remoteName))
    .join(" / ");
}
