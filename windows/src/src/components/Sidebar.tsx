// 左栏：账户/文件夹树（开发阶段 相关改进 + 开发阶段 相关改进 定格）——
//   * 手风琴（开发阶段）+ 右缘缩放边条（开发阶段）保持；
//   * 树形嵌套：默认五夹 Foxmail 固定顺序（收件箱→草稿箱→已发送→已删除→垃圾→
//     归档）+ 「其他文件夹」组（容器夹真实节点或聚合节点；路径式子夹缩进挂组下，
//     容器夹去重——相关改进）；映射中文显示（display_name 落库 + special_use 中文表）；
//   * 账号行右键六项 / 文件夹行右键五项（开发阶段 相关改进）；
//   * 账号锁：点击锁定账号先解锁（本地 hash 比对，软锁非安全边界）。
import React from "react";
import { useT } from "../i18n";
import { splitPair } from "../layoutSplit";
import { useStore } from "../store";
import { api } from "../api/client";
import type { FolderDto, SpecialUse } from "../api/types";
import { ConfirmDialog } from "./ConfirmDialog";
import { NameDialog } from "./FolderDialogs";
import {
  buildFolderTree,
  decodeFolderPath,
  folderDisplayLabel,
  isSelectableFolder,
  otherGroupLayout,
} from "./folderTree";
import {
  MappingDialog,
  StatsDialog,
  LockDialog,
  accountLockKey,
} from "./FolderDialogs";
import {
  DROP_FORBIDDEN_KEYS,
  THREAD_DRAG_MIME,
  canDropOnFolder,
  parseDragPayload,
  type DropCheckResult,
  type DropDenyReason,
  type DropSourceInfo,
  type DropTargetFolder,
} from "../threadSelection";
import { getActiveDragIds } from "./ThreadList";

const folderIcon = (su: SpecialUse | null): string => {
  switch (su) {
    case "inbox": return "📥";
    case "sent": return "📤";
    case "drafts": return "📝";
    case "trash": return "🗑";
    case "junk": return "🚫";
    case "archive": return "📦";
    case "all": return "📚";
    case "flagged": return "⭐";
    case "important": return "❗";
    default: return "📁";
  }
};

/** 全端统一文件夹排序（与 core list_folders 共享口径）：
 *  五标准固定前缀 = 收件箱 → 草稿箱 → 已发送 → 已删除 → 垃圾箱；
 *  其余（自定义 + archive/all/flagged/important 等额外 special-use）保持
 *  core 返回的服务器 LIST 原序，不在前端二次排序。 */
const SPECIAL_ORDER: SpecialUse[] = [
  "inbox",
  "drafts",
  "sent",
  "trash",
  "junk",
];

/** 开发阶段 相关改进：显示名解析——特殊夹按当前语言 i18n，否则库内 display_name
 *（相关改进：普通夹只存叶子名；相关改进：旧库全路径自动名按 delimiter
 * 取叶名兜底，用户改名值原样保留）。 */
function folderDisplayName(
  f: FolderDto,
  t: (key: string) => string,
): string {
  if (f.specialUse) return t(`folder.${f.specialUse}`);
  return folderDisplayLabel(f);
}

type MenuState =
  | { kind: "account"; x: number; y: number; accountId: number }
  | { kind: "folder"; x: number; y: number; folder: FolderDto }
  | null;

/**
 * 0.8.21 相关改进：文件夹拖放统一逻辑（renderFolder 与 groupRoot 行共用）。
 * onDragOver 经 canDropOnFolder 校验——允许才 preventDefault + drop-hover；
 * 禁止不 preventDefault（浏览器禁止光标/不落点）并落 drop-forbidden + title + .drop-hint 说明。
 * onDrop 解析 payload → 再校验 → 直接调用 store.moveThreadsTo（协调方 定案：drop 免确认框）。
 * dragover 阶段浏览器屏蔽 dataTransfer.getData，故源 ids 取自 ThreadList 的 activeDragIds；
 * drop 阶段以 dataTransfer payload 为准（为空回退 activeDragIds）。
 */
