<#
.SYNOPSIS
Rebase onto origin/main, run prepush and push HEAD to main, holding the push lock from the rebase to the push.

.DESCRIPTION
The AGENTS.md push flow in one command (docs/TOOLCHAIN.md "Pushing to main"). Windows PowerShell 5.1.

    powershell -NoProfile -ExecutionPolicy Bypass -File tools\push_main.ps1           # rebase, check, push
    powershell -NoProfile -ExecutionPolicy Bypass -File tools\push_main.ps1 -DryRun   # everything but the push
    powershell -NoProfile -ExecutionPolicy Bypass -File tools\push_main.ps1 -NoBatch  # this commit's gate alone

Why: a gate that waits half an hour in a queue used to test the base it was rebased on before the
wait; a code commit that another session pushed meanwhile made the pass worthless and the gate ran
again. Here the rebase happens after the push lock is taken, and the push happens before it is
given back. Every session's code gate runs under that lock, so while one gate holds it no other
session's code reaches main: the gate tests the newest main and the push goes through. Only pushes
from outside the lock (owner pull requests, Codex, docs-only pushes) can still move main during a
gate; then a round repeats under the same hold (a docs-only move costs seconds through the pass cache).

Locks (F994 items 1 and 3, tools\build_lock.ps1): push_main holds the push lock
(C:\cargo-build\push-lock) for the round; prepush takes the build lock only while it compiles and
the gpu lock while its tests run, both with -Priority, so a push gate goes before every queued
experiment build or measurement. Experiment builds use the build lock while a gate runs its tests.
A push_main of the old flow (before F994) holds the build lock for its whole gate instead;
both still exclude each other's pushes through the round's final fetch (a moved main is a new round).

Red main (F1461): before anything else push_main asks GitHub (gh run list) for the CI run of the
newest main commit that has one and prints a banner when it failed, with the failed jobs, so a
broken main is noticed at the next push instead of six pushes later. It never blocks the push
(the push may be the fix); without gh or a network it says so in one line.

Stale progress: right after that it asks tools/progress_report.py --stale whether the newest GitHub
release has been measured, and prints a banner when the README's progress figures and pictures are
older than it (docs/TOOLCHAIN.md "Release"). It never blocks the push either.

