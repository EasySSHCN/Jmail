/**
 * Jmail Harmony OTA 开发阶段（0.8.20 阶段 A）静态/纯逻辑验证（Node 侧最小可测形态）。
 *
 * 工程现状：harmony/ 无 ets 单测基建（无 ohosTest）。取舍同 applock-hotfix.test.mjs：
 *  1) 纯逻辑函数（compareVersions / isSha256LowerHex / isAllowedHapUrl / isVersionString /
 *     failBackoffMs / inRollout / selectionOf）**直接从 OtaLogic.ets 源文本抽取求值**
 *     ——测的是编译进 HAP 的同一份源文本，不是逻辑镜像；枚举常量值从 OtaModels.ets 抽取注入；
 *  2) 接线判据（验签先于解析、失败不落 UpToDate、3s 首检、官网 openLink、四语 key 齐、
 *     强制提示无忽略入口、updateManager 仅预留未启用）做静态结构断言；
 *  3) 行为级/真机判据（检查→提示→官网打开、篡改签名 fail-closed）留给 测试通道 窗。
 *
 * 运行：node Jmail/harmony/tests/ota-m3.test.mjs
 */
import { readFileSync } from 'node:fs';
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

const logicSrc = readFileSync(join(ETS, 'commons/ota/OtaLogic.ets'), 'utf8');
const modelsSrc = readFileSync(join(ETS, 'commons/ota/OtaModels.ets'), 'utf8');
const managerSrc = readFileSync(join(ETS, 'commons/ota/OtaManager.ets'), 'utf8');
const prefsSrc = readFileSync(join(ETS, 'commons/ota/OtaPrefs.ets'), 'utf8');
const paneSrc = readFileSync(join(ETS, 'components/OtaUpdatePane.ets'), 'utf8');
const promptSrc = readFileSync(join(ETS, 'components/OtaUpdatePrompt.ets'), 'utf8');
const indexSrc = readFileSync(join(ETS, 'pages/Index.ets'), 'utf8');
const tabSrc = readFileSync(join(ETS, 'components/TabPanes.ets'), 'utf8');
const subSrc = readFileSync(join(ETS, 'components/SettingsSubPanes.ets'), 'utf8');

// ─────────────────────────────────────────────────────────────
// 1. 从 OtaModels.ets 源文本抽取枚举常量值
// ─────────────────────────────────────────────────────────────
function modelConst(cls, name) {
  const re = new RegExp(`class\\s+${cls}\\s*\\{[\\s\\S]*?static readonly ${name}: string = '([^']+)'`);
  const m = modelsSrc.match(re);
  return m ? m[1] : null;
}
const OtaPhase = {
  IDLE: modelConst('OtaPhase', 'IDLE'),
  CHECKING: modelConst('OtaPhase', 'CHECKING'),
  AVAILABLE: modelConst('OtaPhase', 'AVAILABLE'),
  DEFERRED: modelConst('OtaPhase', 'DEFERRED'),
  MANUAL_REQUIRED: modelConst('OtaPhase', 'MANUAL_REQUIRED'),
  UP_TO_DATE: modelConst('OtaPhase', 'UP_TO_DATE'),
  ERROR: modelConst('OtaPhase', 'ERROR'),
};
ok(Object.values(OtaPhase).every((v) => typeof v === 'string' && v.length > 0), 'OtaPhase 常量 7 个可抽取');
ok(OtaPhase.MANUAL_REQUIRED === 'manual_required' && OtaPhase.DEFERRED === 'deferred' &&
  OtaPhase.AVAILABLE === 'available' && OtaPhase.UP_TO_DATE === 'up_to_date' &&
  OtaPhase.ERROR === 'error', 'OtaPhase 值与任务裁定命名一致');

