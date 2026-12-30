/**
 * 相关改进 hotfix 单测（Node 侧最小可测形态）
 *
 * 工程现状：harmony/ 无 ets 单测基建（无 ohosTest 目录、无 *.test.ets）。
 * 取舍说明：
 *  1) 错误码三分支——核心逻辑抽纯函数 `classifyProbeError`（AppLock.ets 导出、零 SDK 依赖），
 *     本脚本**直接从 AppLock.ets 源文本**抽取该函数体求值后跑断言 ⇒ 测的是编译进 HAP 的
 *     同一份源文本，不是逻辑镜像（规避"通用客户端验证≠被测客户端验证"）；
 *  2) 接线判据（gate 拦截 / 生命周期接线 / 回读 / 权限声明 / 版本）——静态结构断言
 *     （关键调用点必须存在且落在正确宿主），行为级验证留给 测试通道 复证窗六判据。
 *
 * 运行：node Jmail/harmony/tests/applock-hotfix.test.mjs
 */
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..');

let pass = 0;
let fail = 0;
function ok(cond, name) {
  if (cond) { pass++; console.log(`PASS ${name}`); }
  else { fail++; console.log(`FAIL ${name}`); }
}

// ─────────────────────────────────────────────────────────────
// 1. classifyProbeError 三分支（从源文本抽取求值）
// ─────────────────────────────────────────────────────────────
const applockSrc = readFileSync(join(ROOT, 'entry/src/main/ets/security/AppLock.ets'), 'utf8');
const m = applockSrc.match(/export function classifyProbeError[\s\S]*?\n\}/);
ok(m !== null, 'classifyProbeError exists in AppLock.ets');
if (m !== null) {
  // ArkTS 子集 → JS：剥类型注解（简单文本变换，仅作用于该纯函数）
  const fn = m[0]
    .replace(/^export /, '')
    .replace(/code: number/g, 'code')
    .replace(/\): string \{/g, ') {');
  const classify = new Function(`${fn}; return classifyProbeError;`)();
  ok(classify(201) === 'denied', '201 → denied（缺权限）');
  ok(classify(12500010) === 'notEnrolled', '12500010 → notEnrolled（正常 false）');
  ok(classify(12500000) === 'warn', '其余(12500000) → warn');
  ok(classify(401) === 'warn', '其余(401) → warn');
  ok(classify(0) === 'warn', '其余(0) → warn');
  // 分级必须真正驱动日志级别：denied→hilog.error，其余→hilog.warn，12500010 不落日志
  const probe = applockSrc.match(/private static probeEnrolled[\s\S]*?\n  \}/);
  ok(probe !== null && probe[0].includes('classifyProbeError'), 'probeEnrolled 调用 classifyProbeError');
  ok(probe !== null && probe[0].includes("level === 'denied'") && probe[0].includes('hilog.error'),
    'denied 分支落 hilog.error');
  ok(probe !== null && /else if \(level === 'notEnrolled'\)[\s\S]*?\n      \} else \{\n\s*hilog\.warn/.test(probe[0]),
    '其余分支落 hilog.warn（12500010 静默）');
}

// ─────────────────────────────────────────────────────────────
// 2. 权限声明（module.json5 + 四 locale 文案）
// ─────────────────────────────────────────────────────────────
const moduleJson = readFileSync(join(ROOT, 'entry/src/main/module.json5'), 'utf8');
ok(moduleJson.includes('ohos.permission.ACCESS_BIOMETRIC'), 'module.json5 声明 ACCESS_BIOMETRIC');
ok(moduleJson.includes('$string:perm_biometric'), 'module.json5 权限 reason=perm_biometric');
for (const loc of ['base', 'zh_TW', 'en_US', 'ko_KR']) {
  const s = readFileSync(join(ROOT, `entry/src/main/resources/${loc}/element/string.json`), 'utf8');
  ok(s.includes('"perm_biometric"'), `${loc} perm_biometric 文案`);
  ok(s.includes('"applock_gate_hint"') && s.includes('"applock_gate_unlock"'), `${loc} gate 文案`);
}

// ─────────────────────────────────────────────────────────────
// 3. 生命周期接线（EntryAbility）
// ─────────────────────────────────────────────────────────────
const abilitySrc = readFileSync(join(ROOT, 'entry/src/main/ets/entryability/EntryAbility.ets'), 'utf8');
ok(abilitySrc.includes("import { AppLock } from '../security/AppLock'"), 'EntryAbility import AppLock');
const winCreate = abilitySrc.match(/onWindowStageCreate[\s\S]*?\n  \}/);
ok(winCreate !== null && winCreate[0].includes('AppLock.lockIfEnabled(this.context)'),
  'onWindowStageCreate → lockIfEnabled（冷启闸）');
