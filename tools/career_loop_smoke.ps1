# Interactive career-loop smoke: main menu -> GRID World -> driver offer -> race -> rewards -> GRID World -> quit (docs/CAREER_SCREEN.md).
#
# Runs the release grid-app in real windows, unattended, on a fresh career in
# a scratch data dir under local/ (sound 0). -Entry menu (default) starts it
# as a player does, without flags: the main menu (zone 1) opens and
# GRID_CAREER_AUTO picks GRID World there after 3 s. -Entry career starts
# with --career (GRID World is still entered from the main menu; the
# processes front end and -PagesOnly always use it). GRID_CAREER_AUTO=offer
# then walks GRID World -> Driver Offers -> the first offer -> Race Options -> Go To Race,
# GRID_AUTOPILOT drives the race, GRID_RESULTS_CONTINUE leaves the results,
# and the screen that comes back pages through the rewards and quits.
# -FrontEnd host (default) checks screens attached to one window; processes
# checks the older process hand-off. -Shots S1,S2,... passes GRID_WINDOW_SHOTS;
# each screen saves shots at those seconds to the data dir.
# -PagesOnly runs only the career screen (no supervisor, no race), so its
# shots show the pages before the race; it ends with the hand-off code 22.
# -Season walks a seeded season (GRID_CAREER_SEED=season, GRID_CAREER_AUTO=season):
# team name, the garage's scenes, Team Branding, the Le Mans
# choice, Skip Le Mans, End Of Season, Start Of Season, quit (exit 0); the
# Team Branding page must show its 3D pattern carousel (docs/LIVERY_CAROUSEL.md).
# -OwnEvent proves the other way through the career, an event of the player's
# own team: GRID World -> Race Events -> the event (GRID_CAREER_AUTO=7, two
# short races) -> a car bought -> Race Options -> both races on autopilot ->
# every page of the loading screen after it (standings, sponsors, Reputation
# Earned, Race Licence) -> the bank -> GRID World -> quit. It runs two cases
# one after the other, each on a small career that this script writes itself:
# `finish` (no licence comes near) and `licence` (one point short of the Pro
# licence of Europe, so that any reputation wins it), and ends with one
# verdict line for both. -AtOnce runs them side by side. It needs nothing but
# -Exe and the game. -BeforeRaceLicence is for an executable from before Race
# Licence was in the port: it leaves out the steps that such a one cannot log,
# and the career owns the car already, because such a one does not sell it.
# The career screen's front-end sound source must start (the F772 sink);
# settings.ini keeps it silent. Prints a verdict and the log path. This
# script does not build.
param(
    [string]$Exe = 'target\release\grid-app.exe',
    [string]$OutDir = '',
    [string]$Auto = 'offer',
    [string]$Shots = '',
    [ValidateSet('host', 'processes')]
    [string]$FrontEnd = 'host',
    [ValidateSet('menu', 'career')]
    [string]$Entry = 'menu',
    [string[]]$WindowArgs = @(),
    [switch]$PagesOnly,
    [switch]$Season,
    [switch]$OwnEvent,
    [ValidateSet('', 'finish', 'licence')]
    [string]$OwnCase = '',
    [switch]$AtOnce,
    [switch]$BeforeRaceLicence,
    [int]$TimeoutSec = 900
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
if (-not (Test-Path $Exe)) { Write-Output "FAIL: $Exe is missing (build grid-app --release first)"; exit 2 }
if (-not $OutDir) { $OutDir = Join-Path 'local\career-loop' (Get-Date -Format 'yyyyMMdd-HHmmss') }
if ($OwnEvent -and -not $OwnCase) {
    # Both cases, each by this script itself in a process of its own.
    $shell = (Get-Process -Id $PID).Path
    $runs = foreach ($case in 'finish', 'licence') {
        $dir = Join-Path $OutDir $case
        New-Item -ItemType Directory -Force $dir | Out-Null
        $arguments = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$PSCommandPath`"", '-OwnEvent', '-OwnCase', $case,
            '-Exe', "`"$Exe`"", '-OutDir', "`"$dir`"", '-Entry', $Entry)
        if ($PSBoundParameters.ContainsKey('TimeoutSec')) { $arguments += @('-TimeoutSec', $TimeoutSec) }
        if ($Shots) { $arguments += @('-Shots', $Shots) }
        if ($BeforeRaceLicence) { $arguments += '-BeforeRaceLicence' }
        $run = Start-Process -FilePath $shell -ArgumentList $arguments -RedirectStandardOutput (Join-Path $dir 'verdict.txt') -PassThru -NoNewWindow
        $null = $run.Handle
        if (-not $AtOnce) { $run.WaitForExit() }
        [pscustomobject]@{ Case = $case; Run = $run; Verdict = Join-Path $dir 'verdict.txt' }
    }
    $results = foreach ($r in $runs) {
        $r.Run.WaitForExit()
        Get-Content $r.Verdict | Write-Host
        "$($r.Case)=$(if ($r.Run.ExitCode -eq 0) { 'PASS' } else { 'FAIL' })"
    }
    $failed = @($results | Where-Object { $_ -match 'FAIL' }).Count
    Write-Output "$(if ($failed) { 'FAIL' } else { 'PASS' }) career-own-event: $($results -join ' ') out=$OutDir"
    exit $(if ($failed) { 1 } else { 0 })
}
# Two races of about 270 s each, and the pages around them.
if ($OwnEvent -and -not $PSBoundParameters.ContainsKey('TimeoutSec')) { $TimeoutSec = 1200 }
$data = Join-Path $OutDir 'data'
New-Item -ItemType Directory -Force $data | Out-Null
$utf8 = New-Object System.Text.UTF8Encoding($false)
[IO.File]::WriteAllText((Join-Path $data 'settings.ini'), "[sound]`neffects = 0`nspeech = 0`nmusic = 0`n", $utf8)
$log = Join-Path $OutDir 'career-loop.log'
$err = Join-Path $OutDir 'career-loop.err.log'

