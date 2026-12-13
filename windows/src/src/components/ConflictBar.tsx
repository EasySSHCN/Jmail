// 2026-12-13 §2.1-同步-冲突提示：多端同步冲突条（Windows 主界面常驻）。
// 门面：core/crates/jmail-api/src/lib.rs:4864 `list_conflicts` / :4875 `resolve_conflict`
// （KeepSide::Local = 重置 pending 下次回放以本地为准；Remote = 标记 done 丢弃本地意图）。
// 挂载点：components/StatusBar.tsx 底部状态条（主窗常驻、已有的同步状态栏位）。
// 自持状态（不并入 store）：进入时拉一次 + 每次同步事件后去抖重拉 + 裁决后重拉。
import React from "react";
import { useT } from "../i18n";
import { api, onSyncEvent } from "../api/client";
import type { ConflictRecord } from "../api/types";

function fmtTime(ms: number): string {
  if (!ms) return "—";
  try {
    return new Date(ms).toLocaleString();
  } catch {
    return String(ms);
  }
}

export function ConflictBar() {
  const t = useT();
  const [items, setItems] = React.useState<ConflictRecord[]>([]);
  const [open, setOpen] = React.useState(false);
  const [busy, setBusy] = React.useState(false);
  const [err, setErr] = React.useState<string | null>(null);

  const refresh = React.useCallback(async () => {
    try {
      const rows = await api.listConflicts(0, 100);
      setItems(rows);
      setErr(null);
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e));
    }
  }, []);

  React.useEffect(() => {
    void refresh();
  }, [refresh]);

  // 冲突在同步回放阶段产生：收到 sync-event 后去抖重拉计数
  React.useEffect(() => {
    let timer = 0;
    let un: (() => void) | undefined;
    void onSyncEvent(() => {
      window.clearTimeout(timer);
      timer = window.setTimeout(() => void refresh(), 800);
    }).then((u) => {
      un = u;
    });
    return () => {
      window.clearTimeout(timer);
      un?.();
    };
  }, [refresh]);

  const resolve = async (opId: number, keepLocal: boolean) => {
    if (busy) return;
    setBusy(true);
    try {
      await api.resolveConflict(opId, keepLocal);
      await refresh();
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  if (items.length === 0 && !open) return null;

  return (
    <>
      <button
        className="statusbar-conflicts"
        title={t("conflict.title")}
        onClick={() => {
          setOpen(true);
          void refresh();
        }}
      >
        ⚠ {t("conflict.count", { n: items.length })}
      </button>
      {open && (
        <div className="dlg-overlay" role="dialog" aria-modal="true">
          <div className="dlg conflictdlg">
            <h3>{t("conflict.title")}</h3>
            <p className="muted">{t("conflict.hint")}</p>
            {err && <div className="riskbar">⚠ {err}</div>}
            {items.length === 0 && <p className="muted">{t("conflict.empty")}</p>}
            <div className="conflict-list">
              {items.map((c) => (
                <div key={c.opId} className="conflict-row">
                  <div className="conflict-meta">
                    <strong>{t("conflict.op", { op: c.opType })}</strong>
                    <span className="muted">
                      {" "}
                      · {t("conflict.attempts", { n: c.attempts })} · {fmtTime(c.createdAt)}
                    </span>
                  </div>
                  <div className="conflict-payload" title={c.payloadJson}>
                    {c.payloadJson || "—"}
                  </div>
                  <div className="conflict-actions">
                    <button disabled={busy} onClick={() => void resolve(c.opId, true)}>
                      {t("conflict.keepLocal")}
                    </button>
                    <button disabled={busy} onClick={() => void resolve(c.opId, false)}>
                      {t("conflict.keepRemote")}
                    </button>
                  </div>
                </div>
              ))}
            </div>
            <div className="dlg-actions">
              <button className="ghost cancel-btn" onClick={() => setOpen(false)}>
                {t("common.close")}
              </button>
            </div>
          </div>
        </div>
      )}
    </>
  );
}
