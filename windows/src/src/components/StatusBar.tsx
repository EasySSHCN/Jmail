// 底部状态条：同步状态（W12 R-030 人话分层：连接/收取文件夹/完成/失败）·
// 发件队列计数 · 离线缓存提示 · 数据目录。开发态明细（pulled/flags/orphaned）
// 收进悬停提示，UI 不裸显变量名。
import { useT } from "../i18n";
import { useStore } from "../store";
import { ConflictBar } from "./ConflictBar";
import { decodeImapUtf7 } from "./format";

export function StatusBar() {
  const t = useT();
  const s = useStore();
  const failed = s.outbox.filter((o) => o.state === "failed").length;
  const pending = s.outbox.filter((o) => o.state !== "sent").length;
  const h = s.syncHuman;
  // 2026-12-18：新邮件计数与气泡同源（MailNotifier 快照写入 store.newMailCount）——
  // 旧口径按 syncEvents.MessageFetched 跨轮累计（实测 2/4/6 与气泡 2 不一致），废弃。
  const newMail = s.newMailCount;
  // 人话分层（R-030）
  let line = t("sync.idle");
  if (s.syncActive) {
    if (h.kind === "connecting") line = t("sync.connecting");
    // R-20261216-004：显示解码后的可读夹名（不显示原始 wire mUTF-7 名，也不
    // 再用「…」截断原始串；长名由 CSS text-overflow 自适应）。
    else if (h.kind === "folder" && h.folder) line = `${t("sync.fetching")} ${decodeImapUtf7(h.folder)}`;
    else line = t("sync.checking");
  } else if (h.kind === "cancelled") {
    line = t("sync.cancelled");
  } else if (h.kind === "failed") {
    // W35-F9（卡点 C）：状态条浮出错误原文——sync-all-state failed 事件 detail /
    // 单账户 Err 已由 F8 写进 syncHuman.detail，此前只渲染通用文案，原文
    // （如「… (os error 10061)」）从未在主窗可见。点击重试语义保持不变。
    line = h.detail ? `${t("sync.failedRetry")}：${h.detail}` : t("sync.failedRetry");
  } else if (h.kind === "done" || newMail > 0) {
    line = newMail > 0 ? `${t("sync.doneNew", { n: newMail })}` : t("sync.upToDate");
  }
  const detail = `pulled=${h.pulled} · ${s.syncStatus || "sync"}`;
  const retry = () => {
    if (h.accountId != null) void s.syncAccount(h.accountId);
    else void s.syncAllAccounts();
  };

  return (
    <footer className="statusbar">
      {s.syncActive && <span className="spin" />}
      <span
        className="grow"
        title={detail}
        onClick={h.kind === "failed" ? retry : undefined}
        style={
          h.kind === "failed"
            ? {
                color: "var(--c-danger)",
                cursor: "pointer",
                overflow: "hidden",
                textOverflow: "ellipsis",
                whiteSpace: "nowrap",
              }
            : undefined
        }
      >
        {line}
      </span>
      {/* §2.1-同步-冲突提示：多端同步冲突条目（0 项时不渲染，保持状态条清爽） */}
      <ConflictBar />
      {pending > 0 && (
        <button
          title={t("outbox.title")}
          style={{ border: "none", background: "transparent", cursor: "pointer", color: "inherit", font: "inherit" }}
          onClick={() => s.setView("outbox")}
        >
          ✉ {t("compose.outbox")}: {pending}
          {failed > 0 ? ` (${failed} ${t("state.failed")})` : ""}
        </button>
      )}
      {/* R-008：数据根模式（便携/回退）+ 迁移完成提示 */}
      {s.info?.dataMode === "fallback" ? (
        <span style={{ color: "var(--c-warning)" }}>· {t("status.fallback")}</span>
      ) : (
        <span>· {t("settings.portableYes")}</span>
      )}
      {s.info?.migratedFrom && !s.migratedNoticeSeen && (
        <span style={{ color: "var(--c-success)" }}>· {t("status.migrated")}</span>
      )}
      <span style={{ maxWidth: 340, overflow: "hidden", textOverflow: "ellipsis" }}>
        · {s.info?.dataDir ?? ""}
      </span>
    </footer>
  );
}
