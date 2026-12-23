<#
.SYNOPSIS
Self-test of tools\push_main.ps1: push lock, log numbering at push and the merge queue.

.DESCRIPTION
    powershell -NoProfile -ExecutionPolicy Bypass -File tools\push_main_test.ps1    # one PASS/FAIL line

Builds a throwaway repository under %TEMP% (bare origin, a seed clone and two session clones)
with copies of push_main.ps1 and the scripts it calls and a stub prepush.ps1 (-Plan says
tier crate, -Precheck says not needed, the gate sleeps a few seconds, logs what it tested and
fails when a commit subject contains BREAK). GRID_BUILD_LOCK_ROOT points the locks at the
temporary folder, so the machine's real locks are never touched. Each session commits a
log/new-<slug>.md entry. The cases run at the same time, each in its own process
(-Only <case> runs one):
  batch     the harness holds the push lock while session B and then C queue; on release, B
            takes C's commit into its gate: one gate, both commits on origin numbered F2 and F3,
            C reports "batched by pid". Each commit adds a backlog row without a number; they become
            rows 550 and 551 in the table, the log entry and the commit message.
  docsmove  as batch, but a docs-only commit reaches main during the gate: B keeps the push lock,
            takes C again and pushes both with the pass it has (one gate, one hold of B).
  fallback  B's queued commit is good, C's says BREAK; B's batch gate fails, B pushes alone,
            C runs its own gate later and fails: origin has B's commit only, three gates.
  backlog   (row 351) C and B each append a row to docs/FIDELITY_BACKLOG.md and push one after
            the other: B's rebase stops on the backlog, backlog_merge.py resolves it, origin
            holds rows 1-3 in order; both also change one row of docs/re/symbols.tsv, and
            symbols_merge.py keeps both changes. Then both append a different row 4: C's stays,
            B's becomes row 550, also in B's log entry. Then (row 352) C appends row 5 while B,
            reset to the old main, marks row 4 closed: B's push takes the edit and C's row 5
            through.
  ticket    B queues, then main gets another edit of the row B edits: B stops with "cannot
            resolve", its rebase aborted, and keeps its queue place. C queues, then B queues
            again: B gets the lock first. An expired ticket is ignored.
The batch and fallback cases leave an untracked draft entry (log/new-b-draft-0000.md, placeholder bullet) in B's
working tree: the push must neither number nor commit it, and it stays untracked
(F1118).
No cargo; about a minute.
#>
param([ValidateSet('', 'batch', 'docsmove', 'fallback', 'backlog', 'ticket')][string]$Only = '')
$ErrorActionPreference = 'Stop'
$src = $PSScriptRoot
$root = Join-Path $env:TEMP ("push-main-test-{0:yyyyMMdd-HHmmss}-{1}" -f (Get-Date), $PID)
$failures = New-Object System.Collections.Generic.List[string]
$done = New-Object System.Collections.Generic.List[string]
$savedLockRoot = $env:GRID_BUILD_LOCK_ROOT

if (-not $Only) {
    $null = New-Item -ItemType Directory -Force -Path $root
    $runs = foreach ($name in 'batch', 'docsmove', 'fallback', 'backlog', 'ticket') {
        $process = Start-Process -FilePath powershell.exe -PassThru -WindowStyle Hidden -RedirectStandardOutput (Join-Path $root "$name.out") -RedirectStandardError (Join-Path $root "$name.err") `
            -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$PSCommandPath`"", '-Only', $name)
        $null = $process.Handle
        [pscustomobject]@{ Name = $name; Process = $process }
    }
    $deadline = (Get-Date).AddMinutes(8)
    foreach ($run in $runs) {
        $left = [Math]::Max(0, [int]($deadline - (Get-Date)).TotalMilliseconds)
        if (-not $run.Process.WaitForExit($left)) {
            & taskkill.exe /PID $run.Process.Id /T /F | Out-Null
            $failures.Add("$($run.Name): timeout")
        } elseif ($run.Process.ExitCode -ne 0) {
            $failures.Add("$($run.Name): $((Get-Content -LiteralPath (Join-Path $root "$($run.Name).out") -Raw))$((Get-Content -LiteralPath (Join-Path $root "$($run.Name).err") -Raw))")
        } else { $done.Add($run.Name) }
    }
    if ($failures.Count) { Write-Host "push_main_test: FAIL $($done.Count)/4`n$($failures -join "`n")"; exit 1 }
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
    Write-Host "push_main_test: PASS 5/5: $($done -join ', ')"
    exit 0
}

function Invoke-G([string]$Dir) {
    $saved = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    try { $o = & git -C $Dir -c user.name=t -c user.email=t@t -c core.autocrlf=false @args 2>&1 | ForEach-Object { "$_" }; $code = $LASTEXITCODE } finally { $ErrorActionPreference = $saved }
    if ($code -ne 0) { throw "git $($args -join ' ') in $Dir failed: $($o -join ' | ')" }
    return $o
}
function Write-Lf([string]$Path, [string]$Text) {
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $Path) | Out-Null
    [IO.File]::WriteAllText($Path, $Text.Replace("`r`n", "`n"))
}
function Write-Crlf([string]$Path, [string]$Text) {
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $Path) | Out-Null
    [IO.File]::WriteAllText($Path, $Text.Replace("`r`n", "`n").Replace("`n", "`r`n"))
}

