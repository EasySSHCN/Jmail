// §2.1-安全-反钓鱼（2026-12-13）：把 `message.risk_flags` 的**全部**风险位在阅读视图
// 以「横幅 + 明细」呈现（此前阅读窗只判 LINK_TEXT_MISMATCH 一位）。
// 位定义唯一上游 = core/crates/jmail-mail/src/lib.rs:16 `pub mod risk`（07 §12）——
// 本文件只做「位 → i18n 文案」映射，禁止自造位值；新增位须先改 core 再回来加映射。
import React from "react";
import { useT } from "../i18n";
import { RiskFlags } from "../api/types";

/** 位 → 显示名/明细文案键（顺序即展示顺序，与 core `risk` 模块逐位对应）。 */
export const RISK_BIT_ORDER: ReadonlyArray<{ bit: number; key: string; hint: string }> = [
  { bit: RiskFlags.SPOOFED_DISPLAY, key: "risk.spoofedDisplay", hint: "risk.spoofedDisplayHint" },
  { bit: RiskFlags.REPLYTO_MISMATCH, key: "risk.replyToMismatch", hint: "risk.replyToMismatchHint" },
  { bit: RiskFlags.AUTH_RESULTS_FAIL, key: "risk.authResultsFail", hint: "risk.authResultsFailHint" },
  { bit: RiskFlags.LINK_TEXT_MISMATCH, key: "risk.linkTextMismatch", hint: "risk.linkTextMismatchHint" },
  {
    bit: RiskFlags.DANGEROUS_ATTACHMENT,
    key: "risk.dangerousAttachment",
    hint: "risk.dangerousAttachmentHint",
  },
];

/** 命中风险位 → 文案键列表（0 命中 = 空数组，调用方据此不渲染）。 */
export function riskKeysOf(flags: number): Array<{ key: string; hint: string }> {
  return RISK_BIT_ORDER.filter((r) => (flags & r.bit) !== 0).map((r) => ({
    key: r.key,
    hint: r.hint,
  }));
}

/** 全位反钓鱼横幅（横幅标题=命中位数与逐项显示名；明细=逐位说明，默认收起）。
 *  `variant="inline"` 用于阅读窗动作条下方；`variant="pane"` 用于主窗阅读区。 */
export function RiskBanner({ flags, variant = "inline" }: { flags: number; variant?: "inline" | "pane" }) {
  const t = useT();
  const hits = riskKeysOf(flags);
  const [open, setOpen] = React.useState(false);
  if (hits.length === 0) return null;
  return (
    <div className={`riskbanner riskbanner-${variant}`} role="alert">
      <div className="riskbanner-head">
        <span className="riskbanner-title">⚠ {t("risk.bannerTitle", { n: hits.length })}</span>
        <span className="riskbanner-chips">
          {hits.map((h) => (
            <span key={h.key} className="riskbanner-chip">
              {t(h.key)}
            </span>
          ))}
        </span>
        <button className="riskbanner-toggle" onClick={() => setOpen((v) => !v)}>
          {open ? t("risk.detailHide") : t("risk.detailShow")}
        </button>
      </div>
      {open && (
        <ul className="riskbanner-list">
          {hits.map((h) => (
            <li key={h.key}>
              <strong>{t(h.key)}</strong>
              <span className="muted"> {t(h.hint)}</span>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
