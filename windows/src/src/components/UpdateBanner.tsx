// 项目负责人 2026-12-14：主界面「新版本横幅」组件（参照 EasySSH #updateBanner：顶部
// 横幅 + 下载动作；品牌区规范不适用——无 LOGO 场景）。渲染位置 = TopBar 之下
// 全宽一行；跟随深/浅主题（样式全部走 tokens 派生 CSS 变量，无新色值）。
//
// R-20261214-008（项目负责人 截图实证缺陷修正）——参照 XDownload 横幅升级 UX（见
// updateLogic.ts 顶部注释要点）：
// ① 移除「查看更新」按钮（原 onClick 无行为项）；
// ② 「前往下载」→「点击升级」：点击走 api.performUpdate 全链升级（W42 六模块），
//    横幅内嵌进度条——percent 有值=确定进度，null=不定态滚动条（XDownload 同款）；
// ③ 阶段文案 CHECK/VERIFY_MANIFEST/DOWNLOAD/VERIFY_FILE/SWAP → 三语短文案；
// ④ 终态 ok →「升级完成，重启后生效」；失败 → 失败短文案 + 「去官网手动下载」
//    （openExternal 兜底，key=updater.manualDl 三语已有）；
// ⑤ 升级进行中禁重复点击；forced 横幅不可关闭；普通版可关闭（进行中关闭=后台
//    继续，进度态在共享 store，重开恢复）。
import React from "react";
import { useT } from "../i18n";
import { api } from "../api/client";
import {
  attachUpdateEvents,
  dismissBanner,
  startUpgradeFromBanner,
  useUpdateBanner,
  useUpgradeState,
} from "../updateBanner";
import { truncateNotes } from "../updateLogic";

/** 官网下载页（失败降级「去官网手动下载」直达；与设置页同链路 openExternal，
 * ADR v0.1y 外链双层接管在 core/壳侧实现）。 */
export const DOWNLOAD_URL = "https://jmail.cn/download.html";

/** 升级阶段 → i18n key（小写归一后映射；未知 phase 走通用「升级进行中」文案）。 */
const PHASE_KEY: Record<string, string> = {
  check: "updater.bannerPhaseCheck",
  verify_manifest: "updater.bannerPhaseManifest",
  download: "updater.bannerPhaseDownload",
  verify_file: "updater.bannerPhaseVerifyFile",
  swap: "updater.bannerPhaseSwap",
};

export function UpdateBanner() {
  const t = useT();
  const banner = useUpdateBanner();
  const upg = useUpgradeState();
  React.useEffect(() => attachUpdateEvents(), []);
  if (!banner.show || !banner.info) return null;
  const info = banner.info;
  const running = upg.status === "running";
  const failed = upg.status === "failed";
  const done = upg.status === "done";
  const indeterminate = running && upg.percent == null;
  const phaseText = running ? t(PHASE_KEY[upg.phase] ?? "updater.performing") : "";
  return (
    <div
      className={`updatebanner ${info.forced ? "updatebanner-forced" : ""} ${
        failed ? "updatebanner-failed" : ""
      }`}
      role={info.forced ? "alert" : "status"}
    >
      <span className="updatebanner-title">⬆ {t("updater.bannerTitle", { v: info.version })}</span>
      {info.notes && <span className="updatebanner-notes">{truncateNotes(info.notes)}</span>}
      {done && (
        <span className="updatebanner-phase">
          {t("updater.bannerDone")} · {t("updater.bannerDoneNote")}
        </span>
      )}
      {failed && (
        <span className="updatebanner-phase updatebanner-phase-fail">
          {t("updater.bannerFail")}
          {upg.message ? ` — ${upg.message}` : ""}
        </span>
      )}
      {running && (
        <span className="updatebanner-phase">
          {phaseText}
          <span
            className="updatebanner-progress"
            role="progressbar"
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={indeterminate ? undefined : Math.round(upg.percent ?? 0)}
          >
            <span
              className={`updatebanner-progress-fill ${indeterminate ? "is-indeterminate" : ""}`}
              style={indeterminate ? undefined : { width: `${upg.percent ?? 0}%` }}
            />
          </span>
        </span>
      )}
      <span className="updatebanner-actions">
        {done ? null : (
          <button
            className="primary"
            disabled={running}
            onClick={() => startUpgradeFromBanner()}
          >
            {running ? phaseText || t("updater.performing") : t("updater.bannerUpgrade")}
          </button>
        )}
        {failed && (
          <button onClick={() => void api.openExternal(DOWNLOAD_URL)}>
            {t("updater.manualDl")}
          </button>
        )}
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
