<#
.SYNOPSIS
The coordinator's playable release: merge origin/main, rebuild the PC prototype, refresh the
portable copy, build both private APKs and draft the log entry (docs/TOOLCHAIN.md "Release").

.DESCRIPTION
Run in the main checkout (it holds Codex's unpushed graphics commits; this script never pushes):

    powershell -NoProfile -ExecutionPolicy Bypass -File tools\release_playable.ps1 -DryRun
    powershell -NoProfile -ExecutionPolicy Bypass -File tools\release_playable.ps1

Preflight (also with -DryRun, which stops after it): the checkout must be a main checkout (not a
worktree; -AllowWorktree for tests), without tracked changes; origin is fetched and
`git merge-tree` must merge HEAD with origin/main without conflicts; the prototype and the
portable copy must not be running; the private inputs must exist.

Steps, each skippable:
  merge      git merge --no-edit origin/main as the owner (no push).              -NoMerge
  prototype  tools\update_prototype.ps1 (source driving + app tests, release build;
             target\release\grid-app.exe, local\playtest\current-build.json).      -NoPrototype
  player     tools\package_desktop.ps1 -OutDir local\release\<time>\player: the player build
             (--no-default-features --features names,dlaa; no dlaa with -WithoutPlayerDlss, target\player\release\grid-app.exe) beside the developer
             prototype, with its notices, zip and SHA256SUMS for checking; never the published
             local\release\vVERSION folder (backlog row 132).                   -NoPlayer
  gate       tools\build_gate.ps1 after building grid-soak (18-24 min); off unless -Gate.
             A failed gate stops the release before the copies.
  portable   target\release\grid-app.exe -> local\portable\GRID-Reassembly\target\release, and
             the settings\*.ini and non-Graphics launchers\Play GRID*.cmd that changed or are new.
                                                                                   -NoPortable
  apk        a temporary detached worktree of origin/main in local\release\apk-src-<rev>,
             tools\build_android.ps1 -BundleData -Profile -Event drift-nurburgring (-ProfileEvent),
             copied to local\android\apk as grid-<rev>-bundled-PRIVATE-profile-debug.apk (with its
             .json manifest). The bundled play APK (-BundleData -Event drift-nurburgring,
             grid-<rev>-bundled-PRIVATE-drift-nurburgring-debug.apk) is built only with -PlayApk:
             the owner no longer tests the drift APK on the phone (2026-12-15); then tools\prune_build_dirs.ps1 -ForWorktree and git worktree remove.
             Once every new APK is in place, the other *.apk files in local\android\apk are
             deleted (owner, 2026-11-02: old APKs go when new ones are built); the small .json
             manifests stay as the record.
             In the same worktree, tools\package_android.ps1 -NoPrompt builds and signs the PUBLIC
             code-only DRIG-v<version>-android-arm64.apk into local\release\v<version>\ (and its
             SHA256SUMS.txt) with the owner's release key. Without the key or a stored password it
             builds nothing and the draft says "public APK not built" with the reason.
             That public APK is the only APK players get (row 133): the PRIVATE APKs are developer
             builds for the owner's phones and never go into the release folder (package_android.ps1
             and package_desktop.ps1 refuse any other .apk there).
                                         -NoApk, -PlayApk, -NoProfileApk, -NoPublicApk, -KeepApkWorktree
  test order local\android\<APK test order>.txt: the previous APK names and sizes become the new
             ones, the "updated" time and the upper end of the F range move on, and when the
             bundled data did not change the previous revision joins the "no data copy" lists.
             A new "New in <rev> (Fa-Fb)" section goes above the older ones, with one TODO line
             per merged F entry (its English title); writing the owner-facing summary in place
             of the TODO lines stays the coordinator's job. Merged F numbers come from the
             log/Fnnnn.md files the merge adds. A copy of the old file goes to the release
             folder.                                                             -NoTestOrder
  draft      local\release\<time>.md: revisions, merged F range and commits, exe sha256,
             APK sizes and sha256, bundle version, step times; for the coordinator to turn into
             the log entry and commit.

