# Format and lint by default. -Check is read-only. -Install accepts missing tool downloads.
[CmdletBinding()]
param([switch]$Check, [switch]$Install)

$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath $PSScriptRoot
try {
    . "$PSScriptRoot/tools/lint/setup.ps1"
    Assert-PuckAscii
    $ruff = Get-PuckLintTool ruff
    $files = @(Get-PuckSources '*.py','*.pyw','*.pyi')
    Write-Host "Checking $($files.Count) Python files"
    if (-not $Check) {
        & $ruff check --fix-only -- $files
        if ($LASTEXITCODE) { throw 'Ruff could not apply safe fixes.' }
        & $ruff format -- $files
        if ($LASTEXITCODE) { throw 'Ruff formatting failed.' }
    }
    & $ruff format --check -- $files
    $formatFailed = $LASTEXITCODE
    & $ruff check -- $files
    if ($LASTEXITCODE -or $formatFailed) { throw 'Python checks failed.' }
} finally {
    Pop-Location
}