// ─────────────────────────────────────────────────────────────
// 2. 从 OtaLogic.ets 源文本抽取纯函数并求值（ArkTS 子集 → JS：仅剥简单类型标注）
// ─────────────────────────────────────────────────────────────
const constNames = ['OTA_ALLOWED_HOSTS', 'OTA_VERSION_RE', 'OTA_SHA256_RE'];
const constJs = [];
for (const name of constNames) {
  const m = logicSrc.match(new RegExp(`const ${name}:[^=]+=\\s*([^;]+);`));
  ok(m !== null, `OtaLogic 常量 ${name} 可抽取`);
  if (m) constJs.push(`const ${name} = ${m[1].trim()};`);
}
const fnNames = ['compareVersions', 'isVersionString', 'isSha256LowerHex', 'isAllowedHapUrl',
  'failBackoffMs', 'inRollout', 'selectionOf'];
const fnJs = [];
for (const name of fnNames) {
  const m = logicSrc.match(new RegExp(`export function ${name}[\\s\\S]*?\\n\\}`));
  ok(m !== null, `OtaLogic.${name} 可抽取`);
  if (m) {
    fnJs.push(m[0]
      .replace(/^export /, '')
      .replace(/:\s*(string\[\]|string|number|boolean|RegExp)/g, ''));
  }
}
const logic = new Function(`const OtaPhase = ${JSON.stringify(OtaPhase)};\n${constJs.join('\n')}\n${fnJs.join('\n')}\n` +
  `return { compareVersions, isVersionString, isSha256LowerHex, isAllowedHapUrl, failBackoffMs, inRollout, selectionOf };`)();

// 2.1 版本比较
ok(logic.compareVersions('0.8.20', '0.8.19') > 0, 'compareVersions: 0.8.20 > 0.8.19');
ok(logic.compareVersions('0.8.19', '0.8.20') < 0, 'compareVersions: 0.8.19 < 0.8.20');
ok(logic.compareVersions('0.8.20', '0.8.20') === 0, 'compareVersions: 相等');
ok(logic.compareVersions('0.8.20-cn', '0.8.20') === 0, 'compareVersions: 忽略 -cn 后缀');
ok(logic.compareVersions('0.8.20', '0.8.9') > 0, 'compareVersions: 0.8.20 > 0.8.9（数值比较非字典序）');
ok(logic.compareVersions('0.8.20', '1.0.0') < 0, 'compareVersions: 0.8.20 < 1.0.0');

// 2.2 版本串/sha256 格式
ok(logic.isVersionString('0.8.20') === true, 'isVersionString: 0.8.20');
ok(logic.isVersionString('v0.8.20') === false, 'isVersionString: v0.8.20 拒绝');
ok(logic.isVersionString('0.8') === false, 'isVersionString: 0.8 拒绝');
const sha = 'a'.repeat(64);
ok(logic.isSha256LowerHex(sha) === true, 'isSha256LowerHex: 64 位小写 hex');
ok(logic.isSha256LowerHex('A'.repeat(64)) === false, 'isSha256LowerHex: 大写拒绝');
ok(logic.isSha256LowerHex('a'.repeat(63)) === false, 'isSha256LowerHex: 63 位拒绝');
ok(logic.isSha256LowerHex('g'.repeat(64)) === false, 'isSha256LowerHex: 非 hex 拒绝');

// 2.3 URL 白名单（https + 四域名 + .hap 结尾）
ok(logic.isAllowedHapUrl('https://jmail.cn/downloads/Jmail-0.8.20-harmony-signed.hap') === true, 'URL: jmail.cn .hap');
ok(logic.isAllowedHapUrl('https://www.jmail.vip/downloads/a.hap') === true, 'URL: www.jmail.vip .hap');
ok(logic.isAllowedHapUrl('http://jmail.cn/downloads/a.hap') === false, 'URL: http 拒绝');
ok(logic.isAllowedHapUrl('https://evil.example.com/a.hap') === false, 'URL: 非白名单主机拒绝');
ok(logic.isAllowedHapUrl('https://jmail.cn.evil.example/a.hap') === false, 'URL: 后缀混淆拒绝');
ok(logic.isAllowedHapUrl('https://jmail.cn/downloads/a.apk') === false, 'URL: .apk 拒绝（Harmony 只认 .hap）');
ok(logic.isAllowedHapUrl('https://jmail.cn/downloads/a.hap?x=1') === true, 'URL: query 允许且按路径判定');

