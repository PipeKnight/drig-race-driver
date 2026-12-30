# Keeps DRIG's builds and tests off Windows' background power throttling.
#
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools\full_speed.ps1 [-Status]
#
# Windows may throttle processes without a visible window (EcoQoS) and then runs them only on the
# efficiency cores: on 22 December 2026 every compiler and test shared the four E-cores of an
# i7-12700 while the performance cores idled, and the test suite took 5 to 15 times longer. A
# process can opt out (SetProcessInformation, ProcessPowerThrottling, the call grid-app makes for
# itself, F906), but its children do not inherit that. So one watcher per machine looks at the
# process list four times a second and opts out each new process whose program lies in a DRIG
# checkout, C:\cargo-build, .cargo, .rustup or the Android NDK. It changes no Windows setting and
# touches no other program.
#
# Quiet mode (build_lock.ps1 -Quiet on, for playing a game while DRIG works) is the opposite: while
# quiet.json names a time in the future, the watcher puts the same processes into that throttling,
# so they stay on the efficiency cores; when it ends they get their speed back at once. In quiet
# mode they also get the idle priority class (grid-app keeps its own): four busy efficiency cores
# otherwise hold up everything Windows starts there, such as scheduled tasks and console windows
# (30 December 2026: a drive's mount waited over a minute, and came 2 s after the change).
# The playable build in the main checkout (target\release\grid-app.exe, or -Play) is never slowed:
# somebody may be playing it while the builds are quiet.
#
# tools\build_lock.ps1 starts it when a lock is requested and none runs. It ends after
# -IdleMinutes without such a process, or after -MaxHours, never in quiet mode (the next lock request starts a fresh
# copy). GRID_FULL_SPEED=0 keeps the lock script from starting it. docs/TOOLCHAIN.md "Build lock".
param(
    [double]$IdleMinutes = 30,
    [double]$MaxHours = 12,
    # Tests only: another mutex and state file, and these roots instead of DRIG's.
    [string]$Name = 'drig-full-speed',
    [string]$State = 'C:\cargo-build\full-speed\state.txt',
    [string]$Roots = '',
    [string]$Quiet = 'C:\cargo-build\build-lock\quiet.json',
    [string]$Play = '',
    [switch]$Status
)
$ErrorActionPreference = 'Stop'

if ($Status) {
    $m = $null
    $on = [Threading.Mutex]::TryOpenExisting("Global\$Name", [ref]$m)
    if ($m) { $m.Dispose() }
    $line = if (Test-Path -LiteralPath $State) { "$(Get-Content -LiteralPath $State -TotalCount 1)" } else { 'no state file' }
    Write-Output "full_speed: $(if ($on) { 'running' } else { 'not running' }); last state: $line"
    exit 0
}

