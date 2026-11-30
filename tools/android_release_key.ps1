<#
.SYNOPSIS
Creates DRIG's Android release signing key, once, for the owner (docs/ANDROID.md "Public APK").

.DESCRIPTION
    powershell -NoProfile -ExecutionPolicy Bypass -File tools\android_release_key.ps1
    powershell -NoProfile -ExecutionPolicy Bypass -File tools\android_release_key.ps1 -SavePassword

The owner runs this by hand; no agent or script chooses the password. keytool (the pinned JDK 21)
asks for the keystore password itself and the key is written to the MAIN checkout's ignored
local\android\signing\drig-release.p12 (PKCS12, alias drig, RSA 4096, valid 10000 days). The
script refuses to overwrite an existing keystore: a lost or replaced key means phones cannot
update the installed app without uninstalling it (which deletes the imported game data).

-SavePassword also asks for the password once more and stores it encrypted with Windows DPAPI for
this Windows user only (drig-release.pass.dpapi beside the keystore), so tools\package_android.ps1
can sign unattended in the release run. Without it package_android.ps1 asks for the password
(apksigner's prompt) or reads the DRIG_ANDROID_KS_PASS environment variable.

Back up the .p12 file and its password somewhere off this PC (a password manager): every future
release must be signed with the same key.
#>
param(
    [string]$Tools = 'C:\Users\debros\Tools',
    [string]$DName = 'CN=DRIG',
    [switch]$SavePassword
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$common = (& git -C $root rev-parse --path-format=absolute --git-common-dir).Trim()
$dir = Join-Path (Split-Path -Parent $common) 'local\android\signing'
$ks = Join-Path $dir 'drig-release.p12'
$passFile = Join-Path $dir 'drig-release.pass.dpapi'
New-Item -ItemType Directory -Force -Path $dir | Out-Null
& git -C (Split-Path -Parent $common) check-ignore -q $ks
if ($LASTEXITCODE -ne 0) { throw "$ks is not ignored by git; refusing to create a signing key there" }
$jdk = if ($env:JAVA_HOME) { $env:JAVA_HOME } else { Join-Path $Tools 'jdk\jdk-21.0.12.1+1' }
$keytool = Join-Path $jdk 'bin\keytool.exe'
if (-not (Test-Path -LiteralPath $keytool)) { throw "keytool missing: $keytool (docs/TOOLCHAIN.md)" }

if (Test-Path -LiteralPath $ks) {
    Write-Output "android_release_key=exists keystore=$ks (not replaced)"
} else {
    Write-Host "keytool now asks for a NEW keystore password (at least 6 characters) twice."
    & $keytool -genkeypair -storetype PKCS12 -keystore $ks -alias drig -keyalg RSA -keysize 4096 -validity 10000 -dname $DName
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $ks)) { throw 'keytool did not create the keystore' }
}
if ($SavePassword) {
    $secure = Read-Host -AsSecureString 'Keystore password to store for this Windows user (DPAPI)'
    [IO.File]::WriteAllText($passFile, (ConvertFrom-SecureString -SecureString $secure))
    Write-Output "android_release_key=password-saved file=$passFile (DPAPI, this Windows user only)"
}
Write-Output "android_release_key=ready keystore=$ks alias=drig; back up this file and its password off this PC"
