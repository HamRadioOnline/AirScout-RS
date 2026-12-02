# Benchmark: AirScout-RS vs. AirScout 1.4.5.1 (design)

Date: 2026-12-01. Status: approved (owner handed over the bench VM 2026-12-02: "Du darfst dich auf der austoben"). Plan: `docs/superpowers/plans/2026-12-02-benchmark.md`.

## Intent

The owner writes a blog post about the Rust port. It needs performance numbers for
AirScout-RS against the original C# AirScout 1.4.5.1, measured honestly. Owner rule:
"Verfälschen hilft nicht und sich was Schönes rausschmeißen auch nicht." Every metric that
is measured is published, including the ones where the port is slower or larger.

## Goals

- Compare both programs on one Windows VM (Proxmox), on the same hardware and data.
- Metrics, all of them (owner choice):
  1. Startup time and RAM (idle and under plane load).
  2. CPU load in operation under a reproducible plane feed.
  3. Compute core: the same algorithms with the same inputs, timed per call.
  4. Package size: download and installed size.
- Results are reproducible by a reader: scripts, inputs, raw data, versions and VM
  specification are all in the repository.
- Output for the blog: Markdown tables and SVG charts, plus the raw CSV.

## Non-goals

- The blog text itself. The owner writes it.
- Optimising AirScout-RS before measuring. The numbers are the state of v1.4.5.1.003.
- macOS and Linux comparisons. The original is a Windows program; Mono is not its home.
- Benchmarks in CI. This is a one-off measurement with scripts kept for re-runs.

## Anti-goals (this fails even if it runs)

- Choosing, after seeing results, which metrics, runs, loads or runtimes to report.
- Dropping outlier runs without a rule written down before the measurement.
- Measuring the two sides with different protocols, inputs or settings.
- Timing code whose result is not checked: a compute benchmark that the compiler or JIT
  can optimise away, or that computes something different on the two sides.
- Comparing the port against a C# runtime that AirScout users do not have, without
  saying so.

## Constraints

- No new Rust crates and no `cargo update` (project rule). The Rust compute benchmark
  uses only `std` (`std::time::Instant`, `std::hint::black_box`).
- The C# side may use NuGet packages inside `tools/` (not shipped), as the golden harness
  already does with Newtonsoft.Json.
- No screenshots in the repository. No API keys, call signs, positions or personal data
  in inputs, scripts or results.
- The original binary is the official `AirScout_V1_4_5_1.zip` from airscout.eu. Its
  SHA-256 is recorded in the results.
- AirScout-RS is the published Windows release v1.4.5.1.003 (signed MSI or ZIP from the
  GitHub release), not a local build. Its SHA-256 is recorded.
- Both programs run with the Thunderforest/tile network disabled or blocked, so tile
  downloads do not distort CPU, RAM or startup. (Map tiles come from a pre-filled cache
  or are off; the same choice on both sides.)

## Approaches considered

1. **Two levels: app black-box plus compute core on .NET Framework 4.8 and .NET 8.**
   Chosen by the owner (2026-12-01). App metrics use the real binaries; the compute core
   uses the upstream C# sources at the pinned commit, built for both runtimes, against the
   Rust crates. Shows what users get today and what a modern .NET would change.
2. App black-box only. Cheaper, but the compute core is missing. Rejected: owner wants all
   metrics.
3. Compute core against .NET 8 only. Rejected: AirScout users run .NET Framework 4.x;
   reporting only .NET 8 would not be the runtime the original actually uses.

## Decided

### Environment

- One Windows VM on Proxmox (Windows 11 or Windows 10 22H2, x64), CPU type `host`,
  fixed vCPU count (4), fixed RAM (8 GB), no ballooning, no other guest load. VM
  specification, host CPU model, Windows build and .NET Framework version go into the
  results.
- Windows Defender real-time scanning: exclusion for the benchmark folders on both sides
  (the same exclusions), recorded in the results. Windows Update paused during runs.
- Power plan "High performance". Runs start after the VM has idled 2 minutes.

### Pre-registration

