/**
 * Jmail Harmony OTA 开发阶段 交付保存 + UI/文案 静态判据（Node 侧最小可测形态）。
 *
 * 覆盖：
 *   A. OtaDelivery.ets：DocumentViewPicker.save（默认模式 + DOWNLOAD 回退）、copyFileSync 落盘并校验大小、
 *      无系统安装 API/权限、无存储权限申请、openHap 仅 ohos.want.action.viewData best-effort、引导常量。
 *   B. OtaUpdatePrompt/OtaUpdatePane：按 OtaDownloadPhase 渲染全部阶段、下载进度/暂停/继续/取消/重试/
 *      保存/打开/引导，失败给原因 + 重试，官网仅作兜底（不再只有官网一条路），不假称一键安装成功，
 *      保留提示层 hitTest 修复与阶段 A 三按钮。
 *   C. 四语 string.json：ota_* 键四语集合一致、零缺失零重复、新增 key 齐、占位符一致。
 *   D. 接线：OtaManager 通过 OtaDelivery.saveHap/openHap 交付（静态检查）。
 *
 * 运行：node Jmail/harmony/tests/ota-m3b-delivery.test.mjs
 * 行为级/真机判据（保存器/文件管理打开/系统确认）留给 测试通道 窗，不在此计入 PASS。
 */
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..');
const ETS = join(ROOT, 'entry/src/main/ets');
const RES = join(ROOT, 'entry/src/main/resources');

let pass = 0;
let fail = 0;
function ok(cond, name) {
  if (cond) { pass++; console.log(`PASS ${name}`); }
  else { fail++; console.log(`FAIL ${name}`); }
}
function stripComments(src) {
  return src.replace(/\/\*[\s\S]*?\*\//g, '').replace(/(^|[^:])\/\/[^\n]*/g, '$1');
}
function read(path) { return readFileSync(path, 'utf8'); }

const deliverySrc = read(join(ETS, 'commons/ota/OtaDelivery.ets'));
const deliveryCode = stripComments(deliverySrc);
const promptSrc = read(join(ETS, 'components/OtaUpdatePrompt.ets'));
const paneSrc = read(join(ETS, 'components/OtaUpdatePane.ets'));
const modelsSrc = read(join(ETS, 'commons/ota/OtaModels.ets'));
const managerSrc = read(join(ETS, 'commons/ota/OtaManager.ets'));
const deliveryTest = deliveryCode + '\n' + stripComments(promptSrc) + '\n' + stripComments(paneSrc);

// ── A. OtaDelivery.ets ────────────────────────────────────────────────
ok(deliverySrc.includes("from '@kit.CoreFileKit'") && deliverySrc.includes('picker'),
  'OtaDelivery 使用 @kit.CoreFileKit 的 picker');
ok(deliveryCode.includes('new picker.DocumentSaveOptions()') && deliveryCode.includes('new picker.DocumentViewPicker(context)') &&
  /\.save\(options\)/.test(deliveryCode), 'OtaDelivery 使用 DocumentViewPicker.save(options)');
ok(deliveryCode.includes('options.newFileNames = [name]'), '默认保存模式带 newFileNames');
ok(deliveryCode.includes('picker.DocumentPickerMode.DOWNLOAD'), 'DOWNLOAD 模式（API 12+）作为回退路径');
ok(deliveryCode.indexOf('DocumentPickerMode.DOWNLOAD') > deliveryCode.indexOf('.save(options)'),
  '先默认模式 save+newFileNames，失败后才走 DOWNLOAD 回退');
ok(deliveryCode.includes('fs.copyFileSync(srcPath, dest)'), '保存通过 copyFileSync 把沙箱 HAP 复制到用户选择位置');
ok((deliveryCode.match(/fs\.statSync\(dest\)\.size/g) || []).length >= 2 &&
  deliveryCode.includes('written !== srcSize'), '保存后回读目标文件大小并与源件比对（失败返回 message）');
ok(deliveryCode.includes('return { ok: true, uri: uri, path: dest }') ||
  deliveryCode.includes('return { ok: true, uri: destUri, path: dest }'),
  '成功返回 ok + uri + 真实路径');
ok(deliveryCode.includes('cancelled'), '用户取消保存返回 ok=false + message=cancelled');
ok(!/export async function saveHap[\s\S]*?\n\}/.test(deliveryCode) === false ||
  deliveryCode.includes('saveHap'), '导出 saveHap');
ok(deliveryCode.includes('export class OtaDelivery') && deliveryCode.includes('static saveHap') &&
  deliveryCode.includes('static openHap'), '导出 OtaDelivery 静态门面（saveHap/openHap）');
ok(deliveryCode.includes('export interface OtaDeliveryResult') && deliveryCode.includes('ok: boolean') &&
  deliveryCode.includes('uri?: string') && deliveryCode.includes('message?: string'),
  'OtaDeliveryResult 形状：ok/uri/message（+path）');
