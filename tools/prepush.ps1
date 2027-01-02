<#
.SYNOPSIS
Pre-push checks, scaled to what the branch changed (docs/TOOLCHAIN.md "Pre-push tiers").

.DESCRIPTION
Classifies every file changed since the merge base with origin/main (committed, uncommitted and
untracked) and runs the checks of the highest tier any file needs. Windows PowerShell 5.1.

    powershell -NoProfile -ExecutionPolicy Bypass -File tools\prepush.ps1          # check
    powershell -NoProfile -ExecutionPolicy Bypass -File tools\prepush.ps1 -Plan    # classify only
    powershell -NoProfile -ExecutionPolicy Bypass -File tools\prepush.ps1 -Full    # everything
    powershell -NoProfile -ExecutionPolicy Bypass -File tools\prepush.ps1 -NoCache # ignore recorded passes
    powershell -NoProfile -ExecutionPolicy Bypass -File tools\prepush.ps1 -Precheck # changed crates only

Tiers (each also runs the ones above it):
  docs       no cargo. git diff --check (conflict markers fail), relative Markdown links on added
             lines must point at existing files (links into local/ and vendored third_party/
             files are not checked: their upstream links point at rustdoc pages), changed
             .ps1 files must parse, changed .py files must parse, tools/log_entry.py check
             when that tool exists, tools/fidelity_progress.py (the table check of the
             "Fidelity backlog items" workflow) when docs/FIDELITY_BACKLOG.md or that tool
             changed (F1036), and no text file under third_party/ may contain CR (F877).
  crate      the changed leaf crates only: their release tests with --include-ignored (a crate
             without local tests, such as grid-probes, gets its release Clippy -D warnings
             instead); for grid-app also the render smoke (one offscreen frame of the release
             grid-app, F714).
  workspace  the release test suite of the whole workspace with --include-ignored and the
             render smoke.
  full       workspace + rebuild grid-opponent-race and grid-soak, the identity check against
             tools/identity.tsv and grid-soak quick: the AGENTS.md "Check levels" gate.

