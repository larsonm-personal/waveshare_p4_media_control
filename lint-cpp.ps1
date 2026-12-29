# Format and lint by default. -Check is read-only. -Install accepts missing tool downloads.
[CmdletBinding()]
param([switch]$Check, [switch]$Install)

$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath $PSScriptRoot
try {
    . "$PSScriptRoot/tools/lint/setup.ps1"
    Assert-PuckAscii
    $format = Get-PuckLintTool clang-format
    $analyzer = Get-PuckLintTool cppcheck
    $files = @(Get-PuckSources '*.c','*.cc','*.cpp','*.cxx','*.h','*.hh','*.hpp','*.hxx')
    Write-Host "Checking $($files.Count) C/C++ files"
    if ($Check) {
        & $format --style=file --fail-on-incomplete-format --dry-run --Werror @files
    } else {
        & $format --style=file --fail-on-incomplete-format -i @files
    }
    $formatFailed = $LASTEXITCODE

    # Analyze headers through their translation units, so types and build macros are in scope.
    $units = @($files | Where-Object { $_ -match '\.(c|cc|cpp|cxx)$' })
    $includes = @(
        'src', 'desktop', 'adapters', 'hardware/main', 'desktop/config', 'src/tests',
        'src/tests/esp_idf', 'modules/denon/include', 'modules/denon/tests',
        'modules/denon/tests/esp_idf', 'modules/device_secret', 'modules/firmware_update',
        'modules/ha_discovery', 'modules/ha_enrollment', 'modules/ha_observer', 'modules/hid_remote',
        'modules/hid_remote/hid_input', 'modules/hid_remote/hid_player', 'modules/hid_sim',
        'modules/image_remote', 'modules/ir_picker', 'modules/live_room', 'modules/local_admin', 'modules/page_config',
        'modules/room_config', 'modules/room_sim', 'modules/sequencer', 'modules/switch_plan', 'modules/ui_volume',
        'modules/wheel_files', 'modules/wifi_settings', 'tests/denon_display',
        'tests/denon_display/step', 'tests/hid_display', 'tests/board'
    ) | ForEach-Object { "-I$_" }
    $checks = @(
        '--quiet','--std=c++20','--std=c11','--include=tools/lint/cppcheck.h','--inline-suppr',
        '--check-level=exhaustive','--enable=warning,style,performance,portability','--inconclusive',
        '--error-exitcode=1','--template=gcc','-j','6'
    )
    # These two translation units intentionally reject the wrong target.
    # Match their actual CMake profiles and keep both guards in the build.
    $profiles = @{
        'hardware/main/physical/graphics.c' = @('-DPUCK_BOARD_RELEASE=1')
        'tests/migration/timing.cpp' = @('-DPUCK_EMULATOR=1', '-DPUCK_TIMING=1')
    }
    $common = @($units | Where-Object { -not $profiles.ContainsKey($_) })
    & $analyzer @checks @includes @common
    $failed = $LASTEXITCODE -ne 0
    foreach ($file in $profiles.Keys) {
        $flags = $profiles[$file]
        & $analyzer @checks @includes @flags $file
        if ($LASTEXITCODE) { $failed = $true }
    }
    if ($failed -or $formatFailed) { throw 'C/C++ checks failed.' }
} finally {
    Pop-Location
}
