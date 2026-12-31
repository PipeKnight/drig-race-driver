# Builds the Android debug APK of the prototype (P9, docs/ANDROID.md).
#
#   powershell -NoProfile -File tools\build_android.ps1              # code only
#   powershell -NoProfile -File tools\build_android.ps1 -BundleData  # PRIVATE: with game data
#   powershell -NoProfile -File tools\build_android.ps1 -Player      # public, unsigned
#
# -Player is the public code-only APK (docs/ANDROID.md "Public APK"): the
# player feature set (--no-default-features, no dev-tools), Gradle
# assembleRelease with the workspace version, and no game file. It refuses
# -BundleData and -Profile, refuses any asset beside the two import files,
# checks that the committed import manifest matches the installation
# (make_import_manifest.ps1 -Check), runs Donington and Washington on the
# files an import copies (the desktop race check below), and runs
# tools/check_public_apk.py on the result. Output:
# local/android/apk/grid-<rev>-player-unsigned.apk; tools/package_android.ps1
# signs it with the owner's release key.
#
# 1. cargo ndk builds libgrid_android.so (release profile, arm64-v8a, API 31)
#    into android/app/build/rust-jniLibs;
# 2. the pinned Gradle runs assembleDebug in android/;
# 3. the APK is copied to local/android/apk/ with a manifest of the source
#    revision, tool versions and SHA-256 hashes.
# The default APK holds only our code; the data is pushed separately
# (tools/push_android_data.ps1).
#
# -BundleData packs the subset push_android_data.ps1 selects from the owner's
# own installation into the APK, with a settings.ini that leaves the controls
# to the code's default profile (no forced autopilot; P11 tilt/touch) (assets/grid-data, with bundle.txt listing the
# files and a version hash). LauncherActivity copies it to the app's data
# folder on the first start. That APK contains proprietary game files: it is
# for the owner's own phone only, is named grid-<rev>-bundled-PRIVATE-debug.apk
# and stays in the ignored local/android/apk/; the staged assets stay in the
# ignored local/android/bundle/. Never commit or share either.
# After the copy, APKs of other revisions in local/android/apk/ are deleted
# (owner, 2026-11-02: old APKs go when new ones are built); their .json
# manifests stay.
#
# Tool locations are the pinned installs of docs/TOOLCHAIN.md "Android
# toolchain"; each can be overridden by the matching environment variable.
param(
    [string]$Tools = 'C:\Users\debros\Tools',
    [switch]$BundleData,
    # -Player: the public code-only release APK (unsigned; see above).
    [switch]$Player,
    # -Profile: grid-app feature `profile` (on-device per-system tables in the
    # log, docs/PERFORMANCE.md "Phone bisection"); the APK name ends in -profile.
    [switch]$Profile,
    # -NoSeed: do not add the seed's Android artifacts to the build dir first
    # (tools/seed_build_dir.ps1 -Android; tools/build_seed.ps1 uses this).
    [switch]$NoSeed,
    # -Clippy: only `cargo ndk ... clippy --release --lib -p grid-app -- -D warnings`,
    # in this script's environment. Run the Android Clippy this way: jni-sys's
    # build script reruns when JAVA_HOME changes, and that rerun makes every
    # Android crate built before it stale (docs/TOOLCHAIN.md "Build speed").
    [switch]$Clippy,
    # -Priority: queue the build lock ahead of every ordinary waiter (Enter-BuildLock
    # -Priority), for a phone run while the device is connected for a limited time.
    [switch]$Priority,
    # -VersionCode: for a developer APK that must install over a newer one (the default is 1).
    [int]$VersionCode = 0,
    # -Event: the bundled event profile (push_android_data.ps1 -Event); a
    # non-default event adds -<event> to the APK name.
    [ValidateSet('donington', 'drift-nurburgring', 'washington')]
    [string]$Event = 'donington',
    # The private AI characteristics table copied into a drift bundle.
    [string]$Characteristics = (Join-Path $PSScriptRoot '..' | Join-Path -ChildPath 'local' | Join-Path -ChildPath 'ai-driver-characteristics.tsv'),
    [string]$GameRoot = 'C:\Program Files (x86)\Steam\steamapps\common\Grid'
)
$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
. (Join-Path $PSScriptRoot 'build_lock.ps1')
$lock = $null
if ($Player -and ($BundleData -or $Profile)) { throw '-Player is the public code-only APK: it cannot be combined with -BundleData or -Profile' }

