// LB 2026-12-14：主界面「新版本横幅」组件（参照 EasySSH #updateBanner：顶部
// 横幅 + 下载动作；品牌区规范不适用——无 LOGO 场景）。渲染位置 = TopBar 之下
// 全宽一行；跟随深/浅主题（样式全部走 tokens 派生 CSS 变量，无新色值）。
// 「前往下载」走 api.openExternal → 壳侧 open_external（ADR v0.1y 外链双层
// 接管在 core/壳侧实现，前端复用既有入口，与设置页「去官网手动下载」同链路）。
import { useT } from "../i18n";
import { api } from "../api/client";
import { useStore } from "../store";
import { dismissBanner, useUpdateBanner } from "../updateBanner";
import { truncateNotes } from "../updateLogic";

/** 官网下载页（横幅「前往下载」直达）。 */
export const DOWNLOAD_URL = "https://jmail.cn/download.html";

export function UpdateBanner() {
  const t = useT();
  const banner = useUpdateBanner();
  const setView = useStore((s) => s.setView);
  if (!banner.show || !banner.info) return null;
  const info = banner.info;
  return (
    <div
      className={`updatebanner ${info.forced ? "updatebanner-forced" : ""}`}
      role={info.forced ? "alert" : "status"}
    >
      <span className="updatebanner-title">⬆ {t("updater.bannerTitle", { v: info.version })}</span>
      {info.notes && <span className="updatebanner-notes">{truncateNotes(info.notes)}</span>}
      <span className="updatebanner-actions">
        <button onClick={() => setView("settings")}>{t("updater.bannerView")}</button>
        <button className="primary" onClick={() => void api.openExternal(DOWNLOAD_URL)}>
          {t("updater.bannerDownload")}
        </button>
        {banner.closable && (
          <button
            className="updatebanner-close"
            aria-label={t("updater.ignore")}
            title={t("updater.ignore")}
            onClick={dismissBanner}
          >
            ✕
          </button>
        )}
      </span>
    </div>
  );
}
