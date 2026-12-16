// 左栏：账户/文件夹树（W12 R-010/011 + W14 R-047/059/060 定格）——
//   * 手风琴（W11）+ 右缘缩放边条（W11）保持；
//   * 树形嵌套：默认五夹 Foxmail 固定顺序（收件箱→草稿箱→已发送→已删除→垃圾→
//     归档）+ 「其他文件夹」组（容器夹真实节点或聚合节点；路径式子夹缩进挂组下，
//     容器夹去重——R-060）；映射中文显示（display_name 落库 + special_use 中文表）；
//   * 账号行右键六项 / 文件夹行右键五项（W12 R-010）；
//   * 账号锁：点击锁定账号先解锁（本地 hash 比对，软锁非安全边界）。
import React from "react";
import { useT } from "../i18n";
import { useStore } from "../store";
import { api } from "../api/client";
import type { FolderDto, SpecialUse } from "../api/types";
import { ConfirmDialog } from "./ConfirmDialog";
import { NameDialog } from "./FolderDialogs";
import { decodeImapUtf7 } from "./format";
import {
  MappingDialog,
  StatsDialog,
  LockDialog,
  accountLockKey,
} from "./FolderDialogs";

const folderIcon = (su: SpecialUse | null): string => {
  switch (su) {
    case "inbox": return "📥";
    case "sent": return "📤";
    case "drafts": return "📝";
    case "trash": return "🗑";
    case "junk": return "🚫";
    case "archive": return "📦";
    default: return "📁";
  }
};

/** W14 R-047：默认夹 Foxmail 固定顺序 + 中文显示名（映射显示层解析）。 */
const SPECIAL_ORDER: SpecialUse[] = ["inbox", "drafts", "sent", "trash", "junk", "archive"];
const SPECIAL_CN: Partial<Record<SpecialUse, string>> = {
  inbox: "收件箱",
  drafts: "草稿箱",
  sent: "已发送邮件",
  trash: "已删除邮件",
  junk: "垃圾邮件",
  archive: "归档",
};

/** W14 R-047：显示名解析——映射中文优先（special_use 中文表），否则库内
 * display_name（映射保存已联动中文落库），否则远端名。 */
function folderDisplayName(f: FolderDto): string {
  if (f.specialUse) {
    const cn = SPECIAL_CN[f.specialUse];
    if (cn) return cn;
  }
  // R-20261216-004：显示层一律可读——旧数据/兜底走 wire mUTF-7 名时也先解码。
  return decodeImapUtf7(f.displayName || f.remoteName);
}

type MenuState =
  | { kind: "account"; x: number; y: number; accountId: number }
  | { kind: "folder"; x: number; y: number; folder: FolderDto }
  | null;

