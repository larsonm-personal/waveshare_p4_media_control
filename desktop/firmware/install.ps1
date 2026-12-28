# Run as the ordinary desktop user after a successful live firmware build.
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path -LiteralPath "$PSScriptRoot\..\..").Path
if (-not (Test-Path -LiteralPath "$repo\build\emulator\emulator.local.json")) {
    throw 'Build the emulator first with desktop\firmware\build.ps1 -LiveRoom.'
}
$desktop = [Environment]::GetFolderPath('DesktopDirectory')
$shell = New-Object -ComObject WScript.Shell
function Install-PuckShortcut([string]$Name, [string]$Options, [string]$Description) {
    $path = Join-Path $desktop "$Name.lnk"
    $link = $shell.CreateShortcut($path)
    if ((Test-Path -LiteralPath $path) -and $link.WorkingDirectory -ne $repo) {
        throw "A different $Name shortcut already exists."
    }
    $link.TargetPath = "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
    $link.Arguments = ('-WindowStyle Hidden -NoProfile -ExecutionPolicy Bypass -File "{0}\launch.ps1"' -f $PSScriptRoot) + $Options
    $link.WorkingDirectory = $repo
    $link.Description = $Description
    $link.IconLocation = "$env:SystemRoot\System32\shell32.dll,138"
    $link.Save()
    Write-Output "Installed $path"
}
Install-PuckShortcut 'Media Puck' '' 'Open the emulated P4 and its local display'
Install-PuckShortcut 'Media Puck - Share Webmin' ' -Share' 'Share Webmin on this Wi-Fi until stopped or disconnected'
