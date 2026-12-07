# fix-cargo.ps1 —— 重排 core/Cargo.toml 结构（members 归位 [workspace] 段）
# lead 修复脚本 · 2026-12-04 · 一次性维护操作
$ErrorActionPreference = 'Stop'
$ct = 'B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\core\Cargo.toml'
$t = [System.IO.File]::ReadAllText($ct, [System.Text.Encoding]::UTF8)
$lines = $t -split "`r?`n"
Write-Output ("修复前行数: " + $lines.Count)

# 找到 [workspace.dependencies] 行号（尾部锚点）
$depIdx = -1
for ($i = 0; $i -lt $lines.Count; $i++) {
  if ($lines[$i] -match '^\[workspace\.dependencies\]') { $depIdx = $i; break }
}
Write-Output ("[workspace.dependencies] 在 L" + ($depIdx + 1))

# 重建：头（注释2 + [workspace] + resolver + members10）+ [workspace.package](version/edition) + 尾部自 dependencies 起
$head = @(
  '# Jmail（捷妹儿）共享核心 workspace —— 唯一数据真源（D-01/D-02）',
  '# 版本唯一对齐 windows/src-tauri/tauri.conf.json（AGENTS.md 红线 5 / verify-version-sync.ps1）',
  '[workspace]',
  'resolver = "2"',
  'members = [',
  '    "crates/jmail-model",',
  '    "crates/jmail-api",',
  '    "crates/jmail-store",',
  '    "crates/jmail-sync",',
  '    "crates/jmail-protocol",',
  '    "crates/jmail-mail",',
  '    "crates/jmail-search",',
  '    "crates/jmail-rules",',
  '    "crates/jmail-crypto",',
  '    "crates/jmail-platform",',
  ']',
  '',
  '[workspace.package]',
  'version = "0.1.1"',
  'edition = "2021"',
  ''
)
$tail = @()
if ($depIdx -ge 0) { $tail = $lines[$depIdx..($lines.Count - 1)] }
$sep = [string]::Empty
$parts = @($head, $tail)
$newText = [string]::Join("`r`n`r`n", $parts)

[System.IO.File]::WriteAllText($ct, $newText, (New-Object System.Text.UTF8Encoding $true))
Write-Output '已写回（UTF-8）'

# 复验
Set-Location 'B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\core'
$meta = cargo metadata --no-deps --format-version 1 2>$null | ConvertFrom-Json
Write-Output ("cargo metadata exit=" + $LASTEXITCODE)
Write-Output ("members: " + $meta.workspace_members.Count)
$api = $meta.packages | Where-Object { $_.name -eq 'jmail-api' }
Write-Output ("jmail-api version: " + $api.version)
