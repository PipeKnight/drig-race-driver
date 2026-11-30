# Writes the code-only APK's import manifest (P10, docs/ANDROID.md
# "Importing the game data"): the list of the owner's GRID files the phone
# needs, with their sizes and SHA-256, so the app can check and copy a GRID
# folder the user picks. Only names, sizes and hashes go into the repository,
# never file contents.
#
#   powershell -NoProfile -File tools\make_import_manifest.ps1
#   powershell -NoProfile -File tools\make_import_manifest.ps1 -Check [-KeepStage]
#       writes nothing: exit 1 when the committed manifest differs from the
#       installation's current subset (a stale manifest makes an imported phone
#       fail its first race with os error 2, as F896 did for the bundle).
#       tools\build_android.ps1 -Player runs it with -KeepStage and runs the
#       desktop race check on the kept stage (the files an import copies).
#
# The file set is tools/push_android_data.ps1's (the same subset the bundled
# APK carries), staged into the ignored local/android/import-stage and
# deleted afterwards. Output: android/app/src/main/assets/grid-import/import.txt
#   grid-import 1
#   version <sha256 of the lines below>
#   <size>\t<sha256>\t<path relative to the GRID folder>
param(
    [string]$GameRoot = 'C:\Program Files (x86)\Steam\steamapps\common\Grid',
    [switch]$Check,
    # Leave local/android/import-stage in place (the caller deletes it).
    [switch]$KeepStage
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$stage = Join-Path $root 'local\android\import-stage'
& git -C $root check-ignore -q $stage
if ($LASTEXITCODE -ne 0) { throw "$stage is not ignored by git; refusing to stage game data there" }
if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
& powershell -NoProfile -File (Join-Path $PSScriptRoot 'push_android_data.ps1') -GameRoot $GameRoot -Stage $stage -NoAutopilot | Out-Host
if ($LASTEXITCODE -ne 0) { throw 'staging the game data failed' }
try {
    $grid = Join-Path $stage 'Grid'
    $prefix = $grid.TrimEnd('\').Length + 1
    $files = Get-ChildItem -LiteralPath $grid -Recurse -File -Force |
        ForEach-Object { [pscustomobject]@{ Path = $_.FullName.Substring($prefix).Replace('\', '/'); File = $_ } } |
        Sort-Object -Property Path -CaseSensitive
    $lines = New-Object System.Text.StringBuilder
    $bytes = [long]0
    foreach ($entry in $files) {
        $sha = (Get-FileHash -Algorithm SHA256 -LiteralPath $entry.File.FullName).Hash.ToLower()
        $bytes += $entry.File.Length
        [void]$lines.Append("$($entry.File.Length)`t$sha`t$($entry.Path)`n")
    }
    $sha256 = [Security.Cryptography.SHA256]::Create()
    $version = -join ($sha256.ComputeHash([Text.Encoding]::UTF8.GetBytes($lines.ToString())) | ForEach-Object { $_.ToString('x2') })
    $out = Join-Path $root 'android\app\src\main\assets\grid-import\import.txt'
    $text = "grid-import 1`nversion $version`n" + $lines.ToString()
    if ($Check) {
        $committed = if (Test-Path -LiteralPath $out) { [IO.File]::ReadAllText($out) -replace "`r`n", "`n" } else { '' }
        if ($committed -ne $text) {
            $previous = if ($committed -match 'version ([0-9a-f]+)') { $Matches[1] } else { 'none' }
            Write-Output "import_manifest=stale files=$($files.Count) bytes=$bytes version=$version committed=$previous (run tools\make_import_manifest.ps1 and commit import.txt)"
            $stale = $true
        } else {
            Write-Output "import_manifest=current files=$($files.Count) bytes=$bytes version=$version"
        }
    } else {
        [IO.File]::WriteAllText($out, $text)
        Write-Output "import manifest: $($files.Count) files, $bytes bytes, version $version -> $out"
    }
} finally {
    if (-not $KeepStage) { Remove-Item -LiteralPath $stage -Recurse -Force }
}
if ($stale) { exit 1 }
