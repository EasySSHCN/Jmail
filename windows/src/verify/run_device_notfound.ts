// P0（2026-12-23）：设置→安全页 device not found 降级 + 其它错误仍上抛 单测。
// 运行：scripts/verify-win-device-notfound.ps1（tsc → 桩 tsc → esbuild → node）。
import { isDeviceNotFoundError } from "../src/deviceErrors";
import { useStore } from "../src/_store.verify_device_notfound";
import { api } from "./ui_0821_stub";
import { translate } from "../src/i18n";
import type { DeviceRecord, DeviceRegisterReport } from "../src/api/types";

const results: string[] = [];
let pass = 0;
let fail = 0;
const check = (name: string, ok: boolean, extra = "") => {
  results.push(`${ok ? "PASS" : "FAIL"}  ${name}${extra ? "  " + extra : ""}`);
  ok ? pass++ : fail++;
};

// ── 0) 最小 localStorage（store.getDeviceId 需要）──────────────────────────
const kv = new Map<string, string>();
(globalThis as unknown as { localStorage: unknown }).localStorage = {
  getItem: (k: string) => (kv.has(k) ? kv.get(k)! : null),
  setItem: (k: string, v: string) => void kv.set(k, String(v)),
  removeItem: (k: string) => void kv.delete(k),
  clear: () => kv.clear(),
  key: (i: number) => Array.from(kv.keys())[i] ?? null,
  get length() {
    return kv.size;
  },
};

type StubApi = Record<string, (...a: unknown[]) => Promise<unknown>>;
const raw = api as unknown as StubApi;
const store = () => useStore.getState();

const dev: DeviceRecord = {
  id: 7,
  accountId: 1,
  deviceId: "TZ6BRVEZ13E49VKTZ6BRVEZ1",
  deviceName: "Jmail Win · Win32",
  isActive: true,
  firstSeen: 1,
  lastSeen: 2,
};
const report: DeviceRegisterReport = {
  device: dev,
  activeCount: 1,
  revokedDeviceId: null,
  revokedAny: false,
};

const reset = () => {
  useStore.setState({
    err: null,
    devices: [],
    devicesLoading: false,
    devicesUnregistered: false,
    selectedAccountId: 1,
    accounts: [],
  });
};

async function main() {
  // ── 1) 识别器：只匹配 device not found ────────────────────────────────────
  const positives = [
    "存储层: not found: device TZ6BRVEZ13E49VKTZ6BRVEZ1",
    "存储层: not found: device device_TZ6BRVEZ13E49VKTZ6BRVEZ1",
    "not found: device TZ6BRVEZ13E49VKTZ6BRVEZ1",
    "目标不存在: device TZ6BRVEZ13E49VKTZ6BRVEZ1",
    new Error("存储层: not found: device device_TZ6BRVEZ13E49VKTZ6BRVEZ1"),
  ];
  check(
    "① 识别 device not found（含 device_ 前缀/Error 对象）",
    positives.every((e) => isDeviceNotFoundError(e)),
  );
  const negatives = [
    "存储层: sql: database is locked",
    "存储层: io: 磁盘已满",
    "not found: message 42",
    "not found: pgp_key a@b.c",
    "目标不存在: 账户 3",
    "目标不存在: folder 9",
    "没有匹配的前缀 device 字样",
  ];
  check(
    "② 其它存储/业务错误不误判（仍上抛）",
    negatives.every((e) => !isDeviceNotFoundError(e)),
  );

  // ── 2) loadDevices：设备缺失 → 空态 + 引导，不弹错误框 ────────────────────
  reset();
  raw.registerDevice = async () => {
    throw "存储层: not found: device device_TZ6BRVEZ13E49VKTZ6BRVEZ1";
  };
  raw.listDevices = async () => {
    throw new Error("应不走到 listDevices");
  };
  await store().loadDevices(1, true);
  check(
    "③ device not found → err=null（不弹错误框）",
    store().err === null,
    JSON.stringify(store().err),
  );
  check(
    "④ device not found → 空态 + 重新登记引导标记",
    store().devices.length === 0 && store().devicesLoading === false && store().devicesUnregistered === true,
    `unregistered=${store().devicesUnregistered}`,
  );

  // ── 3) 其它错误（sql/io/锁）→ 仍 showError 上抛 ───────────────────────────
  reset();
  raw.registerDevice = async () => {
    throw "存储层: sql: database is locked";
  };
  await store().loadDevices(1, true);
  check(
    "⑤ sql 错误仍进错误框（不吞错）",
    store().err !== null && store().err!.tech.includes("database is locked"),
    JSON.stringify(store().err),
  );
  check("⑥ sql 错误不置空态引导", store().devicesUnregistered === false);

  // ── 4) 正常加载 → 设备列表 + 清除引导标记 ─────────────────────────────────
  reset();
  raw.registerDevice = async () => report;
  raw.listDevices = async () => [dev];
  await store().loadDevices(1, true);
  check(
    "⑦ 正常加载 → devices=1 / unregistered=false / err=null",
    store().devices.length === 1 &&
      store().devices[0].deviceId === dev.deviceId &&
      store().devicesUnregistered === false &&
      store().err === null,
  );

  // ── 5) deactivateDevice：设备已不存在 → 视同已下线，不弹错误框 ─────────────
  reset();
  raw.deactivateDevice = async () => {
    throw "目标不存在: device TZ6BRVEZ13E49VKTZ6BRVEZ1";
  };
  raw.listDevices = async () => [];
  await store().deactivateDevice("TZ6BRVEZ13E49VKTZ6BRVEZ1");
  check(
    "⑧ 下线不存在设备 → 刷新列表、err=null",
    store().err === null && store().devicesLoading === false,
    JSON.stringify(store().err),
  );

  // ── 6) deactivateDevice：其它错误仍上抛 ───────────────────────────────────
  reset();
  raw.deactivateDevice = async () => {
    throw "存储层: io: 写入失败";
  };
  await store().deactivateDevice("TZ6BRVEZ13E49VKTZ6BRVEZ1");
  check(
    "⑨ 下线遇其它错误仍进错误框",
    store().err !== null && store().err!.tech.includes("写入失败"),
  );

  // ── 7) i18n 三语 key 齐全 ────────────────────────────────────────────────
  const keys = ["devices.unregistered", "devices.reregister"];
  const langs = ["zh", "zh-TW", "en"] as const;
  const missing: string[] = [];
  for (const lang of langs) {
    for (const key of keys) {
      if (translate(lang, key as never) === key) missing.push(`${lang}:${key}`);
    }
  }
  check("⑩ i18n 三语新增 key 齐全", missing.length === 0, missing.join(","));

  for (const r of results) console.log(r);
  console.log(`DEVICE-NOTFOUND-VERIFY=${fail === 0 ? "PASS" : "FAIL"} pass=${pass} fail=${fail}`);
  const proc = (globalThis as unknown as { process?: { exit(code: number): never } }).process;
  proc?.exit(fail === 0 ? 0 : 1);
}

void main();
