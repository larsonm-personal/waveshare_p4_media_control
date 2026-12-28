[CmdletBinding()]
param([switch]$Share, [switch]$NoOpen)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath "$PSScriptRoot\..\..").Path
$runtime = Join-Path $root 'build\emulator'
$panel = 'http://127.0.0.1:18442/'
$config = Join-Path $runtime 'emulator.local.json'
$image = Join-Path $root 'hardware\build-live\board-merged.bin'
if (-not (Test-Path -LiteralPath $image) -or -not (Test-Path -LiteralPath $config)) {
    & "$PSScriptRoot\build.ps1" -LiveRoom
}
$node = (Get-Content -Raw -LiteralPath $config | ConvertFrom-Json).node

function Test-PuckPanel {
    try {
        $result = Invoke-WebRequest -UseBasicParsing -Uri $panel -TimeoutSec 1 -MaximumRedirection 0
        return ($result.Headers['X-Media-Puck'] -contains 'ESP-EMU')
    } catch {
        return $false
    }
}

if (Test-PuckPanel) {
    if ($Share) {
        & $node "$PSScriptRoot\host\share.mjs"
        if ($LASTEXITCODE) { throw 'Could not request sharing. Open the local panel and select Share on Wi-Fi.' }
    }
} else {
    $options = '"{0}\host\main.mjs"' -f $PSScriptRoot
    if ($Share) { $options += ' --share' }
    $process = Start-Process -FilePath $node -ArgumentList $options -WorkingDirectory $root `
        -WindowStyle Hidden -PassThru -RedirectStandardOutput "$runtime\host.log" `
        -RedirectStandardError "$runtime\errors.log"
    $until = [DateTime]::UtcNow.AddSeconds(20)
    while (-not (Test-PuckPanel)) {
        if ($process.HasExited -or [DateTime]::UtcNow -ge $until) {
            throw "Could not open the emulator. See $runtime\errors.log."
        }
        Start-Sleep -Milliseconds 200
    }
}
if (-not $NoOpen) { Start-Process -FilePath $panel }
Write-Output "Local puck display at $panel"
