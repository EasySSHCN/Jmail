// diag-css-leak.mjs —— 真实库实证：NamePool 邮件 body_text 形态分析（R-20261204-007 硬性要求）
import Database from "better-sqlite3";

const dbPath = "B:/Users/ZhenAn/Documents/deepseek-harness/default-workspace/Jmail/core/tests/fixtures/real-snapshot-w13/jmail.db";
const db = new Database(dbPath, { readonly: true, fileMustExist: true });

// ① NamePool 目标邮件（含 CSS 泄漏的样本）
const rows = db.prepare(`
  SELECT m.id, m.thread_id, m.subject, length(m.body_text) AS blen,
         substr(m.body_text, 1, 600) AS head600,
         m.fetch_state, m.orphaned
  FROM message m WHERE m.subject LIKE '%域名%' LIMIT 3
`).all();

for (const r of rows) {
  console.log("=".repeat(70));
  console.log(`id=${r.id} thread=${r.thread_id} len=${r.blen} fetch=${r.fetch_state} orphaned=${r.orphaned}`);
  console.log(`subject: ${r.subject}`);
  console.log(`body_text 前 600 字:\n${r.head600}`);
}

// ② CSS 泄漏形态统计：body_text 含 CSS 特征（:root / a:link / background-color）的邮件数
const cssForms = db.prepare(`
  SELECT
    COUNT(*) AS total,
    SUM(CASE WHEN body_text LIKE '%:root%' THEN 1 ELSE 0 END) AS withRoot,
    SUM(CASE WHEN body_text LIKE '%a:link%' THEN 1 ELSE 0 END) AS withALink,
    SUM(CASE WHEN body_text LIKE '%background-color%' THEN 1 ELSE 0 END) AS withBgColor,
    SUM(CASE WHEN body_text LIKE '%<!DOCTYPE%' OR body_text LIKE '%<html%' THEN 1 ELSE 0 END) AS withHtmlTag,
    SUM(CASE WHEN body_text LIKE '%{%' THEN 1 ELSE 0 END) AS withBrace
  FROM message WHERE fetch_state IN ('full','snippet') OR 1=1
`).get();
console.log("=".repeat(70));
console.log("全库 body_text CSS 特征统计:", JSON.stringify(cssForms, null, 2));

// ③ 粘连形态样本（:rootbody,a:link 无空格——YG 截图所见形态）
const glued = db.prepare(`
  SELECT id, subject, substr(body_text, 1, 200) AS head200
  FROM message WHERE body_text LIKE '%:rootbody%' LIMIT 2
`).all();
console.log("=".repeat(70));
console.log(`粘连形态样本（:rootbody）: ${glued.length} 封`);
for (const g of glued) {
  console.log(`  id=${g.id} subject=${g.subject}`);
  console.log(`  head200: ${g.head200}`);
}
db.close();
