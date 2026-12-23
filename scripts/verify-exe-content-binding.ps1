# verify-exe-content-binding.ps1 —— P0 2026-12-22（R-20261222-001）
# 发布件前端内容绑定门禁：解包 Tauri 发布 exe 内嵌前端资产（brotli/gzip），
# 断言关键前端串命中（x-jmail-threads / threadGroupOn / move 相关串），
# 并用对照词（raw Rust 串 + 解包 JS 必现串）证明扫描方法有效。
#
# 用法：
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-exe-content-binding.ps1
#   （可选 -ExePath <路径> -OutDir <解包输出目录>）
# 退出码：0=PASS  1=FAIL  2=环境/输入错误
param()

$ErrorActionPreference = 'Stop'

# $PSScriptRoot 不用于参数默认值（Jmail AGENTS §7 铁律）——脚本体内解析

$script:root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$ExePath = Join-Path $script:root 'releases\v0.8.23\Jmail-0.8.23.exe'
$OutDir  = Join-Path $script:root 'evidence\exe-content-binding-0823'

# 关键前端串（每项需 ≥1 命中）：拖拽 MIME / 会话分组开关 / move 相关 toast·串
$keywords    = @('x-jmail-threads', 'threadGroupOn', 'moveSelected', 'toast.moveDone', 'folder.movePartial', 'moveAskThreadId', 'folder.moveResync', 'moveNoTarget')
# raw 对照词（Rust 侧命令注册串，未压缩区，必现——证明读到了正确的 exe）
$rawControls = @('move_messages', 'list_threads_flat')
# 解包对照词（前端 JS/HTML 必现串——证明解包方法有效，0 命中即解包失败）
$extractControls = @('document.createElement', 'import')

if (-not (Test-Path $ExePath)) {
    Write-Output ("EXE-BINDING=FAIL(exe-missing) path={0}" -f $ExePath)
    exit 2
}
$sha = (Get-FileHash -Path $ExePath -Algorithm SHA256).Hash.ToLowerInvariant()
$size = (Get-Item -LiteralPath $ExePath).Length
Write-Output ("EXE sha256={0} size={1}" -f $sha, $size)

# ── 解包（node 内联脚本 → 临时 .mjs → 执行）──────────────────────────────────
$nodeScript = @'
import fs from "node:fs";
import zlib from "node:zlib";
const [exePath, outDir] = process.argv.slice(2);
const buf = fs.readFileSync(exePath);
fs.mkdirSync(outDir, { recursive: true });

const printable = (b) => {
  let ok = 0;
  const step = Math.max(1, Math.floor(b.length / 4096));
  let n = 0;
  for (let i = 0; i < b.length; i += step) { const c = b[i]; n++; if ((c >= 0x20 && c <= 0x7e) || c === 9 || c === 10 || c === 13) ok++; }
  return ok / Math.max(1, n);
};

const assets = []; // { path, offset, len }
const seen = new Set();

function tryBrotli(off, tag) {
  if (off < 0 || off >= buf.length) return;
  // v4-r2 20261222：完整 brotli 流在 fin:false 下可能抛 EOF——两种 fin 都试（先 fin:true）；
  // printable 阈值 0.9→0.85（main bundle 含多字节字符时 printable 可低至 0.89）。
  for (const fin of [true, false]) {
    try {
      const d = zlib.brotliDecompressSync(buf.subarray(off), { fin });
      if (d.length > 150 && printable(d) > 0.85) {
        const key = tag;
        if (!seen.has(key)) { seen.add(key); assets.push({ path: tag, offset: off, data: d }); }
        return true;
      }
    } catch {}
  }
  return false;
}
function tryGzip(off, tag) {
  if (off < 0 || off >= buf.length) return;
  try {
    const d = zlib.gunzipSync(buf.subarray(off));
    if (d.length > 150 && printable(d) > 0.9 && !seen.has(tag)) {
      seen.add(tag); assets.push({ path: tag, offset: off, data: d });
    }
  } catch {}
}

// 资产路径锚点：exe 内嵌资产表以 "/assets/xxx.js|css" / "/index.html" 明文路径为锚，
// 压缩内容紧随其后——在每个锚点后的小窗口内逐偏移尝试 brotli/gzip 解压。
const anchors = [];
const pat = /\/(assets\/[A-Za-z0-9._-]+\.(?:js|css)|index\.html)/g;
const latin = buf.toString("latin1");
let m;
while ((m = pat.exec(latin)) !== null) anchors.push({ path: m[1], at: m.index + m[0].length });