function Pick([string]$name, [string]$default) {
    $value = [Environment]::GetEnvironmentVariable($name, 'Process')
    if ($value) { return $value }
    return $default
}
$sdk = Pick 'ANDROID_HOME' (Join-Path $Tools 'android-sdk')
$ndk = Pick 'ANDROID_NDK_HOME' (Join-Path $sdk 'ndk\30.0.16248370')
$jdk = Pick 'JAVA_HOME' (Join-Path $Tools 'jdk\jdk-21.0.12.1+1')
$gradle = Pick 'GRID_GRADLE' (Join-Path $Tools 'gradle\gradle-9.8.1\bin\gradle.bat')
$cargoNdkBin = Join-Path $Tools 'cargo-ndk-4.1.2\bin'
foreach ($path in @($sdk, $ndk, $jdk, $gradle, $cargoNdkBin)) {
    if (!(Test-Path -LiteralPath $path)) { throw "Missing Android tool: $path (docs/TOOLCHAIN.md)" }
}
$env:ANDROID_HOME = $sdk
$env:ANDROID_NDK_HOME = $ndk
$env:JAVA_HOME = $jdk
$env:GRADLE_USER_HOME = Pick 'GRADLE_USER_HOME' (Join-Path $Tools 'gradle-home')
$env:PATH = "$cargoNdkBin;$env:USERPROFILE\.cargo\bin;$jdk\bin;$env:PATH"
# cargo-ndk 4.1.2 writes CC_/CXX_/AR_<target> etc. with forward slashes when MSYSTEM or CYGWIN
# is set (Git Bash sets MSYSTEM, and a PowerShell started from it inherits it). android-activity's
# build script tracks those variables, so a value in the other slash style than the seed's
# (backslashes) reran it and rebuilt android-activity and about 30 Bevy crates in every fresh
# build dir (F536). Without them the paths are the same whatever shell started this script.
Remove-Item Env:\MSYSTEM, Env:\CYGWIN -ErrorAction SilentlyContinue

