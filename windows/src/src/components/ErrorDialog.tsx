// 错误弹窗规范：用户可读文案置顶 + 技术详情默认折叠（任务书 §6 错误规范）。
import React from "react";
import { useT } from "../i18n";
import { useStore } from "../store";

export function ErrorDialog() {
  const t = useT();
  const s = useStore();
  const [openTech, setOpenTech] = React.useState(false);
  const err = s.err;
  React.useEffect(() => {
    setOpenTech(false);
  }, [err?.tech]);

  if (!err) return null;
  return (
    <div className="modal-mask">
      <div className="modal errdlg" role="alertdialog">
        <div className="m-head">
          <span>⚠ {t("err.title")}</span>
          <button className="ghost" onClick={s.clearError}>✕</button>
        </div>
        <div className="m-body">
          <div style={{ fontSize: 14 }}>{err.user}</div>
          <div>
            <button className="ghost" onClick={() => setOpenTech((v) => !v)}>
              {openTech ? "▾" : "▸"} {t("err.techDetail")}
            </button>
            {openTech && <div className="tech">{err.tech}</div>}
          </div>
        </div>
        <div className="m-foot">
          <button className="primary" onClick={s.clearError}>
            {t("err.close")}
          </button>
        </div>
      </div>
    </div>
  );
}
