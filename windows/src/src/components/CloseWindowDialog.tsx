// 2026-12-17 项目负责人：主窗关闭行为询问对话框（壳侧 CloseRequested → emit "close-requested" 触发）。
// 两选项：最小化到托盘 / 完全关闭（托盘也退出）；选择即记忆（写 ui-config closeBehavior）
// 并立即生效；下次点 X 按记忆直接执行，不再弹。Esc/取消 = 仅关闭本对话框、不改偏好。
import React from "react";
import { useT } from "../i18n";
import { api } from "../api/client";
import { dialogChoiceToBehavior, type CloseDialogChoice } from "../closeBehavior";
import { useStore } from "../store";

export function CloseWindowDialog({ onDismiss }: { onDismiss: () => void }) {
  const t = useT();
  const [busy, setBusy] = React.useState<CloseDialogChoice | null>(null);
  const [err, setErr] = React.useState("");
  const cancelRef = React.useRef<HTMLButtonElement>(null);

  React.useEffect(() => {
    cancelRef.current?.focus();
  }, []);

  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && busy === null) onDismiss();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [busy, onDismiss]);

  const choose = async (choice: CloseDialogChoice) => {
    if (busy) return;
    setBusy(choice);
    setErr("");
    try {
      // 对话框选择与设置页三态共用同一记忆动作：store 同步 + ui-config 落盘
      await useStore.getState().setCloseBehavior(dialogChoiceToBehavior(choice));
      if (choice === "tray") {
        await api.minimizeMainToTray();
      } else {
        await api.quitFromCloseDialog();
      }
      onDismiss();
    } catch (e) {
      setErr(e instanceof Error ? e.message : String(e));
      setBusy(null);
    }
  };

  return (
    <div className="dlg-overlay" role="dialog" aria-modal="true" aria-labelledby="close-window-dialog-title">
      <div className="dlg">
        <h3 id="close-window-dialog-title">{t("closeDialog.title")}</h3>
        <p className="warnbody">{t("closeDialog.body")}</p>
        <div className="dlg-options">
          <button
            className="dlg-option"
            disabled={busy !== null}
            onClick={() => void choose("tray")}
          >
            <strong>{t("closeDialog.tray")}</strong>
            <span className="muted">{t("closeDialog.trayHint")}</span>
          </button>
          <button
            className="dlg-option"
            disabled={busy !== null}
            onClick={() => void choose("quit")}
          >
            <strong>{t("closeDialog.quit")}</strong>
            <span className="muted">{t("closeDialog.quitHint")}</span>
          </button>
        </div>
        {err && (
          <div className="muted" style={{ color: "var(--c-danger)", marginTop: 8 }}>
            {err}
          </div>
        )}
        <div className="dlg-actions">
          <button
            ref={cancelRef}
            className="ghost cancel-btn"
            disabled={busy !== null}
            onClick={onDismiss}
          >
            {t("common.cancel")}
          </button>
        </div>
      </div>
    </div>
  );
}
