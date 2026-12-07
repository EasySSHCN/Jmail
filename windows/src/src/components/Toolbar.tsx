// Foxmail 式可自定义工具栏（R-20261203-010，01 §3.1 顶栏下按钮排）：
// 按钮池 TOOLBAR_POOL（types.ts），可见集/顺序持久化 data\ui-config.json；
// 回复/回复全部/转发复用阅读窗预填（composeInit）；删除/垃圾 = W3 set_message_flags
// 同模式（本地即时 + sync_op 入队；服务端 STORE 回放 W4——toast 诚实注明）。
// 无选中邮件的邮件类按钮置灰。图标：内联 SVG（stroke currentColor，与品牌资产同风格）。
// W12 R-20261204-022：搜索框移至本行最右端（margin-left:auto 窗口右缘对齐）——
// 全文搜索/Ctrl+K·Ctrl+F 聚焦不变；300ms 防抖 → search_threads 实时查询。
import React from "react";
import { MsgFlags, TOOLBAR_POOL } from "../api/types";
import { api } from "../api/client";
import { useT } from "../i18n";
import { useStore } from "../store";
import { toForwardInit, toReplyAllInit, toReplyInit } from "./composeInit";

const LABEL_KEY: Record<string, string> = {
  receive: "toolbar.receive",
  receiveAll: "toolbar.receiveAll",
  compose: "toolbar.compose",
  reply: "toolbar.reply",
  replyAll: "toolbar.replyAll",
  forward: "toolbar.forward",
  delete: "toolbar.delete",
  junk: "toolbar.junk",
  searchFocus: "toolbar.searchFocus",
  send: "toolbar.send",
  print: "toolbar.print",
  moveTo: "toolbar.moveTo",
  starred: "toolbar.starred",
  markRead: "toolbar.markRead",
  markUnread: "toolbar.markUnread",
};

const MAIL_DEPENDENT = new Set(["reply", "replyAll", "forward", "delete", "junk", "print", "moveTo", "starred", "markRead", "markUnread"]);

function Icon({ id }: { id: string }) {
  const p = { width: 14, height: 14, viewBox: "0 0 16 16", fill: "none", stroke: "currentColor", strokeWidth: 1.3, strokeLinecap: "round" as const, strokeLinejoin: "round" as const, "aria-hidden": true };
  switch (id) {
    case "receive":
      return (
        <svg {...p}>
          <path d="M8 2v7M5 6.5 8 9.5l3-3" />
          <path d="M2 11v2.5h12V11" />
        </svg>
      );
    case "receiveAll":
      return (
        <svg {...p}>
          <path d="M5.5 2v5.5M3 5l2.5 2.5L8 5" />
          <path d="M10.5 5.5V11M8 8.5l2.5 2.5L13 8.5" />
          <path d="M2 12.5v1h12v-1" />
        </svg>
      );
    case "compose":
      return (
        <svg {...p}>
          <path d="M11.5 2.5l2 2L6 12l-2.8.8L4 10z" />
          <path d="M2.5 14h11" />
        </svg>
      );
    case "reply":
      return (
        <svg {...p}>
          <path d="M6.5 4 3 7.5l3.5 3.5" />
          <path d="M3 7.5h6a4 4 0 0 1 4 4V13" />
        </svg>
      );
    case "replyAll":
      return (
        <svg {...p}>
          <path d="M5 4 1.5 7.5 5 11" />
          <path d="M9 4 5.5 7.5 9 11" />
          <path d="M5.5 7.5H10a3.5 3.5 0 0 1 3.5 3.5v2" />
        </svg>
      );
    case "forward":
      return (
        <svg {...p}>
          <path d="M9.5 4 13 7.5 9.5 11" />
          <path d="M13 7.5H7a4 4 0 0 0-4 4V13" />
        </svg>
      );
    case "delete":
      return (
        <svg {...p}>
          <path d="M3 4.5h10M6.5 2.5h3M5 4.5V13a1 1 0 0 0 1 1h4a1 1 0 0 0 1-1V4.5" />
          <path d="M6.8 7v4.5M9.2 7v4.5" />
        </svg>
      );
    case "junk":
      return (
        <svg {...p}>
          <circle cx="8" cy="8" r="5.5" />
          <path d="M4.2 4.2l7.6 7.6" />
        </svg>
      );
    case "searchFocus":
      return (
        <svg {...p}>
          <circle cx="7" cy="7" r="4.5" />
          <path d="M10.5 10.5 14 14" />
        </svg>
      );
    case "send":
      return (
        <svg {...p}>
          <path d="M14.5 1.5 1.5 6.8l4.6 2.1L8 13.8z" />
          <path d="M14.5 1.5 6.1 8.9" />
        </svg>
      );
    case "print":
      return (
        <svg {...p}>
          <path d="M4 6V2h8v4" />
          <rect x="2" y="6" width="12" height="5" rx="1" />
          <path d="M4 9.5h8V14H4z" />
        </svg>
      );
    case "moveTo":
      return (
        <svg {...p}>
          <path d="M2 13V3.5L8 2l6 1.5V13" />
          <path d="M8 2v11.5M5 6.5h2M9 6.5h2" />
        </svg>
      );
    case "starred":
      return (
        <svg {...p}>
          <path d="M8 2.5l1.6 3.3 3.6.5-2.6 2.5.6 3.6L8 10.7l-3.2 1.7.6-3.6L2.8 6.3l3.6-.5z" />
        </svg>
      );
    case "markRead":
      return (
        <svg {...p}>
          <path d="M2.5 3h11v7h-11z" />
          <path d="M2.5 12h11" />
          <path d="M5 6.5l2 2 4-4" />
        </svg>
      );
    case "markUnread":
      return (
        <svg {...p}>
          <path d="M2.5 3h11v7h-11z" />
          <path d="M2.5 12h11" />
          <circle cx="8" cy="6.5" r="1.6" />
        </svg>
      );
    default:
      return null;
  }
}

