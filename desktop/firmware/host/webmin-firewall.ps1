# Only this script asks for elevation. Never run the simulator as administrator.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][int]$ServerId,
    [Parameter(Mandatory)][ipaddress]$Address,
    [Parameter(Mandatory)][ValidateRange(8,30)][int]$Prefix,
    [switch]$Request,
    [switch]$Preview,
    [guid]$Session = [guid]::NewGuid()
)
$ErrorActionPreference = 'Stop'
$port = 18443
$name = "MediaPuck-Webmin-$Session"
if ($Request) {
    $ready = [Threading.EventWaitHandle]::new($false, 'ManualReset', "Local\$name")
    try {
        $arguments = @('-NoProfile','-ExecutionPolicy','Bypass','-File',('"{0}"' -f $PSCommandPath),
            '-ServerId',$ServerId,'-Address',$Address.IPAddressToString,'-Prefix',$Prefix,'-Session',$Session)
        $helper = Start-Process -FilePath "$PSHOME\powershell.exe" -ArgumentList $arguments `
            -WindowStyle Hidden -Verb RunAs -PassThru
        for ($i = 0; $i -lt 120; ++$i) {
            if ($ready.WaitOne(250)) { exit 0 }
            if ($helper.HasExited) { break }
        }
        throw 'Firewall helper failed to start.'
    } finally { $ready.Dispose() }
}

$wifi = & "$PSScriptRoot\wifi.ps1" | ConvertFrom-Json
if ($wifi.ip -ne $Address.IPAddressToString -or $wifi.prefix -ne $Prefix -or
    $wifi.category -notin @('Private','Public')) { throw 'Wi-Fi changed.' }
$server = Get-Process -Id $ServerId
$repo = (Resolve-Path "$PSScriptRoot\..\..\..").Path
$settings = Get-Content -Raw -LiteralPath "$repo\build\emulator\emulator.local.json" | ConvertFrom-Json
if ($server.Path -ne $settings.node -or $server.Name -ne "node") { throw "Unexpected emulator process." }
$command = (Get-CimInstance -ClassName Win32_Process -Filter "ProcessId=$ServerId").CommandLine
if (-not $command.Contains("$PSScriptRoot\main.mjs")) { throw "Not the Media Puck host." }
$bytes = $Address.GetAddressBytes()
for ($i = $Prefix; $i -lt 32; ++$i) {
    $index = $i -shr 3
    $bytes[$index] = $bytes[$index] -band (-bnot (128 -shr ($i % 8)))
}
$rule = @{
    Name = $name
    DisplayName = "Media Puck Webmin (while sharing)"
    Program = $server.Path
    Direction = 'Inbound'
    Action = 'Allow'
    Profile = $wifi.category
    Protocol = 'TCP'
    LocalPort = $port
    LocalAddress = $wifi.ip
    RemoteAddress = "$($bytes -join '.')/$Prefix"
    InterfaceAlias = (Get-NetAdapter -InterfaceIndex $wifi.index).Name
    EdgeTraversalPolicy = 'Block'
}
if ($Preview) { [pscustomobject]$rule; exit 0 }

$ready = [Threading.EventWaitHandle]::OpenExisting("Local\$name")
$added = $false
try {
    New-NetFirewallRule @rule | Out-Null
    $added = $true
    [void]$ready.Set()
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $listened = $false
    while (-not $server.HasExited) {
        Start-Sleep -Seconds 2
        $listener = Get-NetTCPConnection -State Listen -LocalPort $port -LocalAddress $wifi.ip `
            -OwningProcess $ServerId -ErrorAction SilentlyContinue
        if ($listener) { $listened = $true }
        elseif ($listened -or $clock.Elapsed.TotalSeconds -gt 30) { break }
    }
} finally {
    if ($added) { Remove-NetFirewallRule -Name $name }
    $ready.Dispose()
}
