# Benchmark orchestrator on the bench VM (plan Task 5, docs/benchmarks/protocol.md).
# Windows PowerShell 5.1. Must run in the console session of user `bench`, so start it through
# start-interactive.ps1 (tools/bench/run-on-vm.sh does that from the Mac).
#
# Usage: run-bench.ps1 -Phase <compute|startup|load|sizes|all> [-Out C:\bench\results]
#                      [-DryRun] [-Pilot] [-Quick] [-Only <case>]
#   -DryRun  prints the session ids, the run list, restores and commands; launches nothing,
#            kills nothing, restores nothing, writes no result rows.
#   -Pilot   writes to <Out>\pilot, does 2 runs per side and cell (startup, load) and sets
#            note=pilot on every row it writes (the original notes go to run.log), so
#            report.py never counts pilot rows.
#   -Quick   (test only) passes --quick to the compute producers; without -Pilot the output
#            goes to <Out>\quick, so quick rows never land in the results folder.
#   -Only    (test only) passes --only <case> to the compute producers.
#
# Outputs in <Out>: run.log (timestamped steps), compute-<runtime>.csv (rust, rust-1t, net48,
# net8), startup.csv, load.csv, sizes.csv. Every producer call writes its own file in parts\;
# the orchestrator checks the rows and appends them to the phase CSV. When a run is replaced,
# its ok rows get status `replaced` (all rows stay in the CSV).
param(
    [Parameter(Mandatory)][ValidateSet("compute", "startup", "load", "sizes", "all")][string]$Phase,
    [string]$Out = "C:\bench\results",
    [switch]$DryRun,
    [switch]$Pilot,
    [switch]$Quick,
    [string]$Only = ""
)
$ErrorActionPreference = "Stop"
Set-StrictMode -Version 2

# ---- fixed locations -----------------------------------------------------------------------
$Bench = "C:\bench"
$Protocol = Join-Path $Bench "protocol.md"
$ProtocolCopies = @("$Bench\src\docs\benchmarks\protocol.md", "$Bench\rs\docs\benchmarks\protocol.md")
$RustRoot = "$Bench\rs"
$RustBench = "$RustRoot\target\release\as-bench.exe"
$SrcRoot = "$Bench\src"
$Dotnet = "$Bench\tools\dotnet\dotnet.exe"
$HarnessBin = "$SrcRoot\tools\bench-harness\bin\Release"
$Net48Exe = "$HarnessBin\net48\BenchHarness.exe"
$Net8Dll = "$HarnessBin\net8.0\BenchHarness.dll"
$HarnessWork = "$Bench\work"
$Driver = "$Bench\out-driver\bench-driver.exe"
$Apps = "$Bench\apps"
$Header = "protocol_sha256,metric,side,runtime,case,level,run,sample,value,unit,status,note"
$HeaderCols = $Header -split ","
$Cases = @("propagation_path", "propagation_horizon", "elevation_path", "nearest_planes", "adsb_decoder", "elevation_tilegen")
$Levels = @(100, 1000, 5000)
$MaxReplacements = 3
$StartupRuns = 20
$LoadRuns = 5
if ($Pilot) { $Out = Join-Path $Out "pilot"; $StartupRuns = 2; $LoadRuns = 2 }
elseif ($Quick) { $Out = Join-Path $Out "quick" }

$Metrics = @{
    startup = @(@("startup_t1", "ms"), @("startup_t2", "ms"), @("ram_private_idle", "bytes"), @("ram_peak_idle", "bytes"))
    load    = @(@("cpu_core_pct", "pct"), @("cpu_all_pct", "pct"), @("ram_private_load", "bytes"), @("ram_peak_load", "bytes"))
}
$Utf8 = New-Object System.Text.UTF8Encoding($false)

New-Item -ItemType Directory -Force $Out | Out-Null
$Log = Join-Path $Out "run.log"

function Write-Log([string]$msg) {
    $line = (Get-Date).ToString("yyyy-MM-dd HH:mm:ss.fff", [Globalization.CultureInfo]::InvariantCulture) + "  " + $msg
    [IO.File]::AppendAllText($Log, $line + "`r`n", $Utf8)
    # Write-Host, not Write-Output: functions below return values through the output stream
    Write-Host $line
}

