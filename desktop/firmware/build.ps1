[CmdletBinding()]
param([string]$Emulator = $env:ESP_EMU_DIR, [switch]$Check, [switch]$DenonLoopback, [switch]$HidDemo,
      [switch]$DenonStepDemo, [switch]$Ota, [switch]$LiveRoom, [ValidateNotNullOrEmpty()][string]$Preview)

$ErrorActionPreference = 'Stop'
if (-not $Emulator -or -not $env:IDF_PATH -or -not $env:WAVESHARE_KNOB_DIR) {
    throw 'Activate ESP-IDF 6.1 and set ESP_EMU_DIR and WAVESHARE_KNOB_DIR. See desktop/firmware/README.md.'
}
$Emulator = (Resolve-Path -LiteralPath $Emulator).Path
$root = (Resolve-Path -LiteralPath "$PSScriptRoot\..\..").Path
$checks = Join-Path $PSScriptRoot 'tests'
$idf = Join-Path $env:IDF_PATH 'tools\idf.py'
$variants = @($DenonLoopback, $HidDemo, $DenonStepDemo, $Ota, $LiveRoom) | Where-Object { $_.IsPresent }
if (@($variants).Count -gt 1) { throw 'Choose only one firmware demo.' }
if ($Preview) {
    if ($Check -or $variants) { throw 'Preview uses its own wheel. Board checks and equipment demos use the factory wheel.' }
    $defaults = (Resolve-Path -LiteralPath $Preview).Path.Replace('\','/')
    $folder = 'build-preview'
    $bundle = Join-Path $root 'build\Media-puck-preview.html'
} elseif ($LiveRoom) {
    $folder = 'build-live'
} elseif ($Ota) {
    $folder = 'build-ota'
    $bundle = Join-Path $root 'build\Media-puck-updates.html'
} elseif ($DenonStepDemo) {
    $folder = 'build-step'
    $bundle = Join-Path $root 'build\Media-puck-step.html'
    $reference = 'denon_step_trace'
    $test = 'check_step.mjs'
} elseif ($HidDemo) {
    $folder = 'build-hid'
    $bundle = Join-Path $root 'build\Media-puck-hid.html'
    $reference = 'hid_display_trace'
    $test = 'check_hid.mjs'
} elseif ($DenonLoopback) {
    $folder = 'build-denon'
    $bundle = Join-Path $root 'build\Media-puck-denon.html'
    $reference = 'denon_display_trace'
    $test = 'check_receiver.mjs'
} else {
    $folder = 'build'
    $bundle = Join-Path $root 'build\Media-puck-board.html'
    $reference = 'dial_trace'
    $test = 'check.mjs'
}
# Run Python packages from the repository root, independently of the selected IDF build folder.
function Invoke-PuckFirmwareModule([string]$Module) {
    Push-Location -LiteralPath $root
    try { python -B -m $Module @args }
    finally { Pop-Location }
}

function Invoke-PuckBoardBuild {
    if (-not (Test-Path -LiteralPath 'components\gen_bmgr_codes\board_manager.defaults')) {
        python $idf bmgr -b esp32_p4_knob_touch_amoled_1_75
        if ($LASTEXITCODE) { throw 'Board configuration failed.' }
    }
    if ($Ota) {
        Invoke-PuckFirmwareModule desktop.firmware.build_ota
    } elseif ($LiveRoom) {
        python $idf -B $folder -D PUCK_LIVE_ROOM=ON build
    } elseif ($Preview) {
        python $idf -B $folder -D "PUCK_DIAL_DEFAULTS=$defaults" build
    } elseif ($DenonStepDemo) {
        python $idf -B $folder -D PUCK_DENON_STEP_DEMO=ON build
    } elseif ($HidDemo) {
        python $idf -B $folder -D PUCK_HID_DEMO=ON build
    } elseif ($DenonLoopback) {
        python $idf -B $folder -D PUCK_DENON_LOOPBACK=ON build
    } else {
        python $idf build
    }
    if ($LASTEXITCODE) { throw 'Hardware firmware build failed.' }

    Set-Location -LiteralPath $folder
    if (-not $Ota) {
        python -m esptool --chip esp32p4 merge-bin -o board-merged.bin '@flash_args'
        if ($LASTEXITCODE) { throw 'Merging firmware failed.' }
    }
    if ($LiveRoom) {
        # The shortcut starts outside this SDK shell. Only remember the paths.
        $runtime = "$root\build\desktop\room_pc"
        New-Item -ItemType Directory -Path $runtime -Force | Out-Null
        if (-not (Test-Path -LiteralPath "$Emulator\www\pkg\esp_emu_bg.wasm")) { throw 'Check ESP_EMU_DIR.' }
        [pscustomobject]@{ node=(Get-Command node.exe -CommandType Application | Select-Object -First 1).Source; emulator=$Emulator } |
            ConvertTo-Json | Set-Content -LiteralPath "$runtime\emulator.local.json" -Encoding utf8
        # Record only the SDK tools used by this build. The desktop shortcut
        # does not inherit the developer shell, and its environment is private.
        $sdk = @{}
        foreach ($key in 'IDF_PATH','WAVESHARE_KNOB_DIR','ESP_EMU_DIR','IDF_TOOLS_PATH','IDF_PYTHON_ENV_PATH',
            'IDF_COMPONENT_CACHE_PATH','ESP_ROM_ELF_DIR','ESP_IDF_VERSION','IDF_VERSION') {
            $value = [Environment]::GetEnvironmentVariable($key)
            if ($value) { $sdk[$key] = $value }
        }
        $sdk.ESP_EMU_DIR = $Emulator
        $dirs = foreach ($program in 'python.exe','cmake.exe','ninja.exe','riscv32-esp-elf-gcc.exe','node.exe') {
            $tool = Get-Command $program -CommandType Application | Select-Object -First 1
            Split-Path -Parent $tool.Source
        }
        $shell = if ($PSVersionTable.PSEdition -eq 'Core') { 'pwsh.exe' } else { 'powershell.exe' }
        [pscustomobject]@{ shell="$PSHOME\$shell"; directories=$dirs; sdk=$sdk } |
            ConvertTo-Json | Set-Content -LiteralPath "$runtime\rebuild.local.json" -Encoding utf8
    }
}

Push-Location "$root\hardware"
try {
    # A source watcher and an SDK shell can build at the same time. Even
    # different variants share the ESP-IDF managed_components directory.
    $checkout = $root.ToUpperInvariant() -replace '[\\/:]', '_'
    $gate = [System.Threading.Mutex]::new($false, "MediaPuck.Build.$checkout")
    try {
        if (-not $gate.WaitOne(0)) {
            Write-Output 'Waiting for the other firmware build in this checkout...'
            [void]$gate.WaitOne()
        }
    } catch [System.Threading.AbandonedMutexException] {
        # WaitOne transfers ownership when the previous process exits early.
        Write-Verbose 'Continuing after an interrupted firmware build.'
    }
    try { Invoke-PuckBoardBuild }
    finally {
        $gate.ReleaseMutex()
        $gate.Dispose()
    }

    if ($LiveRoom) {
        if ($Check) {
            Push-Location -LiteralPath $root
            try {
                & "$root\desktop\room_pc\.venv\Scripts\python.exe" -B -m unittest discover -s tests/desktop/room_pc -v
                if ($LASTEXITCODE) { throw 'Live firmware integration failed.' }
            } finally { Pop-Location }
        }
        Write-Output 'Live P4 firmware ready. Launch Media Puck to use the room.'
        return
    }
    if ($Check -and $Ota) {
        Invoke-PuckFirmwareModule desktop.firmware.tests.test_webmin
        if ($LASTEXITCODE) { throw 'Webmin configuration check failed.' }
        node "$checks\updates\check_drive.mjs" $Emulator board-merged.bin
        if ($LASTEXITCODE) { throw 'USB partition and mount checks failed.' }
        node "$checks\updates\check_settings.mjs" $Emulator board-merged.bin
        if ($LASTEXITCODE) { throw 'USB drive wheel settings failed.' }
        node "$checks\updates\check_handsets.mjs" $Emulator board-merged.bin
        if ($LASTEXITCODE) { throw 'USB drive handset selection failed.' }
        node "$checks\updates\check_restore.mjs" $Emulator board-merged.bin
        if ($LASTEXITCODE) { throw 'Restoring the wheel and handset files failed.' }
        node "$checks\updates\check_wifi.mjs" $Emulator board-merged.bin
        if ($LASTEXITCODE) { throw 'USB drive Wi-Fi import failed.' }
        node "$checks\updates\check_lan.mjs" $Emulator board-merged.bin
        if ($LASTEXITCODE) { throw 'Temporary LAN administration simulation failed.' }
        node "$checks\updates\check_ha_discovery.mjs" $Emulator board-merged.bin
        if ($LASTEXITCODE) { throw 'Home Assistant mDNS simulation failed.' }
        node "$checks\updates\check_ha.mjs" $Emulator board-merged.bin
        if ($LASTEXITCODE) { throw 'Home Assistant enrollment simulation failed.' }
        node "$checks\updates\check_ha_usb.mjs" $Emulator board-merged.bin
        if ($LASTEXITCODE) { throw 'USB and Webmin Home Assistant simulation failed.' }
        node "$checks\updates\check_ha_scenes.mjs" $Emulator board-merged.bin
        if ($LASTEXITCODE) { throw 'Enrolled switch scene rehearsal failed.' }
        node "$checks\updates\check_ha_buttons.mjs" $Emulator board-merged.bin
        if ($LASTEXITCODE) { throw 'Home Assistant accessory buttons failed.' }
        node "$checks\updates\check_ha_lighting.mjs" $Emulator board-merged.bin
        if ($LASTEXITCODE) { throw 'Home Assistant lighting scenes failed.' }
        node "$checks\updates\check_web_display.mjs" $Emulator board-merged.bin
        if ($LASTEXITCODE) { throw 'LAN settings editor simulation failed.' }
        node "$checks\updates\check_shortcuts.mjs" $Emulator board-merged.bin
        if ($LASTEXITCODE) { throw 'Keyboard shortcut simulation failed.' }
        node "$checks\updates\check_shortcut_menu.mjs" $Emulator board-merged.bin
        if ($LASTEXITCODE) { throw 'Keyboard shortcut editor simulation failed.' }
        node "$checks\updates\check_live.mjs" $Emulator board-merged.bin
        if ($LASTEXITCODE) { throw 'Live dial simulation failed.' }
        node "$checks\updates\check_room_reset.mjs" $Emulator board-merged.bin
        if ($LASTEXITCODE) { throw 'Room continuity across P4 reset failed.' }
        node "$checks\updates\check_station.mjs" $Emulator board-merged.bin
        if ($LASTEXITCODE) { throw 'Station and switch fault simulation failed.' }
        node "$checks\updates\check_wake.mjs" $Emulator board-merged.bin
        if ($LASTEXITCODE) { throw 'Power key and panel wake simulation failed.' }
        node "$checks\updates\check_power.mjs" $Emulator board-merged.bin
        if ($LASTEXITCODE) { throw 'P4 power interruption and fallback checks failed.' }
        node "$checks\updates\check_ota.mjs" $Emulator board-merged.bin
        if ($LASTEXITCODE) { throw 'Signed update simulation failed.' }
        Invoke-PuckFirmwareModule desktop.firmware.tests.check_usb $Emulator "$root\hardware\$folder\board-merged.bin"
        if ($LASTEXITCODE) { throw 'USB uploader simulation failed.' }
    } elseif ($Check) {
        $trace = "$root\build\Release\$reference.exe"
        if (-not (Test-Path -LiteralPath $trace)) {
            throw "For -Check, build the native $reference target first. See desktop/firmware/README.md."
        }
        node "$checks\$test" $Emulator board-merged.bin $trace
        if ($LASTEXITCODE) { throw 'The hardware image failed the board simulation.' }
    }
    New-Item -ItemType Directory -Path "$root\build" -Force | Out-Null
    node "$PSScriptRoot\pack.mjs" $Emulator board-merged.bin $bundle
    if ($LASTEXITCODE) { throw 'Packaging the board simulation failed.' }
    Write-Output "Ready to open $bundle"
} finally {
    Pop-Location
}
