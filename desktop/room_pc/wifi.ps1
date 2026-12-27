# Read exactly one Wi-Fi connection. A Windows network profile name may
# have a numeric suffix, so use the SSID of the matching wireless adapter.
param([switch]$Watch)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$networkInfo = [Windows.Networking.Connectivity.NetworkInformation,Windows.Networking.Connectivity,ContentType=WindowsRuntime]

function Get-PuckWifi {
    $profiles = @($networkInfo::GetConnectionProfiles() | Where-Object {
        $_.IsWlanConnectionProfile -and $_.GetNetworkConnectivityLevel() -ne 'None'
    })
    if ($profiles.Count -ne 1) { throw 'Connect one Wi-Fi adapter.' }
    $wlan = $profiles[0]
    $adapters = @(Get-NetAdapter -Physical | Where-Object {
        $_.Status -eq 'Up' -and [guid]$_.InterfaceGuid -eq $wlan.NetworkAdapter.NetworkAdapterId
    })
    if ($adapters.Count -ne 1) { throw 'Cannot identify Wi-Fi adapter.' }
    $index = $adapters[0].ifIndex
    $ips = @(Get-NetIPAddress -InterfaceIndex $index -AddressFamily IPv4 |
        Where-Object { $_.AddressState -eq 'Preferred' -and -not $_.SkipAsSource })
    if ($ips.Count -ne 1) { throw 'Choose one Wi-Fi IPv4 address.' }
    try { $bars = $wlan.GetSignalBars() } catch { $bars = $null }
    [ordered]@{
        ssid = $wlan.WlanConnectionProfileDetails.GetConnectedSsid()
        bars = $bars
        index = $index
        ip = $ips[0].IPAddress
        prefix = $ips[0].PrefixLength
        category = (Get-NetConnectionProfile -InterfaceIndex $index).NetworkCategory.ToString()
    } | ConvertTo-Json -Compress
}

if ($Watch) {
    # The unelevated server asks for a fresh reading on each pass. Closing
    # its input pipe also ends this process if the server exits unexpectedly.
    while ([Console]::ReadLine() -eq 'check') {
        [Console]::WriteLine((Get-PuckWifi))
    }
} else {
    Get-PuckWifi
}
