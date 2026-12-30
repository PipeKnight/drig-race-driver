# Finds rustc and Clippy warnings from this project's own crates in a cargo log (prepush.ps1).
#
#   . tools\crate_warnings.ps1; Get-CrateWarnings LOG
#
# A gate runs no Clippy on this PC (F1462), but its builds already print warnings, and an unused
# field still turned main's CI red (F1980). Only warnings that point into crates/ count: patched
# crates in third_party/ keep their authors' warnings. Cargo prints a crate's warnings again when
# it was compiled earlier, so the log of any build step that ran is complete.

# One string per warning, "crates\grid-app\src\x.rs:194:5: field `y` is never read"; nothing if none.
function Get-CrateWarnings([string]$Log) {
    if (-not (Test-Path -LiteralPath $Log)) { return }
    $text = $null; $seen = @{}
    foreach ($line in [IO.File]::ReadAllLines((Convert-Path -LiteralPath $Log))) {
        $line = $line -replace "$([char]27)\[[0-9;]*m", ''
        if ($line -match '^warning(\[[^\]]+\])?: (.+)$') { $text = $Matches[2].Trim(); continue }
        if (-not $text) { continue }
        # The first arrow under a warning is its place; later ones point at related code.
        if ($line -match '^\s*--> (.+:\d+:\d+)\s*$') {
            $place = $Matches[1]
            if ($place -match '^(\.[\\/])?crates[\\/]' -and -not $seen["$place $text"]) { $seen["$place $text"] = $true; "${place}: $text" }
            $text = $null
        } elseif (-not $line.Trim() -or $line -match '^error') { $text = $null }
    }
}
