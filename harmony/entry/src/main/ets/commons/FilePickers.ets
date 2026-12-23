/**
 * 文件选择 / 读取工具（M3-W4：撰写附件、备份目录、恢复包、导出目录、附件下载）。
 *
 * 统一收口理由：picker 的 uri ↔ 沙箱路径转换、二进制读 + base64 三件事每个入口都要一遍，
 * 且都带 @throws（用户取消 / 无权限 / 文件被占用），必须统一 try/catch 并返回可判定的结果。
 *
 * 权限口径（真机）：
 *   - picker（DocumentViewPicker）走系统文件选择器，**无需申请存储权限**（用户手动选取即授权）；
 *   - 选出的 uri 交给 fileIo 读写属临时授权（随选中 uri 生效），无需 ohos.permission.READ_MEDIA。
 *   - 唯一注意：文件选择器需要前台 UIAbilityContext（picker 内部弹 UI）。
 */

import { common } from '@kit.AbilityKit';
import { picker, fileIo as fs, fileUri } from '@kit.CoreFileKit';
import { util } from '@kit.ArkTS';
import { hilog } from '@kit.PerformanceAnalysisKit';

const HILOG_DOMAIN: number = 0x0000;
const HILOG_TAG: string = 'FilePickers';

/** 选中的文件（路径已从 uri 归一）。 */
export class PickedFile {
  path: string = '';
  name: string = '';
  size: number = 0;

  constructor(path: string, name: string, size: number) {
    this.path = path;
    this.name = name;
    this.size = size;
  }
}

/** uri → 沙箱/文件系统路径（失败返回原串，让后续 fs 报真实错）。 */
export function uriToPath(uri: string): string {
  try {
    return new fileUri.FileUri(uri).path;
  } catch (e) {
    hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'uriToPath failed: %{public}s', JSON.stringify(e));
    return uri;
  }
}

/** 路径末段作为文件名。 */
export function baseName(path: string): string {
  const idx = path.lastIndexOf('/');
  return idx >= 0 ? path.substring(idx + 1) : path;
}

/** 路径所在目录（无 '/' 时返回空串）。 */
export function dirName(path: string): string {
  const idx = path.lastIndexOf('/');
  return idx > 0 ? path.substring(0, idx) : '';
}

/** 文件大小（字节；读不到返回 0）。 */
export function fileSize(path: string): number {
  try {
    const st = fs.statSync(path);
    return st.size;
  } catch (e) {
    hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'statSync failed: %{public}s', JSON.stringify(e));
    return 0;
  }
}

/** 二进制读 + base64（超过 maxBytes 直接抛错，由调用方显示可见文案）。 */
export function readBase64(path: string, maxBytes: number): string {
  const size = fileSize(path);
  if (size <= 0) {
    throw new Error('file is empty or unreadable');
  }
  if (maxBytes > 0 && size > maxBytes) {
    throw new Error(`${size} > ${maxBytes}`);
  }
  const buf = new ArrayBuffer(size);
  let fd = -1;
  try {
    fd = fs.openSync(path, fs.OpenMode.READ_ONLY).fd;
    const read = fs.readSync(fd, buf);
    if (read <= 0) {
      throw new Error('read returned 0');
    }
    return new util.Base64Helper().encodeToStringSync(new Uint8Array(buf.slice(0, read)));
  } catch (e) {
    hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'readBase64 failed: %{public}s', (e as Error).message);
    throw new Error((e as Error).message);
  } finally {
    if (fd >= 0) {
      try {
        fs.closeSync(fd);
      } catch (e) {
        hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'closeSync failed: %{public}s', JSON.stringify(e));
      }
    }
  }
}

/** 按扩展名猜 MIME（猜不到走 application/octet-stream）。 */
export function mimeOf(name: string): string {
  const lower = name.toLowerCase();
  const dot = lower.lastIndexOf('.');
  const ext = dot >= 0 ? lower.substring(dot + 1) : '';
  if (ext === 'pdf') {
    return 'application/pdf';
  }
  if (ext === 'png') {
    return 'image/png';
  }
  if (ext === 'jpg' || ext === 'jpeg') {
    return 'image/jpeg';
  }
  if (ext === 'gif') {
    return 'image/gif';
  }
  if (ext === 'txt' || ext === 'log') {
    return 'text/plain';
  }
  if (ext === 'html' || ext === 'htm') {
    return 'text/html';
  }
  if (ext === 'zip') {
    return 'application/zip';
  }
  if (ext === 'eml') {
    return 'message/rfc822';
  }
  if (ext === 'docx') {
    return 'application/vnd.openxmlformats-officedocument.wordprocessingml.document';
  }
  if (ext === 'xlsx') {
    return 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet';
  }
  return 'application/octet-stream';
}

