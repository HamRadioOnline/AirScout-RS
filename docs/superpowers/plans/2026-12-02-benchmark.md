# Benchmark AirScout-RS vs. AirScout 1.4.5.1 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build the benchmark tooling from the design and run it on the bench VM, producing raw CSV, `results.md` and SVG charts for the owner's blog.

**Architecture:** Three producers write CSV rows in one shared format: a std-only Rust compute bench (`crates/as-bench`), a C# compute bench linking the same upstream sources as the golden harness (`tools/bench-harness`, `net48` + `net8.0`), and a .NET 8 app driver (`tools/bench-driver`) that serves the synthetic dump1090 feed and measures both programs as black boxes. A PowerShell orchestrator on the VM interleaves the sides; a Python stdlib script on the Mac turns the CSVs into tables and charts.

**Tech Stack:** Rust stable (std + workspace crates only), C# (`net48`, `net8.0`, Newtonsoft.Json 13.0.3, xunit for driver tests), PowerShell 5.1, Python 3 stdlib.

**Spec:** `docs/superpowers/specs/2026-12-01-benchmark-design.md`

## Global Constraints

- **No commits** (owner 2026-12-01: "Ins Repo commitmen wir erst, wenn wir benches haben"). Every "commit" step in this plan means: leave the files in the working tree. The owner decides when to commit, once results exist.
- No new third-party Rust crates. No `cargo update`. No RUSTFLAGS. Cargo.lock may change only by adding the `as-bench` workspace member block (internal path dependencies only).
- The C# side may use NuGet packages inside `tools/` only.
- No screenshots, API keys, call signs, real positions or personal data in the repository. The station is synthetic: call `N0CALL`, locator `JO51AA` (inside the elevation fixtures' 50..52 N / 10..14 E bounds).
- Frozen: `tests/golden/*`, `tools/fetch-upstream.sh` pinned commit `91b02cb7f4210f3cf1e2cb7c3666ce29b65e69c5`, `docs/gui-reference/*.json`.
- Compute protocol on both sides: warm-up of at least 1 s per function, then 30 samples. Each sample is a batch of calls lasting at least 100 ms. Time per call = batch time / calls.
- Elevation tile generator: timed per tile, at least 10 samples of one call each.
- App protocol: 20 warm startup runs per side. Load levels 100, 1000 and 5000 planes. 1 min settle, then 5 min measure. 5 runs per side per level. Sides alternate A, B, A, B.
- Exclusion rule: only a crashed run or a run that failed its validity check is replaced. At most 3 replacements per side and cell; after that the cell is reported as "failed k of n". Every replaced run stays in the raw CSV with its reason.
- Statistics: median, IQR (Q1 and Q3, Python `statistics.quantiles(method="inclusive")`), min, max, n.
- Every CSV row carries `protocol_sha256`: the SHA-256 of `docs/benchmarks/protocol.md` at run time.
- VM: `ssh $BENCH_HOST` (a user `bench` on the VM). Its default shell is Windows PowerShell 5.1. Send scripts as `-EncodedCommand` (UTF-16LE base64); inline quoting over SSH breaks.
- Cargo gates for any Rust change, with `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`.

### Shared CSV format (all producers)

One header line, comma separated, RFC 4180 quoting, UTF-8, `.` decimal point (invariant culture on C#):

`protocol_sha256,metric,side,runtime,case,level,run,sample,value,unit,status,note`

- `metric`: `compute`, `startup_t1`, `startup_t2`, `ram_private_idle`, `ram_peak_idle`, `cpu_core_pct`, `cpu_all_pct`, `ram_private_load`, `ram_peak_load`, `size_download`, `size_installed`, `size_firstrun_data`.
- `side`: `csharp` or `rust`. `runtime`: `net48`, `net8`, `rust`.
- `case`: function name for `compute` (`propagation_path`, `propagation_horizon`, `elevation_path`, `nearest_planes`, `adsb_decoder`, `elevation_tilegen`), otherwise empty.
- `level`: plane count for load metrics, otherwise empty.
- `value` in `unit`: `ns_per_call`, `ms`, `bytes`, `pct`.
- `status`: `ok`, `crashed`, `invalid`, `replaced`. `note`: free text (reason for a non-ok status, checksum for compute rows).

## Review Focus

1. **Compiler or JIT removes the work.** A batch whose result is not consumed measures nothing. Rust passes results through `std::hint::black_box`; C# folds them into a checksum printed in `note`. Test: a timing-loop unit test on each side asserts the closure ran exactly `calls` times.
2. **net48 float behaviour differs from net8.** The golden JSON came from net8. Validation compares with absolute tolerance 1e-9 and reports the largest deviation per function, so a net48 mismatch is a visible number, not a crash. Test in Task 2.
3. **Feed served but not consumed.** A program that silently drops the feed shows low CPU. Each load run checks the plane count the program reports against the level (tolerance fixed in the pilot, Task 6) and marks the run `invalid` otherwise. Test in Task 3 (status column) and Task 6 (check).
4. **German locale on the VM.** `de-DE` writes `1,5`. Every number written to CSV or JSON uses invariant culture. Test in Task 3.
5. **SSH session cannot see GUI windows.** Programs started from the SSH session run in a non-interactive window station; `EnumWindows` finds nothing and T1 never fires. The orchestrator runs as an interactive scheduled task in the console session of `bench`. Test in Task 5: a dry run reports the session id it runs in and fails if it is not the console session.

---

### Task 0: VM provisioning and spec capture

**Files:**
- Create: `tools/bench/vm/provision.ps1`, `tools/bench/vm/vmspec.ps1`, `tools/bench/ssh-run.sh`

- [ ] **Step 1:** `tools/bench/ssh-run.sh <script.ps1>` runs a local PowerShell file on the VM via `-EncodedCommand` with `$ProgressPreference="SilentlyContinue"` prepended. Host from env `BENCH_HOST` (required).
- [ ] **Step 2:** `provision.ps1` is idempotent. It installs the .NET 8 SDK to `C:\bench\tools\dotnet`, VS 2022 Build Tools (VCTools, Windows 11 SDK 22621, .NET 4.8 targeting pack), rustup stable `x86_64-pc-windows-msvc` for user `bench`, Python is not needed. It also sets Defender exclusions for `C:\bench`, pauses Windows Update for 7 days and selects the "Höchstleistung" power plan. Run it and check that `C:\bench\install.log` ends with `DONE`.
- [ ] **Step 3:** `vmspec.ps1` prints Markdown: Windows caption, version and build, CPU name, logical CPU count, RAM, .NET Framework release, dotnet and rustc versions, power plan, Defender exclusions, pagefile size. Expected: run it and save the output as `docs/benchmarks/vm.md`. The output must show 4 logical CPUs. RAM is what it is (4 GB at the time of writing; the design said 8 GB, so this goes into Limits).

### Task 1: Rust compute bench (`crates/as-bench`)

**Files:**
- Create: `crates/as-bench/Cargo.toml` (`publish = false`, path deps `as-golden`, `as-geo`, `as-elevation`, `as-propagation`, `as-aircraft`, `as-adsb`, `elevation-tile-gen`; workspace deps already in Cargo.lock: `serde_json`, `chrono`, `zip`, `tempfile`)
- Create: `crates/as-bench/src/timing.rs`, `crates/as-bench/src/cases.rs`, `crates/as-bench/src/main.rs`
- Modify: root `Cargo.toml` workspace members

**Interfaces:**
- Produces: binary `as-bench`. Usage: `as-bench [--quick] [--only <case>] --out <csv>`. `--quick` = warm-up 0.1 s, 3 samples, 10 ms batches (for tests and dry runs only; quick rows get `note=quick`).
- Produces: `timing::measure(warmup: Duration, samples: usize, min_batch: Duration, f: &mut dyn FnMut() -> u64) -> Vec<f64>` returning ns per call per sample. `f` returns a checksum, which is passed through `black_box`.
- Produces: `timing::measure_single(samples: usize, f: &mut dyn FnMut() -> u64) -> Vec<f64>` for the tile generator.

- [ ] **Step 1: Failing tests in `timing.rs`.** `measure_counts_every_call`: a closure that increments a counter, `measure(10ms, 3, 5ms, …)`; assert the counter equals warm-up calls plus the sum of batch call counts (measure returns them through a test-only hook or the counter is checked to be ≥ 3 and the returned Vec has length 3, every value > 0). `measure_single_returns_n_samples`: length 10, all > 0.
- [ ] **Step 2:** Run `cargo test -p as-bench`. Expected: FAIL (functions missing).
- [ ] **Step 3:** Implement `timing.rs`. Batch size doubles from 1 until one batch lasts at least `min_batch`, then stays fixed for all samples.
- [ ] **Step 4:** Implement `cases.rs`: one `fn <case>() -> Case` per function, where `Case { name, inputs, run: Box<dyn FnMut() -> u64> }` and `run` makes one pass over all golden cases of that function. Inputs come from `as_golden::load(...)` and the fixture tiles; all loading happens before timing.
  - `elevation_path`, `propagation_path`, `propagation_horizon`: an `ElevationStore` filled like `crates/as-propagation/tests/common/mod.rs::fixture_store`, with a tile cache large enough for every fixture tile. Call the uncached create functions with `save = false`. Before timing, run one pass and check that `store.cache_len(Globe)` no longer grows. If the create path reads SQLite on every call even with a warm cache, write that into `docs/benchmarks/limits-notes.md` and keep going: it is the shipped code path.
  - `nearest_planes`: `as_aircraft::crossing::get_nearest_planes` over the cases of `nearest_planes.json`, built as in `crates/as-aircraft/tests/crossing_golden.rs`.
  - `adsb_decoder`: a fresh `Decoder` per pass, feeding the message sequence of `adsb_decoder.json` in order, as `crates/as-adsb/tests/decoder_golden.rs` does.
  - `elevation_tilegen`: per tile, `srtm_tiles` / `globe_tile` on the synthetic sources of `elevation_tilegen.json`, then `write_loc` into a temp dir (the C# side writes files too).
  - Validation, ruled here: the Rust golden tests are the correctness check (Task 7 runs them on the VM before timing). In addition, the bench checks that every pass produces as many results as the golden file has cases for that function and aborts with exit code 2 otherwise.
- [ ] **Step 5:** `main.rs` writes the shared CSV (`metric=compute`, `side=rust`, `runtime=rust`, `unit=ns_per_call`, `note=checksum=<hex>`). `protocol_sha256` is read from `docs/benchmarks/protocol.md` relative to the repo root, or `none` if missing.
- [ ] **Step 6:** Test `quick_run_writes_all_cases` (integration test in `crates/as-bench/tests/cli.rs`): run the binary with `--quick --out <tmp>`; assert the CSV header matches the shared format exactly and that all six case names appear with 3 rows each (tile generator: 3 in quick mode).
- [ ] **Step 7:** Run the cargo gates. Expected: all green.

### Task 2: C# compute bench (`tools/bench-harness`)

**Files:**
- Create: `tools/bench-harness/BenchHarness.csproj` (`<TargetFrameworks>net48;net8.0</TargetFrameworks>`, `LangVersion latest`, `Optimize true`, Release; same `<Compile Include>` items as `tools/golden-harness/GoldenHarness.csproj`, plus `Link`s to `../golden-harness/Upstream*.cs`, `UpstreamLoops.cs`, `ZstdStubs.cs` and whichever `*Cases.cs` helpers it needs; `System.IO.Compression` reference for net48)
- Create: `tools/bench-harness/Timing.cs`, `tools/bench-harness/Cases.cs`, `tools/bench-harness/Validate.cs`, `tools/bench-harness/Program.cs`, `tools/bench-harness/run.ps1`

**Interfaces:**
- Consumes: shared CSV format, the golden JSON files, `tests/fixtures`.
- Produces: `BenchHarness.exe` per runtime. Usage: `BenchHarness [--quick] [--only <case>] --repo <root> --out <csv>`. `runtime` column = `net48` or `net8`, from `RuntimeInformation.FrameworkDescription`.

- [ ] **Step 1:** `Timing.cs`: the same algorithm as Task 1 Step 3 (doubling batch, `Stopwatch`, checksum accumulated into a `static long Sink` and written into `note`).
- [ ] **Step 2:** `Cases.cs`: the same six cases with the same inputs as Task 1, calling the verbatim upstream copies (`UpstreamLoops.ElevationPathCreateFromLatLon`, the propagation and horizon copies, `UpstreamNearestPlanes.GetNearestPlanes`, upstream `ADSBDecoder` via the shim, `UpstreamTileGen.ProcessTile`). Tiles are held in the in-memory dictionary the copies already use.
- [ ] **Step 3:** `Validate.cs`: before timing, run one pass per function, serialize results exactly as `tools/golden-harness` does and compare with `tests/golden/<file>.json`; numbers with absolute tolerance 1e-9, everything else exact. Print the largest numeric deviation per function to stderr and into the `note` of the first row. A mismatch beyond tolerance aborts with exit code 2.
- [ ] **Step 4:** `run.ps1` builds both target frameworks in Release (`C:\bench\tools\dotnet\dotnet.exe build -c Release`) and runs `--quick` for both. Expected on the VM: both exit 0, both CSVs contain the six cases, validation passes on net8. If net48 fails validation, record the deviation, do not loosen the tolerance, and stop to tell the owner.

### Task 3: App driver (`tools/bench-driver`)

**Files:**
- Create: `tools/bench-driver/BenchDriver.csproj` (`net8.0`, Windows only), `Feed.cs`, `FeedServer.cs`, `Win32.cs`, `Startup.cs`, `Load.cs`, `Sizes.cs`, `Csv.cs`, `Program.cs`
- Create: `tools/bench-driver.Tests/BenchDriver.Tests.csproj` (xunit), `FeedTests.cs`, `CsvTests.cs`

**Interfaces:**
- Produces subcommands, each appending shared-format rows to `--out <csv>`:
  - `feed --planes N --seed S [--port 8080]`: serves `GET /data/aircraft.json` until killed.
  - `startup --side <csharp|rust> --exe <path> --run <k> [--timeout 120]`: starts its own feed server (100 planes), launches the exe, writes `startup_t1`, `startup_t2`, then waits 60 s and writes `ram_private_idle` and `ram_peak_idle`, then kills the process tree.
  - `load --side … --exe … --planes N --run k`: feed on, launch, 60 s settle, 300 s measure; writes `cpu_core_pct` (process CPU time / wall time × 100), `cpu_all_pct` (the same / logical CPUs), `ram_private_load` (median of 1 s samples), `ram_peak_load`.
  - `sizes --side … --download <file> --installed <dir> [--data <dir>]`.
  - Global flag `--dry-run`: prints what it would launch and measure, launches nothing, writes no rows.
- `Feed.Generate(int planes, int seed, DateTime t) -> string` (dump1090 `aircraft.json`, `now` = Unix seconds of `t`).

- [ ] **Step 1: Failing tests.** `FeedTests.SameSeedSameJson`: `Generate(100, 42, t)` twice is byte-identical. `FeedTests.PlaneCountMatches`: the JSON's `aircraft` array has exactly `planes` entries with unique `hex`. `FeedTests.PlanesMoveOnGreatCircles`: positions at `t` and `t+10s` differ by speed × 10 s within 1 %. `FeedTests.InvariantNumbers`: with `CultureInfo.CurrentCulture = de-DE`, the JSON contains no `,` inside numbers (parse with invariant culture and compare). `CsvTests.HeaderExact`: the header equals the shared format line. `CsvTests.QuotesNote`: a note with a comma is quoted.
- [ ] **Step 2:** Run `dotnet test tools/bench-driver.Tests` on the VM. Expected: FAIL (types missing).
- [ ] **Step 3:** Implement `Feed.cs`. Planes start at seeded random positions within 1000 km of `JO51AA`, on great-circle tracks, altitude 5000–12500 m, ground speed 350–500 kt, `hex` = six hex digits from the seed, `flight` = synthetic `BNCH` + number, `seen = 0`. Fields: `hex, flight, lat, lon, altitude, track, speed, seen`, the dump1090 fields the original's plugin and AirScout-RS (`crates/as-feeds/src/feeds/dump1090.rs`) both read.
- [ ] **Step 4:** Implement `FeedServer.cs` (`HttpListener` on `http://localhost:<port>/`), recording the `Stopwatch` timestamp of the first request. `Win32.cs`: `EnumWindows`, `GetWindowThreadProcessId`, `IsWindowVisible`, `IsHungAppWindow`, `WTSGetActiveConsoleSessionId`, `ProcessIdToSessionId`. T1 = first poll (every 10 ms) where a visible top-level window of the process exists and is not hung.
- [ ] **Step 5:** Run the tests. Expected: PASS. Then `bench-driver startup --dry-run …` prints the plan.

### Task 4: App preparation on the VM

**Files:**
- Create: `tools/bench/vm/fetch-apps.ps1`, `tools/bench/vm/prepare-original.ps1`, `tools/bench/vm/prepare-rs.ps1`, `docs/benchmarks/apps.md`

- [ ] **Step 1:** `fetch-apps.ps1` downloads `AirScout_V1_4_5_1.zip` from airscout.eu and `AirScout-RS-v1.4.5.1.003-windows-x86_64.zip` plus `.msi` from the GitHub release into `C:\bench\apps\dl`, checks the RS files against the release `SHA256SUMS`, and writes every SHA-256 into `docs/benchmarks/apps.md`. The original has no published checksum: record that.
- [ ] **Step 2:** Unzip to `C:\bench\apps\original` and `C:\bench\apps\rs`. Start each once by hand (interactive task) to find where it keeps settings and what the first run asks for.
- [ ] **Step 3:** `prepare-*.ps1` write the settings so each program starts straight into the main window: station `N0CALL` / `JO51AA`, band 1.2 GHz, elevation model GLOBE, plane feed dump1090 at `http://localhost:8080/data/aircraft.json` with the same update interval, map tiles off or the same pre-filled cache, no update check. Elevation data for the station area is downloaded once per program from its own source; record sizes for `size_firstrun_data`. Every setting that cannot be made equal goes into `docs/benchmarks/apps.md` under "Differences".
- [ ] **Step 4:** Verify: each prepared program, started by the driver with `startup`, reaches T1 and T2 within 120 s. Restore the prepared state from a copy before every run (`C:\bench\apps\*.prepared`), so runs do not build on each other's caches.

### Task 5: Orchestrator

**Files:**
- Create: `tools/bench/vm/run-bench.ps1`, `tools/bench/vm/start-interactive.ps1`

**Interfaces:**
- `run-bench.ps1 -Phase <compute|startup|load|sizes|all> -Out C:\bench\results [-DryRun] [-Pilot]`. `-Pilot` writes to `C:\bench\results\pilot` and marks rows `note=pilot`.
- `start-interactive.ps1 -Args "<run-bench args>"`: registers and starts a scheduled task as `bench` with logon type Interactive, so the run sits in the console session; returns at once; the log goes to `C:\bench\results\run.log`.

- [ ] **Step 1:** `run-bench.ps1` checks that it runs in the console session (`ProcessIdToSessionId` = `WTSGetActiveConsoleSessionId`) and aborts otherwise. Dry run: prints the session id and the run list.
- [ ] **Step 2:** The run list alternates sides per run (A, B, A, B). Before each app run it restores the prepared state and waits until system CPU is below 5 % for 10 s (max 120 s; log if not reached). After a `crashed` or `invalid` run it schedules one more run of that side and cell, at most 3 times.
- [ ] **Step 3:** Compute phase: Rust bench, then C# net48 and net8 benches, interleaved per case in the order rust, net48, net8.
- [ ] **Step 4:** Verify: `start-interactive.ps1 -Args "-Phase all -DryRun"`. Expected: the log shows the console session id and the full alternating run list, and nothing was launched.

### Task 6: Report generator

**Files:**
- Create: `tools/bench/report.py`, `tools/bench/tests/test_report.py`

**Interfaces:**
- `python3 tools/bench/report.py <results-dir> <out-dir>` writes `results.md` and one SVG per metric group (compute, startup, cpu, ram, size).

- [ ] **Step 1: Failing tests.** `test_stats`: values `[1,2,3,4,100]` give median 3, Q1 2, Q3 4, min 1, max 100, n 5. `test_failed_cell`: a cell with 4 non-ok runs and no ok run reports `failed 4 of 4` and still appears in the table. `test_replaced_rows_not_in_stats`: rows with status other than `ok` are excluded from statistics but counted in a "replaced" column. `test_mixed_protocol_rejected`: two different `protocol_sha256` values (ignoring `pilot` rows) make the script exit non-zero. `test_pilot_rows_ignored`: rows with `note=pilot` never enter results. `test_every_metric_reported`: every metric present in the CSV appears in `results.md`.
- [ ] **Step 2:** Run `python3 -m unittest discover -s tools/bench/tests`. Expected: FAIL.
- [ ] **Step 3:** Implement. Tables per metric: rows = case/level, columns = runtimes, cells `median (IQR q1–q3, min–max, n)`. Ratio column Rust / C# net48 with the median of each. SVG: hand-written horizontal bar charts with IQR whiskers, both themes not needed (static file, white background, colour-blind-safe pair). `results.md` ends with a "Limits" section filled from `docs/benchmarks/limits-notes.md` plus the fixed items from the spec (VM not bare metal, synthetic feed, station and data chosen, the benchmark author is the port's author).
- [ ] **Step 4:** Run the tests. Expected: PASS.

### Task 7: Protocol, pilot, real runs

**Files:**
- Create: `docs/benchmarks/protocol.md`, `docs/benchmarks/pilot/*`, `docs/benchmarks/raw/*.csv`, `docs/benchmarks/results.md`, `docs/benchmarks/*.svg`, `docs/benchmarks/limits-notes.md`

- [ ] **Step 1:** Write `protocol.md` from the spec and this plan's Global Constraints, with the open values marked `PILOT`.
- [ ] **Step 2:** Copy the repo to `C:\bench\src` (`git archive HEAD` plus the untracked bench files), build `as-bench` in release on the VM, run the golden tests on the VM (`cargo test --release -p as-propagation -p as-aircraft -p as-adsb -p elevation-tile-gen -p as-elevation`). Expected: green. Otherwise stop.
- [ ] **Step 3:** Pilot: `-Pilot -Phase all` with 2 runs per cell. Fix the open values from it: the plane-count tolerance, whether 60 s settle is enough (CPU of the last 10 s of settle within 10 % of the first minute of measuring), and whether T1 works for both programs. Write them into `protocol.md`, replacing `PILOT`. Pilot data stays in `docs/benchmarks/pilot/`.
- [ ] **Step 4:** Real runs: `-Phase all`. Copy `C:\bench\results\*.csv` to `docs/benchmarks/raw/`.
- [ ] **Step 5:** `python3 tools/bench/report.py docs/benchmarks/raw docs/benchmarks`. Read `results.md` in full. Report every metric to the owner, including those where AirScout-RS is slower or larger.
