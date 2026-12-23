// 顶栏：品牌 · 搜索框(Ctrl+F 实时) · 写邮件(Ctrl+N) · 刷新(F5) · 全部同步 · 主题 · 设置 · 折叠左栏（01 §3.1）
// R-20261203-004：无边框窗口（decorations:false）——
//   * 整行 data-tauri-drag-region（Tauri2 要求属性在元素本身；按钮/输入框不加 → 点击不被拦截）
//   * 双击顶栏空白区 = 最大化切换（drag-region 自带 dblclick 行为）
//   * 右端窗口控制按钮组：最小化/最大化(还原双态)/关闭，SVG 内联图标，关闭钮 hover 红
import React from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { getVersion } from "@tauri-apps/api/app";
import { useT } from "../i18n";
import { useStore } from "../store";
import logoPlateLight from "../assets/logo-plate-light.png";
import logoPlateDark from "../assets/logo-plate-dark.png";
// SVG 内联图标（禁 emoji；stroke/fill 跟随 currentColor，尺寸对齐 Windows 10 caption 规范）
function IconMinimize() {
  return (
    <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
      <rect x="0" y="4.5" width="10" height="1" fill="currentColor" />
    </svg>
  );
}
function IconMaximize() {
  return (
    <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
      <rect x="0.5" y="0.5" width="9" height="9" fill="none" stroke="currentColor" strokeWidth="1" />
    </svg>
  );
}
function IconRestore() {
  // 前方块用顶栏底色遮住后方块右下（还原双态 ❐ 形状）
  return (
    <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
      <rect x="2.5" y="0.5" width="7" height="7" fill="none" stroke="currentColor" strokeWidth="1" />
      <rect x="0.5" y="2.5" width="7" height="7" fill="var(--c-surface)" stroke="currentColor" strokeWidth="1" />
    </svg>
  );
}
function IconClose() {
  return (
    <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
      <path d="M0.5 0.5L9.5 9.5M9.5 0.5L0.5 9.5" stroke="currentColor" strokeWidth="1" />
    </svg>
  );
}

// 品牌位（W10 R-20261204-005 定格）：**<img> PNG 资产按主题切换**，弃用 z12 内联 SVG 映射
//   （该 SVG 板路径本身即三腿 M 切口板——W9 v1.2 任务栏图标错形的源头，本轮全部移除）。
//   资产 = canonical preview/LOGO1.png / LOGO2.png 64px 缩放（规整圆角方板）：
//   亮色主题 = LOGO1（红板白 J，logo-plate-light.png）；暗色主题 = LOGO2（白板红 J，logo-plate-dark.png）。
//   对比反转策略不变：暗环境用亮板、亮环境用暗板。exe/任务栏图标源同轮修正为 LOGO1.png
//   （tauri icon 全套重生成 + tauri-build 资源缓存清理，见 docs/m1-w10-report.md）。
function LogoMark({ theme }: { theme: "light" | "dark" }) {
  return (
    <span className="logo-mark">
      <img
        src={theme === "light" ? logoPlateLight : logoPlateDark}
        width={22}
        height={22}
        alt=""
        aria-hidden="true"
      />
    </span>
  );
}

export function TopBar() {
  const t = useT();
  const s = useStore();
  const winRef = React.useRef(getCurrentWindow());
  const [maximized, setMaximized] = React.useState(false);
  // W12 R-20261204-034：版本号徽章（getVersion() = tauri.conf version 单一来源）
  const [version, setVersion] = React.useState("");
  React.useEffect(() => {
    void getVersion()
      .then(setVersion)
      .catch(() => {
        /* 非 Tauri 环境静默（dev 浏览器） */
      });
  }, []);

  React.useEffect(() => {
    const win = winRef.current;
    let alive = true;
    let unlisten: (() => void) | undefined;
    const sync = async () => {
      try {
        if (alive) setMaximized(await win.isMaximized());
      } catch {
        // 非 Tauri 环境（纯浏览器 dev）下静默
      }
    };
    void sync();
    win
      .onResized(() => void sync())
      .then((u) => {
        if (!alive) u();
        else unlisten = u;
      })
      .catch(() => {
        /* 非 Tauri 环境静默 */
      });
    return () => {
      alive = false;
      unlisten?.();
    };
  }, []);

  return (
    <header className="topbar" data-tauri-drag-region>
      <span className="brand" data-tauri-drag-region>
        <LogoMark theme={s.theme} />
        <span className="brand-word">
          <span className="bw-j">J</span>
          <span className="bw-mail">mail</span>
        </span>
        {/* W12 R-20261204-034：版本号徽章（排序定稿：LOGO → Jmail 文字 → 徽章；
            配色择优：亮色 = 品牌红底白字（与红 J 呼应、白字对比达标），
            暗色 = 半透明白底白字（暗底红底刺眼、半透明白更稳）——报告说明） */}
        {/* 0.8.21 R-20261220-005：VIP 已激活（effectiveLimit < 0，core 现验签）→ vip 金色徽章；
            非 VIP 不加类、外观与 0.8.20 一致；store 订阅使激活/解除即时响应 */}
        {version && (
          <span className={`version-badge${s.effectiveLimit < 0 ? " vip" : ""}`}>v{version}</span>
        )}
      </span>
      <button
        className="ghost"
        title={t("palette.title")}
        onClick={() => window.dispatchEvent(new CustomEvent("jmail-open-palette"))}
      >
        ⌘ Ctrl+K
      </button>
      <span className="spacer" data-tauri-drag-region />
      <button className="primary" onClick={() => s.openCompose()}>
        ✚ {t("nav.compose")}
      </button>
      <button
        onClick={() => {
          void s.setSearch("");
          void s.loadThreads(true);
        }}
        title="F5"
      >
        ⟳ {t("nav.refresh")}
      </button>
      {s.accounts.map((a) => (
        <button key={a.id} onClick={() => void s.syncAccount(a.id)} disabled={s.syncActive}>
          ⇄ {a.displayName || a.email}
        </button>
      ))}
      <button
        onClick={() => s.setTheme(s.theme === "dark" ? "light" : "dark")}
        title={t("nav.theme")}
      >
        {s.theme === "dark" ? "☀" : "☾"}
      </button>
      {/* W14 R-067：顶栏发件箱入口移除（功能保留——状态栏角标 + 工具栏自定义可选项） */}
      <button
        className={s.view === "settings" ? "active" : ""}
        onClick={() => s.setView(s.view === "settings" ? "mail" : "settings")}
        title={`Ctrl+, · ${s.view === "settings" ? t("settings.back") : t("nav.settings")}`}
      >
        ⚙ {t("nav.settings")}
      </button>
      <button className="ghost" onClick={s.toggleSidebar} title="Ctrl+\">
        ☰
      </button>
      {/* 窗口控制组：不参与拖拽（无 drag-region 属性）；Esc/Ctrl+K 等快捷键不受影响 */}
      <div className="win-controls">
        <button
          className="win-btn"
          title={t("win.minimize")}
          onClick={() => void winRef.current.minimize()}
        >
          <IconMinimize />
        </button>
        <button
          className="win-btn"
          title={t(maximized ? "win.restore" : "win.maximize")}
          onClick={() => void winRef.current.toggleMaximize()}
        >
          {maximized ? <IconRestore /> : <IconMaximize />}
        </button>
        <button
          className="win-btn win-close"
          title={t("win.close")}
          onClick={() => void winRef.current.close()}
        >
          <IconClose />
        </button>
      </div>
    </header>
  );
}
