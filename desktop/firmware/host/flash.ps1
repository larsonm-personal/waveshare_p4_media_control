# Keep the emulated flash and USB medium in the current user's Windows profile.
param([Parameter(Mandatory)][string]$Path, [ValidateSet("load","save")][string]$Mode)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Security
$scope = [Security.Cryptography.DataProtectionScope]::CurrentUser
if ($Mode -eq 'load') {
    $sealed = [IO.File]::ReadAllBytes($Path)
    $bytes = [Security.Cryptography.ProtectedData]::Unprotect($sealed, $null, $scope)
    [Console]::Write([Convert]::ToBase64String($bytes))
} else {
    $bytes = [Convert]::FromBase64String([Console]::In.ReadToEnd())
    $sealed = [Security.Cryptography.ProtectedData]::Protect($bytes, $null, $scope)
    $temp = "$Path.$PID.tmp"
    try {
        [IO.File]::WriteAllBytes($temp, $sealed)
        if ([IO.File]::Exists($Path)) {
            [IO.File]::Replace($temp, $Path, [NullString]::Value)
        } else {
            [IO.File]::Move($temp, $Path)
        }
    } finally {
        [IO.File]::Delete($temp)
    }
}
