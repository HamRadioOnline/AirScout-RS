# AirScout benchmark results

Protocol sha256: `e91df77bacef98b85a39029121f6f935cc6fa562e758952904e07af1223feb68`

Sources: `compute-net48.csv`, `compute-net8.csv`, `compute-rust-1t.csv`, `compute-rust.csv`, `load.csv`, `sizes.csv`, `startup.csv`

## Compute

Lower is better for every metric here. Cells show median (IQR q1–q3, min–max, n). Only runs with status ok enter the statistics; other runs are counted in the replaced column. Ratios are median(rust or rust-1t) / median(C# runtime). – means no data for that runtime.

| Metric | net48 | net8 | rust | rust-1t | replaced (net48/net8/rust/rust-1t) | rust vs net48 | rust vs net8 | rust-1t vs net48 | rust-1t vs net8 |
|---|---|---|---|---|---|---|---|---|---|
| compute / adsb_decoder | 1.36 ms (IQR 1.36–1.37, 1.34–1.40, n=30) | 875 µs (IQR 871–882, 864–901, n=30) | 89.0 µs (IQR 88.8–89.7, 88.5–91.4, n=30) | 88.6 µs (IQR 88.4–89.5, 88.1–91.9, n=30) | 0/0/0/0 | 0.07× | 0.10× | 0.07× | 0.10× |
| compute / elevation_path | 46.8 ms (IQR 46.5–47.2, 46.4–49.0, n=30) | 24.3 ms (IQR 24.2–24.4, 24.1–25.5, n=30) | 148 ms (IQR 148–150, 147–152, n=30) | 146 ms (IQR 145–147, 144–154, n=30) | 0/0/0/0 | 3.17× | 6.11× | 3.12× | 6.01× |
| compute / elevation_tilegen | 9830 ms (IQR 9574–10225, 9095–11026, n=10) | 6497 ms (IQR 6250–6677, 6190–8021, n=10) | 63616 ms (IQR 63190–66298, 62087–69068, n=10) | 61912 ms (IQR 61403–63277, 60937–64577, n=10) | 0/0/0/0 | 6.47× | 9.79× | 6.30× | 9.53× |
| compute / nearest_planes | 1.06 ms (IQR 1.04–1.09, 1.03–1.18, n=30) | 584 µs (IQR 583–586, 581–606, n=30) | 700 µs (IQR 698–702, 696–716, n=30) | 701 µs (IQR 699–703, 697–722, n=30) | 0/0/0/0 | 0.66× | 1.20× | 0.66× | 1.20× |
| compute / propagation_horizon | 770 ms (IQR 767–774, 763–793, n=30) | 423 ms (IQR 420–425, 418–436, n=30) | 6669 ms (IQR 6653–6700, 6634–6789, n=30) | 4962 ms (IQR 4954–4969, 4932–5064, n=30) | 0/0/0/0 | 8.66× | 15.78× | 6.44× | 11.74× |
| compute / propagation_path | 220 ms (IQR 219–221, 219–229, n=30) | 126 ms (IQR 125–126, 125–160, n=30) | 536 ms (IQR 535–541, 530–553, n=30) | 527 ms (IQR 526–531, 522–553, n=30) | 0/0/0/0 | 2.44× | 4.27× | 2.40× | 4.20× |

![Compute](compute.svg)

## Startup

Lower is better for every metric here. Cells show median (IQR q1–q3, min–max, n). Only runs with status ok enter the statistics; other runs are counted in the replaced column. Ratios are median(rust or rust-1t) / median(C# runtime). – means no data for that runtime.

| Metric | net48 | net8 | rust | rust-1t | replaced (net48/net8/rust/rust-1t) | rust vs net48 | rust vs net8 | rust-1t vs net48 | rust-1t vs net8 |
|---|---|---|---|---|---|---|---|---|---|
| startup_ready | 13.6 s (IQR 13.2–15.2, 12.6–18.2, n=20) | – | 393 ms (IQR 385–437, 377–819, n=20) | – | 0/0/0/0 | 0.03× | – | – | – |
| startup_t1 | 13.6 s (IQR 13.2–15.2, 12.6–18.2, n=20) | – | 305 ms (IQR 300–318, 292–705, n=20) | – | 0/0/0/0 | 0.02× | – | – | – |
| startup_t2 | 15.5 s (IQR 15.0–16.9, 14.5–20.1, n=20) | – | 33.5 s (IQR 33.3–33.7, 29.6–34.5, n=20) | – | 0/0/0/0 | 2.17× | – | – | – |

![Startup](startup.svg)

## CPU

Lower is better for every metric here. Cells show median (IQR q1–q3, min–max, n). Only runs with status ok enter the statistics; other runs are counted in the replaced column. Ratios are median(rust or rust-1t) / median(C# runtime). – means no data for that runtime.

| Metric | net48 | net8 | rust | rust-1t | replaced (net48/net8/rust/rust-1t) | rust vs net48 | rust vs net8 | rust-1t vs net48 | rust-1t vs net8 |
|---|---|---|---|---|---|---|---|---|---|
| cpu_all_pct / 100 planes | 28.6 % (IQR 28.6–28.7, 28.6–28.7, n=5) | – | 12.4 % (IQR 12.4–12.9, 12.3–14.8, n=5) | – | 0/0/0/0 | 0.43× | – | – | – |
| cpu_all_pct / 1000 planes | 30.6 % (IQR 30.6–30.7, 30.6–31.2, n=5) | – | 12.3 % (IQR 12.3–12.3, 12.3–12.4, n=5) | – | 0/0/0/0 | 0.40× | – | – | – |
| cpu_all_pct / 5000 planes | 37.3 % (IQR 37.2–37.3, 37.1–37.6, n=5) | – | 13.5 % (IQR 13.4–13.5, 13.4–13.5, n=5) | – | 0/0/0/0 | 0.36× | – | – | – |
| cpu_core_pct / 100 planes | 115 % (IQR 114–115, 114–115, n=5) | – | 49.7 % (IQR 49.6–51.7, 49.2–59.2, n=5) | – | 0/0/0/0 | 0.43× | – | – | – |
| cpu_core_pct / 1000 planes | 122 % (IQR 122–123, 122–125, n=5) | – | 49.3 % (IQR 49.2–49.4, 49.2–49.6, n=5) | – | 0/0/0/0 | 0.40× | – | – | – |
| cpu_core_pct / 5000 planes | 149 % (IQR 149–149, 149–150, n=5) | – | 53.9 % (IQR 53.7–53.9, 53.6–53.9, n=5) | – | 0/0/0/0 | 0.36× | – | – | – |

![CPU](cpu.svg)

## RAM

Lower is better for every metric here. Cells show median (IQR q1–q3, min–max, n). Only runs with status ok enter the statistics; other runs are counted in the replaced column. Ratios are median(rust or rust-1t) / median(C# runtime). – means no data for that runtime.

| Metric | net48 | net8 | rust | rust-1t | replaced (net48/net8/rust/rust-1t) | rust vs net48 | rust vs net8 | rust-1t vs net48 | rust-1t vs net8 |
|---|---|---|---|---|---|---|---|---|---|
| ram_peak_idle | 253 MiB (IQR 252–255, 244–266, n=20) | – | 93.4 MiB (IQR 93.0–93.7, 92.7–96.0, n=20) | – | 0/0/0/0 | 0.37× | – | – | – |
| ram_peak_load / 100 planes | 252 MiB (IQR 251–259, 243–260, n=5) | – | 93.0 MiB (IQR 92.7–93.3, 92.4–94.3, n=5) | – | 0/0/0/0 | 0.37× | – | – | – |
| ram_peak_load / 1000 planes | 260 MiB (IQR 257–278, 247–281, n=5) | – | 98.4 MiB (IQR 93.4–98.5, 93.3–99.6, n=5) | – | 0/0/0/0 | 0.38× | – | – | – |
| ram_peak_load / 5000 planes | 301 MiB (IQR 291–339, 290–339, n=5) | – | 104 MiB (IQR 103–111, 103–113, n=5) | – | 0/0/0/0 | 0.35× | – | – | – |
| ram_private_idle | 192 MiB (IQR 188–193, 172–194, n=20) | – | 294 MiB (IQR 293–295, 292–296, n=20) | – | 0/0/0/0 | 1.53× | – | – | – |
| ram_private_load / 100 planes | 187 MiB (IQR 187–187, 176–188, n=5) | – | 296 MiB (IQR 295–296, 295–296, n=5) | – | 0/0/0/0 | 1.58× | – | – | – |
| ram_private_load / 1000 planes | 206 MiB (IQR 206–208, 198–208, n=5) | – | 298 MiB (IQR 298–298, 298–299, n=5) | – | 0/0/0/0 | 1.45× | – | – | – |
| ram_private_load / 5000 planes | 250 MiB (IQR 246–251, 245–255, n=5) | – | 307 MiB (IQR 307–307, 307–308, n=5) | – | 0/0/0/0 | 1.23× | – | – | – |

![RAM](ram.svg)

## Size

Lower is better for every metric here. Cells show median (IQR q1–q3, min–max, n). Only runs with status ok enter the statistics; other runs are counted in the replaced column. Ratios are median(rust or rust-1t) / median(C# runtime). – means no data for that runtime.

| Metric | net48 | net8 | rust | rust-1t | replaced (net48/net8/rust/rust-1t) | rust vs net48 | rust vs net8 | rust-1t vs net48 | rust-1t vs net8 |
|---|---|---|---|---|---|---|---|---|---|
| size_download | 23.0 MiB (IQR 23.0–23.0, 23.0–23.0, n=1) | – | 32.9 MiB (IQR 32.9–32.9, 32.9–32.9, n=1) | – | 0/0/0/0 | 1.43× | – | – | – |
| size_firstrun_data | 466 MiB (IQR 466–466, 466–466, n=1) | – | 254 MiB (IQR 254–254, 254–254, n=1) | – | 0/0/0/0 | 0.55× | – | – | – |
| size_installed | 53.9 MiB (IQR 53.9–53.9, 53.9–53.9, n=1) | – | 77.3 MiB (IQR 77.3–77.3, 77.3–77.3, n=1) | – | 0/0/0/0 | 1.43× | – | – | – |

![Size](size.svg)

## Limits

- The runs happen in a virtual machine, not on bare metal.
- The ADS-B feed is synthetic (replayed), not live traffic.
- Station and data were chosen by the author.
- The benchmark author is also the author of the port.
- Golden cases left out of `elevation_tilegen`: `downsample` and `downsample_deviation`
  (`ConvertSRTM1ToSRTM3File`, SRTM1 to SRTM3 conversion) and `compare`
  (`CompareFilesHGT`). They are separate tool functions, not tile generation. The
  benchmark times the tile generator only (spec section 3). All other golden cases of the
  six functions are timed. The 8 `source` cases are the inputs of the tile cases.
- SQLite in the timed Rust region. The tile cache is warm: the second pass loads no new
  tile. These lookups still query SQLite on every call. They are the shipped code path
  and are kept:
  - Every `PropagationEngine::create_path` first looks up a stored elevation path
    (`ElevationStore::find_path`). That is one `SELECT` per call, which finds no row
    because `save = false`. Per `propagation_path` call: 560.
  - Every horizon azimuth goes through `find_or_create_path_from_bearing`. That is one
    `SELECT` per azimuth, which finds no row. Per `propagation_horizon` call:
    16 x 360 = 5760.
  - A sample in a tile that the store does not hold is not cached as missing. Each such
    sample runs a tile `SELECT` that finds no row. The fixture covers 50..52 N /
    10..14 E. Paths that leave it hit this on every out-of-area sample. Estimate per call
    (sample positions recomputed from the golden inputs; ASTER3 averaging approximated):
    `elevation_path` about 5,100 of 61,300 samples (8 %), `propagation_path` about
    16,700 of 203,500 (8 %), `propagation_horizon` about 196,900 of 722,900 (27 %).
  - The C# copies in `tools/golden-harness` keep tiles in an in-memory dictionary and do
    no database access. The upstream program also asks its database for missing tiles,
    but the copies removed that. So these Rust numbers include database work that the
    C# numbers do not.
- `propagation_horizon` runs its 360 azimuths on the rayon thread pool (shipped
  `create_horizon`). The C# copy runs them in one sequential loop. On the 4-CPU bench VM
  the Rust number uses up to 4 cores. The orchestrator also runs the whole Rust bench
  with `RAYON_NUM_THREADS=1`. Those rows have `runtime = rust-1t`.
- `elevation_tilegen` file I/O. Both sides read each source file inside the timed call
  and write one `.loc` file per built tile. Rust `write_loc` (shipped) writes
  `<tile>.loc.part`, sets its modification time, calls `sync_all` (an fsync:
  `F_FULLFSYNC` on macOS, `FlushFileBuffers` on Windows) and renames the file. The C#
  copy (`File.WriteAllBytes` plus `SetCreationTimeUtc` and `SetLastWriteTimeUtc`) does
  not fsync. The tile generator numbers therefore measure mostly disk behaviour, and the
  Rust side pays one fsync per tile that the C# side does not.
- Validation: five functions compare every number with absolute tolerance 1e-9 and pass on
  both runtimes (quick run 2026-12-02, max deviation: `propagation_horizon` 1.1e-16,
  `elevation_path` 0, `nearest_planes` 6.4e-13, `adsb_decoder` 0, `elevation_tilegen` 0).
  `propagation_path` uses the rules of the next paragraph.
- Ill-conditioned intersection probes, the same criterion as `affected_by_344` in
  `path_golden.rs` (plane at the path midpoint or on the station-1 meridian, path length
  > 0). `path_golden.rs` does not compare these with the C# value either.
- `net48` only, class "net48 degenerate path (length < step)": every deviating
  `info_points` `h1`/`h2` and `intersection_point` `min_h` value of a path shorter than one
  step width, including zero distance. In the golden set these are the zero-distance path
  (50.0013, 10.0027 to itself) and the path 51.0, 11.0 to 51.0, 11.0005 (about 35 m). .NET
  Framework gives `-Infinity` or a different finite height there (-2.03e7 or -7.54e7 m
  against the golden -1.69e7 m).
- `net8` (.NET 8.0.34): 216 values excused as ill-conditioned probes; the rest passes, max
  deviation 1.3e-8 (last-digit differences in heights of 1e4 to 1e6 m).
- `net48` (.NET Framework 4.8.4614.0): 132 values excused as ill-conditioned probes, 129 as
  degenerate path (length < step); the rest passes, max deviation 1.9e-9.
- `nearest_planes`: the upstream `GetNearestPlanes` writes `Lat`, `Lon` and `Time` back into
  the caller's `PlaneInfo` objects. Each C# pass first writes the golden values back (176
  objects, 3 properties each) inside the timed call. The Rust function does not change its
  input and has no such step.
- `elevation_tilegen`: upstream `ProcessTile` skips a tile whose `.loc` file exists
  (`File.Exists` per tile). Each C# call gets a fresh, empty output tree. The old tree is
  deleted and the new one created before the call, outside the timed region. The C# call
  still pays one `File.Exists` per tile; the Rust "exists" check answers no without a file
  system call.
- `adsb_decoder`: 4 steps of the `rejects` scenario throw in C# (caught, like the golden
  harness). The exception cost is part of the C# time; Rust returns an error value.
- Bitness: the shipped `AirScout.exe` and its DLLs are AnyCPU without `32BITPREF` and run
  64-bit on the VM; both C# builds run as 64-bit processes too (see `compute-cases.md`).
- The VM has the .NET 8 SDK only under `C:\bench\tools\dotnet` (no machine-wide runtime), so
  the `net8` build runs as `dotnet BenchHarness.dll`; the apphost `.exe` finds no runtime.
- Machine: Windows 10 22H2 VM, 4 vCPU (Xeon E3-1220), 4 GB RAM, 1920x1080. The spec asked
  for 8 GB. Windows is not activated. Windows Update was paused, Defender excludes the
  bench folder and both programs' state folders, power plan "High performance".
- Network: both programs are blocked from the network by the Windows firewall, except that
  the original may reach `www.airscout.eu`. It registers there on every start and shows a
  modal error box when that fails, which a real user with internet never sees (owner
  decision 2026-12-02, see `pilot/README.md`). Map tiles come from each program's own
  prepared cache.
- Different defaults, kept as shipped: the original opens the map at zoom 6, AirScout-RS
  at zoom 3; AirScout-RS draws the station markers and uses a dark basemap. Both windows
  are maximized and Play is pressed, because both programs only process planes in Play.
- T2 (first feed request) is not the same event on both sides. The original starts its
  feed at program start; AirScout-RS starts it only when Play is pressed, and its first
  request comes about 30 s after Play. `startup_t2` therefore measures that behaviour, not
  start-up work.
- Feed requests per 300 s load window: 5 on both sides, except the original at 5000 planes
  with 4 in every run. It processes fewer feed updates at that level, so its CPU number
  there covers somewhat less work.
- Private memory (`ram_private_*`) and peak working set (`ram_peak_*`) answer different
  questions and point in different directions: AirScout-RS commits more private memory,
  the original keeps more pages resident.
- `size_firstrun_data` is the prepared state folder after the first start, with each
  program's own databases and caches; the two folders do not hold the same content.
- `elevation_tilegen` in Rust calls `sync_all` once per written tile (shipped code); C# does
  not sync. This is a likely cause of much of the gap, but it was not measured separately.