Every cargo build takes the machine-wide build lock (tools\build_lock.ps1) inside the child
scripts. Exit code 0 when every step that ran passed.
#>
param(
    [switch]$DryRun,
    # Explicit private SDK/headers/libclang/license JSON; the prototype remains opt-in.
    [string]$DesktopDlaaConfig,
    [switch]$WithoutPlayerDlss,
    [switch]$NoMerge,
    [switch]$NoPrototype,
    [switch]$NoPlayer,
    [switch]$Gate,
    [switch]$NoPortable,
    [switch]$NoApk,
    [switch]$NoProfileApk,
    # Also build the bundled play APK of -Event (off since 2026-12-15: the owner no longer tests it).
    [switch]$PlayApk,
    [switch]$NoPublicApk,
    [switch]$NoTestOrder,
    [switch]$KeepApkWorktree,
    # Allow a linked worktree as the checkout (tests on a scratch worktree).
    [switch]$AllowWorktree,
    [string]$Remote = 'origin',
    [string]$Branch = 'main',
    [ValidateSet('donington', 'drift-nurburgring', 'washington')]
    [string]$Event = 'drift-nurburgring',
    # The bundled event of the -Profile APK: the drift bundle since F539, so it profiles the Drift
    # Battle the owner tests and has the drift APK's bundle version (no new data copy when switching).
    [ValidateSet('donington', 'drift-nurburgring', 'washington')]
    [string]$ProfileEvent = 'drift-nurburgring',
    # Machine-private folder (inputs, outputs); default local\ of this checkout.
    [string]$Local,
    [string]$GameRoot = 'C:\Program Files (x86)\Steam\steamapps\common\Grid',
    [string]$CommitName = 'Evgeniy Lupashin',
    [string]$CommitEmail = '34810566+PipeKnight@users.noreply.github.com'
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'build_lock.ps1')
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH" }
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
Set-Location -LiteralPath $root
if (-not $Local) { $Local = Join-Path $root 'local' }
$Local = [IO.Path]::GetFullPath($Local)
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$releaseDir = Join-Path $Local "release\$stamp"
$draftPath = Join-Path $Local "release\$stamp.md"
# Non-ASCII text through escapes: Windows PowerShell 5.1 reads a script without a BOM as ANSI.
function U([string]$s) { return [regex]::Unescape($s) }
$testOrderPath = Join-Path $Local ('android\' + (U '\u041f\u043e\u0440\u044f\u0434\u043e\u043a \u0442\u0435\u0441\u0442\u043e\u0432 APK.txt'))
$portable = Join-Path $Local 'portable\GRID-Reassembly'
$apkDir = Join-Path $Local 'android\apk'
$characteristics = Join-Path $Local 'ai-driver-characteristics.tsv'
$ps = Join-Path $PSHOME 'powershell.exe'

function Invoke-Git {
    $saved = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    try { $o = & git @args 2>&1; $code = $LASTEXITCODE } finally { $ErrorActionPreference = $saved }
    if ($code -ne 0) { throw "git $($args -join ' ') failed ($code): $(($o | Select-Object -Last 3) -join ' | ')" }
    return ,@($o | ForEach-Object { "$_" })
}
# cmd.exe runs the line and does the redirection. The line goes through an environment variable:
# PowerShell 5.1 breaks a native argument with inner quoted paths that contain spaces
# ("C:\Program Files (x86)\...").
function Invoke-CmdLine([string]$Line) {
    $env:GRID_CMDLINE = $Line
    try { & $env:ComSpec /d /c '%GRID_CMDLINE%'; return $LASTEXITCODE } finally { Remove-Item Env:\GRID_CMDLINE -ErrorAction SilentlyContinue }
}
function Invoke-Script([string]$Log, [string]$Script, [string]$Arguments, [string]$WorkDir = $root) {
    Push-Location -LiteralPath $WorkDir
    try { return Invoke-CmdLine "`"$ps`" -NoProfile -ExecutionPolicy Bypass -File `"$Script`" $Arguments > `"$Log`" 2>&1" }
    finally { Pop-Location }
}
function Get-Sha([string]$Path) {
    $stream=[IO.File]::OpenRead($Path)
    $hash=[Security.Cryptography.SHA256]::Create()
    try{return [BitConverter]::ToString($hash.ComputeHash($stream)).Replace('-','').ToLowerInvariant()}
    finally{$hash.Dispose();$stream.Dispose()}
}
function Get-RunningFrom([string]$Exe) {
    $full = [IO.Path]::GetFullPath($Exe)
    return @(Get-Process -Name grid-app -ErrorAction SilentlyContinue | Where-Object { $_.Path -and [IO.Path]::GetFullPath($_.Path) -eq $full })
}

$times = [ordered]@{}
$notes = New-Object System.Collections.Generic.List[string]
function Step([string]$Name, [scriptblock]$Body) {
    Write-Host "release: $Name ..."
    $t0 = Get-Date
    & $Body
    $times[$Name] = [int]((Get-Date) - $t0).TotalSeconds
    Write-Host "release: $Name done in $($times[$Name]) s"
}

# ---- preflight ---------------------------------------------------------------------------------
$gitDir = (Invoke-Git rev-parse --path-format=absolute --git-dir)[0]
$commonDir = (Invoke-Git rev-parse --path-format=absolute --git-common-dir)[0]
if ($gitDir -ne $commonDir -and -not $AllowWorktree) { throw "release: $root is a linked worktree; run in the main checkout (or pass -AllowWorktree for a test)" }
$tracked = Invoke-Git status --porcelain --untracked-files=no
if ($tracked.Count) { throw "release: tracked changes in $root; commit or set them aside first:`n$($tracked -join "`n")" }
Invoke-Git fetch -q $Remote | Out-Null
$upstream = "$Remote/$Branch"
$preHead = (Invoke-Git rev-parse HEAD)[0]
$upRev = (Invoke-Git rev-parse $upstream)[0]
$saved = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
$mt = @(& git merge-tree --write-tree --name-only HEAD $upstream 2>&1)
$mtCode = $LASTEXITCODE
$ErrorActionPreference = $saved
if ($mtCode -eq 1) {
    $conflicts = @($mt | Select-Object -Skip 1 | Where-Object { $_ -and $_ -notmatch '^(Auto-merging|CONFLICT) ' })
    $hint = ''
    if ($conflicts -contains 'PROJECT_LOG.md') {
        # Since F532 entries live in log/; Codex's local commits still prepend "## Gnnn" entries.
        $hint = "`nPROJECT_LOG.md conflicts: since F532 the log entries are files in log/. Merge by hand: keep origin/main's PROJECT_LOG.md, move each local '## Gnnn' entry into its own file with ``py -I tools/log_entry.py new --series G`` (then ``check --fix``), commit the merge, and run this script again."
    }
    throw "release: merging $upstream into HEAD would conflict in: $($conflicts -join ', '). Nothing was changed.$hint"
}
if ($mtCode -ne 0) { throw "release: git merge-tree failed ($mtCode): $($mt -join ' | ')" }
$newCommits = (Invoke-Git log --format='%h %s' "$preHead..$upstream")
# Merged F numbers: the log/Fnnnn.md files the merge adds (one file per entry since F532), minus
# earlier playable entries, which are not merged work. Commit subjects alone missed numbers written
# as "(row 115, F743)" (F741, F744, F746).
$newEntries = Invoke-Git diff --name-only --diff-filter=A $preHead $upstream -- 'log/F*.md'
$playableEntries = @()
$isPlayable = $false
foreach ($l in (Invoke-Git log --format='%x01%s' --name-only --diff-filter=A "$preHead..$upstream" -- 'log/F*.md')) {
    if ($l.StartsWith([string][char]1)) { $isPlayable = $l.Substring(1) -match '^F\d+:? playable'; continue }
    if ($isPlayable -and $l) { $playableEntries += $l }
}
$fNumbers = @($newEntries | Where-Object { $playableEntries -notcontains $_ } | ForEach-Object { if ($_ -match '^log/F(\d+)\.md$') { [int]$Matches[1] } } | Sort-Object -Unique)
$fRange = if ($fNumbers.Count -gt 1) { "F$($fNumbers[0])-F$($fNumbers[-1])" } elseif ($fNumbers.Count) { "F$($fNumbers[0])" } else { 'none' }
if (-not $NoPrototype -and (Get-RunningFrom (Join-Path $root 'target\release\grid-app.exe')).Count) { throw 'release: the prototype (target\release\grid-app.exe) is running; keep it open and release after it exits' }
if (-not $NoPortable -and (Get-RunningFrom (Join-Path $portable 'target\release\grid-app.exe')).Count) { throw 'release: the portable copy is running; release after it exits' }
foreach ($f in @('body-contact-directions.bin', 'body-impact-parameters.bin', 'deformation-parameters.bin', 'ai-driver-characteristics.tsv')) {
    if (-not (Test-Path -LiteralPath (Join-Path $Local $f))) { throw "release: private input $Local\$f is missing" }
}
$desktopArguments=''
if($DesktopDlaaConfig){
    if($NoPrototype){throw 'release: DLAA opt-in requires a fresh prototype build; do not reuse stale metadata/artifacts'}
    if($DesktopDlaaConfig -notmatch '^(?:[A-Za-z]:[\\/]|[\\/]{2}[^\\/?\.][^\\/]*[\\/][^\\/]+(?:[\\/]|$))'){throw 'release: DLAA config must be a fully absolute Windows drive or UNC path'}
    $DesktopDlaaConfig=[IO.Path]::GetFullPath($DesktopDlaaConfig)
    $desktopArguments=" -DesktopDlaaConfig `"$DesktopDlaaConfig`""
    # Read-only prerequisite/command plan; no lock, builds, app or artifact writes.
    & $ps -NoProfile -ExecutionPolicy Bypass -File (Join-Path $root 'tools/update_prototype.ps1') -GameRoot $GameRoot -DesktopDlaaConfig $DesktopDlaaConfig -DryRun
    if($LASTEXITCODE -ne 0){throw 'release: invalid explicit DLAA build configuration'}
}
$plan = @()
if (-not $NoMerge) { $plan += "merge $upstream $($upRev.Substring(0, 12)) into $($preHead.Substring(0, 12)) ($($newCommits.Count) new commits, $fRange)" }
if (-not $NoPrototype) { $plan += 'update_prototype' }
if (-not $NoPlayer) { $plan += "player build (package_desktop) into $releaseDir\player" }
if ($Gate) { $plan += 'build gate' }
if (-not $NoPortable) { $plan += "portable copy in $portable" }
if (-not $NoApk) { $plan += "APKs of $($upRev.Substring(0, 12)): $(@($(if ($PlayApk) { $Event }), $(if (-not $NoProfileApk) { 'profile' }), $(if (-not $NoPublicApk) { 'public (signed, if the release key exists)' })) -ne $null -join ' + ')" }
if (-not $NoTestOrder -and -not $NoApk) { $plan += 'APK test order' }
$plan += "draft $draftPath"
Write-Host "release: preflight passed in $root"
foreach ($p in $plan) { Write-Host "  - $p" }
foreach ($c in $newCommits) { Write-Host "    $c" }
if ($DryRun) { Write-Host 'release: dry run, nothing changed'; exit 0 }
New-Item -ItemType Directory -Force -Path $releaseDir | Out-Null

# ---- merge -------------------------------------------------------------------------------------
$head = $preHead
if (-not $NoMerge) {
    Step 'merge' {
        Invoke-Git -c "user.name=$CommitName" -c "user.email=$CommitEmail" merge --no-edit -m "merge: $upstream ($fRange) into Codex's local main for the playable rebuild" $upstream | Out-Host
        $script:head = (Invoke-Git rev-parse HEAD)[0]
    }
}
$changedAssets = (Invoke-Git diff --name-only $preHead $head -- settings '*.cmd')

# ---- prototype ---------------------------------------------------------------------------------
$build = $null
if (-not $NoPrototype) {
    Step 'prototype' {
        $code = Invoke-Script (Join-Path $releaseDir 'update_prototype.log') (Join-Path $root 'tools\update_prototype.ps1') ("-GameRoot `"$GameRoot`""+$desktopArguments)
        if ($code -ne 0) { throw "release: update_prototype failed ($code); see $releaseDir\update_prototype.log" }
        $script:build = Get-Content -LiteralPath (Join-Path $Local 'playtest\current-build.json') -Raw | ConvertFrom-Json
    }
}
$exe = Join-Path $root 'target\release\grid-app.exe'
$exeSha = if (Test-Path -LiteralPath $exe) { Get-Sha $exe } else { $null }

