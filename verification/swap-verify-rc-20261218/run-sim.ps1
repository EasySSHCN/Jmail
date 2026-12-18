param(
    [string]$Root = $PSScriptRoot
)
$ErrorActionPreference = 'Stop'
$csc = 'C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe'
if (-not (Test-Path -LiteralPath $csc)) { throw "csc not found: $csc" }
$src = Join-Path $Root 'holder.cs'
$buildOld = Join-Path $Root '_build\old'
$buildNew = Join-Path $Root '_build\new'
foreach ($d in @($buildOld, $buildNew)) { New-Item -ItemType Directory -Path $d -Force | Out-Null }
$oldCompiled = Join-Path $buildOld 'Jmail.exe'
$newCompiled = Join-Path $buildNew 'Jmail.exe'
& $csc /nologo /target:exe /optimize+ "/out:$oldCompiled" $src
if ($LASTEXITCODE -ne 0) { throw "compile old failed: $LASTEXITCODE" }
& $csc /nologo /target:exe /optimize+ /define:NEWVER "/out:$newCompiled" $src
if ($LASTEXITCODE -ne 0) { throw "compile new failed: $LASTEXITCODE" }
$oldSha = (Get-FileHash -LiteralPath $oldCompiled -Algorithm SHA256).Hash.ToLowerInvariant()
$newSha = (Get-FileHash -LiteralPath $newCompiled -Algorithm SHA256).Hash.ToLowerInvariant()

function Parse-Log([string]$path) {
    $h = @{}
    foreach ($line in (Get-Content -LiteralPath $path)) {
        if ($line -match '^\d\d:\d\d:\d\d\.\d+\s+([^=]+)=(.*)$') { $h[$Matches[1]] = $Matches[2] }
    }
    return $h
}

