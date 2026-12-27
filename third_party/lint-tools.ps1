# Installation for the root lint scripts. Run with the repo as the working directory.
$lintPins = Get-Content -LiteralPath "$PSScriptRoot/versions.json" -Raw | ConvertFrom-Json

function Get-PuckLintTool([string]$Name) {
    $venv = Join-Path $PWD 'build/lint'
    $bin = if ($env:OS -eq 'Windows_NT') { 'Scripts' } else { 'bin' }
    $suffix = if ($env:OS -eq 'Windows_NT') { '.exe' } else { '' }
    $python = Join-Path "$venv/$bin" "python$suffix"
    $local = Join-Path "$venv/$bin" "$Name$suffix"
    $version = $lintPins.python.$Name
    if (-not $version) { throw "Missing $Name in third_party/versions.json." }
    # Cppcheck's PyPI wrapper and the bundled executable have different version numbers.
    if ((Test-Path -LiteralPath $python) -and (Test-Path -LiteralPath $local)) {
        $installed = & $python -c 'import importlib.metadata as m, sys; print(m.version(sys.argv[1]))' $Name
        if ($LASTEXITCODE -eq 0 -and $installed -eq $version) { return $local }
    }
    $package = "$Name==$version"
    if (-not $Install) {
        if ($Check) { throw "Missing or outdated $Name. Run again with -Install to install $package under build/lint." }
        $answer = Read-Host "Download $package from PyPI and install it under build/lint? [y/N]"
        if ($answer -notin 'y','yes') { throw "$Name is required for this check." }
    }
    if (-not (Test-Path -LiteralPath $python)) {
        $base = Get-Command python,python3,py -CommandType Application -ErrorAction SilentlyContinue |
            Select-Object -First 1
        if (-not $base) { throw 'Install Python 3.11 or later with venv and pip first.' }
        & $base.Source -m venv $venv | Out-Host
        if ($LASTEXITCODE) { throw 'Could not create build/lint.' }
    }
    & $python -m pip install --disable-pip-version-check --only-binary=:all: $package | Out-Host
    if ($LASTEXITCODE -or -not (Test-Path -LiteralPath $local)) { throw "Could not install $package." }
    return $local
}

function Invoke-PuckNpm {
    $manager = Get-Command npm,pnpm -CommandType Application -ErrorAction SilentlyContinue |
        Select-Object -First 1
    if (-not $manager) { throw 'Install npm or pnpm with Node.js first.' }
    if ($manager.Name -like 'pnpm*') {
        # Some Node distributions bundle pnpm alone. Use npm for the same lockfile.
        & $manager.Source "--package=npm@$($lintPins.npm.npm)" dlx npm @args
    } else {
        & $manager.Source @args
    }
    if ($LASTEXITCODE) { throw 'npm failed. Check the output above.' }
}

function Initialize-PuckWebLint {
    $node = Get-Command node -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $node) { throw 'Install Node.js with npm first.' }
    $version = [version](& $node.Source -p 'process.versions.node')
    if ($version -lt [version]'24.8.0' -and ($version.Major -ne 22 -or $version.Minor -lt 22)) {
        throw "Web checks need Node.js 22.22+ on the 22.x line or 24.8+. Found $version."
    }

    Push-Location -LiteralPath "$PSScriptRoot/web"
    try {
        $stamp = 'node_modules/.puck-lint'
        $hash = (Get-FileHash package.json,package-lock.json).Hash -join '-'
        if ((Test-Path -LiteralPath $stamp) -and (Get-Content -LiteralPath $stamp) -eq $hash -and
            (Test-Path 'node_modules/prettier/bin/prettier.cjs') -and
            (Test-Path 'node_modules/eslint/bin/eslint.js') -and
            (Test-Path 'node_modules/html-validate/bin/html-validate.mjs')) { return }

        if (-not $Install) {
            if ($Check) { throw 'Missing or outdated web tools. Run again with -Install.' }
            $answer = Read-Host 'Download locked ESLint, html-validate and Prettier packages under third_party/web? [y/N]'
            if ($answer -notin 'y','yes') { throw 'Web checks require the local npm packages.' }
        }
        Invoke-PuckNpm ci --include=dev --ignore-scripts --engine-strict --no-audit --no-fund
        Set-Content -LiteralPath $stamp -Value $hash -Encoding ascii
    } finally {
        Pop-Location
    }
}
