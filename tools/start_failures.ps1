# Tells a program that Windows could not start from a failure of the code (prepush.ps1).
#
#   . tools\start_failures.ps1; Get-StartFailure EXIT_CODE LOG
#
# 0xC0000142 (STATUS_DLL_INIT_FAILED, exit code -1073741502) means that a new process ended before
# its first line ran. It comes in bursts when the session holds too many processes (over 560 on
# 28 December 2026): cargo, rust-lld and git failed alike, and the gate called it a
# build error. The step still fails, but its status says that a repeat is enough.

# The text for the step's status, or nothing: no such exit code, or the log also holds an error of
# another kind, which the repeat would only show again.
function Get-StartFailure([long]$Code, [string]$Log) {
    $times = 0
    if (Test-Path -LiteralPath $Log) {
        foreach ($line in [IO.File]::ReadAllLines((Convert-Path -LiteralPath $Log))) {
            $line = $line -replace "$([char]27)\[[0-9;]*m", ''
            if ($line -match '0xc0000142|-1073741502') { $times++; continue }
            # What cargo adds after any failed program says nothing about the cause.
            if ($line -match '^error: (could not compile|build failed|\d+ targets? failed|test run failed)') { continue }
            if ($line -match '^error(\[[^\]]+\])?: |^\s*(FAIL|TIMEOUT) +\[|^test .* \.\.\. FAILED$') { return }
        }
    }
    if (-not $times -and $Code -ne -1073741502 -and $Code -ne 3221225794) { return }
    "Windows could not start a process (0xC0000142$(if ($times -gt 1) { ", $times times" })); run the gate again"
}