Add-Type -TypeDefinition @"
using System.Runtime.InteropServices;
public static class BenchNative {
    [DllImport("kernel32.dll")] public static extern uint WTSGetActiveConsoleSessionId();
    [DllImport("kernel32.dll")] public static extern bool GetSystemTimes(out long idle, out long kernel, out long user);
}
"@

# ---- helpers -------------------------------------------------------------------------------

# Run a native program, log its stdout and stderr, return its exit code. A missing exit code
# (program did not start) is returned as 9999, a failure for every caller.
function Invoke-Native([string]$exe, [string[]]$argv, [string]$cwd = "") {
    Write-Log ("exec: `"$exe`" " + ($argv -join " ") + $(if ($cwd) { "   (cwd $cwd)" } else { "" }))
    $eap = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    if ($cwd) { Push-Location $cwd }
    $global:LASTEXITCODE = $null
    $code = $null
    try {
        & $exe @argv 2>&1 | ForEach-Object { Write-Log ("    | " + "$_") }
        $code = $global:LASTEXITCODE
    } catch {
        Write-Log "    | $($_.Exception.Message)"
    } finally {
        if ($cwd) { Pop-Location }
        $ErrorActionPreference = $eap
    }
    if ($null -eq $code) { Write-Log "no exit code (treated as failure 9999)"; return 9999 }
    Write-Log "exit code $code"
    return [int]$code
}

function Get-Sha([string]$path) {
    if (-not (Test-Path $path)) { return "missing" }
    return (Get-FileHash -Algorithm SHA256 $path).Hash.ToLowerInvariant()
}

# Total CPU busy percent over one second, from GetSystemTimes (kernel time includes idle).
function Get-CpuBusy {
    $i0 = 0L; $k0 = 0L; $u0 = 0L; $i1 = 0L; $k1 = 0L; $u1 = 0L
    [void][BenchNative]::GetSystemTimes([ref]$i0, [ref]$k0, [ref]$u0)
    Start-Sleep -Milliseconds 1000
    [void][BenchNative]::GetSystemTimes([ref]$i1, [ref]$k1, [ref]$u1)
    $total = ($k1 - $k0) + ($u1 - $u0)
    if ($total -le 0) { return 0.0 }
    return [math]::Round(100.0 * ($total - ($i1 - $i0)) / $total, 1)
}

# Wait until total CPU < 5 % for 10 consecutive seconds, at most 120 s.
function Wait-Idle {
    $sw = [Diagnostics.Stopwatch]::StartNew()
    $calm = 0; $last = @()
    while ($sw.Elapsed.TotalSeconds -lt 120) {
        $b = Get-CpuBusy
        $last = @($last + $b | Select-Object -Last 10)
        if ($b -lt 5) { $calm++ } else { $calm = 0 }
        if ($calm -ge 10) {
            Write-Log ("cpu idle reached after {0:0} s (last 10 s: {1} %)" -f $sw.Elapsed.TotalSeconds, ($last -join " "))
            return
        }
    }
    Write-Log ("WARNING cpu idle NOT reached within 120 s (last 10 s: {0} %); continuing" -f ($last -join " "))
}

function Stop-Leftovers {
    $ps = @(Get-Process -Name "AirScout*" -ErrorAction SilentlyContinue)
    if ($ps.Count -eq 0) { Write-Log "no leftover AirScout* processes"; return }
    foreach ($p in $ps) {
        $desc = "$($p.ProcessName) pid $($p.Id) session $($p.SessionId)"
        if ($DryRun) { Write-Log "dry run: leftover $desc (a real run would kill it)"; continue }
        Write-Log "killing leftover $desc"
        Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
    }
    if (-not $DryRun) { Start-Sleep -Seconds 2 }
}

# Directories a /MIR restore must never target (or be a parent of).
$Protected = @($env:SystemDrive + "\", $env:USERPROFILE, $env:APPDATA, $env:LOCALAPPDATA, $env:ProgramData,
    $env:ProgramFiles, ${env:ProgramFiles(x86)}, $env:windir, $Bench, $Apps, "$Apps\prepared") |
    Where-Object { $_ } | ForEach-Object { $_.TrimEnd("\").ToLowerInvariant() }

function Get-RestoreEntries([string]$side) {
    $dir = "$Apps\prepared\$side"
    $json = Join-Path $dir "restore.json"
    if (-not (Test-Path $json)) { return $null }
    $raw = Get-Content -Raw $json
    if ($null -eq $raw -or $raw.Trim() -eq "") { throw "restore.json ($side) is empty: $json" }
    $parsed = $raw | ConvertFrom-Json
    if ($null -eq $parsed -or @($parsed).Count -eq 0) { throw "restore.json ($side) has no entries (null or []): $json" }
    $list = @()
    foreach ($e in @($parsed)) {
        if ($null -eq $e -or -not ($e.PSObject.Properties.Name -contains "from") -or -not ($e.PSObject.Properties.Name -contains "to") -or -not $e.from -or -not $e.to) {
            throw "restore.json ($side): every entry needs non-empty 'from' and 'to': $json"
        }
        if ([IO.Path]::IsPathRooted([string]$e.from) -or ([string]$e.from).Contains("..")) { throw "restore.json ($side): 'from' must be a subfolder: $($e.from)" }
        $from = Join-Path $dir $e.from
        $to = [Environment]::ExpandEnvironmentVariables([string]$e.to).TrimEnd("\")
        if (-not [IO.Path]::IsPathRooted($to)) { throw "restore.json ($side): 'to' is not absolute: $to" }
        $toFull = [IO.Path]::GetFullPath($to).TrimEnd("\").ToLowerInvariant()
        foreach ($p in $Protected) {
            if ($toFull -eq $p -or $p.StartsWith($toFull + "\")) { throw "restore.json ($side): refusing to mirror onto protected dir $to" }
        }
        $data = $false
        if ($e.PSObject.Properties.Name -contains "firstrun_data") { $data = [bool]$e.firstrun_data }
        $list += [pscustomobject]@{ From = $from; To = $to; FirstrunData = $data }
    }
    return , $list
}

function Restore-Prepared([string]$side) {
    $entries = $Restore[$side]
    if ($null -eq $entries) {
        if ($DryRun) { Write-Log "dry run: restore $side SKIPPED: $Apps\prepared\$side\restore.json missing (a real run aborts)"; return }
        throw "restore.json for $side missing"
    }
    foreach ($e in $entries) {
        if ($DryRun) { Write-Log "dry run: restore $side robocopy `"$($e.From)`" `"$($e.To)`" /MIR /XJ"; continue }
        if (-not (Test-Path $e.From)) { throw "restore source missing: $($e.From)" }
        $code = Invoke-Native "robocopy.exe" @($e.From, $e.To, "/MIR", "/XJ", "/NFL", "/NDL", "/NJH", "/NJS", "/R:1", "/W:1")
        if ($code -ge 8) { throw "robocopy failed ($code): $($e.From) -> $($e.To)" }
    }
}

