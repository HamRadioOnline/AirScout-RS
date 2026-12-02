//! The six timed functions. One call of [`Case::run`] is one pass over all golden cases of
//! that function, in golden order, with the inputs the C# golden harness used
//! (`tools/golden-harness/*.cs`). Everything is loaded before timing; see
//! `docs/benchmarks/compute-cases.md` for the exact per-pass work.

use as_adsb::decoder::Decoder;
use as_aircraft::crossing::get_nearest_planes;
use as_aircraft::{PlaneCategory, PlaneInfo};
use as_elevation::{DbStatus, ElevationModel, ElevationStore, ElevationTile};
use as_geo::latlon::GRect;
use as_golden::{num, Case as GoldenCase, Golden};
use as_propagation::{
    epsilon_max_from_path, HorizonParams, PathParams, PropagationEngine, PropagationPath,
};
use chrono::{DateTime, Duration, TimeZone, Utc};
use elevation_tile_gen::source::identify;
use elevation_tile_gen::tiles::{
    globe_indices, globe_tile, globe_tile_index, srtm_tiles, write_loc, GlobeIndex, Outcome,
};
use serde_json::Value;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

/// Names of all cases, in run order.
pub const NAMES: [&str; 6] = [
    "propagation_path",
    "propagation_horizon",
    "elevation_path",
    "nearest_planes",
    "adsb_decoder",
    "elevation_tilegen",
];

/// The outcome of one pass: how many golden cases produced a result, and a checksum over
/// the results.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pass {
    pub results: usize,
    pub checksum: u64,
}

/// One timed function.
pub struct Case {
    pub name: &'static str,
    /// Golden cases per pass; a pass must produce exactly this many results.
    pub inputs: usize,
    /// Timed one call per sample (the tile generator) instead of in batches.
    pub single: bool,
    pub run: Box<dyn FnMut() -> Pass>,
}

/// Build the case `name`.
pub fn build(name: &str) -> Result<Case, String> {
    match name {
        "propagation_path" => propagation_path(),
        "propagation_horizon" => propagation_horizon(),
        "elevation_path" => elevation_path(),
        "nearest_planes" => Ok(nearest_planes()),
        "adsb_decoder" => Ok(adsb_decoder()),
        "elevation_tilegen" => elevation_tilegen(),
        other => Err(format!("unknown case {other:?}")),
    }
}

/// FNV-style fold of result values into one `u64`.
#[derive(Default)]
struct Sum(u64);

impl Sum {
    fn u(&mut self, x: u64) {
        self.0 = (self.0 ^ x)
            .wrapping_mul(0x0000_0100_0000_01b3)
            .rotate_left(7);
    }
    fn f(&mut self, x: f64) {
        self.u(x.to_bits());
    }
    fn i(&mut self, x: i64) {
        self.u(x as u64);
    }
    fn b(&mut self, x: bool) {
        self.u(u64::from(x));
    }
}

// ---------------------------------------------------------------------------------------
// Elevation fixtures

/// Tile cache capacity per model: above the 1152 GLOBE fixture tiles, so a warm cache never
/// evicts.
const CACHE_TILES: usize = 4096;

/// Every GLOBE fixture tile (`tests/fixtures/elevation/GLOBE/JO/*.zip`), like
/// `Program.FixtureDb` of the golden harness.
fn globe_fixture_tiles() -> Result<Vec<ElevationTile>, String> {
    let base = as_golden::repo_root().join("tests/fixtures/elevation/GLOBE/JO");
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&base)
        .map_err(|e| format!("{}: {e}", base.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "zip"))
        .collect();
    paths.sort();
    let mut tiles = Vec::new();
    for path in paths {
        let file = std::fs::File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut z = zip::ZipArchive::new(file).map_err(|e| format!("{}: {e}", path.display()))?;
        for i in 0..z.len() {
            let mut s = String::new();
            z.by_index(i)
                .map_err(|e| e.to_string())?
                .read_to_string(&mut s)
                .map_err(|e| e.to_string())?;
            tiles.push(ElevationTile::from_loc_json(&s).map_err(|e| e.to_string())?);
        }
    }
    Ok(tiles)
}

