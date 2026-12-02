# Benchmark protocol: AirScout-RS vs. AirScout 1.4.5.1

Status: final for the first real run (2026-12-02). The open values were fixed by the pilot runs
in `docs/benchmarks/pilot/`; any later change needs a new protocol hash and its reason.
Every CSV row records the SHA-256 of this file as `protocol_sha256`, so results can be matched
to the exact protocol they were measured with.

Design: `docs/superpowers/specs/2026-12-01-benchmark-design.md`.

## Programs

- C#: official `AirScout_V1_4_5_1.zip` from airscout.eu (no published checksum; SHA-256 in
  `apps.md`), on the .NET Framework 4.8 that ships with Windows.
- Rust: AirScout-RS v1.4.5.1.003, `AirScout-RS-v1.4.5.1.003-windows-x86_64.zip` from the GitHub
  release, checked against the release `SHA256SUMS`.

## Machine

One Windows 10 22H2 VM on Proxmox, specification in `vm.md`, set up by
`tools/bench/vm/provision.ps1`: Defender exclusion for `C:\bench` (both programs live there) and
for both programs' state folders (`%LOCALAPPDATA%\DL2ALF`, `%APPDATA%\airscout\AirScout-RS`,
restored before every run), Windows Update paused, power plan "Höchstleistung", screen
1920x1080. Both programs are blocked from the network by an outbound firewall rule each
(loopback, and so the local feed, is not affected): no map tiles, feeds or updates are fetched
during measurements. One exception (owner decision 2026-12-02): the original may reach
`www.airscout.eu`, because it registers there on every start (sending call, position and an
instance id; here the synthetic `N0CALL` / `JO51AA`) and shows a modal error box when that
fails, which a real user with internet never sees. Its default news check goes to the same host. No other user programs run during measurements.

## Common settings (both programs)

- Station: call `N0CALL`, locator `JO51AA` (51.0208333 N, 10.0416667 E). Synthetic.
- Covered area 35..60 N, -15..30 E. Elevation model GLOBE only, downloaded by each program
  from its own default source.
- Plane feed: the VRS Web Server plugin (both programs have it; the original 1.4.5.1 has no
  dump1090 plugin), URL `http://localhost:7780/VirtualRadar/AircraftList.json?...` (default
  URL of both), served by `tools/bench-driver feed`. Feed interval: program default 60 s on
  both.
- DX station / displayed path: the default of both programs, `GB3MHZ` / `JO02PB33PM`, band 1.2G.
- Map tiles: each program's own cache as filled during its first run; no tile downloads (firewall).
- Background updates on startup: off on both (`Background_Update_OnStartup=False`,
  `update_on_startup = false`). Everything else: program defaults.
- Window: maximized by the driver right after T1, then Play is pressed (see Startup). Both
  programs compute plane positions only in Play mode, and AirScout-RS starts its feed only on
  Play, while the original fetches the feed from program start (a port deviation, stated with
  the results).
- Known default differences, stated with the results: initial map zoom (original 6, hard-coded;
  AirScout-RS 3), AirScout-RS draws the station markers of its station database on the map,
  dark basemap default in AirScout-RS.

## Compute core

- Functions: `propagation_path`, `propagation_horizon`, `elevation_path`, `nearest_planes`,
  `adsb_decoder`, `elevation_tilegen`. One call = one pass over all golden cases of the
  function, as listed in `compute-cases.md`.
- Runtimes: C# on .NET Framework 4.8 (`net48`) and .NET 8 (`net8`), both Release builds of
  `tools/bench-harness`; Rust release build of `crates/as-bench`, run twice: default (`rust`)
  and with `RAYON_NUM_THREADS=1` (`rust-1t`). Both Rust variants are reported.
- Correctness before timing: C# compares one pass with `tests/golden` (absolute tolerance
  1e-9); Rust runs its golden test suite on the same machine and checks result counts and
  checksums. A failure stops the benchmark.
- Timing: warm-up at least 1 s, then 30 samples; each sample a batch of calls of at least
  100 ms; value = batch time / calls. `elevation_tilegen`: at least 10 samples of one call.
- Order: per function `rust`, `rust-1t`, `net48`, `net8`.

## Startup and RAM

- 20 warm runs per program. Sides alternate in ABBA order: run k even starts with C#, odd with
  Rust. Prepared state restored before every run.
- T1: from `Process.Start` until the main window of the process (visible, non-empty, title
  starting with `AirScout - Aircraft Scatter Prediction` or `AirScout-RS`) exists and is not
  hung. The driver then maximizes it and clicks Play (fixed screen position per program); a click
  without visible effect on the button is retried once, then the run is `invalid`.
- Ready: from `Process.Start` until the maximize call on the main window returns. The call is
  synchronous, so this is the first moment after T1 at which the window's UI thread handles
  input.
- T2: from `Process.Start` until the feed server sees the first request. The original starts its
  feed at the end of its startup on its own; AirScout-RS starts it when Play is accepted. This is
  stated with the results.
- RAM idle: private bytes and peak working set, 60 s after start; the feed answers with 0 planes
  (it exists only so T2 can be observed).
- Timeout 120 s per run; a run without T1 or T2 by then is `invalid`.

## CPU and RAM under load

- Levels: 100, 1000 and 5000 planes, seed 42, on great-circle legs within 1000 km of the
  station, altitude 5500..12000 m (inside both programs' default altitude filter).
- 60 s settle from `Process.Start` (window, maximize and Play happen inside it), then 300 s
  measured. 5 runs per program and level, sides alternating in ABBA order (run k even starts
  with C#, odd with Rust).
- Values: CPU time of the started process (not child processes) / wall time (percent of one core and of all cores), private bytes
  (median of 1 s samples), peak working set.
- Validity: at least floor(300 / 60) - 1 = 4 feed requests during the measured 300 s (program
  default interval 60 s); the count is kept in the note. The plane count shown in the GUI is not
  read automatically; the pilot checked by screenshot that both programs draw the planes at
  5000 planes (local screenshots, not in the repository).

## Exclusion and statistics

- Only crashed or invalid runs are replaced, at most 3 times per program and cell; then the
  cell is reported as "failed k of n" with reasons. Every replaced run stays in the raw data:
  its rows keep their status, and its `ok` rows get status `replaced`. Replacement runs are
  appended at the end of their cell (run numbers after the regular runs, same ABBA rule).
- Reported: median, Q1 and Q3 (inclusive method), min, max, n. No other filtering.