# RFC 4180 field / row in header order.
function Format-Field([string]$f) {
    if ($f.IndexOfAny([char[]]@(',', '"', "`n", "`r")) -ge 0) { return '"' + $f.Replace('"', '""') + '"' }
    return $f
}
function Format-Row($r) { return (($HeaderCols | ForEach-Object { Format-Field ([string]$r.$_) }) -join ",") }

# Rows of a producer part file (header checked), as objects with string fields.
function Read-Part([string]$path) {
    if (-not (Test-Path $path)) { return , @() }
    $lines = @(Get-Content -Encoding UTF8 $path | Where-Object { $_ -ne "" })
    if ($lines.Count -eq 0) { return , @() }
    if ($lines[0] -ne $Header) { throw "bad CSV header in $path" }
    if ($lines.Count -eq 1) { return , @() }
    return , @($lines[1..($lines.Count - 1)] | ConvertFrom-Csv -Header $HeaderCols)
}

# Append rows to a phase CSV. In pilot mode every note becomes `pilot`; the original note
# goes to run.log.
function Add-Rows([string]$path, $rows) {
    $sb = New-Object System.Text.StringBuilder
    if (-not (Test-Path $path) -or (Get-Item $path).Length -eq 0) { [void]$sb.Append($Header + "`n") }
    $logged = @{}
    foreach ($r in $rows) {
        if ($Pilot) {
            $n = [string]$r.note
            if ($n -and $n -ne "pilot" -and -not $logged.ContainsKey($n)) {
                $logged[$n] = $true
                Write-Log "pilot note ($($r.metric) $($r.side) $($r.runtime) $($r.case) level=$($r.level) run=$($r.run) status=$($r.status)): $n"
            }
            $r.note = "pilot"
        }
        [void]$sb.Append((Format-Row $r) + "`n")
    }
    [IO.File]::AppendAllText($path, $sb.ToString(), $Utf8)
}