# Scenario 1: long-lived process that is itself the old Jmail.exe (benign fixture).
$run = Join-Path $Root 'run'
if (Test-Path -LiteralPath $run) { Remove-Item -LiteralPath $run -Recurse -Force }
$install = Join-Path $run 'Program Files (x86)\Jmail'
$update = Join-Path $install 'data\update'
New-Item -ItemType Directory -Path $update -Force | Out-Null
$target = Join-Path $install 'Jmail.exe'
$old = Join-Path $install 'jmail.old.exe'
$payload = Join-Path $update 'jmail.new.exe'
$altPath = Join-Path $run 'verify-snapshot.exe'
Copy-Item -LiteralPath $oldCompiled -Destination $target
Copy-Item -LiteralPath $newCompiled -Destination $payload
$log = Join-Path $Root 'holder.log'
$ready = Join-Path $Root 'holder.ready'
$go = Join-Path $Root 'holder.go'
foreach ($f in @($log, $ready, $go)) { if (Test-Path -LiteralPath $f) { Remove-Item -LiteralPath $f -Force } }
$proc = Start-Process -FilePath $target -ArgumentList @("`"$log`"", "`"$ready`"", "`"$go`"", 'alt', "`"$altPath`"") -PassThru -WindowStyle Hidden
$deadline = (Get-Date).AddSeconds(15)
while (-not (Test-Path -LiteralPath $ready)) {
    if ((Get-Date) -gt $deadline) { throw 'holder fixture did not become ready' }
    Start-Sleep -Milliseconds 50
}
# Exact swap steps: old exe -> jmail.old.exe, payload -> Jmail.exe.
[System.IO.File]::Move($target, $old)
[System.IO.File]::Move($payload, $target)
# Distinct-path snapshot copy = what fixed verify_target_exe reads on direct mismatch.
Copy-Item -LiteralPath $target -Destination $altPath
$psAfterFv = (Get-Item -LiteralPath $target).VersionInfo.FileVersion
$psAfterSha = (Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash.ToLowerInvariant()
Set-Content -LiteralPath $go -Value 'go' -Encoding ASCII
if (-not $proc.WaitForExit(15000)) {
    try { Stop-Process -Id $proc.Id -Force } catch { }
    throw 'holder fixture did not exit'
}
$h = Parse-Log $log

# Scenario 2: a second long-lived process that is NOT running from target (deferred-script shape).
$run2 = Join-Path $Root 'run-reader'
if (Test-Path -LiteralPath $run2) { Remove-Item -LiteralPath $run2 -Recurse -Force }
$install2 = Join-Path $run2 'Program Files (x86)\Jmail'
$update2 = Join-Path $install2 'data\update'
New-Item -ItemType Directory -Path $update2 -Force | Out-Null
$target2 = Join-Path $install2 'Jmail.exe'
$old2 = Join-Path $install2 'jmail.old.exe'
$payload2 = Join-Path $update2 'jmail.new.exe'
Copy-Item -LiteralPath $oldCompiled -Destination $target2
Copy-Item -LiteralPath $newCompiled -Destination $payload2
$readerLog = Join-Path $Root 'reader.log'
$readerReady = Join-Path $Root 'reader.ready'
$readerGo = Join-Path $Root 'reader.go'
foreach ($f in @($readerLog, $readerReady, $readerGo)) { if (Test-Path -LiteralPath $f) { Remove-Item -LiteralPath $f -Force } }
$readerScript = Join-Path $Root 'reader.ps1'
$readerProc = Start-Process -FilePath 'powershell.exe' -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$readerScript`"", '-Target', "`"$target2`"", '-Ready', "`"$readerReady`"", '-Go', "`"$readerGo`"", '-Log', "`"$readerLog`"") -PassThru -WindowStyle Hidden
$deadline = (Get-Date).AddSeconds(15)
while (-not (Test-Path -LiteralPath $readerReady)) {
    if ((Get-Date) -gt $deadline) { throw 'reader fixture did not become ready' }
    Start-Sleep -Milliseconds 50
}
[System.IO.File]::Move($target2, $old2)
[System.IO.File]::Move($payload2, $target2)
Set-Content -LiteralPath $readerGo -Value 'go' -Encoding ASCII
if (-not $readerProc.WaitForExit(15000)) {
    try { Stop-Process -Id $readerProc.Id -Force } catch { }
    throw 'reader fixture did not exit'
}
$readerAfter = ((Get-Content -LiteralPath $readerLog | Where-Object { $_ -match '^after=' }) -replace '^after=', '')
$readerBefore = ((Get-Content -LiteralPath $readerLog | Where-Object { $_ -match '^before=' }) -replace '^before=', '')

$errors = @()
if ($h['before_api'] -ne '0.8.15.0') { $errors += "before_api=$($h['before_api'])" }
if ($h['after_api'] -ne '0.8.15.0') { $errors += "self-path after_api should be stale old, got $($h['after_api'])" }
if ($h['after_sha'] -ne $newSha) { $errors += "self-path after_sha=$($h['after_sha']) expected $newSha" }
if ($h['alt_api'] -ne '0.8.16.0') { $errors += "snapshot alt_api=$($h['alt_api'])" }
if ($h['alt_sha'] -ne $newSha) { $errors += "snapshot alt_sha=$($h['alt_sha'])" }
if ($psAfterFv -ne '0.8.16.0' -or $psAfterSha -ne $newSha) { $errors += "external PS read fv=$psAfterFv sha=$psAfterSha" }
if ($readerBefore -ne '0.8.15.0' -or $readerAfter -ne '0.8.16.0') { $errors += "separate-process reader before=$readerBefore after=$readerAfter" }

"FIXTURE=benign C# PE (old 0.8.15.0 / new 0.8.16.0), path with spaces and (x86); no product exe executed"
"OLD_SHA=$oldSha"
"NEW_SHA=$newSha"
"SELF_BEFORE_API=$($h['before_api'])"
"SELF_AFTER_API=$($h['after_api'])"
"SELF_AFTER_SHA=$($h['after_sha'])"
"SELF_SNAPSHOT_API=$($h['alt_api'])"
"SELF_SNAPSHOT_SHA=$($h['alt_sha'])"
"EXTERNAL_PS_AFTER_FV=$psAfterFv"
"SEPARATE_PROCESS_READER=$readerBefore->$readerAfter"
$oldWouldPass = ($h['after_api'] -eq '0.8.16.0')
$fixWouldPass = ($oldWouldPass -or ($h['alt_api'] -eq '0.8.16.0'))
"OLD_VERIFY_RESULT=$(if ($oldWouldPass) { 'PASS' } else { 'FAIL' })"
"FIX_VERIFY_RESULT=$(if ($fixWouldPass) { 'PASS' } else { 'FAIL' })"
if ($oldWouldPass) { $errors += 'old direct-only version check unexpectedly passed' }
if (-not $fixWouldPass) { $errors += 'fixed fallback version check did not pass' }
if ($errors.Count -gt 0) {
    $errors | ForEach-Object { "ASSERT_FAIL=$_" }
    'SIM_RESULT=FAIL'
    exit 1
}
'REPRO=CONFIRMED: same process reads old PE version from its own replaced path while SHA is new'
'FIX_FALLBACK=CONFIRMED: same process reading an independent-path copy gets new PE version'
'DEFERRED_SHAPE=CONFIRMED: separate long-lived process reads new PE version from target'
'SIM_RESULT=PASS'
