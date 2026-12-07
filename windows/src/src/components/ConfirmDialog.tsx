// W11 R-20261204-010：通用确认对话框（标题 + 正文 + 确认/取消；Esc=取消、Enter=确认）。
// 与 ErrorDialog 同 overlay 风格；默认焦点 = 取消（防 Enter 误触破坏性操作）。
import React from "react";
import { useT } from "../i18n";

export function ConfirmDialog({
  title,
  body,
  confirmKey,
  onConfirm,
  onCancel,
}: {
  title: string;
  body: string;
  confirmKey: string;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  const t = useT();
  const cancelRef = React.useRef<HTMLButtonElement>(null);
  React.useEffect(() => {
    cancelRef.current?.focus();
  }, []);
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
        <p className="warnbody">{body}</p>
        <div className="dlg-actions">
          <button className="primary" onClick={onConfirm}>
            {t(confirmKey)}
          </button>
          <button ref={cancelRef} className="ghost cancel-btn" onClick={onCancel}>
            {t("common.cancel")}
          </button>
        </div>
      </div>
    </div>
  );
}