Decision table, first matching row wins; a path no row names is full:
  LICENSES/**, third_party/README.md                       docs   (licence texts, vendoring notes)
  third_party/<crate>/**, Cargo.lock, crates/*/Cargo.toml, crates/*/build.rs
                                                           the members that depend on the changed
                                                           packages (tools/dep_affected.py, Cargo.lock's
                                                           reverse graph, F994 item 2): crate when
                                                           they are only grid-app and grid-probes,
                                                           else full; full when the graph is unreadable
  Cargo.toml (root), rust-toolchain*, .cargo/**            full   (patches, toolchain, flags)
  crates/grid-world/**                                     full   (the simulation itself)
  crates/grid-tools/src/bin/grid-opponent-race.rs, grid-soak.rs
                                                           full   (the identity and soak tools)
  crates/grid-tools/src/bin/** (other CLIs)                crate grid-tools (leaf binaries)
  crates/grid-tools/**  (library)                          full   (Session, AI, physics glue that
                                                                   the race tool and grid-soak run)
  crates/grid-formats/src/lib.rs                           full
  crates/grid-formats/src/<module>.rs, <module>/**         full if the module is "sim-reachable",
                                                           else workspace (below)
  crates/grid-formats/tests|examples|benches/**            crate grid-formats
  crates/grid-formats/**  (other)                          full
  crates/grid-app/**                                       crate grid-app
  settings/**, android/app/src/main/assets/grid-import/settings.ini
                                                           crate grid-app (its tests read them)
  recomplauncher.json                                      crate grid-app (player.rs compares its flags)
  crates/grid-probes/**                                    crate grid-probes (Clippy only; no tests)
  crates/** (other)                                        full
  tools/**                                                 docs, unless Rust code (not a comment) names the
                                                           file (then workspace); tools/identity.tsv
                                                           is full
  docs/**, log/**, *.md, LICENSE, .gitignore, .gitattributes, .githooks/**, .github/**, *.cmd (launchers/), android/**
                                                           docs (launchers: build gate smoke;
                                                           android/: build an APK yourself)

Why grid-app is a crate tier: the dependency graph is grid-formats -> grid-tools -> grid-app,
grid-world -> grid-tools (grid-world has no dependencies; grid-probes depends on formats, world
and tools). grid-opponent-race and grid-soak are grid-tools binaries, so nothing in grid-app or
grid-probes can change an identity hash or a soak result. grid-app's own behaviour is covered by
its tests (here) and the build gate (tools\build_gate.ps1, before every playable).

"Sim-reachable" grid-formats modules are computed from the source at every run: the modules that
grid-tools or grid-world name through grid_formats::..., closed over grid-formats' own
crate::/super:: references in both directions (a module the reachable code uses, and a module
that uses reachable code, since it could add impls to reachable types). Only modules outside
that set (pure presentation readers such as the ETC2 decoder) take the workspace tier.

Order and locks (F994 item 1): sanity; under the build lock (tools\build_lock.ps1) Clippy,
the grid-app build (workspace, full, crate grid-app), the race/soak build (full) and every test
step's compile (`cargo test ... --no-run`); the build lock is given back, then identity (full;
no lock: deterministic, CPU only), and under the gpu lock the render smoke and the test runs;
grid-soak quick (full) without a lock. Another session can compile while this gate's tests run,
and a gate's test runs never hold up other sessions' builds. The test runs still compile the
doctests (rustdoc builds them as it runs them), under the gpu lock. The cheap checks that fail
most come first. The render smoke (F714) draws one offscreen frame through the GPU, which no test
does: a non-zero exit or a caught wgpu error fails it. A lock is given back after a failure.
-Priority (push_main passes it, item 3) queues both locks before every ordinary waiter.

Test runner (F994 item 6, F1090): when cargo-nextest is
installed (`cargo nextest`, ~\.cargo\bin) the test runs that name their targets (--lib, --bins,
--bin, --test: test-workspace, test-grid-app, test-grid-formats, test-grid-tools*, test-grid-world) run as
`cargo nextest run <same selection> --no-fail-fast --run-ignored all`: the same tests (a target
selection runs no doctests), each in its own process, binaries in parallel instead of one after
another (workspace suite 187.5 s -> 103.6 s, docs/TOOLCHAIN.md "Test runner"). The compile steps
stay `cargo test ... --no-run`; nextest reuses their output. test-grid-app names its targets
too (--lib --bins --test *): its lib is a cdylib, which has no doctests, so this is the same set
of tests as plain `cargo test -p grid-app`, and its GPU tests get the nextest.toml rules below
(under plain cargo test bin_buffer_upload aborted alone with no retry, 2 December). GRID_TEST_RUNNER=cargo
forces cargo test everywhere; without cargo-nextest the gate runs cargo test as before.
.config/nextest.toml runs the tests that open a GPU device alone, with two retries for those only;
a test that passed only on a retry is named in the step status ("N flaky, passed on a retry").

Android Clippy (L11 of docs/LEFTOVER_AUDIT_2026-12-02.md): whenever the render smoke runs
(grid-app in the crate tier, the workspace and full tiers), the gate also runs
`tools\build_android.ps1 -Clippy` (`cargo ndk -t arm64-v8a clippy --release --lib -p grid-app
-- -D warnings` on the seeded Android artifacts) under the same build-lock hold. Desktop
Clippy does not compile `cfg(target_os = "android")` code, so F779's Android E0425 and the 15
dead-code errors it hid passed every tier. Without the Android tools (build_android.ps1's
default C:\Users\debros\Tools) the step reports "skipped (no Android tools)", not a pass;
GRID_PREPUSH_ANDROID=0 skips it on purpose. Limit 20 min.

Clippy moved to CI (F1462): since this entry the gates run no Windows, Linux or Android
Clippy by default. The GitHub CI runs all three on every push to main (docs/TOOLCHAIN.md,
"Continuous integration"), and push_main prints a red banner when the newest finished run on
main failed. Clippy errors are then fixed after the push instead of blocking it: the steps cost
5-7 min of build-lock time per gate, and about half of push_main's time was other gates' lock
waits. The exception is a crate with no local test step (grid-probes, settings, a minor
grid-tools CLI): its own Clippy stays, so it still compiles before the push. -Clippy (or
GRID_PREPUSH_CLIPPY=1) restores the steps described in the next two paragraphs.

Little memory: a test step's compile builds the grid-app binary and its test program at the same
time, two compilers of about 7.5 GB each. With less than 24 GiB of free commit when the step
starts, the binary is built first in a cargo call of its own (tools\build_order.ps1); the second
call reuses it. The step's status says which way was taken.

Compiler warnings: a build step whose log holds a warning from crates/ fails and names the first
one (tools\crate_warnings.ps1). It only reads the log, so it costs no build time. Steps covered by
a cached pass or skipped print nothing; the summary calls them unchecked.

Programs that do not start: a step that fails only because Windows could not start a process
(0xC0000142, too many processes in the session) says so in its status instead of looking like a
build error (tools\start_failures.ps1). It still fails; run the gate again.

Tests that do not end: when a nextest step failed only because processes did not end after their test
had printed "ok" (at most 3 in a gate, tools\hang_rerun.ps1), exactly these tests run once more, alone.
The step passes when each of them passes and ends; its status names them, and every case is a line in
C:\cargo-build\build-lock\hung-tests.log. Anything else keeps the failure.

Linux Clippy (F1461): the GitHub CI's Linux job runs `cargo clippy --release --workspace
--all-targets -- -D warnings` on ubuntu-24.04. Desktop Clippy on Windows compiles away
`cfg(windows)` code, so an item that only Windows code uses (row 198's DX12_LOSS static) is dead
code only on Linux: it passed every tier and turned main red for six pushes, the third Linux-only
CI failure after F913 and F1388. Wherever Clippy runs (all tiers but docs, and -Precheck) the gate
also runs `tools\linux_clippy.ps1` (the changed crates, or the workspace from the workspace tier
up) in WSL2 Ubuntu-24.04 under the same build-lock hold. Without WSL, the distribution or cargo
in it the step reports "skipped (no WSL Linux toolchain)", not a pass; GRID_PREPUSH_LINUX=0
skips it on purpose. Limit 20 min (a cold target dir takes about 130 s, docs/TOOLCHAIN.md).

Pass cache (v2): a run whose steps all passed records them (name and command) under its code key
in C:\cargo-build\prepush-cache (machine-wide). The key is the content of every non-documentation
path, this script, the toolchain and the private inputs; not the tier. A later run with the same
key skips every step a recorded pass covers: the same step with the same command, clippy-crates
by clippy-workspace, test-grid-formats by test-workspace, and a build step when every step that
runs its output is covered. Passes with one key accumulate, so a full pass covers a later crate
gate, and a crate or precheck pass covers its own steps in a later full gate (typically after a
rebase onto docs/log-only commits or after log_entry.py check --fix). -NoCache runs everything.
Details: Get-CodeKey below and docs/TOOLCHAIN.md "Pre-push tiers".

Precheck (-Precheck, F994 item 5; push_main runs it before it queues for a gate): 10 of the
12 full gates that failed between 20 and 27 November 2026 failed in the changed crate's own
Clippy or tests. -Precheck runs sanity and the tests of the changed crates only (Clippy only with -Clippy or for a crate without tests) (paths
under crates/<name>/ and the members a dependency change reaches), without priority, and records
the pass. It does nothing when the gate's tier is docs or crate (the gate is the same work), when
the gate already passed with this code key, or when no crate changed. Tests: grid-app and
grid-formats as in the crate tier, grid-tools --lib --bins, grid-world --lib; grid-probes Clippy only.

Helper machine (docs/TOOLCHAIN.md "Helper machine for push gates"): when C:\cargo-build\gate-helper.json names a helper program and
its `probe` answers, the cargo, render smoke and soak steps run there on this working tree, without
this PC's locks, while the identity check (its hashes are Windows hashes) runs here. The gate stays
completely local when the helper is off (-Local, GRID_GATE_HELPER=0, no such file) or does not
answer, and when the change needs Windows (Get-WindowsReason): dependencies, manifests or the
toolchain; sound, input and force feedback files; functions that hold Windows-only code or stand in
it (tools/windows_reason.py). Helper
steps carry " @helper" in their command, so a pass there never covers a local step; a local pass
covers the helper's step. The coordinator runs -Full -Local on main once a day.
A gate or precheck on the helper also runs CI's Linux Clippy (`clippy --release --workspace --all-targets
-- -D warnings`) beside its other steps; a finding stops the push. It does not see code that only
Windows or Android compiles: CI's other two Clippy jobs do.

Time limits (docs/TOOLCHAIN.md "Build lock"): every step but
sanity has a deadline of about twice its longest passing run in 225 gates (2026-11-23), at least
10 min: clippy 20 (162 s; a cold build dir checks every dependency), build-grid-app 40 (868 s;
an unseeded release build 1607 s), build-race-soak 10 (268 s), identity 10 (88 s), render-smoke 5
(44 s), crate tests 40 (1127 s), test-workspace 45 (1258 s), soak-quick 10 (233 s); a test step's
compile (build-test-*) has its test step's limit. A locked step's deadline is capped by the hold
limit of the lock it runs under (-HoldMinutes; crate 65 = 2 x 1925 s, workspace and full 55 =
2 x 1636 s), counted from that lock's acquisition. A step that reaches its deadline is
stopped with its whole process tree, orphaned test binaries included (Invoke-BuildLockProcess),
fails as TIMEOUT with exit 124, quotes libtest's "has been running for over 60 seconds" lines and
the last 15 log lines, and the gate gives the lock back.

Logs: -Out (default local\prepush\<time>), one file per step plus summary.md. Exit code 0 when
every check passed (or sanity passed and the cached pass covers the rest).
#>
param(
    # Run the full gate whatever changed.
    [switch]$Full,
    # Print the classification and the planned steps, run nothing.
    [switch]$Plan,
    # Compare with this ref (default origin/main, fetched first unless -NoFetch).
    [string]$Base = 'origin/main',
    [switch]$NoFetch,
    [string]$GameRoot = 'C:\Program Files (x86)\Steam\steamapps\common\Grid',
    # Folder with body-contact-directions.bin, body-impact-parameters.bin,
    # deformation-parameters.bin and ai-driver-characteristics.tsv (default: this checkout's
    # local\, else the main checkout's local\).
    [string]$PrivateDir,
    [string]$Out,
    # Run the remaining steps after a failure (default: stop at the first one).
    [switch]$KeepGoing,
    # Run the cargo steps even when the pass cache has a pass for the same code key.
    [switch]$NoCache,
    # Hold limit of the gate's build lock in minutes (default by tier: crate 65, workspace and
    # full 55; "Time limits" below).
    [double]$HoldMinutes = 0,
    # Queue the gate's locks before every ordinary waiter (push_main passes it; F994 item 3).
    [switch]$Priority,
    # Only the changed crates' Clippy and tests, before queueing a gate ("Precheck" above).
    [switch]$Precheck,
    # Also run the Windows, Linux and Android Clippy steps that moved to CI ("Clippy moved to
    # CI" above); GRID_PREPUSH_CLIPPY=1 does the same.
    [switch]$Clippy,
    # Run every step on this PC ("Helper machine" above); GRID_GATE_HELPER=0 does the same.
    [switch]$Local
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'build_lock.ps1')
. (Join-Path $PSScriptRoot 'crate_warnings.ps1')
. (Join-Path $PSScriptRoot 'build_order.ps1')
. (Join-Path $PSScriptRoot 'start_failures.ps1')
. (Join-Path $PSScriptRoot 'hang_rerun.ps1')
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH" }
$repo = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
Set-Location -LiteralPath $repo
$TierNames = @('docs', 'crate', 'workspace', 'full')

function Invoke-Git {
    $saved = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    try { $o = & git @args 2>$null; $code = $LASTEXITCODE } finally { $ErrorActionPreference = $saved }
    if ($code -ne 0) { throw "git $($args -join ' ') failed ($code)" }
    return $o
}

# ---- what changed ----------------------------------------------------------------------------
if (-not $NoFetch -and $Base -like 'origin/*') {
    $saved = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    & git fetch -q origin 2>$null
    if ($LASTEXITCODE -ne 0) { Write-Host 'prepush: git fetch failed; using the last fetched origin/main' }
    $ErrorActionPreference = $saved
}
$mergeBase = (Invoke-Git merge-base $Base HEAD | Select-Object -First 1).Trim()
$baseHead = (Invoke-Git rev-parse $Base | Select-Object -First 1).Trim()
$head = (Invoke-Git rev-parse HEAD | Select-Object -First 1).Trim()
$changed = New-Object System.Collections.Generic.List[string]
foreach ($p in @(Invoke-Git diff --no-renames --name-only "$mergeBase" HEAD) + @(Invoke-Git diff --no-renames --name-only HEAD) + @(Invoke-Git ls-files --others --exclude-standard)) {
    if ($p -and -not $changed.Contains($p)) { $changed.Add($p) }
}

# ---- grid-formats modules the simulation can reach --------------------------------------------
function Get-ModuleRefs([string]$Text, [string[]]$Prefixes, [hashtable]$Modules) {
    $found = @{}
    foreach ($prefix in $Prefixes) {
        foreach ($m in [regex]::Matches($Text, "\b$prefix\s*::\s*")) {
            $i = $m.Index + $m.Length
            if ($i -lt $Text.Length -and $Text[$i] -eq '{') {
                $depth = 0; $j = $i
                for (; $j -lt $Text.Length; $j++) {
                    if ($Text[$j] -eq '{') { $depth++ } elseif ($Text[$j] -eq '}') { $depth--; if ($depth -eq 0) { break } }
                }
                $block = $Text.Substring($i, [Math]::Min($j, $Text.Length - 1) - $i + 1)
                foreach ($w in [regex]::Matches($block, '\b[a-z_][a-z0-9_]*\b')) { if ($Modules.ContainsKey($w.Value)) { $found[$w.Value] = $true } }
            } else {
                $w = [regex]::Match($Text.Substring($i, [Math]::Min(80, $Text.Length - $i)), '^[a-z_][a-z0-9_]*')
                if ($w.Success -and $Modules.ContainsKey($w.Value)) { $found[$w.Value] = $true }
            }
        }
    }
    return @($found.Keys)
}

function Get-RustText([string]$Path) {
    if (Test-Path -LiteralPath $Path -PathType Container) {
        return (@(Get-ChildItem -LiteralPath $Path -Recurse -Filter '*.rs' -File | ForEach-Object { [IO.File]::ReadAllText($_.FullName) }) -join "`n")
    }
    if (Test-Path -LiteralPath $Path) { return [IO.File]::ReadAllText($Path) }
    return ''
}

function Get-SimReachableFormats {
    $src = Join-Path $repo 'crates\grid-formats\src'
    $modules = @{}
    foreach ($m in [regex]::Matches([IO.File]::ReadAllText((Join-Path $src 'lib.rs')), '(?m)^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+([a-z_][a-z0-9_]*)\s*;')) {
        $modules[$m.Groups[1].Value] = $true
    }
    $deps = @{}
    foreach ($name in @($modules.Keys)) {
        $text = (Get-RustText (Join-Path $src "$name.rs")) + "`n" + (Get-RustText (Join-Path $src $name))
        $deps[$name] = @(Get-ModuleRefs $text @('crate', 'super') $modules | Where-Object { $_ -ne $name })
    }
    $users = (Get-RustText (Join-Path $repo 'crates\grid-tools\src')) + "`n" + (Get-RustText (Join-Path $repo 'crates\grid-world\src'))
    $reach = @{}
    foreach ($m in @(Get-ModuleRefs $users @('grid_formats') $modules)) { $reach[$m] = $true }
    do {
        $grew = $false
        foreach ($name in @($modules.Keys)) {
            if ($reach.ContainsKey($name)) { continue }
            $usesReachable = @($deps[$name] | Where-Object { $reach.ContainsKey($_) }).Count -gt 0
            $usedByReachable = @($reach.Keys | Where-Object { $deps[$_] -contains $name }).Count -gt 0
            if ($usesReachable -or $usedByReachable) { $reach[$name] = $true; $grew = $true }
        }
    } while ($grew)
    return [pscustomobject]@{ Modules = @($modules.Keys | Sort-Object); Reachable = $reach }
}

function Get-Python {
    if ($env:GRID_PYTHON -and (Test-Path -LiteralPath $env:GRID_PYTHON)) { return $env:GRID_PYTHON }
    # The py launcher (Python Install Manager), as tools/log_entry.py documents; then a python
    # that is not the Microsoft Store stub; then the Codex runtime's interpreter.
    $saved = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    try {
        foreach ($c in @(Get-Command py -ErrorAction SilentlyContinue) + @(Get-Command python, python3 -ErrorAction SilentlyContinue | Where-Object { $_.Source -notlike '*\WindowsApps\*' })) {
            $null = & $c.Source --version 2>&1
            if ($LASTEXITCODE -eq 0) { return $c.Source }
        }
    } finally { $ErrorActionPreference = $saved }
    $codex = Join-Path $env:USERPROFILE '.cache\codex-runtimes\codex-primary-runtime\dependencies\python\python.exe'
    if (Test-Path -LiteralPath $codex) { return $codex }
    return $null
}

# ---- classification ---------------------------------------------------------------------------
# Lines of Rust code that name one of the strings (a test reading a tools/ file); comment lines
# and Cargo.toml comments do not count (grid-app's Cargo.toml mentions tools/build_android.ps1).
function Get-RustNaming([string[]]$Strings) {
    $patterns = @($Strings | Where-Object { $_ })
    if (-not $patterns.Count) { return @() }
    # The patterns go through a file: hundreds of -e arguments overflow the command line.
    $file = Join-Path ([IO.Path]::GetTempPath()) "prepush-patterns-$PID.txt"
    [IO.File]::WriteAllText($file, (($patterns -join "`n") + "`n"))
    $saved = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    try {
        $out = @(& git grep -n -F -f $file -- 'crates/*.rs' 2>$null); $code = $LASTEXITCODE
    } finally { $ErrorActionPreference = $saved; Remove-Item -LiteralPath $file -ErrorAction SilentlyContinue }
    if ($code -gt 1) { throw "git grep for tools/ names failed ($code)" }
    return @($out | Where-Object { $_ -notmatch '^[^:]+:\d+:\s*//' })
}

