/**
 * Jmail Harmony 移动端 OTA 纯逻辑（0.8.20 开发阶段 阶段 A）。
 *
 * 与 `Jmail/docs/ota-mobile-manifest.md`（m1 规范）及 Android 开发阶段 `OtaLogic.kt` 同口径：
 *   - 清单域：schema=jmail.ota.mobile/1、purpose=ota-mobile-manifest、mobile{schema,channel}、
 *     顶层 channel ∈ {stable,beta} 且等于请求路径渠道；显式拒绝 Windows latest.json 字段；
 *   - Harmony 平台：platforms.harmony.appId == com.jmail.app；variant 按 versionCode 唯一、严格递增；
 *   - URL：https + jmail.cn / www.jmail.cn / jmail.vip / www.jmail.vip + 路径以 .hap 结尾；
 *   - minVersion 不满足 → manual_required（强制官网下载）；rolloutPercent 未命中 → deferred；
 *   - 非强制版本被忽略 → up_to_date。
 *
 * 本文件零 SDK 依赖（纯函数），便于 `harmony/tests/ota-m3.test.mjs` 直接从源文本抽取求值。
 */

import { OtaError, OtaErrorCode, OtaPhase, OtaVariant } from './OtaModels';

export const OTA_SCHEMA: string = 'jmail.ota.mobile/1';
export const OTA_PURPOSE: string = 'ota-mobile-manifest';
/** Harmony 包名（AppScope/app.json5 bundleName）。 */
export const OTA_HARMONY_APP_ID: string = 'com.jmail.app';
/** 下载任务失败后应用层自动重试次数上限（另有系统 retry=true；用尽后进入 error 等用户手动重试）。 */
export const OTA_DOWNLOAD_MAX_AUTO_RETRIES: number = 3;

const OTA_ALLOWED_HOSTS: string[] = ['jmail.cn', 'www.jmail.cn', 'jmail.vip', 'www.jmail.vip'];
const OTA_TOP_KEYS: string[] = ['schema', 'mobile', 'purpose', 'channel', 'generatedAt', 'platforms'];
const OTA_WINDOWS_KEYS: string[] = ['signature', 'pub_date', 'min_version', '$comment'];
const OTA_VERSION_RE: RegExp = /^[0-9]+\.[0-9]+\.[0-9]+(?:[-+][0-9A-Za-z.-]+)?$/;
const OTA_SHA256_RE: RegExp = /^[0-9a-f]{64}$/;

/** 语义版本比较（忽略 -cn/-global 等后缀；非数字段按 0）：a>b 返回 1，a<b 返回 -1。 */
export function compareVersions(a: string, b: string): number {
  const pa = a.split('-')[0].split('.');
  const pb = b.split('-')[0].split('.');
  const n = Math.max(pa.length, pb.length);
  for (let i = 0; i < n; i++) {
    let x = 0;
    let y = 0;
    if (i < pa.length) {
      x = Number.parseInt(pa[i], 10);
      if (Number.isNaN(x)) {
        x = 0;
      }
    }
    if (i < pb.length) {
      y = Number.parseInt(pb[i], 10);
      if (Number.isNaN(y)) {
        y = 0;
      }
    }
    if (x !== y) {
      return x > y ? 1 : -1;
    }
  }
  return 0;
}

/** 版本串格式（与 m1 脚本一致：x.y.z，可带 -/+ 后缀）。 */
export function isVersionString(s: string): boolean {
  return OTA_VERSION_RE.test(s);
}

/** sha256 必须是 64 位**小写** hex。 */
export function isSha256LowerHex(s: string): boolean {
  return OTA_SHA256_RE.test(s);
}

/** 正整数（versionCode / size / api）。 */
export function isPositiveInt(n: number): boolean {
  return typeof n === 'number' && Math.floor(n) === n && n > 0;
}