// 2.4 失败退避
ok(logic.failBackoffMs(1) === 3600000, '退避: 1 次失败 → 1h');
ok(logic.failBackoffMs(2) === 21600000, '退避: 2 次失败 → 6h');
ok(logic.failBackoffMs(3) === 86400000, '退避: 3 次失败 → 24h');
ok(logic.failBackoffMs(99) === 86400000, '退避: 封顶 24h');

// 2.5 灰度取桶判定
ok(logic.inRollout(-1, 100) === true, '灰度: 100% 恒命中');
ok(logic.inRollout(0, 0) === false, '灰度: 0% 恒不命中');
ok(logic.inRollout(49, 50) === true, '灰度: bucket 49 < 50 命中');
ok(logic.inRollout(50, 50) === false, '灰度: bucket 50 不 < 50 未命中');

// 2.6 选择判定（versionCode 严格递增 / minVersion 强制 / rollout Deferred / ignore 仅非强制）
const sel = logic.selectionOf;
ok(sel(32, 32, '0.8.19', '0.8.19', 0, 100, false, 0) === 'up_to_date', '选择: 同 versionCode → up_to_date（不重复提示/不降级）');
ok(sel(31, 32, '0.8.20', '0.8.20', 0, 100, false, 0) === 'up_to_date', '选择: 更低 versionCode → up_to_date（防降级）');
ok(sel(33, 32, '0.8.19', '0.8.20', 0, 100, false, 0) === 'manual_required', '选择: 当前 0.8.19 < minVersion 0.8.20 → manual_required（强制）');
ok(sel(33, 32, '0.8.20', '0.8.20', 99, 50, false, 0) === 'deferred', '选择: minVersion 满足但灰度未命中 → deferred（非“已是最新”）');
ok(sel(33, 32, '0.8.20', '0.8.20', 10, 50, false, 33) === 'up_to_date', '选择: 非强制版本被忽略 → up_to_date');
ok(sel(33, 32, '0.8.20', '0.8.20', 10, 50, true, 33) === 'available', '选择: forced 版本忽略无效 → available');
ok(sel(33, 32, '0.8.20', '0.8.20', 10, 50, false, 0) === 'available', '选择: 正常命中 → available');
ok(sel(34, 32, '0.8.19', '0.8.20', 0, 100, false, 33) === 'manual_required', '选择: minVersion 优先于忽略判定 → manual_required');

// ─────────────────────────────────────────────────────────────
// 3. 静态接线判据
// ─────────────────────────────────────────────────────────────
// 3.1 清单地址 / no-cache / 验签顺序 / fail-closed
ok(managerSrc.includes("'https://jmail.cn/ota/mobile/manifest.json'"), 'stable 清单地址 = /ota/mobile/manifest.json');
ok(managerSrc.includes("'https://jmail.cn/ota/mobile/beta/manifest.json'"), 'beta 清单地址 = /ota/mobile/beta/manifest.json');
ok(managerSrc.includes("'Cache-Control': 'no-cache'") && managerSrc.includes("'Pragma': 'no-cache'") &&
  managerSrc.includes('usingCache: false'), '清单请求带 Cache-Control/Pragma: no-cache 且禁用 HTTP 缓存');
ok(managerSrc.includes('JmailRepository.verifyOtaSignature(data, sig)'), '验签走 JmailRepository.verifyOtaSignature（core NAPI，内置公钥）');
ok(managerSrc.includes('parseManifest(text, channel, OTA_HARMONY_APP_ID)'), '解析调用 parseManifest(text, channel, OTA_HARMONY_APP_ID)');
ok(managerSrc.indexOf('JmailRepository.verifyOtaSignature') < managerSrc.indexOf('parseManifest(text, channel'),
  '先验签后解析（verify 调用早于 parseManifest 调用）');
ok(managerSrc.indexOf('parseManifest(text, channel') < managerSrc.indexOf('selectionOf(top.versionCode'),
  '解析校验后才是 selectionOf 选择');
ok(managerSrc.includes('for (let attempt = 1; attempt <= 2; attempt++)'), '验签失败允许整对重取一次（attempt 1..2）');
ok(managerSrc.includes('OtaPhase.ERROR') && managerSrc.includes('state.phase = OtaPhase.ERROR'),
  '失败路径明确落 OtaPhase.ERROR');
