// 撰写窗（开发阶段 纯文本编辑器）：Ctrl+Enter 发送 · Ctrl+S 存草稿 · Esc 关闭（01 §3.4 撰写预设）。
// 发送回执 → outbox 状态条（queued/sent/retrying/failed + 重试）。
// 开发阶段 接线（相关改进 P1①）：定时发送——发送按钮旁「定时」下拉（原生 datetime-local）
// →「定时发送」确认 → send_mail scheduledAt 分流入队（core 到点 process_outbox 投递）。
// 开发阶段 相关改进：附件全套——「添加附件」（rfd 多选 + 清单 + 移除 + 总大小）；
// 回复/转发弹窗勾选「带原邮件附件」（默认不带；发送时逐附件取字节随 multipart/mixed
// 编码）。开发阶段 相关改进：「发送」改「立即发送」+ 定时态隐藏立即发送（取消定时恢复）。
import React from "react";
import { useT } from "../i18n";
import { api } from "../api/client";
import { fmtSize } from "./format";
import { useStore } from "../store";
import type { ComposeAttachment } from "../api/types";

/** datetime-local 值格式（本地时区 yyyy-MM-DDTHH:mm；默认 = 现在 +1h） */
function defaultScheduleValue(): string {
  const d = new Date(Date.now() + 3600_000);
  d.setSeconds(0, 0);
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}`;
}

/** b64 长度 → 原始字节数（附件总大小展示口径；padding 误差可忽略） */
function b64Bytes(b64: string): number {
  return Math.max(0, Math.floor(b64.length * 0.75) - 2);
}

/** §2.1 大附件提示阈值：与 core 同口径——core/crates/jmail-protocol/src/smtp.rs:22
 *  `SMTP_UNKNOWN_SIZE_WARN_BYTES: usize = 25 * 1024 * 1024`（服务器未宣告 SIZE 时按
 *  25MB 预警线拦截，smtp.rs:463）。前端只做投递前提示，不改拦截口径。 */
const ATT_WARN_BYTES = 25 * 1024 * 1024;

export function ComposeWindow() {
  const t = useT();
  const s = useStore();
  const init = s.composeInit;
  const defaultAccount = s.selectedAccountId ?? s.accounts[0]?.id ?? 0;

  const [accountId, setAccountId] = React.useState<number>(init?.accountId || defaultAccount);
  const [to, setTo] = React.useState(init?.to.join(", ") ?? "");
  const [cc, setCc] = React.useState("");
  const [bcc, setBcc] = React.useState("");
  const [subject, setSubject] = React.useState(init?.subject ?? "");
  const [body, setBody] = React.useState((init?.quote ?? "") + (init ? "\n" : ""));
  const [sending, setSending] = React.useState(false);
  const [receipt, setReceipt] = React.useState<{
    state: string; detail: string; outboxId: number;
  } | null>(null);
  const [showCc, setShowCc] = React.useState(false);
  // 开发阶段：定时发送（schedOpen = 选择器展开；schedAt = datetime-local 原生值）
  // 开发阶段 相关改进：schedOpen = true 即「定时态」——「立即发送」按钮隐藏，取消恢复。
  const [schedOpen, setSchedOpen] = React.useState(false);
  const [schedAt, setSchedAt] = React.useState(defaultScheduleValue);
  // 开发阶段 相关改进：外发附件清单（rfd 多选加入；可逐个移除）
  const [atts, setAtts] = React.useState<ComposeAttachment[]>([]);
  // 开发阶段 相关改进③：带原邮件附件（回复/转发弹窗；默认不带）
  const [bringSourceAtts, setBringSourceAtts] = React.useState(false);
  const toRef = React.useRef<HTMLInputElement>(null);

  React.useEffect(() => {
    toRef.current?.focus();
  }, []);

  const splitAddrs = (v: string): string[] =>
    v.split(/[,;，；\s]+/).map((x) => x.trim()).filter((x) => x.includes("@"));

  /** 添加附件（系统文件选择器多选；取消 = []） */
  const addAttachments = async () => {
    try {
      const picked = await api.pickAttachmentFiles();
      if (picked.length === 0) return;
      setAtts((prev) => [
        ...prev,
        ...picked.map((p) => ({
          filename: p.name,
          mimeType: guessMime(p.name),
          dataB64: p.rawB64,
        })),
      ]);
    } catch (e) {
      s.showError(e);
    }
  };

  /** 开发阶段 相关改进③：收集最终附件集 = 手动添加 + 原邮件附件（勾选时逐个取字节） */
  const collectAttachments = async (): Promise<ComposeAttachment[] | null> => {
    const out: ComposeAttachment[] = [...atts];
    if (bringSourceAtts && init?.mode && init.sourceMessageId != null) {
      const src = init.sourceAttachments ?? [];
      for (const a of src) {
        try {
          const b64 = await api.getAttachmentBytes(init.sourceMessageId, a.id);
          out.push({ filename: a.filename, mimeType: a.mimeType, dataB64: b64 });
        } catch (e) {
          s.showError(e);
          s.showToast("compose.attFetchFail");
          return null;
        }
      }
    }
    return out;
  };

  const buildDto = (attachments: ComposeAttachment[]) => ({
    accountId,
    identityId: null,
    to: splitAddrs(to),
    cc: splitAddrs(cc),
    bcc: splitAddrs(bcc),
    subject: subject || null,
    bodyText: body,
    attachments: attachments.length > 0 ? attachments : undefined,
  });

  const doSend = async () => {
    if (splitAddrs(to).length === 0) {
      s.showToast("compose.needTo");
      return;
    }
    setSending(true);
    const finalAtts = await collectAttachments();
    if (finalAtts == null) {
      setSending(false);
      return;
    }
    const dto = buildDto(finalAtts);
    const r = await s.sendMail(dto, subject || "(无主题)");
    setSending(false);
    if (r) {
      setReceipt({ state: r.state, detail: r.detail, outboxId: r.outboxId });
      if (r.state === "sent" || r.state === "queued") {
        window.setTimeout(() => s.closeCompose(), 800);
      }
    }
  };

  /** 开发阶段：定时发送确认（未来时刻 → scheduledAt 分流入队；过期 = 提示重选） */
  const doSchedule = async () => {
    if (splitAddrs(to).length === 0) {
      s.showToast("compose.needTo");
      return;
    }
    const ts = new Date(schedAt).getTime();
    if (!Number.isFinite(ts) || ts <= Date.now()) {
      s.showToast("compose.schedPast");
      return;
    }
    setSending(true);
    const finalAtts = await collectAttachments();
    if (finalAtts == null) {
      setSending(false);
      return;
    }
    const dto = { ...buildDto(finalAtts), scheduledAt: ts };
    const r = await s.sendMail(dto, subject || "(无主题)");
    setSending(false);
    if (r && r.state === "queued") {
      setSchedOpen(false);
      setReceipt({ state: r.state, detail: r.detail, outboxId: r.outboxId });
      s.showToast("compose.schedDone");
      window.setTimeout(() => s.closeCompose(), 900);
    } else if (r) {
      setReceipt({ state: r.state, detail: r.detail, outboxId: r.outboxId });
    }
  };

  const doSaveDraft = async () => {
    try {
      await api.saveDraft(buildDto(atts));
      s.showToast("compose.saveDraft ✓");
    } catch (e) {
      s.showError(e);
    }
  };

  const onKeyDown = (e: React.KeyboardEvent) => {
    if (e.ctrlKey && e.key === "Enter") {
      e.preventDefault();
      // 开发阶段 相关改进：定时态（schedOpen）下 Ctrl+Enter 不触发立即发送（按钮已隐藏）
      if (!schedOpen) void doSend();
    } else if (e.ctrlKey && e.key.toLowerCase() === "s") {
      e.preventDefault();
      void doSaveDraft();
    } else if (e.key === "Escape") {
      e.preventDefault();
      void doSaveDraft();
      s.closeCompose();
    }
  };

  const attTotal = atts.reduce((n, a) => n + b64Bytes(a.dataB64), 0);
  // §2.1 大附件提示：预计投递体积 = 手动附件字节 +（勾选「带原邮件附件」时）原邮件附件
  // 元数据 size 之和；超 25MB 预警线即即时提示（选附件/勾选/移除后随渲染自动重算）。
  const srcAttBytes = bringSourceAtts
    ? (init?.sourceAttachments ?? []).reduce((n, a) => n + (a.size || 0), 0)
    : 0;
  const attSendBytes = attTotal + srcAttBytes;
  const attTooLarge = attSendBytes > ATT_WARN_BYTES;
  const isReplyFwd = init?.mode != null;

  return (
    <div className="modal-mask" onKeyDown={onKeyDown}>
      <div className="modal" role="dialog" aria-label={t("compose.title")}>
        <div className="m-head">
          <span>✉ {t("compose.title")}</span>
          <button className="ghost" onClick={s.closeCompose}>✕</button>
        </div>
        <div className="m-body">
          <div className="compose-row">
            <label>From</label>
            <select value={String(accountId)} onChange={(e) => setAccountId(Number(e.target.value))}>
              {s.accounts.map((a) => (
                <option key={a.id} value={a.id}>
                  {a.displayName || a.email}
                </option>
              ))}
            </select>
          </div>
          <div className="compose-row">
            <label>{t("compose.to")}</label>
            <input ref={toRef} value={to} onChange={(e) => setTo(e.target.value)} placeholder="a@x.com, b@y.com" />
            <button className="ghost" onClick={() => setShowCc((v) => !v)}>Cc/Bcc</button>
          </div>
          {showCc && (
            <>
              <div className="compose-row">
                <label>{t("compose.cc")}</label>
                <input value={cc} onChange={(e) => setCc(e.target.value)} />
              </div>
              <div className="compose-row">
                <label>{t("compose.bcc")}</label>
                <input value={bcc} onChange={(e) => setBcc(e.target.value)} />
              </div>
            </>
          )}
          <div className="compose-row">
            <label>{t("compose.subject")}</label>
            <input value={subject} onChange={(e) => setSubject(e.target.value)} />
          </div>
          <textarea
            className="compose-body"
            value={body}
            onChange={(e) => setBody(e.target.value)}
            placeholder={t("compose.body")}
          />
          {/* 开发阶段 相关改进：附件区（添加按钮 + 清单 + 移除 + 总大小） */}
          <div className="compose-att-row">
            <button className="ghost" onClick={() => void addAttachments()}>
              📎 {t("compose.attach")}
            </button>
            {isReplyFwd && (
              <label className="compose-bring-atts" title={t("compose.bringSourceAttsTip")}>
                <input
                  type="checkbox"
                  checked={bringSourceAtts}
                  onChange={(e) => setBringSourceAtts(e.target.checked)}
                />
                {t("compose.bringSourceAtts")}
                {(init?.sourceAttachments?.length ?? 0) > 0 && (
                  <span className="muted">（{init!.sourceAttachments!.length}）</span>
                )}
              </label>
            )}
            {atts.length > 0 && (
              <span className="muted compose-att-total">
                {t("compose.attTotal", { n: atts.length, size: fmtSize(attTotal) })}
              </span>
            )}
          </div>
          {atts.length > 0 && (
            <div className="compose-att-list" role="list">
              {atts.map((a, i) => (
                <div className="compose-att-item" role="listitem" key={`${a.filename}-${i}`}>
                  <span className="compose-att-icon">📎</span>
                  <span className="compose-att-name" title={a.filename}>{a.filename}</span>
                  <span className="compose-att-size">{fmtSize(b64Bytes(a.dataB64))}</span>
                  <button
                    className="ghost compose-att-remove"
                    title={t("compose.attRemove")}
                    onClick={() => setAtts((prev) => prev.filter((_, j) => j !== i))}
                  >
                    ✕
                  </button>
                </div>
              ))}
            </div>
          )}
          {/* §2.1 大附件提示：预计投递体积超 25MB 预警线 → 即时警示（不阻断发送，
              core 侧仍按服务器 SIZE 上限/25MB 口径拦截，见 smtp.rs:456-471） */}
          {attTooLarge && (
            <div className="riskbar" role="alert" style={{ marginTop: "var(--sp-sm)" }}>
              ⚠ {t("compose.attTooLarge", { size: fmtSize(attSendBytes) })}
            </div>
          )}
          {schedOpen && (
            <div className="compose-row sched-row">
              <label>⏰ {t("compose.schedAt")}</label>
              <input
                type="datetime-local"
                value={schedAt}
                onChange={(e) => setSchedAt(e.target.value)}
              />
              <button className="primary" onClick={() => void doSchedule()} disabled={sending}>
                {t("compose.schedConfirm")}
              </button>
              {/* 开发阶段 相关改进：取消定时 = 恢复立即发送态 */}
              <button className="ghost" onClick={() => setSchedOpen(false)}>
                {t("rules.cancel")}
              </button>
            </div>
          )}
          {receipt && (
            <div className="compose-row">
              <span className={`receipt-chip ${receipt.state}`}>
                {t(`state.${receipt.state}`)}#{receipt.outboxId}
              </span>
              <span className="muted" style={{ flex: 1, overflow: "hidden", textOverflow: "ellipsis" }}>
                {receipt.detail}
              </span>
              {(receipt.state === "retrying" || receipt.state === "failed") && (
                <button onClick={() => void s.retryOutbox(accountId)}>↻ {t("nav.refresh")}</button>
              )}
            </div>
          )}
        </div>
        <div className="m-foot">
          {/* 开发阶段 相关改进：定时态隐藏「立即发送」；取消定时恢复 */}
          {!schedOpen && (
            <button className="primary" onClick={() => void doSend()} disabled={sending}>
              {sending ? "…" : `➤ ${t("compose.sendNow")}`}
            </button>
          )}
          <button
            className={schedOpen ? "primary" : ""}
            title={t("compose.schedToggle")}
            onClick={() => setSchedOpen((v) => !v)}
          >
            ⏰ {t("compose.schedToggle")}
          </button>
          <button onClick={() => void doSaveDraft()}>💾 {t("compose.saveDraft")}</button>
          <span className="muted" style={{ flex: 1 }} />
          <span className="muted">
            <kbd>Ctrl+Enter</kbd> {t("compose.sendNowShort")} · <kbd>Ctrl+S</kbd> {t("compose.saveDraft")} · <kbd>Esc</kbd> {t("compose.close")}
          </span>
        </div>
      </div>
    </div>
  );
}

/** 常见扩展名 → MIME（相关改进；未命中回落 application/octet-stream，core 同口径兜底） */
function guessMime(name: string): string {
  const ext = name.split(".").pop()?.toLowerCase() ?? "";
  const map: Record<string, string> = {
    txt: "text/plain", md: "text/plain", csv: "text/csv", html: "text/html", htm: "text/html",
    pdf: "application/pdf",
    png: "image/png", jpg: "image/jpeg", jpeg: "image/jpeg", gif: "image/gif",
    webp: "image/webp", svg: "image/svg+xml", bmp: "image/bmp", ico: "image/x-icon",
    mp3: "audio/mpeg", wav: "audio/wav", ogg: "audio/ogg", flac: "audio/flac",
    mp4: "video/mp4", mkv: "video/x-matroska", avi: "video/x-msvideo", mov: "video/quicktime",
    zip: "application/zip", rar: "application/vnd.rar", "7z": "application/x-7z-compressed",
    gz: "application/gzip", tar: "application/x-tar",
    doc: "application/msword",
    docx: "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    xls: "application/vnd.ms-excel",
    xlsx: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    ppt: "application/vnd.ms-powerpoint",
    pptx: "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    eml: "message/rfc822", json: "application/json", xml: "application/xml",
  };
  return map[ext] ?? "application/octet-stream";
}