# Every checkout of this repository (the main one and all worktrees), the build dirs, the tools.
function Get-FullSpeedRoots {
    $list = New-Object System.Collections.Generic.List[string]
    $repo = Split-Path -Parent $PSScriptRoot
    $list.Add($repo)
    $git = Join-Path $repo '.git'
    if (Test-Path -LiteralPath $git -PathType Leaf) {
        $text = "$(Get-Content -LiteralPath $git -TotalCount 1)" -replace '^gitdir:\s*', ''
        if ($text -match '^(.*[\\/]\.git)[\\/]worktrees[\\/]') { $git = $Matches[1] }
    }
    if (Test-Path -LiteralPath $git -PathType Container) {
        $list.Add((Split-Path -Parent $git))
        $trees = Join-Path $git 'worktrees'
        if (Test-Path -LiteralPath $trees) {
            foreach ($d in @(Get-ChildItem -LiteralPath $trees -Directory)) {
                $f = Join-Path $d.FullName 'gitdir'
                if (Test-Path -LiteralPath $f) { $list.Add((Split-Path -Parent "$(Get-Content -LiteralPath $f -TotalCount 1)")) }
            }
        }
    }
    $list.Add('C:\cargo-build')
    $list.Add($(if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }))
    $list.Add($(if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE '.rustup' }))
    $list.Add((Join-Path $env:USERPROFILE 'Tools\android-sdk\ndk'))
    return @($list | Where-Object { $_ -and $_.Length -gt 3 } | ForEach-Object { ($_ -replace '/', '\').TrimEnd('\').ToLowerInvariant() + '\' } | Sort-Object -Unique)
}

$mutex = New-Object Threading.Mutex($false, "Global\$Name")
$mine = $false
try { $mine = $mutex.WaitOne(0) } catch [Threading.AbandonedMutexException] { $mine = $true }
if (-not $mine) { $mutex.Dispose(); exit 0 }
try {
    Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
public static class GridFullSpeed {
    [StructLayout(LayoutKind.Sequential)] struct Throttling { public uint Version, ControlMask, StateMask; }
    [DllImport("kernel32.dll")] static extern bool SetProcessInformation(IntPtr h, int cls, ref Throttling t, int size);
    [DllImport("kernel32.dll")] static extern uint GetPriorityClass(IntPtr h);
    [DllImport("kernel32.dll")] static extern bool SetPriorityClass(IntPtr h, uint cls);
    [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint access, bool inherit, int pid);
    [DllImport("kernel32.dll")] static extern IntPtr GetCurrentProcess();
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern bool QueryFullProcessImageNameW(IntPtr h, uint flags, StringBuilder name, ref int size);
    [DllImport("psapi.dll")] static extern bool EnumProcesses(int[] pids, int bytes, out int used);
    // ProcessPowerThrottling = 4; EXECUTION_SPEED controlled (1) and off (0) or on (1).
    static bool Throttle(IntPtr h, bool on) {
        var t = new Throttling { Version = 1, ControlMask = 1, StateMask = on ? 1u : 0u };
        return SetProcessInformation(h, 4, ref t, 12);
    }
    // Normal (0x20) or below normal (0x4000) becomes idle (0x40) in quiet mode and normal again after
    // it. A child inherits idle from its parent, so every idle process of ours goes back to normal.
    static void Priority(IntPtr h, bool idle) {
        uint cls = GetPriorityClass(h);
        if (idle && (cls == 0x20 || cls == 0x4000)) SetPriorityClass(h, 0x40);
        else if (!idle && cls == 0x40) SetPriorityClass(h, 0x20);
    }
    // The end of quiet mode (UTC) from quiet.json, or a time in the past.
    static DateTime QuietUntil(string file) {
        try {
            if (!File.Exists(file)) return DateTime.MinValue;
            using (var s = new FileStream(file, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete))
            using (var r = new StreamReader(s)) {
                var m = Regex.Match(r.ReadToEnd(), "\"until_utc\":\"([^\"]+)\"");
                DateTime t;
                if (m.Success && DateTime.TryParse(m.Groups[1].Value, CultureInfo.InvariantCulture, DateTimeStyles.AdjustToUniversal, out t)) return t;
            }
        } catch (IOException) { } catch (UnauthorizedAccessException) { }
        return DateTime.MinValue;
    }
    public static void Run(string[] roots, double idleMinutes, double maxHours, string state, string quietFile, string play) {
        Throttle(GetCurrentProcess(), false);
        bool quiet = false;
        var start = DateTime.UtcNow; var lastSeen = start; var nextState = start;
        var known = new Dictionary<int, bool>(); // pid -> it is one of ours
        var pids = new int[16384];
        long done = 0; var nextFull = start;
        while (true) {
            var now = DateTime.UtcNow;
            int used;
            if (!EnumProcesses(pids, pids.Length * 4, out used)) used = 0;
            var live = new Dictionary<int, bool>();
            bool any = false;
            bool q = now < QuietUntil(quietFile);
            // Every 10 s look at all of them again: a pid can be reused between two scans, and
            // grid-app opts itself out at its start.
            bool full = now >= nextFull || q != quiet;
            quiet = q;
            if (full) nextFull = now.AddSeconds(10);
            for (int i = 0; i < used / 4; i++) {
                int id = pids[i];
                bool ours;
                if (id < 8) continue;
                bool seen = known.TryGetValue(id, out ours);
                if (!seen || full) {
                    bool was = ours; ours = false;
                    // SET_INFORMATION | QUERY_LIMITED_INFORMATION; refused for other users' processes.
                    IntPtr h = OpenProcess(0x1200, false, id);
                    if (h != IntPtr.Zero) {
                        var name = new StringBuilder(2048); int size = name.Capacity;
                        if (QueryFullProcessImageNameW(h, 0, name, ref size)) {
                            string path = name.ToString().ToLowerInvariant();
                            foreach (var r in roots) if (path.StartsWith(r, StringComparison.Ordinal)) { ours = true; break; }
                            if (ours && Throttle(h, quiet && path != play) && !was) done++;
                            if (ours && !path.EndsWith("\\grid-app.exe", StringComparison.Ordinal)) Priority(h, quiet);
                        }
                        CloseHandle(h);
                    }
                }
                live[id] = ours;
                any |= ours;
            }
            known = live;
            if (any) lastSeen = now;
            bool end = !quiet && ((now - lastSeen).TotalMinutes >= idleMinutes || (now - start).TotalHours >= maxHours);
            if (now >= nextState || end || full) {
                try { File.WriteAllText(state, string.Format("{0:yyyy-MM-dd HH:mm:ss} {1}, {2} process(es) set since {3:HH:mm:ss}{4}", now.ToLocalTime(), quiet ? "quiet (efficiency cores)" : "full speed", done, start.ToLocalTime(), end ? "; ended" : "")); } catch (IOException) { } catch (UnauthorizedAccessException) { }
                nextState = now.AddSeconds(30);
            }
            if (end) return;
            Thread.Sleep(250);
        }
    }
}
'@
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent $State) | Out-Null
    $use = if ($Roots) { @($Roots -split ';' | Where-Object { $_ } | ForEach-Object { $_.TrimEnd('\').ToLowerInvariant() + '\' }) } else { Get-FullSpeedRoots }
    if (-not $Play) {
        $main = Split-Path -Parent $PSScriptRoot
        $git = Join-Path $main '.git'
        if ((Test-Path -LiteralPath $git -PathType Leaf) -and "$(Get-Content -LiteralPath $git -TotalCount 1)" -match '^gitdir:\s*(.*)[\\/]\.git[\\/]worktrees[\\/]') { $main = $Matches[1] }
        $Play = Join-Path ($main -replace '/', '\') 'target\release\grid-app.exe'
    }
    [GridFullSpeed]::Run([string[]]$use, $IdleMinutes, $MaxHours, $State, $Quiet, $Play.ToLowerInvariant())
} finally { $mutex.ReleaseMutex(); $mutex.Dispose() }
