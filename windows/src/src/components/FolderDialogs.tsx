// W12 R-010/011：右键菜单对话框群——名称输入（新建/重命名共用）、special_use
// 映射（账号级 special_use→remote_name 绑定编辑，Foxmail 同构四项）、邮件统计
// （总数+库内占用+各文件夹表格）、账号访问密码（本地 UI 软锁，localStorage hash；
// 非安全边界，报告注明）。全部 dlg-overlay 风格与既有对话框一致。
import React from "react";
import { useT } from "../i18n";
import { api } from "../api/client";
import { useStore } from "../store";
import { fmtSize, decodeImapUtf7 } from "./format";
import { folderPathLabel } from "./folderTree";
import type { FolderDto, FolderStats, SpecialUse } from "../api/types";

/** W35⑩：弹窗选项名——按 parent_id 显示层级路径（各段为叶名/特殊夹本地化名）；
 * R-101⑨：括号内服务器真实名不显示，远端 wire 全名放 option title 悬浮提示。
 * R-20261216：绑定值仍是 folder.id，core 映射落完整 remote_name。 */
function optionBaseName(f: FolderDto): string {
  return decodeImapUtf7(f.displayName) || decodeImapUtf7(f.remoteName);
}

function optionLabel(f: FolderDto, folders: FolderDto[]): string {
  return folderPathLabel(folders, f);
}

/** W35 B4：远端名≠显示名时作为 option title 提示；同名返回 undefined 不加 title */
function optionTitle(f: FolderDto): string | undefined {
  const remote = decodeImapUtf7(f.remoteName);
  return remote === optionBaseName(f) ? undefined : remote;
}

/** 账号访问软锁 hash（本地 UI 锁；非安全边界） */
function lockHash(s: string): string {
  let h = 5381;
  for (let i = 0; i < s.length; i++) h = ((h << 5) + h + s.charCodeAt(i)) | 0;
  return `h${(h >>> 0).toString(16)}`;
}
export function accountLockKey(accountId: number): string {
  return `jmail.lock.${accountId}`;
}

/** 名称输入对话框（新建文件夹 / 重命名共用） */
export function NameDialog({
  title,
  initial,
  onOk,
  onCancel,
}: {
  title: string;
  initial?: string;
  onOk: (name: string) => Promise<void>;
  onCancel: () => void;
}) {
  const t = useT();
  const [name, setName] = React.useState(initial ?? "");
  const inputRef = React.useRef<HTMLInputElement>(null);
  React.useEffect(() => inputRef.current?.focus(), []);
  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onCancel();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onCancel]);
  return (
    <div className="dlg-overlay" role="dialog" aria-modal="true">
      <div className="dlg">
        <h3>{title}</h3>
        <input
          ref={inputRef}
          className="search"
          style={{ width: "100%" }}
          value={name}
          onChange={(e) => setName(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && name.trim()) void onOk(name.trim());
          }}
        />
        <div className="dlg-actions">
          <button className="primary" disabled={!name.trim()} onClick={() => void onOk(name.trim())}>
            {t("common.ok")}
          </button>
          <button className="ghost cancel-btn" onClick={onCancel}>
            {t("common.cancel")}
          </button>
        </div>
      </div>
    </div>
  );
}

const SPECIAL_USES: Array<{ key: SpecialUse; labelKey: string; cnName: string }> = [
  { key: "inbox", labelKey: "map.inbox", cnName: "收件箱" },
  { key: "drafts", labelKey: "map.drafts", cnName: "草稿箱" },
  { key: "sent", labelKey: "map.sent", cnName: "已发送邮件" },
  { key: "trash", labelKey: "map.trash", cnName: "已删除邮件" },
  { key: "junk", labelKey: "map.junk", cnName: "垃圾邮件" },
  { key: "archive", labelKey: "map.archive", cnName: "归档" },
  { key: "all", labelKey: "map.all", cnName: "所有邮件" },
  { key: "flagged", labelKey: "map.flagged", cnName: "已加星标" },
  { key: "important", labelKey: "map.important", cnName: "重要" },
];