function New-Row([string]$metric, [string]$side, [string]$runtime, [string]$level, [string]$run, [string]$unit, [string]$status, [string]$note) {
    return [pscustomobject]@{ protocol_sha256 = $Sha; metric = $metric; side = $side; runtime = $runtime; case = ""; level = $level; run = $run; sample = ""; value = "NaN"; unit = $unit; status = $status; note = $note }
}

# ---- start ---------------------------------------------------------------------------------
$code = 0
$aborted = $false
$AppRunStarted = $false
$SynthStreak = 0
$SavedTemp = $env:TEMP
$SavedTmp = $env:TMP
try {
    $mine = [Diagnostics.Process]::GetCurrentProcess().SessionId
    $console = [BenchNative]::WTSGetActiveConsoleSessionId()
    Write-Log "run-bench.ps1 -Phase $Phase -Out $Out$(if ($DryRun) {' -DryRun'})$(if ($Pilot) {' -Pilot'})$(if ($Quick) {' -Quick'})$(if ($Only) {" -Only $Only"})"
    Write-Log "session $mine, active console session $console, user $env:USERNAME, host $env:COMPUTERNAME"
    if ($mine -ne $console) {
        if (-not $DryRun) { throw "not in the console session ($mine != $console); start via start-interactive.ps1" }
        Write-Log "dry run: NOT the console session; a real run would abort here"
    } else { Write-Log "console session check ok" }
    if ($Only -and $Cases -notcontains $Only) { throw "unknown case $Only" }

    # protocol: one file, three places, one hash
    if (-not (Test-Path $Protocol)) { throw "missing $Protocol" }
    foreach ($c in $ProtocolCopies) {
        New-Item -ItemType Directory -Force (Split-Path $c) | Out-Null
        Copy-Item -Force $Protocol $c
    }
    $Sha = Get-Sha $Protocol
    foreach ($c in $ProtocolCopies) {
        $h = Get-Sha $c
        Write-Log "protocol sha256 $h  $c"
        if ($h -ne $Sha) { throw "protocol hash mismatch: $c" }
    }
    Write-Log "protocol sha256 $Sha  $Protocol (all three equal)"

    $doCompute = $Phase -in @("compute", "all")
    $doStartup = $Phase -in @("startup", "all")
    $doLoad = $Phase -in @("load", "all")
    $doSizes = $Phase -in @("sizes", "all")
    $doApps = $doStartup -or $doLoad
    $Parts = Join-Path $Out "parts"

    # every phase CSV this run will write must be new (checked before the first producer runs)
    $outputs = @()
    if ($doCompute) { $outputs += @("rust", "rust-1t", "net48", "net8" | ForEach-Object { Join-Path $Out "compute-$_.csv" }) }
    if ($doStartup) { $outputs += Join-Path $Out "startup.csv" }
    if ($doLoad) { $outputs += Join-Path $Out "load.csv" }
    if ($doSizes) { $outputs += Join-Path $Out "sizes.csv" }
    $existing = @($outputs | Where-Object { Test-Path $_ })
    foreach ($o in $outputs) { Write-Log ("output   {0}{1}" -f $o, $(if (Test-Path $o) { "  (EXISTS)" } else { "" })) }
    if ($existing.Count -gt 0) {
        if (-not $DryRun) { throw "output exists, choose another -Out: $($existing -join ', ')" }
        Write-Log "dry run: outputs exist; a real run would abort here"
    }
    if (-not $DryRun) { New-Item -ItemType Directory -Force $Parts | Out-Null }

    # sides
    $rsExe = Get-ChildItem "$Apps\rs" -Recurse -Filter "airscout.exe" -ErrorAction SilentlyContinue | Select-Object -First 1
    $Sides = @{
        csharp = [pscustomobject]@{ Exe = "$Apps\original\AirScout.exe"; Installed = "$Apps\original"; Download = "$Apps\dl\AirScout_V1_4_5_1.zip" }
        rust   = [pscustomobject]@{ Exe = $(if ($rsExe) { $rsExe.FullName } else { "$Apps\rs\<airscout.exe not found>" }); Installed = $(if ($rsExe) { $rsExe.DirectoryName } else { "$Apps\rs" }); Download = "$Apps\dl\AirScout-RS-v1.4.5.1.003-windows-x86_64.zip" }
    }
    $Restore = @{}
    foreach ($s in @("csharp", "rust")) {
        $Restore[$s] = Get-RestoreEntries $s
        if ($null -eq $Restore[$s]) { Write-Log "prepared state $s : $Apps\prepared\$s\restore.json MISSING" }
        else { foreach ($e in $Restore[$s]) { Write-Log "prepared state $s : $($e.From) -> $($e.To)$(if ($e.FirstrunData) {' (firstrun data)'})" } }
    }

    # prerequisites
    $need = @()
    if ($doCompute) { $need += @($RustBench, $Net48Exe, $Net8Dll, $Dotnet) }
    if ($doApps -or $doSizes) { $need += @($Driver) }
    if ($doApps) { $need += @($Sides.csharp.Exe, $Sides.rust.Exe) }
    if ($doSizes) { $need += @($Sides.csharp.Download, $Sides.rust.Download) }
    $missing = @($need | Where-Object { -not (Test-Path $_) })
    foreach ($n in $need) { Write-Log ("{0,-8} {1}" -f $(if (Test-Path $n) { "found" } else { "MISSING" }), $n) }
    if ($missing.Count -gt 0 -and -not $DryRun) { throw "missing: $($missing -join ', ')" }
    if ($doApps -and -not $DryRun) {
        foreach ($s in @("csharp", "rust")) { if ($null -eq $Restore[$s]) { throw "restore.json for $s missing; run Task 4 first" } }
    }
    $cpu = Get-CpuBusy
    Write-Log "current total cpu $cpu % (GetSystemTimes over 1 s)"

    # ---- compute: per case rust, rust-1t, net48, net8 ----------------------------------------
    if ($doCompute) {
        Write-Log "=== phase compute$(if ($Quick) {' (--quick)'})"
        $runtimes = @("rust", "rust-1t", "net48", "net8")
        $extra = @()
        if ($Quick) { $extra += "--quick" }
        $caseList = if ($Only) { @($Only) } else { $Cases }
        foreach ($case in $caseList) {
            foreach ($rt in $runtimes) {
                $part = Join-Path $Parts "compute-$rt-$case.csv"
                $argv = @($extra) + @("--only", $case)
                switch ($rt) {
                    "rust" { $exe = $RustBench; $argv = $argv + @("--out", $part); $cwd = $RustRoot }
                    "rust-1t" { $exe = $RustBench; $argv = $argv + @("--out", $part); $cwd = $RustRoot }
                    "net48" { $exe = $Net48Exe; $argv = $argv + @("--repo", $SrcRoot, "--out", $part, "--work", "$HarnessWork\net48"); $cwd = $SrcRoot }
                    "net8" { $exe = $Dotnet; $argv = @($Net8Dll) + $argv + @("--repo", $SrcRoot, "--out", $part, "--work", "$HarnessWork\net8"); $cwd = $SrcRoot }
                }
                Write-Log "--- compute $case $rt"
                if ($DryRun) {
                    Write-Log ("dry run: would run `"$exe`" " + ($argv -join " ") + "   (cwd $cwd, TEMP $HarnessWork\tmp$(if ($rt -eq 'rust-1t') {', RAYON_NUM_THREADS=1'}))")
                    continue
                }
                if (Test-Path $part) { Remove-Item -Force $part }
                if ($rt -eq "rust-1t") { $env:RAYON_NUM_THREADS = "1" } else { Remove-Item Env:RAYON_NUM_THREADS -ErrorAction SilentlyContinue }
                $env:DOTNET_CLI_TELEMETRY_OPTOUT = "1"; $env:DOTNET_NOLOGO = "1"
                # Temp files (as-bench tilegen uses a tempdir) under C:\bench, inside the Defender
                # exclusion like the C# work dir; %TEMP% in AppData is scanned and ~7x slower.
                $env:TEMP = "$HarnessWork\tmp"; $env:TMP = $env:TEMP
                New-Item -ItemType Directory -Force $env:TEMP | Out-Null
                try { $rc = Invoke-Native $exe $argv $cwd }
                finally {
                    Remove-Item Env:RAYON_NUM_THREADS -ErrorAction SilentlyContinue
                    $env:TEMP = $SavedTemp; $env:TMP = $SavedTmp
                }
                if ($rc -ne 0) { throw "compute $case $rt failed with exit code $rc (correctness failure stops the benchmark)" }
                $rows = Read-Part $part
                if ($rows.Count -eq 0) { throw "compute $case $rt : no rows in $part" }
                $bad = @($rows | Where-Object { $_.protocol_sha256 -ne $Sha -or $_.runtime -ne $rt -or $_.case -ne $case })
                if ($bad.Count -gt 0) { throw "compute $case $rt : $($bad.Count) rows with wrong protocol_sha256/runtime/case (first: $($bad[0].protocol_sha256) $($bad[0].runtime) $($bad[0].case))" }
                Add-Rows (Join-Path $Out "compute-$rt.csv") $rows
                Write-Log "compute $case $rt : $($rows.Count) rows ok -> compute-$rt.csv"
            }
        }
    }

    # ---- app runs ------------------------------------------------------------------------------
    # Order per run index k: even k csharp first, odd k rust first. Replacement runs (k > n)
    # follow the same rule, after the regular runs of the cell.
    function Get-Order([int]$k) { if ($k % 2 -eq 0) { return @("csharp", "rust") } else { return @("rust", "csharp") } }

    # One app run. Returns $null in dry run, else @{ Bad = <crashed/invalid seen>; Rows = <rows> }.
    # Rows are not yet written: Invoke-Cell decides first whether the run is replaced.
    function Invoke-AppRun([string]$kind, [string]$side, [int]$k, [string]$level, [string]$why) {
        $sd = $Sides[$side]
        Write-Log "--- $kind$(if ($level) {" level $level"}) run $k side $side$why"
        Stop-Leftovers
        Restore-Prepared $side
        if ($DryRun) { Write-Log "dry run: would wait for cpu < 5 % for 10 s (max 120 s)" } else { Wait-Idle }
        $part = Join-Path $Parts ("$kind$(if ($level) {"-$level"})-$side-$k.csv")
        $argv = @($kind, "--side", $side, "--exe", $sd.Exe, "--run", "$k", "--out", $part, "--protocol", $Protocol)
        if ($kind -eq "load") { $argv += @("--planes", $level) }
        if ($DryRun) {
            # driver dry run (launches nothing, writes nothing) once per cell and side
            if ($k -le 2) { [void](Invoke-Native $Driver ($argv + @("--dry-run"))) }
            else { Write-Log ("dry run: would run `"$Driver`" " + ($argv -join " ")) }
            return $null
        }
        if (Test-Path $part) { Remove-Item -Force $part }
        $script:AppRunStarted = $true
        $rc = Invoke-Native $Driver $argv
        if ($rc -eq 2 -or $rc -eq 3) { throw "bench-driver refused ($rc); see log" }
        $rows = Read-Part $part
        if ($rows.Count -eq 0) {
            $script:SynthStreak++
            $rt = if ($side -eq "csharp") { "net48" } else { "rust" }
            $rows = @(foreach ($m in $Metrics[$kind]) { New-Row $m[0] $side $rt $level "$k" $m[1] "crashed" "bench-driver exit code $rc; no rows written" })
            Write-Log "driver wrote no rows; recorded $($rows.Count) crashed rows ($script:SynthStreak in a row)"
            if ($script:SynthStreak -ge 2) {
                Add-Rows $script:CellCsv $rows
                throw "two consecutive app runs without driver rows: systemic driver failure"
            }
            return @{ Bad = $true; Rows = $rows }
        }
        $script:SynthStreak = 0
        foreach ($r in $rows) { Write-Log "    row $($r.metric)=$($r.value) $($r.unit) $($r.status) $($r.note)" }
        $badRows = @($rows | Where-Object { $_.status -in @("crashed", "invalid") })
        return @{ Bad = ($badRows.Count -gt 0); Rows = $rows }
    }

    # Write the rows of a run. A replaced run keeps all rows; its ok rows become `replaced`.
    function Complete-Run($res, [string]$side, [int]$k, [hashtable]$used, [hashtable]$pending) {
        if ($null -eq $res) { return }
        if ($res.Bad) {
            if ($used[$side] -lt $MaxReplacements) {
                $used[$side]++; $pending[$side]++
                foreach ($r in $res.Rows) { if ($r.status -eq "ok") { $r.status = "replaced" } }
                Write-Log "run $k $side crashed/invalid: replacement $($used[$side]) of $MaxReplacements scheduled; its ok rows marked replaced"
            } else {
                Write-Log "run $k $side crashed/invalid: no replacement left (cell will report failed)"
            }
        }
        Add-Rows $script:CellCsv $res.Rows
    }

    function Invoke-Cell([string]$kind, [string]$level, [int]$n, [string]$csv) {
        $script:CellCsv = $csv
        Write-Log "=== cell $kind$(if ($level) {" level $level"}): $n runs per side, ABBA order, max $MaxReplacements replacements per side (appended at the end of the cell)"
        $plan = @()
        for ($k = 1; $k -le $n; $k++) { foreach ($s in (Get-Order $k)) { $plan += "$kind$(if ($level) {" $level"}) run $k $s" } }
        $i = 0
        foreach ($p in $plan) { $i++; Write-Log ("run list {0,3}: {1}" -f $i, $p) }
        $pending = @{ csharp = 0; rust = 0 }
        $used = @{ csharp = 0; rust = 0 }
        for ($k = 1; $k -le $n; $k++) {
            foreach ($s in (Get-Order $k)) {
                Complete-Run (Invoke-AppRun $kind $s $k $level "") $s $k $used $pending
            }
        }
        if ($DryRun) { Write-Log "dry run: replacement runs (k > $n) are decided at run time, max $MaxReplacements per side"; return }
        $k = $n
        while ($pending.csharp + $pending.rust -gt 0) {
            $k++
            foreach ($s in (Get-Order $k)) {
                if ($pending[$s] -le 0) { continue }
                $pending[$s]--
                Complete-Run (Invoke-AppRun $kind $s $k $level " (replacement)") $s $k $used $pending
            }
        }
        Write-Log "cell $kind$(if ($level) {" level $level"}) done; replacements used csharp $($used.csharp), rust $($used.rust)"
    }

    if ($doStartup) {
        Write-Log "=== phase startup"
        $csv = Join-Path $Out "startup.csv"
        Invoke-Cell "startup" "" $StartupRuns $csv
    }
    if ($doLoad) {
        Write-Log "=== phase load"
        $csv = Join-Path $Out "load.csv"
        foreach ($lv in $Levels) { Invoke-Cell "load" "$lv" $LoadRuns $csv }
    }
    if ($doApps -and -not $DryRun) { Stop-Leftovers }

    if ($doSizes) {
        Write-Log "=== phase sizes"
        $csv = Join-Path $Out "sizes.csv"
        foreach ($s in @("csharp", "rust")) {
            $sd = $Sides[$s]
            $part = Join-Path $Parts "sizes-$s.csv"
            if (-not $DryRun -and (Test-Path $part)) { Remove-Item -Force $part }
            $argv = @("sizes", "--side", $s, "--download", $sd.Download, "--installed", $sd.Installed, "--out", $part, "--protocol", $Protocol)
            $data = @()
            if ($null -ne $Restore[$s]) { $data = @($Restore[$s] | Where-Object { $_.FirstrunData }) }
            if ($data.Count -ge 1) { $argv += @("--data", $data[0].From) }
            if ($data.Count -gt 1) { Write-Log "WARNING $s : several firstrun_data entries, only the first is measured" }
            if ($data.Count -eq 0) { Write-Log "$s : no restore.json entry with firstrun_data=true, size_firstrun_data skipped" }
            if ($DryRun) { $argv += "--dry-run" }
            $rc = Invoke-Native $Driver $argv
            if ($rc -ne 0) { throw "sizes $s failed ($rc)" }
            if (-not $DryRun) {
                $rows = Read-Part $part
                if ($rows.Count -eq 0) { throw "sizes $s : no rows in $part" }
                Add-Rows $csv $rows
            }
        }
    }
    Write-Log "DONE$(if ($DryRun) {' (dry run: nothing was launched, killed or restored)'})"
} catch {
    $aborted = $true
    Write-Log "ABORT: $($_.Exception.Message)"
    $code = 1
} finally {
    $env:TEMP = $SavedTemp; $env:TMP = $SavedTmp
    Remove-Item Env:RAYON_NUM_THREADS -ErrorAction SilentlyContinue
    if ($aborted) {
        # a program a crashed app run left behind must not run into the next session; only
        # after an app run was started, so a compute-only abort never touches AirScout
        if ($DryRun -or $AppRunStarted) {
            try { Stop-Leftovers } catch { Write-Log "cleanup: $($_.Exception.Message)" }
        } else { Write-Log "abort before any app run: AirScout processes left alone" }
    }
}
exit $code
