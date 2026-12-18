# Validate the private Windows DLSS SDK, runtime and licence for player and developer builds.
# See docs/SETTINGS.md. Dot-source this file from the Windows packaging scripts.
# Deterministic local hashing: PS5 may inherit a PS7 Utility module without Get-FileHash.
function Get-TaskSha([string]$Path){
    $taskStream=[IO.File]::OpenRead($Path)
    $taskHash=[Security.Cryptography.SHA256]::Create()
    try{return [BitConverter]::ToString($taskHash.ComputeHash($taskStream)).Replace('-','').ToLowerInvariant()}
    finally{$taskHash.Dispose();$taskStream.Dispose()}
}

function Get-DrigDesktopRuntime([string]$DesktopDlaaConfig) {
    # PS5 Path.IsPathRooted also accepts drive-relative/root-relative paths.
    function Resolve-TaskAbsolutePath([string]$Value){
        if($Value -notmatch '^(?:[A-Za-z]:[\\/]|[\\/]{2}[^\\/?\.][^\\/]*[\\/][^\\/]+(?:[\\/]|$))'){throw 'DLAA paths must be fully absolute Windows drive or UNC paths'}
        return [IO.Path]::GetFullPath($Value)
    }
    $taskConfigPath=Resolve-TaskAbsolutePath $DesktopDlaaConfig
    $taskConfigBytes=[IO.File]::ReadAllBytes($taskConfigPath)
    $taskHasher=[Security.Cryptography.SHA256]::Create()
    try{$taskConfigSha=[BitConverter]::ToString($taskHasher.ComputeHash($taskConfigBytes)).Replace('-','').ToLowerInvariant()}finally{$taskHasher.Dispose()}
    $taskConfig=([Text.Encoding]::UTF8.GetString($taskConfigBytes).TrimStart([char]0xFEFF)) | ConvertFrom-Json
    foreach($taskKey in @('sdk_root','vulkan_root','libclang_directory','license_text')){
        $taskValue=[string]$taskConfig.$taskKey
        $taskConfig.$taskKey=Resolve-TaskAbsolutePath $taskValue
    }
    if([string]::IsNullOrWhiteSpace([string]$taskConfig.bindgen_extra_clang_args)){throw 'DLAA bindgen Windows include arguments are required'}
    $taskDll=Join-Path $taskConfig.sdk_root 'lib/Windows_x86_64/rel/nvngx_dlss.dll'
    foreach($taskFile in @($taskDll,(Join-Path $taskConfig.sdk_root 'include/nvsdk_ngx.h'),(Join-Path $taskConfig.sdk_root 'lib/Windows_x86_64/x64/nvsdk_ngx_d.lib'),(Join-Path $taskConfig.vulkan_root 'Include/vulkan/vulkan.h'),(Join-Path $taskConfig.libclang_directory 'libclang.dll'),$taskConfig.license_text)){
        if(-not (Test-Path -LiteralPath $taskFile -PathType Leaf)){throw "DLAA prerequisite missing: $taskFile"}
    }
    $taskDllSha='8707e53b26c68c606b98bf31c223485ff30d310a261b1a36d48b2eaabc1507ec'
    if((Get-TaskSha $taskDll) -ne $taskDllSha){throw 'DLAA release DLL is not the pinned SDK310.5.3 runtime'}
    $taskLicenseSha=[string]$taskConfig.license_sha256
    if($taskLicenseSha -notmatch '^[0-9a-fA-F]{64}$' -or (Get-Item -LiteralPath $taskConfig.license_text).Length -eq 0 -or (Get-TaskSha $taskConfig.license_text) -ne $taskLicenseSha){throw 'DLAA license text is empty or differs from the explicit hash'}
    return @{config=$taskConfig;config_path=$taskConfigPath;config_sha256=$taskConfigSha;dll_source=$taskDll;dll_sha256=$taskDllSha;license_sha256=$taskLicenseSha.ToLowerInvariant()}
}
