[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidateSet('js','html')][string]$Language,
    [switch]$Check,
    [switch]$Install
)

$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath "$PSScriptRoot/../.."
try {
    . "$PSScriptRoot/setup.ps1"
    Assert-PuckAscii
    Initialize-PuckWebLint

    $packages = 'third_party/web/node_modules'
    $prettier = "$packages/prettier/bin/prettier.cjs"
    $javascript = $Language -eq 'js'
    if ($javascript) {
        $name = 'JavaScript'
        $files = @(Get-PuckSources '*.js','*.mjs','*.cjs')
        $lint = @("$packages/eslint/bin/eslint.js", '--config', 'third_party/web/eslint.config.mjs', '--max-warnings', '0')
    } else {
        $name = 'HTML'
        $files = @(Get-PuckSources '*.html','*.htm')
        $lint = @("$packages/html-validate/bin/html-validate.mjs", '--config', 'tools/lint/html-validate.json')
    }
    Write-Host "Checking $($files.Count) $name files"
    if (-not $Check) {
        if ($javascript) {
            & node @lint --fix -- @files
            if ($LASTEXITCODE -gt 1) { throw 'ESLint could not apply fixes.' }
        }
        & node $prettier --config tools/lint/prettier.json --write --log-level warn -- @files
        if ($LASTEXITCODE) { throw "$name formatting failed." }
    }
    & node $prettier --config tools/lint/prettier.json --check -- @files
    $formatFailed = $LASTEXITCODE
    & node @lint -- @files
    if ($LASTEXITCODE -or $formatFailed) { throw "$name checks failed." }
} finally {
    Pop-Location
}