One round:
  0. (once, before any lock) prepush -Precheck: the changed crates' own tests (item 5; Clippy runs in CI).
     It does nothing when the gate's tier is docs or crate or a recorded pass covers it. A failure
     stops here: the gate would have failed too, and no queue time was spent.
  1. git fetch; rebase HEAD onto origin/main. A stop on log/ or PROJECT_LOG.md is resolved with
     tools/log_entry.py check --fix and the rebase continues. A stop on docs/FIDELITY_BACKLOG.md or
     docs/re/symbols.tsv is merged row by row with tools/backlog_merge.py and symbols_merge.py;
     both sides changing one row differently, or any other conflict, aborts the rebase and fails.
     When that happens after the wait for the lock and only documentation conflicts, the checkout
     keeps its queue place for 60 minutes (<push root>\tickets). Then backlog rows without a
     number (`new-<slug>`) or with one that main took get the next free numbers. Then check --fix
     again: it numbers new entries (log/new-<slug>.md, item 4) and renumbers taken ones; the result is committed with --amend, and Fnew-<slug> or the old
     number in HEAD's commit message is replaced by the new number (other mentions in files this
     change touches are rewritten by check --fix; the rest are printed as notes for the author).
     A commit that main already holds (the rebase dropped it) ends here: nothing to push.
  2. prepush -Plan: when the change needs cargo steps (tier crate and up, not all covered by a
     recorded pass) and the push lock is not held yet, queue for it and go back to 1, since main
     may have moved during the wait. While queued, the commit is listed in the merge queue
     (pending\ in the push lock's folder); when this round's holder took it into its gate and
     pushed it, this run reports that and ends (item 7).
  3. Merge queue (item 7): the holder cherry-picks up to -BatchMax queued commits of other
     sessions (oldest first, their log entries numbered as in 1) onto its own and runs one gate
     for all of them. A failed batch gate marks those entries batch-failed (they run their own
     gates later and are not batched again), resets to this run's own commit and runs its gate
     alone. -NoBatch or -DryRun: no batching.
  4. prepush -NoFetch -Priority (under the push lock when taken).
  5. git fetch; when origin/main moved since step 1, start the next round. Otherwise git push
     origin HEAD:main; a rejected push also starts the next round. The next round keeps the push
     lock and first takes the same queued commits again: after a docs-only move the code is the one
     that just passed, so the recorded pass covers it and the push follows in seconds. (Until
     2026-12-23 the lock was given back here: a passed batch gate of 65 minutes was thrown away,
     and a covered code push from outside the lock made the next holder's gate worthless.) When
     code moved, the batch is collected anew and the gate runs again under the same hold.
     After the push, each batched session's entry gets its result (pushed, the new commit).
At most -MaxRounds rounds. Exit 0 after the push (or, with -DryRun, when it would push).
Commits are amended as the owner (AGENTS.md "Sessions and commits"); hooks run, never skipped.
Self-test: tools\push_main_test.ps1 (temporary origin and clones, stub prepush).
#>
param(
    # Run everything except the push.
    [switch]$DryRun,
    [int]$MaxRounds = 5,
    # Passed through to prepush.
    [switch]$Full,
    [switch]$NoCache,
    # Do not take other sessions' queued commits into this gate (merge queue, item 7).
    [switch]$NoBatch,
    # At most this many other sessions' commits in one gate.
    [int]$BatchMax = 3,
    # Skip step 0 (the precheck).
    [switch]$NoPrecheck
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'build_lock.ps1')
$repo = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
Set-Location -LiteralPath $repo
$prepush = Join-Path $PSScriptRoot 'prepush.ps1'
$Owner = @('-c', 'user.name=Evgeniy Lupashin', '-c', 'user.email=34810566+PipeKnight@users.noreply.github.com')
$pendingDir = Join-Path (Get-BuildLockRoot 'push') 'pending'
$BacklogPath = 'docs/FIDELITY_BACKLOG.md'
$SymbolsPath = 'docs/re/symbols.tsv'
# A run that waited for the push lock and then stopped on a documentation conflict leaves a ticket
# with its arrival time; the next run of the same checkout takes that place in the queue again.
$TicketMinutes = 60
$ticketFile = Join-Path (Join-Path (Get-BuildLockRoot 'push') 'tickets') ("{0:x8}.json" -f ([uint32]([BitConverter]::ToUInt32([Security.Cryptography.MD5]::Create().ComputeHash([Text.Encoding]::UTF8.GetBytes($repo.ToLowerInvariant())), 0))))
$script:docsConflict = $false

function Invoke-GitRaw {
    # Runs git, returns @{ Code; Out } without throwing.
    $saved = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    try { $o = & git @args 2>&1 | ForEach-Object { "$_" }; $code = $LASTEXITCODE } finally { $ErrorActionPreference = $saved }
    return [pscustomobject]@{ Code = $code; Out = @($o) }
}
function Invoke-Git {
    $r = Invoke-GitRaw @args
    if ($r.Code -eq -1073741502) { throw "git $($args -join ' ') failed: Windows could not start a process (0xC0000142); run push_main again" }
    if ($r.Code -ne 0) { throw "git $($args -join ' ') failed ($($r.Code)): $(($r.Out | Select-Object -Last 5) -join ' | ')" }
    return $r.Out
}
function Get-Rev([string]$Ref) { return ((Invoke-Git rev-parse $Ref) | Select-Object -First 1).Trim() }
function Get-GitDir {
    $gd = ((Invoke-Git rev-parse --git-dir) | Select-Object -First 1).Trim()
    if (-not [IO.Path]::IsPathRooted($gd)) { $gd = Join-Path $repo $gd }
    return $gd
}
function Test-InProgress([string]$Op) {
    $gd = Get-GitDir
    if ($Op -eq 'rebase') { return (Test-Path -LiteralPath (Join-Path $gd 'rebase-merge')) -or (Test-Path -LiteralPath (Join-Path $gd 'rebase-apply')) }
    return (Test-Path -LiteralPath (Join-Path $gd 'CHERRY_PICK_HEAD')) -or (Test-Path -LiteralPath (Join-Path $gd 'sequencer'))
}
function Invoke-LogFix {
    # tools/log_entry.py check --fix; returns its output lines, records renumberings and numberings.
    $saved = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    try { $o = @(& py -I tools/log_entry.py check --fix --no-fetch 2>&1 | ForEach-Object { "$_" }); $code = $LASTEXITCODE } finally { $ErrorActionPreference = $saved }
    foreach ($l in $o) {
        if ($l -match '^renumbered ([A-Z])(\d+) -> ([A-Z])(\d+)') { $script:renumbered.Add([pscustomobject]@{ Pattern = "(?<![A-Za-z0-9])$($Matches[1])0*$($Matches[2])(?!\d)"; New = "$($Matches[3])$($Matches[4])" }) }
        if ($l -match '^numbered ([A-Z]new-[a-z0-9-]+) -> ([A-Z])(\d+)') { $script:renumbered.Add([pscustomobject]@{ Pattern = "(?<![A-Za-z0-9])$([regex]::Escape($Matches[1]))(?![A-Za-z0-9-])"; New = "$($Matches[2])$($Matches[3])" }) }
        if ($l -match '^(renumbered|numbered|renamed|regenerated|  note:|FAIL:)' -and $l -notmatch 'a rebase or merge is in progress') { Write-Host "push_main: log_entry: $l" }
    }
    return [pscustomobject]@{ Code = $code; Out = $o }
}
function Invoke-TableMerge([string]$Tool, [string]$Path) {
    # tools/<Tool>.py resolve: conflicts between rows of the backlog or the symbol table.
    $saved = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    try { $o = @(& py -I "tools/$Tool.py" resolve --path $Path 2>&1 | ForEach-Object { "$_" }); $code = $LASTEXITCODE } finally { $ErrorActionPreference = $saved }
    $o | Where-Object { $_ -like "${Tool}:*" } | ForEach-Object { Write-Host "push_main: $_" }
    return [pscustomobject]@{ Code = $code; Out = $o }
}
function Save-Ticket([long]$Arrival) {
    $null = New-Item -ItemType Directory -Force -Path (Split-Path $ticketFile)
    Write-JsonFile $ticketFile ([ordered]@{ repo = $repo; arrival_ticks = $Arrival; expires_utc = [DateTime]::UtcNow.AddMinutes($TicketMinutes).ToString('o') })
}
function Use-Ticket {
    # The arrival time to queue with: the ticket's when it is still valid, else now. One use only.
    $now = [DateTime]::UtcNow
    if (-not (Test-Path -LiteralPath $ticketFile)) { return $now.Ticks }
    $t = Read-JsonFile $ticketFile
    Remove-Item -LiteralPath $ticketFile -Force -ErrorAction SilentlyContinue
    if (-not $t -or $t.repo -ne $repo -or [long]$t.arrival_ticks -gt $now.Ticks -or ([DateTimeOffset]$t.expires_utc).UtcDateTime -lt $now) { return $now.Ticks }
    Write-Host "push_main: taking the queue place of $((New-Object DateTime ([long]$t.arrival_ticks), ([DateTimeKind]::Utc)).ToString('HH:mm:ss')) UTC again (the last run stopped on a documentation conflict)"
    return [long]$t.arrival_ticks
}
function Invoke-WithLogResolve([string]$Op, [string[]]$Start) {
    # git rebase/cherry-pick <Start>; stops on log/ and PROJECT_LOG.md are resolved with check --fix,
    # row conflicts in docs/FIDELITY_BACKLOG.md and docs/re/symbols.tsv with their merge tools.
    # Returns $null when it finished, else the reason (the operation is aborted).
    $env:GIT_EDITOR = 'true'
    try {
        $r = Invoke-GitRaw @Owner $Op @Start
        for ($i = 0; (Test-InProgress $Op) -and $i -lt 50; $i++) {
            $unmerged = @(Invoke-Git diff --name-only --diff-filter=U)
            $foreign = @($unmerged | Where-Object { $_ -notlike 'log/*' -and $_ -ne 'PROJECT_LOG.md' -and $_ -ne $BacklogPath -and $_ -ne $SymbolsPath })
            $script:docsConflict = $unmerged.Count -gt 0 -and -not @($unmerged | Where-Object { $_ -notlike 'log/*' -and $_ -notlike 'docs/*' -and $_ -notlike '*.md' }).Count
            if ($foreign.Count) { $null = Invoke-GitRaw $Op --abort; return "conflict outside log/ in $($foreign -join ', ')" }
            if (-not $unmerged.Count -and $r.Code -ne 0) {
                $null = Invoke-GitRaw $Op --abort; return "$Op stopped without a log conflict: $(($r.Out | Select-Object -Last 2) -join ' | ')" }
            foreach ($table in @(@('backlog_merge', $BacklogPath), @('symbols_merge', $SymbolsPath))) {
                if ($unmerged -notcontains $table[1]) { continue }
                $m = Invoke-TableMerge $table[0] $table[1]
                if ($m.Code -ne 0) {
                    $null = Invoke-GitRaw $Op --abort
                    return "conflict in $($table[1]) that $($table[0]).py cannot resolve: $(($m.Out | Where-Object { $_ -like "$($table[0]):*" } | Select-Object -Last 1) -replace '^\w+: (REFUSED: )?', '')" }
            }
            if (@($unmerged | Where-Object { $_ -ne $BacklogPath -and $_ -ne $SymbolsPath }).Count) {
                $null = Invoke-LogFix
                $left = @(Invoke-Git diff --name-only --diff-filter=U)
                if ($left.Count) { $null = Invoke-GitRaw $Op --abort; return "log_entry.py check --fix left $($left -join ', ') unmerged" }
            }
            $r = Invoke-GitRaw @Owner $Op --continue
        }
        if (Test-InProgress $Op) { $null = Invoke-GitRaw $Op --abort; return "$Op did not finish" }
        if ($r.Code -ne 0) { return "$Op failed: $(($r.Out | Select-Object -Last 2) -join ' | ')" }
        return $null
    } finally { Remove-Item Env:\GIT_EDITOR -ErrorAction SilentlyContinue }
}
function Set-BacklogNumbers([string]$Base, [string]$What) {
    # Placeholder backlog rows (`new-<slug>`) and rows under a number that main took meanwhile get
    # the next free numbers (tools/backlog_merge.py number). Returns $null or the failure reason;
    # the message patterns go to $script:renumbered and Complete-LogFix amends the commit.
    $saved = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    try { $o = @(& py -I tools/backlog_merge.py number --base $Base --path $BacklogPath 2>&1 | ForEach-Object { "$_" }); $code = $LASTEXITCODE } finally { $ErrorActionPreference = $saved }
    $o | Where-Object { $_ -like 'backlog_merge:*' } | ForEach-Object { Write-Host "push_main: $_" }
    if ($code -ne 0) { $script:docsConflict = $true; return "tools/backlog_merge.py number failed on ${What}: $(($o | Select-Object -Last 1) -replace '^backlog_merge: (REFUSED: )?', '')" }
    foreach ($line in $o) {
        if ($line -notmatch '^backlog_merge: numbered row (\S+) -> (\d+)$') { continue }
        $old = $Matches[1]; $new = $Matches[2]
        $pattern = if ($old -match '^\d+$') { "(?<=\b[Rr]ows?\s+(?:\d+\s*(?:,|and\b|/|&)\s*(?:and\s+)?)*)$old(?!\d|\.\d|\s+rows?\b)" }
                   else { "(?<![A-Za-z0-9-])$([regex]::Escape($old))(?![A-Za-z0-9-])" }
        $script:renumbered.Add([pscustomobject]@{ Pattern = $pattern; New = $new })
    }
    return $null
}

function Complete-LogFix([string]$What, [string]$Base) {
    # Backlog numbers (against $Base) and check --fix on HEAD's commit, then amend it (numbers, renumberings, indexes, message).
    # Returns $null or the failure reason. $script:renumbered collects since the caller reset it.
    # Untracked files under log/ that were there before (a session's draft entry for its next
    # item) are not part of the pushed commit: log_entry.py leaves them unnumbered and they are
    # never staged here (F1118).
    $why = Set-BacklogNumbers $Base $What
    if ($why) { return $why }
    $before = @(Invoke-Git ls-files --others --exclude-standard -- log PROJECT_LOG.md)
    $fix = Invoke-LogFix
    if ($fix.Code -ne 0) { return "tools/log_entry.py check --fix failed on ${What}: $(($fix.Out | Where-Object { $_ -like 'FAIL*' }) -join ' | ')" }
    $created = @(Invoke-Git ls-files --others --exclude-standard -- log PROJECT_LOG.md | Where-Object { $before -notcontains $_ })
    $changed = @(Invoke-Git status --porcelain --untracked-files=no -- log PROJECT_LOG.md) + @($created) + @(Invoke-Git status --porcelain --untracked-files=no)
    $msg = (Invoke-Git log -1 --format=%B) -join "`n"
    $newMsg = $msg
    foreach ($n in $script:renumbered) { $newMsg = [regex]::Replace($newMsg, $n.Pattern, $n.New) }
    if ($changed.Count -or $newMsg -ne $msg) {
        if ($changed.Count) { $null = Invoke-Git add -u -- log PROJECT_LOG.md; if ($created.Count) { $null = Invoke-Git add -- @created }; $null = Invoke-Git add -u }
        $file = Join-Path ([IO.Path]::GetTempPath()) "push_main-msg-$PID.txt"
        [IO.File]::WriteAllText($file, $newMsg.TrimEnd() + "`n")
        try { $null = Invoke-Git @Owner commit --amend -q -F $file } finally { Remove-Item -LiteralPath $file -Force -ErrorAction SilentlyContinue }
        Write-Host "push_main: amended $What ($(@($changed | Sort-Object -Unique).Count) path(s)$(if ($newMsg -ne $msg) { ', message numbered' }))"
    }
    return $null
}

function Sync-Main {
    # Step 1: fetch, rebase, log fixes. Returns the origin/main commit HEAD now sits on.
    $null = Invoke-Git fetch -q origin
    $base = Get-Rev 'origin/main'
    $ahead = @(Invoke-Git rev-list "$base..HEAD").Count
    if ($ahead -eq 0) { throw 'push_main: HEAD has no commit that origin/main lacks; nothing to push' }
    if ($ahead -gt 1) { Write-Host "push_main: WARNING $ahead commits ahead of origin/main; AGENTS.md asks for one squashed commit" }
    $dirty = @(Invoke-Git status --porcelain --untracked-files=no)
    if ($dirty.Count) { throw "push_main: uncommitted changes to tracked files ($($dirty.Count)); commit or drop them first" }
    $script:renumbered = New-Object System.Collections.Generic.List[object]
    $script:docsConflict = $false
    if ((Invoke-GitRaw merge-base --is-ancestor $base HEAD).Code -ne 0) {
        Write-Host "push_main: rebasing onto origin/main $($base.Substring(0, 12))"
        $why = Invoke-WithLogResolve 'rebase' @($base)
        if ($why) { throw "push_main: rebase: $why; rebase by hand, then run again" }
        if ((Get-Rev HEAD) -eq $base) { return $null }
    }
    $why = Complete-LogFix 'HEAD' $base
    if ($why) { throw "push_main: $why" }
    return $base
}

# prepush's status for a step that failed only because a program did not start (tools\start_failures.ps1).
$NoStart = '^prepush: \S+ FAIL \(.*Windows could not start a process'
function Invoke-Prepush([string[]]$Extra) {
    $a = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $prepush, '-NoFetch') + $Extra
    if ($Full) { $a += '-Full' }
    if ($NoCache) { $a += '-NoCache' }
    $saved = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    try { $o = @(& powershell.exe @a 2>&1 | ForEach-Object { "$_" }); $code = $LASTEXITCODE } finally { $ErrorActionPreference = $saved }
    return [pscustomobject]@{ Code = $code; Out = $o }
}

# ---- merge queue (item 7) -------------------------------------------------------------------------
function Write-JsonFile([string]$Path, $Object) {
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $Path) | Out-Null
    $tmp = "$Path.$PID.tmp"
    [IO.File]::WriteAllText($tmp, ($Object | ConvertTo-Json -Depth 5 -Compress))
    Move-Item -LiteralPath $tmp -Destination $Path -Force
}
function Read-JsonFile([string]$Path) {
    try { return ([IO.File]::ReadAllText($Path) | ConvertFrom-Json) } catch { return $null }
}
function Register-Pending([string]$Base, [string]$Tier) {
    # Lists this run's commits in the merge queue while it waits for the push lock.
    $name = '{0:D19}-{1}' -f [DateTime]::UtcNow.Ticks, $PID
    $path = Join-Path $pendingDir "$name.json"
    $start = Get-BuildLockProcessStart $PID
    Write-JsonFile $path ([ordered]@{
        pid = $PID; process_start = $start; repo = $repo; head = (Get-Rev HEAD); base = $Base
        commits = @(Invoke-Git rev-list --reverse "$Base..HEAD"); tier = $Tier; queued_utc = [DateTime]::UtcNow.ToString('o') })
    return $path
}
function Remove-Pending([string]$Path) {
    if (-not $Path) { return }
    foreach ($p in @($Path, ($Path -replace '\.json$', '.result.json'))) { Remove-Item -LiteralPath $p -Force -ErrorAction SilentlyContinue }
}
function Get-BatchCandidates {
    # Queued entries of live push_main runs, oldest first, without a result yet.
    if (-not (Test-Path -LiteralPath $pendingDir)) { return @() }
    $out = @()
    foreach ($f in @(Get-ChildItem -LiteralPath $pendingDir -Filter '*.json' | Where-Object { $_.Name -notlike '*.result.json' } | Sort-Object Name)) {
        $e = Read-JsonFile $f.FullName
        if (-not $e -or $e.pid -eq $PID) { continue }
        if (Test-Path -LiteralPath ($f.FullName -replace '\.json$', '.result.json')) { continue }
        $start = Get-BuildLockProcessStart ([int]$e.pid)
        if (-not $start -or ($e.process_start -and $start -ne $e.process_start)) { Remove-Item -LiteralPath $f.FullName -Force -ErrorAction SilentlyContinue; continue }
        $e | Add-Member -NotePropertyName File -NotePropertyValue $f.FullName -Force
        $out += $e
    }
    return $out
}
function Add-Batch($Only = $null) {
    # Cherry-picks queued commits onto HEAD; returns the entries taken (each with its new commits).
    # $Only: just these entries' files (the batch that passed before main moved); $null: any.
    $taken = @()
    foreach ($e in @(Get-BatchCandidates)) {
        if ($taken.Count -ge $BatchMax) { break }
        if ($null -ne $Only -and @($Only) -notcontains $e.File) { continue }
        $commits = @($e.commits)
        if (-not $commits.Count) { continue }
        $missing = @($commits | Where-Object { (Invoke-GitRaw cat-file -e "$_^{commit}").Code -ne 0 })
        if ($missing.Count) { $null = Invoke-GitRaw fetch -q $e.repo $e.head }
        if (@($commits | Where-Object { (Invoke-GitRaw cat-file -e "$_^{commit}").Code -ne 0 }).Count) {
            Write-Host "push_main: merge queue: skip pid $($e.pid): its commits are not reachable from here"; continue }
        $before = Get-Rev HEAD
        $script:renumbered = New-Object System.Collections.Generic.List[object]
        $why = $null; $new = @()
        foreach ($c in $commits) {
            $why = Invoke-WithLogResolve 'cherry-pick' @('--allow-empty', $c)
            if (-not $why) { $why = Complete-LogFix "pid $($e.pid)'s $($c.Substring(0, 12))" 'HEAD^' }
            if ($why) { break }
            $new += Get-Rev HEAD
        }
        if ($why) {
            Write-Host "push_main: merge queue: skip pid $($e.pid) ($why)"
            $null = Invoke-Git reset -q --hard $before
            continue
        }
        Write-Host "push_main: merge queue: took pid $($e.pid) ($($commits.Count) commit(s), $($e.repo))"
        $e | Add-Member -NotePropertyName NewCommits -NotePropertyValue $new -Force
        $taken += $e
    }
    return $taken
}
function Set-BatchResult($Entries, [string]$Status, [string]$Main) {
    foreach ($e in @($Entries)) {
        Write-JsonFile ($e.File -replace '\.json$', '.result.json') ([ordered]@{
            status = $Status; from = $e.head; commits = @($e.NewCommits); main = $Main; by_pid = $PID; by_repo = $repo; utc = [DateTime]::UtcNow.ToString('o') })
    }
}
function Test-PushedByBatch([string]$PendingFile) {
    # This run's queued commit went to main in another run's batch: returns that result, else $null.
    if (-not $PendingFile) { return $null }
    $r = Read-JsonFile ($PendingFile -replace '\.json$', '.result.json')
    if (-not $r -or $r.status -ne 'pushed') { return $null }
    if ($r.from -ne (Get-Rev HEAD)) { Write-Host "push_main: merge queue result names $($r.from), HEAD is another commit: ignored"; return $null }
    $null = Invoke-Git fetch -q origin
    $last = @($r.commits)[-1]
    if (-not $last -or (Invoke-GitRaw merge-base --is-ancestor $last 'origin/main').Code -ne 0) { Write-Host 'push_main: merge queue result names a commit origin/main lacks: ignored'; return $null }
    return $r
}