export function Toolbar() {
  const t = useT();
  const s = useStore();
  const selected = s.message?.record ?? null;
  const multiN = s.multiSelectedIds.length;
  // W12 R-20261204-022：搜索框随行（Ctrl+K / Ctrl+F 聚焦；searchFocus 按钮同目标）
  const searchRef = React.useRef<HTMLInputElement>(null);
  const debounceRef = React.useRef<number | undefined>(undefined);
  React.useEffect(() => {
    const h = (e: KeyboardEvent) => {
      const k = e.key.toLowerCase();
      if ((e.ctrlKey || e.metaKey) && (k === "k" || k === "f")) {
        e.preventDefault();
        searchRef.current?.focus();
        searchRef.current?.select();
      }
    };
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, []);
  const onSearchChange = (v: string) => {
    // 300ms 防抖 → search_threads 实时查询
    window.clearTimeout(debounceRef.current);
    debounceRef.current = window.setTimeout(() => {
      void s.setSearch(v);
    }, 300);
  };

  const run = (id: string) => {
    switch (id) {
      case "receive":
        if (s.selectedAccountId == null) {
          s.showToast("toolbar.receiveNone");
          return;
        }
        void s.syncAccount(s.selectedAccountId);
        break;
      case "receiveAll":
        void s.syncAllAccounts();
        break;
      case "compose":
        s.openCompose();
        break;
      case "reply":
        if (!selected) return;
        s.setComposeTo(toReplyInit(selected));
        break;
      case "replyAll":
        if (!selected) return;
        s.setComposeTo(toReplyAllInit(selected, s.accounts.map((a) => a.email)));
        break;
      case "forward":
        if (!selected) return;
        s.setComposeTo(toForwardInit(selected));
        break;
      case "delete":
        // W11 R-20261204-010：多选态 → 批量删除确认框（N 封）；单封态 → 既有软删
        if (multiN > 0) {
          s.setBatchDeleteAsk(true);
          return;
        }
        if (!selected) return;
        void s.markMessage(selected.id, MsgFlags.DELETED, "toolbar.deletedNote");
        break;
      case "junk":
        // W23 P1-⑤（R-065 接线收口）：标记垃圾先确认——junkAsk store 机制在位，
        // 原直通 markMessage(DELETED) 替换为确认框（App 壳层渲染）；多选态批量。
        if (multiN > 0 || selected) {
          s.setJunkAsk("junk");
        }
        break;
      case "searchFocus":
        searchRef.current?.focus();
        searchRef.current?.select();
        break;
      // ── W14 R-048：Foxmail 对标三项 ─────────────────────────────
      case "send":
        // outbox 立即发送（全部账号排队项逐个处理；上限 100/账号）
        void (async () => {
          try {
            for (const a of s.accounts) {
              await api.processOutbox(a.id, 100);
            }
            s.showToast("toolbar.sendDone");
          } catch (e) {
            s.showError(e);
          }
        })();
        break;
      case "print":
        // W14 R-048：打印视图（头部信息 + 正文；隐藏 iframe → print()）
        if (!selected) return;
        void (async () => {
          try {
            const mv = await api.getMessage(selected.id);
            const theme = s.theme === "dark" ? "#e5e7eb" : "#1f2937";
            const body = mv.safeHtml ?? mv.plainHtml;
            const doc =
              `<!doctype html><html><head><meta charset="utf-8"><title>${(mv.record.subject || "(无主题)").replace(/[<>&]/g, "")}</title>` +
              `<style>body{font-family:'Segoe UI','Microsoft YaHei',sans-serif;color:${theme};margin:32px}` +
              `h2{margin:0 0 12px}table.meta{font-size:13px;margin-bottom:16px;border-collapse:collapse}` +
              `table.meta td{padding:2px 10px 2px 0}.meta-label{color:#6b7280;padding-right:8px}` +
              `img{max-width:100%}</style></head><body>` +
              `<h2>${(mv.record.subject || "(无主题)").replace(/[<>&]/g, "")}</h2>` +
              `<table class="meta">` +
              `<tr><td class="meta-label">发件人:</td><td>${mv.record.fromText.replace(/[<>&]/g, "")}</td></tr>` +
              `<tr><td class="meta-label">收件人:</td><td>${mv.record.recipients.replace(/[<>&]/g, "")}</td></tr>` +
              `<tr><td class="meta-label">时间:</td><td>${new Date(mv.record.receivedAt).toLocaleString("zh-CN")}</td></tr>` +
              `<tr><td class="meta-label">大小:</td><td>${mv.record.totalSize} B</td></tr></table><hr>` +
              body +
              `</body></html>`;
            const frame = document.createElement("iframe");
            frame.style.position = "fixed";
            frame.style.right = "0";
            frame.style.bottom = "0";
            frame.style.width = "0";
            frame.style.height = "0";
            frame.style.border = "none";
            document.body.appendChild(frame);
            const fdoc = frame.contentDocument;
            if (!fdoc) return;
            fdoc.open();
            fdoc.write(doc);
            fdoc.close();
            frame.onload = () => {
              frame.contentWindow?.focus();
              frame.contentWindow?.print();
              window.setTimeout(() => frame.remove(), 1000);
            };
          } catch (e) {
            s.showError(e);
          }
        })();
        break;
      case "moveTo":
        // W14 R-048：转移（选目标文件夹 → 远端 COPY+\Deleted+CLOSE → 本地迁移）
        if (!selected) return;
        s.setMoveAsk(true);
        break;
      // ── W14 R-066：标记三按钮（multiMode 时批量） ───────────────────
      case "starred": {
        const on = selected ? (selected.flags & 4) === 0 : true;
        if (multiN > 0) {
          void s.markSelectedFlag(4, on);
        } else if (selected) {
          void s.markFlag(selected.id, 4, on);
        }
        break;
      }
      case "markRead": {
        if (multiN > 0) {
          void s.markSelectedFlag(1, true);
        } else if (selected) {
          void s.markFlag(selected.id, 1, true);
        }
        break;
      }
      case "markUnread": {
        if (multiN > 0) {
          void s.markSelectedFlag(1, false);
        } else if (selected) {
          void s.markFlag(selected.id, 1, false);
        }
        break;
      }
      default:
        break;
    }
  };

  return (
    <div className="toolbar" role="toolbar" aria-label="mail toolbar">
      {s.toolbar.filter((id) => (TOOLBAR_POOL as readonly string[]).includes(id)).map((id) => {
        const disabled =
          (MAIL_DEPENDENT.has(id) && !selected && !((id === "delete" || id === "junk") && multiN > 0)) ||
          ((id === "receive" || id === "receiveAll") && s.syncActive) ||
          (id === "receiveAll" && s.accounts.length === 0);
        return (
          <button key={id} className="tb-btn" title={t(LABEL_KEY[id])} disabled={disabled} onClick={() => run(id)}>
            <Icon id={id} />
            <span>{t(LABEL_KEY[id])}</span>
          </button>
        );
      })}
      {/* W12 R-20261204-022：搜索框推至行最右端（窗口右缘对齐） */}
      <input
        ref={searchRef}
        className="search search-in-toolbar"
        placeholder={t("nav.searchPlaceholder")}
        defaultValue={s.searchQuery}
        onChange={(e) => onSearchChange(e.target.value)}
      />
    </div>
  );
}
