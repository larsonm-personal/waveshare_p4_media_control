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
    $checks = @(
        '--quiet','--std=c++20','--std=c11','--include=tools/lint/cppcheck.h','--inline-suppr',
        '--check-level=exhaustive','--enable=warning,style,performance,portability','--inconclusive',
        '--error-exitcode=1','--template=gcc','-j','6'
    )
    # Exercise the same build guards as the board, radio and recovery targets.
    $profiles = @{
        'hardware/main/physical/graphics.c' = @('-DPUCK_BOARD_RELEASE=1')
        'rust/bridge/station.c' = @('-DPUCK_BOARD_RELEASE=1', '-DCONFIG_LWIP_DHCP_GET_NTP_SRV=1')
        'rust/bridge/http.c' = @('-DPUCK_BOARD_RELEASE=1', '-DCONFIG_MBEDTLS_HAVE_TIME_DATE=1')
        'tests/standalone/trial/adapter.c' = @('-DPUCK_EMULATOR=1', '-DPUCK_NETWORK_TRIAL=1')
        'modules/hid_remote/tests/extconn/main/check.c' = @(
            '-DCONFIG_ESP_EXT_CONN_BT_ENABLE=1', '-DCONFIG_ESP_EXT_CONN_WIFI_ENABLE=1'
        )
    }
    $common = @($units | Where-Object { -not $profiles.ContainsKey($_) })
    & $analyzer @checks @common
    $failed = $LASTEXITCODE -ne 0
    foreach ($file in $profiles.Keys) {
        $flags = $profiles[$file]
        & $analyzer @checks @flags $file
        if ($LASTEXITCODE) { $failed = $true }
    }
    if ($failed -or $formatFailed) { throw 'C/C++ checks failed.' }
} finally {
    Pop-Location
}
