# Run as the interactive user. Elevation belongs to the temporary firewall helper only.
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path "$PSScriptRoot\..\..").Path
$python = "$PSScriptRoot\.venv\Scripts\pythonw.exe"
$entry = "$PSScriptRoot\server.py"
foreach ($file in @($python, $entry, "$repo\build\Release\puck_receiver.exe", "$repo\hardware\build-live\board-merged.bin", "$repo\build\desktop\room_pc\emulator.local.json", "$repo\build\Release\puck_usb.exe", "$repo\build\Release\puck_remote_check.exe")) {
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { throw "Missing $file. See desktop\room_pc\README.md." }
}
$desktop = [Environment]::GetFolderPath('DesktopDirectory')
$shell = New-Object -ComObject WScript.Shell

function Install-PuckShortcut([string]$Name, [string]$Options, [string]$Description) {
    $path = Join-Path $desktop "$Name.lnk"
    $link = $shell.CreateShortcut($path)
    $arguments = ('-B "{0}"' -f $entry) + $Options
    if ((Test-Path -LiteralPath $path) -and ($link.WorkingDirectory -ne $repo -or $link.Arguments -ne $arguments)) {
        throw "A different $Name shortcut already exists."
    }
    $link.TargetPath = $python
    $link.Arguments = $arguments
    $link.WorkingDirectory = $repo
    $link.Description = $Description
    $link.IconLocation = "$env:SystemRoot\System32\shell32.dll,138"
    $link.Save()
    Write-Output "Installed $path"
}

Install-PuckShortcut 'Media Puck' '' 'Control your Denon, LG TV and Shield'
Install-PuckShortcut 'Media Puck - Share Webmin' ' --share' 'Share Webmin on this Wi-Fi until stopped or disconnected'