# ---- player ------------------------------------------------------------------------------------
# The release-for-players variant (no dev-tools) next to the developer prototype (row 132).
$playerLine = 'not built (-NoPlayer)'
if (-not $NoPlayer) {
    Step 'player' {
        $log = Join-Path $releaseDir 'package_desktop.log'
        $playerArgs = if ($WithoutPlayerDlss) { ' -WithoutDlss' } else { $desktopArguments }
        $code = Invoke-Script $log (Join-Path $root 'tools\package_desktop.ps1') ("-OutDir `"$releaseDir\player`"" + $playerArgs)
        $verdict = Get-Content -LiteralPath $log | Where-Object { $_ -match '^package=' } | Select-Object -Last 1
        if ($code -ne 0) { throw "release: player build failed ($verdict); see $log" }
        $sha = if ($verdict -match 'sha256=([0-9a-f]{64})') { $Matches[1] } else { '?' }
        $script:playerLine = "target\player\release\grid-app.exe sha256 $sha, packaged in local/release/$stamp/player"
    }
}

# ---- gate --------------------------------------------------------------------------------------
$gateLine = 'not run'
if ($Gate) {
    Step 'gate' {
        $code = Invoke-Script (Join-Path $releaseDir 'build_soak.log') (Join-Path $root 'tools\build_lock.ps1') 'cargo build --release -p grid-tools --bin grid-soak'
        if ($code -ne 0) { throw "release: grid-soak build failed; see $releaseDir\build_soak.log" }
        $code = Invoke-Script (Join-Path $releaseDir 'build_gate.log') (Join-Path $root 'tools\build_gate.ps1') ''
        $script:gateLine = (Get-Content -LiteralPath (Join-Path $releaseDir 'build_gate.log') | Where-Object { $_ -match '^gate_end' } | Select-Object -Last 1)
        if ($code -ne 0) { throw "release: build gate failed ($gateLine); see $releaseDir\build_gate.log. Nothing was copied." }
    }
}

# ---- portable ----------------------------------------------------------------------------------
$portableLine = 'not refreshed'
if (-not $NoPortable) {
    Step 'portable' {
        $desktopNative=$false
        if($DesktopDlaaConfig){
            if(-not $build -or @($build.desktop_features).Count -ne 2 -or @($build.desktop_features) -notcontains 'dlaa' -or @($build.desktop_features) -notcontains 'paint-specular' -or $build.executable_sha256 -ne $exeSha){throw 'release: actual feature build metadata does not match portable source'}
            if($build.desktop_dlaa_config_sha256 -ne (Get-Sha $DesktopDlaaConfig)){throw 'release: DLAA config changed during build'}
            $runtime=@($build.desktop_runtime)
            if($runtime.Count -ne 2 -or @($runtime.file) -notcontains 'nvngx_dlss.dll' -or @($runtime.file) -notcontains 'DLSS-LICENSE.txt'){throw 'release: missing actual DLAA runtime inventory'}
            if(($runtime | Where-Object {$_.file -eq 'nvngx_dlss.dll'}).sha256 -ne '8707e53b26c68c606b98bf31c223485ff30d310a261b1a36d48b2eaabc1507ec'){throw 'release: unpinned DLAA runtime metadata'}
            foreach($item in $runtime){
                $runtimeSource=Join-Path (Split-Path -Parent $exe) $item.file
                if(-not (Test-Path -LiteralPath $runtimeSource) -or (Get-Sha $runtimeSource) -ne $item.sha256){throw 'release: actual DLAA runtime/license changed or missing'}
            }
            $desktopNative=$true
        }
        $dest = Join-Path $portable 'target\release'
        New-Item -ItemType Directory -Force -Path $dest | Out-Null
        Copy-Item -LiteralPath $exe -Destination (Join-Path $dest 'grid-app.exe') -Force
        $copied = Get-Sha (Join-Path $dest 'grid-app.exe')
        if ($copied -ne $exeSha) { throw 'release: the portable exe differs from target\release\grid-app.exe after the copy' }
        if($desktopNative){
            foreach($item in $runtime){
                $runtimeSource=Join-Path (Split-Path -Parent $exe) $item.file
                Copy-Item -LiteralPath $runtimeSource -Destination (Join-Path $dest $item.file) -Force
                if((Get-Sha (Join-Path $dest $item.file)) -ne $item.sha256){throw 'release: portable runtime/license copy differs'}
            }
        }
        $synced = @()
        $sources = @(Get-ChildItem -LiteralPath (Join-Path $root 'settings') -Filter '*.ini' -File | ForEach-Object { @{ Src = $_.FullName; Rel = "settings\$($_.Name)" } })
        $sources += @(Get-ChildItem -LiteralPath (Join-Path $root 'launchers') -Filter 'Play GRID*.cmd' -File | Where-Object { $_.Name -notlike 'Play GRID Graphics*' -and ($desktopNative -or $_.Name -ne 'Play GRID DLAA.cmd') } | ForEach-Object { @{ Src = $_.FullName; Rel = "launchers\$($_.Name)" } })
        foreach ($s in $sources) {
            $d = Join-Path $portable $s.Rel
            if (-not (Test-Path -LiteralPath $d) -or (Get-Sha $d) -ne (Get-Sha $s.Src)) { New-Item -ItemType Directory -Force -Path (Split-Path -Parent $d) | Out-Null; Copy-Item -LiteralPath $s.Src -Destination $d -Force; $synced += $s.Rel }
        }
        $optionalLauncher=Join-Path $portable 'launchers\Play GRID DLAA.cmd'
        if(-not $desktopNative -and (Test-Path -LiteralPath $optionalLauncher)){Remove-Item -LiteralPath $optionalLauncher -ErrorAction Stop}
        $script:portableLine = "exe sha256 $copied; launchers/settings updated: $(if ($synced.Count -gt 8) { "$($synced.Count) files ($(($synced | Select-Object -First 8) -join ', '), ...)" } elseif ($synced.Count) { $synced -join ', ' } else { 'none' })"
    }
}

# ---- APKs --------------------------------------------------------------------------------------
$apks = New-Object System.Collections.Generic.List[object]
$apkRev = $upRev.Substring(0, 12)
$publicApkLine = 'not built'
if (-not $NoApk) {
    Step 'apk' {
        $wt = Join-Path $Local "release\apk-src-$apkRev"
        if (Test-Path -LiteralPath $wt) { throw "release: $wt exists (a previous run kept it); remove it with prune_build_dirs -ForWorktree and git worktree remove first" }
        Invoke-Git worktree add --detach $wt $upRev | Out-Host
        try {
            # build_android.ps1 names a bundle of a non-default event with -<event>; the profile APK
            # gets -profile after it. Releases before F539 built the profile APK with the default
            # (Donington) bundle; -ProfileEvent picks it, the release name stays ...-profile-debug.apk.
            $variants = @()
            if ($PlayApk) { $variants += @{ Event = $Event; Args = ''; Suffix = $Event; Built = $(if ($Event -eq 'donington') { '' } else { "-$Event" }) } }
            if (-not $NoProfileApk) { $variants += @{ Event = $ProfileEvent; Args = '-Profile'; Suffix = 'profile'; Built = $(if ($ProfileEvent -eq 'donington') { '-profile' } else { "-$ProfileEvent-profile" }) } }
            foreach ($v in $variants) {
                $log = Join-Path $releaseDir "apk-$($v.Suffix).log"
                $t0 = Get-Date
                # The lock is taken here, not only in build_android.ps1: the worktree's copy of that
                # script is origin/main's, which may predate the lock. A child that knows the lock
                # sees GRID_BUILD_LOCK and runs under this one.
                $lock = Enter-BuildLock -Purpose "release_playable APK $($v.Suffix)" -HoldMinutes 120  # the longest APK build alone was 1617 s; with a second night holder the drift APK's from-scratch builds passed 55 min (2026-12-15) and the limit killed the release
                try { $code = Invoke-Script $log (Join-Path $wt 'tools\build_android.ps1') "-BundleData -Event $($v.Event) -Characteristics `"$characteristics`" -GameRoot `"$GameRoot`" $($v.Args)" $wt }
                finally { Exit-BuildLock $lock }
                if ($code -ne 0) { throw "release: build_android $($v.Args) failed ($code); see $log" }
                $built = Join-Path $wt "local\android\apk\grid-$apkRev-bundled-PRIVATE$($v.Built)-debug.apk"
                if (-not (Test-Path -LiteralPath $built)) { throw "release: build_android did not produce $built" }
                New-Item -ItemType Directory -Force -Path $apkDir | Out-Null
                $name = "grid-$apkRev-bundled-PRIVATE-$($v.Suffix)-debug.apk"
                $out = Join-Path $apkDir $name
                Copy-Item -LiteralPath $built -Destination $out -Force
                Copy-Item -LiteralPath "$built.json" -Destination "$out.json" -Force
                $manifest = Get-Content -LiteralPath "$built.json" -Raw | ConvertFrom-Json
                $apks.Add([pscustomobject]@{ Name = $name; Bytes = (Get-Item -LiteralPath $out).Length; Sha256 = Get-Sha $out
                    Bundle = $manifest.bundled_data.version; Seconds = [int]((Get-Date) - $t0).TotalSeconds; Suffix = $v.Suffix })
            }
            # The public code-only APK (docs/ANDROID.md "Public APK"): signed with the owner's key,
            # never the bundled data. A missing key or password is a note, not a release failure.
            $publicScript = Join-Path $wt 'tools\package_android.ps1'
            if ($NoPublicApk) { $script:publicApkLine = 'not built (-NoPublicApk)' }
            elseif (-not (Test-Path -LiteralPath $publicScript)) { $script:publicApkLine = "not built ($upstream has no tools\package_android.ps1)" }
            else {
                $log = Join-Path $releaseDir 'apk-public.log'
                $t0 = Get-Date
                $lock = Enter-BuildLock -Purpose 'release_playable public APK' -HoldMinutes 120
                try { $code = Invoke-Script $log $publicScript "-NoPrompt -GameRoot `"$GameRoot`"" $wt }
                finally { Exit-BuildLock $lock }
                $verdict = @(Get-Content -LiteralPath $log -ErrorAction SilentlyContinue | Where-Object { $_ -match '^package_android=' }) | Select-Object -Last 1
                if ($code -eq 0) { $script:publicApkLine = "$verdict; built in $([int]((Get-Date) - $t0).TotalSeconds) s" }
                elseif ($code -eq 2) { $script:publicApkLine = "NOT BUILT: $verdict" }
                else { throw "release: package_android.ps1 failed ($code); see $log" }
            }
            # Old APKs go once all new ones exist (owner, 2026-11-02); a failed build keeps them.
            $keep = @($apks | ForEach-Object { $_.Name })
            foreach ($f in @(Get-ChildItem -LiteralPath $apkDir -Filter '*.apk' -File | Where-Object { $keep -notcontains $_.Name })) {
                Remove-Item -LiteralPath $f.FullName -Force
                $notes.Add("deleted old APK $($f.Name) ($([math]::Round($f.Length / 1MB)) MB)")
            }
        } finally {
            if ($KeepApkWorktree) { $notes.Add("APK worktree kept: $wt") }
            else {
                $code = Invoke-Script (Join-Path $releaseDir 'prune.log') (Join-Path $root 'tools\prune_build_dirs.ps1') "-ForWorktree `"$wt`" -Apply"
                if ($code -ne 0) { $notes.Add("prune_build_dirs -ForWorktree $wt failed ($code); see prune.log") }
                try { Invoke-Git worktree remove --force $wt | Out-Null } catch { $notes.Add("git worktree remove $wt failed: $($_.Exception.Message)") }
            }
        }
    }
}