$stub = @'
param([switch]$Plan, [switch]$Precheck, [switch]$NoFetch, [switch]$Priority, [switch]$Full, [switch]$NoCache)
$key = (@(& git ls-tree -r HEAD) | Where-Object { $_ -notmatch "`t(docs|log)/|PROJECT_LOG" }) -join '|'
$passes = "$($env:PUSH_MAIN_TEST_GATES).pass"
$covered = (Test-Path -LiteralPath $passes) -and @(Get-Content -LiteralPath $passes) -contains $key
if ($Plan) { 'prepush: tier crate (stub)'; if ($covered) { 'prepush: code key stub; cargo steps will be skipped' }; exit 0 }
if ($Precheck) { 'prepush: precheck not needed: stub'; exit 0 }
if ($covered) { 'prepush: passed (stub, cached pass)'; exit 0 }
$subjects = @(& git log --format=%s origin/main..HEAD)
Add-Content -LiteralPath $env:PUSH_MAIN_TEST_GATES -Value ("{0}`t{1}" -f $PID, ($subjects -join ' + '))
Start-Sleep -Seconds 4
if ($env:PUSH_MAIN_TEST_MOVE -and (Test-Path -LiteralPath $env:PUSH_MAIN_TEST_MOVE)) {
    # The docsmove case: another session's docs-only push while this gate runs, once.
    $seed = Get-Content -LiteralPath $env:PUSH_MAIN_TEST_MOVE; Remove-Item -LiteralPath $env:PUSH_MAIN_TEST_MOVE
    Set-Content -LiteralPath (Join-Path $seed 'docs\moved.md') -Value 'moved'
    $ErrorActionPreference = 'Continue'
    & git -C $seed add -A 2>&1 | Out-Null; & git -C $seed -c user.name=t -c user.email=t@t commit -qm docs-move 2>&1 | Out-Null; & git -C $seed push -q origin HEAD:main 2>&1 | Out-Null
}
if (($subjects -join ' ') -match 'BREAK') { 'prepush: FAILED (stub)'; exit 1 }
Add-Content -LiteralPath $passes -Value $key
'prepush: passed (stub)'; exit 0
'@

