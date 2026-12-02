# Compute cases

What one timed call does on the Rust side (`crates/as-bench`). The C# bench harness
(`tools/bench-harness`) must do the same work per call. One call is one pass over all
listed golden cases of the function, in golden-file order. All inputs are loaded before
timing. The bench aborts with exit code 2 if a pass does not give one result per case.

| CSV `case` | Golden file | Cases per call | Rust function per case | C# counterpart |
|---|---|---|---|---|
| `propagation_path` | `propagation_path.json` | 2156: 560 `create_path`, 42 `info_points`, 42 `mid_point`, 1512 `intersection_point` | `PropagationEngine::create_path(Globe, params, save=false, None)` after `set_near_field_suppression_m(nf)`, then `PropagationPath::info_points` / `mid_point` / `intersection_point(plane_lat, plane_lon, plane_brg, maxdistance)` on the path created last | `UpstreamPropagationDb.PropagationPathCreateFromLatLon` (with `NearFieldSuppression = nf`), then `GetInfoPoints` / `GetMidPoint` / `GetIntersectionPoint` on that path |
| `propagation_horizon` | `propagation_horizon.json` | 58: 16 `horizon`, 42 `epsilon_max_from_path` | `PropagationEngine::create_horizon(Globe, params, None, save=false, None, no-op progress)` after `set_near_field_suppression_m(nf)`; `epsilon_max_from_path` on a copy of the `elv` argument | `UpstreamHorizon.PropagationHorizonCreate`; `UpstreamHorizon.EpsilonMaxFromPath` on a `Clone()` of the `elv` argument |
| `elevation_path` | `elevation_path.json` | 56 `create_path` | `ElevationStore::create_path(model, lat1, lon1, lat2, lon2, step, save=false, None)` | `UpstreamElevationDb.ElevationPathCreateFromLatLon` |
| `nearest_planes` | `nearest_planes.json` | 10: 9 `nearest` (1 call each), 1 `nearest_multi` (2 calls) | `as_aircraft::crossing::get_nearest_planes(at, path, planes, max_radius, 10, 12200, 1000)` | `UpstreamNearestPlanes.GetNearestPlanes` |
| `adsb_decoder` | `adsb_decoder.json` | 8 `scenario` | Per scenario a fresh `Decoder::with_clock(5, fake clock)`, then each step in order: `decode_message(raw, now, None)` (`op = d`) or `planes()` (`op = p`), with the clock set to `t` first | Per scenario a fresh `ADSBDecoder` with `FakeClock.UtcNow = t0 + t`: `DecodeMessage(raw, now, false)` or `GetPlanes()` |
| `elevation_tilegen` | `elevation_tilegen.json` | 2016 tiles from 5 sources: 864 `srtm_tile` (N50E011.hgt, S01W002.hgt, N50E010.hgt, 288 each), 1152 `globe_tile` (C10G, G10G, one 576-tile block each) | Per source: `identify(path)` and `std::fs::read(path)` (inside the call, like `ProcessTile`), then `srtm_tiles(src, data, now, never-exists)` for an SRTM source or `globe_tile(src, data, gi, now)` for each of the 576 positions of the golden block of a GLOBE source; `write_loc(out/<source>, tile)` for every built tile | `UpstreamTileGen.ProcessTile(path, dest, i0, j0, i1, j1)` per source, with the loop values of `TileGenCases.cs` |

## Inputs per function

- Elevation data: the GLOBE fixture tiles (`tests/fixtures/elevation/GLOBE/JO/*.zip`, 1152
  tiles). The store bounds are 50..52 N / 10..14 E, like `Program.FixtureDb`.
  - `elevation_path`: two stores, one with `COMPLETE` set and one without. Each holds the
    GLOBE tiles under GLOBE and under ASTER3. A case uses the store that matches its
    `complete` argument. The stores are shared across models and step widths and stay
    warm across calls. The C# side should build its eight group databases (complete,
    model, step) once before timing and reuse them.
  - `propagation_path` and `propagation_horizon`: one store, GLOBE only, complete.
- Tile cache: 4096 tiles per model. Before timing, the bench runs two passes and fails if
  the tile cache still grows on the second one.
- `nearest_planes`: the path and plane list of each case are rebuilt from the golden
  arguments before timing (`crossing_golden.rs`). The time is `2023-11-14T22:00:00Z`, the
  second `nearest_multi` call is 30 s later. The Rust function does not change its input.
  The C# copy writes the analysed position and time back into the caller's `PlaneInfo`
  objects. For identical work per pass, the C# side needs the original plane list on
  every pass.
- `adsb_decoder`: `t0 = 2026-11-23T12:00:00Z`. The fake clock is an atomic integer in Rust
  and a static field in C#.
- `elevation_tilegen`: the synthetic sources are written to disk from the golden `source`
  cases (the `TileGenCases.cs` rules) before timing. Each timed call identifies and reads
  every source file again, as C# `ProcessTile` opens and reads its file per call. The
  GLOBE block positions are found once before timing. `now` is the golden `last_updated`. Each call writes into the same output tree and overwrites the
  `.loc` files. The "exists" check always answers no, which is the state of a fresh tree.

## Timing

- `runtime` column: `rust`, or `rust-1t` when the bench runs with `RAYON_NUM_THREADS=1`
  (the orchestrator's extra single-thread run; only `propagation_horizon` uses rayon).

- `propagation_path`, `propagation_horizon`, `elevation_path`, `nearest_planes`,
  `adsb_decoder`: 1 s warm-up, then 30 samples. Each sample is a batch of calls lasting at
  least 100 ms. The batch size doubles from 1 until one batch reaches 100 ms.
- `elevation_tilegen`: one validation call, then 10 samples of one call each.
- `--quick`: 0.1 s warm-up, 3 samples, 10 ms batches, 3 tile generator samples. Rows get
  `;quick` in `note`.
- Every call returns a checksum over its results, passed through `std::hint::black_box`.
  The `note` column holds the checksum of the validation pass. The bench checks the
  result count and the checksum again after timing.

## Bitness (C# side)

The shipped original in `C:\bench\apps\original` (checked 2026-12-02 from the PE and CLR
headers): `AirScout.exe` and every `ScoutBase*.dll` and `AirScout.*.dll` are PE32, ILONLY,
`32BITREQ` off and `32BITPREF` off, so AnyCPU. On the 64-bit VM the original runs as a 64-bit
process. `tools/bench-harness` therefore builds `net48` as AnyCPU with `Prefer32Bit` false
(the same CLR flags) and runs it as a 64-bit process. `net8` builds AnyCPU and runs x64.
The harness prints the process bitness at start (`runtime net48 (..., 64-bit)`).
