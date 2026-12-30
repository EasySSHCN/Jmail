/**
 * Jmail Harmony OTA 交付层（0.8.20 开发阶段）：把已下载并校验通过的 HAP 保存到用户可见目录，
 * 并 best-effort 尝试用系统「打开方式」打开 HAP URI；最终安装由系统确认，普通应用无法直接安装。
 *
 * 现实边界（docs/0.8.20-harmony-ota-download-plan.md §4）：
 *   - 普通三方应用没有系统级安装权限，SDK 也无公开的代码安装接口；本文件只做保存与打开尝试，
 *     不引用任何系统安装能力，也不申请任何安装/存储权限。
 *   - 保存路径：DocumentViewPicker.save（API 9+，picker 由用户操作即授权，无需存储权限）。
 *     优先默认模式 + newFileNames（可改目录/文件名，复用 FilePickers 的既有方式）；
 *     若默认保存器不可用（异常）则回退 DOWNLOAD 模式（API 12+，返回目录 URI 后自建文件名）。
 *   - openHap：仅 ohos.want.action.viewData 尝试打开，失败返回 false、不抛异常；
 *     系统是否弹出安装确认/是否允许安装取决于签名与分发通道，属 best-effort。
 */

import { common, Want } from '@kit.AbilityKit';
import { picker, fileIo as fs, fileUri } from '@kit.CoreFileKit';
import { hilog } from '@kit.PerformanceAnalysisKit';

const HILOG_DOMAIN: number = 0x0000;
const HILOG_TAG: string = 'OtaDelivery';

/** HAP 在部分系统文件管理/安装器上识别的 MIME（非公开契约，仅尝试）。 */
export const OTA_HAP_MIME: string = 'application/vnd.huawei.hap';
/** viewData 回退 MIME（与 FilePickers.mimeOf 的未知扩展名口径一致）。 */
export const OTA_GENERIC_MIME: string = 'application/octet-stream';

/** 保存引导（中文兜底常量；UI 优先使用四语 string.json 的 ota_guide_* 键）。 */
export const OTA_SAVED_GUIDE_FMT: string =
  'HAP 已保存到：%1$s。请打开「文件管理」找到该文件点击安装，系统会要求确认；普通应用无法直接安装';

/** 文件管理器中找到并安装的引导步骤（中文兜底常量；UI 对应 ota_guide_step1..5）。 */
export const OTA_GUIDE_STEPS: string[] = [
  '打开系统的「文件管理」应用',
  '进入「下载」或你刚才选择的保存目录',
  '找到并点击保存的 HAP 文件（文件名以 .hap 结尾）',
  '按系统提示确认安装；系统可能要求验证身份或允许安装未知来源应用',
  '若系统提示来源不受信任或不允许安装，请改用应用市场版本或官网下载'
];

/** 保存结果（成功返回 uri 与真实路径；失败/取消返回 message 原因）。 */
export interface OtaDeliveryResult {
  ok: boolean;
  uri?: string;
  path?: string;
  message?: string;
}

/** 保存引导文案（把已保存路径填入模板）。 */
export function guideText(savedPath: string): string {
  return OTA_SAVED_GUIDE_FMT.replace('%1$s', savedPath);
}

function errMessage(e: Error): string {
  if (e === null || e === undefined) {
    return 'unknown error';
  }
  return e.message !== undefined && e.message !== '' ? e.message : 'error';
}

function toPath(uri: string): string {
  try {
    return new fileUri.FileUri(uri).path;
  } catch (e) {
    hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'uriToPath failed: %{public}s', JSON.stringify(e));
    return uri;
  }
}

function safeName(name: string): string {
  const trimmed = name.trim();
  if (trimmed === '') {
    return 'Jmail-harmony-signed.hap';
  }
  const cut = trimmed.lastIndexOf('/');
  return cut >= 0 ? trimmed.substring(cut + 1) : trimmed;
}

/**
 * 保存已校验的 HAP 到用户选定位置（系统保存器）。
 *
 * @param context 前台 UIAbilityContext（picker 内部弹 UI，需要前台 ability）
 * @param srcPath 应用沙箱内已下载并校验通过的 HAP 路径（如 filesDir/ota/<sha>.hap）
 * @param suggestedName 默认文件名（如 Jmail-0.8.20-harmony-signed.hap）
 * @returns ok=true 时带 uri（用于 openHap）与 path（真实落盘路径）；取消/失败 ok=false + message
 */
