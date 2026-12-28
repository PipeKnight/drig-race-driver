# Whether a gate builds the grid-app binary before its test program (prepush.ps1).
#
#   . tools\build_order.ps1; Get-AppBuildOrder COMMAND FREE_COMMIT_GIB
#
# `cargo test ... --no-run` compiles the grid-app binary (the integration tests need it) and the
# binary's unit tests at the same time, two compilers of about 7.5 GB each. On 28 December 2026 that
# twice left the PC with 0.4 GB of free commit. With little memory the binary gets a cargo call of
# its own first. It is the same compilation in both calls (same profile, features and
# dependencies, with -p grid-app and with --workspace), so the second call does not repeat it.

$script:AppBuildApartBelowGiB = 24
$script:AppBinaryCommand = 'build --release -p grid-app --bin grid-app'

# 'apart' or 'together' for a command that builds grid-app's tests, '' for any other.
function Get-AppBuildOrder([string]$Command, [double]$FreeGiB) {
    if ($Command -notmatch '^test\b.* --no-run\b' -or $Command -notmatch ' (-p grid-app|--workspace)( |$)') { return '' }
    if ($FreeGiB -lt $script:AppBuildApartBelowGiB) { return 'apart' }
    return 'together'
}
