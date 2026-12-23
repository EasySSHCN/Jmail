/**
 * Jmail Harmony OTA M3b（0.8.20 应用内下载 + 校验 + 交付接线）静态/纯逻辑验证。
 *
 * 与 ota-m3.test.mjs 同法：
 *  1) 纯逻辑函数（downloadPercent / downloadRetryDelayMs / resumeOffsetOf / receivedBytesOf /
 *     validateHapModuleMeta）直接从 OtaLogic.ets 源文本抽取求值——测的是编译进 HAP 的同一份源文本；
 *     阶段/错误码常量值从 OtaModels.ets 抽取注入；
 *  2) 接线判据（request.agent、progress、pause/resume/stop/retry、begins/ends Range、sha256+size、
 *     module.json 断言、fail-closed 删文件、状态机迁移、取消清理、OtaDelivery 调用、先验签链不变）做静态结构断言；
 *  3) 行为级/真机判据（真实下载/暂停/续传/校验失败/保存）留给 鸿蒙真机 窗（用例1–用例12）。
 *
 * 运行：node Jmail/harmony/tests/ota-m3b-download.test.mjs
 */
import { existsSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..');
const ETS = join(ROOT, 'entry/src/main/ets');

let pass = 0;
let fail = 0;
function ok(cond, name) {
  if (cond) { pass++; console.log(`PASS ${name}`); }
  else { fail++; console.log(`FAIL ${name}`); }
}
function between(src, startMarker, endMarker) {
  const a = src.indexOf(startMarker);
  if (a < 0) return '';
  const b = src.indexOf(endMarker, a + startMarker.length);
  return b < 0 ? src.substring(a) : src.substring(a, b);
}
/** 取一个两空格缩进的静态方法体（含签名行，到方法闭合 `\n  }`）。 */
function methodBody(src, signatureStart) {
  const a = src.indexOf(signatureStart);
  if (a < 0) return '';
  const end = src.indexOf('\n  }\n', a);
  return end < 0 ? src.substring(a) : src.substring(a, end + 5);
}

const modelsSrc = readFileSync(join(ETS, 'commons/ota/OtaModels.ets'), 'utf8');
const logicSrc = readFileSync(join(ETS, 'commons/ota/OtaLogic.ets'), 'utf8');
const dlSrc = readFileSync(join(ETS, 'commons/ota/OtaDownload.ets'), 'utf8');
const managerSrc = readFileSync(join(ETS, 'commons/ota/OtaManager.ets'), 'utf8');
const deliveryPath = join(ETS, 'commons/ota/OtaDelivery.ets');
const deliverySrc = existsSync(deliveryPath) ? readFileSync(deliveryPath, 'utf8') : '';
const promptSrc = readFileSync(join(ETS, 'components/OtaUpdatePrompt.ets'), 'utf8');
const paneSrc = readFileSync(join(ETS, 'components/OtaUpdatePane.ets'), 'utf8');
const prefsSrc = readFileSync(join(ETS, 'commons/ota/OtaPrefs.ets'), 'utf8');

// ─────────────────────────────────────────────────────────────
// 1. OtaModels：阶段常量 / 错误码 / 状态字段
// ─────────────────────────────────────────────────────────────
function modelConst(cls, name) {
  const re = new RegExp(`class\\s+${cls}\\s*\\{[\\s\\S]*?static readonly ${name}: string = '([^']+)'`);
  const m = modelsSrc.match(re);
  return m ? m[1] : null;
}
const EXPECT_PHASES = {
  IDLE: 'idle', DOWNLOADING: 'downloading', PAUSED: 'paused', VERIFYING: 'verifying', READY: 'ready',
  DELIVERING: 'delivering', AWAITING_USER_CONFIRM: 'awaiting_user_confirm', ERROR: 'error',
  CANCELLED: 'cancelled',
};
const OtaDownloadPhase = {};
for (const [k, v] of Object.entries(EXPECT_PHASES)) {
  OtaDownloadPhase[k] = modelConst('OtaDownloadPhase', k);
  ok(OtaDownloadPhase[k] === v, `OtaDownloadPhase.${k} === '${v}'`);
}
ok(modelsSrc.includes('class OtaDownloadPhase'), 'OtaModels 定义 OtaDownloadPhase');
ok(modelsSrc.includes('class OtaDownloadState'), 'OtaModels 定义 OtaDownloadState');
const EXPECT_ERRORS = {
  DOWNLOAD: 'download', STORAGE: 'storage', SIZE: 'size', SHA: 'sha', ZIP: 'zip', META: 'meta',
  PACKAGE: 'package', VERSION: 'version', BUILD_MODE: 'build_mode', SAVE: 'save',
};
const OtaErrorCode = {};
for (const [k, v] of Object.entries(EXPECT_ERRORS)) {
  OtaErrorCode[k] = modelConst('OtaErrorCode', k);
  ok(OtaErrorCode[k] === v, `OtaErrorCode.${k} === '${v}'`);
}
for (const [k, v] of Object.entries({
  NETWORK: 'network', HTTP: 'http', SIGNATURE: 'signature', SIGNATURE_UNAVAILABLE: 'signature_unavailable',
  MANIFEST: 'manifest', DOMAIN: 'domain', APP_ID: 'app_id', URL: 'url', PRIVACY: 'privacy', INTERNAL: 'internal',
})) {
  ok(modelConst('OtaErrorCode', k) === v, `既有 OtaErrorCode.${k} 保持 '${v}'（阶段 A 不变）`);
}
const stateBlock = between(modelsSrc, 'export class OtaDownloadState {', 'export class OtaCheckState {');
const STATE_FIELDS = ['phase', 'version', 'versionCode', 'sha256', 'total', 'received', 'percent',
  'bytesPerSecond', 'filePath', 'savedUri', 'suggestedName', 'openAttempted', 'openLaunched',
  'deliveryMessage', 'errorCode', 'errorDetail', 'retryCount'];
for (const f of STATE_FIELDS) {
  ok(new RegExp(`^\\s+${f}:\\s+(string|number|boolean)\\s*=`, 'm').test(stateBlock),
    `OtaDownloadState 字段 ${f} 存在且有默认值`);
}
ok(/download:\s*OtaDownloadState\s*=\s*new OtaDownloadState\(\)/.test(
  between(modelsSrc, 'export class OtaCheckState {', '\n}')),
  'OtaCheckState 新增 download: OtaDownloadState（currentState 快照携带）');

// ─────────────────────────────────────────────────────────────
// 2. OtaLogic 纯函数抽取求值
// ─────────────────────────────────────────────────────────────
const maxRetryM = logicSrc.match(/export const OTA_DOWNLOAD_MAX_AUTO_RETRIES[^=]*=\s*(\d+)/);
ok(maxRetryM !== null && Number(maxRetryM[1]) === 3, 'OTA_DOWNLOAD_MAX_AUTO_RETRIES = 3（应用层最多 3 次自动重试）');

const fnNames = ['isPositiveInt', 'downloadPercent', 'downloadRetryDelayMs', 'resumeOffsetOf',
  'receivedBytesOf', 'validateHapModuleMeta'];
const fnJs = [];
for (const name of fnNames) {
  const m = logicSrc.match(new RegExp(`export function ${name}[\\s\\S]*?\\n\\}`));
  ok(m !== null, `OtaLogic.${name} 可抽取`);
  if (m) {
    fnJs.push(m[0]
      .replace(/^export /, '')
      .replace(/\s+as\s+object\s+as\s+OtaHapModuleRaw/g, '')
      .replace(/:\s*(string\[\]|string|number|boolean|RegExp|OtaHapModuleRaw|OtaHapAppRaw)/g, ''));
  }
}
const logic = new Function(`const OtaErrorCode = ${JSON.stringify(OtaErrorCode)};\n${fnJs.join('\n')}\n` +
  `return { isPositiveInt, downloadPercent, downloadRetryDelayMs, resumeOffsetOf, receivedBytesOf, validateHapModuleMeta };`)();

// 2.1 百分比
ok(logic.downloadPercent(0, 100) === 0, 'downloadPercent: 0/100 = 0');
ok(logic.downloadPercent(50, 100) === 50, 'downloadPercent: 50/100 = 50');
ok(logic.downloadPercent(100, 100) === 100, 'downloadPercent: 100/100 = 100');
ok(logic.downloadPercent(150, 100) === 100, 'downloadPercent: 超总量夹取 100');
ok(logic.downloadPercent(-1, 100) === 0, 'downloadPercent: 负数 → 0');
ok(logic.downloadPercent(10, 0) === 0, 'downloadPercent: total<=0 → 0（除零保护）');
ok(logic.downloadPercent(1, 3) === 33, 'downloadPercent: 向下取整（1/3=33）');
ok(logic.downloadPercent(22103787, 22103787) === 100, 'downloadPercent: 真实 HAP 22103787 完整 → 100');

// 2.2 自动重试退避
ok(logic.downloadRetryDelayMs(1) === 1000, 'downloadRetryDelayMs: 第1次 → 1000ms');
ok(logic.downloadRetryDelayMs(2) === 2000, 'downloadRetryDelayMs: 第2次 → 2000ms');
ok(logic.downloadRetryDelayMs(3) === 4000, 'downloadRetryDelayMs: 第3次 → 4000ms');
ok(logic.downloadRetryDelayMs(4) === 8000, 'downloadRetryDelayMs: 超过 3 次封顶 8000ms');
ok(logic.downloadRetryDelayMs(0) === 1000, 'downloadRetryDelayMs: <=0 按 1000ms');

// 2.3 续传 offset
ok(logic.resumeOffsetOf(0, 100) === 0, 'resumeOffsetOf: 无 .part → 0');
ok(logic.resumeOffsetOf(50, 100) === 50, 'resumeOffsetOf: 0<part<size → Range 从 50 续传');
ok(logic.resumeOffsetOf(100, 100) === 100, 'resumeOffsetOf: part==size → 直接校验');
ok(logic.resumeOffsetOf(101, 100) === 0, 'resumeOffsetOf: part>size 越界不可信 → 从 0 重下');
ok(logic.resumeOffsetOf(-5, 100) === 0, 'resumeOffsetOf: 负数 → 0');
ok(logic.resumeOffsetOf(50, 0) === 0, 'resumeOffsetOf: expected<=0 → 0');

// 2.4 已下载字节
ok(logic.receivedBytesOf(0, 10, 100) === 10, 'receivedBytesOf: 0+10=10');
ok(logic.receivedBytesOf(90, 20, 100) === 100, 'receivedBytesOf: 夹取到 total');
ok(logic.receivedBytesOf(50, 0, 100) === 50, 'receivedBytesOf: 仅已提交 .part');
ok(logic.receivedBytesOf(0, -5, 100) === 0, 'receivedBytesOf: 负分片字节 → 0');
ok(logic.receivedBytesOf(0, 10, 0) === 0, 'receivedBytesOf: total<=0 → 0');

// 2.5 HAP module.json 断言
const goodMeta = JSON.stringify({
  app: { bundleName: 'com.jmail.app', versionName: '0.8.20', versionCode: 33, buildMode: 'release', debug: false },
  module: { name: 'entry' },
});
const meta = logic.validateHapModuleMeta;
ok(meta(goodMeta, 'com.jmail.app', '0.8.20', 33) === '', 'module.json 正常 → 通过');
ok(meta(JSON.stringify({ app: { bundleName: 'com.evil.app', versionName: '0.8.20', versionCode: 33, buildMode: 'release', debug: false } }),
  'com.jmail.app', '0.8.20', 33) === 'package', 'module.json bundleName 不符 → package');
ok(meta(JSON.stringify({ app: { bundleName: 'com.jmail.app', versionName: '0.8.19', versionCode: 33, buildMode: 'release', debug: false } }),
  'com.jmail.app', '0.8.20', 33) === 'version', 'module.json versionName 不符 → version');
ok(meta(JSON.stringify({ app: { bundleName: 'com.jmail.app', versionName: '0.8.20', versionCode: 32, buildMode: 'release', debug: false } }),
  'com.jmail.app', '0.8.20', 33) === 'version', 'module.json versionCode 不符 → version');
ok(meta(JSON.stringify({ app: { bundleName: 'com.jmail.app', versionName: '0.8.20', versionCode: 33, buildMode: 'debug', debug: false } }),
  'com.jmail.app', '0.8.20', 33) === 'build_mode', 'module.json buildMode=debug → build_mode');
ok(meta(JSON.stringify({ app: { bundleName: 'com.jmail.app', versionName: '0.8.20', versionCode: 33, buildMode: 'release', debug: true } }),
  'com.jmail.app', '0.8.20', 33) === 'build_mode', 'module.json debug=true → build_mode');
ok(meta(JSON.stringify({ app: { bundleName: 'com.jmail.app', versionName: '0.8.20', versionCode: 33, buildMode: 'release' } }),
  'com.jmail.app', '0.8.20', 33) === 'meta', 'module.json 缺 debug 字段 → meta');
ok(meta(JSON.stringify({ app: { bundleName: 'com.jmail.app', versionName: '0.8.20', versionCode: '33', buildMode: 'release', debug: false } }),
  'com.jmail.app', '0.8.20', 33) === 'meta', 'module.json versionCode 非数字 → meta');
ok(meta(JSON.stringify({ app: { bundleName: 'com.jmail.app', versionName: '0.8.20', versionCode: 0, buildMode: 'release', debug: false } }),
  'com.jmail.app', '0.8.20', 33) === 'meta', 'module.json versionCode<=0 → meta');
ok(meta('{"module":{}}', 'com.jmail.app', '0.8.20', 33) === 'meta', 'module.json 缺 app → meta');
ok(meta('not-json', 'com.jmail.app', '0.8.20', 33) === 'meta', 'module.json 非法 JSON → meta');
ok(meta('[]', 'com.jmail.app', '0.8.20', 33) === 'meta', 'module.json 根为数组 → meta');
ok(meta(JSON.stringify({ app: { bundleName: 'com.evil.app', versionName: '0.0.1', versionCode: 1, buildMode: 'debug', debug: true } }),
  'com.jmail.app', '0.8.20', 33) === 'package', '多重不符按序先报 package');
ok(meta(JSON.stringify({ app: { bundleName: 'com.jmail.app', versionName: '0.8.20', versionCode: 33, buildMode: 'release', debug: false } }),
  'com.jmail.app.test', '0.8.20', 33) === 'package', '期望 bundleName 可配置（来自已验签平台 appId）');

// ─────────────────────────────────────────────────────────────
// 3. OtaDownload.ets 静态接线判据
// ─────────────────────────────────────────────────────────────
ok(dlSrc.includes("import { request, zlib } from '@kit.BasicServicesKit'"), '下载/解包来自 @kit.BasicServicesKit（request、zlib）');
ok(dlSrc.includes("import { fileIo as fs, hash, statfs } from '@kit.CoreFileKit'"), '文件/哈希/空间来自 @kit.CoreFileKit（fs、hash、statfs）');
ok(dlSrc.includes('request.agent.create(ctx, cfg)'), '使用 request.agent.create 创建下载任务');
ok(dlSrc.includes('action: request.agent.Action.DOWNLOAD'), '任务 action = Action.DOWNLOAD');
ok(dlSrc.includes('mode: request.agent.Mode.BACKGROUND'), '任务 mode = BACKGROUND（服务侧执行）');
ok(dlSrc.includes("'Cache-Control': 'no-cache'"), '下载请求头带 Cache-Control: no-cache');
ok(dlSrc.includes("'Accept': 'application/octet-stream'"), '下载请求头带 Accept: application/octet-stream');
ok(dlSrc.includes('saveas: seg'), '任务 saveas 指向独立分片 .seg 文件');
ok(dlSrc.includes('overwrite: true'), '分片任务 overwrite=true（避免原文件续写限制）');
ok(dlSrc.includes('retry: true'), '任务 retry=true（系统侧后台重试）');
ok(dlSrc.includes('gauge: true'), '任务 gauge=true（通知栏进度）');
ok(dlSrc.includes('network: request.agent.Network.ANY'), '网络类型 ANY（不强制 Wi-Fi）');
ok(dlSrc.includes('index: 0'), '任务 index=0');
ok(dlSrc.includes('begins: offset'), 'Range 起始：begins = offset（断点续传）');
ok(dlSrc.includes('ends: cand.size - 1'), 'Range 结束：ends = size - 1');
ok(dlSrc.includes("t.on('progress'"), '监听 progress 事件');
ok(dlSrc.includes("t.on('completed'"), '监听 completed 事件');
ok(dlSrc.includes("t.on('failed'"), '监听 failed 事件');
ok(dlSrc.includes("t.on('pause'"), '监听 pause 事件');
ok(dlSrc.includes("t.on('resume'"), '监听 resume 事件');
ok(dlSrc.includes('t.pause()'), '暂停：task.pause()');
ok(dlSrc.includes('t.resume()'), '恢复：task.resume()');
ok(dlSrc.includes('t.stop()'), '取消：task.stop()');
ok(dlSrc.includes('request.agent.remove('), '任务移除：request.agent.remove（取消/完成后清理任务队列）');
ok(dlSrc.includes('await t.start()'), '创建后显式 task.start()');
ok(dlSrc.includes('await request.agent.create(ctx, cfg)'), 'create 后处理状态竞态（创建期间取消/暂停）');

// 3.1 落盘路径 .part/.seg/.hap
ok(dlSrc.includes("static readonly PART_SUFFIX: string = '.hap.part'"), '断点文件后缀 .hap.part');
ok(dlSrc.includes("static readonly SEG_SUFFIX: string = '.hap.seg'"), '分片文件后缀 .hap.seg');
ok(dlSrc.includes("OTA_SUBDIR: string = 'ota'"), '下载目录 filesDir/ota');
ok(dlSrc.includes("context.filesDir + '/' + OTA_SUBDIR"), '断点/分片落在 filesDir/ota');
ok(dlSrc.includes("candidate.sha256 + OtaDownloader.PART_SUFFIX"), '断点路径含已验签清单 sha256');
ok(dlSrc.includes("candidate.sha256 + '.hap'"), '最终件 <sha>.hap');
ok(dlSrc.includes("VERIFY_SUBDIR: string = 'ota-verify'"), '校验临时目录 cacheDir/ota-verify');
ok(dlSrc.includes("ctx.cacheDir + '/' + VERIFY_SUBDIR"), '解包临时目录在 cacheDir');

// 3.2 断点续传（应用层 .seg 追加 / 越界重下 / 服务端忽略 Range）
ok(dlSrc.includes('resumeOffsetOf(partSize, candidate.size)'), '开始下载时按 .part 大小计算续传 offset');
ok(dlSrc.includes('if (partSize > 0 && offset !== partSize)'), '.part 越界（> size）丢弃并从头再下');
ok(dlSrc.includes('OtaDownloader.appendFile(segPath, OtaDownloader.partPath)'), '分片完成：应用侧把 .seg 追加到 .part');
ok(dlSrc.includes('fs.renameSync(segPath, OtaDownloader.partPath)'), 'offset=0 时 .seg 直接改名 .part（全量完成）');
ok(dlSrc.includes("'segment size actual=' + actual + ' expected=' + expected"), '分片字节数 != size-offset → 失败重试');
ok(dlSrc.includes('actual === OtaDownloader.total'), '服务端忽略 Range 返回 200 全量 → 整文件替换 .part');
ok(dlSrc.includes('private static appendFile(') && dlSrc.includes('fs.OpenMode.APPEND'), 'appendFile 以 APPEND 模式写 .part');
ok(dlSrc.includes('fs.writeSync(destFile.fd, buf, { length: n })'), 'appendFile 分块 writeSync');
ok(dlSrc.includes('private static async sha256Hex('), '校验整文件 SHA-256（最终权威）');
ok(dlSrc.includes('receivedBytesOf(OtaDownloader.segOffset, segBytes'), '进度 = 分片已落盘字节 + 已提交 offset');

// 3.3 暂停/恢复/取消/重试
ok(dlSrc.includes('static async pause()') && dlSrc.includes('await t.pause()'), 'pause()：task.pause 并置 paused');
ok(dlSrc.includes('static async resume()') && dlSrc.includes('await t.resume()'), 'resume()：同任务 task.resume');
ok(dlSrc.includes('fallback Range restart'), 'resume 失败回退 Range 分片续传');
ok(/resume\(\)[\s\S]*?discardTask\(\)[\s\S]*?startSegmentSafe\(gen, OtaDownloader\.committedOffset\(\)\)/.test(dlSrc),
  'resume 回退：丢弃旧任务/未提交 .seg → 以 .part 大小新建 Range 任务');
ok(dlSrc.includes('static async cancel()'), 'cancel() 存在');
const cancelBody = methodBody(dlSrc, 'static async cancel(): Promise<void> {');
ok(cancelBody.includes('OtaDownloader.generation++'), 'cancel：generation++ 使旧回调失效');
ok(cancelBody.includes('OtaDownloader.clearRetryTimer()'), 'cancel：清除重试计时器');
ok(cancelBody.includes('OtaDownloader.phase = OtaDownloadPhase.CANCELLED'), 'cancel → cancelled');
ok(cancelBody.includes('await OtaDownloader.discardTask()'), 'cancel：stop + remove 任务');
ok(cancelBody.includes('OtaDownloader.cleanupAllTemp()'), 'cancel：删除临时文件');
ok(cancelBody.indexOf('clearRetryTimer') < cancelBody.indexOf('discardTask') &&
  cancelBody.indexOf('discardTask') < cancelBody.indexOf('cleanupAllTemp'), 'cancel 顺序：清计时器 → 停任务 → 删文件');
const cleanupAllBody = methodBody(dlSrc, 'private static cleanupAllTemp(): void {');
ok(cleanupAllBody.includes('removeFile(OtaDownloader.partPath)') &&
  cleanupAllBody.includes('removeFile(OtaDownloader.finalPath)') &&
  cleanupAllBody.includes('removeSegFiles(sha)') &&
  cleanupAllBody.includes('removeDir(ctx.cacheDir'), 'cleanupAllTemp 删除 .part、最终 .hap、.seg*、校验临时目录');
ok(dlSrc.includes('static async retry()'), 'retry() 存在');
const retryBody = methodBody(dlSrc, 'static async retry(): Promise<void> {');
ok(retryBody.includes('OtaDownloader.phase !== OtaDownloadPhase.ERROR'), 'retry 仅允许 phase=error');
ok(retryBody.includes('OtaDownloader.generation++') && retryBody.includes('OtaDownloader.retryCount = 0'),
  'retry：generation++、自动重试计数清零');
ok(retryBody.includes('OtaDownloader.committedOffset()') && retryBody.includes('startSegmentSafe(gen, offset)'),
  'retry：从已提交 .part 续传（校验失败已删文件则从 0）');
ok(dlSrc.includes('OtaDownloader.MAX_AUTO_RETRIES') && dlSrc.includes('OtaDownloader.retryCount++'),
  '失败自动重试：retryCount++ 上限 MAX_AUTO_RETRIES');
ok(dlSrc.includes('downloadRetryDelayMs(OtaDownloader.retryCount)') && dlSrc.includes('OtaDownloader.retryTimer = setTimeout'),
  '失败自动重试：退避计时器 setTimeout(downloadRetryDelayMs)');
ok(dlSrc.includes("OtaDownloader.setError(OtaErrorCode.DOWNLOAD,"), '自动重试用尽 → errorCode=download');
ok(dlSrc.includes('if (gen !== OtaDownloader.generation)'), '旧任务回调按 generation 过滤');
ok(dlSrc.includes('if (gen !== OtaDownloader.generation || OtaDownloader.phase !== OtaDownloadPhase.DOWNLOADING)'),
  'create 期间取消/暂停：移除刚创建任务不启动');

// 3.4 状态机迁移
for (const phase of ['DOWNLOADING', 'PAUSED', 'VERIFYING', 'READY', 'ERROR', 'CANCELLED']) {
  ok(dlSrc.includes(`phase = OtaDownloadPhase.${phase}`) || dlSrc.includes(`phase === OtaDownloadPhase.${phase}`),
    `下载器引用阶段 OtaDownloadPhase.${phase}`);
}
ok(dlSrc.includes('private static phase: string = OtaDownloadPhase.IDLE'), '初始阶段 idle');
ok(dlSrc.includes('OtaDownloader.phase = OtaDownloadPhase.PAUSED') &&
  dlSrc.includes('OtaDownloader.phase = OtaDownloadPhase.DOWNLOADING'), 'paused ↔ downloading 迁移存在');
ok(dlSrc.includes('OtaDownloader.phase = OtaDownloadPhase.VERIFYING') &&
  dlSrc.includes('OtaDownloader.phase = OtaDownloadPhase.READY'), 'verifying → ready 迁移存在');
const setErrorBody = methodBody(dlSrc, 'private static setError(code: string, detail: string): void {');
ok(setErrorBody.includes('OtaDownloader.phase = OtaDownloadPhase.ERROR'), 'setError 落 phase=error');
ok(!/OtaDownloadPhase\.READY/.test(setErrorBody), 'error 路径不进入 ready');
ok(dlSrc.includes('OtaDownloader.phase = OtaDownloadPhase.READY;\n      OtaDownloader.publish();\n      hilog.info(HILOG_DOMAIN, HILOG_TAG, \'verify ok -> ready'),
  'ready 只在 verifyFile 全部断言通过后设置');

// 3.5 校验链（size → sha256 → zip → module.json）
const verifyBody = methodBody(dlSrc, 'private static async verifyFile(gen: number): Promise<void> {');
ok(verifyBody !== '', 'verifyFile 方法可定位');
ok(verifyBody.includes('fs.statSync(part)') && verifyBody.includes('st.size !== cand.size') &&
  verifyBody.includes('OtaErrorCode.SIZE'), '校验 1：fs.statSync 大小严格 == 清单 size → 否则 size');
ok(verifyBody.includes('await OtaDownloader.sha256Hex(part)') && verifyBody.includes('digest !== cand.sha256') &&
  verifyBody.includes('OtaErrorCode.SHA'), '校验 2：整文件 SHA-256 == 清单 sha256 → 否则 sha');
ok(verifyBody.includes("fs.copyFileSync(part, zipPath)") && verifyBody.includes("zipPath: string = vdir + '/pkg.zip'"),
  '校验 3：复制为 .zip 临时件（zlib 需 .zip 后缀）');
ok(verifyBody.includes('await zlib.decompressFile(zipPath, outDir)') && verifyBody.includes('OtaErrorCode.ZIP'),
  '校验 3：zlib.decompressFile 解 HAP，失败 → zip');
ok(verifyBody.includes("modulePath: string = outDir + '/module.json'") && verifyBody.includes('fs.accessSync(modulePath)') &&
  verifyBody.includes('fs.readTextSync(modulePath)'), '校验 4：读取解包后的 module.json');
ok(verifyBody.includes('validateHapModuleMeta(text, OTA_HARMONY_APP_ID, cand.version, cand.versionCode)'),
  '校验 4：断言 bundleName/versionName/versionCode/buildMode=release/debug=false（与已验签 variant 比对）');
ok(verifyBody.indexOf('OtaErrorCode.SIZE') < verifyBody.indexOf('OtaErrorCode.SHA') &&
  verifyBody.indexOf('OtaErrorCode.SHA') < verifyBody.indexOf('OtaErrorCode.ZIP') &&
  verifyBody.indexOf('OtaErrorCode.ZIP') < verifyBody.indexOf('validateHapModuleMeta('),
  '校验顺序：size → sha256 → zip → module.json');
ok(verifyBody.indexOf('validateHapModuleMeta(') < verifyBody.indexOf('OtaDownloadPhase.READY') &&
  verifyBody.indexOf('fs.renameSync(part, finalPath)') < verifyBody.indexOf('OtaDownloadPhase.READY'),
  '只有 module.json 断言通过并改名 .hap 后才 ready');
ok(verifyBody.includes('OtaDownloader.removeFile(finalPath)') && verifyBody.includes('fs.renameSync(part, finalPath)'),
  '通过后 .part → <sha>.hap（先清旧最终件）');
const failVerifyBody = methodBody(dlSrc, 'private static failVerify(code: string, detail: string, vdir: string): void {');
ok(failVerifyBody.includes('OtaDownloader.removeFile(OtaDownloader.partPath)') &&
  failVerifyBody.includes('OtaDownloader.removeFile(OtaDownloader.finalPath)') &&
  failVerifyBody.includes('OtaDownloader.removeSegFiles(sha)') &&
  failVerifyBody.includes('OtaDownloader.removeDir(vdir)'), 'fail-closed：校验失败删除 .part/最终 .hap/.seg*/校验临时目录');
ok(failVerifyBody.includes('OtaDownloader.received = 0') && failVerifyBody.includes('OtaDownloader.setError(code, detail)'),
  'fail-closed：归零进度并收敛为 error（带具体 code）');
ok(!/phase\s*=\s*OtaDownloadPhase\.READY/.test(failVerifyBody), 'fail-closed：失败路径不置 ready');

// 3.6 SHA-256（hash.hash 优先 + cryptoFramework 回退）
ok(dlSrc.includes("await hash.hash(path, 'sha256')"), 'SHA-256 优先 @ohos.file.hash hash.hash(path, sha256)');
ok(dlSrc.includes('return h.toLowerCase()'), 'hash.hash 结果大写转小写后比较');
ok(dlSrc.includes("cryptoFramework.createMd('SHA256')"), '回退：cryptoFramework.createMd(SHA256)');
ok(dlSrc.includes('await md.update(blob)') && dlSrc.includes('await md.digest()'), '回退：分块 update/digest');
ok(dlSrc.includes('private static toHex(') && dlSrc.includes("return out.toLowerCase()"), '回退：hex 小写');
ok(dlSrc.includes('if (digest !== cand.sha256)'), '摘要严格 === 清单 sha256（小写 hex）');

// 3.7 存储 / 清理
ok(dlSrc.includes('statfs.getFreeSizeSync(context.filesDir)') && dlSrc.includes('STORAGE_MARGIN_BYTES: number = 32 * 1024 * 1024'),
  '下载前 statfs.getFreeSizeSync，要求 free ≥ size + 32 MiB');
ok(dlSrc.includes('OtaErrorCode.STORAGE'), '空间不足 → errorCode=storage');
ok(dlSrc.includes('cleanupOtherVersions(candidate.sha256)'), '开始下载时清理其他版本旧文件');
ok(dlSrc.includes('private static removeSegFiles('), '存在 .seg* 清理（启动/取消/校验失败）');

// 3.8 进度节流 / 速度
ok(dlSrc.includes('PROGRESS_PUBLISH_INTERVAL_MS: number = 250'), '进度发布节流 250ms');
ok(dlSrc.includes('if (now - OtaDownloader.lastPublishAt >= PROGRESS_PUBLISH_INTERVAL_MS)'), 'progress 事件节流后 publish');
ok(dlSrc.includes('s.percent = OtaDownloader.percentSafe()') && dlSrc.includes('s.bytesPerSecond = OtaDownloader.bytesPerSecond'),
  '状态快照含 percent/bytesPerSecond');
ok(dlSrc.includes('s.total = OtaDownloader.total') && dlSrc.includes('s.received = OtaDownloader.received'),
  '状态快照含 received/total（总大小取已验签清单 size）');

// 3.9 不碰系统安装能力 / 不引 updateManager
ok(!/bundleManager|INSTALL_BUNDLE|AppGalleryKit|updateManager/.test(dlSrc), 'OtaDownload 不调用任何系统安装 API/updateManager');
ok(!/\.install\(/.test(managerSrc), 'OtaManager 不调用 install API（普通应用不可代码安装）');

// ─────────────────────────────────────────────────────────────
// 4. OtaManager M3b 集成
// ─────────────────────────────────────────────────────────────
ok(managerSrc.includes("import { OtaDownloader } from './OtaDownload'"), 'OtaManager import OtaDownloader');
ok(managerSrc.includes("import { OtaDelivery } from './OtaDelivery'"), 'OtaManager import OtaDelivery（约定接口）');
ok(managerSrc.includes("EVENT_DOWNLOAD: string = 'jmail.ota.download'"), '新增 EVENT_DOWNLOAD = jmail.ota.download');
ok(managerSrc.includes("EVENT_CHANGED: string = 'jmail.ota.changed'"), 'EVENT_CHANGED 保持 jmail.ota.changed');
for (const sig of [
  'static currentDownloadState(): OtaDownloadState',
  'static async startDownload(context: common.UIAbilityContext): Promise<void>',
  'static async pauseDownload(): Promise<void>',
  'static async resumeDownload(): Promise<void>',
  'static async cancelDownload(): Promise<void>',
  'static async retryDownload(context: common.UIAbilityContext): Promise<void>',
  'static async savePackage(context: common.UIAbilityContext): Promise<void>',
  'static async openSavedPackage(context: common.UIAbilityContext): Promise<void>',
]) {
  ok(managerSrc.includes(sig), `OtaManager 暴露 ${sig.split('(')[0]}`);
}
ok(managerSrc.includes('s.download = OtaManager.copyDownload(OtaManager.dlState)') &&
  managerSrc.includes('state.download = OtaManager.copyDownload(OtaManager.dlState)'),
  'currentState/publish 快照携带 download 状态');

const startBody = methodBody(managerSrc, 'static async startDownload(context: common.UIAbilityContext): Promise<void> {');
ok(startBody.includes('cur.phase !== OtaPhase.AVAILABLE && cur.phase !== OtaPhase.MANUAL_REQUIRED'),
  'startDownload 仅允许 Available / ManualRequired（强制更新同样可应用内下载）');
ok(startBody.includes('OtaDownloader.setListener(') && startBody.includes('await OtaDownloader.start(context, cur.candidate)'),
  'startDownload 注册 listener 并调用 OtaDownloader.start');
ok(startBody.includes('OtaDownloader.start(context, cur.candidate)') &&
  !startBody.includes('openOfficialDownload'), 'startDownload 走应用内下载（不以跳浏览器替代）');
const onDlBody = methodBody(managerSrc, 'private static onDownloaderState(s: OtaDownloadState): void {');
ok(onDlBody.includes('OtaManager.applyDownloadState(s)') && !onDlBody.includes('saveHap') &&
  !onDlBody.includes('deliverVerifiedPackage'), 'ready 停住：onDownloaderState 只镜像状态，不自动弹保存');
const pauseBody = methodBody(managerSrc, 'static async pauseDownload(): Promise<void> {');
ok(pauseBody.includes('OtaManager.dlState.phase !== OtaDownloadPhase.DOWNLOADING') && pauseBody.includes('OtaDownloader.pause()'),
  'pauseDownload 仅 downloading → OtaDownloader.pause()');
const resumeBody = methodBody(managerSrc, 'static async resumeDownload(): Promise<void> {');
ok(resumeBody.includes('OtaManager.dlState.phase !== OtaDownloadPhase.PAUSED') && resumeBody.includes('OtaDownloader.resume()'),
  'resumeDownload 仅 paused → OtaDownloader.resume()');
const cancelBodyM = methodBody(managerSrc, 'static async cancelDownload(): Promise<void> {');
ok(cancelBodyM.includes('OtaManager.deliverySeq++') && cancelBodyM.includes('await OtaDownloader.cancel()'),
  'cancelDownload：递增 deliverySeq（迟到结果不覆盖）+ OtaDownloader.cancel()');
ok(cancelBodyM.includes('OtaDownloadPhase.AWAITING_USER_CONFIRM') && cancelBodyM.includes('OtaDownloadPhase.DELIVERING') &&
  cancelBodyM.includes('new OtaDownloadState()'), '等待确认/交付中取消：只回到 idle（用户目录已保存文件保留）');
const retryBodyM = methodBody(managerSrc, 'static async retryDownload(context: common.UIAbilityContext): Promise<void> {');
ok(retryBodyM.includes("OtaManager.dlState.errorCode === OtaErrorCode.SAVE") &&
  retryBodyM.includes('await OtaManager.deliverVerifiedPackage(OtaManager.dlState)'),
  'retryDownload：save 错误重试保存（不重新下载）');
ok(retryBodyM.indexOf('OtaDownloader.retry()') > retryBodyM.indexOf('deliverVerifiedPackage'),
  'retryDownload：非 save 错误走 OtaDownloader.retry()（续传/重下）');
const saveBody = methodBody(managerSrc, 'static async savePackage(context: common.UIAbilityContext): Promise<void> {');
ok(saveBody.includes('OtaManager.dlState.phase !== OtaDownloadPhase.READY') &&
  saveBody.includes('await OtaManager.deliverVerifiedPackage(OtaManager.dlState)'),
  'savePackage 仅 ready → deliverVerifiedPackage（用户点保存按钮触发 picker）');
const deliverBody = methodBody(managerSrc, 'private static async deliverVerifiedPackage(s: OtaDownloadState): Promise<void> {');
ok(deliverBody.includes('delivering.phase = OtaDownloadPhase.DELIVERING') && deliverBody.includes('OtaManager.applyDownloadState(delivering)'),
  'deliver：ready → delivering（先发布状态）');
ok(deliverBody.includes("'Jmail-' + s.version + '-harmony-signed.hap'"), 'deliver：建议文件名 Jmail-<version>-harmony-signed.hap');
ok(deliverBody.includes('const res = await OtaDelivery.saveHap(ctx, s.filePath, suggested)'),
  'deliver：调用 OtaDelivery.saveHap(context, filePath, suggestedName)');
ok(deliverBody.includes('if (!res.ok)') && deliverBody.includes('OtaManager.failDelivery(delivering, msg)'),
  'deliver：saveHap ok=false → failDelivery（具体原因）');
ok(deliverBody.includes('awaiting.phase = OtaDownloadPhase.AWAITING_USER_CONFIRM') &&
  deliverBody.includes("awaiting.savedUri = typeof res.uri === 'string' ? res.uri : ''"),
  'deliver：保存成功 → awaiting_user_confirm（savedUri=res.uri）');
ok(deliverBody.indexOf('OtaDelivery.saveHap') < deliverBody.indexOf('OtaDownloadPhase.AWAITING_USER_CONFIRM') &&
  deliverBody.indexOf('OtaDownloadPhase.AWAITING_USER_CONFIRM') < deliverBody.indexOf('OtaDelivery.openHap'),
  'deliver 顺序：saveHap → awaiting_user_confirm → best-effort openHap');
ok(deliverBody.includes('opened = await OtaDelivery.openHap(ctx, awaiting.savedUri)') &&
  deliverBody.includes('after.openAttempted = true') && deliverBody.includes('after.openLaunched = opened === true'),
  'deliver：awaiting 后 best-effort openHap，记录 openAttempted/openLaunched');
ok(deliverBody.includes('seq !== OtaManager.deliverySeq'), 'deliver：迟到 save/open 结果按 deliverySeq 丢弃');
const failBody = methodBody(managerSrc, 'private static failDelivery(s: OtaDownloadState, detail: string): void {');
ok(failBody.includes('err.phase = OtaDownloadPhase.ERROR') && failBody.includes('err.errorCode = OtaErrorCode.SAVE') &&
  failBody.includes('err.errorDetail = detail'), 'failDelivery：phase=error, errorCode=save, errorDetail=原因');
ok(failBody.includes('OtaManager.applyDownloadState(err)') && !failBody.includes('AWAITING_USER_CONFIRM'),
  'failDelivery：保存失败不进入 awaiting_user_confirm');
const openBody = methodBody(managerSrc, 'static async openSavedPackage(context: common.UIAbilityContext): Promise<void> {');
ok(openBody.includes('OtaDelivery.openHap(context, cur.savedUri)') && openBody.includes('next.openLaunched = opened === true'),
  'openSavedPackage：用户点去安装 → best-effort OtaDelivery.openHap');
ok(managerSrc.includes('private static applyDownloadState(s: OtaDownloadState): void {') &&
  managerSrc.includes('emitter.emit(OtaManager.EVENT_DOWNLOAD') && managerSrc.includes('emitter.emit(OtaManager.EVENT_CHANGED'),
  '下载状态变化同时发 EVENT_DOWNLOAD 与 EVENT_CHANGED（Index 既有订阅可重读快照）');

// 4.1 既有检查链 / 语义保持不变
ok(managerSrc.includes('JmailRepository.verifyOtaSignature(data, sig)'), '清单验签（core 内置公钥）保持不变');
ok(managerSrc.indexOf('JmailRepository.verifyOtaSignature') < managerSrc.indexOf('parseManifest(text, channel'),
  '先验签后解析顺序不变');
ok(managerSrc.indexOf('parseManifest(text, channel') < managerSrc.indexOf('selectionOf(top.versionCode'),
  '解析后 selectionOf 选择不变');
ok(managerSrc.includes('for (let attempt = 1; attempt <= 2; attempt++)'), '验签失败整对重取一次不变');
ok(managerSrc.includes("'https://jmail.cn/ota/mobile/manifest.json'") &&
  managerSrc.includes("'https://jmail.cn/ota/mobile/beta/manifest.json'"), 'stable/beta 清单地址不变');
ok(managerSrc.includes("FIRST_CHECK_DELAY_MS: number = 3000") && managerSrc.includes('autoCheckIfDue'),
  '3s 首检 + 四档频率逻辑不变');
ok(managerSrc.includes('rolloutBucket(installId)') && managerSrc.includes('v.versionCode <= currentCode'),
  'rollout 灰度 / versionCode 严格递增不变');
ok(managerSrc.includes('cur.candidate.forced'), 'ignoreCurrent 强制版本不可忽略语义保留');
ok(managerSrc.includes("'https://jmail.cn/download.html'") && managerSrc.includes('openLink('),
  '官网下载兜底入口保留（openLink）');
ok(managerSrc.includes('reservedAppGalleryUpdateStageB') && managerSrc.includes('return false'),
  'updateManager 仍仅预留（返回 false）');
ok(!/^import\s+\{[^}]*updateManager[^}]*\}\s+from\s+'@kit\.AppGalleryKit'/m.test(managerSrc),
  'updateManager 未被 import');