function useFolderDrop() {
  const t = useT();
  const [hoverId, setHoverId] = React.useState<number | null>(null);
  const [forbidden, setForbidden] = React.useState<{ id: number; reason: DropDenyReason } | null>(null);

  React.useEffect(() => {
    const clear = () => {
      setHoverId(null);
      setForbidden(null);
    };
    window.addEventListener("dragend", clear, true);
    window.addEventListener("drop", clear, true);
    return () => {
      window.removeEventListener("dragend", clear, true);
      window.removeEventListener("drop", clear, true);
    };
  }, []);

  const sourceInfo = (ids: number[]): DropSourceInfo => {
    const st = useStore.getState();
    const rows = ids
      .map((id) => st.threads.find((th) => th.threadId === id))
      .filter((th): th is NonNullable<typeof th> => !!th);
    const accountIds = Array.from(new Set(rows.map((r) => r.accountId)));
    if (accountIds.length === 0 && st.selectedAccountId != null) accountIds.push(st.selectedAccountId);
    const folderIds: number[] = [];
    let remoteMissing = false;
    // 搜索结果是跨夹聚合（ThreadSummaryDto 无 folderId），不能把 selectedFolderId 当源夹，
    // 否则可能对「恰好等于旧选中夹」的目标误报 same-folder；搜索下只做跨账号/容器/remote 校验。
    const isSearch = st.searchActive && st.searchQuery.trim().length > 0;
    if (!isSearch && st.selectedFolderId != null) {
      folderIds.push(st.selectedFolderId);
      const sf = st.folders.find((x) => x.id === st.selectedFolderId);
      if (sf && !(sf.remoteName ?? "").trim()) remoteMissing = true;
    }
    return { accountIds, folderIds, remoteMissing };
  };

  const targetInfo = (f: FolderDto): DropTargetFolder => ({
    id: f.id,
    accountId: f.accountId,
    remoteName: f.remoteName,
    isSelectable: f.isSelectable,
  });

  const check = (f: FolderDto, ids: number[]): DropCheckResult => {
    // 2026-12-27 相关改进：跨账号拖拽——目标账号非 IMAP 直接拒绝（具体原因 /
    // 后端 copy 命令亦兜底）；目标为 IMAP 则允许 drop（onDrop 再弹确认框后才 copy）。
    // 同账号仍走原 canDropOnFolder 校验（容器/同夹/remote 等）。
    const st = useStore.getState();
    const src = sourceInfo(ids);
    if (src.accountIds.length === 1 && src.accountIds[0] !== f.accountId) {
      const targetAcc = st.accounts.find((a) => a.id === f.accountId) ?? null;
      if (!targetAcc || (targetAcc.provider ?? "").toLowerCase() !== "imap") {
        return { allowed: false, denyReason: "target-not-imap" };
      }
      if (!isSelectableFolder(f)) return { allowed: false, denyReason: "container" };
      if (!(f.remoteName ?? "").trim()) return { allowed: false, denyReason: "no-remote" };
      return { allowed: true };
    }
    return canDropOnFolder(sourceInfo(ids), targetInfo(f));
  };

  const dropProps = (f: FolderDto) => ({
    onDragOver: (e: React.DragEvent) => {
      if (!e.dataTransfer.types.includes(THREAD_DRAG_MIME)) return;
      const res = check(f, getActiveDragIds());
      if (res.allowed) {
        e.preventDefault();
        e.dataTransfer.dropEffect = "move";
        setHoverId((prev) => (prev === f.id ? prev : f.id));
        setForbidden(null);
      } else {
        e.dataTransfer.dropEffect = "none";
        const reason = res.denyReason ?? "not-found";
        setHoverId((prev) => (prev === f.id ? null : prev));
        setForbidden((prev) =>
          prev && prev.id === f.id && prev.reason === reason ? prev : { id: f.id, reason },
        );
      }
    },
    onDragLeave: (e: React.DragEvent) => {
      const next = e.relatedTarget as Node | null;
      if (next && e.currentTarget.contains(next)) return;
      setHoverId((prev) => (prev === f.id ? null : prev));
      setForbidden((prev) => (prev && prev.id === f.id ? null : prev));
    },
    onDrop: (e: React.DragEvent) => {
      if (!e.dataTransfer.types.includes(THREAD_DRAG_MIME)) return;
      e.preventDefault();
      e.stopPropagation();
      const parsed = parseDragPayload(e.dataTransfer.getData(THREAD_DRAG_MIME));
      const ids = parsed.length > 0 ? parsed : getActiveDragIds();
      const res = check(f, ids);
      setHoverId(null);
      setForbidden(null);
      if (!res.allowed || ids.length === 0) {
        // P0 v5：drop 侧静默吞掉拒绝/空集是「拖拽零反馈」的一个分支——
        // 悬停期 title/hint 之外，落点拒绝也必须 toast 一次（不静默 return）。
        useStore
          .getState()
          .showToast(DROP_FORBIDDEN_KEYS[res.denyReason ?? "not-found"]);
        return;
      }
      // 2026-12-27 相关改进：drop 统一路由——同账号移动（local-first）；
      // 跨账号：目标 IMAP 弹确认框（确认后 copy，源保留）/ POP 等已在 check 拒绝并提示。
      void useStore.getState().dropThreadsToFolder(ids, f.id);
    },
  });

  const rowClass = (f: FolderDto, base: string) =>
    `${base}${hoverId === f.id ? " drop-hover" : ""}${forbidden?.id === f.id ? " drop-forbidden" : ""}`;

  const rowTitle = (f: FolderDto, base: string) =>
    forbidden?.id === f.id ? `${base} · ${t(DROP_FORBIDDEN_KEYS[forbidden.reason])}` : base;

  const rowAria = (f: FolderDto): "move" | "none" | undefined =>
    hoverId === f.id ? "move" : forbidden?.id === f.id ? "none" : undefined;

  const hint = forbidden ? t(DROP_FORBIDDEN_KEYS[forbidden.reason]) : null;

  return { rowClass, rowTitle, rowAria, dropProps, hint };
}

