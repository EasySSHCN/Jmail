// 相关改进⑬：独立阅读窗页面（Foxmail 式双击列表行弹窗；项目负责人 新需求第 13 项）。
// 复用主前端 bundle（main.tsx 按 hash 路由 win=reader 进入本组件）——同一净化/
// 拦截链（safeDocPrefix/withLinkIntercept/rewriteAnchorHref/LINK_INTERCEPT_SCRIPT）
// 零分叉。子窗无主窗 store（独立 zustand 实例不共享），数据经 api 直取：
//   * 回复/转发 → emit "reader-win-compose" → 主窗开撰写预填（事件广播联动）；
//   * 标记/转移/删除 → api 直调 + emit "jmail-reader-changed" → 主窗刷新列表；
//   * 单窗复用语义：label 固定 reader-win，已开则事件 reader-win-load 换载；
//   * 尺寸记忆 = localStorage（jmail.readerWin.rect，readerWin.ts 读写）。
import React from "react";
import { LangContext, useT, type Lang } from "../i18n";
import { applyTokensToDom } from "../tokens";
import { api, onExternalNavBlocked } from "../api/client";
import { MsgFlags, type LinkItem, type MessageView } from "../api/types";
import { fmtSize, decodeImapUtf7 } from "./format";
import { saveReaderWinRect } from "../readerWin";
import { RiskBanner } from "./RiskBanner";
import { shouldShowRemoteImageControls } from "../readerRemote";
import {
  HtmlWarnDialog,
  LinkConfirmDialog,
  SANDBOX_ATTR,
  fullTime,
  materializeRemoteImages,
  rewriteAnchorHref,
  safeDocPrefix,
  withLinkIntercept,
} from "./ReaderPane";

/** hash 参数解析：#win=reader&mid=123 → 123（无参 = 空窗提示态） */
function midFromHash(): number {
  const m = /mid=(\d+)/.exec(window.location.hash || "");
  return m ? Number(m[1]) : 0;
}

function themeFromLS(): "light" | "dark" {
  return localStorage.getItem("jmail.theme") === "dark" ? "dark" : "light";
}