# Red main (header): one gh call, a banner on failure, never a stop.
function Show-MainCi {
    $gh = Get-Command gh -ErrorAction SilentlyContinue
    if (-not $gh) { Write-Host 'push_main: CI state of main unknown (no gh)'; return }
    try {
        $json = & $gh.Source run list --workflow CI --branch main --limit 5 --json 'databaseId,headSha,status,conclusion,url' 2>$null
        $runs = @(($json -join "`n") | ConvertFrom-Json | ForEach-Object { $_ } | Where-Object { $_.status -eq 'completed' })
    } catch { $runs = @() }
    if (-not $runs.Count) { Write-Host 'push_main: CI state of main unknown (gh run list gave nothing)'; return }
    $last = $runs[0]
    if ($last.conclusion -eq 'success') { Write-Host "push_main: CI on main green at $($last.headSha.Substring(0, 12))"; return }
    $jobs = ''
    try {
        $j = (& $gh.Source run view $last.databaseId --json jobs 2>$null) -join "`n" | ConvertFrom-Json
        $jobs = (@($j.jobs | Where-Object { $_.conclusion -eq 'failure' } | ForEach-Object { $_.name }) -join '; ')
    } catch { }
    Write-Host '================================================================================'
    Write-Host "push_main: CI ON MAIN IS RED: $($last.conclusion) at $($last.headSha.Substring(0, 12))$(if ($jobs) { " ($jobs)" })"
    Write-Host "push_main: $($last.url)"
    Write-Host 'push_main: fix main first, or make this push the fix (docs/TOOLCHAIN.md "Continuous integration")'
    Write-Host '================================================================================'
}

