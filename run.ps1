[CmdletBinding()]
param([switch]$Test, [switch]$TestAll, [switch]$Observe, [switch]$Denon, [switch]$DenonDemo)
if (([int]$Test.IsPresent + [int]$TestAll.IsPresent + [int]$Observe.IsPresent + [int]$Denon.IsPresent + [int]$DenonDemo.IsPresent) -gt 1) {
    throw 'Choose a single mode with -Test, -TestAll, -Observe, -Denon or -DenonDemo.'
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
    }
    foreach ($name in @('scene_settings', 'scene_preview', 'denon_http', 'local_ha') + @($clients.Keys)) {
        $test = $tests | Where-Object { $_.name -eq $name }
        if (-not $test) {
            throw "Missing test $name. See the full test setup in README.md and reconfigure."
        }
        if ($clients.Contains($name)) {
            $module = $clients[$name]
            $python = $test.command[0]
            & $python -B .\tests\check_client.py "modules\$module"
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
    } elseif ($DenonDemo) {
        & .\build\Release\puck.exe --denon-demo
    } elseif ($Denon) {
        & .\build\Release\puck.exe --denon
    } elseif ($Observe) {
        & .\build\Release\puck.exe --observe
    } else {
        & .\build\Release\puck.exe
    }
} finally {
    Pop-Location
}