/// A store in `dir` holding `tiles` under every model of `models`, bounds 50..52 / 10..14
/// (the harness `FixtureDb`), `COMPLETE` set when `complete`.
fn fixture_store(
    dir: &Path,
    tiles: &[ElevationTile],
    models: &[ElevationModel],
    complete: bool,
) -> Result<ElevationStore, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let store =
        ElevationStore::open_with_cache_capacity(dir, CACHE_TILES).map_err(|e| e.to_string())?;
    for &m in models {
        store
            .insert_tiles_atomic(m, tiles)
            .map_err(|e| e.to_string())?;
        if complete {
            store.set_status_bit(m, DbStatus::COMPLETE);
        }
    }
    store.set_bounds(GRect::new(50.0, 10.0, 52.0, 14.0));
    Ok(store)
}

fn model_from(s: &str) -> Result<ElevationModel, String> {
    match s {
        "GLOBE" => Ok(ElevationModel::Globe),
        "ASTER3" => Ok(ElevationModel::Aster3),
        o => Err(format!("unexpected model {o}")),
    }
}

/// Run `pass` twice and fail if a tile cache still grew on the second pass, i.e. the timed
/// passes would load tiles from SQLite.
fn check_warm(
    name: &str,
    stores: &[(&ElevationStore, ElevationModel)],
    pass: &mut dyn FnMut() -> Pass,
) -> Result<(), String> {
    let lens = || -> Vec<usize> { stores.iter().map(|(s, m)| s.cache_len(*m)).collect() };
    pass();
    let warm = lens();
    pass();
    let after = lens();
    if warm != after {
        return Err(format!(
            "{name}: tile cache still grows after a warm pass ({warm:?} -> {after:?})"
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------
// elevation_path

struct ElevationInput {
    complete: bool,
    model: ElevationModel,
    lat1: f64,
    lon1: f64,
    lat2: f64,
    lon2: f64,
    step: f64,
}

/// `ElevationStore::create_path` (`save = false`) for the 56 cases of `elevation_path.json`:
/// GLOBE and ASTER3 (fixture GLOBE tiles under both), complete and incomplete store.
fn elevation_path() -> Result<Case, String> {
    let g = as_golden::load("elevation_path.json");
    let inputs = g
        .by_fn("create_path")
        .map(|c| {
            Ok(ElevationInput {
                complete: c.b("complete"),
                model: model_from(&c.s("model"))?,
                lat1: c.f("lat1"),
                lon1: c.f("lon1"),
                lat2: c.f("lat2"),
                lon2: c.f("lon2"),
                step: c.f("step"),
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let tiles = globe_fixture_tiles()?;
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let models = [ElevationModel::Globe, ElevationModel::Aster3];
    let complete = Arc::new(fixture_store(
        &tmp.path().join("complete"),
        &tiles,
        &models,
        true,
    )?);
    let incomplete = Arc::new(fixture_store(
        &tmp.path().join("incomplete"),
        &tiles,
        &models,
        false,
    )?);
    let count = inputs.len();
    let (c2, i2) = (complete.clone(), incomplete.clone());
    let mut pass = move || {
        let _keep = &tmp;
        let mut sum = Sum::default();
        let mut results = 0;
        for c in &inputs {
            let store = if c.complete { &c2 } else { &i2 };
            if let Ok(Some(p)) =
                store.create_path(c.model, c.lat1, c.lon1, c.lat2, c.lon2, c.step, false, None)
            {
                sum.i(p.count as i64);
                sum.b(p.valid);
                for &e in &p.path {
                    sum.i(i64::from(e));
                }
                results += 1;
            }
        }
        Pass {
            results,
            checksum: sum.0,
        }
    };
    let stores: Vec<(&ElevationStore, ElevationModel)> = [&*complete, &*incomplete]
        .into_iter()
        .flat_map(|s| models.iter().map(move |&m| (s, m)))
        .collect();
    check_warm("elevation_path", &stores, &mut pass)?;
    Ok(Case {
        name: "elevation_path",
        inputs: count,
        single: false,
        run: Box::new(pass),
    })
}

// ---------------------------------------------------------------------------------------
// propagation_path

fn path_params(c: &GoldenCase) -> PathParams {
    PathParams {
        lat1: c.f("lat1"),
        lon1: c.f("lon1"),
        h1: c.f("h1"),
        lat2: c.f("lat2"),
        lon2: c.f("lon2"),
        h2: c.f("h2"),
        qrg_ghz: c.f("qrg"),
        radius_km: c.f("radius"),
        f1_clearance: c.f("f1"),
        step_width_m: c.f("step"),
        local_obstruction: c.f("lo"),
    }
}

enum PathOp {
    /// `PropagationPathCreateFromLatLon` with the near-field setting of the case.
    Create {
        near_field_m: f64,
        params: PathParams,
    },
    /// `GetInfoPoints` of the path created last.
    InfoPoints,
    /// `GetMidPoint` of the path created last.
    MidPoint,
    /// `GetIntersectionPoint` of the path created last.
    Intersection {
        lat: f64,
        lon: f64,
        bearing: f64,
        max_distance: f64,
    },
}

/// A store with the GLOBE fixture tiles (complete) and a propagation engine on it, like
/// `crates/as-propagation/tests/common/mod.rs::fixture_store`.
fn fixture_engine(dir: &Path) -> Result<(Arc<ElevationStore>, PropagationEngine), String> {
    let tiles = globe_fixture_tiles()?;
    let store = Arc::new(fixture_store(dir, &tiles, &[ElevationModel::Globe], true)?);
    let engine = PropagationEngine::open(store.clone(), dir).map_err(|e| e.to_string())?;
    Ok((store, engine))
}

/// All 2156 cases of `propagation_path.json` in golden order: each `create_path` case
/// computes a path (`PropagationEngine::create_path`, `save = false`); the
/// `info_points` / `mid_point` / `intersection_point` cases that follow it use that path,
/// exactly as the harness loop does.
fn propagation_path() -> Result<Case, String> {
    let g = as_golden::load("propagation_path.json");
    let ops = g
        .cases
        .iter()
        .map(|c| match c.func.as_str() {
            "create_path" => Ok(PathOp::Create {
                near_field_m: c.f("nf"),
                params: path_params(c),
            }),
            "info_points" => Ok(PathOp::InfoPoints),
            "mid_point" => Ok(PathOp::MidPoint),
            "intersection_point" => Ok(PathOp::Intersection {
                lat: c.f("plane_lat"),
                lon: c.f("plane_lon"),
                bearing: c.f("plane_brg"),
                max_distance: c.f("maxdistance"),
            }),
            other => Err(format!("propagation_path: unhandled fn {other}")),
        })
        .collect::<Result<Vec<_>, String>>()?;
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (store, engine) = fixture_engine(tmp.path())?;
    let count = ops.len();
    let mut pass = move || {
        let _keep = &tmp;
        let mut sum = Sum::default();
        let mut results = 0;
        let mut current: Option<PropagationPath> = None;
        for op in &ops {
            match op {
                PathOp::Create {
                    near_field_m,
                    params,
                } => {
                    engine.set_near_field_suppression_m(*near_field_m);
                    current = match engine.create_path(ElevationModel::Globe, params, false, None) {
                        Ok(Some(pp)) => {
                            sum.f(pp.eps1_min);
                            sum.f(pp.eps2_min);
                            sum.b(pp.valid);
                            sum.b(pp.local_obstructed);
                            results += 1;
                            Some(pp)
                        }
                        _ => None,
                    };
                }
                PathOp::InfoPoints => {
                    if let Some(points) = current.as_ref().and_then(|pp| pp.info_points()) {
                        for p in &points {
                            sum.f(p.lat);
                            sum.f(p.lon);
                            sum.f(p.h1);
                            sum.f(p.h2);
                            sum.f(p.f1);
                        }
                        results += 1;
                    }
                }
                PathOp::MidPoint => {
                    if let Some(pp) = &current {
                        let m = pp.mid_point();
                        sum.f(m.lat);
                        sum.f(m.lon);
                        results += 1;
                    }
                }
                PathOp::Intersection {
                    lat,
                    lon,
                    bearing,
                    max_distance,
                } => {
                    if let Some(pp) = &current {
                        match pp.intersection_point(*lat, *lon, *bearing, *max_distance) {
                            Some(ip) => {
                                sum.f(ip.lat);
                                sum.f(ip.lon);
                                sum.f(ip.qrb);
                                sum.f(ip.min_h);
                                sum.f(ip.dist1);
                                sum.f(ip.dist2);
                            }
                            None => sum.u(0),
                        }
                        results += 1;
                    }
                }
            }
        }
        Pass {
            results,
            checksum: sum.0,
        }
    };
    check_warm(
        "propagation_path",
        &[(&*store, ElevationModel::Globe)],
        &mut pass,
    )?;
    Ok(Case {
        name: "propagation_path",
        inputs: count,
        single: false,
        run: Box::new(pass),
    })
}

// ---------------------------------------------------------------------------------------
// propagation_horizon

enum HorizonOp {
    /// `PropagationHorizonCreate` (`create_horizon`, `save = false`).
    Horizon {
        near_field_m: f64,
        params: HorizonParams,
    },
    /// `EpsilonMaxFromPath` on a copy of the golden elevation profile.
    EpsilonMax {
        h1: f64,
        elv: Vec<i16>,
        dist: f64,
        step: f64,
        qrg: f64,
        f1: f64,
        max_elv: f64,
        radius: f64,
    },
}

/// All 58 cases of `propagation_horizon.json`: 16 horizons (360 azimuths each) and 42
/// `epsilon_max_from_path` calls on the profiles stored in the golden arguments.
fn propagation_horizon() -> Result<Case, String> {
    let g = as_golden::load("propagation_horizon.json");
    let ops = g
        .cases
        .iter()
        .map(|c| match c.func.as_str() {
            "horizon" => Ok(HorizonOp::Horizon {
                near_field_m: c.f("nf"),
                params: HorizonParams {
                    lat: c.f("lat"),
                    lon: c.f("lon"),
                    h: c.f("h"),
                    dist_km: c.f("dist"),
                    qrg_ghz: c.f("qrg"),
                    radius_km: c.f("radius"),
                    f1_clearance: c.f("f1"),
                    step_width_m: c.f("step"),
                },
            }),
            "epsilon_max_from_path" => Ok(HorizonOp::EpsilonMax {
                h1: c.f("h1"),
                elv: c.args["elv"]
                    .as_array()
                    .ok_or("elv is not an array")?
                    .iter()
                    .map(|v| v.as_i64().map(|x| x as i16).ok_or("elv value"))
                    .collect::<Result<_, _>>()?,
                dist: c.f("dist"),
                step: c.f("step"),
                qrg: c.f("qrg"),
                f1: c.f("f1"),
                max_elv: c.f("maxelv"),
                radius: c.f("radius"),
            }),
            other => Err(format!("propagation_horizon: unhandled fn {other}")),
        })
        .collect::<Result<Vec<_>, String>>()?;
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (store, engine) = fixture_engine(tmp.path())?;
    let count = ops.len();
    let mut pass = move || {
        let _keep = &tmp;
        let mut sum = Sum::default();
        let mut results = 0;
        for op in &ops {
            match op {
                HorizonOp::Horizon {
                    near_field_m,
                    params,
                } => {
                    engine.set_near_field_suppression_m(*near_field_m);
                    if let Ok(Some(h)) = engine.create_horizon(
                        ElevationModel::Globe,
                        params,
                        None,
                        false,
                        None,
                        &|_, _| {},
                    ) {
                        sum.b(h.valid);
                        for p in &h.horizon {
                            sum.f(p.dist);
                            sum.f(p.eps_min);
                            sum.i(i64::from(p.elv));
                        }
                        results += 1;
                    }
                }
                HorizonOp::EpsilonMax {
                    h1,
                    elv,
                    dist,
                    step,
                    qrg,
                    f1,
                    max_elv,
                    radius,
                } => {
                    let mut e = elv.clone();
                    let hp = epsilon_max_from_path(
                        *h1, &mut e, *dist, *step, *qrg, *f1, *max_elv, *radius,
                    );
                    sum.f(hp.dist);
                    sum.f(hp.eps_min);
                    sum.i(i64::from(hp.elv));
                    sum.u(e.len() as u64);
                    results += 1;
                }
            }
        }
        Pass {
            results,
            checksum: sum.0,
        }
    };
    check_warm(
        "propagation_horizon",
        &[(&*store, ElevationModel::Globe)],
        &mut pass,
    )?;
    Ok(Case {
        name: "propagation_horizon",
        inputs: count,
        single: false,
        run: Box::new(pass),
    })
}

// ---------------------------------------------------------------------------------------
// nearest_planes

fn crossing_at() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2023, 11, 14, 22, 0, 0)
        .single()
        .expect("valid time")
}

/// A crossing path from its golden array (`CrossingPaths` of `CrossingCases.cs`).
fn crossing_path(v: &Value) -> PropagationPath {
    let p: Vec<f64> = v
        .as_array()
        .map(|a| a.iter().filter_map(num).collect())
        .unwrap_or_default();
    let p = |i: usize| p.get(i).copied().unwrap_or(f64::NAN);
    PropagationPath::new(
        PathParams {
            lat1: p(0),
            lon1: p(1),
            h1: p(2),
            lat2: p(3),
            lon2: p(4),
            h2: p(5),
            qrg_ghz: 0.144,
            radius_km: 6371.0 * 1.33,
            f1_clearance: 0.6,
            step_width_m: 1000.0,
            local_obstruction: p(8),
        },
        p(6),
        p(7),
        true,
    )
}

/// The input plane list of a golden case (built as in `crossing_golden.rs`).
fn crossing_planes(v: &Value) -> Vec<PlaneInfo> {
    v.as_array()
        .map(|a| a.as_slice())
        .unwrap_or_default()
        .iter()
        .map(|p| {
            let f = |k: &str| num(&p[k]).unwrap_or(f64::NAN);
            PlaneInfo::new(
                crossing_at() + Duration::milliseconds((f("time") * 1000.0) as i64),
                p["call"].as_str().unwrap_or_default(),
                "D-AIZZ",
                p["hex"].as_str().unwrap_or_default(),
                f("lat"),
                f("lon"),
                f("track"),
                f("alt"),
                f("speed"),
                "A320",
                "Airbus",
                "A320",
                PlaneCategory::Medium,
            )
        })
        .collect()
}

enum CrossingOp {
    Nearest {
        path: PropagationPath,
        planes: Vec<PlaneInfo>,
        max_radius: f64,
    },
    /// Two paths in sequence on one plane list, the second 30 s later.
    Multi {
        path1: PropagationPath,
        path2: PropagationPath,
        planes: Vec<PlaneInfo>,
    },
}

fn sum_planes(sum: &mut Sum, planes: &[PlaneInfo]) {
    sum.u(planes.len() as u64);
    for p in planes {
        sum.i(i64::from(p.potential));
        sum.f(p.lat);
        sum.f(p.lon);
        sum.f(p.int_qrb);
        sum.f(p.alt_diff);
        sum.f(p.eps1);
        sum.f(p.eps2);
        sum.f(p.theta1);
        sum.f(p.theta2);
        sum.f(p.angle);
        sum.f(p.squint);
    }
}

/// `get_nearest_planes` for the 10 cases of `nearest_planes.json` (9 `nearest`, 1
/// `nearest_multi` with two calls). The plane lists are built before timing; the function
/// does not change them.
fn nearest_planes() -> Case {
    let g = as_golden::load("nearest_planes.json");
    let ops: Vec<CrossingOp> = g
        .cases
        .iter()
        .map(|c| {
            if c.func == "nearest" {
                CrossingOp::Nearest {
                    path: crossing_path(&c.args["path"]),
                    planes: crossing_planes(&c.args["planes"]),
                    max_radius: c.f("max_radius"),
                }
            } else {
                CrossingOp::Multi {
                    path1: crossing_path(&c.args["paths"][0]),
                    path2: crossing_path(&c.args["paths"][1]),
                    planes: crossing_planes(&c.args["planes"]),
                }
            }
        })
        .collect();
    let (md, ma, mdl) = (10.0, 12200.0, 1000.0);
    let at = crossing_at();
    let count = ops.len();
    let pass = move || {
        let mut sum = Sum::default();
        for op in &ops {
            match op {
                CrossingOp::Nearest {
                    path,
                    planes,
                    max_radius,
                } => {
                    let r = get_nearest_planes(at, path, planes, *max_radius, md, ma, mdl);
                    sum_planes(&mut sum, &r);
                }
                CrossingOp::Multi {
                    path1,
                    path2,
                    planes,
                } => {
                    let r1 = get_nearest_planes(at, path1, planes, 0.0, md, ma, mdl);
                    let r2 = get_nearest_planes(
                        at + Duration::seconds(30),
                        path2,
                        planes,
                        0.0,
                        md,
                        ma,
                        mdl,
                    );
                    sum_planes(&mut sum, &r1);
                    sum_planes(&mut sum, &r2);
                }
            }
        }
        Pass {
            results: ops.len(),
            checksum: sum.0,
        }
    };
    Case {
        name: "nearest_planes",
        inputs: count,
        single: false,
        run: Box::new(pass),
    }
}

// ---------------------------------------------------------------------------------------
// adsb_decoder

fn adsb_t0() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 23, 12, 0, 0)
        .single()
        .expect("valid time")
}

struct AdsbStep {
    /// Milliseconds after `adsb_t0`.
    ms: i64,
    /// `Some(raw)`: `DecodeMessage`; `None`: `GetPlanes`.
    raw: Option<String>,
}

/// The 8 scenarios of `adsb_decoder.json`: per scenario a fresh `Decoder` (TTL 5 min) on a
/// fake clock, then its steps in order (`decode_message` or `planes`).
fn adsb_decoder() -> Case {
    let g = as_golden::load("adsb_decoder.json");
    let scenarios: Vec<Vec<AdsbStep>> = g
        .by_fn("scenario")
        .map(|c| {
            c.args["steps"]
                .as_array()
                .map(|a| a.as_slice())
                .unwrap_or_default()
                .iter()
                .map(|st| AdsbStep {
                    ms: (st["t"].as_f64().unwrap_or(f64::NAN) * 1000.0).round() as i64,
                    raw: (st["op"] == "d")
                        .then(|| st["raw"].as_str().unwrap_or_default().to_string()),
                })
                .collect()
        })
        .collect();
    let count = scenarios.len();
    let t0 = adsb_t0();
    let clock = Arc::new(AtomicI64::new(0));
    let pass = move || {
        let mut sum = Sum::default();
        for steps in &scenarios {
            clock.store(0, Ordering::Relaxed);
            let ck = clock.clone();
            let mut dec = Decoder::with_clock(
                5,
                Box::new(move || t0 + Duration::milliseconds(ck.load(Ordering::Relaxed))),
            );
            for st in steps {
                clock.store(st.ms, Ordering::Relaxed);
                let now = t0 + Duration::milliseconds(st.ms);
                match &st.raw {
                    Some(raw) => sum.b(dec.decode_message(raw, now, None).is_err()),
                    None => {
                        let planes = dec.planes();
                        sum.u(planes.len() as u64);
                        for p in &planes {
                            sum.f(p.lat);
                            sum.f(p.lon);
                        }
                    }
                }
            }
        }
        Pass {
            results: scenarios.len(),
            checksum: sum.0,
        }
    };
    Case {
        name: "adsb_decoder",
        inputs: count,
        single: false,
        run: Box::new(pass),
    }
}

// ---------------------------------------------------------------------------------------
// elevation_tilegen

/// A synthetic source of a golden `source` case (rows, columns, fill and void rectangles),
/// the same rules as `TileGenCases.cs` and `crates/elevation-tile-gen/tests/common`.
struct Synth {
    name: String,
    kind: String,
    rows: usize,
    cols: usize,
    fill: Vec<Vec<i64>>,
    voids: Vec<Vec<i64>>,
    downsample: bool,
}

fn rects(v: &Value) -> Vec<Vec<i64>> {
    v.as_array()
        .map(|a| a.as_slice())
        .unwrap_or_default()
        .iter()
        .map(|r| {
            r.as_array()
                .map(|a| a.as_slice())
                .unwrap_or_default()
                .iter()
                .filter_map(Value::as_i64)
                .collect()
        })
        .collect()
}

impl Synth {
    fn from_case(c: &GoldenCase) -> Self {
        Self {
            name: c.s("name"),
            kind: c.s("kind"),
            rows: c.i("rows") as usize,
            cols: c.i("cols") as usize,
            fill: rects(&c.args["fill"]),
            voids: rects(&c.args["voids"]),
            downsample: c.args.get("formula").and_then(Value::as_str) == Some("downsample"),
        }
    }

    fn big_endian(&self) -> bool {
        self.kind != "GLOBE"
    }

    fn value(&self, r: usize, c: usize) -> i16 {
        let (r, c) = (r as i64, c as i64);
        let inside = |q: &[i64]| q.len() >= 4 && r >= q[0] && r < q[1] && c >= q[2] && c < q[3];
        if let Some(v) = self.voids.iter().find(|q| inside(q)) {
            return v.get(4).copied().unwrap_or(0) as i16;
        }
        if self.fill.iter().any(|q| inside(q)) {
            return if self.downsample {
                (((r * 7 + c * 3) % 3000) - 100) as i16
            } else {
                (((r * 31 + c * 17) % 5200) - 700) as i16
            };
        }
        0
    }

    fn row_bytes(&self, r: usize) -> Vec<u8> {
        (0..self.cols)
            .flat_map(|c| {
                let v = self.value(r, c);
                if self.big_endian() {
                    v.to_be_bytes()
                } else {
                    v.to_le_bytes()
                }
            })
            .collect()
    }

    /// Write the file to `dir` (GLOBE sparse: only the rows that touch a rectangle).
    fn write(&self, dir: &Path) -> std::io::Result<PathBuf> {
        let path = dir.join(&self.name);
        let mut f = std::fs::File::create(&path)?;
        f.set_len((self.rows * self.cols * 2) as u64)?;
        let rows: Vec<usize> = if self.big_endian() {
            (0..self.rows).collect()
        } else {
            let mut rows: Vec<usize> = self
                .fill
                .iter()
                .chain(self.voids.iter())
                .filter(|q| q.len() >= 2)
                .flat_map(|q| q[0].max(0) as usize..q[1].max(0) as usize)
                .filter(|&r| r < self.rows)
                .collect();
            rows.sort_unstable();
            rows.dedup();
            rows
        };
        for r in rows {
            f.seek(SeekFrom::Start((r * self.cols * 2) as u64))?;
            f.write_all(&self.row_bytes(r))?;
        }
        Ok(path)
    }
}

/// One `ProcessTile` call: the source file on disk and its output tree.
struct TileJob {
    path: PathBuf,
    out: PathBuf,
    /// GLOBE: the 576 positions of the golden `(i0, j0, i1, j1)` block. SRTM: `None`, all
    /// 288 tiles.
    block: Option<Vec<GlobeIndex>>,
}

/// The golden `last_updated` of the written tiles.
fn tilegen_now(g: &Golden) -> Result<DateTime<Utc>, String> {
    let s = g
        .cases
        .iter()
        .find_map(|c| c.result.get("last_updated").and_then(Value::as_str))
        .ok_or("no written tile case")?;
    Ok(DateTime::parse_from_rfc3339(s)
        .map_err(|e| e.to_string())?
        .with_timezone(&Utc))
}

/// The five tile-generating sources of `elevation_tilegen.json` (3 SRTM files, 2 GLOBE
/// blocks), 2016 tiles per pass: build every tile, write each built one with `write_loc`.
/// The `downsample`, `downsample_deviation` and `compare` cases are not tile generation
/// and are left out (see `docs/benchmarks/limits-notes.md`).
fn elevation_tilegen() -> Result<Case, String> {
    let g = as_golden::load("elevation_tilegen.json");
    let now = tilegen_now(&g)?;
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let src_dir = tmp.path().join("src");
    std::fs::create_dir_all(&src_dir).map_err(|e| e.to_string())?;
    let mut sources: Vec<String> = Vec::new();
    for c in g.by_fn("srtm_tile").chain(g.by_fn("globe_tile")) {
        let s = c.s("source");
        if !sources.contains(&s) {
            sources.push(s);
        }
    }
    let mut jobs = Vec::new();
    let mut count = 0;
    for name in &sources {
        let sc = g
            .by_fn("source")
            .find(|c| c.args["name"] == name.as_str())
            .ok_or_else(|| format!("no source case {name}"))?;
        let path = Synth::from_case(sc)
            .write(&src_dir)
            .map_err(|e| format!("{name}: {e}"))?;
        // identified here once to find the GLOBE block; the timed call identifies and
        // reads the file again, like `ProcessTile`
        let src = identify(&path)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("{name}: not a source"))?;
        let out = tmp.path().join("out").join(name);
        let srtm = g
            .by_fn("srtm_tile")
            .filter(|c| c.s("source") == *name)
            .count();
        if srtm > 0 {
            count += srtm;
            jobs.push(TileJob {
                path,
                out,
                block: None,
            });
            continue;
        }
        let golden: Vec<String> = g
            .by_fn("globe_tile")
            .filter(|c| c.s("source") == *name)
            .map(|c| c.s("tile"))
            .collect();
        let first = globe_indices(&src)
            .find(|&gi| Some(&globe_tile_index(&src, gi)) == golden.first())
            .ok_or_else(|| format!("{name}: first golden tile not found"))?;
        let block: Vec<GlobeIndex> = globe_indices(&src)
            .filter(|gi| (gi.i0, gi.j0, gi.i1, gi.j1) == (first.i0, first.j0, first.i1, first.j1))
            .collect();
        count += golden.len();
        jobs.push(TileJob {
            path,
            out,
            block: Some(block),
        });
    }
    let sum_tile = |sum: &mut Sum, t: &ElevationTile, out: &Path| -> bool {
        sum.i(i64::from(t.min_elv));
        sum.i(i64::from(t.max_elv));
        sum.u(t.elv.len() as u64);
        write_loc(out, t).is_ok()
    };
    let pass = move || {
        let _keep = &tmp;
        let mut sum = Sum::default();
        let mut results = 0;
        for job in &jobs {
            // inside the timed call, like `ProcessTile` (`IsSRTM3File`/`IsGLOBEFile`, then
            // `File.OpenRead`)
            let Ok(Some(src)) = identify(&job.path) else {
                continue;
            };
            let Ok(data) = std::fs::read(&job.path) else {
                continue;
            };
            let out = &job.out;
            match &job.block {
                None => {
                    // a fresh output tree per run: no `.loc` file exists yet
                    let Ok(outcomes) = srtm_tiles(&src, &data, now, &|_| false) else {
                        continue;
                    };
                    for o in &outcomes {
                        let ok = match o {
                            Outcome::Tile(t) => sum_tile(&mut sum, t, out),
                            Outcome::Void(_) => {
                                sum.u(1);
                                true
                            }
                            Outcome::Exists(_) => false,
                        };
                        results += usize::from(ok);
                    }
                }
                Some(block) => {
                    for &gi in block {
                        let ok = match globe_tile(&src, &data, gi, now) {
                            Ok(Some(t)) => sum_tile(&mut sum, &t, out),
                            Ok(None) => {
                                sum.u(2);
                                true
                            }
                            Err(_) => false,
                        };
                        results += usize::from(ok);
                    }
                }
            }
        }
        Pass {
            results,
            checksum: sum.0,
        }
    };
    Ok(Case {
        name: "elevation_tilegen",
        inputs: count,
        single: true,
        run: Box::new(pass),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_builds_a_case() {
        // the cheap ones; the elevation cases run in the CLI test
        for name in ["nearest_planes", "adsb_decoder"] {
            let mut c = build(name).unwrap();
            assert_eq!(c.name, name);
            let p = (c.run)();
            assert_eq!(p.results, c.inputs, "{name}");
            assert_eq!((c.run)(), p, "{name}: deterministic");
        }
        assert!(build("nope").is_err());
    }

    #[test]
    fn checksum_depends_on_every_value() {
        let mut a = Sum::default();
        a.f(1.0);
        a.f(2.0);
        let mut b = Sum::default();
        b.f(2.0);
        b.f(1.0);
        assert_ne!(a.0, b.0);
    }
}