# ---- APK test order ----------------------------------------------------------------------------
$testOrderLine = 'not updated'
$bundleNote = ''
if (-not $NoTestOrder -and $apks.Count -and (Test-Path -LiteralPath $testOrderPath)) {
    Step 'test-order' {
        $bytes = [IO.File]::ReadAllBytes($testOrderPath)
        $bom = $bytes.Length -ge 3 -and $bytes[0] -eq 0xEF -and $bytes[1] -eq 0xBB -and $bytes[2] -eq 0xBF
        $text = [Text.Encoding]::UTF8.GetString($bytes, $(if ($bom) { 3 } else { 0 }), $bytes.Length - $(if ($bom) { 3 } else { 0 }))
        Copy-Item -LiteralPath $testOrderPath -Destination (Join-Path $releaseDir 'test-order-before.txt')
        $mb = U '\u041c\u0411'
        $old = [regex]::Match($text, "grid-([0-9a-f]{12})-bundled-PRIVATE-$([regex]::Escape($apks[0].Suffix))-debug\.apk")
        $changes = @()
        if ($old.Success -and $old.Groups[1].Value -ne $apkRev) {
            $oldRev = $old.Groups[1].Value
            foreach ($a in $apks) {
                $size = [Math]::Round($a.Bytes / 1e6)
                $pattern = "grid-$oldRev-bundled-PRIVATE-$([regex]::Escape($a.Suffix))-debug\.apk(\s*)\(\d+ $mb"
                $n = [regex]::Matches($text, $pattern).Count
                $text = [regex]::Replace($text, $pattern, { param($m) "$($a.Name)$($m.Groups[1].Value)($size $mb" })
                $changes += "$($a.Suffix): $n name(s)"
            }
            # "updated DD.MM.YYYY at HH:MM. New builds <rev> (Fa-Fb):"
            $updated = U '\u043e\u0431\u043d\u043e\u0432\u043b\u0435\u043d\u043e'
            $at = U '\u0432'
            $now = Get-Date
            $text = [regex]::Replace($text, "$updated \d\d\.\d\d\.\d{4} $at \d\d:\d\d", "$updated $($now.ToString('dd.MM.yyyy')) $at $($now.ToString('HH:mm'))")
            # Only the header's "New build <rev> (Fa-Fb)"; older "New in <rev>" sections keep their names.
            $newBuild = U '\u041d\u043e\u0432\u0430\u044f \u0441\u0431\u043e\u0440\u043a\u0430 '
            $text = [regex]::Replace($text, "($newBuild)$oldRev(\s*\(F\d+)" + [char]0x2013 + "F\d+", { param($m) "$($m.Groups[1].Value)$apkRev$($m.Groups[2].Value)$([char]0x2013)$(if ($fNumbers.Count) { "F$($fNumbers[-1])" } else { 'F?' })" })
            # Same bundled data as the previous APK: no data copy when installed over it either.
            $prevJson = Join-Path $apkDir "grid-$oldRev-bundled-PRIVATE-$($apks[0].Suffix)-debug.apk.json"
            $sameData = $false
            if (Test-Path -LiteralPath $prevJson) {
                $prevBundle = (Get-Content -LiteralPath $prevJson -Raw | ConvertFrom-Json).bundled_data.version
                $sameData = $prevBundle -eq $apks[0].Bundle
                if ($sameData) {
                    $builds = U '\u0441\u0431\u043e\u0440\u043a[\u0430\u0438]'
                    $text = [regex]::Replace($text, "(?i)($builds )((?:[0-9a-f]{12}, )*[0-9a-f]{12}\b)", { param($m) if ($m.Groups[2].Value -match "$oldRev|$apkRev") { $m.Value } else { "$($m.Groups[1].Value)$oldRev, $($m.Groups[2].Value)" } })
                    $script:bundleNote = "bundled data unchanged since $oldRev (version $($prevBundle.Substring(0, 12))); $oldRev added to the no-copy lists"
                } else {
                    $script:bundleNote = "bundled data CHANGED since $oldRev ($($prevBundle.Substring(0, 12)) -> $($apks[0].Bundle.Substring(0, 12))): installing over an older drift build copies the data again; fix the no-copy lists in the test order by hand"
                }
            }
            # "- New in <rev> (Fa-Fb):" above the previous sections, one TODO line per merged entry with
            # its English title; the coordinator replaces them with the owner-facing summary.
            $newIn = U 'Новое в '
            $summary = 'feature summary not touched'
            if ($text -notmatch "$newIn$apkRev\b") {
                $range = if ($fNumbers.Count -gt 1) { "F$($fNumbers[0])$([char]0x2013)F$($fNumbers[-1])" } elseif ($fNumbers.Count) { "F$($fNumbers[0])" } else { '' }
                $section = @("- $newIn$apkRev$(if ($range) { " ($range)" }):")
                foreach ($n in $fNumbers) {
                    $entry = Join-Path $root ('log\F{0:D4}.md' -f $n)
                    $title = if (Test-Path -LiteralPath $entry) { [string](Get-Content -LiteralPath $entry -Encoding UTF8 -TotalCount 1) -replace '^F\d+\s+', '' -replace '\s*\(\d{4}-\d\d-\d\d,[^()]*\)\.?\s*$', '' } else { '' }
                    $section += "  - TODO F${n}: $title"
                }
                if ($sameData) { $section += '  ' + (U 'Данные внутри APK те же, копирования не будет.') }
                $nl = if ($text -match "`r`n") { "`r`n" } else { "`n" }
                $first = [regex]::Match($text, "(?m)^- $newIn")
                if ($first.Success) {
                    $text = $text.Insert($first.Index, ($section -join $nl) + $nl)
                    $summary = "section '$newIn$apkRev' drafted with $($fNumbers.Count) TODO line(s): replace them with the summary"
                } else {
                    $summary = "no earlier '$newIn' section found; feature summary not touched"
                }
            }
            $enc = New-Object Text.UTF8Encoding($bom)
            [IO.File]::WriteAllText($testOrderPath, $text, $enc)
            $script:testOrderLine = "previous $oldRev -> $apkRev ($($changes -join ', ')); $summary"
        } else {
            $script:testOrderLine = 'no previous bundled APK name found; not changed'
        }
    }
}