function ReaderWindowInner() {
  const t = useT();
  const [mid, setMid] = React.useState<number>(midFromHash);
  const [mv, setMv] = React.useState<MessageView | null>(null);
  const [loadErr, setLoadErr] = React.useState<string | null>(null);
  const [htmlAllowed, setHtmlAllowed] = React.useState(false);
  const [warnOpen, setWarnOpen] = React.useState(false);
  const [linkDlg, setLinkDlg] = React.useState<LinkItem | null>(null);
  const [htmlImgs, setHtmlImgs] = React.useState<string | null>(null);
  const [imgBusy, setImgBusy] = React.useState(false);
  const [folders, setFolders] = React.useState<Array<{ id: number; name: string }>>([]);
  const [busy, setBusy] = React.useState(false);

  const load = React.useCallback(async (id: number) => {
    if (!id) return;
    try {
      const r = await api.getMessage(id);
      setMv(r);
      setHtmlAllowed(false);
      setHtmlImgs(null);
      setLoadErr(null);
      try {
        const fs = await api.listFolders(r.record.accountId);
        setFolders(
          fs.map((f) => ({ id: f.id, name: decodeImapUtf7(f.displayName || f.remoteName) })),
        );
      } catch {
        setFolders([]);
      }
    } catch (e) {
      setLoadErr(e instanceof Error ? e.message : String(e));
    }
  }, []);

  React.useEffect(() => {
    void load(mid);
  }, [mid, load]);

  // 主题 tokens（子窗独立 document）
  React.useEffect(() => {
    applyTokensToDom(themeFromLS());
  }, []);

  // 单窗复用：主窗双击另一封 → reader-win-load 换载
  React.useEffect(() => {
    let un: (() => void) | undefined;
    let dead = false;
    const probe = window as unknown as { __jmailReaderWinProbe?: Record<string, string> };
    void (async () => {
      try {
        const { listen } = await import("@tauri-apps/api/event");
        if (dead) {
          probe.__jmailReaderWinProbe = { load: "dead-before-reg" };
          return;
        }
        un = await listen<number>("reader-win-load", (e) => {
          probe.__jmailReaderWinProbe = { ...(probe.__jmailReaderWinProbe ?? {}), lastLoad: String(e.payload) };
          setMid(Number(e.payload));
        });
        probe.__jmailReaderWinProbe = { ...(probe.__jmailReaderWinProbe ?? {}), load: "registered" };
      } catch (e) {
        probe.__jmailReaderWinProbe = { load: "reg-error", err: String(e).slice(0, 160) };
      }
    })();
    return () => {
      dead = true;
      un?.();
    };
  }, []);

  // 链接拦截（iframe postMessage + 壳侧 on_navigation 兜底）→ 确认框
  React.useEffect(() => {
    const onMsg = (e: MessageEvent) => {
      const d = e.data as { type?: string; url?: string } | null;
      if (d && d.type === "jmail-link" && typeof d.url === "string" && /^https?:\/\//i.test(d.url)) {
        setLinkDlg({ url: d.url, text: "", risky: false });
      }
    };
    window.addEventListener("message", onMsg);
    let unlisten: (() => void) | undefined;
    void onExternalNavBlocked((url) => {
      if (/^https?:\/\//i.test(url)) setLinkDlg({ url, text: "", risky: false });
    }).then((u) => {
      unlisten = u;
    });
    return () => {
      window.removeEventListener("message", onMsg);
      unlisten?.();
    };
  }, []);

  // 尺寸记忆（去抖回写 localStorage）
  React.useEffect(() => {
    let timer = 0;
    const onR = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        saveReaderWinRect(window.innerWidth, window.innerHeight);
      }, 400);
    };
    window.addEventListener("resize", onR);
    return () => {
      window.clearTimeout(timer);
      window.removeEventListener("resize", onR);
    };
  }, []);

  // ── 操作（经 Rust 广播与主窗联动——v2 跨窗 JS emit 投递不稳，统一走
  //    reader_emit 命令的 Emitter::emit 全局广播，与 sync-event 同通道）──
  const notifyChanged = async () => {
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke("reader_emit", { event: "jmail-reader-changed", payload: mid });
  };
  const requestCompose = async (mode: "reply" | "forward") => {
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke("reader_emit", { event: "reader-win-compose", payload: { mode, mid } });
  };
  const applyFlags = async (flags: number) => {
    if (!mv || busy) return;
    setBusy(true);
    try {
      await api.setMessageFlags(mv.record.id, flags);
      // 相关改进：阅读窗标记已读成功 → 停止托盘闪烁（静态普通图标）
      if ((flags & MsgFlags.SEEN) !== 0) void api.trayBlinkAck().catch(() => {});
      await notifyChanged();
      await load(mid);
    } catch (e) {
      setLoadErr(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };
  const moveToFolder = async (folderId: number) => {
    if (!mv || busy || !folderId) return;
    setBusy(true);
    try {
      // 2026-12-27 相关改进：本地先行移动（本地受理即返回，不等 IMAP）
      await api.moveMessagesLocalFirst({
        messageIds: [mv.record.id],
        targetFolderId: folderId,
        requestId: `winmove-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`,
      });
      await notifyChanged();
      await load(mid);
    } catch (e) {
      setLoadErr(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };
  const downloadAtt = async (attId: number, filename: string) => {
    if (!mv) return;
    try {
      const p = await api.attachmentSavePath(filename || "attachment");
      if (!p) return;
      await api.downloadAttachment(mv.record.id, attId, p);
    } catch (e) {
      setLoadErr(e instanceof Error ? e.message : String(e));
    }
  };
  const showImages = async () => {
    if (!mv?.safeHtml || imgBusy) return;
    setImgBusy(true);
    const html = await materializeRemoteImages(mv.safeHtml, async (u) => {
      try {
        const r = await api.fetchRemoteImage(u);
        return r.hash;
      } catch {
        return null;
      }
    });
    setHtmlImgs(html);
    setImgBusy(false);
  };

  const m = mv?.record ?? null;
  const seen = m ? (m.flags & MsgFlags.SEEN) !== 0 : false;
  const starred = m ? (m.flags & 4) !== 0 : false;
  const showHtml = htmlAllowed && !!mv?.safeHtml;
  const safeHtmlCur = mv?.safeHtml ?? "";
  const hasRemoteImg = shouldShowRemoteImageControls(safeHtmlCur);

  return (
    <div className="rwin">
      <div className="rwin-actions">
        <button onClick={() => window.close()}>✕ {t("err.close")}</button>
        <button disabled={!m} onClick={() => void requestCompose("reply")}>
          ↩ {t("reader.reply")}
        </button>
        <button disabled={!m} onClick={() => void requestCompose("forward")}>
          ➦ {t("reader.forward")}
        </button>
        <button disabled={!m || busy} onClick={() => void applyFlags(m!.flags ^ MsgFlags.SEEN)}>
          {seen ? `🚫 ${t("mark.unread")}` : `👁 ${t("mark.read")}`}
        </button>
        <button disabled={!m || busy} onClick={() => void applyFlags(m!.flags ^ 4)}>
          <span style={{ color: starred ? "#FFC107" : undefined }}>★</span>
          {starred ? t("mark.unstar") : t("mark.star")}
        </button>
        <button disabled={!m || busy} onClick={() => void applyFlags(m!.flags | MsgFlags.DELETED)}>
          🗑 {t("ctx.delete")}
        </button>
        <select
          disabled={!m || busy || folders.length === 0}
          value=""
          aria-label={t("mark.moveToFolder")}
          onChange={(e) => {
            const v = Number(e.target.value);
            if (v) void moveToFolder(v);
            e.currentTarget.value = "";
          }}
        >
          <option value="">📁 {t("mark.moveToFolder")}</option>
          {folders.map((f) => (
            <option key={f.id} value={f.id}>
              {f.name}
            </option>
          ))}
        </select>
        <span className="rwin-spacer" />
      </div>
      {/* §2.1-安全-反钓鱼：全部 risk_flags 位横幅 + 明细（位定义见 core jmail-mail::risk） */}
      {m && <RiskBanner flags={m.riskFlags} />}
      <div className="rwin-scroll">
        {loadErr && (
          <div className="muted" style={{ padding: 12 }}>
            ⚠ {loadErr}
          </div>
        )}
        {!mv && !loadErr && (
          <div className="empty-pane">
            <div className="big">{t("reader.empty")}</div>
          </div>
        )}
        {mv && m && (
          <>
            <h2 className="rwin-subject">{m.subject || "(无主题)"}</h2>
            <div className="meta-grid">
              <div className="meta-row">
                <span className="meta-label">{t("reader.metaFrom")}</span>
                <span className="meta-value">{m.fromText || "—"}</span>
              </div>
              <div className="meta-row">
                <span className="meta-label">{t("reader.metaTo")}</span>
                <span className="meta-value">{m.recipients || "—"}</span>
              </div>
              <div className="meta-row">
                <span className="meta-label">{t("reader.metaTime")}</span>
                <span className="meta-value">{fullTime(m.receivedAt)}</span>
              </div>
              <div className="meta-row">
                <span className="meta-label">{t("reader.metaSize")}</span>
                <span className="meta-value">{fmtSize(m.totalSize)}</span>
              </div>
            </div>
            <div className="rwin-body">
              {/* HTML 确认入口（子窗行内；与主窗 ⑨ 同款布局语义） */}
              {mv.safeHtml != null && !showHtml && (
                <span className="actions-html-slot" style={{ padding: "var(--sp-sm) 0" }}>
                  <span className="muted html-inline-text">{t("reader.htmlOffer")}</span>
                  <button onClick={() => setWarnOpen(true)}>{t("reader.showHtml")}</button>
                </span>
              )}
              {showHtml ? (
                <div className="iframe-wrap">
                  <iframe
                    className="sandbox"
                    sandbox={SANDBOX_ATTR}
                    title="mail body"
                    srcDoc={safeDocPrefix(themeFromLS()) + rewriteAnchorHref(htmlImgs ?? mv.safeHtml ?? "")}
                    referrerPolicy="no-referrer"
                  />
                </div>
              ) : (
                <div className="iframe-wrap">
                  <iframe
                    className="sandbox"
                    sandbox={SANDBOX_ATTR}
                    title="mail body"
                    srcDoc={withLinkIntercept(mv.plainHtml, themeFromLS())}
                    referrerPolicy="no-referrer"
                  />
                </div>
              )}
              {showHtml && hasRemoteImg && (
                <div style={{ padding: "var(--sp-sm) 0", display: "flex", alignItems: "center", gap: "var(--sp-sm)" }}>
                  <span>🔒 {t("reader.imagesBlocked")}</span>
                  <button disabled={imgBusy} onClick={() => void showImages()}>
                    {imgBusy ? <span className="spin spin-inline" /> : null}
                    {t("reader.showImages")}
                  </button>
                </div>
              )}
              {m.attachments.length > 0 && (
                <div className="rwin-atts">
                  <div className="rwin-att-title">
                    📎 {t("reader.attachments", { n: m.attachments.length })}
                  </div>
                  {m.attachments.map((a) => (
                    <div
                      key={a.id}
                      style={{
                        display: "flex",
                        alignItems: "center",
                        gap: "var(--sp-sm)",
                        padding: "4px 0",
                        borderBottom: "1px solid var(--c-border)",
                      }}
                    >
                      <span>📄</span>
                      <span style={{ flex: 1, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                        {a.filename || "(未命名附件)"}
                      </span>
                      <span className="muted" style={{ fontSize: "var(--fs-xs)" }}>
                        {fmtSize(a.size)}
                      </span>
                      <button onClick={() => void downloadAtt(a.id, a.filename)}>
                        {t("reader.attDownload")}
                      </button>
                    </div>
                  ))}
                </div>
              )}
            </div>
          </>
        )}
      </div>
      {linkDlg && (
        <LinkConfirmDialog
          link={linkDlg}
          anyRisky={linkDlg.risky}
          onCancel={() => setLinkDlg(null)}
          onOpen={() => {
            const u = linkDlg.url;
            setLinkDlg(null);
            void api.openExternal(u).catch((e) => setLoadErr(String(e)));
          }}
        />
      )}
      {warnOpen && (
        <HtmlWarnDialog
          onKeepPlain={() => setWarnOpen(false)}
          onShowHtml={() => {
            setHtmlAllowed(true);
            setWarnOpen(false);
          }}
        />
      )}
    </div>
  );
}

export function ReaderWindow() {
  // 语言/主题经 localStorage 回填（子窗无主窗 store）
  const saved = localStorage.getItem("jmail.lang");
  const lang: Lang = saved === "zh-TW" || saved === "en" ? saved : "zh";
  React.useEffect(() => {
    applyTokensToDom(themeFromLS());
  }, []);
  return (
    <LangContext.Provider value={lang}>
      <ReaderWindowInner />
    </LangContext.Provider>
  );
}