$script:formats = $null
function Get-Class([string]$Path) {
    $p = $Path.Replace('\', '/')
    $leaf = Split-Path -Leaf $p
    function New-Class([int]$tier, [string]$crate, [string]$why) { [pscustomobject]@{ Path = $p; Tier = $tier; Crate = $crate; Reason = $why } }
    if ($p -like 'LICENSES/*' -or $p -eq 'third_party/README.md') { return New-Class 0 '' 'licence texts or vendoring notes: no build reads them' }
    # Tier -1: resolved below through the dependency graph (tools/dep_affected.py).
    if ($p -like 'third_party/*' -or $p -eq 'Cargo.lock' -or $p -match '^crates/[^/]+/(Cargo\.toml|build\.rs)$') { return New-Class -1 '' 'dependency change' }
    if ($p -eq 'Cargo.toml' -or $p -like 'rust-toolchain*' -or $p -like '.cargo/*') { return New-Class 3 '' 'workspace manifest (patches, profiles), toolchain or build flags' }
    if ($p -like 'crates/grid-world/*') { return New-Class 3 '' 'grid-world: the simulation every check runs' }
    if ($p -match '^crates/grid-tools/src/bin/(grid-opponent-race|grid-soak)\.rs$') { return New-Class 3 '' 'the identity/soak tool itself' }
    if ($p -like 'crates/grid-tools/src/bin/*') { return New-Class 1 'grid-tools' 'a grid-tools CLI other than the race and soak tools' }
    if ($p -like 'crates/grid-tools/*') { return New-Class 3 '' 'grid-tools library: run by grid-opponent-race and grid-soak' }
    if ($p -eq 'crates/grid-formats/src/lib.rs') { return New-Class 3 '' 'grid-formats crate root' }
    if ($p -match '^crates/grid-formats/src/([a-z_][a-z0-9_]*)(\.rs|/)') {
        $module = $Matches[1]
        if (-not $script:formats) { $script:formats = Get-SimReachableFormats }
        if ($script:formats.Reachable.ContainsKey($module)) { return New-Class 3 '' "grid-formats::$module is reachable from grid-tools/grid-world" }
        if ($script:formats.Modules -contains $module) { return New-Class 2 '' "grid-formats::$module is not reachable from the simulation; its users still need the workspace tests" }
        return New-Class 3 '' "grid-formats/src file outside the known modules"
    }
    if ($p -match '^crates/grid-formats/(tests|examples|benches)/') { return New-Class 1 'grid-formats' 'grid-formats tests/examples' }
    if ($p -like 'crates/grid-formats/*') { return New-Class 3 '' 'other grid-formats file' }
    if ($p -like 'crates/grid-app/*') { return New-Class 1 'grid-app' 'grid-app: no check of the simulation depends on it' }
    if ($p -like 'settings/*' -or $p -eq 'android/app/src/main/assets/grid-import/settings.ini') { return New-Class 1 'grid-app' 'settings profiles: read by grid-app tests' }
    if ($p -eq 'recomplauncher.json') { return New-Class 1 'grid-app' 'RecompLauncher manifest: a grid-app test reads it' }
    if ($p -like 'crates/grid-probes/*') { return New-Class 1 'grid-probes' 'research probes (no tests, Clippy only)' }
    if ($p -like 'crates/*') { return New-Class 3 '' 'unknown crate path' }
    if ($p -eq 'tools/identity.tsv') { return New-Class 3 '' 'identity hashes' }
    if ($p -like 'tools/*') {
        # A bare README.md in Rust means another folder's file (assets/sounds), not the generated tool index.
        $hits = @(Get-RustNaming $(if ($leaf -eq 'README.md') { @($p) } else { @($p, $leaf) }))
        if ($hits.Count) { return New-Class 2 '' "tool named by crate source ($(($hits[0] -split ':')[0]))" }
        return New-Class 0 '' 'tool script, not used by any crate'
    }
    if ($p -like '.github/*') { return New-Class 0 '' 'GitHub Actions CI: runs on GitHub, not a cargo input (docs/TOOLCHAIN.md, "Continuous integration")' }
    if ($p -like 'site/*') { return New-Class 0 '' 'project website: Hugo source built by .github/workflows/pages.yml, not a cargo input (docs/PROJECT_SITE.md)' }
    if ($p -like 'android/*') { return New-Class 0 '' 'Android project files: no cargo check covers them; build an APK (tools\build_android.ps1)' }
    if ($p -like '*.cmd') { return New-Class 0 '' 'launcher: covered by the build gate smoke runs, not here' }
    if ($p -like 'docs/*' -or $p -like 'log/*' -or $p -like '.githooks/*' -or $p -like '*.md' -or $p -in @('LICENSE', '.gitignore', '.gitattributes')) {
        return New-Class 0 '' 'documentation' }
    return New-Class 3 '' 'path not in the decision table'
}

$classes = @($changed | ForEach-Object { Get-Class $_ })
# Dependency changes (F994 item 2): the workspace members that depend on a changed vendored
# crate, a changed Cargo.lock package or a member manifest, through Cargo.lock's reverse graph.
# Only grid-app and grid-probes are leaves no simulation check runs; anything else is full.
$depMembers = @()
$depClasses = @($classes | Where-Object { $_.Tier -lt 0 })
if ($depClasses.Count) {
    $dep = $null; $depWhy = ''
    $python = Get-Python
    if (-not $python) { $depWhy = 'no Python to read the dependency graph (GRID_PYTHON)' }
    else {
        $saved = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
        $json = & $python -I (Join-Path $repo 'tools\dep_affected.py') --repo $repo --base $mergeBase @($depClasses | ForEach-Object { $_.Path }) 2>$null
        $depCode = $LASTEXITCODE
        $ErrorActionPreference = $saved
        try { $dep = ($json -join "`n") | ConvertFrom-Json } catch { $dep = $null }
        if ($depCode -ne 0 -or -not $dep -or $dep.error) { $depWhy = "dependency graph unreadable ($(if ($dep -and $dep.error) { $dep.error } else { "exit $depCode" }))"; $dep = $null }
    }
    if ($dep) { $depMembers = @($dep.members | Where-Object { $_ }) }
    $outside = @($depMembers | Where-Object { @('grid-app', 'grid-probes') -notcontains $_ })
    $unmapped = if ($dep) { @($dep.unmapped) } else { @() }
    $classes = @($classes | ForEach-Object {
        if ($_.Tier -ge 0) { return $_ }
        $c = @()
        if (-not $dep) { $t = 3; $r = $depWhy }
        elseif ($unmapped -contains $_.Path) { $t = 3; $r = 'dependency change that names no package' }
        elseif ($outside.Count) { $t = 3; $r = "dependency change reaches $($outside -join ', ') (Cargo.lock graph)" }
        elseif (-not $depMembers.Count) { $t = 3; $r = 'dependency change that reaches no workspace member' }
        else { $t = 1; $c = $depMembers; $r = "dependency change reaches only $($depMembers -join ', ') (Cargo.lock graph)" }
        [pscustomobject]@{ Path = $_.Path; Tier = $t; Crate = $c; Reason = $r }
    })
}
$tier = 0
foreach ($c in $classes) { if ($c.Tier -gt $tier) { $tier = $c.Tier } }
$why = if ($Full) { '-Full' } elseif ($classes.Count -eq 0) { 'no changes against the merge base' } else { (@($classes | Where-Object { $_.Tier -eq $tier } | Select-Object -First 3 | ForEach-Object { "$($_.Path): $($_.Reason)" }) -join '; ') }
if ($Full) { $tier = 3 }
$crates = @($classes | ForEach-Object { @($_.Crate) } | Where-Object { $_ } | Sort-Object -Unique)
# -Precheck: every member with a changed path under crates/<name>/, plus those a dependency
# change reaches.
$members = @('grid-formats', 'grid-world', 'grid-tools', 'grid-app', 'grid-probes')
$precheckCrates = @(@($changed | Where-Object { $_ -match '^crates/([^/]+)/' } | ForEach-Object { ($_ -split '/')[1] }) + $depMembers | Where-Object { $members -contains $_ } | Sort-Object -Unique)

Write-Host "prepush: HEAD $($head.Substring(0, 12)), merge base $($mergeBase.Substring(0, 12)), $Base $($baseHead.Substring(0, 12)), $($changed.Count) changed path(s)"
if ($mergeBase -ne $baseHead) { Write-Host "prepush: WARNING HEAD is not rebased on $Base; these checks do not include its newest commits. Rebase, then run again." }
foreach ($c in $classes) { Write-Host ("  {0,-9} {1}  ({2})" -f $TierNames[$c.Tier], $c.Path, $c.Reason) }
$tierLine = "prepush: tier $($TierNames[$tier])" + $(if ($tier -eq 1) { " [$($crates -join ', ')]" } else { '' }) + " because $why"
Write-Host $tierLine

if (-not $PrivateDir) {
    $PrivateDir = Join-Path $repo 'local'
    if (-not (Test-Path -LiteralPath (Join-Path $PrivateDir 'body-contact-directions.bin'))) {
        $common = (Invoke-Git rev-parse --path-format=absolute --git-common-dir | Select-Object -First 1).Trim()
        $PrivateDir = Join-Path (Split-Path -Parent $common) 'local'
    }
}
$PrivateDir = [IO.Path]::GetFullPath($PrivateDir)
$private = [ordered]@{
    GRID_GAME_ROOT = [IO.Path]::GetFullPath($GameRoot)
    GRID_CONTACT_DIRECTIONS = Join-Path $PrivateDir 'body-contact-directions.bin'
    GRID_BODY_EVENT_PARAMETERS = Join-Path $PrivateDir 'body-impact-parameters.bin'
    GRID_DEFORMATION_PARAMETERS = Join-Path $PrivateDir 'deformation-parameters.bin'
}
$characteristics = Join-Path $PrivateDir 'ai-driver-characteristics.tsv'

# ---- steps -------------------------------------------------------------------------------------
# Cheap, often-failing checks first: Clippy (half of the failures, about 1 min) before the tests
# (7-12 min); in the full tier the identity check (about 1.5 min) before the tests too. Lock: the
# lock a step runs under, 'build' (compiling), 'gpu' (running tests and the render smoke) or ''
# (none). Consecutive steps of one kind share one hold, so a gate does not queue again between
# them. Needs: the build step whose output the step runs (a covered run lets the cache skip it).
$steps = New-Object System.Collections.Generic.List[object]
# Minutes: the step's time limit ("Time limits" above); 0 = none (sanity runs in this process).
function Add-Step([string]$Name, [string]$Kind, [string]$Command, [string]$Lock = 'build', [double]$Minutes = 0, [string]$Needs = '') {
    $steps.Add([pscustomobject]@{ Name = $Name; Kind = $Kind; Command = $Command; Lock = $Lock; Minutes = $Minutes; Needs = $Needs }) }
# A test step becomes two: build-<name> (`cargo test ... --no-run`, build lock) and <name> (gpu lock).
$tests = New-Object System.Collections.Generic.List[object]
function Add-Test([string]$Name, [string]$Command, [double]$Minutes) { $tests.Add([pscustomobject]@{ Name = $Name; Command = $Command; Minutes = $Minutes }) }
# No test draws through the GPU, so a wgpu validation error in grid-app's renderer (F710's skinned
# layout without a skin bind group, F714) passed every tier. One offscreen frame of Washington
# route 0 with the Donington scene objects, looking at skinned armco (10-60 s; the start view has
# no skinned mesh in frame and passed the faulty F710 build).
$renderArgs = '--route tracks/usa/washington/route_0 --scene donington --camera 214,2.4,874 --look-at 223,1.0,893'
$appTest = 'test --release -p grid-app --lib --bins --test * --no-fail-fast -- --include-ignored'
$formatsTest = 'test --release -p grid-formats --lib --test * --no-fail-fast -- --include-ignored'
$renderSmoke = $false; $raceSoak = $false
Add-Step 'sanity' 'sanity' 'diff --check, Markdown links, script parse, log tool' ''
# Clippy runs in CI ("Clippy moved to CI" above): locally only with -Clippy, or for the crates
# that have no test step here, so every changed crate still compiles before the push.
$allClippy = ($Clippy -or $env:GRID_PREPUSH_CLIPPY -eq '1')
$testedCrates = @('grid-app', 'grid-formats', 'grid-tools', 'grid-world')
function Get-ClippyCrates([string[]]$Changed) { @($Changed | Where-Object { $allClippy -or $testedCrates -notcontains $_ }) }
if ($Precheck) {
    $clippyCrates = Get-ClippyCrates $precheckCrates
    if ($clippyCrates.Count) { Add-Step 'clippy-crates' 'cargo' ("clippy --release " + (($clippyCrates | ForEach-Object { "-p $_" }) -join ' ') + ' --all-targets -- -D warnings') 'build' 20 }
    if ($allClippy -and $precheckCrates.Count) { Add-Step 'linux-clippy' 'linux' ('tools\linux_clippy.ps1 -Crates ' + ($precheckCrates -join ',')) 'build' 20 }
    foreach ($c in $precheckCrates) {
        switch ($c) {
            'grid-app' { Add-Test 'test-grid-app' $appTest 40 }
            'grid-formats' { Add-Test 'test-grid-formats' $formatsTest 40 }
            'grid-tools' { Add-Test 'test-grid-tools' 'test --release -p grid-tools --lib --bins --no-fail-fast -- --include-ignored' 40 }
            'grid-world' { Add-Test 'test-grid-world' 'test --release -p grid-world --lib --no-fail-fast -- --include-ignored' 40 }
        }
    }
} else {
    if ($tier -eq 1) {
        $clippyCrates = Get-ClippyCrates $crates
        if ($clippyCrates.Count) { Add-Step 'clippy-crates' 'cargo' ("clippy --release " + (($clippyCrates | ForEach-Object { "-p $_" }) -join ' ') + ' --all-targets -- -D warnings') 'build' 20 }
        if ($allClippy) { Add-Step 'linux-clippy' 'linux' ('tools\linux_clippy.ps1 -Crates ' + ($crates -join ',')) 'build' 20 }
        foreach ($c in $crates) {
            switch ($c) {
                'grid-app' { Add-Test 'test-grid-app' $appTest 40 }
                'grid-tools' { Add-Test 'test-grid-tools-bins' 'test --release -p grid-tools --bins --no-fail-fast -- --include-ignored' 40 }
                'grid-formats' { Add-Test 'test-grid-formats' $formatsTest 40 }
            }
        }
    }
    if ($tier -ge 2) {
        if ($allClippy) { Add-Step 'clippy-workspace' 'cargo' 'clippy --release --workspace --all-targets -- -D warnings' 'build' 20 }
        if ($allClippy) { Add-Step 'linux-clippy' 'linux' 'tools\linux_clippy.ps1' 'build' 20 }
        Add-Test 'test-workspace' 'test --workspace --release --lib --test * --bin grid-app --no-fail-fast -- --include-ignored' 45
    }
    $renderSmoke = ($tier -ge 2 -or $crates -contains 'grid-app')
    $raceSoak = ($tier -ge 3)
    if ($renderSmoke -and $allClippy) { Add-Step 'android-clippy' 'android' 'tools\build_android.ps1 -Clippy' 'build' 20 }
    if ($renderSmoke) { Add-Step 'build-grid-app' 'cargo' 'build --release -p grid-app --bin grid-app' 'build' 40 }
    if ($raceSoak) { Add-Step 'build-race-soak' 'cargo' 'build --release -p grid-tools --bin grid-opponent-race --bin grid-soak' 'build' 10 }
}
foreach ($x in $tests) { Add-Step "build-$($x.Name)" 'cargo' ((($x.Command -split ' -- ', 2)[0]) + ' --no-run') 'build' $x.Minutes }
if ($raceSoak) { Add-Step 'identity' 'identity' 'grid-opponent-race solo, 12-car, 12-car DF+AI vs tools/identity.tsv' '' 10 'build-race-soak' }
if ($renderSmoke) { Add-Step 'render-smoke' 'render' "grid-app $renderArgs --render" 'gpu' 5 'build-grid-app' }
# Test runner ("Test runner" above): nextest for the runs that name their targets.
$nextestExe = $null
if ($env:GRID_TEST_RUNNER -ne 'cargo') {
    $nextestExe = Get-Command cargo-nextest -ErrorAction SilentlyContinue
    if (-not $nextestExe) { $nextestExe = Get-Command (Join-Path $env:USERPROFILE '.cargo\bin\cargo-nextest.exe') -ErrorAction SilentlyContinue }
}
function ConvertTo-RunCommand([string]$Command) {
    $parts = $Command -split ' -- ', 2
    if (-not $script:nextestExe -or $parts.Count -ne 2 -or $parts[1].Trim() -ne '--include-ignored') { return $Command }
    if ($parts[0] -notmatch '^test ' -or $parts[0] -notmatch ' --(lib|bins|bin|test)( |$)') { return $Command }
    return ('nextest run ' + $parts[0].Substring(5) + ' --run-ignored all')
}
foreach ($x in $tests) { Add-Step $x.Name 'cargo' (ConvertTo-RunCommand $x.Command) 'gpu' $x.Minutes "build-$($x.Name)" }
# grid-soak quick builds nothing and runs for minutes on the CPU: no lock.
if ($raceSoak) { Add-Step 'soak-quick' 'soak' 'grid-soak quick' '' 10 'build-race-soak' }

# ---- helper machine ("Helper machine" above) ------------------------------------------------------
$HelperFile = if ($env:GRID_GATE_HELPER_FILE) { $env:GRID_GATE_HELPER_FILE } else { 'C:\cargo-build\gate-helper.json' }
$HelperMinutes = 90
# Why this change must be checked on Windows, or $null.
function Get-WindowsReason {
    foreach ($p in $changed) {
        if ($p -match '^(third_party/(?!README\.md$)|Cargo\.|\.cargo/|rust-toolchain)|(^|/)(Cargo\.toml|build\.rs)$') { return "$p (dependencies, build settings)" }
        if ($p -match '^crates/(?!grid-probes/).*(sound|audio|speech|reverb|input|force_feedback|ffb|windows)[^/]*(\.rs$|/)') { return "$p (sound, input or Windows code)" }
    }
    # Windows-only code in the changed functions or around them. Without a clear answer: this PC.
    if (-not @($changed | Where-Object { $_ -like 'crates/*.rs' -and $_ -notlike 'crates/grid-probes/*' }).Count) { return $null }
    $python = Get-Python
    if (-not $python) { return 'no Python to look for Windows-only code (GRID_PYTHON)' }
    $saved = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    $json = & $python -I (Join-Path $repo 'tools\windows_reason.py') --repo $repo --base $mergeBase 2>$null
    $code = $LASTEXITCODE
    $ErrorActionPreference = $saved
    try { $found = ($json -join "`n") | ConvertFrom-Json } catch { $found = $null }
    if ($code -ne 0 -or -not $found -or $found.PSObject.Properties.Name -notcontains 'reason') { return "tools/windows_reason.py gave no answer ($(if ($found -and $found.error) { $found.error } else { "exit $code" }))" }
    if ($found.reason) { return $found.reason }
    return $null
}
function Invoke-Helper([string[]]$HelperArgs, [int]$Seconds) {
    $line = '"' + $script:helper.program + '" ' + ((@($script:helper.arguments) + $HelperArgs | ForEach-Object { '"' + $_ + '"' }) -join ' ')
    return (Invoke-BuildLockCmdLine "$line > nul 2>&1" ((Get-Date).AddSeconds($Seconds))).ExitCode
}
$helper = $null
$helperKinds = @('cargo', 'render', 'soak')
if ($tier -ge 1 -and @($steps | Where-Object { $helperKinds -contains $_.Kind }).Count) {
    $noHelper = if ($Local) { '-Local' } elseif ($env:GRID_GATE_HELPER -eq '0') { 'GRID_GATE_HELPER=0' } elseif (-not (Test-Path -LiteralPath $HelperFile)) { 'none configured' } else { Get-WindowsReason }
    if (-not $noHelper) {
        $helper = Get-Content -Raw -LiteralPath $HelperFile | ConvertFrom-Json
        if ((Invoke-Helper @('probe') 45) -ne 0) { $helper = $null; $noHelper = 'it does not answer' }
    }
    Write-Host "prepush: helper machine $(if ($helper) { 'runs the cargo, render and soak steps' } else { "not used: $noHelper" })"
}
if ($helper) {
    # Clippy runs beside the builds and the tests there, so it costs a gate little: CI's Linux command. Cargo checks
    # only the changed crates and the ones that depend on them. Listed first, so its failure is the reported one.
    foreach ($s in @($steps | Where-Object { $_.Name -eq 'clippy-crates' -or $_.Name -eq 'clippy-workspace' })) { [void]$steps.Remove($s) }
    $steps.Insert(1, [pscustomobject]@{ Name = 'clippy-workspace'; Kind = 'cargo'; Command = 'clippy --release --workspace --all-targets -- -D warnings'; Lock = 'build'; Minutes = 20; Needs = '' })
    $here = New-Object System.Collections.Generic.List[object]; $there = New-Object System.Collections.Generic.List[object]
    foreach ($s in $steps) {
        if ($helperKinds -notcontains $s.Kind) { $here.Add($s); continue }
        if ($s.Name -eq 'build-race-soak') {
            $here.Add([pscustomobject]@{ Name = $s.Name; Kind = 'cargo'; Command = 'build --release -p grid-tools --bin grid-opponent-race'; Lock = 'build'; Minutes = $s.Minutes; Needs = '' })
            $s.Name = 'build-soak'; $s.Command = 'build --release -p grid-tools --bin grid-soak'
        }
        if ($s.Name -eq 'soak-quick') { $s.Needs = 'build-soak' }
        $s.Command = "$($s.Command) @helper"; $s.Lock = 'helper'; $s.Minutes = $HelperMinutes; $there.Add($s)
    }
    # Its builds first: a failed build ends the run there. The local steps come before the results.
    $steps = New-Object System.Collections.Generic.List[object]
    foreach ($s in $here.ToArray() + @($there | Where-Object { $_.Name -like 'build-*' -or $_.Name -like 'clippy-*' }) + @($there | Where-Object { $_.Name -notlike 'build-*' -and $_.Name -notlike 'clippy-*' })) { $steps.Add($s) }
}
if ($HoldMinutes -le 0) { $HoldMinutes = if ($tier -eq 1 -or $Precheck) { 65 } else { 55 } }
$runLabel = if ($Precheck) { 'precheck [' + ($precheckCrates -join ', ') + ']' } else { $TierNames[$tier] }

# ---- pass cache --------------------------------------------------------------------------------
# A run that passed records its passed steps under the key of everything its cargo steps depend
# on; a later run with the same key (typically after a rebase onto docs- or log-only commits, or
# after log_entry.py check --fix renumbered an entry) skips the steps those passes cover. The key covers the content of every path
# outside documentation and CI (all of crates/, settings, Cargo.*, toolchain, .cargo, tools/identity.tsv
# and tools files Rust code names, any unknown path; not .github/, which only GitHub runs) in the
# working tree, not just the diff, so a
# pass never carries over to different upstream code; plus this script (and so the step
# commands), rustc -vV, ~/.cargo/config.toml and the private inputs (path, size, time). Machine-wide
# (C:\cargo-build\prepush-cache), so a pass in one checkout covers the same code in another.
$CacheRoot = 'C:\cargo-build\prepush-cache'
function Test-KeyPath([string]$p, [hashtable]$NamedTools) {
    if ($p -like 'crates/*' -or $p -like 'settings/*' -or $p -eq 'recomplauncher.json' -or $p -eq 'android/app/src/main/assets/grid-import/settings.ini') { return $true }
    if ($p -like 'tools/*') { return ($p -eq 'tools/identity.tsv' -or $NamedTools.ContainsKey($p)) }
    if ($p -like 'LICENSES/*' -or $p -eq 'third_party/README.md') { return $false }
    if ($p -like 'docs/*' -or $p -like 'log/*' -or $p -like '.githooks/*' -or $p -like '.github/*' -or $p -like 'site/*' -or $p -like 'android/*' -or $p -like '*.md' -or $p -like '*.cmd' -or $p -in @('LICENSE', '.gitignore')) { return $false }
    return $true
}
function Get-CodeKey {
    # The working tree (tracked, modified and untracked files) as a tree object, through a copy
    # of the index so the real one is untouched.
    $index = [IO.Path]::GetFullPath((Invoke-Git rev-parse --git-path index | Select-Object -First 1).Trim())
    $tmp = Join-Path ([IO.Path]::GetTempPath()) "prepush-index-$PID"
    Copy-Item -LiteralPath $index -Destination $tmp -Force
    $env:GIT_INDEX_FILE = $tmp
    try { $null = Invoke-Git add -A; $tree = (Invoke-Git write-tree | Select-Object -First 1).Trim() }
    finally { Remove-Item Env:\GIT_INDEX_FILE -ErrorAction SilentlyContinue; Remove-Item -LiteralPath $tmp, "$tmp.lock" -Force -ErrorAction SilentlyContinue }
    $entries = @(Invoke-Git ls-tree -r --full-tree $tree)
    $tools = @($entries | ForEach-Object { ($_ -split "`t", 2)[1] } | Where-Object { $_ -like 'tools/*' })
    $named = @{}
    $hitText = (@(Get-RustNaming @($tools + @($tools | ForEach-Object { Split-Path -Leaf $_ }) | Sort-Object -Unique)) -join "`n")
    foreach ($t in $tools) { $leaf = Split-Path -Leaf $t; if ($hitText.Contains($t) -or ($leaf -ne 'README.md' -and $hitText.Contains($leaf))) { $named[$t] = $true } }
    $text = New-Object System.Text.StringBuilder
    [void]$text.AppendLine("prepush-key 2")
    [void]$text.AppendLine("script $((Get-FileHash -LiteralPath $PSCommandPath -Algorithm SHA256).Hash)")
    $saved = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    [void]$text.AppendLine("rustc $((& rustc -vV 2>$null) -join ' ')")
    $ErrorActionPreference = $saved
    $config = Join-Path $env:USERPROFILE '.cargo\config.toml'
    if (Test-Path -LiteralPath $config) { [void]$text.AppendLine("cargo-config $((Get-FileHash -LiteralPath $config -Algorithm SHA256).Hash)") }
    foreach ($k in $private.Keys) { [void]$text.AppendLine("env $k=$($private[$k])") }
    foreach ($f in @($private.GRID_CONTACT_DIRECTIONS, $private.GRID_BODY_EVENT_PARAMETERS, $private.GRID_DEFORMATION_PARAMETERS, $characteristics)) {
        $i = Get-Item -LiteralPath $f -ErrorAction SilentlyContinue
        [void]$text.AppendLine("private $f $(if ($i) { "$($i.Length) $($i.LastWriteTimeUtc.Ticks)" } else { 'missing' })")
    }
    $kept = 0
    foreach ($e in $entries) {
        if (Test-KeyPath ($e -split "`t", 2)[1] $named) { [void]$text.AppendLine($e); $kept++ }
    }
    $sha = [Security.Cryptography.SHA256]::Create()
    $hash = -join ($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($text.ToString())) | ForEach-Object { $_.ToString('x2') })
    return [pscustomobject]@{ Key = $hash; Paths = $kept; Tree = $tree }
}
function Get-CachedPass([string]$Key) {
    $file = Join-Path $CacheRoot "$Key.json"
    if (-not (Test-Path -LiteralPath $file)) { return $null }
    try { $r = Get-Content -Raw -LiteralPath $file | ConvertFrom-Json } catch { return $null }
    if ($r.key -ne $Key -or -not $r.passed) { return $null }
    return $r
}
# Coverage of one step by the recorded passes ("Pass cache" above); sanity always runs.
function Test-StepCovered($s, $Record) {
    if (-not $Record -or $s.Kind -eq 'sanity') { return $false }
    $passed = @($Record.passed)
    if ($passed -contains "$($s.Name)`t$($s.Command)" -or $passed -contains "$($s.Name)`t$($s.Command -replace ' @helper$', '')") { return $true }
    # A helper's pass does not cover a local step under another name either.
    $names = @($passed | Where-Object { $s.Command -like '* @helper' -or $_ -notlike '* @helper' } | ForEach-Object { ($_ -split "`t", 2)[0] })
    switch ($s.Name) {
        'clippy-crates' { return ($names -contains 'clippy-workspace') }
        'test-grid-formats' { return ($names -contains 'test-workspace') }
        'build-test-grid-formats' { return ($names -contains 'test-workspace') }
    }
    return $false
}
function Get-Covered($Record) {
    $cov = @{}
    if (-not $Record) { return $cov }
    foreach ($s in $steps) { if (Test-StepCovered $s $Record) { $cov[$s.Name] = $true } }
    # A build step is skipped exactly when every step that runs its output is.
    foreach ($s in $steps) {
        $users = @($steps | Where-Object { $_.Needs -eq $s.Name })
        if (-not $users.Count) { continue }
        if (@($users | Where-Object { -not $cov.ContainsKey($_.Name) }).Count) { $cov.Remove($s.Name) } else { $cov[$s.Name] = $true }
    }
    return $cov
}