const fg = abilitySrc.match(/onForeground\(\)[\s\S]*?\n  \}/);
ok(fg !== null && fg[0].includes('AppLock.onForeground(this.context)'), 'onForeground → AppLock.onForeground');
const bg = abilitySrc.match(/onBackground\(\)[\s\S]*?\n  \}/);
ok(bg !== null && bg[0].includes('AppLock.onBackground()'), 'onBackground → AppLock.onBackground');

// ─────────────────────────────────────────────────────────────
// 4. 锁屏 gate（Index 挂载 + @StorageLink 订阅 + authenticate 解锁）
// ─────────────────────────────────────────────────────────────
const indexSrc = readFileSync(join(ROOT, 'entry/src/main/ets/pages/Index.ets'), 'utf8');
ok(indexSrc.includes("import { AppLockGate } from '../security/AppLock'"), 'Index import AppLockGate');
ok(/AppLockGate\(\)/.test(indexSrc.replace(/^\/\/.*$/gm, '')), 'Index build 挂载 AppLockGate');
ok(applockSrc.includes('@StorageLink(AppLock.STATE_KEY)'), 'AppLockGate @StorageLink(STATE_KEY) 订阅');
ok(applockSrc.includes('AppLock.authenticate()'), 'gate 解锁走 AppLock.authenticate()');

// ─────────────────────────────────────────────────────────────
// 4b. 二次修复：认证结果回调 → STATE_KEY → gate 全链（fix-applock2 13:2x）
// ─────────────────────────────────────────────────────────────
// ① STATE_KEY 存原始 boolean：setLocked 用 AppStorage.setOrCreate<boolean>（赋值必然触发刷新）
const setLocked = applockSrc.match(/static setLocked\([\s\S]*?\n  \}/);
ok(setLocked !== null && setLocked[0].includes('AppStorage.setOrCreate<boolean>(AppLock.STATE_KEY, locked)'),
  'setLocked 原始布尔直写 STATE_KEY（无对象内层观测依赖）');
ok(setLocked !== null && !setLocked[0].includes('AppLockState'), 'setLocked 不再依赖 @Observed 对象');
ok(!applockSrc.includes('class AppLockState'), 'AppLockState 类已移除（无残留引用）');
const isLockedFn = applockSrc.match(/static isLocked\(\)[\s\S]*?\n  \}/);
ok(isLockedFn !== null && isLockedFn[0].includes('AppStorage.get<boolean>(AppLock.STATE_KEY)'),
  'isLocked 读原始布尔');

// ② authenticate 回调路径可观测/不卡死（源文本结构断言，行为级留 测试通道 复证窗）
const authFn = applockSrc.match(/static async authenticate\(\)[\s\S]*?\n  \}/);
ok(authFn !== null, 'authenticate 函数体可抽取');
// 三次修复重构：认证会话细节移入 runAuth（回调/兜底/日志），authenticate 负责预校验+降级编排
const runFn = applockSrc.match(/private static runAuth\([\s\S]*?\n  \}/);
ok(runFn !== null, 'runAuth 函数体可抽取');
ok(runFn !== null && /auth busy/.test(authFn[0]), '防重入拒绝路径落 warn 日志（消灭"系统过人脸但 APP 0 日志"主吻合点）');
ok(runFn !== null && runFn[0].includes("'auth scheduled types="),
  'start 前落 info 日志（现场可判"未发起/回调未达/结果失败"三分）');
ok(/export const USER_AUTH_SUCCESS: number = 12500000/.test(applockSrc),
  'USER_AUTH_SUCCESS=12500000 已定义（官方 UserAuthResultCode.SUCCESS）');
ok(runFn !== null && /onResult[\s\S]*?result\.result !== USER_AUTH_SUCCESS[\s\S]*?auth result code/.test(runFn[0]),
  'onResult 仅 result !== 12500000(SUCCESS) 时落 warn 日志（成功不再误报失败）');
ok(runFn !== null && /clearTimeout\(timer\)/.test(runFn[0]) && /timer = setTimeout/.test(runFn[0]),
  '60s 兜底计时器在 finish 内清理（无悬空定时器）');
ok(runFn !== null && /finish\(result\.result\)/.test(runFn[0]),
  'onResult 结果码直通 finish（12500000 成功→解锁链入点）');