export function Sidebar() {
  const t = useT();
  const s = useStore();
  // W11：右缘边条拖拽/点击
  const dragRef = React.useRef<{ startX: number; startW: number; moved: boolean } | null>(null);
  // W12：右键菜单 + 对话框状态
  const [menu, setMenu] = React.useState<MenuState>(null);
  const [dlg, setDlg] = React.useState<
    | { kind: "create"; parentId: number | null }
    | { kind: "rename"; folder: FolderDto }
    | { kind: "mapping" }
    | { kind: "stats" }
    | { kind: "lock" }
    | { kind: "unlock"; accountId: number }
    | { kind: "deleteFolder"; folder: FolderDto }
    | null
  >(null);
  // W14 R-047：「其他文件夹」父组展开态（会话级）
  const [otherGroupOpen, setOtherGroupOpenState] = React.useState(true);
  // W28 R-090⑥：父级自定义夹折叠态（folderId → 折叠；点击父级 = 缩放所有子夹）
  const [foldedFolds, setFoldedFolds] = React.useState<Record<number, boolean>>({});

  const refreshFolders = async () => {
    if (s.selectedAccountId == null) return;
    try {
      const folders = await api.listFolders(s.selectedAccountId);
      useStore.setState({ folders });
    } catch (e) {
      useStore.getState().showError(e);
    }
  };

  /** W28 R-090：直接子夹集合（parentId 建链 ∪ 路径前缀补集——与 R-047/R-060
   *  树形渲染同口径；父级判定与「点击缩放所有子夹」共用） */
  const directChildren = (f: FolderDto): FolderDto[] => {
    const prefix = `${f.remoteName}/`;
    return s.folders.filter(
      (x) => x.id !== f.id && (x.parentId === f.id || x.remoteName.startsWith(prefix)),
    );
  };
  /** W28 R-090⑥：f 是否为被折叠祖先的后代（折叠期间隐藏渲染） */
  const hiddenByFold = (f: FolderDto): boolean => {
    for (const [k, v] of Object.entries(foldedFolds)) {
      if (!v) continue;
      const a = s.folders.find((x) => x.id === Number(k));
      if (
        a != null &&
        f.id !== a.id &&
        (f.parentId === a.id || f.remoteName.startsWith(`${a.remoteName}/`))
      ) {
        return true;
      }
    }
    return false;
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
    dragRef.current = { startX: e.clientX, startW: s.sidebarWidth, moved: false };
    const onMove = (ev: MouseEvent) => {
      const d = dragRef.current;
      if (!d) return;
      if (Math.abs(ev.clientX - d.startX) > 3) d.moved = true;
      if (d.moved) {
        const w = Math.min(480, Math.max(160, d.startW + (ev.clientX - d.startX)));
        useStore.setState({ sidebarWidth: w });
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
      s.showToast("folder.markedRead");
      void n;
      await s.loadThreads(true);
    } catch (e) {
      s.showError(e);
    }
  };
  /** W28 R-090⑤：下级自定义夹「全部未读」（清 SEEN + sync_op 回放；返回受影响数）。
   *  R-20261204-099⑨：成功后清 readSet——「打开过」内存残留会压过恢复的未读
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
      await refreshFolders();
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
          const expanded = s.expandedAccountId === a.id;
          const hasLock = !!localStorage.getItem(accountLockKey(a.id));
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
                    // W14 R-047/R-060：Foxmail 同构树——默认五夹固定顺序 + 其他
                    // 文件夹组（容器夹真实节点或聚合节点；路径式子夹挂组下去重）。
                    // W28 R-090⑥：父级自定义夹点击 = 缩放（折叠/展开）所有子夹；
                    // 折叠期间其后代不渲染。
                    const folders = s.folders;
                    const renderFolder = (f: FolderDto, indent = false) => {
                      const kids = directChildren(f);
                      const isParentCustom = !f.specialUse && kids.length > 0;
                      const folded = isParentCustom && (foldedFolds[f.id] ?? false);
                      return (
                        <div
                          key={f.id}
                          className={`row folder-row ${s.selectedFolderId === f.id ? "active" : ""}`}
                          onClick={() => {
                            if (isParentCustom) {
                              // W28 R-090⑥：父级自定义夹点击 = 缩放所有子夹（不选中）
                              setFoldedFolds((p) => ({ ...p, [f.id]: !(p[f.id] ?? false) }));
                            } else {
                              void s.selectFolder(f.id);
                            }
                          }}
                          onContextMenu={folderMenuAt(f)}
                          style={indent ? { paddingLeft: "calc(var(--sp-lg) * 2 + 14px)" } : undefined}
                          title={`${decodeImapUtf7(f.remoteName)}${f.isProtected ? " · " + t("folder.protected") : ""}`}
                          // W14 R-081：多选邮件拖放到文件夹 → 确认移动（dropAskTarget → ConfirmDialog）
                          onDragOver={(e) => {
                            if (e.dataTransfer.types.includes("application/x-jmail-threads")) {
                              e.preventDefault();
                              e.dataTransfer.dropEffect = "move";
                            }
                          }}
                          onDrop={(e) => {
                            if (!e.dataTransfer.types.includes("application/x-jmail-threads")) return;
                            e.preventDefault();
                            e.stopPropagation();
                            s.setDropAskTarget(f.id);
                          }}
                        >
                          <span>{isParentCustom ? (folded ? "▸" : "▾") : folderIcon(f.specialUse)}</span>
                          <span>{folderDisplayName(f)}</span>
                          {/* W35①：文件夹未读徽章（红底白字圆形数字；实时投影
                              store.folderUnread——loadThreads 汇聚点刷新；0 隐藏） */}
                          {(s.folderUnread[f.id] ?? 0) > 0 && (
                            <span className="folder-badge" aria-label={t("folder.unreadBadge", { n: s.folderUnread[f.id] })}>
                              {s.folderUnread[f.id] > 99 ? "99+" : s.folderUnread[f.id]}
                            </span>
                          )}
                          {!f.isSynced && <span className="count">…</span>}
                        </div>
                      );
                    };
                    // R-20261204-099③（归档双显根修）：SPECIAL_ORDER 本就含 archive，
                    // 原来再 append 一次 → folders.find 同一行命中两次 → 系统
                    // 区渲染两行「归档」（数据层单行亦双显——normalizeFolders
                    // 收敛「多夹」救不了「同一夹渲染两次」）；去重双保险。
                    const byOrder: SpecialUse[] = [...SPECIAL_ORDER];
                    const seenSpecial = new Set<number>();
                    const specials = byOrder
                      .map((su) => folders.find((f) => f.specialUse === su))
                      .filter(
                        (f): f is FolderDto =>
                          !!f && !seenSpecial.has(f.id) && (seenSpecial.add(f.id), true),
                      );
                    const others = folders.filter((f) => !f.specialUse);
                    // R-060：容器夹去重——remote_name/display_name 命中组名 =
                    // 真实容器夹做组头；路径式子夹（组名/ 前缀）直接挂组下。
                    const GROUP_NAMES = ["其他文件夹", "Other"];
                    const container = others.find((f) =>
                      GROUP_NAMES.some((g) => f.remoteName === g || f.displayName === g),
                    );
                    const containerPrefixes = GROUP_NAMES.map((g) => `${g}/`);
                    const underContainer = (f: FolderDto) =>
                      f !== container &&
                      (containerPrefixes.some((p) => f.remoteName.startsWith(p)) ||
                        (container != null && f.remoteName.startsWith(`${container.remoteName}/`)));
                    // W28 R-090⑥：被折叠父级的后代不渲染
                    const visibleOthers = others.filter((f) => !hiddenByFold(f));
                    return (
                      <>
                        {specials.map((f) => renderFolder(f))}
                        {(container || others.length > 0) && (
                          <>
                            {container ? (
                              renderFolder(container)
                            ) : (
                              <div
                                className="row folder-row folder-group"
                                onClick={() => setOtherGroupOpenState(!otherGroupOpen)}
                                title={t("folder.otherGroup")}
                              >
                                <span className="acc-caret">{otherGroupOpen ? "▾" : "▸"}</span>
                                <span>📁 {t("folder.otherGroup")}</span>
                                <span className="count">{others.length}</span>
                              </div>
                            )}
                            {otherGroupOpen && (
                              <>
                                {container != null &&
                                  visibleOthers
                                    .filter(underContainer)
                                    .map((f) => renderFolder(f, true))}
                                {container == null &&
                                  visibleOthers.map((f) => renderFolder(f, true))}
                              </>
                            )}
                          </>
                        )}
                      </>
                    );
                  })()}
                  {s.folders.length === 0 && (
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
              // W28 R-090 五项菜单规范：
              // ①默认夹隐藏「新建子文件夹」；②仅自定义夹显示「新建子文件夹」；
              // ③从未建过自定义夹时默认夹菜单底部显「新建自定义文件夹」；
              // ④父级自定义夹（有子夹，含容器夹）隐藏「删除文件夹」（防误删整组）；
              // ⑤下级自定义夹加「全部未读」（自定义夹功能，与 R-082 sent/trash 不冲突）。
              // R-20261204-100⑥：排序调整——全部未读紧跟全部已读之后（且默认夹也
              // 显示）；删除文件夹移到新建子文件夹之后；重命名保持在导入邮件之上。
              const f = menu.folder;
              const isDefault = f.specialUse != null;
              const isParentCustom = !isDefault && directChildren(f).length > 0;
              // R-20261204-099⑨ 的路径式子夹口径已由 ⑥「全部未读全夹可用」取代
              //（默认夹+自定义夹统一显示，无需子级判定）。
              const hasCustom = s.folders.some((x) => !x.specialUse);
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
                        setDlg({ kind: "create", parentId: pid });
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
                        setDlg({ kind: "create", parentId: null });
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
              s.selectedAccountId ??
              (dlg.parentId != null
                ? s.folders.find((f) => f.id === dlg.parentId)?.accountId
                : null);
            if (acc == null) {
              s.showToast("folder.needAccount");
              setDlg(null);
              return;
            }
            try {
              await api.createFolder(acc, dlg.parentId, name);
              setDlg(null);
              await refreshFolders();
            } catch (e) {
              // W23：错误反馈后关闭对话框（原保持打开被测试侧判为"零响应挂起"）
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
          initial={folderDisplayName(dlg.folder)}
          onOk={async (name) => {
            try {
              await api.renameFolder(dlg.folder.id, name);
              setDlg(null);
              await refreshFolders();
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
          body={t("folder.deleteBody", { name: folderDisplayName(dlg.folder) })}
          confirmKey="common.delete"
          onConfirm={async () => {
            try {
              await api.deleteFolder(dlg.folder.id);
              setDlg(null);
              await refreshFolders();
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
