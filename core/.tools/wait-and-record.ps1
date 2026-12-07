# wait-and-record.ps1 - wait for YG idle (>=115s), then record 1161x778 anim, build, deploy v196
$ErrorActionPreference = 'Continue'
$tools = 'B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail\core\.tools'
$repo = 'B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail'
$key = 'P:\Program Files (x86)\EasySSH\keys\id_ed25519_easyssh'

Add-Type -Namespace Win32 -Name UInput -MemberDefinition @"
[DllImport("user32.dll")] public static extern bool GetLastInputInfo(ref LASTINPUTINFO plii);
public struct LASTINPUTINFO { public uint cbSize; public uint dwTime; }
"@

function Get-IdleSeconds {
  $lii = New-Object Win32.UInput+LASTINPUTINFO
  $lii.cbSize = [System.Runtime.InteropServices.Marshal]::SizeOf($lii)
  [Win32.UInput]::GetLastInputInfo([ref]$lii) | Out-Null
  return [int](([System.Environment]::TickCount - $lii.dwTime) / 1000)
}

# Phase 1: wait for idle >= 115s (max 12 min wait)
Write-Output '=== Phase 1: waiting for idle >= 115s (max 12min) ==='
$deadline = (Get-Date).AddMinutes(12)
$idle = 0
while ((Get-Date) -lt $deadline) {
  $idle = Get-IdleSeconds
  Write-Output ("idle={0}s" -f $idle)
  if ($idle -ge 115) { break }
  Start-Sleep -Seconds 15
}
if ($idle -lt 115) { Write-Output 'FAIL_IDLE_TIMEOUT'; exit 1 }
Write-Output 'IDLE_OK - starting record'

# Phase 2: record (anim.ps1 has its own gate too)
Write-Output '=== Phase 2: record frames ==='
& powershell -NoProfile -ExecutionPolicy Bypass -File "$tools\m1w20-anim.ps1" 2>&1 | Select-Object -Last 12
$rc = $LASTEXITCODE
Write-Output ("anim exit=" + $rc)
if ($rc -ne 0) { Write-Output 'FAIL_RECORD'; exit 1 }

# Phase 3: build animated webp
Write-Output '=== Phase 3: build animated webp ==='
$py = & python "$tools\m1w20-anim-build.py" 2>&1
Write-Output $py
Write-Output ("build exit=" + $LASTEXITCODE)
if ($LASTEXITCODE -ne 0) { Write-Output 'FAIL_BUILD'; exit 1 }

# Phase 4: version bump v195 -> v196
Write-Output '=== Phase 4: version bump v196 ==='
$changed = 0
Get-ChildItem "$repo\website" -Filter '*.html' -File | ForEach-Object {
  $t = [System.IO.File]::ReadAllText($_.FullName, [System.Text.Encoding]::UTF8)
  if ($t -match '\?v=195') {
    $t = $t -replace '\?v=195', '?v=196'
    [System.IO.File]::WriteAllText($_.FullName, $t, (New-Object System.Text.UTF8Encoding $false))
    $changed++
  }
}
Write-Output ("html bumped: " + $changed)

# Phase 5: deploy
Write-Output '=== Phase 5: deploy ==='
& scp.exe -i $key -o StrictHostKeyChecking=accept-new "$repo\website\assets\app-light.webp" "$repo\website\assets\app-dark.webp" "root@198.2.231.95:/www/wwwroot/jmail.cn/assets/" 2>&1 | Out-Null
Write-Output ("webp scp exit=" + $LASTEXITCODE)
& scp.exe -i $key -o StrictHostKeyChecking=accept-new "$repo\website\index.html" "$repo\website\download.html" "$repo\website\docs.html" "$repo\website\feedback.html" "$repo\website\announcement.html" "$repo\website\privacy.html" "root@198.2.231.95:/www/wwwroot/jmail.cn/" 2>&1 | Out-Null
Write-Output ("html scp exit=" + $LASTEXITCODE)

# Phase 6: verify
Write-Output '=== Phase 6: verify ==='
foreach ($u in 'https://jmail.cn/assets/app-light.webp?v=196','https://jmail.cn/assets/app-dark.webp?v=196','https://jmail.cn/') {
  try {
    $r = Invoke-WebRequest -Uri $u -Method GET -TimeoutSec 15 -UseBasicParsing -ErrorAction Stop
    Write-Output ("$u -> " + $r.StatusCode + " len=" + $r.Content.Length)
  } catch { Write-Output ("$u -> FAIL " + $_.Exception.Message.Substring(0, [math]::Min(60, $_.Exception.Message.Length))) }
}
Write-Output 'DEPLOY_CHAIN_COMPLETE'