/** 下载地址白名单：https + 官网四域名 + 路径以 .hap 结尾（阶段 A 仅展示/官网定位，不下载）。 */
export function isAllowedHapUrl(url: string): boolean {
  if (!url.startsWith('https://')) {
    return false;
  }
  const rest = url.substring('https://'.length);
  let hostEnd = rest.length;
  for (let i = 0; i < rest.length; i++) {
    const c = rest.charAt(i);
    if (c === '/' || c === '?' || c === '#') {
      hostEnd = i;
      break;
    }
  }
  const host = rest.substring(0, hostEnd).toLowerCase();
  if (OTA_ALLOWED_HOSTS.indexOf(host) < 0) {
    return false;
  }
  let pathAndQuery = rest.substring(hostEnd);
  if (!pathAndQuery.startsWith('/')) {
    return false;
  }
  const q = pathAndQuery.indexOf('?');
  if (q >= 0) {
    pathAndQuery = pathAndQuery.substring(0, q);
  }
  const h = pathAndQuery.indexOf('#');
  if (h >= 0) {
    pathAndQuery = pathAndQuery.substring(0, h);
  }
  return pathAndQuery.endsWith('.hap') && pathAndQuery.length > '.hap'.length;
}

/** 失败退避：1h → 6h → 24h（封顶；与 Android 开发阶段 一致）。 */
export function failBackoffMs(failCount: number): number {
  const hour = 60 * 60 * 1000;
  if (failCount <= 1) {
    return hour;
  }
  if (failCount === 2) {
    return 6 * hour;
  }
  return 24 * hour;
}

/** 灰度判定：bucket ∈ [0,99]（SHA-256(installId) 前 4 字节大端 mod 100）。 */
export function inRollout(bucket: number, percent: number): boolean {
  if (percent >= 100) {
    return true;
  }
  if (percent <= 0) {
    return false;
  }
  return bucket >= 0 && bucket < percent;
}

/**
 * 选中最高 eligible variant 后的最终判定（纯函数，供 manager 调用与单测）：
 *   versionCode 必须严格大于当前（防降级）→ minVersion 门槛（不满足=MANUAL_REQUIRED，强制）
 *   → rolloutPercent 灰度（未命中=DEFERRED）→ 非强制版本被忽略=UP_TO_DATE → AVAILABLE。
 */
export function selectionOf(topVersionCode: number, currentVersionCode: number, currentVersionName: string,
  minVersion: string, rolloutBucket: number, rolloutPercent: number, forced: boolean,
  ignoredVersionCode: number): string {
  if (topVersionCode <= currentVersionCode) {
    return OtaPhase.UP_TO_DATE;
  }
  if (compareVersions(currentVersionName, minVersion) < 0) {
    return OtaPhase.MANUAL_REQUIRED;
  }
  if (!inRollout(rolloutBucket, rolloutPercent)) {
    return OtaPhase.DEFERRED;
  }
  if (!forced && topVersionCode === ignoredVersionCode) {
    return OtaPhase.UP_TO_DATE;
  }
  return OtaPhase.AVAILABLE;
}

// ── 开发阶段：应用内下载 / 校验纯逻辑 ──────────────────────────────────────────────

/** 下载百分比（0–100 整数；total 以已验签清单 candidate.size 为准）。 */
export function downloadPercent(received: number, total: number): number {
  if (total <= 0 || received <= 0) {
    return 0;
  }
  if (received >= total) {
    return 100;
  }
  return Math.floor(received * 100 / total);
}

/** 应用层自动重试退避：1000ms → 2000ms → 4000ms（attempt > 3 封顶 8000ms）。 */
export function downloadRetryDelayMs(attempt: number): number {
  if (attempt <= 1) {
    return 1000;
  }
  if (attempt === 2) {
    return 2000;
  }
  if (attempt === 3) {
    return 4000;
  }
  return 8000;
}

/**
 * 续传起点 = 已提交 `.part` 的大小；`0 < partSize < expected` 时续传，
 * `partSize === expected` 时返回 expected（直接进校验），负数/0 返回 0，越界（> expected）返回 0（从头重下）。
 */
