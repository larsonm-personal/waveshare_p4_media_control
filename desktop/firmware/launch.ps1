[CmdletBinding()]
param([switch]$Share, [switch]$NoOpen, [switch]$VirtualRoom)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath "$PSScriptRoot\..\..").Path
$runtime = Join-Path $root 'build\emulator'
if ($VirtualRoom -and $Share) { throw 'The virtual room cannot be shared.' }
$panel = if ($VirtualRoom) { 'http://127.0.0.1:18444/' } else { 'http://127.0.0.1:18442/' }
$mode = if ($VirtualRoom) { 'Virtual Room' } else { 'ESP-EMU' }
$log = if ($VirtualRoom) { 'virtual' } else { 'host' }
$errors = if ($VirtualRoom) { 'virtual-errors' } else { 'errors' }
$config = Join-Path $runtime 'emulator.local.json'
$image = Join-Path $root 'hardware\build-live\board-merged.bin'


function Test-PuckPanel {
    try {
        $result = Invoke-WebRequest -UseBasicParsing -Uri $panel -TimeoutSec 1 -MaximumRedirection 0
        return ($result.Headers['X-Media-Puck'] -contains $mode)
    } catch {
        return $false
    }
}

if (Test-PuckPanel) {
    if ($Share) {
        $node = (Get-Content -Raw -LiteralPath $config | ConvertFrom-Json).node
        & $node "$PSScriptRoot\host\share.mjs"
        if ($LASTEXITCODE) { throw 'Could not request sharing. Open the local panel and select Share on Wi-Fi.' }
    }
} else {
    $build = -not (Test-Path -LiteralPath $image) -or -not (Test-Path -LiteralPath $config)
    if ($VirtualRoom -and -not $build) {
        # Upgrade images that predate the isolated phone view using the saved SDK.
        $build = -not [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($image)).Contains('frame-ancestors http://127.0.0.1:18444')
    }
    if ($build) {
        if ($VirtualRoom -and (Test-Path -LiteralPath $config) -and (Test-Path -LiteralPath "$runtime\rebuild.local.json")) {
            $node = (Get-Content -Raw -LiteralPath $config | ConvertFrom-Json).node
            & $node "$PSScriptRoot\host\rebuild.mjs"
            if ($LASTEXITCODE) { throw "Cannot rebuild live firmware. See $runtime\reload.log." }
        } else {
            & "$PSScriptRoot\build.ps1" -LiveRoom
        }
    }
    $node = (Get-Content -Raw -LiteralPath $config | ConvertFrom-Json).node
    $options = '"{0}\host\main.mjs"' -f $PSScriptRoot
    if ($Share) { $options += ' --share' }
    if ($VirtualRoom) { $options += ' --virtual-room' }
    $process = Start-Process -FilePath $node -ArgumentList $options -WorkingDirectory $root `
        -WindowStyle Hidden -PassThru -RedirectStandardOutput "$runtime\$log.log" `
        -RedirectStandardError "$runtime\$errors.log"
    $until = [DateTime]::UtcNow.AddSeconds(20)
    while (-not (Test-PuckPanel)) {
        if ($process.HasExited -or [DateTime]::UtcNow -ge $until) {
            throw "Could not open the emulator. See $runtime\$errors.log."
        }
        Start-Sleep -Milliseconds 200
    }
}
if (-not $NoOpen) { Start-Process -FilePath $panel }
Write-Output "Local puck display at $panel"
