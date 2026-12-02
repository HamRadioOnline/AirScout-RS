# Prepares the bench VM for measurements (run elevated, idempotent).
# - Windows Defender real-time exclusion for C:\bench (both programs live there) and for
#   both programs' state folders under AppData (restored before every run)
# - Windows Update paused for 35 days (the maximum the UI offers)
# - power plan "High performance" (Höchstleistung)
# - outbound firewall block for both AirScout executables (no tile/feed/update traffic;
#   loopback is never filtered, so the local feed server still works)
# Prints the resulting state so it can be copied into docs/benchmarks/vm.md.
param(
    [string]$Bench = "C:\bench",
    [string]$Original = "C:\bench\apps\original\AirScout.exe",
    [string]$RsRoot = "C:\bench\apps\rs"
)
$ErrorActionPreference = "Stop"

# Defender: the bench folder plus both programs' state folders, which every run restores
# (otherwise real-time scanning of the restored databases keeps one core busy between runs)
Add-MpPreference -ExclusionPath $Bench, "$env:LOCALAPPDATA\DL2ALF", "$env:APPDATA\airscout\AirScout-RS"
"defender exclusions: " + ((Get-MpPreference).ExclusionPath -join ", ")

# Windows Update pause
$until = (Get-Date).ToUniversalTime().AddDays(35).ToString("yyyy-MM-ddTHH:mm:ssZ")
$from = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
$wu = "HKLM:\SOFTWARE\Microsoft\WindowsUpdate\UX\Settings"
New-Item -Path $wu -Force | Out-Null
foreach ($n in "PauseUpdatesStartTime", "PauseFeatureUpdatesStartTime", "PauseQualityUpdatesStartTime") { Set-ItemProperty $wu $n $from }
foreach ($n in "PauseUpdatesExpiryTime", "PauseFeatureUpdatesEndTime", "PauseQualityUpdatesEndTime") { Set-ItemProperty $wu $n $until }
"windows update paused until $until"

# Power plan: High performance (GUID is fixed on all Windows editions)
powercfg /setactive 8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c
"power plan: " + (powercfg /getactivescheme)

# Firewall. The original registers at www.airscout.eu on every start (MapDlg.cs:783-806) and shows
# a modal error box when that fails, which a real user with internet never sees; owner decision
# 2026-12-02: the original may reach airscout.eu, everything else is blocked for both programs.
# Windows block rules beat allow rules, so the original's block rule covers every address except
# the resolved airscout.eu addresses.
function Complement-Ip([string]$ip) {
    $a = [Net.IPAddress]::Parse($ip)
    $b = $a.GetAddressBytes()
    $v4 = $b.Length -eq 4
    $max = if ($v4) { "255.255.255.255" } else { "ffff:ffff:ffff:ffff:ffff:ffff:ffff:ffff" }
    $min = if ($v4) { "0.0.0.0" } else { "::" }
    $n = [Numerics.BigInteger]::new([byte[]](@($b[($b.Length - 1)..0]) + 0))
    $toIp = { param($v) $bytes = $v.ToByteArray(); $out = New-Object byte[] $b.Length
              for ($i = 0; $i -lt $out.Length -and $i -lt $bytes.Length; $i++) { $out[$out.Length - 1 - $i] = $bytes[$i] }
              ([Net.IPAddress]::new($out)).ToString() }
    @("$min-$(& $toIp ($n - 1))", "$(& $toIp ($n + 1))-$max")
}
$allowed = @(Resolve-DnsName www.airscout.eu | Where-Object { $_.IPAddress } | ForEach-Object { $_.IPAddress })
$v4 = @($allowed | Where-Object { $_ -notmatch ":" })
$v6 = @($allowed | Where-Object { $_ -match ":" })
if ($v4.Count -ne 1 -or $v6.Count -gt 1) { throw "expected one IPv4 (and at most one IPv6) for www.airscout.eu: $($allowed -join ', ')" }
$origRanges = @(Complement-Ip $v4[0])
if ($v6.Count -eq 1) { $origRanges += Complement-Ip $v6[0] } else { $origRanges += "::-ffff:ffff:ffff:ffff:ffff:ffff:ffff:ffff" }
$rs = (Get-ChildItem $RsRoot -Recurse -Filter airscout.exe | Select-Object -First 1).FullName
foreach ($p in @(@{ n = "bench-block-original"; e = $Original; r = $origRanges },
                 @{ n = "bench-block-rs"; e = $rs; r = @("Internet", "Intranet") })) {
    Get-NetFirewallRule -DisplayName $p.n -ErrorAction SilentlyContinue | Remove-NetFirewallRule
    New-NetFirewallRule -DisplayName $p.n -Direction Outbound -Program $p.e -Action Block `
        -RemoteAddress $p.r -Profile Any | Out-Null
    "firewall: $($p.n) blocks outbound for $($p.e) to $($p.r -join ', ')"
}