export function resumeOffsetOf(partSize: number, expectedSize: number): number {
  if (expectedSize <= 0 || partSize <= 0) {
    return 0;
  }
  if (partSize > expectedSize) {
    return 0;
  }
  return partSize;
}

/** 已下载字节 = 已提交起点 + 当前分片已落盘字节，夹取到 [0, total]。 */
export function receivedBytesOf(baseOffset: number, segBytes: number, total: number): number {
  if (total <= 0) {
    return 0;
  }
  let v = (baseOffset > 0 ? baseOffset : 0) + (segBytes > 0 ? segBytes : 0);
  if (v < 0) {
    v = 0;
  }
  if (v > total) {
    v = total;
  }
  return v;
}

interface OtaHapAppRaw {
  bundleName?: string;
  versionName?: string;
  versionCode?: number;
  buildMode?: string;
  debug?: boolean;
}

interface OtaHapModuleRaw {
  app?: OtaHapAppRaw;
}

/**
 * 校验解包后的 HAP `module.json` 文本（纯函数，fail-closed）：
 *   - 结构/JSON/字段缺失 → `meta`
 *   - app.bundleName !== expectedBundleName → `package`
 *   - app.versionName !== expectedVersion 或 app.versionCode !== expectedVersionCode → `version`
 *   - app.buildMode !== 'release' 或 app.debug !== false → `build_mode`
 * 返回 '' 表示全部通过；否则返回 OtaErrorCode 值。**该检查不是签名验证**——module.json 由
 * 整文件 SHA-256 绑定到已验签清单，HAP 代码签名由系统安装器在安装时检查。
 */
export function validateHapModuleMeta(text: string, expectedBundleName: string, expectedVersion: string,
  expectedVersionCode: number): string {
  let root: OtaHapModuleRaw;
  try {
    root = JSON.parse(text) as object as OtaHapModuleRaw;
  } catch (e) {
    return OtaErrorCode.META;
  }
  if (typeof root !== 'object' || root === null || Array.isArray(root)) {
    return OtaErrorCode.META;
  }
  const app = root.app;
  if (typeof app !== 'object' || app === null || Array.isArray(app)) {
    return OtaErrorCode.META;
  }
  if (typeof app.bundleName !== 'string' || app.bundleName.trim() === '' ||
    typeof app.versionName !== 'string' || app.versionName.trim() === '' ||
    typeof app.versionCode !== 'number' || !isPositiveInt(app.versionCode) ||
    typeof app.buildMode !== 'string' || app.buildMode === '' ||
    typeof app.debug !== 'boolean') {
    return OtaErrorCode.META;
  }
  if (app.bundleName !== expectedBundleName) {
    return OtaErrorCode.PACKAGE;
  }
  if (app.versionName !== expectedVersion || app.versionCode !== expectedVersionCode) {
    return OtaErrorCode.VERSION;
  }
  if (app.buildMode !== 'release' || app.debug !== false) {
    return OtaErrorCode.BUILD_MODE;
  }
  return '';
}

// ── 清单解析（JSON → 校验后的 Harmony variant 列表）────────────────────────────

interface OtaMobileRaw {
  schema?: string;
  channel?: string;
}

interface OtaVariantRaw {
  version?: string;
  versionCode?: number;
  url?: string;
  sha256?: string;
  size?: number;
  api?: number;
  channel?: string;
  minVersion?: string;
  notes?: string;
  publishedAt?: string;
  rolloutPercent?: number;
  forced?: boolean;
}

interface OtaPlatformRaw {
  appId?: string;
  variants?: OtaVariantRaw[];
}

interface OtaPlatformsRaw {
  harmony?: OtaPlatformRaw;
  android?: OtaPlatformRaw;
}

interface OtaManifestRaw {
  schema?: string;
  mobile?: OtaMobileRaw;
  purpose?: string;
  channel?: string;
  generatedAt?: string;
  platforms?: OtaPlatformsRaw;
}

function manifestFail(code: string, detail: string): OtaError {
  return new OtaError(code, detail);
}

