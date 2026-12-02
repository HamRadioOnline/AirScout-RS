# Builds tools/bench-harness for net48 and net8.0 (Release) and runs the self test and a --quick
# pass on both runtimes (plan Task 2 Step 4). Windows PowerShell 5.1 on the bench VM.
# Usage: run.ps1 [-Root C:\bench\src] [-OutDir C:\bench\out-harness] [-Full] [-KeepGoing]
#   -Full runs the full protocol instead of --quick.
#   -KeepGoing passes --keep-going (diagnostics: time a function that failed validation, rows
#   get status invalid, exit code stays 2).
param(
    [string]$Root = "",
    [string]$OutDir = "C:\bench\out-harness",
    [string]$Dotnet = "C:\bench\tools\dotnet\dotnet.exe",
    [switch]$Full,
    [switch]$KeepGoing
)
$ErrorActionPreference = "Stop"
if (-not $Root) {
    if ($PSScriptRoot) { $Root = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path } else { $Root = "C:\bench\src" }
}
$proj = Join-Path $Root "tools\bench-harness"

# Keep every build and NuGet cache inside the source tree (nothing under the user profile).
$env:DOTNET_CLI_TELEMETRY_OPTOUT = "1"
$env:DOTNET_NOLOGO = "1"
$env:DOTNET_SKIP_FIRST_TIME_EXPERIENCE = "1"
$env:DOTNET_CLI_HOME = Join-Path $Root ".dotnet-home"
$env:NUGET_PACKAGES = Join-Path $Root ".nuget\packages"
$env:NUGET_HTTP_CACHE_PATH = Join-Path $Root ".nuget\http-cache"
$env:NUGET_PLUGINS_CACHE_PATH = Join-Path $Root ".nuget\plugins-cache"
$env:TEMP = Join-Path $Root ".tmp"
$env:TMP = $env:TEMP
$env:AIRSCOUT_UPSTREAM = Join-Path $Root "target\upstream\AirScout"
foreach ($d in @($env:DOTNET_CLI_HOME, $env:TEMP, $OutDir)) { New-Item -ItemType Directory -Force $d | Out-Null }

& $Dotnet build (Join-Path $proj "BenchHarness.csproj") -c Release -nologo -v minimal
if ($LASTEXITCODE -ne 0) { throw "build failed ($LASTEXITCODE)" }

$mode = @("--quick")
$suffix = "-quick"
if ($Full) { $mode = @(); $suffix = "" }
if ($KeepGoing) { $mode += "--keep-going" }
$failed = 0
foreach ($tfm in @("net48", "net8.0")) {
    $rt = $tfm -replace "\.0$", ""
    # net48: the .exe; net8: the .dll through the SDK's dotnet host (no machine-wide runtime)
    if ($tfm -eq "net48") { $cmd = Join-Path $proj "bin\Release\$tfm\BenchHarness.exe"; $pre = @() }
    else { $cmd = $Dotnet; $pre = @(Join-Path $proj "bin\Release\$tfm\BenchHarness.dll") }
    & $cmd @pre --self-test
    if ($LASTEXITCODE -ne 0) { Write-Output "$rt self-test exit $LASTEXITCODE"; $failed++; continue }
    $csv = Join-Path $OutDir "compute-csharp-$rt$suffix.csv"
    & $cmd @pre @mode --repo $Root --out $csv --work (Join-Path $OutDir "work-$rt")
    $code = $LASTEXITCODE
    Write-Output "$rt exit $code -> $csv"
    if ($code -ne 0) { $failed++ }
}
if ($failed -ne 0) { exit 2 }
exit 0
