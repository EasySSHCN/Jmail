// Jmail M1-W13 移动端图标工程化 —— 多尺寸渲染（R-20261204-029）
// 源语义（W9 v1.2 定格在案）：LOGO1 红板白 J = logo-z12-inv.svg（移动端/应用图标权威）；
// 官网 favicon 族与现有 favicon.png 同板 = logo-z12.svg（白板红 J，ADR v0.1z 建议口径）。
// 产物先落本目录 out-icons/，由调用方拷入目标（占位替换）。
const { Resvg } = require('@resvg/resvg-js');
const fs = require('fs');
const path = require('path');

const LOGO_DIR = path.resolve(__dirname, '..');
const OUT = path.join(__dirname, 'out-icons');
const read = (p) => fs.readFileSync(p, 'utf8');

const z12inv = read(path.join(LOGO_DIR, 'logo-z12-inv.svg')); // = canonical LOGO1
const z12 = read(path.join(LOGO_DIR, 'logo-z12.svg'));        // 官网 favicon 现行板

// 圆裁剪版：剥外层 <svg>，包 clipPath 正圆（cx256 cy256 r256）
const inner = z12inv.match(/<svg[^>]*>([\s\S]*)<\/svg>/)[1];
const z12invRound = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512">
<defs><clipPath id="jm-round"><circle cx="256" cy="256" r="256"/></clipPath></defs>
<g clip-path="url(#jm-round)">${inner}</g>
</svg>`;

const renderTo = (svgText, outPath, size) => {
  fs.mkdirSync(path.dirname(outPath), { recursive: true });
  const resvg = new Resvg(svgText, { fitTo: { mode: 'width', value: size } });
  const canvas = resvg.render();
  const png = canvas.asPng();
  fs.writeFileSync(outPath, png);
  console.log(`${path.relative(__dirname, outPath)}  ${canvas.width}x${canvas.height}  ${png.length}B`);
};

const jobs = [
  // Android 五密度 ic_launcher（LOGO1 红板白 J）
  ...[[48, 'mdpi'], [72, 'hdpi'], [96, 'xhdpi'], [144, 'xxhdpi'], [192, 'xxxhdpi']].map(
    ([s, d]) => [z12inv, path.join(OUT, 'android', `mipmap-${d}`, 'ic_launcher.png'), s]),
  // Android round 变体（静态圆裁剪，可选备用资产）
  ...[[48, 'mdpi'], [72, 'hdpi'], [96, 'xhdpi'], [144, 'xxhdpi'], [192, 'xxxhdpi']].map(
    ([s, d]) => [z12invRound, path.join(OUT, 'android', `mipmap-${d}`, 'ic_launcher_round.png'), s]),
  // 鸿蒙：AppScope app_icon（216）+ entry icon（96）
  [z12inv, path.join(OUT, 'harmony', 'app_icon.png'), 216],
  [z12inv, path.join(OUT, 'harmony', 'entry_icon.png'), 96],
  // 官网 favicon 族（白板红 J，与现有 favicon.png 同板）
  [z12, path.join(OUT, 'website', 'favicon-16.png'), 16],
  [z12, path.join(OUT, 'website', 'favicon-32.png'), 32],
  [z12, path.join(OUT, 'website', 'favicon-48.png'), 48],
  [z12, path.join(OUT, 'website', 'apple-touch-icon.png'), 180],
];

for (const [svg, out, size] of jobs) renderTo(svg, out, size);
console.log('DONE');
