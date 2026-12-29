# Keep code and lint on the same toolchain. Never change the user's default.
[CmdletBinding()]
param([switch]$Check, [switch]$Install)

$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath $PSScriptRoot
try {
    . "$PSScriptRoot/tools/lint/setup.ps1"
    Assert-PuckAscii
    if (-not (Get-Command rustup -CommandType Application -ErrorAction SilentlyContinue)) {
        throw 'Install rustup first. See rust/README.md.'
    }
    Set-Location -LiteralPath "$PSScriptRoot/rust"
    $toolchain = & python -B -c "import json, tomllib; print(json.dumps(tomllib.load(open('rust-toolchain.toml', 'rb'))['toolchain']))"
    if ($LASTEXITCODE) { throw 'Cannot read rust-toolchain.toml with Python 3.11+.' }
    $pin = $toolchain | ConvertFrom-Json
    if ($Install) {
        & rustup toolchain install $pin.channel --profile $pin.profile --component ($pin.components -join ',') --target ($pin.targets -join ',') --no-self-update
        if ($LASTEXITCODE) { throw 'Failed to install the pinned Rust toolchain.' }
    }
    # Explicit rustup run prevents automatic installation in check mode.
    Write-Host "Checking Rust workspace with $($pin.channel)"
    $format = @('fmt', '--all')
    if ($Check) { $format += '--check' }
    & rustup run $pin.channel cargo @format
    if ($LASTEXITCODE) { throw 'Rust formatting failed. See rust/README.md for required components.' }
    & rustup run $pin.channel cargo clippy --workspace --locked --offline --all-targets -- -D warnings
    if ($LASTEXITCODE) { throw 'Rust workspace checks failed.' }
} finally {
    Pop-Location
}