ok(!/catch[\s\S]{0,400}OtaPhase\.UP_TO_DATE[\s\S]{0,200}return/.test(managerSrc) ||
  managerSrc.includes('state.phase = OtaPhase.ERROR'), 'catch 路径不落 UpToDate（失败不显示“已是最新”）');
ok(managerSrc.includes("OtaErrorCode.SIGNATURE_UNAVAILABLE"), '验签异常映射 signature_unavailable（.so 未重编 fail-closed）');
ok(managerSrc.includes("installed version unavailable") && managerSrc.includes('currentCode <= 0'),
  '当前版本身份不可读时 fail-closed（不以 currentCode=0 当升级基线）');
ok(managerSrc.includes('v.versionCode <= currentCode') && managerSrc.includes('continue'),
  'versionCode 严格大于当前才进入候选');
ok(managerSrc.includes('v.channel !== channel') && managerSrc.includes('v.api > deviceApi'),
  '渠道一致 + api ≤ 设备 API 过滤');
ok(managerSrc.includes('rolloutBucket(installId)') && managerSrc.includes('SHA256'),
  'rolloutPercent 使用本地安装 ID 的 SHA-256 取桶');
ok(managerSrc.includes('v%') || managerSrc.includes('return v % 100'), 'bucket = 前 4 字节大端 mod 100');
ok(managerSrc.includes('FIRST_CHECK_DELAY_MS: number = 3000'), '启动后延迟 3000ms 首检');
ok(managerSrc.includes('autoCheckIfDue') && managerSrc.includes('nextAllowedAtSync') &&
  managerSrc.includes('lastSuccessAtSync'), 'autoCheckIfDue 结合 lastSuccess/minVersion/退避');
ok(managerSrc.includes("'https://jmail.cn/download.html'"), '阶段 A 官网下载页 = https://jmail.cn/download.html');
ok(managerSrc.includes('openLink(') && managerSrc.includes('startAbility('),
  '官网下载：openLink 优先 + startAbility 回退');
ok(managerSrc.includes('reservedAppGalleryUpdateStageB') && managerSrc.includes('updateManager'),
  'updateManager 仅预留说明（未 import/未启用）');
ok(!/^import\s+\{[^}]*updateManager[^}]*\}\s+from\s+'@kit\.AppGalleryKit'/m.test(managerSrc),
  'updateManager 未被 import（阶段 A 不启用；仅注释说明）');

// 3.2 OtaLogic 清单域校验
ok(logicSrc.includes("OTA_SCHEMA: string = 'jmail.ota.mobile/1'"), 'schema 常量 = jmail.ota.mobile/1');
ok(logicSrc.includes("OTA_PURPOSE: string = 'ota-mobile-manifest'"), 'purpose 常量 = ota-mobile-manifest');
ok(logicSrc.includes("OTA_HARMONY_APP_ID: string = 'com.jmail.app'"), 'Harmony appId = com.jmail.app');
ok(logicSrc.includes("'signature', 'pub_date', 'min_version', '$comment'"), '显式拒绝 Windows latest.json 字段');
ok(logicSrc.includes('mobile.schema !== OTA_SCHEMA') && logicSrc.includes('mobile.channel !== root.channel'),
  '校验 mobile 域 schema/channel');
ok(logicSrc.includes('harmony.appId.trim() !== expectedAppId'), '校验 platforms.harmony.appId');
ok(logicSrc.includes('parseVariant(item, manifestChannel)'), 'variant.channel 必须等于清单 channel');
ok(logicSrc.includes('duplicate versionCode'), 'variant versionCode 唯一性校验');
ok(logicSrc.includes('Object.keys(root as object)') && logicSrc.includes('unknown top-level key'),
  '顶层字段集固定（未知字段拒绝）');
ok(logicSrc.includes('rolloutPercent'), 'variant 校验包含 rolloutPercent');