# Stale progress (header): one gh call in the tool, a banner when a release was not measured, never a stop.
function Show-ProgressState {
    $tool = Join-Path $repo 'tools\progress_report.py'
    $launcher = Get-Command py, python3, python -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $launcher -or -not (Test-Path -LiteralPath $tool)) { return }
    try { $out = @(& $launcher.Source -I $tool --stale 2>$null); $code = $LASTEXITCODE } catch { return }
    if ($code -ne 3) { return }
    Write-Host '================================================================================'
    Write-Host "push_main: $($out -join ' ')"
    Write-Host '================================================================================'
}

$lock = $null
$pending = $null
$result = 'FAILED'
$started = Get-Date
$batchFailed = $false
$retake = $null  # after a moved main: the queue files of the batch whose gate just passed
try {
    Show-MainCi
    Show-ProgressState
    if (-not $NoPrecheck) {
        $base0 = Sync-Main
        if (-not $base0) { $result = 'ALREADY ON MAIN: origin/main holds this change; nothing to push' }
        else {
            $pre = Invoke-Prepush @('-Precheck')
            $pre.Out | Where-Object { $_ -match '^prepush: (precheck|\S+ (pass|FAIL)|passed|FAILED)' } | ForEach-Object { Write-Host "  $_" }
            if ($pre.Code -ne 0) {
                $pre.Out | Select-Object -Last 30 | ForEach-Object { Write-Host "    $_" }
                throw "push_main: prepush -Precheck failed ($(if ($pre.Out -match $NoStart) { 'Windows could not start a process; run push_main again' } else { "the changed crate's own tests" })); nothing queued, nothing pushed"
            }
        }
    }
    for ($round = 1; $round -le $MaxRounds -and $result -eq 'FAILED'; $round++) {
        $own = $null
        try { $base = Sync-Main }
        catch {
            if ($lock -and $script:docsConflict) {
                Save-Ticket $arrival
                Write-Host "push_main: documentation conflict after the wait; this checkout keeps its queue place for $TicketMinutes min: resolve, commit and run push_main again"
            }
            throw
        }
        if (-not $base) { $result = 'ALREADY ON MAIN: origin/main holds this change; nothing to push'; break }
        $own = Get-Rev HEAD
        $plan = Invoke-Prepush @('-Plan')
        if ($plan.Code -ne 0) { $plan.Out | Select-Object -Last 20 | ForEach-Object { Write-Host "    $_" }; throw 'push_main: prepush -Plan failed' }
        $tierLine = @($plan.Out | Where-Object { $_ -like 'prepush: tier *' } | Select-Object -First 1)
        $tier = if ($tierLine -and $tierLine[0] -match '^prepush: tier (\w+)') { $Matches[1] } else { 'full' }
        $cachedPass = @($plan.Out | Where-Object { $_ -like '*cargo steps will be skipped*' }).Count -gt 0
        Write-Host "push_main: round $round, base $($base.Substring(0, 12)), HEAD $($own.Substring(0, 12)), tier $tier$(if ($cachedPass) { ' (cached pass)' })"
        if ($tier -ne 'docs' -and -not $cachedPass -and -not $lock) {
            $tierHold = if ($tier -eq 'crate') { 65 } else { 55 }
            # The push lock covers the gate's waits for the build and gpu locks (each up to a
            # holder's limit) and both holds.
            $hold = 2 * $tierHold + 60
            # Listed in the merge queue only while waiting: the entry names the commits as they are
            # now, and a holder cannot take it once this run holds the lock.
            if (-not $DryRun -and -not $NoBatch) { $pending = Register-Pending $base $tier }
            $arrival = if ($DryRun) { [DateTime]::UtcNow.Ticks } else { Use-Ticket }
            $lock = Enter-BuildLock -Kind push -Priority -QueueTicks $arrival -Purpose "push_main: prepush $tier, rebase to push" -HoldMinutes $hold
            if ($pending) {
                $done = Test-PushedByBatch $pending
                Remove-Pending $pending; $pending = $null
                if ($done) {
                    $null = Invoke-Git reset -q --keep 'origin/main'
                    $result = "PUSHED (batched by pid $($done.by_pid), $($done.by_repo)) as $(@($done.commits)[-1].Substring(0, 12)); HEAD reset to origin/main"
                    break
                }
            }
            # main may have moved while this waited: rebase again before testing.
            $round--; continue
        }
        $batch = @()
        if ($lock -and -not $NoBatch -and -not $DryRun -and -not $batchFailed) {
            $batch = @(Add-Batch $retake)
            if ($batch.Count) { $plan = Invoke-Prepush @('-Plan') }
            if ($null -ne $retake -and -not @($plan.Out | Where-Object { $_ -like '*cargo steps will be skipped*' }).Count) {
                Write-Host 'push_main: merge queue: code moved too, the last pass does not cover this; collecting the batch anew'
                $null = Invoke-Git reset -q --hard $own
                $batch = @(Add-Batch)
                if ($batch.Count) { $plan = Invoke-Prepush @('-Plan') }
            }
            $retake = $null
            if ($batch.Count) {
                $tierLine = @($plan.Out | Where-Object { $_ -like 'prepush: tier *' } | Select-Object -First 1)
                $tier = if ($tierLine -and $tierLine[0] -match '^prepush: tier (\w+)') { $Matches[1] } else { 'full' }
                Write-Host "push_main: merge queue: one $tier gate for this commit and $($batch.Count) queued one(s)"
            }
        }
        $check = Invoke-Prepush @('-Priority')
        $check.Out | Where-Object { $_ -match '^prepush: (tier |\S+ (pass|FAIL)|passed|FAILED|cargo steps)' } | ForEach-Object { Write-Host "  $_" }
        if ($check.Code -ne 0) {
            if ($batch.Count) {
                Write-Host "push_main: merge queue: the batch gate failed; marking $($batch.Count) entr(y/ies) batch-failed and testing this commit alone"
                Set-BatchResult $batch 'batch-failed' ''
                $null = Invoke-Git reset -q --hard $own
                $batchFailed = $true
                $round--; continue
            }
            $check.Out | Select-Object -Last 30 | ForEach-Object { Write-Host "    $_" }
            throw "push_main: prepush failed$(if ($check.Out -match $NoStart) { ' (Windows could not start a process; run push_main again)' }); nothing pushed"
        }
        $null = Invoke-Git fetch -q origin
        $now = Get-Rev 'origin/main'
        if ($now -ne $base) {
            Write-Host "push_main: origin/main moved to $($now.Substring(0, 12)) during the check; next round$(if ($lock) { ', the push lock is kept' })"
            if ($lock) { $retake = @($batch | ForEach-Object { $_.File }) }
            if ($batch.Count) { $null = Invoke-Git reset -q --hard $own }
            continue
        }
        if ($DryRun) { $result = "DRY RUN: would push $((Get-Rev HEAD).Substring(0, 12)) onto $($base.Substring(0, 12))"; break }
        $push = Invoke-GitRaw push origin HEAD:main
        if ($push.Code -eq 0) {
            $head = Get-Rev HEAD
            if ($batch.Count) { Set-BatchResult $batch 'pushed' $head }
            $result = "PUSHED $($head.Substring(0, 12)) onto $($base.Substring(0, 12))$(if ($batch.Count) { " with $($batch.Count) queued commit set(s) of pid $(@($batch | ForEach-Object { $_.pid }) -join ', ')" })"
            break
        }
        Write-Host "push_main: push rejected ($(($push.Out | Select-Object -Last 2) -join ' | ')); next round"
        if ($lock) { $retake = @($batch | ForEach-Object { $_.File }) }
        if ($batch.Count) { $null = Invoke-Git reset -q --hard $own }
    }
    if ($result -eq 'FAILED') { throw "push_main: gave up after $MaxRounds rounds; main kept moving" }
} finally {
    if ($lock) { Exit-BuildLock $lock -Outcome $(if ($result -match '^(PUSHED|DRY RUN|ALREADY ON MAIN)') { 'ok' } else { 'failed' }); $lock = $null }
    Remove-Pending $pending
}
Write-Host ("push_main: {0} in {1} s" -f $result, [int]((Get-Date) - $started).TotalSeconds)
exit 0
