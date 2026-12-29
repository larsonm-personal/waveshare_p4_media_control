# Run every language even if an earlier check failed.
[CmdletBinding()]
param([switch]$Check, [switch]$Install)

$ErrorActionPreference = 'Stop'
$failed = @()
foreach ($language in 'cpp', 'rust', 'python', 'js', 'html') {
    $script = "lint-$language.ps1"
    try {
        & "$PSScriptRoot/$script" @PSBoundParameters
    } catch {
        Write-Warning "$script failed. $($_.Exception.Message)"
        $failed += $script
    }
}
if ($failed) { throw "Failed checks in $($failed -join ', ')." }
