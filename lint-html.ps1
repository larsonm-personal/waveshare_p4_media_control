# Format and lint by default. -Check is read-only. -Install accepts missing tool downloads.
[CmdletBinding()]
param([switch]$Check, [switch]$Install)

& "$PSScriptRoot/tools/lint/web.ps1" -Language html @PSBoundParameters
