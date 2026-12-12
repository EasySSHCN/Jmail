#!/usr/bin/env python3
"""Add foreground-package assertions to run-five-actions-test.ps1.

INCIDENT (2026-12-12 08:54)
    The device foreground was EasyRDP, but the script never checked the package
    name and started tapping coordinates. It operated on EasyRDP while believing
    it was Jmail:
        after submit: EasyRDP / EasyRDP / v0.7.0+b12130 ...
        fields: email=False imap=False port=False pass=False
    Root cause: the script assumed "foreground is our app", which is false when
    several sessions share one physical device.

FIX
    Two assertions:
      1. before launch  - log the current foreground; force-stop our package if wrong
      2. after  launch  - re-check; if the foreground is still not our package, ABORT
                          (throw) instead of tapping coordinates meant for another app

    All messages are ASCII-only on purpose: PowerShell 5.1 mis-parses non-ASCII
    inside here-strings written by another script.
"""

import io
import sys

PATH = "scripts/run-five-actions-test.ps1"

ASSERT_BEFORE = '''Log "=== 2b. assert foreground package ==="
$fgNow = ((& $Adb -s $Serial shell "dumpsys activity activities | grep -m1 mResumedActivity" 2>&1) -join " ")
Log ("  foreground before launch: " + $fgNow.Trim())
if ($fgNow -notmatch [regex]::Escape($Pkg)) {
    Log "  WRONG foreground -> force-stop our package before launch"
    & $Adb -s $Serial shell am force-stop $Pkg 2>&1 | Out-Null
    Start-Sleep -Seconds 1
}

'''

ASSERT_AFTER = '''
# assert-after-launch: never tap coordinates if another app owns the foreground
$fgAfter = ((& $Adb -s $Serial shell "dumpsys activity activities | grep -m1 mResumedActivity" 2>&1) -join " ")
Log ("  foreground after launch: " + $fgAfter.Trim())
if ($fgAfter -notmatch [regex]::Escape($Pkg)) {
    Log "ABORT: foreground is NOT our package after launch"
    Log ("  actual: " + $fgAfter.Trim())
    SaveLog
    throw "foreground-mismatch: refusing to operate on another app"
}

'''


def main():
    src = io.open(PATH, encoding="utf-8").read()

    if "assert foreground package" in src:
        print("already patched")
        return 0

    # need a $Pkg variable; derive it from the launch line
    launch_anchor = 'Log "=== 3. launch + onboarding ==="'
    if launch_anchor not in src:
        print("ERROR: launch anchor not found", file=sys.stderr)
        return 1

    # insert $Pkg definition + before-assert right before launch section
    pkgdef = '$Pkg = "cn.jmail.app.debug"\n\n'
    src = src.replace(launch_anchor, pkgdef + ASSERT_BEFORE + launch_anchor, 1)

    # insert after-launch assert right after the 4s settle
    post_anchor = "Start-Sleep -Seconds 4\n\n. (Join-Path $PSScriptRoot 'adb-ui.ps1')"
    if post_anchor in src:
        src = src.replace(
            post_anchor,
            "Start-Sleep -Seconds 4\n" + ASSERT_AFTER + ". (Join-Path $PSScriptRoot 'adb-ui.ps1')",
            1,
        )
    else:
        print("WARN: post-launch anchor not found; only before-assert added", file=sys.stderr)

    io.open(PATH, "w", encoding="utf-8", newline="\n").write(src)
    print("patched: foreground assertions added (before + after launch)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