ok(authFn !== null && /if \(code === USER_AUTH_SUCCESS\) \{[\s\S]*?setLocked\(false\)[\s\S]*?return true/.test(authFn[0]),
  '成功判据 code === 12500000：写 setLocked(false) → gate 解除');
ok(authFn !== null && !/if \(code === 0\)/.test(authFn[0]),
  'authenticate 不再用 code===0 判成功');
ok(authFn !== null && /'auth not passed code/.test(authFn[0]),
  '失败路径落日志并 return false（保持锁定，不卡死）');

// ③ gate 失败如实呈现（@State authFailed + 重试提示）
const gateFn = applockSrc.match(/export struct AppLockGate[\s\S]*$/);
ok(gateFn !== null && /@State authFailed/.test(gateFn[0]), 'gate @State authFailed 失败态');
ok(gateFn !== null && /gate unlock not passed[\s\S]*?authFailed = true/.test(gateFn[0].replace(/\n/g, '')) ||
   (gateFn !== null && gateFn[0].includes('this.authFailed = true')),
  'gate 失败/异常路径置 authFailed（UI 如实更新）');
for (const loc of ['base', 'zh_TW', 'en_US', 'ko_KR']) {
  const s = readFileSync(join(ROOT, `entry/src/main/resources/${loc}/element/string.json`), 'utf8');
  ok(s.includes('"applock_gate_retry_hint"'), `${loc} 重试提示文案`);
}

// ─────────────────────────────────────────────────────────────
// 4c. 五次修复（根因）：按 SDK d.ts UserAuthResultCode 官方码重映射（fix-applock3 17:3x）
//   官方枚举：SUCCESS=12500000 / FAIL=12500001 / GENERAL_ERROR=12500002 /
//   CANCELED=12500003 / TIMEOUT=12500004 / TYPE_NOT_SUPPORT=12500005 /
//   TRUST_LEVEL_NOT_SUPPORT=12500006 / BUSY=12500007 / INVALID_PARAMETERS=12500008 /
//   LOCKED=12500009 / NOT_ENROLLED=12500010 / CANCELED_FROM_WIDGET=12500011 / PIN_EXPIRED=12500013
// ─────────────────────────────────────────────────────────────
const m2 = applockSrc.match(/export function classifyAuthResult[\s\S]*?\n\}/);
ok(m2 !== null, 'classifyAuthResult exists');
if (m2 !== null) {
  const fn = m2[0].replace(/^export /, '').replace(/code: number/g, 'code').replace(/\): string \{/g, ') {');
  const f = new Function(`${fn}; return classifyAuthResult;`)();
  ok(f(12500000) === 'success', '官方码: 12500000 SUCCESS → success');
  ok(f(12500001) === 'fail', '官方码: 12500001 FAIL → fail');
  ok(f(12500002) === 'general', '官方码: 12500002 GENERAL_ERROR → general（唯一降级重试）');
  ok(f(12500003) === 'canceled', '官方码: 12500003 CANCELED → canceled');
  ok(f(12500004) === 'timeout', '官方码: 12500004 TIMEOUT → timeout');
  ok(f(12500005) === 'typeNotSupport', '官方码: 12500005 TYPE_NOT_SUPPORT → typeNotSupport');
  ok(f(12500006) === 'trustLevelNotSupport', '官方码: 12500006 TRUST_LEVEL_NOT_SUPPORT → trustLevelNotSupport');
  ok(f(12500007) === 'busy', '官方码: 12500007 BUSY → busy');
  ok(f(12500008) === 'invalidParameters', '官方码: 12500008 INVALID_PARAMETERS → invalidParameters');
  ok(f(12500009) === 'locked', '官方码: 12500009 LOCKED → locked');
  ok(f(12500010) === 'notEnrolled', '官方码: 12500010 NOT_ENROLLED → notEnrolled');
  ok(f(12500011) === 'canceledFromWidget', '官方码: 12500011 CANCELED_FROM_WIDGET → canceledFromWidget');
  ok(f(12500013) === 'pinExpired', '官方码: 12500013 PIN_EXPIRED → pinExpired');
  ok(f(0) === 'other', '12500000链旧判: 0 不再算 success → other');
  ok(f(999) === 'other', '其余 → other');
  ok(/GENERAL_ERROR\s*=\s*12500002/.test(applockSrc), '注释/常量注记 GENERAL_ERROR=12500002');
}
const m3 = applockSrc.match(/export function pickDegradedTypes[\s\S]*?\n\}/);
ok(m3 !== null, 'pickDegradedTypes exists');
if (m3 !== null) {
  const fn = m3[0].replace(/^export /, '')
    .replace(/supported: number\[\]/g, 'supported')
    .replace(/\): number\[\] \{/g, ') {')
    .replace(/const (\w+): number =/g, 'const $1 =');
  const f = new Function(`${fn}; return pickDegradedTypes;`)();
  ok(JSON.stringify(f([2, 4, 1])) === '[1]', '降级: 含 PIN → [PIN]（最稳单类型）');
  ok(JSON.stringify(f([2, 4])) === '[2]', '降级: 无 PIN 有 FACE → [FACE]');
  ok(JSON.stringify(f([4])) === '[4]', '降级: 仅 FINGERPRINT → [FINGERPRINT]');
  ok(JSON.stringify(f([])) === '[]', '降级: 空 → []');
}
ok(/private static supportedTypes[\s\S]*?getAvailableStatus/.test(applockSrc),
  'getAvailableStatus 预校验（逐类型支持集）');
