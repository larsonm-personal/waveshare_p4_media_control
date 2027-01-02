[CmdletBinding()]
param([switch]$Test, [switch]$TestAll, [switch]$Observe, [switch]$Denon, [switch]$DenonDemo, [switch]$HidDemo,
      [switch]$NativeDemo, [switch]$Firmware, [switch]$VirtualRoom, [switch]$LiveRoom, [switch]$DenonLoopback, [switch]$DenonStepDemo, [switch]$Ota)
$modes = @($Test, $TestAll, $Observe, $Denon, $DenonDemo, $NativeDemo, $Firmware)
if (-not $Firmware) { $modes += @($HidDemo, $DenonStepDemo) }
$modeCount = @($modes | Where-Object { $_.IsPresent }).Count
if ($modeCount -gt 1) {
    throw 'Choose a single mode with -Test, -TestAll, -Observe, -Denon, -DenonDemo, -HidDemo, -DenonStepDemo, -NativeDemo or -Firmware.'
}

if ($VirtualRoom) {
    if (($modeCount -and -not $Firmware) -or $Ota -or $LiveRoom -or $DenonLoopback -or $HidDemo -or $DenonStepDemo) {
        throw 'Use -VirtualRoom on its own or with -Firmware.'
    }
    & "$PSScriptRoot\desktop\firmware\launch.ps1" -VirtualRoom
    return
}
if ($Ota -and -not $Firmware) { throw 'Use -Firmware -Ota for the signed update simulator.' }
if ($DenonLoopback -and -not $Firmware) {
    throw 'Use -Firmware -DenonLoopback to test the receiver on the emulated board.'
}
if ($LiveRoom -and -not $Firmware) { throw 'Use -Firmware -LiveRoom for the emulated puck with real equipment.' }
# Normal launches always use the persistent ESP-EMU device. Native Windows
# display and receiver exercises are available only as explicit test modes.
if ($modeCount -eq 0 -or $Firmware) {
    $variants = @($DenonLoopback, $HidDemo, $DenonStepDemo, $Ota, $LiveRoom) | Where-Object { $_.IsPresent }
    if (@($variants).Count -gt 1) { throw 'Choose only one firmware demo.' }
    if ($modeCount -eq 0 -or $LiveRoom) {
        & "$PSScriptRoot\desktop\firmware\launch.ps1"
        return
    }
    $file = if ($Ota) { 'Media-puck-updates.html' }
            elseif ($DenonStepDemo) { 'Media-puck-step.html' }
            elseif ($HidDemo) { 'Media-puck-hid.html' }
            elseif ($DenonLoopback) { 'Media-puck-denon.html' }
            else { 'Media-puck-board.html' }
    $bundle = Join-Path $PSScriptRoot "build\$file"
    if (-not (Test-Path -LiteralPath $bundle)) {
        & "$PSScriptRoot\desktop\firmware\build.ps1" -DenonLoopback:$DenonLoopback -HidDemo:$HidDemo -DenonStepDemo:$DenonStepDemo -Ota:$Ota
    }
    Start-Process -FilePath $bundle
    return
}

function Confirm-ClientTests([string]$CTest) {
    # Check the interpreters CTest will actually use, including any CMake overrides.
    $manifest = & $CTest --test-dir build -C Release --show-only=json-v1
    if ($LASTEXITCODE) { throw 'Cannot list the configured tests.' }
    $tests = ($manifest | ConvertFrom-Json).tests
    $clients = [ordered]@{
        closet_ir_client = 'closet_ir'
        lg_webos = 'lg_webos'
        android_tv = 'android_tv'
        cast_status = 'cast_status'
        heos = 'heos'
        ha_client = 'ha_client'
        panasonic_bluray = 'panasonic_bluray'
    }
    $required = @(
        'scene_settings', 'scene_preview', 'switch_preview', 'switch_settings', 'switch_links',
        'cast_display', 'disc_display', 'heos_display', 'tv_display',
        'denon_http', 'denon_step', 'local_ha', 'local_ha_switches', 'local_scene_shutdown', 'ir_finder',
        'closet_ir_catalog', 'closet_ir_review', 'closet_ir_match', 'closet_ir_trial',
        'closet_ir_pack', 'closet_ir_pack_lookup', 'ir_home'
    )
    foreach ($name in $required + @($clients.Keys)) {
        $test = $tests | Where-Object { $_.name -eq $name }
        if (-not $test) {
            throw "Missing test $name. See the full test setup in README.md and reconfigure."
        }
        if ($clients.Contains($name)) {
            $module = $clients[$name]
            $python = $test.command[0]
            & $python -B .\third_party\python\check_client.py "modules\$module"
            if ($LASTEXITCODE) { throw "Check modules\$module\requirements.txt for $python." }
        }
    }
}

$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    $cmake = (Get-Command cmake.exe -ErrorAction SilentlyContinue).Source
    if (-not $cmake) {
        $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
        if (Test-Path -LiteralPath $vswhere) {
            $cmake = & $vswhere -latest -products * -find 'Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin\cmake.exe' |
                Select-Object -First 1
        }
    }
    if (-not $cmake) {
        $roots = @($env:VCPKG_ROOT, 'C:\local\vcpkg') | Where-Object { $_ }
        $cmake = $roots | ForEach-Object {
            Get-ChildItem "$_\downloads\tools\cmake-*\*\bin\cmake.exe" -ErrorAction SilentlyContinue
        } | Sort-Object LastWriteTime -Descending | Select-Object -First 1 -ExpandProperty FullName
    }
    if (-not $cmake) { throw 'Install CMake 3.24+ and Visual Studio 2022 with Desktop development with C++.' }
    & $cmake -S . -B build -G 'Visual Studio 17 2022' -A x64
    if ($LASTEXITCODE) { throw 'CMake configuration failed.' }
    & $cmake --build build --config Release --parallel -- /verbosity:quiet
    if ($LASTEXITCODE) { throw 'Build failed.' }
    if ($Test -or $TestAll) {
        $ctest = Join-Path (Split-Path $cmake) 'ctest.exe'
        if ($TestAll) { Confirm-ClientTests $ctest }
        & $ctest --test-dir build -C Release --output-on-failure
        if ($LASTEXITCODE) { throw 'Tests failed.' }
    } elseif ($HidDemo) {
        & .\build\Release\puck.exe --hid-demo
    } elseif ($DenonStepDemo) {
        & .\build\Release\puck.exe --denon-step-demo
    } elseif ($DenonDemo) {
        & .\build\Release\puck.exe --denon-demo
    } elseif ($Denon) {
        & .\build\Release\puck.exe --denon
    } elseif ($Observe) {
        & .\build\Release\puck.exe --observe
    } elseif ($NativeDemo) {
        & .\build\Release\puck.exe
    }
} finally {
    Pop-Location
}
