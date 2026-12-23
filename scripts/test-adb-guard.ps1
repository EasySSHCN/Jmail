# adb-guard 回归用例：观测失败不得被当成"前台不符"
. "<USERPROFILE>/<USER>\Documents\<WORKSPACE_ROOT>\<WORKSPACE>\Jmail\scripts\adb-guard.ps1"

$fail = 0

# 用例1：CurrentFocus 返回 <UNREADABLE> 时，AssertForeground 应"放行"而不是抛错
$g = [AdbGuard]::new()
$g.Pkg = 'cn.jmail.app.debug'
$g.Adb = '<BUILD_ROOT>\android-sdk\platform-tools\adb.exe'
$g.Serial = 'nonexistent-serial-xyz'   # 故意让 dumpsys 失败
$g.WindowEnd = [datetime]::MinValue
try {
    $g.AssertForeground('regression-1')
    Write-Output "  [PASS] 观测失败未被视为违规（checks=$($g.Checks), blocked=$($g.ViolationsBlocked)）"
} catch {
    if ($_.Exception.Message -like '*UNREADABLE*' -or $_.Exception.Message -like '*ABORT*') {
        Write-Output "  [FAIL] 观测失败被当成前台不符: $($_.Exception.Message)"
        $fail++
    } else {
        Write-Output "  [PASS] 抛了其它异常（可接受）: $($_.Exception.Message.Substring(0,40))"
    }
}

# 用例2：看门狗到期必须拦
$g2 = [AdbGuard]::new()
$g2.Pkg = 'x'
$g2.WindowEnd = (Get-Date).AddMinutes(-1)
try { $g2.AssertWindow(); Write-Output "  [FAIL] 看门狗未触发"; $fail++ }
catch { Write-Output "  [PASS] 看门狗触发" }

if ($fail -eq 0) { Write-Output "ALL PASS" } else { Write-Output "FAILED: $fail" }