export async function saveHap(context: common.UIAbilityContext, srcPath: string,
  suggestedName: string): Promise<OtaDeliveryResult> {
  if (srcPath === '') {
    return { ok: false, message: 'source file missing' };
  }
  let srcSize = 0;
  try {
    if (!fs.accessSync(srcPath)) {
      return { ok: false, message: 'source file missing' };
    }
    srcSize = fs.statSync(srcPath).size;
  } catch (e) {
    return { ok: false, message: 'source unreadable: ' + errMessage(e as Error) };
  }
  if (srcSize <= 0) {
    return { ok: false, message: 'source file empty' };
  }
  const name = safeName(suggestedName);

  // 1) 默认模式：系统保存器 + newFileNames（可改目录/文件名；与 FilePickers.saveFileAs 同法）。
  try {
    const options = new picker.DocumentSaveOptions();
    options.newFileNames = [name];
    const p = new picker.DocumentViewPicker(context);
    const uris: string[] = await p.save(options);
    if (uris.length === 0) {
      return { ok: false, message: 'cancelled' };
    }
    const uri = uris[0];
    const dest = toPath(uri);
    fs.copyFileSync(srcPath, dest);
    const written = fs.statSync(dest).size;
    if (written !== srcSize) {
      return { ok: false, message: 'size mismatch after save: ' + written + ' != ' + srcSize };
    }
    hilog.info(HILOG_DOMAIN, HILOG_TAG, 'saveHap ok mode=default size=%{public}d', written);
    return { ok: true, uri: uri, path: dest };
  } catch (e) {
    hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'saveHap default mode failed: %{public}s; try DOWNLOAD',
      errMessage(e as Error));
  }

  // 2) DOWNLOAD 模式回退（API 12+；返回 Download/包名/ 目录 URI，newFileNames 不生效 → 自建文件名）。
  try {
    const options = new picker.DocumentSaveOptions();
    options.pickerMode = picker.DocumentPickerMode.DOWNLOAD;
    const p = new picker.DocumentViewPicker(context);
    const uris: string[] = await p.save(options);
    if (uris.length === 0) {
      return { ok: false, message: 'cancelled' };
    }
    const dir = toPath(uris[0]);
    const dest = dir + (dir.endsWith('/') ? '' : '/') + name;
    fs.copyFileSync(srcPath, dest);
    const written = fs.statSync(dest).size;
    if (written !== srcSize) {
      return { ok: false, message: 'size mismatch after save: ' + written + ' != ' + srcSize };
    }
    const destUri = fileUri.getUriFromPath(dest);
    hilog.info(HILOG_DOMAIN, HILOG_TAG, 'saveHap ok mode=download size=%{public}d', written);
    return { ok: true, uri: destUri, path: dest };
  } catch (e) {
    hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'saveHap DOWNLOAD mode failed: %{public}s', errMessage(e as Error));
    return { ok: false, message: errMessage(e as Error) };
  }
}

/** OtaDelivery 静态门面（OtaManager/UI 统一经此调用；与下方导出函数等价）。 */
export class OtaDelivery {
  static saveHap(context: common.UIAbilityContext, srcPath: string,
    suggestedName: string): Promise<OtaDeliveryResult> {
    return saveHap(context, srcPath, suggestedName);
  }

  static openHap(context: common.UIAbilityContext, uri: string): Promise<boolean> {
    return openHap(context, uri);
  }
}

/**
 * best-effort 尝试用系统「打开方式」打开已保存的 HAP URI（ohos.want.action.viewData）。
 * 不保证系统存在可处理 HAP 的安装器；任何失败/无匹配均返回 false，不抛异常。
 */
export async function openHap(context: common.UIAbilityContext, uri: string): Promise<boolean> {
  if (uri === '') {
    return false;
  }
  try {
    if (!canIUse('SystemCapability.Applications.FileAccess')) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'openHap: FileAccess capability unavailable');
      return false;
    }
  } catch (e) {
    hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'openHap capability check failed: %{public}s', errMessage(e as Error));
  }
  const finalUri = uri.startsWith('file://') ? uri : fileUri.getUriFromPath(uri);
  const want: Want = {
    action: 'ohos.want.action.viewData',
    uri: finalUri,
    type: OTA_HAP_MIME
  };
  try {
    await context.startAbility(want);
    hilog.info(HILOG_DOMAIN, HILOG_TAG, 'openHap viewData (hap mime) ok');
    return true;
  } catch (e) {
    hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'openHap with hap mime failed: %{public}s; fallback generic',
      errMessage(e as Error));
  }
  try {
    const fallback: Want = {
      action: 'ohos.want.action.viewData',
      uri: finalUri,
      type: OTA_GENERIC_MIME
    };
    await context.startAbility(fallback);
    hilog.info(HILOG_DOMAIN, HILOG_TAG, 'openHap viewData (generic mime) ok');
    return true;
  } catch (e) {
    hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'openHap viewData failed: %{public}s', errMessage(e as Error));
    return false;
  }
}
