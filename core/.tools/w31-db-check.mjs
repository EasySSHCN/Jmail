// w31-db-check.mjs — Jmail 项目负责人 副本库工具（node:sqlite 零依赖；DB=<DATA_DIR>/data-copy/jmail.db）
// 用法:
//   node w31-db-check.mjs schema                       # 列表结构+行数
//   node w31-db-check.mjs query <table> [limit]        # 抽样行
//   node w31-db-check.mjs sql <file.mjs-js>            # 执行任意脚本（导出 async run(db)）
//   node w31-db-check.mjs exec <SQL>                   # 直接执行 SQL（分号分隔）
import { DatabaseSync } from 'node:sqlite';

const DB = '<DATA_DIR>/data-copy/jmail.db';
const mode = process.argv[2] || 'schema';
const db = new DatabaseSync(DB); // 可读写；调用方自管事务

if (mode === 'schema') {
  const t = db.prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name").all();
  console.log('TABLES:', t.map(x => x.name).join(', '));
  for (const name of t.map(x => x.name)) {
    const c = db.prepare(`PRAGMA table_info(${name})`).all();
    const n = db.prepare(`SELECT COUNT(*) c FROM ${name}`).get().c;
    console.log(`-- ${name} (rows=${n}):`, c.map(x => x.name).join(','));
  }
} else if (mode === 'query') {
  const table = process.argv[3];
  const limit = Number(process.argv[4] || 5);
  const rows = db.prepare(`SELECT * FROM ${table} LIMIT ${limit}`).all();
  console.log(JSON.stringify(rows, null, 1));
} else if (mode === 'sql') {
  const file = process.argv[3];
  const mod = await import(file.startsWith('file:') ? file : 'file:///' + file.replace(/\\/g, '/'));
  await mod.run(db);
} else if (mode === 'exec') {
  db.exec(process.argv[3]);
  console.log('EXEC_OK');
}
db.close();
