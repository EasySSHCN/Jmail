// R-20261221-008：新到达集合纯函数单测（node 直跑，esbuild bundle）。
// 运行：esbuild bundle 后 node 执行（同 verify-win-0821-features.ps1 惯例）；
// 桩形状 = 真实类型（SyncArrivalEventLike 是 SyncAllStateDto 的超集子字段）。
import {
  applyArrivalEvent,
  clearArrivals,
  consumeArrival,
  mergeArrivals,
  rowIsArrival,
} from "../src/newArrival";

const results: string[] = [];
let pass = 0;
let fail = 0;
const check = (name: string, ok: boolean, extra = "") => {
  results.push(`${ok ? "PASS" : "FAIL"}  ${name}${extra ? "  " + extra : ""}`);
  ok ? pass++ : fail++;
};

// ── mergeArrivals ──
const m1 = mergeArrivals([1, 2], [2, 3, 3, 0, -1, 4]);
check("merge 去重保序", JSON.stringify(m1) === "[1,2,3,4]", JSON.stringify(m1));
check("merge 空入参恒等", JSON.stringify(mergeArrivals([7], [])) === "[7]");
check("merge 空现值全收", JSON.stringify(mergeArrivals([], [5, 5])) === "[5]");

// ── applyArrivalEvent ──
const a1 = applyArrivalEvent([1], { state: "done", newMailIds: [2, 3] });
check("done 注入并集", JSON.stringify(a1) === "[1,2,3]", JSON.stringify(a1));
const a2 = applyArrivalEvent([1], { state: "done" });
check("done 无 ids 不变", JSON.stringify(a2) === "[1]");
const a3 = applyArrivalEvent([1, 2], { state: "failed" });
check("failed 清空", a3.length === 0);
const a4 = applyArrivalEvent([1, 2], { state: "cancelled" });
check("cancelled 清空", a4.length === 0);
const a5 = applyArrivalEvent([1, 2], { state: "running", newMailIds: [9] });
check("running 不变", JSON.stringify(a5) === "[1,2]");
const a6 = applyArrivalEvent([1, 2], { state: "all_done" });
check("all_done 不变", JSON.stringify(a6) === "[1,2]");
// 同轮重复 done（重放）不重复累加
const a7 = applyArrivalEvent(applyArrivalEvent([], { state: "done", newMailIds: [5, 6] }), {
  state: "done",
  newMailIds: [6, 7],
});
check("重复 done 去重", JSON.stringify(a7) === "[5,6,7]", JSON.stringify(a7));

// ── consumeArrival ──
const c1 = consumeArrival([1, 2, 3], 2);
check("进入阅读单消", JSON.stringify(c1) === "[1,3]");
const c2 = consumeArrival([1], 9);
check("未命中不变", JSON.stringify(c2) === "[1]");

// ── clearArrivals ──
check("切夹全清", clearArrivals().length === 0);

// ── rowIsArrival ──
check("行命中", rowIsArrival([10, 11], 11));
check("行未命中", !rowIsArrival([10, 11], 12));
check("空集不命中", !rowIsArrival([], 10));

console.log(results.join("\n"));
console.log(`NEW-ARRIVAL-TEST=${pass > 0 && fail === 0 ? "PASS" : "FAIL"} pass=${pass} fail=${fail}`);
if (fail > 0) throw new Error(`NEW-ARRIVAL-TEST FAIL pass=${pass} fail=${fail}`);