for (const a of anchors) {
  let done = false;
  for (let o = a.at; o <= a.at + 96 && !done; o++) {
    done = tryBrotli(o, a.path) || tryGzip(o, a.path);
  }
}

for (const a of assets) {
  const name = a.path.replace(/[\\/]/g, "__");
  fs.writeFileSync(`${outDir}/${name}`, a.data);
  console.log(`ASSET ${a.path} offset=${a.offset} bytes=${a.data.length}`);
}
console.log(`ASSET-COUNT ${assets.length}`);
'@

$vd = Join-Path $env:TEMP ('jmail-exe-binding-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $vd | Out-Null
$mjs = Join-Path $vd 'extract.mjs'
# 含中文 .ps1 必须带 BOM；临时 node 脚本无中文，直接 UTF8 无 BOM 写出
[IO.File]::WriteAllText($mjs, $nodeScript, (New-Object Text.UTF8Encoding($false)))

$nodeOut = & node $mjs $ExePath $OutDir 2>&1
$nodeRc = $LASTEXITCODE
Write-Output $nodeOut
Remove-Item $vd -Recurse -Force -ErrorAction SilentlyContinue
if ($nodeRc -ne 0) {
    Write-Output ("EXE-BINDING=FAIL(extract-rc={0})" -f $nodeRc)
    exit 2
}

# ── 汇总断言 ──────────────────────────────────────────────────────────────────
$assetCount = 0
$totalBytes = 0
foreach ($line in $nodeOut) {
    if ($line -like 'ASSET-COUNT *') { $assetCount = [int]($line -replace '^ASSET-COUNT\s+', '') }
    if ($line -like 'ASSET *bytes=*') { $totalBytes += [int]($line -replace '^.*bytes=', '') }
}
Write-Output ("EXTRACTED assets={0} totalBytes={1} outDir={2}" -f $assetCount, $totalBytes, $OutDir)

$fail = $false
if ($assetCount -lt 3) {
    Write-Output 'BINDING-FAIL 解包资产数过少（<3），解包方法无效'
    $fail = $true
}

# raw 对照词
$bytes = [IO.File]::ReadAllBytes($ExePath)
$latin = [Text.Encoding]::GetEncoding('ISO-8859-1').GetString($bytes)
foreach ($w in $rawControls) {
    $n = ([regex]::Matches($latin, [regex]::Escape($w))).Count
    Write-Output ("RAW-CONTROL {0} hits={1}" -f $w, $n)
    if ($n -lt 1) { Write-Output "BINDING-FAIL raw 对照词 0 命中：$w"; $fail = $true }
}

# 解包文本合并
$sb = New-Object Text.StringBuilder
Get-ChildItem -LiteralPath $OutDir -File | ForEach-Object {
    [void]$sb.Append([IO.File]::ReadAllText($_.FullName, [Text.Encoding]::GetEncoding('ISO-8859-1')))
}
$text = $sb.ToString()

# 解包对照词（证明解包有效）
foreach ($w in $extractControls) {
    $n = ([regex]::Matches($text, [regex]::Escape($w))).Count
    Write-Output ("EXTRACT-CONTROL {0} hits={1}" -f $w, $n)
    if ($n -lt 1) { Write-Output "BINDING-FAIL 解包对照词 0 命中：$w（解包失败或资产异常）"; $fail = $true }
}

# 关键前端串：x-jmail-threads / threadGroupOn 必须命中；move 相关串至少一项命中
$moveHits = 0
foreach ($w in $keywords) {
    $n = ([regex]::Matches($text, [regex]::Escape($w))).Count
    Write-Output ("KEYWORD {0} hits={1}" -f $w, $n)
    if ($w -eq 'x-jmail-threads' -and $n -lt 1) { Write-Output "BINDING-FAIL 关键串缺失：$w"; $fail = $true }
    if ($w -eq 'threadGroupOn' -and $n -lt 1) { Write-Output "BINDING-FAIL 关键串缺失：$w"; $fail = $true }
    if ($w -in @('moveSelected', 'toast.moveDone', 'folder.movePartial', 'moveAskThreadId', 'folder.moveResync', 'moveNoTarget') -and $n -ge 1) { $moveHits++ }
}
Write-Output ("MOVE-KEYWORDS-HIT {0}" -f $moveHits)
if ($moveHits -lt 1) { Write-Output 'BINDING-FAIL move 相关串 0 命中'; $fail = $true }

if ($fail) { Write-Output 'EXE-BINDING=FAIL'; exit 1 }
Write-Output 'EXE-BINDING=PASS'
exit 0