The protocol below (metrics, run counts, loads, statistics, exclusion rule) is committed
before the first real measurement. Pilot runs before that commit are allowed to fix the
open values (validity tolerance, settle time, readiness signal); they are labelled pilot,
kept in `docs/benchmarks/pilot/`, and never mixed into the results (builder's call). Any later change is a new commit with its reason, and
the blog data names the protocol commit it was measured with.

### Statistics and exclusion

- Report median, interquartile range, min and max for every metric, plus the number of
  runs.
- No run is dropped, except a run that crashed or failed its validity check; such a run
  is counted, listed with its reason, and replaced by one more run. At most 3 replacements
  per side and cell; after that the cell is published as "failed k of n" with the reasons,
  not left out. The crash count is published (builder's call).
- A setting that cannot be made equal on both sides (for example a fixed feed interval) is
  set as close as possible, and the difference is stated next to the numbers.
- Sides alternate per run (A, B, A, B, ...) so slow drift of the VM hits both.

### 1. Startup and RAM

- Prepared state on both sides: settings and databases set up so the program goes
  straight to the main window (no first-run wizard, no update prompts). Same station
  (synthetic, not a real call sign), same band, same elevation model data present
  locally. Both use the same dataset (GLOBE); if one side cannot read the other's files,
  each downloads the same dataset from its own source, and any difference in resolution
  goes into the Limits section (builder's call).
- Startup, two stop points, both reported (builder's call):
  - T1 "window": time from `Process.Start` until the main window is visible and not hung
    (visible top-level window of the process, `IsHungAppWindow` false).
  - T2 "working": time until the replay server receives the program's first feed request.
    It is observed outside both programs, so it means the same on both sides.
  20 warm runs per side. Cold start: optional, via Proxmox snapshot revert before each
  run (builder decides whether feasible; if done, 5 runs per side, reported separately).
- RAM: private working set and peak working set, sampled every second; reported idle
  (60 s after start, no feed) and under each plane load level (below).

### 2. CPU under load

- Feed: a local replay server serves dump1090-format `aircraft.json`. Both programs read
  it through their dump1090 plane feed plugin at `http://localhost:8080/data/aircraft.json`.
- Plane data: synthetic and deterministic (seeded generator), planes on great-circle
  tracks with realistic altitudes and speeds around the synthetic station. Three load
  levels: 100, 1 000 and 5 000 planes. The generator and its seed are in the repository.
- The same feed update interval and the same program settings on both sides (map
  visible, same zoom, same path displayed, same plane filters).
- Measure: process CPU time over 5 minutes after a 1 minute settle, as average percent of
  one core and of all cores; 5 runs per side per load level.
- Validity check per run: the program shows planes from the feed (for example the plane
  count in the UI or its log matches the load level within a stated tolerance).

### 3. Compute core

- Functions: the ones the golden harness already covers and that dominate runtime:
  propagation path, propagation horizon, elevation path, nearest planes / crossings,
  ADS-B decoding, and the elevation tile generator. The exact list is fixed in the
  pre-registered protocol.
- Inputs: the golden fixtures (`tests/golden`, `tests/fixtures`) so both sides compute
  the same cases. Before timing, each side checks its outputs against the golden results;
  a mismatch stops the benchmark.
- C#: a new `tools/bench-harness` project that links the same upstream sources as
  `tools/golden-harness` (pinned commit 91b02cb), multi-targeted `net48` and `net8.0`,
  Release build. .NET 8 runs with default tiered compilation.
- Rust: a std-only benchmark binary in the workspace (release profile as shipped).
- One timed call = one pass over all fixture cases of a function. Inputs are loaded into
  memory before timing; no SQLite or file I/O inside the timed region on either side
  (builder's call). The elevation tile generator is timed per tile with at least 10
  samples of one call each.
- Protocol, identical on both sides: warm-up of at least 1 s per function, then 30
  samples, each a batch of calls lasting at least 100 ms; time per call = batch time /
  calls. Results go through `black_box` (Rust) and a checksum written to the output (C#)
  so no call is optimised away.
- Report three columns per function: C# .NET Framework 4.8, C# .NET 8, Rust.

### 4. Package size

- Download size: original ZIP vs. AirScout-RS Windows MSI and ZIP.
- Installed size: size on disk of the program folder after install/unzip, without user
  data. State plainly that the original also needs the .NET Framework, which Windows
  ships, and that AirScout-RS needs no runtime.
- Data downloaded at first run (databases, elevation data) is listed separately for both,
  not mixed into program size.

### Output

- `docs/benchmarks/` (committed): protocol, VM specification, raw CSV per metric, a
  generated `results.md` with tables, SVG charts, and the SHA-256 of both programs.
- Charts and tables are generated by a script from the CSV only, so they cannot differ
  from the raw data.
- `results.md` has a "Limits" section: VM not bare metal, synthetic feed, the station and
  data chosen, author of the benchmark is the port's author.

## Open

- VM access (owner, 2026-12-01: "noch nicht soweit"). The VM does not exist yet. Until it
  does, only the parts that need no VM are built: Rust benchmark binary, C# bench harness
  (`net48` build checked once the VM exists), replay server and feed generator, results
  generator. Scripts that drive the programs on Windows get a dry-run mode. Pilot and real
  runs wait for the VM and the owner's decision on access.

## Left to the builder

- Exact PowerShell and script layout, and the replay server implementation (PowerShell or
  Python stdlib).
- How to prepare the original's settings and databases without the first-run wizard.
- Chart styling.
- Whether the cold-start variant is feasible.
- Which Windows edition, as long as it is recorded.
