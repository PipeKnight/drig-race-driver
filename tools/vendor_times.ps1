<#
.SYNOPSIS
Shared functions: which third_party crates match the build-dir seed, and fixed file times for them.

.DESCRIPTION
Dot-sourced by tools/build_seed.ps1 and tools/seed_build_dir.ps1; it does
nothing on its own. Cargo judges path crates, our patched copies in third_party,
by file times: a source newer than the artifact is stale, and a build script
without rerun-if lines is stale unless the crate's newest file has exactly the
recorded time and name. A new checkout gives every file the current time, so
these crates, and with them wgpu and all of Bevy's render crates, were rebuilt
in every new worktree although their content was the seed's.

Get-VendorCrates compares each crate's git tree with the seed's revision.
Set-VendorTimes gives a crate's files one fixed time. Use it only for a crate
whose content is the build dir's: with old times cargo cannot see a difference.
#>

function Get-VendorCrates([string]$Checkout, [string]$Revision) {
    # One object per third_party crate: Name, Path, Same (committed content equals
    # $Revision's and nothing is modified, untracked or ignored in it).
    $trees = @{}
    if ($Revision) {
        foreach ($line in @(& git -C $Checkout ls-tree $Revision third_party/)) {
            if ($line -match '^\d+ tree ([0-9a-f]+)\tthird_party/(.+)$') { $trees[$Matches[2]] = $Matches[1] }
        }
    }
    foreach ($line in @(& git -C $Checkout ls-tree HEAD third_party/)) {
        if ($line -notmatch '^\d+ tree ([0-9a-f]+)\tthird_party/(.+)$') { continue }
        $tree, $name = $Matches[1], $Matches[2]
        $same = $trees[$name] -eq $tree
        if ($same) { $same = @(& git -C $Checkout status --porcelain --ignored -- "third_party/$name").Count -eq 0 }
        [pscustomobject]@{ Name = $name; Path = (Join-Path $Checkout "third_party\$name"); Same = $same }
    }
}

function Set-VendorTimes([string]$CratePath) {
    # Cargo.toml is one second newer, so the newest file never depends on listing order.
    $time = [DateTime]::new(2020, 1, 1, 0, 0, 0, [DateTimeKind]::Utc)
    foreach ($file in [IO.Directory]::GetFiles($CratePath, '*', 'AllDirectories')) { [IO.File]::SetLastWriteTimeUtc($file, $time) }
    [IO.File]::SetLastWriteTimeUtc((Join-Path $CratePath 'Cargo.toml'), $time.AddSeconds(1))
}