# ---- draft log entry ---------------------------------------------------------------------------
$md = New-Object System.Collections.Generic.List[string]
$md.Add("# Release draft $stamp")
$md.Add('')
$md.Add("Draft log entry for the coordinator (fill in the F number, the feature summary and commit it).")
$md.Add('')
$md.Add("FNNN Playable $($head.Substring(0, 12)) with $fRange, portable copy and APKs $apkRev ($(Get-Date -Format 'yyyy-MM-dd'), Claude Code, coordinator; tools/release_playable.ps1).")
$md.Add("- Main checkout: $($preHead.Substring(0, 12)) + merge of $upstream $($upRev.Substring(0, 12)) -> $($head.Substring(0, 12)) (not pushed). New commits: $($newCommits.Count), $fRange.")
if ($build) { $md.Add("- PC prototype: $($build.display_revision), grid-app.exe sha256 $($build.executable_sha256), $((Get-Item -LiteralPath $exe).Length) bytes; update_prototype source driving and app tests passed; $($build.rustc).") }
elseif ($exeSha) { $md.Add("- PC prototype not rebuilt; current grid-app.exe sha256 $exeSha.") }
$md.Add("- Player build (no dev-tools): $playerLine.")
if ($Gate) { $md.Add("- Build gate: $gateLine.") }
$md.Add("- Desktop features: $(if($build){@($build.desktop_features) -join ','}else{'not rebuilt'}); native runtime acceptance is separate.")
$md.Add("- Portable copy: $portableLine.")
foreach ($a in $apks) { $md.Add("- APK $($a.Name): $($a.Bytes) bytes, sha256 $($a.Sha256), bundle $($a.Bundle.Substring(0, 12)), built in $($a.Seconds) s.") }
if ($bundleNote) { $md.Add("- $bundleNote.") }
if (-not $NoApk) { $md.Add("- Public APK: $publicApkLine.") }
$md.Add("- APK test order: $testOrderLine.")
if ($changedAssets.Count) { $md.Add("- Launchers/settings changed by the merge: $($changedAssets -join ', ').") }
foreach ($n in $notes) { $md.Add("- Note: $n") }
$md.Add("- Step times (s): $((@($times.Keys | ForEach-Object { "$_ $($times[$_])" })) -join ', '). Logs: local/release/$stamp/.")
$md.Add('')
$md.Add('Merged commits:')
foreach ($c in $newCommits) { $md.Add("- $c") }
$md | Set-Content -LiteralPath $draftPath -Encoding utf8
Write-Host "release: done; draft $draftPath"
$md | ForEach-Object { Write-Host "  $_" }
