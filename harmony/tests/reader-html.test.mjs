/**
 * Jmail Harmony 阅读页 HTML 正文渲染修复（0.8.23 后空白缺陷）静态/纯逻辑验证。
 *
 * 背景（测试通道 只读窗实测）：Harmony 阅读页 HTML 正文空白，Web 节点 text=完整 HTML 966 字符。
 * 根因：Web({ src }) 的 src 是资源地址（URL），不是 HTML 原文；且 onLoadIntercept 无条件
 * return true 拦掉主文档。修复：初始 src='about:blank'，onControllerAttached 后
 * controller.loadData(html, 'text/html', 'UTF-8', 'data')；消息/图片开关/取图完成统一重载；
 * onLoadIntercept 仅拦非 about:blank/data: 文档；主文档错误回落 bodyText。
 *
 * 运行：node Jmail/harmony/tests/reader-html.test.mjs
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

const paneSrc = readFileSync(join(ETS, 'components/ReadPanes.ets'), 'utf8');
const logicSrc = readFileSync(join(ETS, 'commons/reader/ReaderHtmlLogic.ets'), 'utf8');

// ─────────────────────────────────────────────────────────────
// 1. 从 ReaderHtmlLogic.ets 源文本抽取纯函数并求值
// ─────────────────────────────────────────────────────────────
const fnNames = ['isAllowedDocUrl', 'shouldBlockDocNavigation'];
const fnJs = [];
for (const name of fnNames) {
  const m = logicSrc.match(new RegExp(`export function ${name}[\\s\\S]*?\\n\\}`));
  ok(m !== null, `ReaderHtmlLogic.${name} 可抽取`);
  if (m) {
    fnJs.push(m[0]
      .replace(/^export /, '')
      .replace(/:\s*(string|boolean)/g, ''));
  }
}
const logic = new Function(`${fnJs.join('\n')}\nreturn { isAllowedDocUrl, shouldBlockDocNavigation };`)();

ok(logic.isAllowedDocUrl('about:blank') === true, 'URL 放行: about:blank');
ok(logic.isAllowedDocUrl('  ABOUT:BLANK  ') === true, 'URL 放行: 大小写/空白归一 about:blank');
ok(logic.isAllowedDocUrl('about:blank#top') === true, 'URL 放行: about:blank 锚点');
ok(logic.isAllowedDocUrl('about:blank?x=1') === true, 'URL 放行: about:blank 查询串');
ok(logic.isAllowedDocUrl('data:text/html;charset=utf-8,%3Chtml%3E') === true, 'URL 放行: data: 内联文档');
ok(logic.isAllowedDocUrl('DATA:text/html;base64,PGh0bWw+') === true, 'URL 放行: DATA: 大小写归一');
ok(logic.isAllowedDocUrl('https://evil.example/x') === false, 'URL 拦截: https 外链');
ok(logic.isAllowedDocUrl('http://evil.example/x') === false, 'URL 拦截: http 外链');
ok(logic.isAllowedDocUrl('file:///etc/passwd') === false, 'URL 拦截: file 协议');
ok(logic.isAllowedDocUrl('javascript:alert(1)') === false, 'URL 拦截: javascript 协议');
ok(logic.isAllowedDocUrl('jmail-blocked://image') === false, 'URL 拦截: 占位图协议');
ok(logic.isAllowedDocUrl('') === false, 'URL 拦截: 空串');
ok(logic.isAllowedDocUrl('about:srcdoc') === false, 'URL 拦截: about:srcdoc 非 about:blank');
ok(logic.shouldBlockDocNavigation('https://evil.example/x') === true, 'shouldBlock: 外链拦截');
ok(logic.shouldBlockDocNavigation('about:blank') === false, 'shouldBlock: about:blank 放行');
ok(logic.shouldBlockDocNavigation('data:text/html,hi') === false, 'shouldBlock: data: 放行');

// ─────────────────────────────────────────────────────────────
// 2. MailBodyView 源文本静态接线判据
// ─────────────────────────────────────────────────────────────
const bodyStart = paneSrc.indexOf('export struct MailBodyView');
const bodyEnd = paneSrc.indexOf('function mailCardHeader');
ok(bodyStart >= 0 && bodyEnd > bodyStart, '可定位 MailBodyView 组件块');
const bodySrc = bodyStart >= 0 && bodyEnd > bodyStart ? paneSrc.slice(bodyStart, bodyEnd) : '';

// 2.1 不再以 raw HTML 作为 WebOptions.src
ok(!/Web\(\{\s*src:\s*this\.docHtml/.test(bodySrc), 'Web 不再以 raw HTML (docHtml) 作为 src（负向断言）');
ok(!/src:\s*this\.docHtml/.test(bodySrc), '组件内无 src: this.docHtml');
ok(/Web\(\{\s*src:\s*'about:blank'/.test(bodySrc), "Web 初始 src = 'about:blank'");
ok(bodySrc.includes('renderMode: RenderMode.SYNC_RENDER'), '保留 RenderMode.SYNC_RENDER');

// 2.2 loadData 注入 HTML 原文
ok(bodySrc.includes(".loadData(this.docHtml, 'text/html', 'UTF-8', 'data')"),
  "存在 controller.loadData(this.docHtml, 'text/html', 'UTF-8', 'data')");
ok(/@Local docHtml: string = ''/.test(bodySrc), 'docHtml 仍为 @Local（触发 UI 更新）');

// 2.3 onControllerAttached 之后加载（绑定前不得调用 loadData）
const attachedMatch = bodySrc.match(/\.onControllerAttached\(\(\) => \{[\s\S]*?\}\)/);
ok(attachedMatch !== null, '存在 .onControllerAttached 回调');
ok(attachedMatch !== null && attachedMatch[0].includes('this.controllerAttached = true;') &&
  !attachedMatch[0].includes('this.loadDoc();'),
  'onControllerAttached 仅标记控制器已绑定（不抢跑 loadData）');
const pageEndIdx = bodySrc.indexOf('.onPageEnd(() => {');
const pageEndChunk = pageEndIdx >= 0 ? bodySrc.slice(pageEndIdx, pageEndIdx + 500) : '';
ok(pageEndChunk.includes('this.initialPageReady = true;') &&
  pageEndChunk.includes('this.loadDoc();'),
  'onPageEnd 首帧 about:blank 结束后再 loadDoc');
ok(bodySrc.includes('private initialPageReady: boolean = false;'),
  '存在 initialPageReady 首帧标志');
ok(/private loadDoc\(\): void \{[\s\S]*?if \(!this\.controllerAttached \|\| this\.docHtml === ''\) \{\s*return;\s*\}/.test(bodySrc),
  'loadDoc 在 controllerAttached=false 时直接返回（绑定前不调用 loadData）');
ok(/private loadDoc\(\): void \{[\s\S]*?this\.controller\.loadData\(/.test(bodySrc),
  'loadData 调用位于 loadDoc 内');

// 2.4 统一 applyDoc：aboutToAppear / message / allowImages / loadImages 完成均重载
ok(/private applyDoc\(html: string\): void \{[\s\S]*?this\.docHtml = html;[\s\S]*?this\.loadDoc\(\);/.test(bodySrc),
  'applyDoc 更新 docHtml 后调用 loadDoc（统一入口）');
const appearMatch = bodySrc.match(/aboutToAppear\(\): void \{[\s\S]*?\n  \}/);
ok(appearMatch !== null && appearMatch[0].includes('this.applyDoc(this.composeDoc(false));'),
  'aboutToAppear 经 applyDoc 装载初始文档');
const msgMatch = bodySrc.match(/@Monitor\('message'\)\s*\n\s*onMessageChanged\(\): void \{[\s\S]*?\n  \}/);
ok(msgMatch !== null && msgMatch[0].includes('this.applyDoc(this.composeDoc(this.allowImages));'),
  'message 变更触发 applyDoc 重载');
const allowMatch = bodySrc.match(/@Monitor\('allowImages'\)\s*\n\s*onAllowImagesChanged\(\): void \{[\s\S]*?\n  \}/);
ok(allowMatch !== null && allowMatch[0].includes('this.applyDoc(this.composeDoc(false));'),
  'allowImages 关闭触发 applyDoc 重载（清除图片）');
ok(allowMatch !== null && allowMatch[0].includes('this.loadImages();'),
  'allowImages 打开触发 loadImages');
ok(/private async loadImages\(\): Promise<void> \{[\s\S]*?this\.applyDoc\(this\.composeDoc\(true\)\);[\s\S]*?\n  \}/.test(bodySrc),
  'loadImages 完成触发 applyDoc(composeDoc(true)) 重载');
ok(/private async loadImages\(\): Promise<void> \{[\s\S]*?if \(urls\.length === 0\) \{[\s\S]*?this\.applyDoc\(this\.composeDoc\(false\)\);/.test(bodySrc),
  'loadImages 无远程图时也经 applyDoc 重载');
ok(bodySrc.includes('private loadGen: number = 0;') && bodySrc.includes('if (gen !== this.loadGen)'),
  'loadGen 防止切换邮件后旧取图任务写入/重载陈旧文档');

// 2.5 onLoadIntercept 不再无条件 true，只拦非 about:blank/data: 文档
const interceptMatch = bodySrc.match(/\.onLoadIntercept\(\(event\) => \{[\s\S]*?\}\)/);
ok(interceptMatch !== null, '存在 .onLoadIntercept 回调');
ok(interceptMatch !== null && !/return\s+true\s*;/.test(interceptMatch[0]),
  'onLoadIntercept 不再无条件 return true（负向断言）');
ok(interceptMatch !== null && interceptMatch[0].includes('shouldBlockDocNavigation(event.data.getRequestUrl())'),
  'onLoadIntercept 经 shouldBlockDocNavigation 按 URL 判定');
ok(paneSrc.includes("import { shouldBlockDocNavigation } from '../commons/reader/ReaderHtmlLogic';"),
  'ReadPanes 引入 ReaderHtmlLogic.shouldBlockDocNavigation');

// 2.6 主文档加载失败回落 bodyText，子资源错误不误触发
const errorMatch = bodySrc.match(/\.onErrorReceive\(\(event\) => \{[\s\S]*?\}\)/);
ok(errorMatch !== null, '存在 .onErrorReceive 回调');
ok(errorMatch !== null && /if \(!event\.request\.isMainFrame\(\)\) \{\s*return;\s*\}/.test(errorMatch[0]),
  'onErrorReceive 仅主文档错误处理（非主帧直接 return）');
ok(errorMatch !== null && errorMatch[0].includes('this.fallbackToText = true;'),
  '主文档错误置 fallbackToText=true');
ok(/if \(this\.message !== null && this\.message\.safeHtml !== null && this\.message\.safeHtml !== ''\s*\n\s*&& !this\.fallbackToText\)/.test(bodySrc),
  'fallbackToText 时 HTML 渲染分支让位纯文本分支');
ok(bodySrc.includes('this.message.pgpBodyText !== null ? this.message.pgpBodyText : this.message.bodyText'),
  '回落分支渲染 pgpBodyText / bodyText');

// 2.7 禁用清单与 相关改进 布局口径保持
for (const attr of [
  '.javaScriptAccess(false)',
  '.fileAccess(false)',
  '.databaseAccess(false)',
  '.domStorageAccess(false)',
  '.onlineImageAccess(false)',
  '.mixedMode(MixedMode.None)',
]) {
  ok(bodySrc.includes(attr), `保留 Web 禁用属性 ${attr}`);
}
ok(bodySrc.includes('.layoutMode(WebLayoutMode.FIT_CONTENT)'), '保留 FIT_CONTENT 自适应高度');

// 2.8 顶层注释同步说明 loadData 口径
ok(!paneSrc.includes('Web 组件渲染'), '旧注释「Web 组件直接渲染 raw HTML」已更新');

console.log(`\nREADER-HTML-TEST-RESULT=${fail === 0 ? 'PASS' : 'FAIL'} pass=${pass} fail=${fail}`);
process.exit(fail === 0 ? 0 : 1);