function parseVariant(raw: OtaVariantRaw, manifestChannel: string): OtaVariant {
  if (typeof raw !== 'object' || raw === null) {
    throw manifestFail(OtaErrorCode.MANIFEST, 'variant not object');
  }
  const v = new OtaVariant();
  if (typeof raw.version !== 'string' || !isVersionString(raw.version.trim())) {
    throw manifestFail(OtaErrorCode.MANIFEST, 'variant version invalid');
  }
  v.version = raw.version.trim();
  if (typeof raw.versionCode !== 'number' || !isPositiveInt(raw.versionCode)) {
    throw manifestFail(OtaErrorCode.MANIFEST, 'variant versionCode invalid');
  }
  v.versionCode = raw.versionCode;
  if (typeof raw.url !== 'string' || !isAllowedHapUrl(raw.url)) {
    throw manifestFail(OtaErrorCode.URL, 'variant url not allowed');
  }
  v.url = raw.url;
  if (typeof raw.sha256 !== 'string' || !isSha256LowerHex(raw.sha256)) {
    throw manifestFail(OtaErrorCode.MANIFEST, 'variant sha256 invalid');
  }
  v.sha256 = raw.sha256;
  if (typeof raw.size !== 'number' || !isPositiveInt(raw.size)) {
    throw manifestFail(OtaErrorCode.MANIFEST, 'variant size invalid');
  }
  v.size = raw.size;
  if (typeof raw.api !== 'number' || !isPositiveInt(raw.api)) {
    throw manifestFail(OtaErrorCode.MANIFEST, 'variant api invalid');
  }
  v.api = raw.api;
  if (typeof raw.channel !== 'string' || raw.channel !== manifestChannel) {
    throw manifestFail(OtaErrorCode.MANIFEST, 'variant channel mismatch');
  }
  v.channel = raw.channel;
  // minVersion 缺省 = 本次 version（m1 §3.3）；显式给出则必须合法。
  v.minVersion = v.version;
  if (raw.minVersion !== undefined && raw.minVersion !== null) {
    if (typeof raw.minVersion !== 'string' || (raw.minVersion.trim() !== '' &&
      !isVersionString(raw.minVersion.trim()))) {
      throw manifestFail(OtaErrorCode.MANIFEST, 'variant minVersion invalid');
    }
    if (raw.minVersion.trim() !== '') {
      v.minVersion = raw.minVersion.trim();
    }
  }
  v.notes = typeof raw.notes === 'string' ? raw.notes : '';
  v.publishedAt = typeof raw.publishedAt === 'string' ? raw.publishedAt : '';
  v.rolloutPercent = 100;
  if (raw.rolloutPercent !== undefined && raw.rolloutPercent !== null) {
    const rp = raw.rolloutPercent;
    if (typeof rp !== 'number' || Math.floor(rp) !== rp || rp < 0 || rp > 100) {
      throw manifestFail(OtaErrorCode.MANIFEST, 'variant rolloutPercent invalid');
    }
    v.rolloutPercent = rp;
  }
  v.forced = raw.forced === true;
  return v;
}

/**
 * 解析并校验移动清单文本（已验签的**精确响应字节**解码所得），返回 Harmony variant 列表。
 * 返回空数组 = platforms.harmony 缺省（该平台本次无产物 → 客户端视为「无更新」）。
 * 任一校验失败抛 OtaError（fail-closed，调用方不得继续解析/选择）。
 */