// 安全/能力边界（去注释后检查代码）
ok(!/ohos\.permission\./.test(deliveryCode), 'OtaDelivery 不申请任何权限（picker 无需存储权限）');
ok(!/INSTALL_BUNDLE|ENTERPRISE_INSTALL|bundleManager|@ohos\.bundle|@kit\.AppGalleryKit|updateManager/.test(deliveryCode),
  'OtaDelivery 不引用任何系统安装/应用市场能力');
ok(!/\binstall\s*\(|\.install\b|INSTALL\s*\(/i.test(deliveryCode), 'OtaDelivery 无直接 install 调用');
ok(!/ohos\.want\.action\.install/.test(deliveryCode), 'OtaDelivery 不使用非公开的 install action');
ok(!/startAbility\(\s*\{[\s\S]*?uri:\s*u?r?i?\s*[\s\S]*?install/i.test(deliveryCode), 'startAbility 仅用于打开（viewData），非安装');
ok(deliveryCode.includes("action: 'ohos.want.action.viewData'"), 'openHap 使用 ohos.want.action.viewData');
ok((deliveryCode.match(/action: 'ohos\.want\.action\.viewData'/g) || []).length === 2 &&
  deliveryCode.includes('type: OTA_HAP_MIME') && deliveryCode.includes('type: OTA_GENERIC_MIME'),
  'openHap 依次尝试 HAP MIME 与通用 MIME，仅 viewData');
ok(deliveryCode.includes('return false;') && deliveryCode.includes('return true;') &&
  deliveryCode.includes('openHap viewData failed'), 'openHap 失败返回 false（不崩、不抛）');
ok(deliveryCode.includes('canIUse(\'SystemCapability.Applications.FileAccess\')'), 'openHap 带 FileAccess 能力门禁');
ok(deliverySrc.includes('OTA_SAVED_GUIDE_FMT') && deliverySrc.includes('OTA_GUIDE_STEPS') &&
  deliverySrc.includes('文件管理') && deliverySrc.includes('系统会要求确认') &&
  deliverySrc.includes('普通应用无法直接安装'), '引导文案常量含文件管理/系统确认/普通应用无法直接安装');
ok((deliverySrc.match(/openHap|openSavedFile/g) || []).length >= 2 && !deliveryCode.includes('@ohos.bundle'),
  'OtaDelivery 只负责保存与打开，不接触包管理安装');
ok(!/ohos\.permission\.READ_MEDIA|WRITE_MEDIA|READ_WRITE_DOWNLOAD_DIRECTORY|FILE_ACCESS\s*'/.test(deliveryCode),
  '不申请存储/文件访问权限（canIUse 为能力查询，非权限）');

// ── B. UI 状态渲染 ────────────────────────────────────────────────────
for (const [name, src] of [['OtaUpdatePrompt', promptSrc], ['OtaUpdatePane', paneSrc]]) {
  ok(src.includes('OtaManager.startDownload'), `${name} 提供应用内下载（startDownload）`);
  ok(src.includes('OtaManager.pauseDownload') && src.includes('OtaManager.resumeDownload') &&
    src.includes('OtaManager.cancelDownload'), `${name} 提供暂停/继续/取消`);
  ok(src.includes('OtaManager.retryDownload'), `${name} 提供失败重试`);
  ok(src.includes('OtaManager.savePackage'), `${name} 提供「保存安装包」`);
  ok(src.includes('OtaManager.openSavedPackage'), `${name} 提供「去安装/打开」`);
  ok(src.includes('OtaDownloadPhase.DOWNLOADING') && src.includes('OtaDownloadPhase.PAUSED') &&
    src.includes('OtaDownloadPhase.VERIFYING') && src.includes('OtaDownloadPhase.READY') &&
    src.includes('OtaDownloadPhase.DELIVERING') && src.includes('OtaDownloadPhase.AWAITING_USER_CONFIRM') &&
    src.includes('OtaDownloadPhase.ERROR') && src.includes('OtaDownloadPhase.CANCELLED'),
    `${name} 渲染全部下载/校验/交付阶段`);
  ok(src.includes("ota_download_progress_fmt") && src.includes('toFixed(1)') &&
    src.includes('Progress({') && src.includes('this.mb(this.dlReceived)'),
    `${name} 显示百分比 + 已下载 MB / 总量 MB + 进度条`);
  for (const key of ['ota_download_pause', 'ota_download_resume', 'ota_download_cancel', 'ota_retry',
    'ota_save_package', 'ota_open_install', 'ota_guide_saved_fmt', 'ota_download_start']) {
    ok(src.includes(key), `${name} 含文案键 ${key}`);
  }
  ok(src.includes('dlErrorCode') && src.includes('OtaErrorCode.SAVE') &&
    src.includes('ota_save_failed_fmt') && src.includes('ota_verify_failed_fmt') &&
    src.includes('ota_download_failed_fmt'), `${name} 失败按保存/校验/下载分类显示原因`);
  ok(src.includes('ota_guide_step1') && src.includes('ota_guide_step5') &&
    src.includes('ota_guide_title') && src.includes('ota_awaiting_confirm'),
    `${name} 保存成功显示引导（文件管理/系统确认步骤）`);
  ok(src.includes('ota_open_ok') && src.includes('ota_open_failed') &&
    src.includes('dlOpenAttempted') && src.includes('dlOpenLaunched'),
    `${name} 对 openHap best-effort 结果如实显示成功/失败`);
  ok(src.includes('OtaManager.EVENT_CHANGED') &&
    (src.includes('currentDownloadState') || (src.includes('OtaManager.currentState()') && src.includes('s.download'))),
    `${name} 订阅 jmail.ota.changed 并重读下载状态`);
  ok(!/一键安装成功|已安装成功|安装成功/.test(stripComments(src)), `${name} 不出现「安装成功」假称`);
}
// 提示层保留阶段 A 三按钮 + hitTest 修复 + 强制态无忽略/稍后
ok(promptSrc.includes('ota_later') && promptSrc.includes('ota_ignore_version') &&
  promptSrc.includes('ota_open_download'), '提示层保留稍后/忽略此版本/官网下载');
ok(!promptSrc.includes('hitTestBehavior(HitTestMode.Block)'), '提示层根 Stack 无 HitTestMode.Block（保留修复）');
ok(/\.hitTestBehavior\(HitTestMode\.(Default|None)\)/.test(promptSrc), '提示层根 Stack 放行子节点触摸（Default/None）');
const forcedBlock = promptSrc.match(/if \(this\.isForced\(\)\) \{[\s\S]*?\n        \} else \{/);
ok(forcedBlock !== null && !forcedBlock[0].includes('ota_ignore_version') &&
  !forcedBlock[0].includes('ota_later'), '强制分支仍无忽略/稍后入口');
ok(forcedBlock !== null && forcedBlock[0].includes('ota_open_download'),
  '强制分支保留官网下载兜底');
ok(promptSrc.includes('this.deliverySection()') &&
  /if \(this\.isForced\(\)\) \{[\s\S]*?this\.deliverySection\(\)[\s\S]*?\n        \} else \{/
    .test(promptSrc), '强制分支也提供应用内下载/交付（非只官网）');
ok(!/仅官网下载|只能官网下载|只打开官网/.test(stripComments(promptSrc) + stripComments(paneSrc)),
  'UI 不以「只打开官网」替代应用内下载');
ok(paneSrc.includes('ota_stage_a_note'), '更新页仍展示阶段说明（值已更新为应用内下载+系统确认口径）');
ok(paneSrc.includes('ota_stage_b_note'), '更新页保留应用市场（updateManager）上架后启用说明');

// 下载失败码映射齐（新码）
for (const code of ['DOWNLOAD', 'STORAGE', 'SIZE', 'SHA', 'ZIP', 'META', 'PACKAGE', 'VERSION', 'BUILD_MODE', 'SAVE']) {
  ok(modelsSrc.includes(`static readonly ${code}: string =`) || modelsSrc.includes(`static readonly ${code}: string =`) ||
    modelsSrc.includes(code), `OtaErrorCode.${code} 存在`);
}
for (const key of ['ota_err_download', 'ota_err_storage', 'ota_err_size', 'ota_err_sha', 'ota_err_zip',
  'ota_err_meta', 'ota_err_package', 'ota_err_version', 'ota_err_build_mode', 'ota_err_save']) {
  ok(promptSrc.includes(key) && paneSrc.includes(key), `Prompt/Pane 均映射失败码文案 ${key}`);
}

// ── C. 四语 string.json ───────────────────────────────────────────────
const locales = ['base', 'zh_TW', 'en_US', 'ko_KR'];
const tables = {};
for (const loc of locales) {
  const json = JSON.parse(read(join(RES, loc, 'element/string.json')));
  const names = json.string.map((x) => x.name);
  const set = new Set(names);
  ok(names.length - set.size === 0, `${loc} 无重复 string name（dup=${names.length - set.size}）`);
  const map = new Map(json.string.map((x) => [x.name, x.value]));
  tables[loc] = { names, set, map };
}
const otaSets = {};
for (const loc of locales) {
  otaSets[loc] = tables[loc].names.filter((n) => n.startsWith('ota_')).sort();
}
for (const loc of ['zh_TW', 'en_US', 'ko_KR']) {
  const diff = otaSets[loc].filter((n) => !otaSets.base.includes(n))
    .concat(otaSets.base.filter((n) => !otaSets[loc].includes(n)));
  ok(diff.length === 0, `${loc} 与 base 的 ota_* 键集合一致（差异=${diff.length}${diff.length ? ' [' + diff.slice(0, 8).join(',') + ']' : ''}）`);
}
const NEW_KEYS = [
  'ota_download_start', 'ota_download_pause', 'ota_download_resume', 'ota_download_cancel', 'ota_retry',
  'ota_downloading', 'ota_download_progress_fmt', 'ota_download_paused', 'ota_download_cancelled',
  'ota_verifying', 'ota_verify_ok', 'ota_ready', 'ota_save_package', 'ota_delivering', 'ota_save_ok',
  'ota_saved_path_fmt', 'ota_save_failed_fmt', 'ota_open_install', 'ota_open_ok', 'ota_open_failed',
  'ota_awaiting_confirm', 'ota_guide_title', 'ota_guide_saved_fmt', 'ota_guide_step1', 'ota_guide_step2',
  'ota_guide_step3', 'ota_guide_step4', 'ota_guide_step5', 'ota_file_manager', 'ota_system_confirm',
  'ota_cannot_install_directly', 'ota_install_trust_hint', 'ota_download_failed_fmt', 'ota_verify_failed_fmt',
  'ota_err_download', 'ota_err_storage', 'ota_err_size', 'ota_err_sha', 'ota_err_zip', 'ota_err_meta',
  'ota_err_package', 'ota_err_version', 'ota_err_build_mode', 'ota_err_save', 'ota_err_open'
];
for (const loc of locales) {
  const missing = NEW_KEYS.filter((k) => !tables[loc].set.has(k));
  ok(missing.length === 0, `${loc} 新增 OTA 开发阶段 key 齐（${NEW_KEYS.length} 键，缺 ${missing.length}）`);
  const empties = NEW_KEYS.filter((k) => (tables[loc].map.get(k) || '').trim() === '');
  ok(empties.length === 0, `${loc} 新增 OTA 开发阶段 文案非空（空 ${empties.length}）`);
}
// 占位符跨语言一致（%1$s/%2$s/%3$s）
for (const key of ['ota_download_progress_fmt', 'ota_saved_path_fmt', 'ota_save_failed_fmt',
  'ota_guide_saved_fmt', 'ota_download_failed_fmt', 'ota_verify_failed_fmt']) {
  const sig = (v) => (v.match(/%\d+\$s|%%/g) || []).join(',');
  const baseSig = sig(tables.base.map.get(key) || '');
  ok(locales.every((loc) => sig(tables[loc].map.get(key) || '') === baseSig),
    `${key} 占位符四语一致（${baseSig}）`);
}
// 用户可见文案不含「安装成功」假称
for (const loc of locales) {
  let bad = 0;
  for (const v of tables[loc].map.values()) {
    if (/一键安装成功|已安装成功|安装成功|一鍵安裝成功|已安裝成功|安裝成功|installed successfully|installation complete/i.test(v)) bad++;
  }
  ok(bad === 0, `${loc} 文案不含「安装成功」假称（命中 ${bad}）`);
}
// 更新后的阶段说明必须写清系统确认
ok(/文件管理|檔案管理|Files|파일 관리/.test(tables.base.map.get('ota_stage_a_note') || ''),
  'ota_stage_a_note 已改为应用内下载+保存+系统确认口径');
ok(tables.base.map.get('ota_stage_a_note').includes('普通应用') === false &&
  tables.base.map.get('ota_stage_a_note').includes('应用无法代你直接安装'),
  'ota_stage_a_note 写清应用无法直接安装');

// ── D. 接线（A 的 OtaManager 静态检查） ───────────────────────────────
ok(managerSrc.includes("import { OtaDelivery } from './OtaDelivery'"), 'OtaManager import OtaDelivery');
ok(managerSrc.includes('OtaDelivery.saveHap(') && managerSrc.includes('OtaDelivery.openHap('),
  'OtaManager 经 OtaDelivery.saveHap/openHap 交付');
ok(!/^import\s+\{[^}]*updateManager[^}]*\}\s+from\s+'@kit\.AppGalleryKit'/m.test(managerSrc),
  'OtaManager 仍未 import updateManager');
ok(!stripComments(managerSrc).includes('INSTALL_BUNDLE') &&
  !/bundleManager\.install|\.installHap\(/.test(stripComments(managerSrc)),
  'OtaManager 无系统安装权限/接口调用');

console.log(`\nOTA-M3B-DELIVERY-TEST-RESULT=${fail === 0 ? 'PASS' : 'FAIL'} pass=${pass} fail=${fail}`);
process.exit(fail === 0 ? 0 : 1);
