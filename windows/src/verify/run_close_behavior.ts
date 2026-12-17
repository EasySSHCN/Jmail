// 行为验证：关闭行为三态偏好（读写 / 三态逻辑 / 迁移默认 / 对话框记忆与设置同步）。
// 被测 = 真实 store.ts（经脚本替换 api/event 两个 import 为桩）+ 真实 closeBehavior.ts。
import { useStore } from "../src/_store.verify_close";
import {
  closeActionFor,
  dialogChoiceToBehavior,
  normalizeCloseBehavior,
  readCloseBehaviorFromConfig,
} from "../src/closeBehavior";
import { calls } from "./close_stub";

const results: string[] = [];
let pass = 0;
let fail = 0;
const check = (name: string, ok: boolean, extra = "") => {
  results.push(`${ok ? "PASS" : "FAIL"}  ${name}${extra ? "  " + extra : ""}`);
  ok ? pass++ : fail++;
};
const lastPatch = (): Record<string, unknown> => {
  const c = calls[calls.length - 1];
  return JSON.parse(String(c?.args[0] ?? "{}")) as Record<string, unknown>;
};

// ── ① 迁移默认 = 每次询问（旧配置无字段 / 损坏 / 非法值）───────────────────
const legacy = '{"version":1,"buttons":["receive","compose"],"windowState":{"w":1280,"h":800}}';
check("①a 旧配置缺 closeBehavior → ask", readCloseBehaviorFromConfig(legacy) === "ask");
check(
  "①b 无配置/null/JSON 损坏 → ask",
  readCloseBehaviorFromConfig(null) === "ask" &&
    readCloseBehaviorFromConfig("") === "ask" &&
    readCloseBehaviorFromConfig("null") === "ask" &&
    readCloseBehaviorFromConfig("{broken") === "ask",
);
check(
  "①c 非法值/非字符串 → ask",
  readCloseBehaviorFromConfig('{"closeBehavior":"bogus"}') === "ask" &&
    readCloseBehaviorFromConfig('{"closeBehavior":1}') === "ask" &&
    normalizeCloseBehavior(undefined) === "ask",
);

// ── ② 三态读取 ──────────────────────────────────────────────────────────────
check(
  "② 三态读取（ask/tray/quit）",
  readCloseBehaviorFromConfig('{"closeBehavior":"ask"}') === "ask" &&
    readCloseBehaviorFromConfig('{"closeBehavior":"tray"}') === "tray" &&
    readCloseBehaviorFromConfig('{"closeBehavior":"quit"}') === "quit",
);

// ── ③ 三态逻辑（与壳侧 CloseAction 同口径）─────────────────────────────────
check(
  "③ 三态动作映射 ask→prompt / tray→minimize-to-tray / quit→quit",
  closeActionFor("ask") === "prompt" &&
    closeActionFor("tray") === "minimize-to-tray" &&
    closeActionFor("quit") === "quit",
);

// ── ④ 偏好写读（设置页入口：store.setCloseBehavior → uiConfigSet JSON）──────
calls.length = 0;
await useStore.getState().setCloseBehavior("tray");
let patch = lastPatch();
check("④a 设置页选 tray：store 即时同步", useStore.getState().closeBehavior === "tray");
check(
  "④b uiConfigSet 写入 closeBehavior=tray（整份配置）",
  calls.length >= 1 && patch.closeBehavior === "tray",
);
check(
  "④c 落盘 JSON 回读=tray（读写闭环）",
  readCloseBehaviorFromConfig(String(calls[calls.length - 1]?.args[0] ?? "")) === "tray",
);

// ── ⑤ 对话框选择 → 同一记忆动作 → 设置页显示同步 ──────────────────────────
calls.length = 0;
await useStore.getState().setCloseBehavior(dialogChoiceToBehavior("quit"));
patch = lastPatch();
check(
  "⑤a 对话框选 quit：记忆=quit 且设置页读同一 state",
  useStore.getState().closeBehavior === "quit" && patch.closeBehavior === "quit",
);
check(
  "⑤b 对话框记忆落盘回读=quit",
  readCloseBehaviorFromConfig(String(calls[calls.length - 1]?.args[0] ?? "")) === "quit",
);

calls.length = 0;
await useStore.getState().setCloseBehavior(dialogChoiceToBehavior("tray"));
check(
  "⑤c 对话框选 tray：设置页显示同步为 tray",
  useStore.getState().closeBehavior === "tray" && lastPatch().closeBehavior === "tray",
);

// ── ⑥ 设置页切回「每次询问」→ 对话框路径恢复 ────────────────────────────────
calls.length = 0;
await useStore.getState().setCloseBehavior("ask");
check(
  "⑥ 设置页切回 ask：store/落盘一致，下次 X 仍弹窗",
  useStore.getState().closeBehavior === "ask" &&
    lastPatch().closeBehavior === "ask" &&
    closeActionFor(useStore.getState().closeBehavior) === "prompt",
);

// ── ⑦ 其他 ui-config 保存不覆盖 closeBehavior（整份组装口径）────────────────
await useStore.getState().setCloseBehavior("quit");
calls.length = 0;
await useStore.getState().saveUiPatch({ notifyOn: false });
patch = lastPatch();
check(
  "⑦ saveUiPatch 其他字段时保留 closeBehavior=quit",
  patch.closeBehavior === "quit" && patch.notifyOn === false,
);

console.log(results.join("\n"));
console.log(`VERIFY-RESULT=${fail === 0 ? "PASS" : "FAIL"} pass=${pass} fail=${fail}`);
process.exit(fail === 0 ? 0 : 1);