foreach ($s in $steps) { Write-Host ("  step {0,-24} {1,-5} {2}" -f $s.Name, $s.Lock, $s.Command) }

$codeKey = $null; $cached = $null; $covered = @{}
$cargoSteps = @($steps | Where-Object { $_.Kind -ne 'sanity' })
if ($tier -ge 1) {
    $k0 = Get-Date
    $codeKey = Get-CodeKey
    if (-not $NoCache) { $cached = Get-CachedPass $codeKey.Key }
    $covered = Get-Covered $cached
    $nCovered = @($cargoSteps | Where-Object { $covered.ContainsKey($_.Name) }).Count
    $coverNote = if (-not $cached) { if ($NoCache) { '; -NoCache' } else { '; no recorded pass' } }
        elseif ($nCovered -eq $cargoSteps.Count) { "; passed $(@($cached.tiers) -join ', ') at $($cached.finished_local) in $($cached.out) (HEAD $($cached.head.Substring(0, 12))): cargo steps will be skipped" }
        else { "; recorded passes ($(@($cached.tiers) -join ', ')) cover $nCovered of $($cargoSteps.Count) cargo steps: $((@($cargoSteps | Where-Object { $covered.ContainsKey($_.Name) } | ForEach-Object { $_.Name })) -join ', ')" }
    Write-Host ("prepush: code key {0} ({1} paths, {2:N1} s){3}" -f $codeKey.Key.Substring(0, 16), $codeKey.Paths, ((Get-Date) - $k0).TotalSeconds, $coverNote)
}
if ($Precheck) {
    $skipWhy = if ($tier -le 1) { "the gate's tier is $($TierNames[$tier]): it runs these checks itself" }
        elseif (-not $precheckCrates.Count) { 'no crate changed (the gate is full for another reason)' }
        elseif ($cached -and @($cached.tiers) -contains $TierNames[$tier]) { "the $($TierNames[$tier]) gate already passed with this code key" }
        elseif ($cargoSteps.Count -and @($cargoSteps | Where-Object { -not $covered.ContainsKey($_.Name) }).Count -eq 0) { 'recorded passes cover it' }
        else { $null }
    if ($skipWhy) { Write-Host "prepush: precheck not needed: $skipWhy"; exit 0 }
    Write-Host "prepush: precheck [$($precheckCrates -join ', ')] before a $($TierNames[$tier]) gate"
}
if ($Plan) { exit 0 }

