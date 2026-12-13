// W14 R-20261204-046：命令面板（Foxmail/Spotlight 同构）——输入过滤 + ↑↓ 选择 +
// Enter 执行 + Esc 关闭。入口 = 顶栏 Ctrl+K 按钮 + 键盘 Ctrl+K / Ctrl+Shift+F
// （§3.4-命令面板：均由 hooks/useHotkeys.ts 派发同一 jmail-open-palette 事件）
// + 面板内含「搜索邮件」动作回指工具栏搜索框。
// 动作清单 = 当前上下文可用动作（账号就绪后启用同步类；布局三模式即时切换）。
import React from "react";
import { useT } from "../i18n";
import { useStore } from "../store";

export interface PaletteAction {
  id: string;
  label: string;
  run: () => void;
}

export function CommandPalette({ onClose }: { onClose: () => void }) {
  const t = useT();
  const s = useStore();
  const [q, setQ] = React.useState("");
  const [sel, setSel] = React.useState(0);
  const inputRef = React.useRef<HTMLInputElement>(null);
  React.useEffect(() => inputRef.current?.focus(), []);

  const actions: PaletteAction[] = React.useMemo(() => {
    const list: PaletteAction[] = [
      { id: "compose", label: `✚ ${t("nav.compose")}`, run: () => s.openCompose() },
      { id: "syncAll", label: `⇄ ${t("toolbar.receiveAll")}`, run: () => void s.syncAllAccounts() },
      { id: "search", label: `🔍 ${t("nav.searchPlaceholder")}`, run: () => {
        onClose();
        window.setTimeout(() => document.querySelector<HTMLInputElement>(".toolbar .search")?.focus(), 60);
      } },
      { id: "settings", label: `⚙ ${t("nav.settings")}`, run: () => s.setView("settings") },
      { id: "theme", label: `☾ ${t("nav.theme")}`, run: () => s.setTheme(s.theme === "dark" ? "light" : "dark") },
      { id: "layoutRight", label: `▤ ${t("settings.layoutRight")}`, run: () => {
        useStore.setState({ readerLayout: "right", readerCollapsed: false });
        void s.saveUiPatch({ readerLayout: "right", readerCollapsed: false });
        onClose();
      } },
      { id: "layoutBottom", label: `▬ ${t("settings.layoutBottom")}`, run: () => {
        useStore.setState({ readerLayout: "bottom", readerCollapsed: false });
        void s.saveUiPatch({ readerLayout: "bottom", readerCollapsed: false });
        onClose();
      } },
      { id: "layoutList", label: `☰ ${t("settings.layoutList")}`, run: () => {
        useStore.setState({ readerLayout: "list" });
        void s.saveUiPatch({ readerLayout: "list" });
        onClose();
      } },
    ];
    for (const a of s.accounts) {
      list.push({
        id: `sync-${a.id}`,
        label: `⇄ ${t("toolbar.receive")}：${a.displayName || a.email}`,
        run: () => void s.syncAccount(a.id),
      });
    }
    return list;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [s.accounts, s.theme, t]);

  const filtered = actions.filter((a) => a.label.toLowerCase().includes(q.trim().toLowerCase()));
  const selClamped = Math.min(sel, Math.max(0, filtered.length - 1));

  const runAt = (i: number) => {
    const a = filtered[i];
    if (!a) return;
    onClose();
    a.run();
  };

  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onClose();
      } else if (e.key === "ArrowDown") {
        e.preventDefault();
        setSel((v) => Math.min(v + 1, filtered.length - 1));
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        setSel((v) => Math.max(v - 1, 0));
      } else if (e.key === "Enter") {
        e.preventDefault();
        runAt(selClamped);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [filtered.length, selClamped]);

  return (
    <div
      className="dlg-overlay"
      role="dialog"
      aria-modal="true"
      // W14 R-084：点弹窗外区域关闭（overlay 自身命中才关——面板内点击放行）
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="dlg palette">
        <h3 style={{ display: "flex", alignItems: "center" }}>
          <span style={{ flex: 1 }}>{t("palette.title")}</span>
          {/* W14 R-084：关闭按钮（原缺 handler——点关闭无效根因） */}
          <button className="ghost" style={{ padding: "2px 10px" }} onClick={onClose} aria-label={t("common.cancel")}>
            ✕
          </button>
        </h3>
        <input
          ref={inputRef}
          className="search"
          style={{ width: "100%" }}
          placeholder={t("palette.placeholder")}
          value={q}
          onChange={(e) => {
            setQ(e.target.value);
            setSel(0);
          }}
        />
        <div className="muted" style={{ fontSize: "var(--fs-xs)", padding: "4px 4px 0" }}>
          {t("palette.hotkeyHint")}
        </div>
        <div className="palette-list">
          {filtered.length === 0 && <div className="muted" style={{ padding: "8px 4px" }}>{t("palette.empty")}</div>}
          {filtered.map((a, i) => (
            <div
              key={a.id}
              className={`palette-item ${i === selClamped ? "on" : ""}`}
              onMouseEnter={() => setSel(i)}
              onClick={() => runAt(i)}
            >
              {a.label}
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
