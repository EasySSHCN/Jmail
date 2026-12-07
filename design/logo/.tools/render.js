// Jmail LOGO 渲染脚本 —— @resvg/resvg-js
// 2026-12-04 YG 指令清理后：仅保留四案（A / F1 / Z12 / Z12-INV）
// 历史：F 定稿已应用产品四处（源文件按同指令删除，可经 git 历史恢复）
const { Resvg } = require('@resvg/resvg-js');
const fs = require('fs');
const path = require('path');

const LOGO_DIR = path.resolve(__dirname, '..');
const PREVIEW_DIR = path.join(LOGO_DIR, 'preview');
if (!fs.existsSync(PREVIEW_DIR)) fs.mkdirSync(PREVIEW_DIR, { recursive: true });

const renderTo = (svgPath, outPath, size) => {
  const svg = fs.readFileSync(svgPath, 'utf8');
  const resvg = new Resvg(svg, { fitTo: { mode: 'width', value: size } });
  const png = resvg.render().asPng();
  fs.writeFileSync(outPath, png);
  const dim = resvg.render();
  console.log(`${outPath}  ${dim.width}x${dim.height}  ${png.length} bytes`);
};

const jobs = [
  { main: 'logo-a.svg', small: null, base: 'logo-a' },
  { main: 'logo-f1.svg', small: null, base: 'logo-f1' },
  { main: 'logo-z12.svg', small: null, base: 'logo-z12' },
  { main: 'logo-z12-inv.svg', small: null, base: 'logo-z12-inv' },
];

for (const job of jobs) {
  renderTo(path.join(LOGO_DIR, job.main), path.join(PREVIEW_DIR, `${job.base}.png`), 512);
  renderTo(job.small || path.join(LOGO_DIR, job.main), path.join(PREVIEW_DIR, `${job.base}-16.png`), 16);
}
console.log('DONE');
