# fix-hooks.ps1 —— ReaderPane hooks 移位修复（R-20261204-004 返工）
# 按行号精确操作：L455-485（远程图片块含两个违规 hooks）移至条件 return 之前并安全化
$ErrorActionPreference = 'Stop'
$f = 'B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\windows\src\src\components\ReaderPane.tsx'
$t = [System.IO.File]::ReadAllText($f, [System.Text.Encoding]::UTF8)
$lines = [System.Collections.Generic.List[string]]::new($t -split "`r?`n")

# 定位（0-based）
$startIdx = -1
$endIdx = -1
for ($i = 0; $i -lt $lines.Count; $i++) {
  if ($lines[$i] -match 'W15 R-W4#4') { $startIdx = $i; break }
}
for ($i = $startIdx + 1; $i -lt $lines.Count; $i++) {
  if ($lines[$i] -match '^\s*\}, \[hasRemoteImg, domainAllowed\]\);') { $endIdx = $i; break }
}
if ($startIdx -lt 0 -or $endIdx -lt 0) { throw "锚点未找到: start=$startIdx end=$endIdx" }
Write-Output ("原块: L" + ($startIdx + 1) + " ~ L" + ($endIdx + 1) + "（" + ($endIdx - $startIdx + 1) + " 行）")

# 构造安全化新块（mv 可空；hooks 全部位于条件 return 之前）
$newBlock = [System.Collections.Generic.List[string]]::new()
$newBlock.Add('  // ── W15 R-W4#4：远程图片（默认阻断 + 单封「显示图片」 + 发件域白名单自动）──')
$newBlock.Add('  // W13 R-20261204-004 返工：hooks 移至条件 return 之前（React #310 hooks 数量一致性——')
$newBlock.Add('  // 旧版两 hooks 位于 messageLoading/!mv 提前 return 之后，empty→有邮件态切换时')
$newBlock.Add('  // hooks 数量 +2 → React #310 整树卸载白屏）')
$newBlock.Add('  const senderDomain = (extractAddress(mv?.record.fromText ?? "").split("@")[1] ?? "").toLowerCase();')
$newBlock.Add('  const safeHtmlCur = mv?.safeHtml ?? "";')
$newBlock.Add('  const hasRemoteImg = safeHtmlCur !== "" && /data-jurl="/i.test(safeHtmlCur);')
$newBlock.Add('  const domainAllowed = !!senderDomain && s.senderDomainAllowed(senderDomain);')
$newBlock.Add('  const loadImages = React.useCallback(async () => {')
$newBlock.Add('    const cur = mv?.safeHtml ?? "";')
$newBlock.Add('    if (cur === "") {')
$newBlock.Add('      setImageNote(true);')
$newBlock.Add('      return;')
$newBlock.Add('    }')
$newBlock.Add('    if (!/data-jurl="/i.test(cur)) {')
$newBlock.Add('      setImageNote(true);')
$newBlock.Add('      return;')
$newBlock.Add('    }')
$newBlock.Add('    setImgBusy(true);')
$newBlock.Add('    const html = await materializeImages(cur, async (u) => {')
$newBlock.Add('      try {')
$newBlock.Add('        const r = await api.fetchRemoteImage(u);')
$newBlock.Add('        return r.hash;')
$newBlock.Add('      } catch {')
$newBlock.Add('        return null;')
$newBlock.Add('      }')
$newBlock.Add('    });')
$newBlock.Add('    setHtmlImgs(html);')
$newBlock.Add('    setImgBusy(false);')
$newBlock.Add('    // eslint-disable-next-line react-hooks/exhaustive-deps')
$newBlock.Add('  }, [mv?.safeHtml]);')
$newBlock.Add('  // 白名单域自动加载（07 §13：按发件域 opt-in）')
$newBlock.Add('  React.useEffect(() => {')
$newBlock.Add('    if (hasRemoteImg && domainAllowed) void loadImages();')
$newBlock.Add('    // eslint-disable-next-line react-hooks/exhaustive-deps')
$newBlock.Add('  }, [hasRemoteImg, domainAllowed]);')

# 原位删除 + 新位插入（保持行序：先删后插以索引不漂移——从后往前）
$lines.RemoveRange($startIdx, $endIdx - $startIdx + 1)
# 插入位置：原 startIdx 位置（即现在的条件 return 之前——startIdx 行原为块首注释，
# 删除后该位置是 `if (s.messageLoading)` 行——新块插在其前面
$insertAt = $startIdx
$lines.InsertRange($insertAt, [System.Collections.Generic.List[string]]($newBlock))

[System.IO.File]::WriteAllText($f, ($lines -join "`r`n") + "`r`n", (New-Object System.Text.UTF8Encoding $false))
Write-Output ("修复后行数: " + $lines.Count)

# 验证：hooks 全部位于第一个条件 return 之前
$t2 = [System.IO.File]::ReadAllText($f, [System.Text.Encoding]::UTF8)
$l2 = $t2 -split "`r?`n"
$firstReturn = -1
$viol = @()
for ($i = 0; $i -lt $l2.Count; $i++) {
  if ($l2[$i] -match 'if \(s\.messageLoading\)') { $firstReturn = $i; continue }
  if ($firstReturn -ge 0 -and $l2[$i] -match 'React\.use(Callback|Effect|Memo|State|Ref)\(') { $viol += ("L" + ($i + 1) + ": " + $l2[$i].Trim()) }
}
if ($viol.Count -eq 0) { Write-Output "验证 ✓：条件 return 之后零 hooks" } else { Write-Output ("✗ 条件 return 之后仍有 hooks:"); $viol }
Write-Output ("loadImages 定义行: " + (($l2 | Select-String -Pattern 'const loadImages' | Select-Object -First 1).LineNumber) + "（应 < 条件 return 行 " + ($firstReturn + 1) + "）")
