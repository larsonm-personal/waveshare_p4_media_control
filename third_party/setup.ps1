# Opt-in setup. A normal configure, test or launch never runs this script.
[CmdletBinding()]
param([switch]$Clients, [switch]$Board, [switch]$Emulator, [switch]$WebLock)

$ErrorActionPreference = 'Stop'
if (-not ($Clients -or $Board -or $Emulator -or $WebLock)) {
    throw 'Choose -Clients, -Board (in the activated ESP-IDF shell), -Emulator or -WebLock. See third_party/README.md.'
}

$root = Split-Path -Parent $PSScriptRoot
$deps = Join-Path $root 'build/deps'
$github = (Get-Content -LiteralPath "$PSScriptRoot/versions.json" -Raw | ConvertFrom-Json).github

function Invoke-PuckSetupTool([string]$Program) {
    & $Program @args
    if ($LASTEXITCODE) { throw "$Program failed with exit code $LASTEXITCODE." }
}

if ($Clients) {
    $folders = Get-ChildItem -Path "$root/modules/*/requirements.txt"
    foreach ($file in $folders) {
        $envPath = Join-Path $file.DirectoryName '.venv'
        $python = Join-Path $envPath 'Scripts/python.exe'
        if (-not (Test-Path -LiteralPath $python)) {
            Invoke-PuckSetupTool python -m venv $envPath
        }
        Invoke-PuckSetupTool python -m pip --python $python install -r $file.FullName
    }
}

if ($Board) {
    if (-not $env:IDF_PATH) { throw "Activate ESP-IDF $($github.esp_idf.ref) first." }
    $pin = $github.waveshare
    $path = Join-Path $deps "waveshare-$($pin.ref.Substring(0,12))"
    if (-not (Test-Path -LiteralPath $path)) {
        New-Item -ItemType Directory -Force -Path $deps | Out-Null
        Invoke-PuckSetupTool git clone --filter=blob:none --no-checkout "https://github.com/$($pin.repo).git" $path
        Invoke-PuckSetupTool git -C $path sparse-checkout set examples/esp-idf/common
        Invoke-PuckSetupTool git -C $path checkout --detach $pin.ref
    }
    $head = Invoke-PuckSetupTool git -C $path rev-parse HEAD
    if ($head -ne $pin.ref -or -not (Test-Path "$path/examples/esp-idf/common/knob_board/project.cmake")) {
        throw "Expected Waveshare $($pin.ref) at $path. The existing directory was left alone."
    }
    Invoke-PuckSetupTool python -m pip install -r "$PSScriptRoot/python/board.txt"
    Invoke-PuckSetupTool python "$PSScriptRoot/python/espp_ota.py"
    $env:WAVESHARE_KNOB_DIR = $path
    Write-Host "WAVESHARE_KNOB_DIR=$path"
}

if ($Emulator) {
    $pin = $github.esp_emu
    $folder = "esp-emu-$($pin.ref.TrimStart('v'))-wasm"
    $archive = Join-Path $deps "$folder.tar.gz"
    $path = Join-Path $deps $folder
    if (-not (Test-Path -LiteralPath $archive)) {
        New-Item -ItemType Directory -Force -Path $deps | Out-Null
        $url = "https://github.com/$($pin.repo)/releases/download/$($pin.ref)/$folder.tar.gz"
        Invoke-WebRequest -Uri $url -OutFile $archive -UseBasicParsing
    }
    if ((Get-FileHash -LiteralPath $archive).Hash -ne $pin.sha256) {
        throw "ESP-EMU SHA-256 mismatch. Check $archive before retrying."
    }
    if (-not (Test-Path -LiteralPath "$path/www/pkg/esp_emu_bg.wasm")) {
        Invoke-PuckSetupTool tar -xzf $archive -C $deps
    }
    $env:ESP_EMU_DIR = $path
    Write-Host "ESP_EMU_DIR=$path"
}

if ($WebLock) {
    . "$PSScriptRoot/lint-tools.ps1"
    Push-Location -LiteralPath "$PSScriptRoot/web"
    try {
        Invoke-PuckNpm install --package-lock-only --ignore-scripts --no-audit --no-fund
    } finally {
        Pop-Location
    }
}
