// check-website-download.mjs — 官网 download.html 静态检查（HTML 配平 / 救生包入口 / i18n 键三语齐全 / token JS 放行 .cmd）
// 用法：node scripts/check-website-download.mjs
// 退出码：0 PASS；1 FAIL（明细逐条打印 DOWNLOAD-PAGE-DIFF）
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const websiteDir = path.join(repoRoot, "website");
const htmlPath = path.join(websiteDir, "download.html");
const i18nPath = path.join(websiteDir, "assets", "i18n.js");
const tokenJsPath = path.join(websiteDir, "assets", "dl-token.js");
const diffs = [];
const notes = [];

const html = fs.readFileSync(htmlPath, "utf8");

// ---------- 1. HTML 配平 ----------
let src = html.replace(/<!--[\s\S]*?-->/g, "");
src = src.replace(/<script\b[^>]*>[\s\S]*?<\/script\s*>/gi, "<script></script>");
src = src.replace(/<style\b[^>]*>[\s\S]*?<\/style\s*>/gi, "<style></style>");
const voidTags = new Set(["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr"]);
const stack = [];
const tagRe = /<\s*(\/?)\s*([a-zA-Z][a-zA-Z0-9-]*)\b([^>]*)>/g;
let m;
let openCount = 0;
while ((m = tagRe.exec(src))) {
  const closing = m[1] === "/";
  const name = m[2].toLowerCase();
  const attrs = m[3] || "";
  if (!closing) {
    openCount++;
    if (voidTags.has(name) || /\/\s*$/.test(attrs)) continue;
    stack.push(name);
  } else {
    if (!stack.length) { diffs.push(`HTML: unexpected </${name}>`); continue; }
    const top = stack.pop();
    if (top !== name) diffs.push(`HTML: mismatch expected </${top}> got </${name}>`);
  }
}
if (stack.length) diffs.push("HTML: unclosed tags: " + stack.join(", "));
notes.push(`html tags opened=${openCount} balanced=${stack.length === 0 && diffs.length === 0}`);

// ---------- 2. 救生包入口 ----------
const requiredSnippets = [
  'id="upgrade-fix"',
  'data-dl-file="Jmail-Upgrade-Fix.cmd"',
  'data-dl-file="Jmail-0.8.17.exe"',
  'data-i18n="dl.fix.h2"',
];
for (const s of requiredSnippets) {
  if (!html.includes(s)) diffs.push(`HTML: missing ${s}`);
}
if (!/assets\/dl-token\.js\?v=/.test(html)) diffs.push("HTML: missing dl-token.js script tag");
if (!/assets\/i18n\.js\?v=/.test(html)) diffs.push("HTML: missing i18n.js script tag");

// ---------- 3. i18n 键三语齐全 ----------
const i18n = fs.readFileSync(i18nPath, "utf8");
const i18nKeysInHtml = new Set();
for (const mm of html.matchAll(/data-i18n(?:-html)?="([^"]+)"/g)) i18nKeysInHtml.add(mm[1]);
const expectedFixKeys = [
  "dl.fix.h2", "dl.fix.lead", "dl.fix.helper.h3", "dl.fix.helper.p", "dl.fix.helper.btn",
  "dl.fix.helper.note", "dl.fix.manual.h3", "dl.fix.manual.p", "dl.fix.manual.btn", "dl.fix.manual.note",
];
for (const key of expectedFixKeys) {
  if (!i18nKeysInHtml.has(key)) diffs.push(`HTML: key not referenced in page: ${key}`);
}
for (const key of i18nKeysInHtml) {
  if (!key.startsWith("dl.fix.")) continue;
  const esc = key.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const lineRe = new RegExp(`^\\s*"${esc}":\\s*\\{([^\\n]*)\\},?\\s*$`, "m");
  const hit = i18n.match(lineRe);
  if (!hit) { diffs.push(`i18n: missing key ${key}`); continue; }
  const body = hit[1];
  for (const lang of ["zh:", "hant:", "en:"]) {
    if (!body.includes(lang)) diffs.push(`i18n: ${key} missing ${lang}`);
  }
}
notes.push(`i18n dl.fix keys referenced=${expectedFixKeys.filter((k) => i18nKeysInHtml.has(k)).length}/${expectedFixKeys.length}`);

// ---------- 4. token JS 放行救生包 .cmd ----------
const tokenJs = fs.readFileSync(tokenJsPath, "utf8");
const filenameRe = /^Jmail-.+\.(exe|apk|hap|cmd)$/;
if (!filenameRe.test("Jmail-Upgrade-Fix.cmd")) diffs.push("dl-token.js: filename regex does not accept .cmd");
if (!tokenJs.includes("/^Jmail-.+\\.(exe|apk|hap|cmd)$/")) diffs.push("dl-token.js: regex not updated to allow cmd");
if (!filenameRe.test("Jmail-0.8.17.exe")) diffs.push("dl-token.js: regex broke exe acceptance");

// ---------- 结果 ----------
for (const n of notes) console.log("NOTE " + n);
for (const d of diffs) console.log("DOWNLOAD-PAGE-DIFF " + d);
if (diffs.length === 0) {
  console.log("DOWNLOAD-PAGE-CHECK: PASS");
  process.exit(0);
}
console.log(`DOWNLOAD-PAGE-CHECK: FAIL diffs=${diffs.length}`);
process.exit(1);
