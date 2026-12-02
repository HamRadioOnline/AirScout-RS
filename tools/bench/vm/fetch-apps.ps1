# Downloads both programs into C:\bench\apps\dl, checks AirScout-RS against the release SHA256SUMS,
# unpacks them, and prints every SHA-256 (for docs/benchmarks/apps.md).
$ErrorActionPreference = "Stop"
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$dl = "C:\bench\apps\dl"; New-Item -ItemType Directory -Force $dl | Out-Null
$rel = "https://github.com/hamradioonline/AirScout-RS/releases/download/v1.4.5.1.003"
$files = @{
  "AirScout_V1_4_5_1.zip" = "http://airscout.eu/downloads/AirScout_V1_4_5_1.zip"   # airscout.eu serves no working HTTPS
  "AirScout-RS-v1.4.5.1.003-windows-x86_64.zip" = "$rel/AirScout-RS-v1.4.5.1.003-windows-x86_64.zip"
  "AirScout-RS-v1.4.5.1.003-windows-x86_64.msi" = "$rel/AirScout-RS-v1.4.5.1.003-windows-x86_64.msi"
  "SHA256SUMS" = "$rel/SHA256SUMS"
}
foreach ($n in $files.Keys) { if (-not (Test-Path "$dl\$n")) { Invoke-WebRequest $files[$n] -OutFile "$dl\$n" -UseBasicParsing } }
$sums = @{}; Get-Content "$dl\SHA256SUMS" | ForEach-Object { $p = $_ -split '\s+\*?'; $sums[$p[1]] = $p[0].ToLower() }
foreach ($n in $files.Keys | Where-Object { $_ -ne "SHA256SUMS" } | Sort-Object) {
  $h = (Get-FileHash "$dl\$n" -Algorithm SHA256).Hash.ToLower()
  $size = (Get-Item "$dl\$n").Length
  $chk = if ($sums.ContainsKey($n)) { if ($sums[$n] -eq $h) { "matches release SHA256SUMS" } else { throw "SHA mismatch $n" } } else { "no published checksum" }
  "| $n | $size | $h | $chk |"
}
foreach ($p in @(@("AirScout_V1_4_5_1.zip","C:\bench\apps\original"), @("AirScout-RS-v1.4.5.1.003-windows-x86_64.zip","C:\bench\apps\rs"))) {
  if (-not (Test-Path $p[1])) { Expand-Archive "$dl\$($p[0])" -DestinationPath $p[1] }
}
Get-ChildItem C:\bench\apps\original, C:\bench\apps\rs | Select-Object FullName | Out-String
