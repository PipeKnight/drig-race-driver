# Names the tests that passed but whose process did not end, and the command that runs them again (prepush.ps1).
#
#   . tools\hang_rerun.ps1; Invoke-HungTestRerun LOG COMMAND ALLOWED RUN CASES_FILE WHERE
#
# Seen on Windows since 1 January 2027: a test prints "ok", its process then waits for ever in its own
# exit with one thread left, and nextest stops it at the per-test limit (.config/nextest.toml). About one
# process in 2,700 to 6,000 does it, a full gate starts about 3,600. Only such tests run again, once, each in
# its own process, at most $HungTestMost in one gate. Every case is one line in CASES_FILE (not in the repository).
# A failed test, a test that was still at work when it was stopped, or any other error keeps the failure.

$HungTestMost = 3

# The hung tests of a nextest log (Binary, Name), or nothing when the run failed in any other way too.
function Get-HungTest([string]$Log) {
    if (-not (Test-Path -LiteralPath $Log)) { return }
    $lines = @([IO.File]::ReadAllLines((Convert-Path -LiteralPath $Log)) | ForEach-Object { $_ -replace "$([char]27)\[[0-9;]*m", '' })
    # The summary must name every test as passed or timed out: no "failed", no "3/9 tests run".
    $summary = @($lines | Where-Object { $_ -match '^\s*Summary \[' })
    if ($summary.Count -ne 1 -or $summary[0] -notmatch '^\s*Summary \[[^\]]*\]\s+(\d+) tests? run: (\d+) passed(?: \([^)]*\))?, (\d+) timed out, \d+ skipped\s*$') { return }
    $run = [int]$Matches[1]; $passed = [int]$Matches[2]; $late = [int]$Matches[3]
    if ($late -lt 1 -or $passed + $late -ne $run) { return }
    $found = @{}
    for ($i = 0; $i -lt $lines.Count; $i++) {
        if ($lines[$i] -match '^error(\[[^\]]+\])?: ' -and $lines[$i] -notmatch '^error: test run failed$') { return }
        if ($lines[$i] -notmatch '^\s*TIMEOUT \[[^\]]*\]\s+(?:\([^)]*\)\s+)?(\S+)\s+(\S+)\s*$') { continue }
        $binary = $Matches[1]; $name = $Matches[2]
        # Its output follows (the list after the summary has none): the test's own "ok" must be in it.
        $said = $false; $counted = $false
        for ($k = $i + 1; $k -lt $lines.Count -and $lines[$k] -notmatch '^\s*[A-Z]+ \['; $k++) {
            if ($lines[$k].Trim() -ceq "test $name ... ok") { $said = $true }
            if ($said -and $lines[$k] -match '^\s*test result: ok\. 1 passed; 0 failed;') { $counted = $true }
        }
        if ($counted) { $found["$binary $name"] = [pscustomobject]@{ Binary = $binary; Name = $name } }
    }
    if ($found.Count -ne $late) { return }
    $found.Keys | Sort-Object | ForEach-Object { $found[$_] }
}

# The same nextest command for these tests only; words instead of & and |, which cmd.exe reads as its own.
function Get-HungTestCommand([string]$Command, $Tests) {
    $filter = @($Tests | ForEach-Object { "(binary_id(=$($_.Binary)) and test(=$($_.Name)))" }) -join ' or '
    "$Command -E `"$filter`""
}

# True when the second run ran exactly COUNT tests and each passed and ended.
function Test-HungTestRerun([string]$Log, [int]$Count) {
    if (-not (Test-Path -LiteralPath $Log)) { return $false }
    $summary = @([IO.File]::ReadAllLines((Convert-Path -LiteralPath $Log)) | ForEach-Object { $_ -replace "$([char]27)\[[0-9;]*m", '' } | Where-Object { $_ -match '^\s*Summary \[' })
    return ($summary.Count -eq 1 -and $summary[0] -match "^\s*Summary \[[^\]]*\]\s+$Count tests? run: $Count passed(?: \([^)]*\))?, \d+ skipped\s*$")
}

# Runs the hung tests of LOG once more with RUN (a script block: nextest command, log -> exit code).
# Count: how many there were (0: the step failed in another way). Passed: the step may count as passed.
function Invoke-HungTestRerun([string]$Log, [string]$Command, [int]$Allowed, [scriptblock]$Run, [string]$CasesFile, [string]$Where) {
    $tests = @(Get-HungTest $Log)
    if (-not $tests.Count) { return [pscustomobject]@{ Count = 0; Passed = $false; Note = '' } }
    $names = @($tests | ForEach-Object { "$($_.Binary) $($_.Name)" })
    $passed = $false
    if ($tests.Count -gt $Allowed) { $outcome = "not run again, more than $HungTestMost in this gate" }
    else {
        $code = & $Run (Get-HungTestCommand $Command $tests) "$Log.again.log"
        $passed = $code -eq 0 -and (Test-HungTestRerun "$Log.again.log" $tests.Count)
        $outcome = if ($passed) { 'passed and ended when run again alone' } else { "not clean when run again, see $Log.again.log" }
    }
    try { foreach ($n in $names) { [IO.File]::AppendAllText($CasesFile, "$([DateTime]::UtcNow.ToString('o')) $Where $n`: $outcome`r`n") } } catch {}
    [pscustomobject]@{ Count = $tests.Count; Passed = $passed; Note = " [passed but did not end: $($names -join '; '); $outcome]" }
}
