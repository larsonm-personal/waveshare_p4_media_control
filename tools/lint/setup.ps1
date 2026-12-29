. "$PSScriptRoot/../../third_party/lint-tools.ps1"

function Assert-PuckAscii {
    $patterns = @(
        '*.md', '*.markdown', '*.c', '*.cc', '*.cpp', '*.cxx', '*.rs', '*.h', '*.hh', '*.hpp', '*.hxx',
        '*.py', '*.pyw', '*.pyi', '*.js', '*.mjs', '*.cjs', '*.html', '*.htm', '*.css', '*.ps1', '*.sh',
        'CMakeLists.txt', '*/CMakeLists.txt', '*.cmake', '*.in', '*.json', '*.jsonc', '*.jsonl', '*.yaml', '*.yml', '*.toml'
    )
    # git grep returns 1 when it finds no matches.
    git grep --untracked -I -l -P '[^\x00-\x7f]' -- @patterns
    if ($LASTEXITCODE -eq 0) { throw 'Use ASCII only in Markdown and source files listed above.' }
    if ($LASTEXITCODE -ne 1) { throw 'Could not check source files for non-ASCII characters.' }
}

function Get-PuckSources([string[]]$Patterns) {
    # Include work in progress. Skip tracked deletions, ignored builds and virtual environments.
    $files = git -c core.quotepath=false ls-files --cached --others --exclude-standard -- $Patterns
    if ($LASTEXITCODE) { throw 'Could not enumerate project files with Git.' }
    $source = $files | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } | Sort-Object -Unique
    if (-not $source) { throw 'No source files found.' }
    return $source
}
