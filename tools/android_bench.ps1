# Phone GPU bench over USB with no touch (docs/ANDROID_GPU.md section 7): installs the
# profile APK, starts a scripted autopilot race with the Performance test Auto cycle, waits,
# pulls the newest phone log and prints the per-step table (phone_profile_summary.py --table).
# Every -PressSeconds it presses the race's on-screen VIEW and LOOK buttons in turn (owner,
# 2026-11-25: cameras change during the run and the screen stays awake), only while our game
# has the focus, and writes each press to presses.txt for the per-camera table.
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools\android_bench.ps1
#   ... -Apk local\android\apk\X.apk -Seconds 450 -Ticks 30000 -NoInstall -PerfTest auto
#   ... -NoInstall -PerfTest '' -Seconds 200 -PreRotation   (normal frames, Vulkan pre-rotation on)
#   ... -GameArgs '--graphics enhanced --grass-shadows off' -Ini 'graphics.motion_blur=off;video.look=baseline'
#   ... -GpuLogcat   (also keeps our process's and the GPU driver's logcat lines, logcat-gpu.txt; L25)
#
# adb use is limited to: install -r (keeps the app data), push of two small files into the
# app's files folder (bench.ini, bench-args.txt), am start / am force-stop of our package (one extra
# start after a fresh install creates that folder),
# logcat, pidof of our package (-GpuLogcat), dumpsys battery/power/window (temperature, screen, focus), input swipe on the VIEW and
# LOOK touch zones while our package has the focus, pull of the new Download/GRID-Reassembly
# log, rm of its own two files, and read-only cat of the Adreno clock files under
# /sys/class/kgsl/kgsl-3d0 once a second during the run (gpu-clock.txt, docs/ANDROID_GPU.md
# section 10: is the GPU clock low under the vsync-paced load?). At the start, at every camera press
# and at the end it reads the CPU clock limits (cpufreq policy*/scaling_max_freq against
# cpuinfo_max_freq) and Android's thermal status into limits.txt: a phone can hold its fast cores
# far below their maximum while the thermal status stays 0 (row 497). It records only whether our game had the focus, never
# which other app had it. It never uninstalls, never changes phone settings and never deletes
# anything else: the app's data folder holds the owner's GRID copy and settings.ini.
#
# bench-args.txt is read and deleted by the game on its next start (event_menu.rs
# android_args, dev-tools builds only): --settings bench.ini and --drive-ticks N. bench.ini is
# read last, so it wins: the owner's usual race (Donington, Lacetti, 11 AI, Normal), force
# feedback off (no vibration: the phone lies on a table), autopilot and the Auto cycle. A run
# starts only at or below -MaxTempC (battery) and records the temperature before and after; it
# stops above -AbortTempC, and a run whose presses found the game without focus is not counted.
# A run whose game quit by itself, reported a rendering error or never raced fails (row 505).
param(
    [string]$Apk = '',
    [string]$Adb = 'C:\Users\debros\Tools\android-sdk\platform-tools\adb.exe',
    [string]$Package = 'org.reassembly.grid',
    # The Auto cycle is 16 steps of 20 s from the first race tick (5 min 20 s), plus loading.
    [int]$Seconds = 450,
    # Fixed ticks of about 1/60 s; the game caps --drive-ticks at 72000.
    [int]$Ticks = 30000,
    # Developer switches for the phone, NAME=VALUE (GRID_ only), e.g. -SetEnv GRID_PERF_TIMING=1:
    # written to bench-args.txt as 'env' lines, which the dev build sets before the app starts.
    [string[]]$SetEnv = @(),
    [string]$PerfTest = 'auto',  # words for [diagnostics] perf_test; 'none' or '' writes none
    [int]$Laps = 10,
    [int]$Opponents = 11,
    # Fixed render rows for the whole run, so every step and A/B side renders the same pixels (the phone's
    # dynamic rows move between 480 and 720 with the frame time and blur the comparison). '' keeps the
    # phone's own setting (auto). The 720-row step still sets 720 itself.
    [string]$RenderHeight = '480',
    # [video] shadows for the run: off, low, medium, high or ultra (shadow_layout.rs); '' keeps the
    # phone's own setting (mobile default low). 'off' starts the sun without a shadow map, so the
    # main pass makes no shadow lookups: a runtime perf word cannot do that (toggling
    # shadow_maps_enabled panics in Bevy 0.19.1, perf_test.rs).
    [string]$Shadows = '',
    [double]$MaxTempC = 40,
    # The run stops (force-stop, VERDICT fail, exit 4) when the battery passes this during a run.
    [double]$AbortTempC = 45,
    # Camera presses: every -PressSeconds from the start, VIEW (Change View) and LOOK (Look Back,
    # held -LookSeconds) in turn, on the touch zones of touch_controls.rs for a -Screen landscape
    # panel. 0 sends none.
    [int]$PressSeconds = 30,
    [int]$LookSeconds = 5,
    [string]$Screen = '2308x1080',
    [int]$CoolMinutes = 15,
    [switch]$NoInstall,
    # [diagnostics] pre_rotation = on: Vulkan swapchain pre-rotation (third_party/wgpu-hal, F927).
    [switch]$PreRotation,
    # [diagnostics] sustained_performance = on: Window.setSustainedPerformanceMode and the
    # GameManager game state at start-up (thermal soaks); the log line says if the phone supports it.
    [switch]$Sustained,
    # Streams the whole logcat during the run and keeps only the lines of our game's process and
    # those whose tag or text names the GPU driver (kgsl, Adreno, vulkan, gpu) in logcat-gpu.txt;
    # the unfiltered stream is deleted. For driver faults such as F997's present stalls (L25).
    [switch]$GpuLogcat,
    # [video] refresh_hz: the frame cap and display-rate hint (60, 90, 120 or system; F927 pacing A/B).
    [string]$RefreshHz = '',
    # Free text for run.txt, such as the phone's case (owner, 2026-11-25: runs before 18:50 were in the case).
    [string]$Note = '',
    # More command-line words for the game, separated by spaces, such as '--graphics enhanced'.
    [string]$GameArgs = '',
    # More bench.ini values, 'section.key=value' separated by ';'. They come last, so they win.
    [string]$Ini = '',
    [string]$Out = ''
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$files = "/sdcard/Android/data/$Package/files"
$logs = '/sdcard/Download/GRID-Reassembly'
if ($Ticks -gt 72000) { throw "-Ticks $Ticks is above the game's cap of 72000" }

function Invoke-Adb([string[]]$a) {
    # Windows PowerShell 5.1 turns adb's stderr progress lines into errors under 'Stop'.
    $ErrorActionPreference = 'Continue'
    $text = & $Adb @a 2>&1 | Out-String
    if ($LASTEXITCODE -ne 0) { throw "adb $($a -join ' ') failed: $text" }
    $text
}

# One line a second from the phone's own shell for -Seconds: the Adreno clock (Hz), busy %, the
# thermal power level (0 = no thermal cap), devfreq's current frequency and the GPU temperature.
# A file the phone does not let the shell read prints empty; the run does not depend on it.
$gpuScript = 'g=/sys/class/kgsl/kgsl-3d0; e=$(( $(date +%s) + SECONDS )); echo governor=$(cat $g/devfreq/governor 2>/dev/null) max_mhz=$(cat $g/max_clock_mhz 2>/dev/null); while [ $(date +%s) -lt $e ]; do echo t=$(date +%s) clk=$(cat $g/gpuclk 2>/dev/null) busy=$(cat $g/gpu_busy_percentage 2>/dev/null | tr -d '' %'') pwr=$(cat $g/thermal_pwrlevel 2>/dev/null) freq=$(cat $g/devfreq/cur_freq 2>/dev/null) temp=$(cat $g/temp 2>/dev/null); sleep 1; done'

# The sampler's verdict line: clock median/p10/p90 in MHz, busy mean, the highest thermal level.
function Get-GpuClockSummary([string]$path) {
    if (-not (Test-Path $path)) { return 'gpu_clock: no samples (sampler did not run)' }
    $lines = @(Get-Content $path)
    $head = ($lines | Where-Object { $_ -match '^governor=' } | Select-Object -First 1)
    $clk = @(); $busy = @(); $pwr = @()
    foreach ($l in $lines) {
        if ($l -match 'clk=(\d+)') { $v = [double]$Matches[1]; if ($v -gt 1e5) { $v /= 1e6 }; $clk += $v }
        if ($l -match 'busy=(\d+)') { $busy += [double]$Matches[1] }
        if ($l -match 'pwr=(\d+)') { $pwr += [int]$Matches[1] }
    }
    $probe = $lines | Where-Object { $_ -match '^probe: ' } | Select-Object -First 1
    if ($probe) { return "gpu_clock: not sampled, $probe" }
    if ($clk.Count -eq 0) { return "gpu_clock: unreadable ($(@($lines).Count) lines; $head) $path" }
    $s = $clk | Sort-Object
    $q = { param($f) $s[[math]::Min($s.Count - 1, [int][math]::Floor($f * $s.Count))] }
    $busyMean = if ($busy.Count) { '{0:F0}' -f (($busy | Measure-Object -Average).Average) } else { '-' }
    $pwrMax = if ($pwr.Count) { ($pwr | Measure-Object -Maximum).Maximum } else { '-' }
    'gpu_clock: samples={0} mhz_p10={1:F0} mhz_median={2:F0} mhz_p90={3:F0} busy_mean={4} thermal_pwrlevel_max={5} {6} ({7})' -f `
        $clk.Count, (& $q 0.1), (& $q 0.5), (& $q 0.9), $busyMean, $pwrMax, $head, $path
}

# 'policy3=2592000/2803200 ... thermal=0': each readable CPU cluster's current and hardware maximum in kHz.
# No double quotes in it: Windows PowerShell 5.1 strips them on the way to adb.
$limitScript = 'for p in /sys/devices/system/cpu/cpufreq/policy*; do echo ${p##*/}=$(cat $p/scaling_max_freq 2>/dev/null)/$(cat $p/cpuinfo_max_freq 2>/dev/null); done; dumpsys thermalservice 2>/dev/null | grep -m1 Thermal.Status'
function Add-Limits([string]$at) {
    # A failed sample is a gap in limits.txt, never the end of the run.
    try {
        $ErrorActionPreference = 'Continue'
        $text = (& $Adb shell $limitScript 2>$null | Out-String) -replace 'Thermal Status:\s*', 'thermal=' -replace '\s+', ' '
        Add-Content -Path $limits -Value "$at $($text.Trim()) battery_c=$(Get-TempC)"
    } catch { Add-Content -Path $limits -Value "$at no sample: $_" }
}

# The verdict line: each cluster's lowest limit of the run as MHz and share of its maximum, highest thermal status.
function Get-LimitSummary([string]$path) {
    $low = [ordered]@{}; $high = @{}; $thermal = -1
    foreach ($l in @(Get-Content $path -ErrorAction SilentlyContinue)) {
        foreach ($m in [regex]::Matches($l, '(policy\d+)=(\d+)/(\d+)')) {
            $k = $m.Groups[1].Value; $v = [double]$m.Groups[2].Value; $max = [double]$m.Groups[3].Value
            if (-not $low.Contains($k) -or $v -lt $low[$k][0]) { $low[$k] = @($v, $max) }
            if (-not $high.ContainsKey($k) -or $v -gt $high[$k]) { $high[$k] = $v }
        }
        if ($l -match 'thermal=(\d+)') { $thermal = [math]::Max($thermal, [int]$Matches[1]) }
    }
    if ($low.Count -eq 0) { return "cpu_limits: unreadable, thermal_max=$thermal ($path)" }
    $parts = $low.GetEnumerator() | ForEach-Object { '{0}={1:F0}/{2:F0}MHz({3:P0})' -f $_.Key, ($_.Value[0] / 1000), ($_.Value[1] / 1000), ($_.Value[0] / $_.Value[1]) }
    $moved = @($low.Keys | Where-Object { $high[$_] -ne $low[$_][0] })
    $note = if ($moved.Count) { "changed=$($moved -join ',') (do not compare this run)" } else { 'changed=no' }
    "cpu_limits: lowest $($parts -join ' ') $note thermal_max=$thermal ($path)"
}

# Why a log does not count, or '' (row 505): the game quit, a rendering error, or no race.
function Get-RunFault([string]$log, [bool]$alive, [int]$ticks) {
    $error1 = Select-String -Path $log -Pattern 'Caught rendering error|panicked at|shader_error ' -Context 0, 5 | Select-Object -First 1
    $detail = if ($error1) { ((@($error1.Line) + $error1.Context.PostContext | ForEach-Object { ($_ -replace "$([char]27)\[[0-9;]*m", '' -replace '^\[[^\]]*\]\s*', '').Trim() }) -join ' | ') } else { '' }
    if ($detail.Length -gt 500) { $detail = $detail.Substring(0, 500) }
    $quit = Select-String -Path $log -Pattern 'Quitting the application|front end ended with exit code [1-9]' | Select-Object -First 1
    if ($quit) { return "the game quit by itself: $detail" }
    $last = Select-String -Path $log -Pattern 'drive_input version=1 .*\btick=(\d+)' | Select-Object -Last 1
    if (-not $last) { return "no race tick in the log $detail" }
    $tick = [int]$last.Matches[0].Groups[1].Value
    if (-not $alive -and $tick -lt $ticks - 60) { return "the game was gone before the end (last race tick $tick) $detail" }
    if ($error1) { return "rendering error or panic: $detail" }
    ''
}

function Get-TempC {
    $line = (& $Adb shell dumpsys battery) -match 'temperature:' | Select-Object -First 1
    if ($line -match '(\d+)') { [double]$Matches[1] / 10 } else { -1 }
}

# 1. A phone must be connected and authorised.
$devices = (& $Adb devices) -split "`n" | Where-Object { $_ -match "`tdevice\s*$" }
if (@($devices).Count -ne 1) {
    Write-Output "VERDICT fail: need exactly one authorised phone (adb devices shows $(@($devices).Count)); enable USB debugging and accept this PC's prompt"
    exit 2
}
$installed = (Invoke-Adb @('shell', 'pm', 'list', 'packages', $Package)) -match "package:$Package\b"
# An unexpected error still stops the game and takes the bench's own two files off the phone.
trap {
    $ErrorActionPreference = 'Continue'
    & $Adb shell am force-stop $Package 2>$null | Out-Null
    & $Adb shell rm -f "$files/bench-args.txt" "$files/bench.ini" 2>$null | Out-Null
    Write-Output "VERDICT fail: bench error: $_"; exit 2
}
# A locked or dark phone stops the game at once (onStop) and the run records nothing. The game
# keeps the screen on while it runs, but adb may not wake or unlock the phone: the owner does.
$awake = (Invoke-Adb @('shell', 'dumpsys', 'power')) -match 'mWakefulness=Awake'
$locked = (Invoke-Adb @('shell', 'dumpsys', 'window')) -match 'isKeyguardShowing=true'
if (-not $awake -or $locked) {
    Write-Output "VERDICT fail: the phone screen is off or locked (awake=$([bool]$awake), keyguard=$([bool]$locked)); unlock it and leave the screen on"
    exit 2
}

# 2. Install (keeps the data folder) or reuse the installed build.
if (-not $NoInstall) {
    if (-not $Apk) {
        $Apk = Get-ChildItem (Join-Path $root 'local\android\apk\*profile*.apk') -ErrorAction SilentlyContinue |
            Sort-Object LastWriteTime -Descending | Select-Object -First 1 -ExpandProperty FullName
    }
    if (-not $Apk -or -not (Test-Path $Apk)) { Write-Output 'VERDICT fail: no profile APK (build_android.ps1 -Profile)'; exit 2 }
    Write-Output "install $Apk"
    Invoke-Adb @('install', '-r', $Apk) | Out-Null
} elseif (-not $installed) {
    Write-Output "VERDICT fail: $Package is not installed and -NoInstall was given"; exit 2
}
# After a fresh install the app's files folder does not exist yet, and adb may not create
# folders under Android/data (Android 11+: "secure_mkdirs failed"). One start of the app makes
# it; the stop is harmless (an interrupted first-start copy leaves no marker and runs again).
if (-not ((Invoke-Adb @('shell', "test -d $files && echo yes || true")).Trim() -eq 'yes')) {
    Invoke-Adb @('shell', 'am', 'start', '-n', "$Package/.LauncherActivity") | Out-Null
    $made = [Diagnostics.Stopwatch]::StartNew()
    do { Start-Sleep -Seconds 2 } until (((Invoke-Adb @('shell', "test -d $files && echo yes || true")).Trim() -eq 'yes') -or $made.Elapsed.TotalSeconds -gt 60)
    Invoke-Adb @('shell', 'am', 'force-stop', $Package) | Out-Null
    if (-not ((Invoke-Adb @('shell', "test -d $files && echo yes || true")).Trim() -eq 'yes')) {
        Write-Output "VERDICT fail: $files did not appear within 60 s of the first start"; exit 2
    }
    Write-Output "created $files by one start of the app"
}

# 3. Bench files into the app's own folder.
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
if (-not $Out) { $Out = Join-Path $root "local\android-bench\$stamp" }
New-Item -ItemType Directory -Force $Out | Out-Null
$limits = Join-Path $Out 'limits.txt'
Set-Content -Path $limits -Value '# when, cpufreq limit/maximum in kHz per cluster, Android thermal status, battery temperature'
$iniFile = Join-Path $Out 'bench.ini'
$argsFile = Join-Path $Out 'bench-args.txt'
$benchIni = @(
    '# tools/android_bench.ps1: the owner''s Donington race, unattended.',
    '[drive]', 'enabled = on', "laps = $Laps", "opponents = $Opponents", 'grid_position = 4',
    'ai_characteristics = ai-driver-characteristics.tsv',
    '[ai]', 'difficulty = 0.606', 'catchup = on', 'choreographer = on', 'mistakes = on',
    '[input]', 'force_feedback = off',
    '[diagnostics]', 'autopilot = on'
)
if ($PerfTest -and $PerfTest -ne 'none') { $benchIni += "perf_test = $PerfTest" }  # 'none': the build's own default profile
if ($PreRotation) { $benchIni += 'pre_rotation = on' }
if ($Sustained) { $benchIni += 'sustained_performance = on' }
$video = @()
if ($RenderHeight) { $video += @("render_height = $RenderHeight", 'render_height_version = 2') }
if ($RefreshHz) { $video += @("refresh_hz = $RefreshHz", 'refresh_hz_version = 1') }
if ($Shadows) { $video += "shadows = $Shadows" }
if ($video) { $benchIni += @('[video]') + $video }
foreach ($entry in ($Ini -split ';' | Where-Object { $_.Trim() })) {
    if ($entry -notmatch '^\s*(\w+)\.(\w+)\s*=\s*(.*?)\s*$') { Write-Output "VERDICT fail: -Ini '$entry' is not section.key=value"; exit 2 }
    $benchIni += @("[$($Matches[1])]", "$($Matches[2]) = $($Matches[3])")
}
[IO.File]::WriteAllText($iniFile, ($benchIni -join "`n") + "`n")
$envLines = ($SetEnv | Where-Object { $_ } | ForEach-Object { "env $_`n" }) -join ''  # developer switches, e.g. GRID_PERF_TIMING=1
$words = ($GameArgs -split '\s+' | Where-Object { $_ } | ForEach-Object { "$_`n" }) -join ''
[IO.File]::WriteAllText($argsFile, "--settings`n$files/bench.ini`n--drive-ticks`n$Ticks`n$words$envLines")
Invoke-Adb @('push', $iniFile, "$files/bench.ini") | Out-Null
Invoke-Adb @('push', $argsFile, "$files/bench-args.txt") | Out-Null

# 4. Cool down, note the newest log, start, wait, stop.
$temp = Get-TempC
$cool = [Diagnostics.Stopwatch]::StartNew()
while ($temp -gt $MaxTempC -and $cool.Elapsed.TotalMinutes -lt $CoolMinutes) {
    Start-Sleep -Seconds 60
    $temp = Get-TempC
}
if ($temp -gt $MaxTempC) {
    Invoke-Adb @('shell', 'rm', '-f', "$files/bench.ini", "$files/bench-args.txt") | Out-Null
    Write-Output "VERDICT fail: battery $temp C above $MaxTempC C after $CoolMinutes min"; exit 3
}
$tempStart = $temp
$before = (Invoke-Adb @('shell', "ls -t $logs 2>/dev/null | head -1")).Trim()
Invoke-Adb @('shell', 'am', 'force-stop', $Package) | Out-Null
Add-Limits 'start'
Invoke-Adb @('logcat', '-c') | Out-Null
Invoke-Adb @('shell', 'am', 'start', '-n', "$Package/.LauncherActivity") | Out-Null
Write-Output "started at $(Get-Date -Format HH:mm:ss), battery $tempStart C; waiting $Seconds s"
$rawLogcat = Join-Path (Resolve-Path $Out).Path 'logcat-raw.tmp'
$logcatJob = $null
if ($GpuLogcat) {
    $logcatJob = Start-Job -ScriptBlock {
        param($adb, $file)
        & $adb logcat -v threadtime 2>$null | Set-Content -Path $file -Encoding utf8
    } -ArgumentList $Adb, $rawLogcat
}
$gamePids = @{}
# Start-Job runs in the user's Documents folder, so the job needs an absolute path.
$gpuFile = Join-Path (Resolve-Path $Out).Path 'gpu-clock.txt'
# One probe first: where the shell may not read the clock (MIUI, F948), the loop is not started,
# so its once-a-second shell work cannot touch the measurement.
$gpuProbe = (& $Adb shell 'cat /sys/class/kgsl/kgsl-3d0/gpuclk 2>&1' 2>$null | Out-String).Trim()
$gpuJob = $null
if ($gpuProbe -match '^\d+$') {
    $gpuJob = Start-Job -ScriptBlock {
        param($adb, $script, $file)
        & $adb shell $script 2>$null | Set-Content -Path $file -Encoding ascii
    } -ArgumentList $Adb, ($gpuScript -replace 'SECONDS', [string]$Seconds), $gpuFile
} else {
    Set-Content -Path $gpuFile -Encoding ascii -Value "probe: $gpuProbe"
}
$clock = [Diagnostics.Stopwatch]::StartNew()
$presses = Join-Path $Out 'presses.txt'
Set-Content -Path $presses -Value '# seconds since am start, action, result (touch_controls.rs zones; game log time ~= these seconds)'
if ($PressSeconds -gt 0) {
    $w, $h = $Screen -split 'x' | ForEach-Object { [int]$_ }
    # Zone centres: VIEW (0.44, 0.93), LOOK (0.56, 0.93) of the window. A tap ends inside one frame
    # and Bevy would miss it, so VIEW is held 150 ms and LOOK -LookSeconds.
    $zones = @{ view = @([int]($w * 0.44), [int]($h * 0.93), 150); look = @([int]($w * 0.56), [int]($h * 0.93), ($LookSeconds * 1000)) }
    $n = 0
    while ($true) {
        $next = ($n + 1) * $PressSeconds
        if ($next -ge $Seconds - 2) { break }
        $wait = $next - $clock.Elapsed.TotalSeconds
        if ($wait -gt 0) { Start-Sleep -Milliseconds ([int]($wait * 1000)) }
        $action = if ($n % 2 -eq 0) { 'view' } else { 'look' }
        $n++
        $at = '{0:F1}' -f $clock.Elapsed.TotalSeconds
        $now = Get-TempC
        if ($now -gt $AbortTempC) {
            Invoke-Adb @('shell', 'am', 'force-stop', $Package) | Out-Null
            Invoke-Adb @('shell', 'rm', '-f', "$files/bench.ini", "$files/bench-args.txt") | Out-Null
            Add-Content -Path $presses -Value "$at abort battery_c=$now"
            Write-Output "VERDICT fail: battery $now C above $AbortTempC C at $at s; run stopped, not counted"; exit 4
        }
        Add-Limits $at
        if ($GpuLogcat) { (Invoke-Adb @('shell', "pidof $Package || true")).Trim() -split '\s+' | Where-Object { $_ -match '^\d+$' } | ForEach-Object { $gamePids[$_] = $true } }
        $focus = (Invoke-Adb @('shell', 'dumpsys', 'window')) -split "`n" | Where-Object { $_ -match 'mCurrentFocus=' } | Select-Object -First 1
        if ($focus -notmatch [regex]::Escape($Package)) {
            Add-Content -Path $presses -Value "$at $action skipped_not_focused"
            continue
        }
        $z = $zones[$action]
        Invoke-Adb @('shell', 'input', 'swipe', $z[0], $z[1], $z[0], $z[1], $z[2]) | Out-Null
        Add-Content -Path $presses -Value "$at $action sent hold_ms=$($z[2])"
    }
}
$rest = $Seconds - $clock.Elapsed.TotalSeconds
if ($rest -gt 0) { Start-Sleep -Milliseconds ([int]($rest * 1000)) }
$alive = [bool](Invoke-Adb @('shell', "pidof $Package || true")).Trim()
Add-Limits 'end'
Invoke-Adb @('shell', 'am', 'force-stop', $Package) | Out-Null
$tempEnd = Get-TempC
if ($gpuJob) {
    Wait-Job $gpuJob -Timeout 20 | Out-Null
    Stop-Job $gpuJob -ErrorAction SilentlyContinue; Remove-Job $gpuJob -Force -ErrorAction SilentlyContinue
}
& $Adb logcat -d -s 'grid:*' 'AndroidRuntime:E' > (Join-Path $Out 'logcat.txt') 2>$null
if ($logcatJob) {
    Stop-Job $logcatJob -ErrorAction SilentlyContinue; Remove-Job $logcatJob -Force -ErrorAction SilentlyContinue
    # threadtime: date time PID TID level tag: message. Keep our process and GPU driver lines only.
    $gpuLog = Join-Path $Out 'logcat-gpu.txt'
    $kept = @(Get-Content -LiteralPath $rawLogcat -ErrorAction SilentlyContinue | Where-Object {
        $f = $_ -split '\s+', 4
        ($f.Count -ge 3 -and $gamePids.ContainsKey($f[2])) -or $_ -match '(?i)kgsl|adreno|vulkan|\bgpu'
    })
    Set-Content -LiteralPath $gpuLog -Value (@("# pids=$($gamePids.Keys -join ',') (android_bench.ps1 -GpuLogcat)") + $kept) -Encoding utf8
    Remove-Item -LiteralPath $rawLogcat -Force -ErrorAction SilentlyContinue
    Write-Output "gpu logcat: $($kept.Count) lines, $(@($kept | Where-Object { $_ -match '(?i)kgsl|adreno|vulkan|\bgpu' }).Count) GPU-named ($gpuLog)"
}
Invoke-Adb @('shell', 'rm', '-f', "$files/bench.ini", "$files/bench-args.txt") | Out-Null

# 5. Pull the log written by this run.
$after = (Invoke-Adb @('shell', "ls -t $logs 2>/dev/null | head -1")).Trim()
if (-not $after -or $after -eq $before) {
    Write-Output "VERDICT fail: no new log in $logs (logcat: $Out\logcat.txt)"; exit 1
}
$log = Join-Path $Out $after
Invoke-Adb @('pull', "$logs/$after", $log) | Out-Null
Set-Content -Path (Join-Path $Out 'run.txt') -Value @(
    "apk=$Apk", "seconds=$Seconds", "ticks=$Ticks", "perf_test=$PerfTest", "pre_rotation=$PreRotation", "sustained=$Sustained", "render_height=$RenderHeight", "shadows=$Shadows", "refresh_hz=$RefreshHz", "set_env=$($SetEnv -join ' ')", "game_args=$GameArgs", "ini=$Ini",
    "temp_start_c=$tempStart", "temp_end_c=$tempEnd", "note=$Note", "log=$after")
$seen = Select-String -Path $log -Pattern 'android_bench args|drive_autopilot enabled|drive_force_feedback|drive_opponents|render_pre_rotation|android_sustained_performance|android_frame_cap|android_frame_rate|android_display_hz|android_display_mode |mobile_preset|graphics_preset|adpf version=1 event=open|event=step step=1 ' |
    Select-Object -First 16 | ForEach-Object { $_.Line }
$seen | ForEach-Object { Write-Output "  $_" }
Write-Output "battery: start $tempStart C, end $tempEnd C"
Write-Output (Get-GpuClockSummary $gpuFile)
Write-Output (Get-LimitSummary $limits)
$pressLines = @(Get-Content $presses | Where-Object { $_ -notmatch '^#' })
Write-Output "camera presses: $(@($pressLines | Where-Object { $_ -match ' sent' }).Count) sent, $(@($pressLines | Where-Object { $_ -match 'skipped' }).Count) skipped ($presses)"
& py -I (Join-Path $PSScriptRoot 'phone_profile_summary.py') --table $log --presses $presses
if (-not ($seen -match 'android_bench args')) { Write-Output "VERDICT fail: the game did not read bench-args.txt ($log)"; exit 1 }
if (-not ($seen -match 'drive_force_feedback off')) { Write-Output "VERDICT fail: force feedback was not off ($log)"; exit 1 }
if ($RefreshHz -match '^\d+$' -and -not ($seen -match "android_frame_cap hz=Some\($RefreshHz(\.0)?\)")) { Write-Output "VERDICT fail: the frame cap is not $RefreshHz Hz ($log)"; exit 1 }
if ($PreRotation -and -not ($seen -match 'render_pre_rotation on')) { Write-Output "VERDICT fail: pre-rotation was not switched on ($log)"; exit 1 }
if ($Sustained -and -not ($seen -match 'android_sustained_performance on supported=')) { Write-Output "VERDICT fail: sustained performance was not requested ($log)"; exit 1 }
$skipped = @($pressLines | Where-Object { $_ -match 'skipped' }).Count
$fault = Get-RunFault $log $alive $Ticks
if ($fault) { Write-Output "VERDICT fail: $fault ($log)"; exit 6 }
if ($skipped -gt 1) { Write-Output "VERDICT fail: $skipped presses found the game without focus (phone taken or locked?); not counted ($presses)"; exit 5 }
Write-Output "VERDICT pass: battery $tempStart -> $tempEnd C, log $log"