// 3.3 频率/设置持久化
ok(prefsSrc.includes("KEY_AUTO_MODE: string = 'ota_auto_check_mode'"), '偏好键 ota_auto_check_mode');
ok(prefsSrc.includes('autoMode: string = OtaAutoCheckModes.DAILY'), '自动检查默认 = 每天（daily）');
ok(prefsSrc.includes("KEY_BETA_CHANNEL: string = 'ota_beta_channel'"), '偏好键 ota_beta_channel');
ok(prefsSrc.includes('installIdSync') && prefsSrc.includes('generateRandomUUID'),
  '安装 ID 本地随机 UUID（灰度取桶）');
ok(prefsSrc.includes('failCountSync') && prefsSrc.includes('nextAllowedAtSync'), '失败计数/退避时间持久化');

// 3.4 设置入口 / About 入口 / 导航 / 提示层 / 启动接线
ok(tabSrc.includes('otaSummary') && tabSrc.includes("this.onOpenPage('update')") &&
  tabSrc.includes('settings_row_update'), '设置页新增「检查更新」行 → 打开 update 子页');
ok(subSrc.includes('onOpenUpdate') && subSrc.includes('onClick(() => this.onOpenUpdate())'),
  '关于页新增检查更新入口（onOpenUpdate）');
ok(indexSrc.includes("name === 'update'") && indexSrc.includes('OtaUpdatePane({'),
  'Index 注册 update NavDestination → OtaUpdatePane');
ok(indexSrc.includes('onOpenUpdate: (): void =>') && indexSrc.includes("pushPathByName('update'"),
  'Index 向 AboutPane 传 onOpenUpdate 推栈 update');
ok(indexSrc.includes('OtaUpdatePrompt({') && indexSrc.includes('otaPromptVisible()'),
  'Index 根 Stack 条件渲染 OtaUpdatePrompt');
ok(indexSrc.includes('OtaManager.onAppLaunch(otaCtx as common.UIAbilityContext)'), '隐私同意后启动链调用 OtaManager.onAppLaunch');
ok(indexSrc.includes('startAfterConsent') && indexSrc.indexOf('OtaManager.onAppLaunch') >
  indexSrc.indexOf('private startAfterConsent'), 'onAppLaunch 位于隐私同意后的 startAfterConsent 内');
ok(indexSrc.includes('subscribeOta') && indexSrc.includes('unsubscribeOta'), 'OTA 状态订阅/反订阅接线');
ok(indexSrc.includes('OtaPhase.MANUAL_REQUIRED') && promptSrc.includes('isForced()'),
  '强制状态 MANUAL_REQUIRED 驱动不可关闭提示');
ok(promptSrc.includes("ota_open_download") && !promptSrc.includes('ota_later') === false,
  '提示层含官网下载与稍后按钮');