/** special_use 映射对话框（账号级绑定表：每个 special_use 下拉选远端文件夹） */
export function MappingDialog({
  folders,
  onDone,
  onCancel,
}: {
  folders: FolderDto[];
  onDone: () => Promise<void>;
  onCancel: () => void;
}) {
  const t = useT();
  const s = useStore();
  // R-20261216-004：打开时重新 listFolders 一次——防同步刚落库的文件夹
  // 因 store 旧 state 未进候选（列表初值用 props，拉取成功后替换）。
  const initialAssign = (fs: FolderDto[]): Record<string, number | null> => {
    const init: Record<string, number | null> = {};
    for (const su of SPECIAL_USES) {
      const f = fs.find((x) => x.specialUse === su.key);
      init[su.key] = f ? f.id : null;
    }
    return init;
  };
  const [list, setList] = React.useState<FolderDto[]>(folders);
  const [assign, setAssign] = React.useState<Record<string, number | null>>(() => initialAssign(folders));
  const touched = React.useRef<Set<string>>(new Set());
  React.useEffect(() => {
    const aid = s.selectedAccountId ?? folders[0]?.accountId ?? null;
    if (aid == null) return;
    let cancelled = false;
    void api
      .listFolders(aid)
      .then((freshRaw) => {
        if (cancelled) return;
        const fresh = useStore.getState().normalizeFolders(freshRaw);
        setList(fresh);
        // 未被子触动的用途按最新列表回填绑定
        setAssign((prev) => {
          const next = initialAssign(fresh);
          for (const su of SPECIAL_USES) {
            if (touched.current.has(su.key)) next[su.key] = prev[su.key];
          }
          return next;
        });
        if (useStore.getState().selectedAccountId === aid) {
          useStore.setState({ folders: fresh });
        }
      })
      .catch(() => {
        /* 拉取失败：保留 props 初始列表 */
      });
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const setBind = (su: SpecialUse, folderId: number | null) => {
    touched.current.add(su);
    setAssign((prev) => ({ ...prev, [su]: folderId }));
  };
  const save = async () => {
    try {
      // 清除：原绑定为某文件夹但新分配不再指向它的 → 置 null
      for (const f of list) {
        const boundTo = SPECIAL_USES.find((su) => assign[su.key] === f.id);
        if (!boundTo && f.specialUse) {
          await api.setFolderMapping(f.id, null);
        }
      }
      // W14 R-047：映射保存联动中文 display_name（UI 左栏显示 displayName——
      // 映射后中文即时可见，无需等远端重同步）
      for (const su of SPECIAL_USES) {
        const target = assign[su.key];
        if (target != null) {
          const f = list.find((x) => x.id === target);
          if (f && f.specialUse !== su.key) {
            await api.setFolderMapping(target, su.key, su.cnName);
          }
        }
      }
      // W14 R-080：归档重复去重保护——保存后同 special_use 出现多夹时，仅保留
      // 本轮指定目标，其余清除绑定（转普通夹）→「点击一个两个都选中」联动消失。
      // （根因防御：映射「归档→其他文件夹下某夹」时旧夹绑定清除与远端同步竞态
      // 可产生第二归档夹——此处二次收敛。）
      const fresh = await api.listFolders(s.selectedAccountId ?? list[0]?.accountId ?? folders[0]?.accountId ?? 0);
      for (const su of SPECIAL_USES) {
        const dupes = fresh.filter((x) => x.specialUse === su.key);
        const keep = assign[su.key];
        for (const d of dupes) {
          if (d.id !== keep) {
            await api.setFolderMapping(d.id, null);
          }
        }
      }
      await onDone();
    } catch (e) {
      s.showError(e);
    }
  };
  return (
    <div className="dlg-overlay" role="dialog" aria-modal="true">
      <div className="dlg" style={{ minWidth: 420 }}>
        <h3>{t("map.title")}</h3>
        <div className="muted" style={{ marginBottom: 8 }}>
          {t("map.hint")}
        </div>
        {SPECIAL_USES.map((su) => (
          <div className="rowline" key={su.key}>
            <span className="label" style={{ width: 110 }}>
              {t(su.labelKey)}
            </span>
            <select
              className="att-perselect"
              style={{ flex: 1, fontSize: "var(--fs-sm)" }}
              value={assign[su.key] ?? ""}
              onChange={(e) => setBind(su.key, e.target.value ? Number(e.target.value) : null)}
            >
              <option value="">（未绑定）</option>
              {list.filter((f) => f.isSelectable !== false).map((f) => (
                <option key={f.id} value={f.id} title={optionTitle(f)}>
                  {optionLabel(f, list)}
                </option>
              ))}
            </select>
          </div>
        ))}
        <div className="dlg-actions">
          <button className="primary" onClick={() => void save()}>
            {t("common.ok")}
          </button>
          <button className="ghost cancel-btn" onClick={onCancel}>
            {t("common.cancel")}
          </button>
        </div>
      </div>
    </div>
  );
}

/** 邮件统计对话框（总数 + 磁盘占用 + 各文件夹表格） */
export function StatsDialog({
  accountId,
  onCancel,
}: {
  accountId: number;
  onCancel: () => void;
}) {
  const t = useT();
  const [stats, setStats] = React.useState<FolderStats | null>(null);
  React.useEffect(() => {
    void api.folderStats(accountId).then(setStats).catch(() => setStats(null));
  }, [accountId]);
  return (
    <div className="dlg-overlay" role="dialog" aria-modal="true">
      <div className="dlg" style={{ minWidth: 480 }}>
        <h3>{t("stats.title")}</h3>
        {!stats ? (
          <div className="muted">{t("stats.loading")}</div>
        ) : (
          <>
            <div className="rowline">
              <span className="label">{t("stats.totalMessages")}</span>
              <span className="kv">{stats.totalMessages}</span>
            </div>
            <div className="rowline">
              <span className="label">{t("stats.totalBytes")}</span>
              <span className="kv">{fmtSize(stats.totalBytes)}</span>
            </div>
            <div className="stats-table-wrap">
              <table className="stats-table">
                <thead>
                  <tr>
                    <th>{t("stats.folder")}</th>
                    <th style={{ textAlign: "right" }}>{t("stats.messages")}</th>
                    <th style={{ textAlign: "right" }}>{t("stats.bytes")}</th>
                  </tr>
                </thead>
                <tbody>
                  {stats.folders.map((r) => (
                    <tr key={r.folderId}>
                      <td>{decodeImapUtf7(r.name)}</td>
                      <td style={{ textAlign: "right" }}>{r.messages}</td>
                      <td style={{ textAlign: "right" }}>{fmtSize(r.bytes)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </>
        )}
        <div className="dlg-actions">
          <button className="ghost cancel-btn" onClick={onCancel}>
            {t("common.close")}
          </button>
        </div>
      </div>
    </div>
  );
}

/** W14 R-048/R-081：转移/复制对话框（目标文件夹选择——同账号；mode 定文案与执行） */
export function MoveDialog({
  folders,
  mode = "move",
  onConfirm,
  onCancel,
}: {
  folders: FolderDto[];
  mode?: "move" | "copy";
  onConfirm: (targetFolderId: number) => Promise<void>;
  onCancel: () => void;
}) {
  const t = useT();
  const s = useStore();
  const cur = s.message?.record.folderId ?? null;
  const candidates = folders.filter((f) => f.id !== cur && f.isSelectable !== false);
  const [target, setTarget] = React.useState<number | null>(candidates[0]?.id ?? null);
  return (
    <div className="dlg-overlay" role="dialog" aria-modal="true">
      <div className="dlg">
        <h3>{mode === "copy" ? t("folder.copyTitle") : t("folder.moveTitle")}</h3>
        <div className="rowline">
          <span className="label">{mode === "copy" ? t("folder.copyTo") : t("folder.moveTo")}</span>
          <select
            className="att-perselect"
            /* W35⑩：下拉宽度钳制（flex:1 铺满整行 = LB「下拉过宽」；上限 360px） */
            style={{ flex: 1, minWidth: 200, maxWidth: 360, fontSize: "var(--fs-sm)" }}
            value={target ?? ""}
            onChange={(e) => setTarget(Number(e.target.value))}
          >
            {candidates.map((f) => (
              <option key={f.id} value={f.id} title={optionTitle(f)}>
                {optionLabel(f, folders)}
              </option>
            ))}
          </select>
        </div>
        <div className="dlg-actions">
          <button
            className="primary"
            disabled={target == null}
            onClick={() => target != null && void onConfirm(target)}
          >
            {mode === "copy" ? t("folder.copyOk") : t("folder.moveOk")}
          </button>
          <button className="ghost cancel-btn" onClick={onCancel}>
            {t("common.cancel")}
          </button>
        </div>
      </div>
    </div>
  );
}

/** 账号访问密码对话框（本地 UI 软锁：设 / 改 / 取消[清除]） */
export function LockDialog({
  accountId,
  hasLock,
  onCancel,
}: {
  accountId: number;
  hasLock: boolean;
  onCancel: () => void;
}) {
  const t = useT();
  const s = useStore();
  const [pw, setPw] = React.useState("");
  const save = (clear = false) => {
    if (clear) {
      localStorage.removeItem(accountLockKey(accountId));
    } else if (pw.length >= 4) {
      localStorage.setItem(accountLockKey(accountId), lockHash(pw));
    } else {
      s.showToast("lock.tooShort");
      return;
    }
    s.showToast(clear ? "lock.removed" : "lock.saved");
    onCancel();
  };
  return (
    <div className="dlg-overlay" role="dialog" aria-modal="true">
      <div className="dlg">
        <h3>{t("lock.title")}</h3>
        <div className="muted" style={{ marginBottom: 8 }}>
          {t("lock.hint")}
        </div>
        <input
          className="search"
          style={{ width: "100%" }}
          type="password"
          placeholder={t("lock.placeholder")}
          value={pw}
          onChange={(e) => setPw(e.target.value)}
        />
        <div className="dlg-actions">
          <button className="primary" disabled={pw.length < 4} onClick={() => save()}>
            {hasLock ? t("lock.change") : t("lock.set")}
          </button>
          {hasLock && <button onClick={() => save(true)}>{t("lock.remove")}</button>}
          <button className="ghost cancel-btn" onClick={onCancel}>
            {t("common.cancel")}
          </button>
        </div>
      </div>
    </div>
  );
}
