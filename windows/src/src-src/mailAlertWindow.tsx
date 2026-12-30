// 新邮件浮动提醒窗（相关改进）独立入口——label `mail-alert-win`，url mail-alert.html。
// 常驻隐藏、按需显示：壳侧 emit `mail-alert-show` → 渲染品牌 LOGO + 账号/发件人/主题 +
// “另有 N 封新邮件”；420ms 浮起 → 6s 自动消失 → 220ms 退出后 mail_alert_hide；
// 点击 → mail_alert_activate（壳侧置前主窗并 emit mail-alert-open）+ mail_alert_hide。
// 不引入主 App 大包；主题/三语复用 design tokens 与 i18n。
import React from "react";
import { createRoot } from "react-dom/client";
import { api, onMailAlertShow } from "../src/api/client";
import { translate, type Lang } from "../src/i18n";
import { applyTokensToDom } from "../src/tokens";
import {
  MAIL_ALERT_EXIT_MS,
  MAIL_ALERT_VISIBLE_MS,
  type MailAlertPayload,
} from "../src/mailAlert";
import logoPlateLight from "../src/assets/logo-plate-light.png";
import logoPlateDark from "../src/assets/logo-plate-dark.png";
import "./mailAlert.css";

function asLang(v: string): Lang {
  return v === "zh-TW" || v === "en" ? v : "zh";
}

function asTheme(v: string): "light" | "dark" {
  return v === "dark" ? "dark" : "light";
}

function MailAlertWindow() {
  const [payload, setPayload] = React.useState<MailAlertPayload | null>(null);
  const [leaving, setLeaving] = React.useState(false);
  const [seq, setSeq] = React.useState(0);
  const timers = React.useRef<{ exit?: number; hide?: number }>({});

  const clearTimers = React.useCallback(() => {
    if (timers.current.exit !== undefined) window.clearTimeout(timers.current.exit);
    if (timers.current.hide !== undefined) window.clearTimeout(timers.current.hide);
    timers.current = {};
  }, []);

  const show = React.useCallback(
    (next: MailAlertPayload) => {
      clearTimers();
      const theme = asTheme(next.theme);
      applyTokensToDom(theme);
      setLeaving(false);
      setPayload({ ...next, theme });
      setSeq((n) => n + 1);
      // 6s 自动消失：到点加 leaving 类播放 220ms 向下淡出，再通知壳侧隐藏
      timers.current.exit = window.setTimeout(() => {
        setLeaving(true);
        timers.current.hide = window.setTimeout(() => {
          timers.current = {};
          setLeaving(false);
          setPayload(null);
          void api.mailAlertHide().catch(() => {});
        }, MAIL_ALERT_EXIT_MS);
      }, MAIL_ALERT_VISIBLE_MS);
    },
    [clearTimers],
  );

  React.useEffect(() => {
    let unlisten: (() => void) | undefined;
    let dead = false;
    void (async () => {
      try {
        // 先挂监听再 mail_alert_ready：壳侧补发待显示 payload 不丢
        const un = await onMailAlertShow((next) => {
          if (!dead) show(next);
        });
        if (dead) {
          un();
          return;
        }
        unlisten = un;
        await api.mailAlertReady().catch(() => {
          /* 壳侧尚未注册/非 Tauri：静默 */
        });
      } catch {
        /* 非 Tauri 环境（纯浏览器 dev）静默 */
      }
    })();
    return () => {
      dead = true;
      clearTimers();
      unlisten?.();
    };
  }, [clearTimers, show]);

  const activate = () => {
    const p = payload;
    if (!p) return;
    clearTimers();
    setLeaving(false);
    setPayload(null);
    void (async () => {
      try {
        await api.mailAlertActivate({
          accountId: p.accountId,
          folderId: p.folderId ?? null,
          threadId: p.threadId ?? null,
          messageId: p.messageId ?? null,
        });
      } catch {
        /* 壳侧激活失败：仍隐藏提醒窗（主窗定位由壳侧事件负责） */
      }
      try {
        await api.mailAlertHide();
      } catch {
        /* 非 Tauri 环境 */
      }
    })();
  };

  if (!payload) return null;
  const lang = asLang(payload.lang);
  const theme = asTheme(payload.theme);
  const t = (key: string, vars?: Record<string, string | number>) => translate(lang, key, vars);
  const sender = payload.sender || payload.accountEmail || "";
  const subject = payload.subject || t("mailAlert.noSubject");
  const summary = `${payload.accountEmail} · ${sender} · ${subject}`;
  return (
    <div className="mail-alert-root" data-theme={theme}>
      <button
        key={seq}
        type="button"
        className={`mail-alert-card${leaving ? " leaving" : ""}`}
        onClick={activate}
        title={summary}
        aria-label={`${t("mailAlert.title")}: ${summary}`}
      >
        <img
          className="mail-alert-logo"
          src={theme === "dark" ? logoPlateDark : logoPlateLight}
          width={44}
          height={44}
          alt=""
          aria-hidden="true"
        />
        <span className="mail-alert-body">
          <span className="mail-alert-head">
            <span className="mail-alert-account">{payload.accountEmail}</span>
            {payload.totalUnread > 0 && (
              <span className="mail-alert-unread">
                {t("mailAlert.accountUnread", { n: payload.totalUnread })}
              </span>
            )}
          </span>
          <span className="mail-alert-sender">{sender}</span>
          <span className="mail-alert-subject">{subject}</span>
          {payload.extraCount > 0 && (
            <span className="mail-alert-more">
              {t("mailAlert.more", { n: payload.extraCount })}
            </span>
          )}
        </span>
      </button>
    </div>
  );
}

const root = document.getElementById("root");
if (root) createRoot(root).render(<MailAlertWindow />);