$BacklogHeader = "| # | area | discrepancy | evidence | impact | needs | size | owner |`n|---|---|---|---|---|---|---|---|"
function New-BacklogRow([string]$N, [string]$Text) { return "| $N | t | $Text | F1 | L | S | S | x |`n" }
function Add-BacklogRow([string]$Clone, [string]$N, [string]$Text) {
    $path = Join-Path $Clone 'docs\FIDELITY_BACKLOG.md'
    $t = [IO.File]::ReadAllText($path).Replace("`r`n", "`n")
    Write-Lf $path $t.Replace("`n## Closed", "$(New-BacklogRow $N $Text)`n## Closed")
}
function Set-BacklogRow([string]$Clone, [string]$N, [string]$Old, [string]$New) {
    $path = Join-Path $Clone 'docs\FIDELITY_BACKLOG.md'
    $t = [IO.File]::ReadAllText($path).Replace("`r`n", "`n")
    Write-Lf $path $t.Replace((New-BacklogRow $N $Old), (New-BacklogRow $N $New))
}
function Get-OriginRows($Case) {
    return @((Invoke-G $Case.Origin show main:docs/FIDELITY_BACKLOG.md) | Where-Object { $_ -match '^\| \d+ \|' } | ForEach-Object { ($_ -split '\|')[3].Trim() })
}
function Set-Symbol([string]$Clone, [string]$Old, [string]$New) {
    $path = Join-Path $Clone 'docs\re\symbols.tsv'
    Write-Lf $path ([IO.File]::ReadAllText($path).Replace("`r`n", "`n").Replace($Old, $New))
}
function Get-OriginText($Case, [string]$Path) { return (Invoke-G $Case.Origin show "main:$Path") -join "`n" }
function New-Case([string]$Name) {
    $dir = Join-Path $root $Name
    $origin = Join-Path $dir 'origin.git'
    $seed = Join-Path $dir 'seed'
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    $null = Invoke-G $dir init -q --bare -b main $origin
    $null = Invoke-G $dir clone -q $origin $seed
    New-Item -ItemType Directory -Force -Path (Join-Path $seed 'tools') | Out-Null
    foreach ($f in 'push_main.ps1', 'build_lock.ps1', 'log_entry.py', 'backlog_merge.py', 'symbols_merge.py') { Copy-Item -LiteralPath (Join-Path $src $f) -Destination (Join-Path $seed "tools\$f") -Force }
    Write-Crlf (Join-Path $seed 'tools\prepush.ps1') $stub
    Write-Lf (Join-Path $seed 'docs\FIDELITY_BACKLOG.md') "# Backlog`n`n## Table`n`n$BacklogHeader`n$(New-BacklogRow 1 'seed row')`n## Closed`n"
    Write-Lf (Join-Path $seed 'docs\re\symbols.tsv') "address`tname`tkind`tport`tdoc`tentry`tconfidence`tconflicts`tcomment`n0x00401000`tfirst`tfunc`tnot ported`tdocs/A.md`tF1`t[O]`t`tone`n"
    Write-Lf (Join-Path $seed 'log\F0001.md') "F1 First entry (2026-11-01, test).`n- one`n"
    Write-Lf (Join-Path $seed 'PROJECT_LOG.md') "# State`n`n<!-- log-index:start (generated by tools/log_entry.py; do not edit by hand) -->`n<!-- log-index:end -->`n"
    Push-Location -LiteralPath $seed
    try { & py -I tools/log_entry.py index | Out-Null } finally { Pop-Location }
    $null = Invoke-G $seed add -A
    $null = Invoke-G $seed commit -qm init
    $null = Invoke-G $seed push -q origin HEAD:main
    $clones = @{}
    foreach ($s in 'b', 'c') {
        $c = Join-Path $dir $s
        $null = Invoke-G $dir clone -q $origin $c
        $clones[$s] = $c
    }
    return [pscustomobject]@{ Dir = $dir; Origin = $origin; B = $clones['b']; C = $clones['c']; Gates = (Join-Path $dir 'gates.log') }
}
function Add-Work([string]$Clone, [string]$Subject, [string]$Note = 'no note') {
    Push-Location -LiteralPath $Clone
    try {
        $path = (& py -I tools/log_entry.py new $Subject --no-fetch | Select-Object -First 1).Trim()
        $full = Join-Path $Clone $path
        $first = ([IO.File]::ReadAllText($full) -split "`n")[0]
        Write-Lf $full "$first`n- work of $Subject; $Note`n"
        Write-Lf (Join-Path $Clone "work-$Subject.txt") "$Subject`n"
    } finally { Pop-Location }
    $null = Invoke-G $Clone add -A
    $null = Invoke-G $Clone commit -qm $Subject -m $Note
}
function Start-Push($Case, [string]$Clone, [string]$Tag) {
    $out = Join-Path $Case.Dir "$Tag.out"
    # The harness's own hold marks child processes as running under it (a nested hold); the
    # sessions must queue as separate processes do.
    foreach ($n in $BuildLockEnvNames.Values) { [Environment]::SetEnvironmentVariable($n, $null, 'Process') }
    $p = Start-Process -FilePath powershell.exe -PassThru -WindowStyle Hidden -WorkingDirectory $Clone `
        -RedirectStandardOutput $out -RedirectStandardError "$out.err" `
        -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $Clone 'tools\push_main.ps1'))
    $null = $p.Handle  # keeps the handle, so ExitCode is readable after the exit
    return [pscustomobject]@{ Process = $p; Out = $out }
}
function Wait-Pending([int]$Count, [int]$Seconds = 60) {
    $dir = Join-Path (Get-BuildLockRoot 'push') 'pending'
    $deadline = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $deadline) {
        if ((Test-Path -LiteralPath $dir) -and @(Get-ChildItem -LiteralPath $dir -Filter '*.json' | Where-Object { $_.Name -notlike '*.result.json' }).Count -ge $Count) { return $true }
        Start-Sleep -Milliseconds 300
    }
    return $false
}
function Wait-Push($Run, [int]$Seconds = 150) {
    if (-not $Run.Process.WaitForExit($Seconds * 1000)) { try { $Run.Process.Kill() } catch {}; return [pscustomobject]@{ Code = 'timeout'; Text = '' } }
    $text = (Get-Content -LiteralPath $Run.Out -Raw -ErrorAction SilentlyContinue) + (Get-Content -LiteralPath "$($Run.Out).err" -Raw -ErrorAction SilentlyContinue)
    return [pscustomobject]@{ Code = $Run.Process.ExitCode; Text = "$text" }
}
function Get-OriginLog($Case) { return @(Invoke-G $Case.Origin log --format=%s main) }
function Get-OriginFiles($Case) { return @(Invoke-G $Case.Origin ls-tree -r --name-only main) }