/** 选择文件（多个）；返回已归一路径清单（用户取消 → 空数组）。 */
export async function pickFiles(context: common.UIAbilityContext, suffixes: string[],
  maxCount: number): Promise<string[]> {
  try {
    const options = new picker.DocumentSelectOptions();
    options.maxSelectNumber = maxCount;
    if (suffixes.length > 0) {
      options.fileSuffixFilters = suffixes;
    }
    const p = new picker.DocumentViewPicker(context);
    const uris = await p.select(options);
    const out: string[] = [];
    for (const u of uris) {
      out.push(uriToPath(u));
    }
    return out;
  } catch (e) {
    // 用户取消也走这里（picker 以 reject 返回），不算异常：留痕后回空
    hilog.info(HILOG_DOMAIN, HILOG_TAG, 'pickFiles cancelled/failed: %{public}s',
      (e as Error).message);
    return [];
  }
}

/** 选择保存文件名 → 返回其所在目录（备份 / 导出用；取消 → 空串）。 */
export async function pickSaveDir(context: common.UIAbilityContext, nameHint: string,
  suffix: string): Promise<string> {
  try {
    const options = new picker.DocumentSaveOptions();
    options.newFileNames = [nameHint];
    options.fileSuffixChoices = [suffix];
    const p = new picker.DocumentViewPicker(context);
    const uris = await p.save(options);
    if (uris.length === 0) {
      return '';
    }
    return dirName(uriToPath(uris[0]));
  } catch (e) {
    hilog.info(HILOG_DOMAIN, HILOG_TAG, 'pickSaveDir cancelled/failed: %{public}s',
      (e as Error).message);
    return '';
  }
}

/** 选一个已存在文件（恢复包）；取消 → 空串。 */
export async function pickExistingFile(context: common.UIAbilityContext, suffix: string): Promise<string> {
  const list = await pickFiles(context, [suffix], 1);
  return list.length > 0 ? list[0] : '';
}

/** 应用沙箱内的导出暂存目录（backup/export 先落这里，再按用户选定位置写出）。 */
export function tempExportDir(context: common.UIAbilityContext): string {
  const dir = `${context.cacheDir}/jmail-export`;
  try {
    if (!fs.accessSync(dir)) {
      fs.mkdirSync(dir);
    }
  } catch (e) {
    // mkdir 已存在会抛；仅当目录确实不可用才留痕
    hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'tempExportDir: %{public}s', (e as Error).message);
  }
  return dir;
}

/** 清空暂存目录下的文件（每次导出前调用，避免残留旧文件被一起写出）。 */
export function clearTempDir(dir: string): void {
  try {
    const names = fs.listFileSync(dir);
    for (const n of names) {
      try {
        fs.unlinkSync(`${dir}/${n}`);
      } catch (e) {
        hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'unlink %{public}s failed: %{public}s', n, (e as Error).message);
      }
    }
  } catch (e) {
    hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'listFileSync failed: %{public}s', (e as Error).message);
  }
}

/**
 * 把沙箱内已生成的单个文件，按用户选定的文件名/位置写出（真正落用户空间）。
 *
 * 为什么需要：core 的 backup(dir) / exportMbox(folderId, path) 只接受目录或固定路径，
 * 无法直接写系统选择器返回的 uri；因此改为「沙箱生成 → copyFile 到用户选定路径」，
 * 用户命名的文件不会再是 0 字节（旧实现丢弃文件名导致该 P1）。
 * 返回落盘路径；用户取消返回空串。
 */
export async function saveFileAs(context: common.UIAbilityContext, nameHint: string,
  srcPath: string): Promise<string> {
  if (srcPath === '') {
    throw new Error('source file missing');
  }
  const options = new picker.DocumentSaveOptions();
  options.newFileNames = [nameHint];
  const p = new picker.DocumentViewPicker(context);
  const uris = await p.save(options);
  if (uris.length === 0) {
    return '';
  }
  const dest = uriToPath(uris[0]);
  try {
    fs.copyFileSync(srcPath, dest);
  } catch (e) {
    hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'copyFileSync failed: %{public}s', (e as Error).message);
    throw new Error((e as Error).message);
  }
  return dest;
}

/**
 * 用系统「打开方式」打开刚落盘的文件（H3 / R-20261211-009：保存后无系统打开）。
 *
 * 口径：
 *   - 能力门禁：`canIUse('SystemCapability.Applications.FileAccess')`（全局声明见
 *     sdk api/@internal/full/global.d.ts:374）。能力缺失时抛**原文**，由调用方 toast 上浮
 *     （不静默吞掉——否则用户只看到"保存成功"却点不开）。
 *   - uri：已是 file:// 直接用，否则 `fileUri.getUriFromPath(path)`（fileuri d.ts:162）。
 *   - action：`ohos.want.action.viewData` + type=mime（交给系统匹配应用；无匹配时
 *     startAbility reject，原文上浮）。
 *
 * @param uriOrPath 保存器返回的 uri，或落盘后的沙箱/用户路径
 */