ok(/precheck empty, fallback to full combo/.test(applockSrc),
  '预检全失败回退三类型全组合（不因预检误判锁死用户）');
ok(authFn !== null && /if \(classifyAuthResult\(code\) === 'general'\)[\s\S]*?pickDegradedTypes\(supported\)[\s\S]*?runAuth\(degraded, userAuth\.AuthTrustLevel\.ATL2\)/.test(authFn[0]),
  '仅真正 GENERAL_ERROR(12500002) → 一次降级重试（单类型 + ATL2）；12500000 不触发');
ok(!/12500000\s*=\s*GENERAL_ERROR|12500000\s*→\s*GENERAL_ERROR|12500000\s*→\s*'general'/.test(applockSrc),
  '源文本中 12500000=GENERAL_ERROR / 12500000→general 误判 0 命中');
ok(/runAuth\(supported, userAuth\.AuthTrustLevel\.ATL1\)/.test(applockSrc),
  '首发仍 ATL1（预校验支持集）');
ok(/'auth scheduled types=/.test(applockSrc),
  'start 调度日志带 types/atl/delay（现场可归因请求构造与时机）');
ok(/timer = setTimeout\(\(\): void => finish\(12500004\), 60_000\)/.test(applockSrc),
  '兜底超时按官方 TIMEOUT=12500004 回传（kind=timeout 可观测）');

// ─────────────────────────────────────────────────────────────
// 4d. 四次修复：widget 输入面失焦（窗4 定谳）——发起时序竞态
// ─────────────────────────────────────────────────────────────
ok(/AUTH_START_DELAY_MS: number = 300/.test(applockSrc), '发起延迟常量 300ms（点击事务先结算）');
ok(/startTimer = setTimeout\(\(\): void => \{[\s\S]*?instance\.start\(\);[\s\S]*?\}, AUTH_START_DELAY_MS\)/.test(applockSrc),
  'start() 经延迟回调发起（不再同步立即发起，消除 widget 焦点竞态）');
ok(/if \(startTimer >= 0\) \{[\s\S]*?clearTimeout\(startTimer\)/.test(applockSrc),
  'settle 时取消未发起的延迟 start（无悬空定时器）');
ok(/instance\.on\('authTip'/.test(applockSrc), '订阅 authTip 中间状态（WIDGET_LOADED/RELEASED 时序可观测；SDK d.ts 实有重载）');
ok(/'auth tip /.test(applockSrc), 'authTip 事件落日志（与 项目负责人 输入时间先后可核）');
ok(/token=%\{public\}s',[\s\S]*?result\.token !== undefined/.test(applockSrc),
  '结果对象含 token 在位诊断（12500000 SUCCESS 回调应带 token=yes）');

// ─────────────────────────────────────────────────────────────
// 5. TabPanes 开关态重启回读
// ─────────────────────────────────────────────────────────────
const tabSrc = readFileSync(join(ROOT, 'entry/src/main/ets/components/TabPanes.ets'), 'utf8');
const ataAll = [...tabSrc.matchAll(/aboutToAppear\(\): void \{[\s\S]*?\n  \}/g)].map((m) => m[0]);
ok(ataAll.some((b) => b.includes('this.appLockOn = AppLock.isEnabled(ctx)')),
  'TabPanes.aboutToAppear 回读 AppLock.isEnabled');

// ─────────────────────────────────────────────────────────────
// 6. 版本（harmony 单端 hotfix）
// ─────────────────────────────────────────────────────────────
const appJson = readFileSync(join(ROOT, 'AppScope/app.json5'), 'utf8');
ok(/"versionName"\s*:\s*"0\.8\.25"/.test(appJson), 'app.json5 versionName=0.8.25');
ok(/"versionCode"\s*:\s*38/.test(appJson), 'app.json5 versionCode=38（0.8.25 候选版）');
ok(!/12500000\s*GENERAL_ERROR/.test(appJson), 'app.json5 注记无 12500000=GENERAL_ERROR 误判');

console.log(`\nRESULT pass=${pass} fail=${fail}`);
process.exit(fail > 0 ? 1 : 0);
