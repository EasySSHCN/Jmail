# gh-push-retry.ps1 -- retry "git push origin main/tag" until github.com:443 responds.
# ASCII-only (no BOM requirement under PowerShell 5.1). Logs to logs\gh-push-retry.log.
param(
    [string]$Repo = 'B:\Users\ZhenAn\Documents\deepseek-harness\default-workspace\Jmail',
    [string]$Tag = 'v0.8.2',
    [int]$Attempts = 14,
    [int]$SleepSeconds = 60
)
$log = Join-Path $Repo 'logs\gh-push-retry.log'
function W([string]$m) {
    $line = "[" + (Get-Date -Format 'HH:mm:ss') + "] " + $m
    Add-Content -Path $log -Value $line -Encoding UTF8
    Write-Output $line
}
W "START tag=$Tag attempts=$Attempts sleep=$SleepSeconds"
Push-Location $Repo
$okMain = $false
$okTag = $false
for ($i = 1; $i -le $Attempts; $i++) {
    if (-not $okMain) {
        $o = & git push origin main 2>&1
        if ($LASTEXITCODE -eq 0) { $okMain = $true; W "attempt ${i}: main PUSHED" } else { W ("attempt ${i}: main fail -> " + (($o | Select-Object -Last 1) -replace '\s+', ' ')) }
    }
    if ($okMain -and -not $okTag) {
        $o = & git push origin $Tag 2>&1
        if ($LASTEXITCODE -eq 0) { $okTag = $true; W "attempt ${i}: tag PUSHED" } else { W ("attempt ${i}: tag fail -> " + (($o | Select-Object -Last 1) -replace '\s+', ' ')) }
    }
    if ($okMain -and $okTag) { break }
    Start-Sleep -Seconds $SleepSeconds
}
Pop-Location
if ($okMain -and $okTag) { W "RESULT=PASS"; exit 0 }
W ("RESULT=FAIL main=$okMain tag=$okTag")
exit 1