export async function openSavedFile(context: common.UIAbilityContext, uriOrPath: string): Promise<void> {
  if (uriOrPath === '') {
    throw new Error('openSavedFile: empty path');
  }
  if (!canIUse('SystemCapability.Applications.FileAccess')) {
    throw new Error('canIUse(SystemCapability.Applications.FileAccess) = false');
  }
  const uri = uriOrPath.startsWith('file://') ? uriOrPath : fileUri.getUriFromPath(uriOrPath);
  const type = mimeOf(baseName(uriOrPath));
  try {
    await context.startAbility({
      action: 'ohos.want.action.viewData',
      uri: uri,
      type: type
    });
    hilog.info(HILOG_DOMAIN, HILOG_TAG, 'openSavedFile ok type=%{public}s', type);
  } catch (e) {
    hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'openSavedFile failed: %{public}s', (e as Error).message);
    throw new Error((e as Error).message);
  }
}

/**
 * 纯文本落盘（H6 诊断包导出）：先写沙箱暂存目录，再经系统保存器写出为用户文件。
 * 返回最终落盘路径；用户取消返回空串；写/复制失败抛原文。
 */
export async function saveTextFile(context: common.UIAbilityContext, nameHint: string,
  text: string): Promise<string> {
  const dir = tempExportDir(context);
  const src = `${dir}/${nameHint}`;
  let fd = -1;
  try {
    const bytes = new util.TextEncoder().encodeInto(text);
    fd = fs.openSync(src, fs.OpenMode.READ_WRITE | fs.OpenMode.CREATE | fs.OpenMode.TRUNC).fd;
    fs.writeSync(fd, bytes.buffer as ArrayBuffer);
  } catch (e) {
    hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'write temp text failed: %{public}s', (e as Error).message);
    throw new Error((e as Error).message);
  } finally {
    if (fd >= 0) {
      try {
        fs.closeSync(fd);
      } catch (e) {
        hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'closeSync failed: %{public}s', JSON.stringify(e));
      }
    }
  }
  return saveFileAs(context, nameHint, src);
}

/**
 * 把沙箱暂存目录里的所有文件复制到「用户选定文件」所在目录（EML 多文件导出用）。
 * 返回复制成功的文件数。
 */
export async function saveDirContentsAs(context: common.UIAbilityContext, nameHint: string,
  srcDir: string): Promise<number> {
  const options = new picker.DocumentSaveOptions();
  options.newFileNames = [nameHint];
  const p = new picker.DocumentViewPicker(context);
  const uris = await p.save(options);
  if (uris.length === 0) {
    return 0;
  }
  const destDir = dirName(uriToPath(uris[0]));
  let names: string[] = [];
  try {
    names = fs.listFileSync(srcDir);
  } catch (e) {
    hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'listFileSync(src) failed: %{public}s', (e as Error).message);
    return 0;
  }
  let copied = 0;
  for (const n of names) {
    try {
      fs.copyFileSync(`${srcDir}/${n}`, `${destDir}/${n}`);
      copied++;
    } catch (e) {
      hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'copy %{public}s failed: %{public}s', n, (e as Error).message);
    }
  }
  return copied;
}

/**
 * base64 → 写盘（用户用系统保存器选目标位置）。
 *
 * 用途：阅读页附件下载（core getAttachment 返回 base64），与撰写页附件读取共用本文件：
 *   - 读附件：`readBase64(path, MAX_ATTACH_BYTES)`（同一 10MB 上限）；
 *   - 存附件：`saveBytesAs(ctx, name, base64)`（core 侧已限 10MB，落盘不再二次放大）。
 * 返回落盘路径；用户取消返回空串；失败抛原文（调用方 toast）。
 */
export async function saveBytesAs(context: common.UIAbilityContext, nameHint: string,
  base64: string): Promise<string> {
  if (base64 === '') {
    throw new Error('empty attachment payload');
  }
  let bytes: Uint8Array;
  try {
    bytes = new util.Base64Helper().decodeSync(base64);
  } catch (e) {
    hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'decode base64 failed: %{public}s', (e as Error).message);
    throw new Error((e as Error).message);
  }
  const options = new picker.DocumentSaveOptions();
  options.newFileNames = [nameHint !== '' ? nameHint : 'attachment.bin'];
  const p = new picker.DocumentViewPicker(context);
  const uris = await p.save(options);
  if (uris.length === 0) {
    return '';
  }
  const path = uriToPath(uris[0]);
  let fd = -1;
  try {
    fd = fs.openSync(path,
      fs.OpenMode.READ_WRITE | fs.OpenMode.CREATE | fs.OpenMode.TRUNC).fd;
    fs.writeSync(fd, bytes.buffer as ArrayBuffer);
  } catch (e) {
    hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'write attachment failed: %{public}s', (e as Error).message);
    throw new Error((e as Error).message);
  } finally {
    if (fd >= 0) {
      try {
        fs.closeSync(fd);
      } catch (e) {
        hilog.warn(HILOG_DOMAIN, HILOG_TAG, 'closeSync failed: %{public}s', JSON.stringify(e));
      }
    }
  }
  return path;
}