try {
    New-Item -ItemType Directory -Force -Path $root | Out-Null
    foreach ($case in @('batch', 'docsmove', 'fallback' | Where-Object { $_ -eq $Only })) {
        $env:GRID_BUILD_LOCK_ROOT = Join-Path $root "locks-$case"
        . (Join-Path $src 'build_lock.ps1')
        $k = New-Case $case
        $env:PUSH_MAIN_TEST_GATES = $k.Gates
        $env:PUSH_MAIN_TEST_MOVE = Join-Path $k.Dir 'move.txt'
        if ($case -eq 'docsmove') { Set-Content -LiteralPath $env:PUSH_MAIN_TEST_MOVE -Value (Join-Path $k.Dir 'seed') }
        Add-BacklogRow $k.B 'new-b-gap-0b0b' 'b gap'; Add-Work $k.B 'b-work' 'see row new-b-gap-0b0b'
        $draft = Join-Path $k.B 'log\new-b-draft-0000.md'
        Write-Lf $draft "Fnew-b-draft-0000 Next item of B (2026-11-03, test).`n- (write the bullets here)`n"
        Add-BacklogRow $k.C 'new-c-gap-0c0c' 'c gap'
        Add-Work $k.C -Note 'see row new-c-gap-0c0c' -Subject $(if ($case -eq 'fallback') { 'c-BREAK' } else { 'c-work' })
        $hold = Enter-BuildLock -Kind push -Purpose 'push_main_test harness' -HoldMinutes 10
        $runB = $null; $runC = $null
        try {
            $runB = Start-Push $k $k.B 'b'
            if (-not (Wait-Pending 1)) { throw "$case`: B never queued" }
            $runC = Start-Push $k $k.C 'c'
            if (-not (Wait-Pending 2)) { throw "$case`: C never queued" }
            Start-Sleep -Seconds 2
        } finally { Exit-BuildLock $hold }
        $rb = Wait-Push $runB; $rc = Wait-Push $runC
        $log = Get-OriginLog $k
        $files = Get-OriginFiles $k
        $gates = @(Get-Content -LiteralPath $k.Gates -ErrorAction SilentlyContinue)
        $p = @()
        if ($case -eq 'docsmove') {
            if ($log -notcontains 'docs-move') { $p += 'main never moved' }
            if ($rb.Text -notmatch 'the push lock is kept') { $p += 'B did not keep the push lock' }
            $holds = @(Get-Content -LiteralPath (Join-Path (Get-BuildLockRoot 'push') 'holds.log') | Where-Object { $_ -like "*$($k.B)*" })
            if ($holds.Count -ne 1) { $p += "B held the push lock $($holds.Count) times" }
        }
        if ($case -in 'batch', 'docsmove') {
            if ($rb.Code -ne 0) { $p += "B exit $($rb.Code)" }
            if ($rc.Code -ne 0) { $p += "C exit $($rc.Code)" }
            if ($log -notcontains 'b-work' -or $log -notcontains 'c-work') { $p += "origin log: $($log -join ', ')" }
            if ($gates.Count -ne 1) { $p += "$($gates.Count) gates: $($gates -join ' / ')" }
            if ($rc.Text -notmatch 'PUSHED \(batched by pid') { $p += 'C did not report a batched push' }
            if ($rb.Text -notmatch 'merge queue: took pid') { $p += 'B did not take C' }
            if ($files -notcontains 'log/F0002.md' -or $files -notcontains 'log/F0003.md' -or @($files | Where-Object { $_ -like 'log/new-*' }).Count) { $p += "log files: $(@($files | Where-Object { $_ -like 'log/*' }) -join ', ')" }
            if (((Get-OriginRows $k) -join ',') -ne 'seed row,b gap,c gap') { $p += "origin rows $((Get-OriginRows $k) -join ', ')" }
            foreach ($want in @(@('F0002', 'b', 550), @('F0003', 'c', 551))) {
                if ((Get-OriginText $k "log/$($want[0]).md") -notmatch "work of $($want[1])-work; see row $($want[2])") { $p += "$($want[0]) does not name row $($want[2])" }
                if (((Invoke-G $k.Origin log --format=%B main) -join ' ') -notmatch "see row $($want[2])") { $p += "no commit message names row $($want[2])" }
            }
            if ((Get-OriginText $k 'docs/FIDELITY_BACKLOG.md') -notmatch '(?s)\| 550 \| t \| b gap.*\| 551 \| t \| c gap') { $p += 'rows 550 and 551 not in the table' }
            $headC = (Invoke-G $k.C rev-parse HEAD)[0]; $mainC = (Invoke-G $k.Origin rev-parse main)[0]
            if ($headC -ne $mainC) { $p += 'C HEAD not reset to main' }
        } else {
            if ($rb.Code -ne 0) { $p += "B exit $($rb.Code)" }
            if ($rc.Code -eq 0) { $p += 'C (BREAK) exit 0' }
            if ($log -notcontains 'b-work' -or $log -contains 'c-BREAK') { $p += "origin log: $($log -join ', ')" }
            if ($gates.Count -ne 3) { $p += "$($gates.Count) gates: $($gates -join ' / ')" }
            if ($rb.Text -notmatch 'batch gate failed') { $p += 'B did not report the failed batch' }
            if ($files -notcontains 'log/F0002.md' -or @($files | Where-Object { $_ -like 'log/new-*' }).Count) { $p += "log files: $(@($files | Where-Object { $_ -like 'log/*' }) -join ', ')" }
        }
        if (-not (Test-Path -LiteralPath $draft) -or ([IO.File]::ReadAllText($draft) -notmatch '^Fnew-b-draft-0000 ')) { $p += 'B draft changed or gone' }
        if ((Invoke-G $k.B status --porcelain --untracked-files=all -- log) -notcontains '?? log/new-b-draft-0000.md') { $p += 'B draft not left untracked' }
        if ($files -contains 'log/new-b-draft-0000.md' -or ($log -join ' ') -match 'draft') { $p += 'B draft reached origin' }
        $left = Join-Path (Get-BuildLockRoot 'push') 'pending'
        if ((Test-Path -LiteralPath $left) -and @(Get-ChildItem -LiteralPath $left).Count) { $p += "pending left: $(@(Get-ChildItem -LiteralPath $left | ForEach-Object Name) -join ', ')" }
        if ($p.Count) {
            $failures.Add("$case`: $($p -join '; ')")
            foreach ($r in @(@('B', $rb), @('C', $rc))) { $failures.Add("  $($r[0]) output: $((($r[1].Text -split "`r?`n") | Where-Object { $_ } | Select-Object -Last 12) -join ' | ')") }
        } else { $done.Add($case) }
    }
    if ($Only -eq 'backlog') {
    # backlog (row 351): sequential pushes, no harness hold.
    $env:GRID_BUILD_LOCK_ROOT = Join-Path $root 'locks-backlog'
    . (Join-Path $src 'build_lock.ps1')
    $k = New-Case 'backlog'
    $env:PUSH_MAIN_TEST_GATES = $k.Gates
    $p = @()
    Set-Symbol $k.C 'docs/A.md' 'docs/A.md ; docs/C.md'
    Set-Symbol $k.B 'not ported' 'crates/b.rs'
    Add-BacklogRow $k.C 3 'c row'; Add-Work $k.C 'c-row'
    Add-BacklogRow $k.B 2 'b row'; Add-Work $k.B 'b-row'
    $rc = Wait-Push (Start-Push $k $k.C 'c1'); $rb = Wait-Push (Start-Push $k $k.B 'b1')
    if ($rc.Code -ne 0 -or $rb.Code -ne 0) { $p += "add-only: exits C $($rc.Code), B $($rb.Code)" }
    if ($rb.Text -notmatch 'backlog_merge: resolved') { $p += 'add-only: B did not report the backlog merge' }
    $rows = Get-OriginRows $k
    if (($rows -join ',') -ne 'seed row,b row,c row') { $p += "add-only: origin rows $($rows -join ', ')" }
    if ($rb.Text -notmatch 'symbols_merge: resolved') { $p += 'add-only: B did not report the symbols merge' }
    if ((Get-OriginText $k 'docs/re/symbols.tsv') -notmatch "first`tfunc`tcrates/b.rs`tdocs/A.md ; docs/C.md`t") { $p += "add-only: symbols $(Get-OriginText $k 'docs/re/symbols.tsv')" }
    Add-BacklogRow $k.C 4 'c dup'; Add-Work $k.C 'c-dup'
    Add-BacklogRow $k.B 4 'b dup'; Add-Work $k.B 'b-dup' 'see row 4'
    $rc2 = Wait-Push (Start-Push $k $k.C 'c2'); $rb2 = Wait-Push (Start-Push $k $k.B 'b2')
    if ($rc2.Code -ne 0 -or $rb2.Code -ne 0) { $p += "duplicate: exits C $($rc2.Code), B $($rb2.Code)" }
    if ($rb2.Text -notmatch 'backlog_merge: numbered row 4 -> 550') { $p += 'duplicate: B did not report the new number' }
    if ((Get-OriginText $k 'docs/FIDELITY_BACKLOG.md') -notmatch '(?s)\| 4 \| t \| c dup.*\| 550 \| t \| b dup') { $p += "duplicate: origin rows $((Get-OriginRows $k) -join ', ')" }
    if (((Invoke-G $k.Origin grep -h 'work of b-dup' main) -join ' ') -notmatch 'see row 550') { $p += 'duplicate: B log entry still names row 4' }
    if (((Invoke-G $k.Origin log --format=%B main) -join ' ') -notmatch 'see row 550') { $p += 'duplicate: B commit message still names row 4' }
    # row 352: a one-sided edit of the last row beside the other side's appended row.
    $null = Invoke-G $k.B fetch -q origin; $null = Invoke-G $k.B reset -q --hard origin/main
    Add-BacklogRow $k.C 5 'c five'; Add-Work $k.C 'c-five'
    Set-BacklogRow $k.B 4 'c dup' '**closed** c dup'; Add-Work $k.B 'b-close'
    $rc3 = Wait-Push (Start-Push $k $k.C 'c3'); $rb3 = Wait-Push (Start-Push $k $k.B 'b3')
    if ($rc3.Code -ne 0 -or $rb3.Code -ne 0) { $p += "edit: exits C $($rc3.Code), B $($rb3.Code)" }
    if ($rb3.Text -notmatch 'one-sided edit of row\(s\) 4') { $p += 'edit: B did not report the one-sided edit' }
    $rows = Get-OriginRows $k
    if (($rows -join ',') -ne 'seed row,b row,c row,**closed** c dup,c five,b dup') { $p += "edit: origin rows $($rows -join ', ')" }
    if ($p.Count) {
        $failures.Add("backlog: $($p -join '; ')")
        foreach ($r in @(@('B1', $rb), @('B2', $rb2), @('B3', $rb3))) { $failures.Add("  $($r[0]) output: $((($r[1].Text -split "`r?`n") | Where-Object { $_ } | Select-Object -Last 12) -join ' | ')") }
    } else { $done.Add('backlog') }
    }
    if ($Only -eq 'ticket') {
        $env:GRID_BUILD_LOCK_ROOT = Join-Path $root 'locks-ticket'
        . (Join-Path $src 'build_lock.ps1')
        $k = New-Case 'ticket'
        $env:PUSH_MAIN_TEST_GATES = $k.Gates
        $tickets = Join-Path (Get-BuildLockRoot 'push') 'tickets'
        $p = @()
        # 1. main changes B's row while B waits: B stops and keeps its place.
        Set-BacklogRow $k.B 1 'seed row' 'b text'; Add-Work $k.B 'b-edit'
        $hold = Enter-BuildLock -Kind push -Purpose 'push_main_test harness' -HoldMinutes 10
        try {
            $run = Start-Push $k $k.B 'b1'
            if (-not (Wait-Pending 1)) { throw 'ticket: B never queued' }
            Set-BacklogRow $k.C 1 'seed row' 'c text'
            $null = Invoke-G $k.C commit -qam 'c-direct'
            $null = Invoke-G $k.C push -q origin HEAD:main
        } finally { Exit-BuildLock $hold }
        $r1 = Wait-Push $run
        if ($r1.Code -eq 0 -or $r1.Text -notmatch 'backlog_merge: REFUSED: both sides edit existing row 1' -or $r1.Text -notmatch 'that backlog_merge.py cannot resolve') { $p += "conflict: B exit $($r1.Code) without the refusal" }
        if ($r1.Text -notmatch 'keeps its queue place') { $p += 'conflict: B did not keep its place' }
        if (Test-Path -LiteralPath (Join-Path $k.B '.git\rebase-merge')) { $p += 'conflict: B left in a rebase' }
        $ticket = @(Get-ChildItem -LiteralPath $tickets -Filter '*.json' -ErrorAction SilentlyContinue)
        if ($ticket.Count -ne 1) { throw "ticket: $($ticket.Count) ticket files; B output: $($r1.Text)" }
        $expired = [IO.File]::ReadAllText($ticket[0].FullName) -replace '("expires_utc":\s*")\d{4}', '${1}2020'
        # 2. C queues first, B second: B gets the lock and takes C into its gate.
        $null = Invoke-G $k.B fetch -q origin; $null = Invoke-G $k.B reset -q --hard origin/main
        Set-BacklogRow $k.B 1 'c text' 'c text, b text'; Add-Work $k.B 'b-again'
        Add-Work $k.C 'c-late'
        $hold = Enter-BuildLock -Kind push -Purpose 'push_main_test harness' -HoldMinutes 10
        try {
            $runC = Start-Push $k $k.C 'c2'
            if (-not (Wait-Pending 1)) { throw 'ticket: C never queued' }
            $run = Start-Push $k $k.B 'b2'
            if (-not (Wait-Pending 2)) { throw 'ticket: B never queued again' }
            Start-Sleep -Seconds 2
        } finally { Exit-BuildLock $hold }
        $r2 = Wait-Push $run; $rc = Wait-Push $runC
        if ($r2.Code -ne 0 -or $rc.Code -ne 0) { $p += "order: exits B $($r2.Code), C $($rc.Code)" }
        if ($r2.Text -notmatch 'taking the queue place of') { $p += 'order: B did not take its place' }
        if ($r2.Text -notmatch 'merge queue: took pid') { $p += 'order: B did not get the lock before C' }
        if (@(Get-ChildItem -LiteralPath $tickets -Filter '*.json').Count) { $p += 'order: the ticket was not used up' }
        # 3. An expired ticket is ignored and removed.
        [IO.File]::WriteAllText($ticket[0].FullName, $expired)
        Add-Work $k.B 'b-last'
        $r3 = Wait-Push (Start-Push $k $k.B 'b3')
        if ($r3.Code -ne 0 -or $r3.Text -match 'taking the queue place of') { $p += "expired: B exit $($r3.Code), or it used the ticket" }
        if (Test-Path -LiteralPath $ticket[0].FullName) { $p += 'expired: the ticket stayed' }
        if ($p.Count) {
            $failures.Add("ticket: $($p -join '; ')")
            foreach ($r in @(@('B1', $r1), @('B2', $r2), @('C2', $rc), @('B3', $r3))) { $failures.Add("  $($r[0]) output: $((($r[1].Text -split "`r?`n") | Where-Object { $_ } | Select-Object -Last 12) -join ' | ')") }
        } else { $done.Add('ticket') }
    }
} catch {
    $failures.Add("harness: $($_.Exception.Message)")
} finally {
    if ($null -eq $savedLockRoot) { Remove-Item Env:\GRID_BUILD_LOCK_ROOT -ErrorAction SilentlyContinue } else { $env:GRID_BUILD_LOCK_ROOT = $savedLockRoot }
    Remove-Item Env:\PUSH_MAIN_TEST_GATES -ErrorAction SilentlyContinue
}
if ($failures.Count) {
    Write-Host "push_main_test: FAIL $($failures -join "`n")`n  root kept: $root"
    exit 1
}
Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
Write-Host "push_main_test: PASS $($done.Count)/1: $($done -join ', ')"
exit 0
