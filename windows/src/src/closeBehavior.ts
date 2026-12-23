// 2026-12-17 项目负责人：主窗关闭行为三态（ui-config.json `closeBehavior`）。
// 真源与壳侧 close_behavior.rs 同口径：
//   ask（每次询问，缺省/旧配置迁移默认）/ tray（最小化到托盘）/ quit（完全退出）。
// 对话框选择与设置页三态共用 store.setCloseBehavior（同一记忆，不各写一份）。

export type CloseBehavior = "ask" | "tray" | "quit";
export type CloseDialogChoice = "tray" | "quit";
/** 壳侧消费的动作映射（用于三态逻辑单测，与 close_behavior.rs CloseAction 对齐）。 */
export type CloseAction = "prompt" | "minimize-to-tray" | "quit";

export const DEFAULT_CLOSE_BEHAVIOR: CloseBehavior = "ask";

/** 归一化：仅接受三态字面量，其余（缺失/旧值/脏值）→ ask。 */
export function normalizeCloseBehavior(value: unknown): CloseBehavior {
  return value === "tray" || value === "quit" || value === "ask" ? value : DEFAULT_CLOSE_BEHAVIOR;
}

/** 从 ui-config.json 原文读取 closeBehavior；无配置/损坏/缺字段 → ask（迁移默认）。 */
export function readCloseBehaviorFromConfig(raw: string | null | undefined): CloseBehavior {
  if (!raw) return DEFAULT_CLOSE_BEHAVIOR;
  try {
    const cfg = JSON.parse(raw) as unknown;
    if (!cfg || typeof cfg !== "object" || Array.isArray(cfg)) return DEFAULT_CLOSE_BEHAVIOR;
    return normalizeCloseBehavior((cfg as Record<string, unknown>).closeBehavior);
  } catch {
    return DEFAULT_CLOSE_BEHAVIOR;
  }
}

/** 三态 → 关闭动作（壳侧 CloseAction 镜像；ask=弹窗 / tray=隐藏 / quit=退出）。 */
export function closeActionFor(behavior: CloseBehavior): CloseAction {
  switch (behavior) {
    case "tray":
      return "minimize-to-tray";
    case "quit":
      return "quit";
    default:
      return "prompt";
  }
}

/** 对话框两个选项 → 记忆值（选中即记忆；不存在「仅本次」）。 */
export function dialogChoiceToBehavior(choice: CloseDialogChoice): CloseBehavior {
  return choice;
}
