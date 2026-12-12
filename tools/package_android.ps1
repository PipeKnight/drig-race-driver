<#
.SYNOPSIS
Package the public Android release: DRIG-vVERSION-android-arm64.apk, code only, signed with the owner's
release key, and SHA256SUMS.txt (docs/ANDROID.md "Public APK").

.DESCRIPTION
    powershell -NoProfile -ExecutionPolicy Bypass -File tools\package_android.ps1
    powershell -NoProfile -ExecutionPolicy Bypass -File tools\package_android.ps1 -NoBuild

1. tools\build_android.ps1 -Player builds the unsigned code-only release APK of this checkout
   (player features, assembleRelease, import-manifest and desktop race checks, content check) under
   the build lock; -NoBuild takes the existing local\android\apk\grid-<rev>-player-unsigned.apk.
2. The release key must exist: the MAIN checkout's ignored local\android\signing\drig-release.p12.
   Only the owner creates it (tools\android_release_key.ps1, which asks for the password); without it
   this script stops with package_android=fail and exit code 2. A debug-signed APK is never published.
3. zipalign -c -P 16 checks the 4-byte and 16 KB page alignment AGP made; apksigner signs (v2/v3:
   minSdk 31) into the MAIN checkout's local\release\vVERSION\ and verifies the signature. The
   keystore password comes from DRIG_ANDROID_KS_PASS, else from the owner's DPAPI file
   (android_release_key.ps1 -SavePassword), else apksigner asks for it. It is never printed or
   written anywhere by this script.
4. The signer certificate's SHA-256 must equal android/release-signing-cert.txt when that file
   exists (a release signed with another key cannot update installed copies); the first signing
   writes the file for the owner to commit.
5. tools\check_public_apk.py proves the signed APK holds no GRID file, then SHA256SUMS.txt is
   rewritten over every release file in the folder (the same list as package_desktop.ps1).

Prints a verdict line: package_android=pass apk=... sha256=... bytes=... cert=..., or
package_android=fail reason=... (exit 1; exit 2 when the release key is missing).
#>
param(
    [string]$Version,
    [string]$OutDir,
    [switch]$NoBuild,
    # -NoPrompt: fail (exit 2) instead of letting apksigner ask for the password when neither
    # DRIG_ANDROID_KS_PASS nor the DPAPI file exists (unattended runs: release_playable.ps1).
    [switch]$NoPrompt,
    [string]$Tools = 'C:\Users\debros\Tools',
    [string]$GameRoot = 'C:\Program Files (x86)\Steam\steamapps\common\Grid'
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$common = (& git -C $root rev-parse --path-format=absolute --git-common-dir).Trim()
$main = Split-Path -Parent $common

function Fail([string]$reason, [int]$code = 1) {
    Write-Output "package_android=fail reason=$reason"
    exit $code
}

if (-not $Version) {
    $line = Select-String -LiteralPath (Join-Path $root 'Cargo.toml') -Pattern '^version = "([^"]+)"' | Select-Object -First 1
    if (-not $line) { Fail 'no workspace version in Cargo.toml' }
    $Version = $line.Matches[0].Groups[1].Value
}
if (-not $OutDir) { $OutDir = Join-Path $main "local\release\v$Version" }
$signing = Join-Path $main 'local\android\signing'
$ks = Join-Path $signing 'drig-release.p12'
$passFile = Join-Path $signing 'drig-release.pass.dpapi'
if (-not (Test-Path -LiteralPath $ks)) {
    Fail "no release keystore at $ks; the owner creates it once with: powershell -NoProfile -ExecutionPolicy Bypass -File tools\android_release_key.ps1" 2
}
if ($NoPrompt -and -not $env:DRIG_ANDROID_KS_PASS -and -not (Test-Path -LiteralPath $passFile)) {
    Fail "no keystore password source for an unattended run: set DRIG_ANDROID_KS_PASS or let the owner run tools\android_release_key.ps1 -SavePassword" 2
}

$sdk = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } else { Join-Path $Tools 'android-sdk' }
$jdk = if ($env:JAVA_HOME) { $env:JAVA_HOME } else { Join-Path $Tools 'jdk\jdk-21.0.12.1+1' }
$buildTools = Join-Path $sdk 'build-tools\36.1.0'
$zipalign = Join-Path $buildTools 'zipalign.exe'
$apksigner = Join-Path $buildTools 'apksigner.bat'
foreach ($path in @($zipalign, $apksigner, $jdk)) { if (-not (Test-Path -LiteralPath $path)) { Fail "missing tool $path (docs/TOOLCHAIN.md)" } }
$env:JAVA_HOME = $jdk
$env:PATH = "$jdk\bin;$env:PATH"