if ($OwnEvent) {
    # A founded team that has seen every scene of its garage, with money, a
    # team mate and two sponsors (career/save.rs; what it leaves out has its
    # default). Its last line is the FNV-1a sum of the lines before.
    $Auto = '7'
    $europe = if ($OwnCase -eq 'licence') { 79999 } else { 10000 }
    $save = @(
        'grid-career 1', 'first_race_done 1', 'race_options 0 0 0', 'money 1000000', "reputation $europe 0 0 0 0",
        'season_number 1', 'team_founded 1', 'team_name Smoke Team', 'team_livery 1 48 61 65 18', 'team_mate 185 20',
        'sponsor_offer 5', 'sponsor_offer 64', 'major_sponsor 5', 'minor_sponsor 0 64',
        'presented first_garage new_car second_garage third_garage first_sponsor',
        'licence_scenes europe_pro usa_pro japan_pro europe_expert usa_expert japan_expert international',
        $(if ($BeforeRaceLicence) { 'car 9 0' }), '') -ne $null -join "`n"
    $sum = [System.Numerics.BigInteger]::Parse('14695981039346656037')
    $whole = [System.Numerics.BigInteger]::Pow(2, 64)
    foreach ($byte in $utf8.GetBytes($save)) {
        # The exclusive or touches the lowest byte only.
        $low = [int]($sum % 256)
        $sum = (($sum - $low + ($low -bxor $byte)) * 1099511628211) % $whole
    }
    $digits = -join ($(for ($i = 60; $i -ge 0; $i -= 4) { '{0:x}' -f [int](($sum / [System.Numerics.BigInteger]::Pow(2, $i)) % 16) }))
    [IO.File]::WriteAllText((Join-Path $data 'career.save'), "${save}checksum $digits`n", $utf8)
}
if ($Season) { $Auto = 'season'; $env:GRID_CAREER_SEED = 'season' } else { Remove-Item Env:GRID_CAREER_SEED -ErrorAction SilentlyContinue }
$env:GRID_CAREER_AUTO = $Auto
$env:GRID_AUTOPILOT = '1'
$env:GRID_RESULTS_CONTINUE = '3'
if ($Shots) { $env:GRID_WINDOW_SHOTS = $Shots } else { Remove-Item Env:GRID_WINDOW_SHOTS -ErrorAction SilentlyContinue }
if ($FrontEnd -eq 'processes') { $env:GRID_FRONT_END = 'processes' } else { Remove-Item Env:GRID_FRONT_END -ErrorAction SilentlyContinue }
# The processes front end's player start is Race Day (event_menu::supervise).
if ($PagesOnly -or $FrontEnd -eq 'processes') { $Entry = 'career' }
$appArgs = if ($PagesOnly) { @('--career-screen', '--data-dir', $data) } elseif ($Entry -eq 'menu') { @('--data-dir', $data) } else { @('--career', '--data-dir', $data) }
$appArgs += $WindowArgs
$started = Get-Date
$p = Start-Process -FilePath $Exe -ArgumentList $appArgs -RedirectStandardOutput $log -RedirectStandardError $err -PassThru -NoNewWindow
$null = $p.Handle  # keeps ExitCode readable after the exit
if (-not $p.WaitForExit($TimeoutSec * 1000)) {
    # The supervisor and its children: stop the whole tree.
    & taskkill /T /F /PID $p.Id | Out-Null
    $code = 'timeout'
} else {
    $code = $p.ExitCode
}
$seconds = [int]((Get-Date) - $started).TotalSeconds

