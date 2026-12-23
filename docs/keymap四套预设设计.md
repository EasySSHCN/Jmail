# 四套快捷键预设设计（§3.4；当前仅「Jmail 默认套」1/4）

> 生成：2026-12-14 03:4x（Jmail.CN 父级）。**本文件只做设计与数据表，不进 0.8.7 候选**（0.8.7 = 0.8.6 修复 + R-001，按候选纪律不塞新特性）。
> 现状证据：`windows/src/src/hooks/useHotkeys.ts:1` 注释「01 §3.4 四套预设之「Jmail 默认套」」；四处 Ctrl 组合 + 单键全部硬编码在 handler 内。

## 1. 四套预设的差异（按各客户端的真实习惯）

| 动作 | Jmail 默认 | Gmail | Outlook | Foxmail |
|---|---|---|---|---|
| 写邮件 | `c` / `Ctrl+N` | `c` | `Ctrl+N` | `Ctrl+N` |
| 回复 / 回复全部 / 转发 | `r` / — / `f` | `r` / `a` / `f` | `Ctrl+R` / `Ctrl+Shift+R` / `Ctrl+F` | `Ctrl+R` / — / `Ctrl+F` |
| 归档 | `e`（多选） | `e` | —（Outlook 无归档） | — |
| 删除 | `#`（多选） | `#` / `Shift+3` | `Ctrl+D` / `Delete` | `Delete` |
| 标记垃圾 | `!`（多选） | `!` | `Ctrl+Shift+J` | — |
| 星标 | `s`（多选） | `s` | — | — |
| 标记未读 | `u`（多选） | `Shift+U` | `Ctrl+U` | `Ctrl+U` |
| 下/上一封 | `j` / `k` | `j` / `k` | `↓` / `↑` | `↓` / `↑` |
| 打开 | `Enter` | `Enter` / `o` | `Enter` | `Enter` |
| 列表搜索 | `Ctrl+F` | `/` | `Ctrl+E` | `Ctrl+F` |
| 全库搜索 | `Ctrl+Shift+F`（待补） | — | `Ctrl+Shift+F` | — |
| 命令面板 | `Ctrl+K` | —（无对应） | —（无对应） | — |
| 侧栏开关 | `Ctrl+\` | — | — | — |
| 账户切换 | `Ctrl+1..9` | — | — | — |
| 刷新 | `F5` | `Shift+F5`（Gmail 无刷新概念） | `F9` | `F5` |

**设计要点**：**保留"Jmail 扩展键"在所有预设下可用**（`Ctrl+K` 面板、`Ctrl+\` 侧栏、`Ctrl+1..9` 账户、`F5` 刷新中的 Jmail 语义），**只覆盖"与邮件客户端习惯冲突"的那一组**（写/回复/转发/删除/垃圾/未读/上下移动/搜索）。否则 Gmail 预设会失去 Jmail 的账户切换能力，反而更难用。

## 2. 数据结构（`windows/src/src/keymaps.ts` 草案）

```ts
export type KeymapId = "jmail" | "gmail" | "outlook" | "foxmail";
export type ActionId =
  | "compose" | "reply" | "replyAll" | "forward"
  | "archive" | "delete" | "junk" | "star" | "markUnread"
  | "next" | "prev" | "open" | "listSearch" | "globalSearch";

/** 只声明被覆盖的键；未声明者回退到内置行为（keymap 表最小化，避免"漏一项就整键失效"）。 */
export type Keymap = Partial<Record<ActionId, string[]>>;

export const KEYMAPS: Record<KeymapId, Keymap> = {
  jmail: {}, // 空表 = 全部走内置行为（现状即默认套）
  gmail: {
    compose: ["c"], reply: ["r"], replyAll: ["a"], forward: ["f"],
    archive: ["e"], delete: ["#", "Shift+3"], junk: ["!"], star: ["s"],
    markUnread: ["Shift+u"], next: ["j"], prev: ["k"], open: ["Enter", "o"],
    listSearch: ["/"],
  },
  outlook: {
    compose: ["Ctrl+n"], reply: ["Ctrl+r"], replyAll: ["Ctrl+Shift+r"], forward: ["Ctrl+f"],
    delete: ["Ctrl+d", "Delete"], junk: ["Ctrl+Shift+j"], markUnread: ["Ctrl+u"],
    next: ["ArrowDown"], prev: ["ArrowUp"], open: ["Enter"],
    listSearch: ["Ctrl+e"], globalSearch: ["Ctrl+Shift+f"],
  },
  foxmail: {
    compose: ["Ctrl+n"], reply: ["Ctrl+r"], forward: ["Ctrl+f"],
    delete: ["Delete"], markUnread: ["Ctrl+u"],
    next: ["ArrowDown"], prev: ["ArrowUp"], open: ["Enter"], listSearch: ["Ctrl+f"],
  },
};
```

**键串格式**：`"Ctrl+Shift+r"` 小写字母；单键 `"j"` / `"#"`；`ArrowDown`/`Enter`/`F9` 用 DOM `KeyboardEvent.key` 原名。

## 3. 接入步骤（下一版实现，按此顺序）

1. **`store` 增 `keymapId` + `setKeymap`**（localStorage 持久化键 `jmail.keymap`，与 `jmail.customPrimary` 同模式）；
2. **`useHotkeys` 改为"查表优先、内置回退"**：入口处 `const map = KEYMAPS[st.keymapId]`；命中 `ActionId` 则执行对应动作，未命中走现有硬编码分支——**默认套（空表）行为逐键不变**，风险最低；
3. **设置→高级 加"快捷键方案"选择器**（四选项 + 说明"扩展键 Ctrl+K / Ctrl+1..9 在所有方案下保留"）；
4. **验收**：①四套各跑一遍关键键（写/回/转发/删除/搜索/上下移动）②默认套逐键回归（与改动前行为逐项对照）③`tsc --noEmit` + 行为验证脚本（桩形状对齐真实 `KeyboardEvent` 形状——按"验证替身形状"纪律）。

## 4. 不做/不在本期

- **自定义改键 + 导入导出**（M4 范围）——本设计只做"四套预设选择"；
- **移动端键位**（Android/鸿蒙无硬件键盘主场景）——不映射。

## 5. 不做进 0.8.7 的理由（记录）

0.8.7 = 0.8.6 hotfix 修复 + R-20261213-001 + tokens 门禁，**属候选版，按"只带缺陷修复与门禁"纪律**；四套预设是**新特性**，进下一个常规版本（0.8.8 或 0.9.0），并需要设置页 UI 与逐键回归，不应塞进正在构建的候选。