# Stages the private asset folder and writes grid-data/bundle.txt:
#   grid-bundle 1
#   version <sha256 over every file's hash, size, mode and path>
#   <size>\t<replace|keep>\t<path relative to the app's data folder>
# settings.ini is "keep": written only when missing, so the owner's edits stay.
function Stage-Bundle([string]$bundleRoot) {
    & git -C $root check-ignore -q $bundleRoot
    if ($LASTEXITCODE -ne 0) { throw "$bundleRoot is not ignored by git; refusing to stage game data there" }
    $data = Join-Path $bundleRoot 'grid-data'
    if (Test-Path -LiteralPath $bundleRoot) { Remove-Item -LiteralPath $bundleRoot -Recurse -Force }
    & powershell -NoProfile -File (Join-Path $root 'tools\push_android_data.ps1') -GameRoot $GameRoot -Stage $data -NoAutopilot -Event $Event -Characteristics $Characteristics | Out-Host
    if ($LASTEXITCODE -ne 0) { throw 'staging the game data failed' }
    $prefix = $data.TrimEnd('\').Length + 1
    $files = Get-ChildItem -LiteralPath $data -Recurse -File -Force |
        ForEach-Object { [pscustomobject]@{ Path = $_.FullName.Substring($prefix).Replace('\', '/'); File = $_ } } |
        Sort-Object -Property Path -CaseSensitive
    $lines = New-Object System.Collections.Generic.List[string]
    $hashed = New-Object System.Text.StringBuilder
    $bytes = [long]0
    foreach ($entry in $files) {
        $mode = if ($entry.Path -eq 'settings.ini') { 'keep' } else { 'replace' }
        $size = $entry.File.Length
        $bytes += $size
        $lines.Add("$size`t$mode`t$($entry.Path)")
        $sha = (Get-FileHash -Algorithm SHA256 -LiteralPath $entry.File.FullName).Hash.ToLower()
        [void]$hashed.Append("$sha`t$size`t$mode`t$($entry.Path)`n")
    }
    $sha256 = [Security.Cryptography.SHA256]::Create()
    $version = -join ($sha256.ComputeHash([Text.Encoding]::UTF8.GetBytes($hashed.ToString())) | ForEach-Object { $_.ToString('x2') })
    $text = "grid-bundle 1`nversion $version`n" + (($lines -join "`n") + "`n")
    [IO.File]::WriteAllText((Join-Path $data 'bundle.txt'), $text)
    return [ordered]@{ version = $version; files = $lines.Count; bytes = $bytes }
}

Push-Location $root
try {
    $revision = (& git rev-parse HEAD).Trim()
    if ($LASTEXITCODE -ne 0) { throw 'Cannot identify source revision' }
    $dirty = (@(& git status --porcelain).Count -ne 0)
    $env:GRID_BUILD_REVISION = $revision.Substring(0, 12) + $(if ($dirty) { '-dirty' } else { '' })
    $gradleArgs = @('-p', (Join-Path $root 'android'), '--no-daemon', '--console=plain')
    $bundle = $null
    # The desktop race check (below): the staged files and the events to run.
    $checkStage = $null
    $checkEvents = @()
    if ($BundleData) {
        $bundleRoot = Join-Path $root 'local\android\bundle\assets'
        $bundle = Stage-Bundle $bundleRoot
        $gradleArgs += "-PgridBundleAssets=$bundleRoot"
        $checkStage = Join-Path $bundleRoot 'grid-data'
        $checkEvents = @($Event, 'donington', 'washington') | Select-Object -Unique
    }
    $importStage = Join-Path $root 'local\android\import-stage'
    $versionName = $null
    if ($Player) {
        # Fail closed on the source: the only assets are the import manifest
        # and the default settings (the private bundle comes from local/ by
        # -PgridBundleAssets, which a release build refuses in build.gradle).
        $assetDir = Join-Path $root 'android\app\src\main\assets'
        $assets = @(Get-ChildItem -LiteralPath $assetDir -Recurse -File -Force | ForEach-Object { $_.FullName.Substring($assetDir.Length + 1).Replace('\', '/') } | Sort-Object)
        if (($assets -join ',') -ne 'grid-import/content.txt,grid-import/import.txt,grid-import/settings.ini') { throw "android/app/src/main/assets holds more than the three import files: $($assets -join ', ')" }
        $cargoToml = [IO.File]::ReadAllText((Join-Path $root 'Cargo.toml'))
        if ($cargoToml -notmatch '(?ms)^\[workspace\.package\].*?^version = "(\d+)\.(\d+)\.(\d+)"') { throw 'no workspace version in Cargo.toml' }
        $versionName = "$($Matches[1]).$($Matches[2]).$($Matches[3])"
        $versionCode = [int]$Matches[1] * 10000 + [int]$Matches[2] * 100 + [int]$Matches[3]
        $gradleArgs += @("-PgridVersionName=$versionName", "-PgridVersionCode=$versionCode")
        if (-not $Clippy) {
            # The phone imports exactly the manifest's files; a stale manifest
            # imports a set the first race cannot run on (os error 2).
            & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $root 'tools\make_import_manifest.ps1') -GameRoot $GameRoot -Check -KeepStage | Out-Host
            if ($LASTEXITCODE -ne 0) { throw 'the import manifest is stale or the staging failed (make_import_manifest.ps1 -Check, log above)' }
            $checkStage = $importStage
            $checkEvents = @('donington', 'washington')
        }
    }
    if ($VersionCode -and -not $Player) { $gradleArgs += "-PgridVersionCode=$VersionCode" }
    $jni = Join-Path $root 'android\app\build\rust-jniLibs'
    if (Test-Path -LiteralPath $jni) { Remove-Item -LiteralPath $jni -Recurse -Force }
    $started = Get-Date
    # One build at a time on this PC (tools/build_lock.ps1): cargo ndk and Gradle under one lock.
    $lock = Enter-BuildLock -Purpose $(if ($Clippy) { 'build_android -Clippy' } elseif ($Player) { 'build_android -Player' } elseif ($Profile) { 'build_android -Profile' } else { 'build_android' }) -HoldMinutes 65 -Priority:$Priority  # 2 x 1617 s, the longest APK build (2026-11-23), plus the bundle check (F897)
    # Without the seed a build dir compiles Bevy for aarch64 once per variant,
    # about 15 min each (docs/TOOLCHAIN.md, "Build and test cost").
    if (-not $NoSeed) {
        & powershell -NoProfile -File (Join-Path $root 'tools\seed_build_dir.ps1') -Android | Out-Host
        if ($LASTEXITCODE -ne 0) { throw 'seeding the Android build artifacts failed' }
    }
    # A bundle must start a race before it is packed (F897): the F896 Donington
    # profile APK stopped on the phone with os error 2 because the event lists
    # were stale. A desktop build of the same source runs the event on the
    # staged data (trace_bundle_files.ps1 -Stage: menu, race, autopilot, muted)
    # and the APK build stops when the app read a file outside the bundle or
    # logged a file error. The exe goes to its own target dir, so a build in
    # the main checkout never replaces the owner's target\release\grid-app.exe.
    # The public APK runs the same check on the import stage: the files the
    # phone's import copies (the manifest's list), so the first race after an
    # import cannot miss a file either. The check exe keeps the default
    # features (dev-tools only adds diagnostic switches, it reads no other file).
    if ($checkStage -and -not $Clippy) {
        $checkTarget = Join-Path $root 'local\android\bundle-check'
        & cargo build --release -p grid-app --target-dir $checkTarget
        if ($LASTEXITCODE -ne 0) { throw 'the desktop build for the bundle check failed' }
        if ($Player) {
            # The tracks and events the import offers, against the installation (docs/ANDROID_TRACKS.md).
            & (Join-Path $checkTarget 'release\grid-app.exe') --phone-content --check --game-root $GameRoot | Out-Host
            if ($LASTEXITCODE -ne 0) { throw 'content.txt is stale: run grid-app --phone-content and commit it' }
        }
        # Every event the bundle's menu offers (Donington and the Viper race at
        # Washington in every bundle, F615), on the case-sensitive stage (F921).
        foreach ($checked in $checkEvents) {
            & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $root 'tools\trace_bundle_files.ps1') -Event $checked -Stage $checkStage -Exe (Join-Path $checkTarget 'release\grid-app.exe') -Characteristics $Characteristics -GameRoot $GameRoot | Out-Host
            if ($LASTEXITCODE -ne 0) { throw "the staged data ($checkStage) failed its desktop run of $checked (trace_bundle_files.ps1 -Stage, log above): regenerate android/events/*.files with tools\trace_bundle_files.ps1, add the file to push_android_data.ps1 (and make_import_manifest.ps1 for the public APK), or find the lookup that missed an unread file" }
        }
    }
    $features = @(if ($Profile) { '--features', 'profile' } elseif ($Player) { '--no-default-features', '--features', 'names' })
    if ($Clippy) {
        & cargo ndk -t arm64-v8a -P 31 clippy --release --lib -p grid-app @features -- -D warnings
        if ($LASTEXITCODE -ne 0) { throw 'cargo ndk clippy failed' }
        return
    }
    & cargo ndk -t arm64-v8a -P 31 -o $jni build --release --lib -p grid-app @features
    if ($LASTEXITCODE -ne 0) { throw 'cargo ndk build failed' }
    $so = Join-Path $jni 'arm64-v8a\libgrid_android.so'
    if (!(Test-Path -LiteralPath $so)) { throw "cargo ndk did not produce $so" }
    # AGP's incremental debug packaging rewrites the old APK in place and can
    # leave dead space (a 172 MB file holding 90 MB of entries); start fresh.
    $apkDir = Join-Path $root 'android\app\build\outputs\apk'
    if (Test-Path -LiteralPath $apkDir) { Remove-Item -LiteralPath $apkDir -Recurse -Force }
    $task = if ($Player) { 'assembleRelease' } else { 'assembleDebug' }
    & $gradle @gradleArgs $task
    if ($LASTEXITCODE -ne 0) { throw "Gradle $task failed" }
    $apk = if ($Player) { Join-Path $root 'android\app\build\outputs\apk\release\app-release-unsigned.apk' } else { Join-Path $root 'android\app\build\outputs\apk\debug\app-debug.apk' }
    $outDir = Join-Path $root 'local\android\apk'
    New-Item -ItemType Directory -Force -Path $outDir | Out-Null
    $variant = if ($Profile) { '-profile' } else { '' }
    if ($bundle -and $Event -ne 'donington') { $variant = "-$Event$variant" }
    $name = if ($bundle) { "grid-$($env:GRID_BUILD_REVISION)-bundled-PRIVATE$variant-debug.apk" } elseif ($Player) { "grid-$($env:GRID_BUILD_REVISION)-player-unsigned.apk" } else { "grid-$($env:GRID_BUILD_REVISION)$variant-debug.apk" }
    $out = Join-Path $outDir $name
    Copy-Item -LiteralPath $apk -Destination $out -Force
    $contentCheck = $null
    if ($Player) {
        $contentCheck = (& py -I (Join-Path $root 'tools\check_public_apk.py') $out | Out-String).Trim()
        Write-Host $contentCheck
        if ($LASTEXITCODE -ne 0) {
            Remove-Item -LiteralPath $out -Force
            throw 'the public APK failed its content check (check_public_apk.py, above); the APK was deleted'
        }
    }
    foreach ($f in @(Get-ChildItem -LiteralPath $outDir -Filter 'grid-*.apk' -File | Where-Object { -not $_.Name.StartsWith("grid-$($env:GRID_BUILD_REVISION)-") })) {
        Remove-Item -LiteralPath $f.FullName -Force
        Write-Host "build_android: deleted old APK $($f.Name)"
    }
    $manifest = [ordered]@{
        revision = $env:GRID_BUILD_REVISION
        built_utc = [DateTime]::UtcNow.ToString('o')
        seconds = [int]((Get-Date) - $started).TotalSeconds
        apk = $out
        apk_bytes = (Get-Item -LiteralPath $out).Length
        apk_sha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath $out).Hash.ToLower()
        so_sha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath $so).Hash.ToLower()
        so_bytes = (Get-Item -LiteralPath $so).Length
        bundled_data = $bundle
        profile = [bool]$Profile
        player = [bool]$Player
        version_name = $versionName
        content_check = $contentCheck
        event = $(if ($bundle) { $Event } else { $null })
        rustc = (& rustc --version)
        ndk = $ndk
        gradle = $gradle
        jdk = $jdk
    }
    $manifest | ConvertTo-Json | Set-Content -Encoding utf8 -LiteralPath "$out.json"
    $manifest | ConvertTo-Json
} finally {
    Exit-BuildLock $lock
    if ($Player -and (Test-Path -LiteralPath $importStage)) { Remove-Item -LiteralPath $importStage -Recurse -Force }
    Pop-Location
}