if (-not $NoBuild) {
    & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $root 'tools\build_android.ps1') -Player -Tools $Tools -GameRoot $GameRoot | Out-Host
    if ($LASTEXITCODE -ne 0) { Fail 'build_android.ps1 -Player failed (log above)' }
}
$revision = (& git -C $root rev-parse HEAD).Trim().Substring(0, 12)
if (@(& git -C $root status --porcelain).Count -ne 0) { $revision += '-dirty' }
$unsigned = Join-Path $root "local\android\apk\grid-$revision-player-unsigned.apk"
if (-not (Test-Path -LiteralPath $unsigned)) { Fail "no unsigned player APK of this revision: $unsigned (run without -NoBuild)" }

& $zipalign -c -P 16 4 $unsigned | Out-Null
if ($LASTEXITCODE -ne 0) { Fail "zipalign -c -P 16 4 rejects $unsigned (alignment)" }

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$out = Join-Path $OutDir "DRIG-v$Version-android-arm64.apk"
$tmp = "$out.signing"
if (Test-Path -LiteralPath $tmp) { Remove-Item -LiteralPath $tmp -Force }
$passArgs = @()
$tempVar = $false
if ($env:DRIG_ANDROID_KS_PASS) {
    $passArgs = @('--ks-pass', 'env:DRIG_ANDROID_KS_PASS')
} elseif (Test-Path -LiteralPath $passFile) {
    # Decrypted only into this process's environment for the apksigner child.
    $secure = ConvertTo-SecureString -String ([IO.File]::ReadAllText($passFile).Trim())
    $env:DRIG_ANDROID_KS_PASS = [Runtime.InteropServices.Marshal]::PtrToStringBSTR([Runtime.InteropServices.Marshal]::SecureStringToBSTR($secure))
    $tempVar = $true
    $passArgs = @('--ks-pass', 'env:DRIG_ANDROID_KS_PASS')
} else {
    Write-Host 'apksigner asks for the release keystore password.'
}
try {
    # Explicit schemes: v2 + v3 (minSdk 31 needs no v1 JAR files in META-INF); no v4 .idsig beside the APK.
    & $apksigner sign --ks $ks --ks-key-alias drig @passArgs --v1-signing-enabled false --v2-signing-enabled true --v3-signing-enabled true --v4-signing-enabled false --out $tmp $unsigned
    $signed = $LASTEXITCODE
} finally {
    if ($tempVar) { Remove-Item Env:\DRIG_ANDROID_KS_PASS -ErrorAction SilentlyContinue }
}
if ($signed -ne 0 -or -not (Test-Path -LiteralPath $tmp)) { Fail 'apksigner sign failed (wrong password or keystore?)' }
$verify = @(& $apksigner verify --verbose --print-certs $tmp)
if ($LASTEXITCODE -ne 0) { Remove-Item -LiteralPath $tmp -Force; Fail 'apksigner verify failed' }
$cert = ($verify | Select-String -Pattern 'Signer #1 certificate SHA-256 digest: ([0-9a-f]{64})' | Select-Object -First 1).Matches[0].Groups[1].Value
$schemes = (@($verify | Select-String -Pattern 'Verified using (v[0-9.]+) scheme.*: true' | ForEach-Object { $_.Matches[0].Groups[1].Value }) -join ',')
if (-not $cert) { Remove-Item -LiteralPath $tmp -Force; Fail 'no signer certificate in apksigner verify' }
if ($verify -match 'CN=Android Debug') { Remove-Item -LiteralPath $tmp -Force; Fail 'signed with the Android debug certificate' }
# Both schemes are in the APK. apksigner verify checks only what the APK's own minSdk (31) needs,
# so it reports v3 true and v2 false; a second verify as for Android 7-8.1 (API 24-27, before v3)
# checks the v2 block (docs/ANDROID.md "Signing", leftover audit L13).
if (-not ($verify -match 'Verified using v3 scheme.*: true')) { Remove-Item -LiteralPath $tmp -Force; Fail 'apksigner verify reports no valid v3 signature' }
$verifyV2 = @(& $apksigner verify --verbose --min-sdk-version 24 --max-sdk-version 27 $tmp)
if ($LASTEXITCODE -ne 0 -or -not ($verifyV2 -match 'Verified using v2 scheme.*: true')) { Remove-Item -LiteralPath $tmp -Force; Fail 'apksigner verify --min-sdk-version 24 --max-sdk-version 27 reports no valid v2 signature' }
$schemes = 'v2,v3'