# The flow, in order; each step must follow the previous one.
$pages = @(
    @('career opens', 'drive_career version=1 event=open '),
    @('sounds start', 'hud_audio version=1 event=queued .*cues=menu,screen'),
    @('screen fades in', 'reason=screen_open'),
    @('driver offers page', 'drive_career version=1 event=page page=driveroffers'),
    @('offer details page', 'drive_career version=1 event=page page=offerdetails'),
    @('race options page', 'drive_career version=1 event=page page=race_options'),
    @('offer taken', 'drive_career version=1 event=offer_taken '),
    @('screen fades out', 'reason=career_go')
)
# A leaving screen logs its hand-off before its own exit; the next process
# logs its start-up lines before its window shows (handoff_ready).
$alone = @(@('screen exits', 'event=exit next=Code\(22\)'))
$processLoop = @(
    @('screen hands off', 'event=handoff code=22'),
    @('race shows', 'event=handoff_ready'),
    @('race fades in', 'reason=race_start'),
    @('race hands back', 'event=handoff code=21'),
    @('race added', 'drive_career version=1 event=race_added '),
    @('offer paid', 'drive_career version=1 event=offer_paid '),
    @('career shows', 'event=handoff_ready'),
    @('rewards fade in', 'reason=screen_open'),
    @('rewards page', 'drive_career version=1 event=page page=rewards'),
    @('career quits', 'drive_career version=1 event=quit'),
    @('career closes', 'event=exit next=Close')
)
$hostLoop = @(
    @('career yields to host', 'front_end version=1 event=exit screen=Career code=22'),
    @('loading attaches', 'front_end version=1 event=attach screen=Loading'),
    @('race attaches', 'front_end version=1 event=attach screen=Race'),
    @('race fades in', 'reason=race_start'),
    @('race yields to host', 'front_end version=1 event=exit screen=Race code=21'),
    @('race added', 'drive_career version=1 event=race_added '),
    @('offer paid', 'drive_career version=1 event=offer_paid '),
    @('career attaches again', 'front_end version=1 event=attach screen=Career'),
    @('rewards fade in', 'reason=screen_open'),
    @('rewards page', 'drive_career version=1 event=page page=rewards'),
    @('career quits', 'drive_career version=1 event=quit'),
    @('career closes', 'front_end version=1 event=exit screen=Career code=0')
)
$loop = if ($FrontEnd -eq 'host') { $hostLoop } else { $processLoop }
$seasonSteps = @(
    @('career opens', 'drive_career version=1 event=open '),
    @('sounds start', 'hud_audio version=1 event=queued .*cues=menu,screen'),
    @('team named', 'drive_career version=1 event=team_named name="My Team"'),
    @('team branding page', 'drive_career version=1 event=page page=livery'),
    @('new car scene', 'drive_career version=1 event=garage_scene scene=new_car'),
    @('parked car repainted', 'garage_repaint design='),
    @('livery kept', 'drive_career version=1 event=team_livery '),
    @('le mans choice', 'drive_career version=1 event=page page=lemans'),
    @('skip confirm', 'drive_career version=1 event=page page=confirm_skip_lemans'),
    @('le mans refused', 'drive_career version=1 event=lemans_refused '),
    @('end of season', 'drive_career version=1 event=page page=season_end'),
    @('driver rankings', 'drive_career version=1 event=page page=rankings:drivers:'),
    @('team rankings', 'drive_career version=1 event=page page=rankings:teams:'),
    @('season ended', 'drive_career version=1 event=season_ended season=2 '),
    @('start of season', 'drive_career version=1 event=page page=season_start'),
    @('grid world', 'drive_career version=1 event=page page=home'),
    @('career quits', 'drive_career version=1 event=quit'),
    @('career closes', 'event=exit next=Close')
)
$won = if ($OwnCase -eq 'licence') { 'Some\(1\)' } else { 'None' }
$ownSteps = @(
    @('career opens', 'drive_career version=1 event=open '),
    @('sounds start', 'hud_audio version=1 event=queued .*cues=menu,screen'),
    @('screen fades in', 'reason=screen_open'),
    @('regions page', 'drive_career version=1 event=page page=regions'),
    @('events page', 'drive_career version=1 event=page page=events:Europe'),
    @('event details page', 'drive_career version=1 event=page page=details'),
    @('car page', 'drive_career version=1 event=page page=cars'),
    @('car bought', 'drive_career version=1 event=bought '),
    @('race options page', 'drive_career version=1 event=page page=race_options'),
    @('event entered', 'drive_career version=1 event=entered event_id=7 '),
    @('first race starts', 'drive_career version=1 event=go event_id=7 race=1 '),
    @('first race fades in', 'reason=race_start'),
    @('first race added', 'drive_career version=1 event=race_added event_id=7 race=1 '),
    @('second race starts', 'drive_career version=1 event=go event_id=7 race=2 '),
    @('second race added', 'drive_career version=1 event=race_added event_id=7 race=2 '),
    @('event paid', 'drive_career version=1 event=paid event_id=7 '),
    @('reputation page ready', "career_reputation version=1 event=ready .*region=Europe licence=$won"),
    @('driver standings', 'career_loading direction=exit page=drivers'),
    @('team standings', 'career_loading page=teams'),
    @('sponsors', 'career_loading page=sponsors'),
    @('reputation earned', 'career_loading page=reputation')
)
if ($BeforeRaceLicence) { $ownSteps = @($ownSteps | Where-Object { $_[0] -ne 'car bought' }) }
if (-not $BeforeRaceLicence) {
    $ownSteps += , @('race licence', "career_reputation version=1 event=race_licence new=$(if ($OwnCase -eq 'licence') { 'true' } else { 'false' })")
    if ($OwnCase -eq 'licence') { $ownSteps += , @('new card in its box', 'career_reputation version=1 event=card_in_box') }
}
$ownSteps += , @('loading screen ends', 'career_loading page=rewards')
$ownSteps += , @('bank page', 'drive_career version=1 event=page page=rewards')
if (-not $BeforeRaceLicence) { $ownSteps += , @('back in grid world', 'drive_career version=1 event=page page=home') }
$ownSteps += , @('career quits', 'drive_career version=1 event=quit')
$ownSteps += , @('career closes', 'front_end version=1 event=exit screen=Career code=0')
# -Entry menu: the main menu (garage zone 1) opens first; GRID World is chosen
# there after the screen has faded in and its sounds started.
if ($Entry -eq 'menu') {
    $opens = @(,@('main menu opens', 'career_garage event=ready phase=\S+ zone=01'))
    $chosen = @(,@('grid world chosen', 'drive_career version=1 event=main_menu link=career'))
    $pages = @(,$pages[0]) + $opens + $pages[1..2] + $chosen + $pages[3..($pages.Count - 1)]
    $seasonSteps = @(,$seasonSteps[0]) + $opens + @(,$seasonSteps[1]) + $chosen + $seasonSteps[2..($seasonSteps.Count - 1)]
    $ownSteps = @(,$ownSteps[0]) + $opens + $ownSteps[1..2] + $chosen + $ownSteps[3..($ownSteps.Count - 1)]
}
$steps = if ($Season) { $seasonSteps } elseif ($OwnEvent) { $ownSteps } elseif ($PagesOnly) { $pages + $alone } else { $pages + $loop }
$expected = if ($PagesOnly -and -not $Season) { 22 } else { 0 }
# A race logs several lines a tick; without them the search takes seconds, not minutes.
$ticks = [regex]'^(drive_(input|sample|lap_sample|handling_sample|deformation_sample)|vehicle_packed_geometry|osd_brake) '
$lines = @(if (Test-Path $log) { foreach ($line in [IO.File]::ReadLines((Resolve-Path $log).ProviderPath)) { if (-not $ticks.IsMatch($line)) { $line } } })
$at = 0
$missing = $null
foreach ($s in $steps) {
    $found = $false
    for ($i = $at; $i -lt $lines.Count; $i++) {
        if ($lines[$i] -match $s[1]) { $at = $i + 1; $found = $true; break }
    }
    if (-not $found) { $missing = $s[0]; break }
}
$paid = @($lines | Select-String 'event=offer_paid .* money=(-?\d+)' | ForEach-Object { $_.Matches[0].Groups[1].Value }) | Select-Object -Last 1
$rewards = @($lines | Select-String 'event=page page=rewards' ).Count
$raceResults = @($lines | Select-String 'drive_career version=1 event=race_added ').Count
$payouts = @($lines | Select-String 'drive_career version=1 event=offer_paid ').Count
$hostWindows = @($lines | Select-String 'front_end version=1 event=open window=one').Count
# The window sizes the screens and the race showed (screen_transition
# window_shown), to check -WindowArgs '--resolution','WxH' on every path
# (backlog row 147).
$sizes = (@($lines | Select-String 'event=window_shown physical=(\d+x\d+)' | ForEach-Object { $_.Matches[0].Groups[1].Value }) | Sort-Object -Unique) -join ','
$shotFiles = @(Get-ChildItem $data -Filter 'window-shot-*.png' -ErrorAction SilentlyContinue).Count
if ($OwnEvent) {
    $payouts = @($lines | Select-String 'drive_career version=1 event=paid ').Count
    $paid = @($lines | Select-String 'event=paid .* money=(-?\d+)' | ForEach-Object { $_.Matches[0].Groups[1].Value }) | Select-Object -Last 1
    if ($raceResults -ne 2 -or $payouts -ne 1) { $missing = "$(if ($missing) { "$missing; " })exactly two collected results and one payout" }
} elseif (-not ($PagesOnly -or $Season)) {
    if ($raceResults -ne 1 -or $payouts -ne 1) { $missing = 'exactly one collected result and payout' }
}
if (-not $PagesOnly -and $FrontEnd -eq 'host' -and $hostWindows -ne 1) { $missing = 'exactly one host window' }
$shader = $lines | Where-Object { $_ -match '^shader_error ' } | Select-Object -First 1
if ($shader) { $missing = "$(if ($missing) { "$missing; " })$shader" }
$ok = ($code -eq $expected) -and (-not $missing)
$verdict = if ($ok) { 'PASS' } else { 'FAIL' }
$mode = if ($Season) { 'season' } elseif ($OwnEvent) { "own-event-$OwnCase" } elseif ($PagesOnly) { 'pages' } else { 'loop' }
Write-Output "$verdict career-$mode`: entry=$Entry front_end=$FrontEnd exit=$code seconds=$seconds steps=$($steps.Count) missing=$(if ($missing) { $missing } else { 'none' }) windows=$hostWindows race_results=$raceResults payouts=$payouts money_after=$paid reward_pages=$rewards shots=$shotFiles window_sizes=$(if ($sizes) { $sizes } else { 'none' })"
Write-Output "log: $log"
if (-not $ok) { exit 1 }