export function Sidebar() {
  const t = useT();
  const s = useStore();
  // 0.8.21 相关改进：统一文件夹拖放（hover/forbidden/说明 + drop 免确认移动）
  const drop = useFolderDrop();
  // 开发阶段：右缘边条拖拽/点击
  const dragRef = React.useRef<{ startX: number; startW: number; moved: boolean } | null>(null);
  // 开发阶段：右键菜单 + 对话框状态
  const [menu, setMenu] = React.useState<MenuState>(null);
  const [dlg, setDlg] = React.useState<
    | { kind: "create"; parentId: number | null; accountId?: number }
    | { kind: "rename"; folder: FolderDto }
    | { kind: "mapping" }
    | { kind: "stats" }
    | { kind: "lock" }
    | { kind: "unlock"; accountId: number }
    | { kind: "deleteFolder"; folder: FolderDto }
    | null
  >(null);
  // 开发阶段 相关改进：普通根夹聚合组展开态（会话级；按账户区分，避免多账户手风琴串扰）
  const [otherGroupOpenByAccount, setOtherGroupOpenByAccount] = React.useState<Record<number, boolean>>({});
  // 开发阶段 相关改进⑥：父级自定义夹折叠态（folderId → 折叠；点击父级 = 缩放所有子夹）
  const [foldedFolds, setFoldedFolds] = React.useState<Record<number, boolean>>({});

  // 2026-12-27 相关改进：刷新指定账户（缺省=当前选中账户）folders，并写入
  // accountFolders 缓存（多账户手风琴各账户数据源）；选中账户同时同步 folders。
  const refreshFolders = async (accountId?: number) => {
    const aid = accountId ?? useStore.getState().selectedAccountId;
    if (aid == null) return;
    try {
      const folders0 = await api.listFolders(aid);
      const st = useStore.getState();
      const folders = st.normalizeFolders(folders0);
      useStore.setState({
        accountFolders: { ...st.accountFolders, [aid]: folders },
        ...(st.selectedAccountId === aid ? { folders } : {}),
      });
    } catch (e) {
      useStore.getState().showError(e);
    }
  };

  /** 按 id 查文件夹：当前选中 folders + 各账户手风琴缓存（菜单/对话框归属用）。 */
  const findFolderAnywhere = (folderId: number): FolderDto | undefined => {
    const st = useStore.getState();
    const direct = st.folders.find((f) => f.id === folderId);
    if (direct) return direct;
    for (const list of Object.values(st.accountFolders)) {
      const f = list.find((x) => x.id === folderId);
      if (f) return f;
    }
    return undefined;
  };

  /** 账号行点击：锁定账号先解锁（软锁 hash 比对），未锁直接手风琴+选中 */
  const onAccountClick = (id: number) => {
    if (localStorage.getItem(accountLockKey(id))) {
      setDlg({ kind: "unlock", accountId: id });
      return;
    }
    void s.toggleAccountExpanded(id);
  };

  const folderMenuAt = (f: FolderDto) => (e: React.MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
    setMenu({ kind: "folder", x: e.clientX, y: e.clientY, folder: f });
  };

  const onHandleDown = (e: React.MouseEvent) => {
    e.preventDefault();
    // 2026-12-19 验收反馈缺陷：只重分配侧栏 ↔ 列表两栏（侧栏 160..480 clamp，列表吸收增量）；
    // 记录起点尺寸/位移，阅读区宽度与其它分隔栏不动。
    const listEl = document.querySelector(".threadlist") as HTMLElement | null;
    const listW = listEl
      ? listEl.getBoundingClientRect().width
      : Math.max(0, window.innerWidth - s.sidebarWidth);
    dragRef.current = { startX: e.clientX, startW: s.sidebarWidth, moved: false };
    const onMove = (ev: MouseEvent) => {
      const d = dragRef.current;
      if (!d) return;
      if (Math.abs(ev.clientX - d.startX) > 3) d.moved = true;
      if (d.moved) {
        const next = splitPair(d.startW, listW, ev.clientX - d.startX, {
          minA: 160,
          minB: 0,
          maxA: 480,
        });
        useStore.setState({ sidebarWidth: next.a });
      }
    };
    const onUp = () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
      const d = dragRef.current;
      dragRef.current = null;
      if (d && d.moved) {
        void useStore.getState().saveUiPatch({ sidebarWidth: useStore.getState().sidebarWidth });
      } else {
        const collapsed = !useStore.getState().sidebarCollapsed;
        useStore.setState({ sidebarCollapsed: collapsed });
        void useStore.getState().saveUiPatch({ sidebarCollapsed: collapsed });
      }
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  };

  const actReceive = async (accountId: number) => {
    setMenu(null);
    await s.syncAccount(accountId);
  };
  const actMarkRead = async (folder: FolderDto) => {
    setMenu(null);
    try {
      const n = await api.markFolderRead(folder.id);
      // 相关改进：文件夹标记已读成功 → 停止托盘闪烁（静态普通图标）
      void api.trayBlinkAck().catch(() => {});
      s.showToast("folder.markedRead");
      void n;
      await s.loadThreads(true);
    } catch (e) {
      s.showError(e);
    }
  };
  /** 开发阶段 相关改进⑤：下级自定义夹「全部未读」（清 SEEN + sync_op 回放；返回受影响数）。
   *  相关改进⑨：成功后清 readSet——「打开过」内存残留会压过恢复的未读
   *  投影（openThread 已落库 SEEN，readSet 仅显示加速器；库投影是真源）。 */
  const actMarkUnread = async (folder: FolderDto) => {
    setMenu(null);
    try {
      const n = await api.markFolderUnread(folder.id);
      useStore.setState({ readSet: {} });
      s.showToast("folder.markedUnread");
      void n;
      await s.loadThreads(true);
    } catch (e) {
      s.showError(e);
    }
  };
  const actImport = async (accountId: number) => {
    setMenu(null);
    try {
      const files = await api.pickEmlFiles();
      if (files.length === 0) return;
      const r = await api.importEmls(accountId, files);
      s.showToast("folder.imported");
      if (r.failed.length > 0) {
        useStore.getState().showError(new Error(`导入失败：${r.failed.join(", ")}`));
      }
      await refreshFolders(accountId);
      await s.loadThreads(true);
    } catch (e) {
      s.showError(e);
    }
  };

  if (s.sidebarCollapsed) {
    return (
      <>
        <nav className="sidebar collapsed" />
        <div
          className="sidebar-handle collapsed-handle"
          onMouseDown={onHandleDown}
          title={t("sidebar.expand")}
        />
      </>
    );
  }

  return (
    <>
      <nav
        className="sidebar"
        style={{ width: s.sidebarWidth, minWidth: s.sidebarWidth, flex: "0 0 auto", transition: "none" }}
      >
        <div className="group-title">{t("settings.accounts")}</div>
        {s.accounts.length === 0 && (
          <div style={{ padding: "8px 16px" }}>
            <div className="muted" style={{ marginBottom: 8 }}>
              {t("list.emptyHint")}
            </div>
            <button className="primary add-account" onClick={s.openWizard}>
              ✚ {t("wizard.title")}
            </button>
          </div>
        )}
        {s.accounts.map((a) => {
          const expanded = s.expandedAccountIds.includes(a.id);
          const hasLock = !!localStorage.getItem(accountLockKey(a.id));
          // 2026-12-27 相关改进：手风琴按账户渲染各自文件夹（选中账户 folders 兜底），
          // 不再用全局 s.folders（那只是当前选中账户的文件夹，会串号）。
          const acctFolders =
            s.accountFolders[a.id] ?? (s.selectedAccountId === a.id ? s.folders : []);
          const acctTree = buildFolderTree(acctFolders);
          const acctParentOf = new Map(acctFolders.map((f) => [f.id, f.parentId]));
          const otherGroupOpen = otherGroupOpenByAccount[a.id] !== false;
          const setOtherGroupOpenState = (v: boolean) =>
            setOtherGroupOpenByAccount((p) => ({ ...p, [a.id]: v }));
          /** 相关改进：直接子夹只看 parent_id（本账户树同源）。 */
          const directChildren = (f: FolderDto): FolderDto[] =>
            acctTree.childrenOf.get(f.id) ?? [];
          /** 相关改进：f 是否为被折叠祖先的后代（沿 parent_id 上溯；本账户树）。 */
          const hiddenByFold = (f: FolderDto): boolean => {
            const seen = new Set<number>([f.id]);
            let pid = f.parentId;
            while (pid != null && !seen.has(pid)) {
              if (foldedFolds[pid]) return true;
              seen.add(pid);
              pid = acctParentOf.get(pid) ?? null;
            }
            return false;
          };
          return (
            <React.Fragment key={a.id}>
              <div
                className={`row acct-row ${s.selectedAccountId === a.id ? "active" : ""}`}
                onClick={() => onAccountClick(a.id)}
                onContextMenu={(e) => {
                  e.preventDefault();
                  e.stopPropagation();
                  setMenu({ kind: "account", x: e.clientX, y: e.clientY, accountId: a.id });
                }}
                data-account-id={a.id}
                title={expanded ? t("sidebar.collapseAcct") : t("sidebar.expandAcct")}
              >
                <span className="acc-caret">{expanded ? "▾" : "▸"}</span>
                <span
                  className="dot"
                  style={{ background: a.color || "var(--c-primary)" }}
                />
                <span className="acct-head">{a.displayName || a.email}</span>
                {hasLock && (
                  <span className="lock-badge" title={t("lock.title")}>
                    🔒
                  </span>
                )}
                {s.syncActive && s.selectedAccountId === a.id && (
                  <span className="count">
                    <span className="spin" style={{ display: "inline-block" }} />
                  </span>
                )}
              </div>
              {expanded && (
                <>
                  {(() => {
                    // 相关改进：Foxmail 同构树——特殊夹固定顺序 + 普通根夹聚合组；
                    // 所有层级只按 parent_id 建树，delimiter 仅用于 title 路径解码。
                    // Noselect/虚拟容器仅作容器：不可选中、不可作为拖放目标。
                    const renderFolder = (f: FolderDto, depth = 0): React.ReactNode => {
                      const kids = directChildren(f);
                      const folded = kids.length > 0 && (foldedFolds[f.id] ?? false);
                      const selectable = isSelectableFolder(f);
                      const toggle = () =>
                        setFoldedFolds((p) => ({ ...p, [f.id]: !(p[f.id] ?? false) }));
                      return (
                        <React.Fragment key={f.id}>
                          <div
                            className={drop.rowClass(
                              f,
                              `row folder-row ${s.selectedFolderId === f.id ? "active" : ""}${selectable ? "" : " folder-container"}`,
                            )}
                            data-folder-id={f.id}
                            data-account-id={f.accountId}
                            data-parent-id={f.parentId ?? ""}
                            aria-disabled={!selectable}
                            aria-dropeffect={drop.rowAria(f)}
                            onClick={() => {
                              if (!selectable) {
                                if (kids.length > 0) toggle();
                              } else {
                                void s.selectFolder(f.id);
                              }
                            }}
                            onContextMenu={folderMenuAt(f)}
                            style={
                              depth > 0
                                ? { paddingLeft: `calc(var(--sp-lg) * 2 + ${depth * 14}px)` }
                                : undefined
                            }
                            title={drop.rowTitle(
                              f,
                              `${decodeFolderPath(f.remoteName, f.delimiter ?? null)}${f.isProtected ? " · " + t("folder.protected") : ""}${selectable ? "" : " · " + t("folder.container")}${f.isNoInferiors ? " · \\Noinferiors" : ""}`,
                            )}
                            // 0.8.21 相关改进：拖放校验/高亮/禁止反馈 + drop 直接移动（免确认框）
                            {...drop.dropProps(f)}
                          >
                            {kids.length > 0 ? (
                              <span
                                className="folder-caret"
                                onClick={(e) => {
                                  e.stopPropagation();
                                  toggle();
                                }}
                              >
                                {folded ? "▸" : "▾"}
                              </span>
                            ) : (
                              <span>{selectable ? folderIcon(f.specialUse) : "📁"}</span>
                            )}
                            <span>{folderDisplayName(f, t)}</span>
                            {/* 开发阶段①：文件夹未读徽章（实时投影；0 隐藏） */}
                            {(s.folderUnread[f.id] ?? 0) > 0 && (
                              <span
                                className="folder-badge"
                                aria-label={t("folder.unreadBadge", { n: s.folderUnread[f.id] })}
                              >
                                {s.folderUnread[f.id] > 99 ? "99+" : s.folderUnread[f.id]}
                              </span>
                            )}
                            {!f.isSynced && selectable && <span className="count">…</span>}
                          </div>
                          {kids.length > 0 &&
                            !folded &&
                            kids.map((k) => renderFolder(k, depth + 1))}
                        </React.Fragment>
                      );
                    };
                    // 特殊夹只认顶层（子夹由 parent_id 递归挂在其父下）。
                    const byOrder: SpecialUse[] = [...SPECIAL_ORDER];
                    const seenSpecial = new Set<number>();
                    const specials = byOrder
                      .map((su) => acctTree.roots.find((f) => f.specialUse === su))
                      .filter(
                        (f): f is FolderDto =>
                          !!f && !seenSpecial.has(f.id) && (seenSpecial.add(f.id), true),
                      );
                    const specialRootIds = new Set(specials.map((f) => f.id));
                    const otherRoots = acctTree.roots.filter(
                      (f) => !specialRootIds.has(f.id) && !hiddenByFold(f),
                    );
                    // 相关改进：根夹本身叫「其他文件夹」（QQ）时它就是真实父节点，
                    // 直接充当组头（不再叠同名虚拟组头）；子项按 parent_id 递归显叶名。
                    const otherLayout = otherGroupLayout(
                      acctTree,
                      otherRoots,
                      t("folder.otherGroup"),
                    );
                    // Bug②（相关改进 组头计数）：组头数字必须与组内条目同源口径
                    // （otherGroupLayout.entries），不得用 acctFolders 全量 non-special
                    // 计数——后者会把挂在收件箱下的 INBOX.* 子夹也计入，导致 7≠2。
                    const otherCount = otherLayout.entries.length;
                    const groupRoot = otherLayout.headerRoot;
                    return (
                      <>
                        {specials.map((f) => renderFolder(f))}
                        {otherRoots.length > 0 && (
                          <>
                            {groupRoot ? (
                              <div
                                className={drop.rowClass(
                                  groupRoot,
                                  `row folder-row folder-group${s.selectedFolderId === groupRoot.id ? " active" : ""}`,
                                )}
                                data-folder-id={groupRoot.id}
                                data-account-id={groupRoot.accountId}
                                data-parent-id={groupRoot.parentId ?? ""}
                                aria-disabled={!isSelectableFolder(groupRoot)}
                                aria-dropeffect={drop.rowAria(groupRoot)}
                                onClick={() => {
                                  if (isSelectableFolder(groupRoot)) {
                                    void s.selectFolder(groupRoot.id);
                                  } else {
                                    setOtherGroupOpenState(!otherGroupOpen);
                                  }
                                }}
                                title={drop.rowTitle(
                                  groupRoot,
                                  `${decodeFolderPath(groupRoot.remoteName, groupRoot.delimiter ?? null)}${isSelectableFolder(groupRoot) ? "" : " · " + t("folder.container")}`,
                                )}
                                // 0.8.21 相关改进：groupRoot 真实文件夹行同样可作拖放目标（统一判定）
                                {...drop.dropProps(groupRoot)}
                              >
                                <span
                                  className="acc-caret"
                                  onClick={(e) => {
                                    e.stopPropagation();
                                    setOtherGroupOpenState(!otherGroupOpen);
                                  }}
                                >
                                  {otherGroupOpen ? "▾" : "▸"}
                                </span>
                                <span>📁 {folderDisplayName(groupRoot, t)}</span>
                                <span className="count">{otherCount}</span>
                              </div>
                            ) : (
                              <div
                                className="row folder-row folder-group"
                                onClick={() => setOtherGroupOpenState(!otherGroupOpen)}
                                title={t("folder.otherGroup")}
                              >
                                <span className="acc-caret">{otherGroupOpen ? "▾" : "▸"}</span>
                                <span>📁 {t("folder.otherGroup")}</span>
                                <span className="count">{otherCount}</span>
                              </div>
                            )}
                            {otherGroupOpen &&
                              otherLayout.entries.map((f) => renderFolder(f, 1))}
                          </>
                        )}
                      </>
                    );
                  })()}
                  {acctFolders.length === 0 && (
                    <div className="row folder-row muted" onClick={() => void s.syncAccount(a.id)}>
                      ⟳ {t("nav.syncAll")}
                    </div>
                  )}
                </>
              )}
            </React.Fragment>
          );
        })}
        {s.accounts.length > 0 && (s.effectiveLimit < 0 || s.accounts.length < s.effectiveLimit) && (
          <button className="add-account" onClick={s.openWizard}>
            ✚ {t("wizard.title")}
          </button>
        )}
        {s.effectiveLimit >= 0 && s.accounts.length >= s.effectiveLimit && (
          <div className="muted" style={{ padding: "8px 16px" }}>
            {t("wizard.accountLimit")}
          </div>
        )}
        {/* 0.8.21 相关改进：悬停禁止落点时的原因提示条（title 之外的可读说明） */}
        {drop.hint && (
          <div className="drop-hint" role="status" aria-live="polite">
            {drop.hint}
          </div>
        )}
      </nav>
      <div
        className="sidebar-handle"
        onMouseDown={onHandleDown}
        title={t("sidebar.resizeHint")}
      />
      {/* ── 右键菜单（自绘；点击任意处关闭） ── */}
      {menu && (
        <div
          className="ctxmenu"
          role="menu"
          style={{ left: Math.min(menu.x, window.innerWidth - 190), top: Math.min(menu.y, window.innerHeight - 240) }}
        >
          {menu.kind === "account" && (
            <>
              <button role="menuitem" onClick={() => void actReceive(menu.accountId)}>
                ⇄ {t("ctx.receiveMail")}
              </button>
              <button
                role="menuitem"
                onClick={() => {
                  setMenu(null);
                  setDlg({ kind: "create", parentId: null });
                }}
              >
                📁 {t("ctx.newFolder")}
              </button>
              <button
                role="menuitem"
                onClick={() => {
                  setMenu(null);
                  setDlg({ kind: "lock" });
                }}
              >
                🔒 {t("ctx.accountLock")}
              </button>
              <button
                role="menuitem"
                onClick={() => {
                  setMenu(null);
                  setDlg({ kind: "mapping" });
                }}
              >
                🗺 {t("ctx.folderMapping")}
              </button>
              <button
                role="menuitem"
                onClick={() => {
                  setMenu(null);
                  setDlg({ kind: "stats" });
                }}
              >
                📊 {t("ctx.mailStats")}
              </button>
              <button
                role="menuitem"
                onClick={() => {
                  setMenu(null);
                  s.setView("settings");
                }}
              >
                ⚙ {t("ctx.goSettings")}
              </button>
            </>
          )}
          {menu.kind === "folder" &&
            (() => {
              // 开发阶段 相关改进 五项菜单规范：
              // ①默认夹隐藏「新建子文件夹」；②仅自定义夹显示「新建子文件夹」；
              // ③从未建过自定义夹时默认夹菜单底部显「新建自定义文件夹」；
              // ④父级自定义夹（有子夹，含容器夹）隐藏「删除文件夹」（防误删整组）；
              // ⑤下级自定义夹加「全部未读」（自定义夹功能，与 相关改进 sent/trash 不冲突）。
              // 相关改进⑥：排序调整——全部未读紧跟全部已读之后（且默认夹也
              // 显示）；删除文件夹移到新建子文件夹之后；重命名保持在导入邮件之上。
              const f = menu.folder;
              const selectable = isSelectableFolder(f);
              const isDefault = f.specialUse != null;
              // 2026-12-27 相关改进：菜单所指文件夹可能来自任一已展开账户，
              // 子夹/自定义夹判定用其归属账户的 folders 缓存（不能用全局选中 folders）。
              const menuFolders =
                s.accountFolders[f.accountId] ??
                (s.selectedAccountId === f.accountId ? s.folders : [f]);
              const menuTree = buildFolderTree(menuFolders);
              const isParentCustom = !isDefault && (menuTree.childrenOf.get(f.id) ?? []).length > 0;
              // 相关改进⑨ 的路径式子夹口径已由 ⑥「全部未读全夹可用」取代
              //（默认夹+自定义夹统一显示，无需子级判定）。
              const hasCustom = menuFolders.some((x) => !x.specialUse);
              if (!selectable) return null;
              return (
                <>
                  <button role="menuitem" onClick={() => void actMarkRead(f)}>
                    ✓ {t("ctx.markAllRead")}
                  </button>
                  {/* ⑥全部未读：全部文件夹可用（默认夹+自定义夹），紧跟全部已读 */}
                  <button role="menuitem" onClick={() => void actMarkUnread(f)}>
                    🚹 {t("ctx.markAllUnread")}
                  </button>
                  <button
                    role="menuitem"
                    onClick={() => {
                      setMenu(null);
                      setDlg({ kind: "rename", folder: f });
                    }}
                  >
                    ✏ {t("ctx.renameFolder")}
                  </button>
                  {/* ①②新建子文件夹仅自定义夹显示 */}
                  {!isDefault && (
                    <button
                      role="menuitem"
                      onClick={() => {
                        const pid = f.id;
                        setMenu(null);
                        setDlg({ kind: "create", parentId: pid, accountId: f.accountId });
                      }}
                    >
                      📂 {t("ctx.newSubFolder")}
                    </button>
                  )}
                  {/* ④父级自定义夹隐藏删除（防误删整组；默认夹由 core 保护拒绝）；⑥位次移到新建子文件夹之后 */}
                  {!isParentCustom && (
                    <button
                      role="menuitem"
                      onClick={() => {
                        setMenu(null);
                        setDlg({ kind: "deleteFolder", folder: f });
                      }}
                    >
                      🗑 {t("ctx.deleteFolder")}
                    </button>
                  )}
                  <button
                    role="menuitem"
                    onClick={() => {
                      const acc = f.accountId;
                      setMenu(null);
                      void actImport(acc);
                    }}
                  >
                    📥 {t("ctx.importEml")}
                  </button>
                  {/* ③从未新建过自定义夹 → 默认夹菜单底部「新建自定义文件夹」 */}
                  {isDefault && !hasCustom && (
                    <button
                      role="menuitem"
                      onClick={() => {
                        setMenu(null);
                        setDlg({ kind: "create", parentId: null, accountId: f.accountId });
                      }}
                    >
                      ✚ {t("ctx.newCustomFolder")}
                    </button>
                  )}
                </>
              );
            })()}
        </div>
      )}
      {menu && (
        <div
          style={{ position: "fixed", inset: 0, zIndex: 120 }}
          onClick={() => setMenu(null)}
          onContextMenu={(e) => {
            e.preventDefault();
            setMenu(null);
          }}
        />
      )}
      {/* ── 对话框群 ── */}
      {dlg?.kind === "create" && (
        <NameDialog
          title={t("folder.newTitle")}
          onOk={async (name) => {
            const acc =
              (dlg.parentId != null ? findFolderAnywhere(dlg.parentId)?.accountId : undefined) ??
              dlg.accountId ??
              s.selectedAccountId;
            if (acc == null) {
              s.showToast("folder.needAccount");
              setDlg(null);
              return;
            }
            try {
              await api.createFolder(acc, dlg.parentId, name);
              setDlg(null);
              await refreshFolders(acc);
            } catch (e) {
              // 开发阶段：错误反馈后关闭对话框（原保持打开被测试侧判为"零响应挂起"）
              s.showError(e);
              setDlg(null);
            }
          }}
          onCancel={() => setDlg(null)}
        />
      )}
      {dlg?.kind === "rename" && (
        <NameDialog
          title={t("folder.renameTitle")}
          initial={folderDisplayName(dlg.folder, t)}
          onOk={async (name) => {
            try {
              await api.renameFolder(dlg.folder.id, name);
              setDlg(null);
              await refreshFolders(dlg.folder.accountId);
            } catch (e) {
              s.showError(e);
              setDlg(null);
            }
          }}
          onCancel={() => setDlg(null)}
        />
      )}
      {dlg?.kind === "deleteFolder" && (
        <ConfirmDialog
          title={t("folder.deleteTitle")}
          body={t("folder.deleteBody", { name: folderDisplayName(dlg.folder, t) })}
          confirmKey="common.delete"
          onConfirm={async () => {
            try {
              await api.deleteFolder(dlg.folder.id);
              setDlg(null);
              await refreshFolders(dlg.folder.accountId);
              await s.loadThreads(true);
            } catch (e) {
              s.showError(e);
              setDlg(null);
            }
          }}
          onCancel={() => setDlg(null)}
        />
      )}
      {dlg?.kind === "mapping" && (
        <MappingDialog
          folders={s.folders}
          onDone={async () => {
            setDlg(null);
            await refreshFolders();
          }}
          onCancel={() => setDlg(null)}
        />
      )}
      {dlg?.kind === "stats" && s.selectedAccountId != null && (
        <StatsDialog accountId={s.selectedAccountId} onCancel={() => setDlg(null)} />
      )}
      {dlg?.kind === "lock" && s.selectedAccountId != null && (
        <LockDialog
          accountId={s.selectedAccountId}
          hasLock={!!localStorage.getItem(accountLockKey(s.selectedAccountId))}
          onCancel={() => setDlg(null)}
        />
      )}
      {dlg?.kind === "unlock" && (
        <NameDialog
          title={t("lock.unlockTitle")}
          onOk={async (pw) => {
            // 本地软锁：djb2 hash 比对（FolderDialogs.lockHash 同实现）
            let h = 5381;
            for (let i = 0; i < pw.length; i++) h = ((h << 5) + h + pw.charCodeAt(i)) | 0;
            const hash = `h${(h >>> 0).toString(16)}`;
            const stored = localStorage.getItem(accountLockKey(dlg.accountId));
            if (stored && stored === hash) {
              localStorage.removeItem(accountLockKey(dlg.accountId));
              setDlg(null);
              void s.toggleAccountExpanded(dlg.accountId);
            } else {
              s.showToast("lock.wrong");
            }
          }}
          onCancel={() => setDlg(null)}
        />
      )}
    </>
  );
}