ok(managerSrc.includes('OtaErrorCode.SAVE') && managerSrc.includes('res.uri') && managerSrc.includes('res.message'),
  'OtaDelivery 结果按约定接口读取 ok/uri/message');

// 4.2 OtaDelivery.ets 契约（m3b-delivery 文件；约定签名）
ok(deliverySrc.includes('export class OtaDelivery'), 'OtaDelivery.ets 导出 class OtaDelivery');
ok(/static saveHap\(context: common\.UIAbilityContext, srcPath: string,\s*\n?\s*suggestedName: string\): Promise<OtaDeliveryResult>/.test(deliverySrc),
  'OtaDelivery.saveHap(context, srcPath, suggestedName) 兼容约定');
ok(/static openHap\(context: common\.UIAbilityContext, uri: string\): Promise<boolean>/.test(deliverySrc),
  'OtaDelivery.openHap(context, uri): Promise<boolean> 兼容约定');
ok(/interface OtaDeliveryResult \{[\s\S]*?ok: boolean;[\s\S]*?uri\?: string;[\s\S]*?message\?: string;/.test(deliverySrc),
  'OtaDeliveryResult 形状 = { ok, uri?, message? }');

// 4.3 UI 接线（B 的文件，只做弱断言确保 M3b 状态被使用）
ok(promptSrc.includes('OtaDownloadPhase') || promptSrc.includes('startDownload'),
  'OtaUpdatePrompt 已接线下载/状态（B 实现）');
ok(paneSrc.includes('OtaDownloadPhase') || paneSrc.includes('startDownload') || paneSrc.includes('savePackage'),
  'OtaUpdatePane 已接线下载/状态（B 实现）');
ok(promptSrc.includes('.hitTestBehavior(HitTestMode.Default)'), '提示层 hitTest 修复保持（阶段 A 回归）');
ok(!promptSrc.includes('hitTestBehavior(HitTestMode.Block)'), '提示层不使用 HitTestMode.Block');

// 4.4 OtaPrefs 未被改动语义（下载不新增偏好键，避免与并行 B 冲突）
ok(prefsSrc.includes("KEY_AUTO_MODE: string = 'ota_auto_check_mode'") &&
  prefsSrc.includes("KEY_BETA_CHANNEL: string = 'ota_beta_channel'") &&
  prefsSrc.includes('KEY_IGNORED_VERSION_CODE'), 'OtaPrefs 既有键保持（四档/Beta/忽略语义不变）');

console.log(`\nOTA-M3B-DOWNLOAD-TEST-RESULT=${fail === 0 ? 'PASS' : 'FAIL'} pass=${pass} fail=${fail}`);
process.exit(fail === 0 ? 0 : 1);
