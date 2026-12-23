// W15 R-W4#3：发件箱独立页（R-20261204-024-W4 / m1-w3-fix §7.3 前端跟随）。
// 列表口径与主列表一致（R-010 多选同源规范）：状态列 queued/sending/sent/
// failed/retrying + 单条重试/取消 + 分页 20/页（共享 PagerBar）。
// 数据面 = 门面 list_outbox/list_outbox_count/retry_outbox_item/cancel_outbox_item
// （UI 零 SQL 零协议，红线 2）。色值全部 var(--c-*) tokens（红线 4）。
import React from "react";
import { useT } from "../i18n";
import { useStore } from "../store";
import { PagerBar } from "./PagerBar";

const PER = 20;

export function OutboxView() {
  const t = useT();
  const s = useStore();
  const accountId = s.selectedAccountId ?? s.accounts[0]?.id ?? null;
  React.useEffect(() => {
    void s.loadOutbox(true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [accountId]);
  const pages = Math.max(1, Math.ceil(s.outboxTotal / PER));
  const pageClamped = Math.min(s.outboxPage, pages - 1);
  const from = s.outboxTotal === 0 ? 0 : pageClamped * PER + 1;
  const to = Math.min(s.outboxTotal, (pageClamped + 1) * PER);

  return (
    <div className="settings-page outbox-page">
      <div className="settings-head">
        <h2>✉ {t("outbox.title")}</h2>
        <button className="primary" onClick={() => s.setView("mail")}>
          ← {t("settings.back")}
        </button>
      </div>
      <div className="card">
        <div className="muted" style={{ marginBottom: 8 }}>
          {t("outbox.hint", { n: s.outboxTotal })}
        </div>
        {s.outboxLoading && s.outboxItems.length === 0 && (
          <div className="empty-pane">
            <span className="spin" />
          </div>
        )}
        {!s.outboxLoading && s.outboxItems.length === 0 && (
          <div className="muted">{t("outbox.empty")}</div>
        )}
        <div className="outbox-list">
          {s.outboxItems.map((o) => {
            const actionable = o.state === "queued" || o.state === "retrying";
            return (
              <div className="outbox-row" key={o.id}>
                <span className={`receipt-chip ${o.state}`}>{t(`state.${o.state}`)}</span>
                {/* W26：定时项徽标（OutboxRecord.scheduledAt 非空即显示，§7.1 消费点） */}
                {o.scheduledAt != null && (
                  <span className="muted" title={t("compose.schedAt")}>
                    ⏰ {new Date(o.scheduledAt).toLocaleString()}
                  </span>
                )}
                <span className="outbox-rcpt" title={o.recipients.join(", ")}>
                  {o.recipients.join(", ") || "—"}
                </span>
                <span className="muted" title={o.lastError ?? ""}>
                  ×{o.attempts}
                  {o.lastError ? ` · ${o.lastError}` : ""}
                </span>
                <span style={{ flex: 1 }} />
                <button
                  disabled={!actionable}
                  onClick={() => void s.retryOutboxItem(o.id)}
                  title={t("outbox.retry")}
                >
                  ↻ {t("outbox.retry")}
                </button>
                <button
                  className="ghost"
                  disabled={!actionable}
                  onClick={() => void s.cancelOutboxItem(o.id)}
                  title={t("outbox.cancel")}
                >
                  ✕ {t("outbox.cancel")}
                </button>
              </div>
            );
          })}
        </div>
        {s.outboxTotal > 0 && (
          <PagerBar
            pageZeroBased={pageClamped}
            pages={pages}
            total={s.outboxTotal}
            from={from}
            to={to}
            onPage={(p) => void s.setOutboxPage(p)}
            perPage={PER}
            perOptions={[PER]}
            onPerPage={() => {
              /* 固定 20/页（R-010 口径单值）；下拉保 PagerBar 契约 */
            }}
            showingKey="outbox.showing"
            perLabelKey="outbox.perLabel"
            perUnitKey="outbox.perUnit"
          />
        )}
      </div>
    </div>
  );
}