# ---- environment -------------------------------------------------------------------------------
if (-not $Out) { $Out = Join-Path $repo ('local\prepush\' + (Get-Date -Format 'yyyyMMdd-HHmmss')) }
$Out = [IO.Path]::GetFullPath($Out)
New-Item -ItemType Directory -Force -Path $Out | Out-Null
if ($tier -ge 1) {
    foreach ($k in $private.Keys) {
        if (-not (Test-Path -LiteralPath $private[$k])) { throw "prepush: $k input $($private[$k]) is missing (-PrivateDir, -GameRoot)" }
        Set-Item -Path "Env:\$k" -Value $private[$k]
    }
    Remove-Item Env:\GRID_AI_CHARACTERISTICS -ErrorAction SilentlyContinue
    $env:CARGO_INCREMENTAL = '0'
}
$targetDir = $null
function Get-TargetDir {
    if (-not $script:targetDir) {
        $saved = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
        $json = & cargo metadata --format-version 1 --no-deps --offline 2>$null
        $ErrorActionPreference = $saved
        $script:targetDir = ($json | ConvertFrom-Json).target_directory
    }
    return $script:targetDir
}

# cmd.exe does the redirection (PowerShell 5.1 turns redirected native stderr into errors), through
# Invoke-BuildLockCmdLine: the line runs until the current step's deadline ($stepDeadline, set by
# the main loop); at the deadline its whole process tree is killed, $stepTimedOut is set and the
# exit code is 124.
$stepDeadline = $null; $stepTimedOut = $false; $stepKilled = @()
function Invoke-CmdLine([string]$Line) {
    if ($script:stepTimedOut) { return 124 }
    $r = Invoke-BuildLockCmdLine $Line $script:stepDeadline
    if ($r.TimedOut) { $script:stepTimedOut = $true; $script:stepKilled = @($r.Killed) }
    return $r.ExitCode
}
function Invoke-Logged([string]$Log, [string]$Exe, [string]$Arguments) {
    return Invoke-CmdLine "`"$Exe`" $Arguments > `"$Log`" 2>&1"
}

function Invoke-Sanity([string]$Log) {
    $problems = New-Object System.Collections.Generic.List[string]
    $notes = New-Object System.Collections.Generic.List[string]
    # Conflict markers fail; whitespace is only reported.
    $saved = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    # The repository stores CRLF text, so a CR at the end of a line is not trailing whitespace.
    $check = @(& git -c core.whitespace=cr-at-eol diff --check $mergeBase 2>$null)
    $ErrorActionPreference = $saved
    # Only git's "path:line: message" lines; the "+..." lines after them are the content.
    foreach ($l in $check) {
        if ($l -notmatch '^[^+\s].*:\d+: ') { continue }
        if ($l -match ':\d+: leftover conflict marker$') { $problems.Add("diff --check: $l") } else { $notes.Add("whitespace: $l") }
    }
    # Relative Markdown links on added lines.
    $untracked = @(Invoke-Git ls-files --others --exclude-standard)
    foreach ($c in $classes) {
        $file = Join-Path $repo $c.Path
        if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { continue }
        # Vendored upstream Markdown keeps its rustdoc-relative links (F927).
        if ($c.Path -like '*.md' -and $c.Path -notlike 'third_party/*') {
            if ($untracked -contains $c.Path) { $added = @(Get-Content -LiteralPath $file -Encoding UTF8) }
            else { $added = @(Invoke-Git diff -U0 --no-color $mergeBase -- $c.Path | Where-Object { $_ -like '+*' -and $_ -notlike '+++*' } | ForEach-Object { $_.Substring(1) }) }
            $dir = Split-Path -Parent $file
            foreach ($line in $added) {
                $targets = @([regex]::Matches($line, '\]\(\s*<?([^)\s>]+)>?(?:\s+"[^"]*")?\s*\)') | ForEach-Object { $_.Groups[1].Value })
                $ref = [regex]::Match($line, '^\s*\[[^\]]+\]:\s*(\S+)'); if ($ref.Success) { $targets += $ref.Groups[1].Value }
                foreach ($t in $targets) {
                    if ($t -match '^[a-zA-Z][a-zA-Z0-9+.-]*:' -or $t.StartsWith('#')) { continue }
                    $t = [Uri]::UnescapeDataString(($t -split '#')[0]) -replace ':\d+(-\d+)?$', ''
                    if (-not $t -or $t -match '(^|/)local/') { continue }
                    $resolved = if ($t.StartsWith('/')) { Join-Path $repo $t.TrimStart('/') } else { Join-Path $dir $t }
                    if (-not (Test-Path -LiteralPath $resolved)) { $problems.Add("$($c.Path): broken link ($t)") }
                }
            }
        }
        if ($c.Path -like '*.ps1') {
            $tokens = $null; $errors = $null
            [void][System.Management.Automation.Language.Parser]::ParseFile($file, [ref]$tokens, [ref]$errors)
            foreach ($e in @($errors)) { $problems.Add("$($c.Path):$($e.Extent.StartLineNumber): $($e.Message)") }
        }
    }
    # Vendored crates keep their upstream LF bytes (.gitattributes third_party/** -text). A CRLF
    # copy of a .wgsl file changes how Bevy's shader preprocessor reads #ifdef lines and so the
    # rendered image (F877). Every text file there is checked, changed or not; files with a NUL
    # byte are binary (textures) and may contain CR.
    $vendored = @(Invoke-Git ls-files --cached --others --exclude-standard -- third_party)
    foreach ($p in $vendored) {
        $file = Join-Path $repo $p
        if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { continue }
        $bytes = [System.IO.File]::ReadAllBytes($file)
        if ([Array]::IndexOf($bytes, [byte]13) -ge 0 -and [Array]::IndexOf($bytes, [byte]0) -lt 0) {
            $problems.Add("${p}: CR line endings in a vendored file; re-check out third_party (F877)")
        }
    }
    $python = Get-Python
    $py = @($classes | Where-Object { $_.Path -like '*.py' -and (Test-Path -LiteralPath (Join-Path $repo $_.Path) -PathType Leaf) })
    if ($py.Count -and -not $python) { $notes.Add('no Python found (GRID_PYTHON); .py files not parsed') }
    if ($py.Count -and $python) {
        # Parses each file and checks that sibling imports survive `py -I` (L01).
        $saved = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
        $msg = & $python -I (Join-Path $repo 'tools\check_py_imports.py') @($py | ForEach-Object { Join-Path $repo $_.Path }) 2>&1
        $ErrorActionPreference = $saved
        if ($LASTEXITCODE -ne 0) { foreach ($m in @($msg | Where-Object { "$_" -notmatch '^check_py_imports:' })) { $problems.Add("$m") } }
    }
    $logTool = Join-Path $repo 'tools\log_entry.py'
    if (Test-Path -LiteralPath $logTool) {
        if (-not $python) { $notes.Add('tools/log_entry.py present but no Python found') }
        else {
            $saved = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
            $msg = & $python -I $logTool check 2>&1
            $code = $LASTEXITCODE
            $ErrorActionPreference = $saved
            $notes.Add("log_entry.py check: exit $code")
            if ($code -ne 0) { $problems.Add("tools/log_entry.py check failed: $(($msg | Select-Object -Last 5) -join ' | ')") }
        }
    }
    # The "Fidelity backlog items" workflow parses the backlog table and fails on a malformed row
    # (wrong column count, duplicate or missing item number); check it here first (F1036).
    $backlogTool = Join-Path $repo 'tools\fidelity_progress.py'
    $backlogChanged = @($classes | Where-Object { $_.Path -in @('docs/FIDELITY_BACKLOG.md', 'tools/fidelity_progress.py') }).Count -gt 0
    if ($backlogChanged -and (Test-Path -LiteralPath $backlogTool)) {
        if (-not $python) { $notes.Add('docs/FIDELITY_BACKLOG.md changed but no Python found; backlog table not checked') }
        else {
            $saved = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
            $msg = & $python -I $backlogTool 2>&1
            $code = $LASTEXITCODE
            $ErrorActionPreference = $saved
            $notes.Add("fidelity_progress.py: exit $code")
            if ($code -ne 0) { $problems.Add("docs/FIDELITY_BACKLOG.md table check failed: $(($msg | Select-Object -Last 3) -join ' | ')") }
        }
        # push_main runs the final gate with -Priority, after it numbered the new rows.
        if ($Priority -and (Select-String -LiteralPath (Join-Path $repo 'docs\FIDELITY_BACKLOG.md') -Pattern '^\|\s*new-[a-z0-9-]+\s*\|' -Quiet)) {
            $problems.Add('docs/FIDELITY_BACKLOG.md still holds a row without a number: run tools/push_main.ps1 again (this run started with a version that does not number rows)')
        }
    }
    # The platform's sin, powf ... round differently on each system; the simulation must not call them
    # (docs/TOOLCHAIN.md "The same race on every system").
    $mathTool = Join-Path $repo 'tools\check_sim_math.py'
    $mathChanged = @($classes | Where-Object { $_.Path -like 'crates/*.rs' -or $_.Path -eq 'tools/check_sim_math.py' }).Count -gt 0
    if ($mathChanged -and (Test-Path -LiteralPath $mathTool)) {
        if (-not $python) { $notes.Add('Rust files changed but no Python found; simulation maths not checked') }
        else {
            $saved = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
            $msg = & $python -I $mathTool 2>&1
            $code = $LASTEXITCODE
            $ErrorActionPreference = $saved
            $notes.Add("check_sim_math.py: exit $code")
            if ($code -ne 0) { foreach ($m in @($msg | Select-Object -First 10)) { $problems.Add("$m") } }
        }
    }
    # The owner queue links backlog rows; an open item whose rows were all closed must be
    # updated in the same commit (docs/OWNER_QUEUE.md, F1042).
    $queueTool = Join-Path $repo 'tools\owner_queue.py'
    $queueChanged = @($classes | Where-Object { $_.Path -in @('docs/OWNER_QUEUE.md', 'docs/FIDELITY_BACKLOG.md', 'tools/owner_queue.py') }).Count -gt 0
    if ($queueChanged -and (Test-Path -LiteralPath $queueTool) -and $python) {
        $saved = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
        $msg = & $python -I $queueTool --check 2>&1
        $code = $LASTEXITCODE
        $ErrorActionPreference = $saved
        $notes.Add("owner_queue.py --check: exit $code")
        if ($code -ne 0) { $problems.Add("docs/OWNER_QUEUE.md check failed: $(($msg | Select-Object -Last 3) -join ' | ')") }
    }
    # The checklist behind the README's "Original features working" (docs/PROGRESS.md section 4): a
    # line must name existing entries and rows; a push that closes the last open row of an item is told
    # so (a note: the item's state may have changed with it).
    $featureTool = Join-Path $repo 'tools\progress_features.py'
    $featureChanged = @($classes | Where-Object { $_.Path -in @('docs/progress/features.tsv', 'docs/FIDELITY_BACKLOG.md', 'tools/progress_features.py') }).Count -gt 0
    if ($featureChanged -and (Test-Path -LiteralPath $featureTool) -and $python) {
        $saved = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
        $msg = & $python -I $featureTool --check 2>&1
        $code = $LASTEXITCODE
        $todo = @(& $python -I $featureTool --review 2>&1 | Where-Object { "$_" -like '*are closed;*' })
        $ErrorActionPreference = $saved
        $notes.Add("progress_features.py --check: exit $code")
        if ($code -ne 0) { $problems.Add("docs/progress/features.tsv check failed: $(($msg | Select-Object -Last 3) -join ' | ')") }
        foreach ($t in @($todo | Select-Object -First 5)) { $notes.Add("features.tsv: $t") }
    }
    $lines = @($notes) + @($problems)
    if (-not $lines.Count) { $lines = @('sanity: no problems') }
    $lines | Set-Content -LiteralPath $Log -Encoding utf8
    foreach ($n in @($notes | Select-Object -First 10)) { Write-Host "  note: $n" }
    if ($notes.Count -gt 10) { Write-Host "  note: ... $($notes.Count - 10) more in $Log" }
    foreach ($p in $problems) { Write-Host "  FAIL: $p" }
    return [int]($problems.Count -ne 0)
}

function Invoke-Identity([string]$Log) {
    $table = Join-Path $repo 'tools\identity.tsv'
    $race = Join-Path (Get-TargetDir) 'release\grid-opponent-race.exe'
    $lines = New-Object System.Collections.Generic.List[string]
    $failed = 0
    foreach ($row in @(Get-Content -LiteralPath $table | Where-Object { $_ -and -not $_.StartsWith('#') } | Select-Object -Skip 1)) {
        $f = $row.Split("`t")
        $name = $f[0]; $raceArgs = $f[1]; $mode = $f[2]; $expected = $f[3].Trim()
        if ($mode -eq 'DF+AI') { $env:GRID_DEFORMATION_PARAMETERS = $private.GRID_DEFORMATION_PARAMETERS; $env:GRID_AI_CHARACTERISTICS = $characteristics }
        else { Remove-Item Env:\GRID_DEFORMATION_PARAMETERS, Env:\GRID_AI_CHARACTERISTICS -ErrorAction SilentlyContinue }
        $stdout = Join-Path $Out "identity-$name.txt"
        $t0 = Get-Date
        $code = Invoke-CmdLine "`"$race`" `"$($private.GRID_GAME_ROOT)`" `"$($private.GRID_CONTACT_DIRECTIONS)`" `"$($private.GRID_BODY_EVENT_PARAMETERS)`" $raceArgs > `"$stdout`" 2> `"$stdout.stderr`""
        if ($script:stepTimedOut) { $failed++; $lines.Add("identity $name no exit before the step deadline"); break }
        $hash = (Get-FileHash -LiteralPath $stdout -Algorithm SHA256).Hash.ToLowerInvariant()
        $status = if ($code -ne 0) { "exit $code" } elseif ($hash -eq $expected) { 'unchanged' } else { "CHANGED (tools/identity.tsv has $expected)" }
        if ($status -ne 'unchanged') { $failed++ }
        $line = "identity $name $hash $status $([int]((Get-Date) - $t0).TotalSeconds) s"
        $lines.Add($line); Write-Host "  $line"
    }
    $env:GRID_DEFORMATION_PARAMETERS = $private.GRID_DEFORMATION_PARAMETERS
    Remove-Item Env:\GRID_AI_CHARACTERISTICS -ErrorAction SilentlyContinue
    if ($failed) { $lines.Add('A changed hash fails the check. If the change is intended, put the new hashes in tools/identity.tsv in the same commit and name the behaviour change in the log entry.') }
    $lines | Set-Content -LiteralPath $Log -Encoding utf8
    return [int]($failed -ne 0)
}

# One offscreen frame (F714). Fails on a non-zero exit, a caught rendering error (Bevy logs wgpu
# validation errors so), a shader error or no picture before the step deadline (5 minutes).
function Invoke-RenderSmoke([string]$Log) {
    $app = Join-Path (Get-TargetDir) 'release\grid-app.exe'
    $png = Join-Path $Out 'render-smoke.png'
    Remove-Item -LiteralPath $png -ErrorAction SilentlyContinue
    $code = Invoke-CmdLine "`"$app`" --game-root `"$($private.GRID_GAME_ROOT)`" $renderArgs --render `"$png`" > `"$Log`" 2>&1"
    if ($script:stepTimedOut) {
        Add-Content -LiteralPath $Log -Value 'render-smoke: no exit before the step deadline'
        return $code
    }
    $errors = @(Select-String -LiteralPath $Log -Pattern 'Caught rendering error|^shader_error ').Count
    $picture = Test-Path -LiteralPath $png
    Add-Content -LiteralPath $Log -Value "render-smoke: exit $code, rendering and shader errors $errors, picture $picture"
    if ($code -ne 0 -or $errors -or -not $picture) { return 1 }
    return 0
}

# The Android Clippy step (L11) needs the tools build_android.ps1 uses; without them it is skipped.
$androidTools = 'C:\Users\debros\Tools\cargo-ndk-4.1.2\bin'
$androidSkip = if ($env:GRID_PREPUSH_ANDROID -eq '0') { 'skipped (GRID_PREPUSH_ANDROID=0)' } elseif (-not (Test-Path -LiteralPath $androidTools)) { "skipped (no Android tools: $androidTools)" } else { $null }
$results = New-Object System.Collections.Generic.List[object]
$started = Get-Date
$cargo = (Get-Command cargo).Source
$failedAny = $false
$hungTests = 0
$n = 0
$gateLock = $null
$gpuPlace = $null
$stepsDone = $false
$timeoutReport = $null
# The helper's run: started when sanity has passed, collected by its first step after the local ones.
$helperRun = $null; $helperOut = Join-Path $Out 'helper'; $helperBad = $null
function Start-HelperRun {
    New-Item -ItemType Directory -Force -Path $helperOut | Out-Null
    $rows = @($steps | Where-Object { $_.Lock -eq 'helper' -and -not $covered.ContainsKey($_.Name) } | ForEach-Object {
        $cmd = if ($_.Kind -eq 'render') { $renderArgs } else { $_.Command -replace ' @helper$', '' }
        "$($_.Name)`t$($_.Kind)`t$cmd" })
    if (-not $rows.Count) { return $null }
    $list = Join-Path $helperOut 'steps.txt'
    [IO.File]::WriteAllText($list, (($rows -join "`n") + "`n"))
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $env:ComSpec; $psi.UseShellExecute = $false; $psi.WorkingDirectory = $repo
    $psi.Arguments = '/d /s /c ""' + $helper.program + '" ' + ((@($helper.arguments) + @('run', $(if ($Precheck) { 'pre' } else { 'gate' }), $list, $helperOut) | ForEach-Object { '"' + $_ + '"' }) -join ' ') + ' > "' + (Join-Path $helperOut 'run.log') + '" 2>&1"'
    Write-Host "prepush: $($rows.Count) step(s) started on the helper machine"
    return [System.Diagnostics.Process]::Start($psi)
}
# One helper step: 0, its exit code, or 1 with the reason in its log.
function Receive-HelperStep($s, [string]$Log) {
    if (-not $script:helperBad -and -not $script:helperRun.HasExited) {
        $left = [Math]::Max(1, [int]($script:helperDeadline - (Get-Date)).TotalMilliseconds)
        if (-not $script:helperRun.WaitForExit($left)) { $script:helperBad = "no result after $HelperMinutes min"; $null = Invoke-Helper @('cancel', $helperOut) 60 }
    }
    if (-not $script:helperBad -and $script:helperRun.ExitCode -ne 0) { $script:helperBad = "the helper run ended with exit $($script:helperRun.ExitCode)" }
    $rcFile = Join-Path $helperOut "$($s.Name).rc"; $stepLog = Join-Path $helperOut "$($s.Name).log"
    if (Test-Path -LiteralPath $stepLog) { Copy-Item -LiteralPath $stepLog -Destination $Log -Force }
    $rc = if (Test-Path -LiteralPath $rcFile) { (Get-Content -Raw -LiteralPath $rcFile).Trim() } else { '' }
    if ($script:helperBad -or $rc -notmatch '^\d+$') {
        Add-Content -LiteralPath $Log -Value "helper machine: no result for $($s.Name) ($(if ($script:helperBad) { $script:helperBad } else { "result '$rc'" })); see $(Join-Path $helperOut 'run.log'). -Local or GRID_GATE_HELPER=0 runs the gate on this PC."
        return 1
    }
    return [int]$rc
}
$coveredRun = @($cargoSteps | Where-Object { $covered.ContainsKey($_.Name) })
$allCovered = ($cargoSteps.Count -gt 0 -and $coveredRun.Count -eq $cargoSteps.Count)
$cachedNote = if ($coveredRun.Count) { "$($coveredRun.Count) of $($cargoSteps.Count) cargo steps covered by passes with the same code key ($(@($cached.tiers) -join ', '); last at $($cached.finished_local), run $($cached.out))" } else { $null }
$warningsRead = New-Object System.Collections.Generic.List[string]
try {
foreach ($s in $steps) {
    $n++
    $log = Join-Path $Out ('{0:D2}-{1}.log' -f $n, $s.Name)
    if ($covered.ContainsKey($s.Name)) { $results.Add([pscustomobject]@{ Name = $s.Name; Command = $s.Command; Status = 'skipped (cached pass)'; Seconds = 0; Waited = 0; Lock = $s.Lock }); continue }
    if ($failedAny -and -not $KeepGoing) { $results.Add([pscustomobject]@{ Name = $s.Name; Command = $s.Command; Status = 'skipped'; Seconds = 0; Waited = 0; Lock = $s.Lock }); continue }
    if ($s.Kind -eq 'linux' -and $env:GRID_PREPUSH_LINUX -eq '0') { Write-Host "prepush: $($s.Name) skipped (GRID_PREPUSH_LINUX=0)"; $results.Add([pscustomobject]@{ Name = $s.Name; Command = $s.Command; Status = 'skipped (GRID_PREPUSH_LINUX=0)'; Seconds = 0; Waited = 0; Lock = $s.Lock }); continue }
    if ($s.Kind -eq 'android' -and $androidSkip) { Write-Host "prepush: $($s.Name) $androidSkip"; $results.Add([pscustomobject]@{ Name = $s.Name; Command = $s.Command; Status = $androidSkip; Seconds = 0; Waited = 0; Lock = $s.Lock }); continue }
    $t0 = Get-Date; $waited = 0; $code = 1; $linuxSkip = $false; $orderNote = ''; $hangNote = ''
    # One hold per run of steps of the same lock kind; a different kind (or none) gives it back first.
    if ($gateLock -and $gateLock.Kind -ne $s.Lock) { Exit-BuildLock $gateLock -Outcome $(if ($failedAny) { 'failed' } else { 'ok' }); $gateLock = $null }
    if ($helper -and $s.Kind -ne 'sanity' -and -not $helperRun) { $helperRun = Start-HelperRun; $helperDeadline = (Get-Date).AddMinutes($HelperMinutes) }
    if ($s.Lock -and $s.Lock -ne 'helper' -and -not $gateLock) {
        $names = @($steps | Where-Object { $_.Lock -eq $s.Lock -and -not $covered.ContainsKey($_.Name) } | ForEach-Object { $_.Name }) -join ', '
        # The tests of a precheck go before ordinary gpu runs too: they take minutes, and a finished
        # change cannot enter the push queue without them.
        $gateLock = Enter-BuildLock -Kind $s.Lock -Priority:($Priority -or $s.Lock -eq 'gpu') -GateTests:($s.Lock -eq 'gpu') -Purpose "prepush $runLabel ($names)" -HoldMinutes $HoldMinutes
        $waited = [int]($gateLock.Acquired - $t0).TotalSeconds
        # A push gate that compiles now and needs the gpu next: long gpu runs that have not started
        # yet let it go first (New-BuildLockGpuReservation), instead of holding main up.
        if ($s.Lock -eq 'gpu') { Remove-BuildLockGpuReservation $gpuPlace; $gpuPlace = $null }
        elseif ($Priority -and $s.Lock -eq 'build' -and -not $gpuPlace -and @($steps | Select-Object -Skip $n | Where-Object { $_.Lock -eq 'gpu' -and -not $covered.ContainsKey($_.Name) }).Count) {
            $gpuPlace = New-BuildLockGpuReservation "prepush $runLabel" ($HoldMinutes + 10)
        }
    }
    # The step's clock starts after the lock wait; a locked step ends by its hold's deadline.
    $stepTimedOut = $false; $stepKilled = @()
    # Quiet mode leaves only the efficiency cores: every step gets longer (Enter-BuildLock does the same).
    $slow = if ($s.Lock -eq 'helper') { 1 } else { Get-BuildLockSlowFactor }
    $stepDeadline = if ($s.Minutes -gt 0) { (Get-Date).AddMinutes($s.Minutes * $slow) } else { $null }
    $limitNote = "step limit $($s.Minutes * $slow) min"
    if ($s.Lock -and $gateLock -and $gateLock.Deadline -and $stepDeadline -and $gateLock.Deadline -lt $stepDeadline) {
        $stepDeadline = $gateLock.Deadline; $limitNote = "the $($s.Lock) lock's hold limit of $([int]$gateLock.HoldMinutes) min"
    }
    Write-Host "prepush: $($s.Name) ..."
    if ($s.Lock -eq 'helper') { $code = Receive-HelperStep $s $log }
    else { switch ($s.Kind) {
        'sanity' { $code = Invoke-Sanity $log }
        'cargo' {
            # One 7 GB compiler at a time while memory is short ("Little memory" above).
            $freeGiB = (Get-BuildLockCommit).Headroom / 1GB
            $order = Get-AppBuildOrder $s.Command $freeGiB
            if ($order) { $orderNote = "$(if ($order -eq 'apart') { 'grid-app binary first, then its tests' } else { 'grid-app binary and tests together' }), $([Math]::Round($freeGiB)) GiB free" }
            if ($order -eq 'apart') {
                Write-Host "prepush: $($s.Name): $orderNote"
                $code = Invoke-Logged $log $cargo $AppBinaryCommand
                if ($code -eq 0) { $code = Invoke-CmdLine "`"$cargo`" $($s.Command) >> `"$log`" 2>&1" }
            } else { $code = Invoke-Logged $log $cargo $s.Command }
            # Only hung at their end, after their "ok" ("Tests that do not end" above): once more, alone.
            if ($code -ne 0 -and -not $stepTimedOut -and $s.Command -like 'nextest run *') {
                $again = Invoke-HungTestRerun $log $s.Command ($HungTestMost - $hungTests) { param($c, $l) Invoke-Logged $l $cargo $c } (Join-Path $script:BuildLockRoot 'hung-tests.log') "$repo $head $($s.Name)"
                $hungTests += $again.Count; $hangNote = $again.Note
                if ($again.Passed -and -not $stepTimedOut) { $code = 0 }
            }
        }
        'identity' { $code = Invoke-Identity $log }
        'render' { $code = Invoke-RenderSmoke $log }
        'android' { $code = Invoke-Logged $log 'powershell' "-NoProfile -ExecutionPolicy Bypass -File `"$(Join-Path $repo 'tools\build_android.ps1')`" -Clippy" }
        'linux' {
            $linuxArgs = ($s.Command -replace '^tools\\linux_clippy\.ps1', '').Trim()
            $code = Invoke-Logged $log 'powershell' "-NoProfile -ExecutionPolicy Bypass -File `"$(Join-Path $repo 'tools\linux_clippy.ps1')`" -NoLock -Log `"$log.wsl`" $linuxArgs"
            # Exit 2: no WSL, distribution or cargo there; reported as a skip, like a missing Android tool chain.
            if ($code -eq 2) { $linuxSkip = $true; $code = 0 }
        }
        'soak' {
            $env:GRID_AI_CHARACTERISTICS = $characteristics
            $soak = Join-Path (Get-TargetDir) 'release\grid-soak.exe'
            $code = Invoke-Logged $log $soak "quick --out `"$(Join-Path $Out 'soak')`""
            Remove-Item Env:\GRID_AI_CHARACTERISTICS -ErrorAction SilentlyContinue
        }
    } }
    # A warning from our own crates fails the step that compiled it ("Compiler warnings" above).
    $crateWarnings = @(if ($code -eq 0 -and -not $stepTimedOut -and $s.Kind -eq 'cargo' -and $s.Lock -ne 'gpu') { Get-CrateWarnings $log })
    if ($s.Name -like 'build-*' -and $s.Kind -eq 'cargo') { $warningsRead.Add($s.Name) }
    if ($crateWarnings.Count) { $code = 1 }
    $secs = [int]((Get-Date) - $t0).TotalSeconds
    $status = if ($stepTimedOut) { 'TIMEOUT' } elseif ($linuxSkip) { 'skipped (no WSL Linux toolchain; see docs/LINUX.md)' } elseif ($code -eq 0) { 'pass' } else { 'FAIL' }
    if ($stepTimedOut) {
        $failedAny = $true
        $verdict = "prepush: $($s.Name) TIMEOUT after $secs s ($limitNote); killed $($stepKilled.Count) process(es): $($stepKilled -join ' ')"
        Write-Host $verdict
        $hang = @(Get-BuildLockHangReport $log 15)
        foreach ($l in $hang) { Write-Host "    $l" }
        $timeoutReport = @($verdict) + $hang
        Write-BuildLockTimeoutLine ("prepush: pid {0} in {1}: step {2} reached its deadline after {3} s ({4}); killed {5} process(es): {6}" -f $PID, $repo, $s.Name, $secs, $limitNote, $stepKilled.Count, ($stepKilled -join ' '))
    } elseif ($crateWarnings.Count) {
        $failedAny = $true
        $status += " ($($crateWarnings.Count) compiler warning(s), first: $($crateWarnings[0]))"
        Write-Host "prepush: $($s.Name) FAILED: $($crateWarnings.Count) compiler warning(s) in crates/; first: $($crateWarnings[0]); see $log"
    } elseif ($code -ne 0) {
        $failedAny = $true
        Write-Host "prepush: $($s.Name) FAILED (exit $code); last lines of $log"
        if (Test-Path -LiteralPath $log) { Get-Content -LiteralPath $log -Tail 30 | ForEach-Object { Write-Host "    $_" } }
        $noStart = Get-StartFailure $code $log
        if ($noStart) { $status += " ($noStart)" }
    }
    if ($s.Kind -eq 'cargo' -and (Test-Path -LiteralPath $log)) {
        $summary = @(Get-Content -LiteralPath $log | Where-Object { $_ -match '^test result:' })
        $nx = @(Get-Content -LiteralPath $log | Where-Object { $_ -match '^\s*Summary \[.*\] \d+ tests? run: ' }) | Select-Object -Last 1
        if ($nx -and $nx -match 'run: (\d+) passed') {
            $fails = if ($nx -match '(\d+) failed') { [int]$Matches[1] } else { 0 }
            $nxPassed = [int]([regex]::Match($nx, 'run: (\d+) passed').Groups[1].Value)
            $status += " ($nxPassed passed, $fails failed, nextest)"
            # A GPU test that passed only on a retry (.config/nextest.toml) is named, never silent.
            $flaky = @(Get-Content -LiteralPath $log | Where-Object { $_ -match '^\s*FLAKY ' } | ForEach-Object { ($_ -replace '^\s*FLAKY\s+(\S+)\s+\[[^\]]*\]\s+(\([^)]*\)\s+)?', 'retry $1: ').Trim() } | Sort-Object -Unique)
            if ($nx -match '(\d+) flaky' -or $flaky.Count) {
                $nFlaky = if ($nx -match '(\d+) flaky') { [int]$Matches[1] } else { $flaky.Count }
                $status += " [$nFlaky flaky, passed on a retry: $($flaky -join '; ')]"
            }
            # A test stopped at its own limit (slow-timeout in .config/nextest.toml) is named too.
            if ($nx -match '(\d+) timed out') {
                $late = @(Get-Content -LiteralPath $log | Where-Object { $_ -match '^\s*(TRY \d+ )?(TIMEOUT|TMT) ' } | ForEach-Object { ($_ -replace '^\s*(TRY \d+ )?(TIMEOUT|TMT)\s+\[[^\]]*\]\s+(\([^)]*\)\s+)?', '').Trim() } | Sort-Object -Unique)
                $null = $nx -match '(\d+) timed out'
                $status += " [$($Matches[1]) stopped at the per-test limit: $($late -join '; ')]"
            }
        } elseif ($summary.Count) {
            $passed = 0; $fails = 0
            foreach ($l in $summary) { if ($l -match '(\d+) passed; (\d+) failed') { $passed += [int]$Matches[1]; $fails += [int]$Matches[2] } }
            $status += " ($passed passed, $fails failed)"
        }
    }
    if ($orderNote) { $status += " ($orderNote)" }
    if ($hangNote) { $status += $hangNote }
    # What the helper wants said about a step (a result it judged by its own rule), never silent.
    if ($s.Lock -eq 'helper' -and (Test-Path -LiteralPath $log)) { foreach ($l in @(Get-Content -LiteralPath $log | Where-Object { $_ -like 'helper: *' })) { $status += " [$l]" } }
    if ($s.Kind -eq 'soak' -and (Test-Path -LiteralPath $log)) {
        $last = Get-Content -LiteralPath $log | Where-Object { $_ -match 'soak_(end|summary)|passed|failed' } | Select-Object -Last 1
        if ($last) { $status += " ($($last.Trim()))" }
    }
    $results.Add([pscustomobject]@{ Name = $s.Name; Command = $s.Command; Status = $status; Seconds = $secs; Waited = $waited; Lock = $s.Lock })
    Write-Host ("prepush: {0} {1} in {2} s{3}" -f $s.Name, $status, $secs, $(if ($waited) { " ($waited s waiting for the $($s.Lock) lock)" } else { '' }))
    # A failed gate gives the lock back at once (the remaining steps are skipped).
    if ($failedAny -and -not $KeepGoing) { Remove-BuildLockGpuReservation $gpuPlace; $gpuPlace = $null }
    if ($failedAny -and -not $KeepGoing -and $gateLock) { Exit-BuildLock $gateLock -Outcome failed; $gateLock = $null }
}
$stepsDone = $true
} finally {
    if ($helperRun -and -not $helperRun.HasExited) { $null = Invoke-Helper @('cancel', $helperOut) 60; [void]$helperRun.WaitForExit(30000) }
    Remove-BuildLockGpuReservation $gpuPlace; if ($gateLock) { Exit-BuildLock $gateLock -Outcome $(if ($failedAny) { 'failed' } elseif ($stepsDone) { 'ok' } else { 'error' }); $gateLock = $null } }
$total = [int]((Get-Date) - $started).TotalSeconds
if ($cachedNote) { Write-Host "prepush: cargo steps skipped, $cachedNote" }
$warningsUnread = @($steps | Where-Object { $_.Kind -eq 'cargo' -and $_.Name -like 'build-*' -and -not $warningsRead.Contains($_.Name) } | ForEach-Object { $_.Name })
$warningsNote = if ($warningsRead.Count + $warningsUnread.Count) { "compiler warnings: $(if ($warningsRead.Count) { "checked in $($warningsRead -join ', ')" })$(if ($warningsRead.Count -and $warningsUnread.Count) { '; ' })$(if ($warningsUnread.Count) { "unchecked (skipped): $($warningsUnread -join ', ')" })" } else { $null }
if ($warningsNote) { Write-Host "prepush: $warningsNote" }
# Record the pass, unless files changed while the checks ran (the key is taken again).
$recorded = $null
$ranPassed = @($results | Where-Object { $_.Name -ne 'sanity' -and $_.Status -like 'pass*' })
if ($codeKey -and -not $failedAny -and ($ranPassed.Count -or ($cached -and @($cached.tiers) -notcontains $runLabel))) {
    $again = Get-CodeKey
    if ($again.Key -eq $codeKey.Key) {
        New-Item -ItemType Directory -Force -Path $CacheRoot | Out-Null
        # Passes with one key accumulate (another run may have recorded meanwhile).
        $prev = Get-CachedPass $codeKey.Key
        $passed = New-Object System.Collections.Generic.List[string]
        foreach ($e in @(if ($prev) { @($prev.passed) }) + @($ranPassed | ForEach-Object { "$($_.Name)`t$($_.Command)" })) { if ($e -and -not $passed.Contains($e)) { $passed.Add($e) } }
        $tiersDone = @(@(if ($prev) { @($prev.tiers) }) + $runLabel | Where-Object { $_ } | Select-Object -Unique)
        $record = [ordered]@{
            key = $codeKey.Key; version = 2; tier = $runLabel; tiers = $tiersDone; passed = @($passed); crates = @($crates); tree = $codeKey.Tree
            head = $head; merge_base = $mergeBase; base = $Base; base_head = $baseHead
            worktree = $repo; out = $Out; total_s = $total
            finished_local = (Get-Date -Format 'yyyy-MM-dd HH:mm'); finished_utc = [DateTime]::UtcNow.ToString('o')
            steps = @($results | ForEach-Object { "$($_.Name) $($_.Status) $($_.Seconds) s" })
        }
        $file = Join-Path $CacheRoot "$($codeKey.Key).json"
        [IO.File]::WriteAllText("$file.$PID.tmp", ($record | ConvertTo-Json -Depth 4))
        Move-Item -LiteralPath "$file.$PID.tmp" -Destination $file -Force
        $recorded = $file
        # Records are small; drop those older than 30 days.
        Get-ChildItem -LiteralPath $CacheRoot -Filter '*.json' -File | Where-Object { $_.LastWriteTime -lt (Get-Date).AddDays(-30) } | Remove-Item -Force -ErrorAction SilentlyContinue
    } else { Write-Host 'prepush: files changed while the checks ran; pass not recorded' }
}
$md = New-Object System.Collections.Generic.List[string]
$md.Add("# prepush $(if ($Precheck) { 'precheck ' })$(Get-Date -Format 'yyyy-MM-dd HH:mm')")
$md.Add('')
$md.Add("- HEAD $head, merge base $mergeBase, $Base $baseHead")
$md.Add("- $tierLine")
$md.Add("- total $total s")
if ($warningsNote) { $md.Add("- $warningsNote") }
if ($codeKey) { $md.Add("- code key $($codeKey.Key) ($($codeKey.Paths) paths)" + $(if ($recorded) { ", pass recorded in $recorded" } else { '' })) }
if ($cachedNote) {
    $md.Add("- $cachedNote")
    $md.Add("  (HEAD $($cached.head), $($cached.base) $($cached.base_head))")
}
$md.Add('')
$md.Add('| step | lock | status | seconds | lock wait |'); $md.Add('|---|---|---|---|---|')
foreach ($r in $results) { $md.Add("| $($r.Name) | $($r.Lock) | $($r.Status) | $($r.Seconds) | $($r.Waited) |") }
if ($timeoutReport) { $md.Add(''); $md.Add('Timeout:'); $md.Add('```'); foreach ($l in $timeoutReport) { $md.Add($l) }; $md.Add('```') }
$md.Add(''); $md.Add('Changed paths:'); foreach ($c in $classes) { $md.Add("- $($TierNames[$c.Tier]) ``$($c.Path)`` ($($c.Reason))") }
$md | Set-Content -LiteralPath (Join-Path $Out 'summary.md') -Encoding utf8
Write-Host "prepush: $(if ($failedAny) { 'FAILED' } elseif ($allCovered) { 'passed (sanity; cargo steps by the cached pass)' } elseif ($coveredRun.Count) { "passed ($($coveredRun.Count) cargo step(s) by the cached pass)" } else { 'passed' }), $(if (-not $Precheck) { 'tier ' })$runLabel, $total s; logs in $Out"
exit $(if ($failedAny) { 1 } else { 0 })