export function parseManifest(text: string, expectedChannel: string, expectedAppId: string): OtaVariant[] {
  let root: OtaManifestRaw;
  try {
    root = JSON.parse(text) as object as OtaManifestRaw;
  } catch (e) {
    throw manifestFail(OtaErrorCode.MANIFEST, 'invalid JSON');
  }
  if (typeof root !== 'object' || root === null || Array.isArray(root)) {
    throw manifestFail(OtaErrorCode.MANIFEST, 'root not object');
  }
  const keys: string[] = Object.keys(root as object);
  for (let i = 0; i < keys.length; i++) {
    const k = keys[i];
    if (OTA_WINDOWS_KEYS.indexOf(k) >= 0) {
      throw manifestFail(OtaErrorCode.DOMAIN, 'Windows manifest key: ' + k);
    }
    if (OTA_TOP_KEYS.indexOf(k) < 0) {
      throw manifestFail(OtaErrorCode.MANIFEST, 'unknown top-level key: ' + k);
    }
  }
  if (root.schema !== OTA_SCHEMA || root.purpose !== OTA_PURPOSE) {
    throw manifestFail(OtaErrorCode.DOMAIN, 'schema/purpose mismatch');
  }
  if (typeof root.channel !== 'string' || (root.channel !== 'stable' && root.channel !== 'beta')) {
    throw manifestFail(OtaErrorCode.DOMAIN, 'channel invalid');
  }
  if (root.channel !== expectedChannel) {
    throw manifestFail(OtaErrorCode.DOMAIN, 'channel mismatch: ' + root.channel);
  }
  const manifestChannel: string = root.channel;
  if (typeof root.generatedAt !== 'string' || root.generatedAt.trim() === '') {
    throw manifestFail(OtaErrorCode.MANIFEST, 'generatedAt invalid');
  }
  const mobile = root.mobile;
  if (typeof mobile !== 'object' || mobile === null) {
    throw manifestFail(OtaErrorCode.DOMAIN, 'mobile domain missing');
  }
  if (mobile.schema !== OTA_SCHEMA || mobile.channel !== root.channel) {
    throw manifestFail(OtaErrorCode.DOMAIN, 'mobile domain mismatch');
  }
  const platforms = root.platforms;
  if (typeof platforms !== 'object' || platforms === null || Array.isArray(platforms)) {
    throw manifestFail(OtaErrorCode.MANIFEST, 'platforms invalid');
  }
  const pkeys: string[] = Object.keys(platforms as object);
  if (pkeys.length === 0) {
    throw manifestFail(OtaErrorCode.MANIFEST, 'platforms empty');
  }
  for (let i = 0; i < pkeys.length; i++) {
    if (pkeys[i] !== 'harmony' && pkeys[i] !== 'android') {
      throw manifestFail(OtaErrorCode.MANIFEST, 'unknown platform: ' + pkeys[i]);
    }
  }
  const harmony = platforms.harmony;
  if (harmony === undefined) {
    // m1 §3.1：某平台本次无产物时可缺省该键，客户端视为「该平台无更新」。
    return [];
  }
  if (typeof harmony !== 'object' || harmony === null || Array.isArray(harmony)) {
    throw manifestFail(OtaErrorCode.MANIFEST, 'harmony platform invalid');
  }
  const hkeys: string[] = Object.keys(harmony as object);
  for (let i = 0; i < hkeys.length; i++) {
    if (hkeys[i] !== 'appId' && hkeys[i] !== 'variants') {
      throw manifestFail(OtaErrorCode.MANIFEST, 'unknown harmony key: ' + hkeys[i]);
    }
  }
  if (typeof harmony.appId !== 'string' || harmony.appId.trim() !== expectedAppId) {
    throw manifestFail(OtaErrorCode.APP_ID, 'appId mismatch');
  }
  const rawVariants = harmony.variants;
  if (!Array.isArray(rawVariants) || rawVariants.length === 0) {
    throw manifestFail(OtaErrorCode.MANIFEST, 'variants missing/empty');
  }
  const out: OtaVariant[] = [];
  for (let i = 0; i < rawVariants.length; i++) {
    const item: OtaVariantRaw = rawVariants[i];
    const v = parseVariant(item, manifestChannel);
    for (let j = 0; j < out.length; j++) {
      if (out[j].versionCode === v.versionCode) {
        throw manifestFail(OtaErrorCode.MANIFEST, 'duplicate versionCode');
      }
    }
    out.push(v);
  }
  return out;
}
