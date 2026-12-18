param(
    [Parameter(Mandatory=$true)][string]$Target,
    [Parameter(Mandatory=$true)][string]$Ready,
    [Parameter(Mandatory=$true)][string]$Go,
    [Parameter(Mandatory=$true)][string]$Log
)
$a = (Get-Item -LiteralPath $Target).VersionInfo.FileVersion
Set-Content -LiteralPath $Log -Value ('before=' + $a) -Encoding ASCII
Set-Content -LiteralPath $Ready -Value 'ready' -Encoding ASCII
$deadline = (Get-Date).AddSeconds(30)
while (-not (Test-Path -LiteralPath $Go)) {
    if ((Get-Date) -gt $deadline) { break }
    Start-Sleep -Milliseconds 50
}
$b = (Get-Item -LiteralPath $Target).VersionInfo.FileVersion
Add-Content -LiteralPath $Log -Value ('after=' + $b) -Encoding ASCII