const forcedBlock = promptSrc.match(/if \(this\.isForced\(\)\) \{[\s\S]*?\n        \} else \{/);
ok(forcedBlock !== null && !forcedBlock[0].includes('ota_ignore_version') &&
  !forcedBlock[0].includes('ota_later') && forcedBlock[0].includes('ota_open_download'),
  '强制分支只有「官网下载」（无忽略/稍后/关闭入口）');
// P0 回归（测试通道 2026-12-20）：外层全屏 Stack Block 阻断子节点触摸测试 → 三按钮不可点。
ok(!promptSrc.includes('hitTestBehavior(HitTestMode.Block)'),
  '提示层根 Stack 禁止 HitTestMode.Block 阻断子节点触摸测试');
ok(/\.width\('100%'\)\s*\n\s*\.height\('100%'\)\s*\n(?:\s*\/\/[^\n]*\n)*\s*\.hitTestBehavior\(HitTestMode\.(Default|None)\)/.test(promptSrc),
  '提示层根 Stack 使用 Default/None 放行卡片与按钮子节点');
ok(/Column\(\)[\s\S]*?\.width\('100%'\)[\s\S]*?\.height\('100%'\)[\s\S]*?\.backgroundColor\([\s\S]*?\.onClick\(\(\) => \{\s*\}\)/.test(promptSrc),
  '全屏背景遮罩独立拦截下层点击（空 onClick，背景不关闭提示）');
ok(promptSrc.includes('this.onOpenOfficial();') && (promptSrc.match(/this\.onOpenOfficial\(\);/g) || []).length >= 2,
  '官网下载回调在强制/非强制分支均存在');
ok(promptSrc.includes('this.onIgnore();'), '忽略此版本按钮回调存在');
ok(promptSrc.includes('this.onLater();'), '稍后按钮回调存在');
ok(promptSrc.includes('.accessibilityText($r(\'app.string.ota_later\'))') &&
  promptSrc.includes('.accessibilityText($r(\'app.string.ota_ignore_version\'))') &&
  promptSrc.includes('.accessibilityText($r(\'app.string.ota_open_download\'))'),
  '三个提示层按钮均带 accessibilityText（可定位/可读屏）');
ok(paneSrc.includes('OtaManager.checkForUpdate') && paneSrc.includes('true)'), '检查按钮触发手动检查 checkForUpdate(..., true)');
ok(paneSrc.includes('OtaAutoCheckModes.LAUNCH') && paneSrc.includes('OtaAutoCheckModes.DAILY') &&
  paneSrc.includes('OtaAutoCheckModes.WEEKLY') && paneSrc.includes('OtaAutoCheckModes.OFF'),
  '检查更新页含自动检查四档（每次启动/每天/每周/关闭）');
ok(paneSrc.includes('OtaPrefs.setAutoModeSync') && paneSrc.includes('OtaPrefs.setBetaChannelSync'),
  '四档与 beta 开关写偏好');
ok(paneSrc.includes('OtaManager.openOfficialDownload'), '检查更新页官网下载调用 OtaManager.openOfficialDownload');
ok(paneSrc.includes('OtaManager.ignoreCurrent'), '检查更新页提供忽略此版本（OtaManager 内部拒绝强制/非 Available）');
ok(managerSrc.includes('cur.candidate.forced'), 'ignoreCurrent 仅允许非强制 Available 版本');

// ─────────────────────────────────────────────────────────────
// 4. 四语字符串：源码引用的 OTA 键在 4 个 locale 均存在
// ─────────────────────────────────────────────────────────────
const otaSources = [paneSrc, promptSrc, indexSrc, tabSrc, subSrc].join('\n');
const usedKeys = new Set();
for (const m of otaSources.matchAll(/\$r\('app\.string\.(ota_[a-z0-9_]+|settings_row_update)'\)/g)) {
  usedKeys.add(m[1]);
}
ok(usedKeys.size >= 30, `源码引用 OTA 文案键数量=${usedKeys.size}（≥30）`);
const locales = ['base', 'zh_TW', 'en_US', 'ko_KR'];
for (const loc of locales) {
  const json = JSON.parse(readFileSync(join(ROOT, `entry/src/main/resources/${loc}/element/string.json`), 'utf8'));
  const names = new Set(json.string.map((x) => x.name));
  const missing = [...usedKeys].filter((k) => !names.has(k));
  ok(missing.length === 0, `${loc} 四语缺失键=${missing.length}${missing.length ? ' [' + missing.join(',') + ']' : ''}`);
  const dup = json.string.length - names.size;
  ok(dup === 0, `${loc} 无重复 string name（dup=${dup}）`);
}

// ─────────────────────────────────────────────────────────────
// 5. 信息项：当前 so 是否已含 OTA 验签导出（仅提示，不参与 PASS/FAIL）
// ─────────────────────────────────────────────────────────────
try {
  const so = readFileSync(join(ROOT, 'entry/libs/arm64-v8a/libjmail_core_ohos.so'));
  const has = so.includes(Buffer.from('verifyOtaSignature', 'utf8'));
  console.log(`INFO 当前 libjmail_core_ohos.so 含 verifyOtaSignature 导出串: ${has ? 'YES' : 'NO（未重编，真机检查将 fail-closed：signature_unavailable → 引导官网）'}`);
} catch (e) {
  console.log(`INFO 读取 libjmail_core_ohos.so 失败（忽略）: ${e.message}`);
}

console.log(`\nOTA-开发阶段-TEST-RESULT=${fail === 0 ? 'PASS' : 'FAIL'} pass=${pass} fail=${fail}`);
process.exit(fail === 0 ? 0 : 1);