$pin = Join-Path $root 'android\release-signing-cert.txt'
$pinNote = 'pinned'
if (Test-Path -LiteralPath $pin) {
    $pinned = (Get-Content -LiteralPath $pin | Where-Object { $_ -match '^[0-9a-f]{64}$' } | Select-Object -First 1)
    if ($pinned -ne $cert) { Remove-Item -LiteralPath $tmp -Force; Fail "signer certificate $cert differs from android/release-signing-cert.txt ($pinned): installed copies could not update" }
} else {
    $text = "# SHA-256 of the certificate that signs the public DRIG APK (tools/package_android.ps1 checks it).`n" +
        "# Compare with: apksigner verify --print-certs DRIG-vX.Y.Z-android-arm64.apk`n$cert`n"
    [IO.File]::WriteAllText($pin, $text)
    $pinNote = "written-commit-$pin"
}

$content = (& py -I (Join-Path $root 'tools\check_public_apk.py') $tmp | Out-String).Trim()
if ($LASTEXITCODE -ne 0) { Write-Output $content; Remove-Item -LiteralPath $tmp -Force; Fail 'the signed APK failed check_public_apk.py' }
Move-Item -LiteralPath $tmp -Destination $out -Force

# One APK for players (row 133): the release folder holds only this public APK. A debug,
# PRIVATE bundled or profile APK stays under local\android\apk and never reaches SHA256SUMS.
$stray = @(Get-ChildItem -LiteralPath $OutDir -File -Filter '*.apk' | Where-Object { $_.Name -ne (Split-Path -Leaf $out) })
if ($stray.Count) { Fail "the release folder holds another APK besides $(Split-Path -Leaf $out): $(($stray.Name) -join ', '); players get one APK, move it out of $OutDir" }

# SHA256SUMS.txt lists every release file in the folder (package_desktop.ps1 writes the same list).
$sums = Get-ChildItem -LiteralPath $OutDir -File |
    Where-Object { $_.Name -ne 'SHA256SUMS.txt' -and $_.Extension -in '.exe', '.txt', '.gz', '.AppImage', '.dmg', '.zip', '.apk' } |
    Sort-Object Name | ForEach-Object { "$((Get-FileHash -Algorithm SHA256 -LiteralPath $_.FullName).Hash.ToLower())  $($_.Name)" }
[IO.File]::WriteAllText((Join-Path $OutDir 'SHA256SUMS.txt'), (($sums -join "`n") + "`n"), (New-Object Text.UTF8Encoding($false)))
$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $out).Hash.ToLower()
$bytes = (Get-Item -LiteralPath $out).Length
Write-Output "package_android=pass apk=$out sha256=$hash bytes=$bytes cert=$cert schemes=$schemes pin=$pinNote sums=$(@($sums).Count) revision=$revision"
