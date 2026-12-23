// design tokens 装载（design/tokens.json = 三端视觉单一来源，AGENTS.md §5 / 01 §3.5）。
// 运行时注入 CSS 变量，深浅主题以 data-theme 切换，禁止 UI 手写色值。
// W25 R-052：自定义主题色（设置→外观）——用户主色经 localStorage 持久化，
// 每次主题注入后覆盖 --c-primary 系（primary / hover 派生 / unreadBadge 同步）。
import raw from "../../../design/tokens.json";

export interface Tokens {
  color: {
    light: Record<string, string>;
    dark: Record<string, string>;
  };
  /** 0.8.21 R-20261220-005：VIP 版本徽章专属金色（顶层组，仅 Windows 消费；
   *  不放进 color.* 以免触发移动端抄录门禁）。注入为 --c-vip-badge-{bg,fg,border}。 */
  vipBadge?: {
    light: Record<string, string>;
    dark: Record<string, string>;
  };
  fontSize: Record<string, string>;
  spacing: Record<string, string>;
  radius: Record<string, string>;
}

export const tokens = raw as unknown as Tokens;

const kebab = (s: string) => s.replace(/[A-Z]/g, (m) => `-${m.toLowerCase()}`);

// ── W25 R-052：自定义主题色 ──────────────────────────────────────────────
const CUSTOM_PRIMARY_KEY = "jmail.customPrimary";
const HEX6 = /^#[0-9a-fA-F]{6}$/;

function loadCustomPrimary(): string | null {
  try {
    const v = localStorage.getItem(CUSTOM_PRIMARY_KEY);
    return v && HEX6.test(v) ? v : null;
  } catch {
    return null;
  }
}

let customPrimary: string | null = loadCustomPrimary();

/** hex 亮度调整（hover 派生）：amt>0 向白混合（变亮），amt<0 向黑混合（变暗）。 */
function shadeHex(hex: string, amt: number): string {
  const n = parseInt(hex.slice(1), 16);
  const r = (n >> 16) & 255;
  const g = (n >> 8) & 255;
  const b = n & 255;
  const mix = (v: number) =>
    Math.max(0, Math.min(255, Math.round(amt >= 0 ? v + (255 - v) * amt : v * (1 + amt))));
  const out = (mix(r) << 16) | (mix(g) << 8) | mix(b);
  return `#${out.toString(16).padStart(6, "0")}`;
}

/** W25 R-052：设置用户自定义主题色（null = 恢复 tokens 默认）。调用方需随后
 * 调 applyTokensToDom(theme) 立即生效。 */
export function setCustomPrimary(hex: string | null): void {
  customPrimary = hex && HEX6.test(hex) ? hex : null;
  try {
    if (customPrimary) localStorage.setItem(CUSTOM_PRIMARY_KEY, customPrimary);
    else localStorage.removeItem(CUSTOM_PRIMARY_KEY);
  } catch {
    /* 存储不可用：仅会话内生效 */
  }
}

export function getCustomPrimary(): string | null {
  return customPrimary;
}

/** 把 tokens.json 全量注入为 CSS 自定义属性（--c-* / --fs-* / --sp-* / --r-*）
 *  R-20261204-100⑩：--c-bg-deep = 最底暗黑层（tokens.color.dark.bg 同源值，
 *  深浅双主题恒定——邮件列表「下一层」底色用，行本体保持各自 surface）。 */
export function applyTokensToDom(theme: "light" | "dark"): void {
  const el = document.documentElement;
  const setAll = (prefix: string, obj: Record<string, string>) => {
    for (const [k, v] of Object.entries(obj)) el.style.setProperty(`--${prefix}-${kebab(k)}`, v);
  };
  setAll("c", tokens.color[theme]);
  // 0.8.21 R-20261220-005：VIP 金色徽章 token 随主题注入（--c-vip-badge-bg/fg/border）
  const vb = tokens.vipBadge?.[theme];
  if (vb) for (const [k, v] of Object.entries(vb)) el.style.setProperty(`--c-vip-badge-${kebab(k)}`, v);
  setAll("fs", tokens.fontSize);
  setAll("sp", tokens.spacing);
  setAll("r", tokens.radius);
  // R-20261204-100⑩：最底层（R-W38 项目负责人 浅色皮肤实测反馈修正：原恒注 dark.bg
  // 导致浅色下邮件列表呈暗黑块与整体割裂）——随主题取各自 tokens bg
  // （浅 #f5f7fa / 暗 #111827，零新色值）；行本体仍为 surface，形成行/栏底色差。
  el.style.setProperty(
    "--c-bg-deep",
    theme === "dark" ? tokens.color.dark.bg : tokens.color.light.bg,
  );
  // W25 R-052：自定义主题色覆盖（注入在全量注入之后 = 后写覆盖先写）
  if (customPrimary) {
    el.style.setProperty("--c-primary", customPrimary);
    el.style.setProperty(
      "--c-primary-hover",
      shadeHex(customPrimary, theme === "dark" ? 0.18 : -0.16),
    );
    el.style.setProperty("--c-unread-badge", customPrimary);
  }
  el.dataset.theme = theme;
}

export const accountColorPalette = ["#2563eb", "#0ea5e9", "#16a34a", "#d97706", "#dc2626", "#7c3aed"];

/** W25 R-052：主题色预设色板（6 色；与账户色板同源——色值均出自既有 token 族，
 * 零新色值绕过 tokens 纪律）。 */
export const primaryPalette: string[] = [...accountColorPalette];
