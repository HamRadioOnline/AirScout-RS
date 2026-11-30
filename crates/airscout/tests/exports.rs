//! Path CSV export and the plane history export (Task 9). No network, no display.
use airscout::analysis::{self, AnalysisJob};
use airscout::app::PathEntry;
use airscout::exports::{
    filter_plane_lists, path_file_name, plane_file_name, write_path_csv, write_plane_csv, HexOrCall,
};
use airscout::jobs::{JobCtx, JobEvent};
use airscout::services::ServiceEvent;
use as_aircraft::check::Lookup;
use as_aircraft::positions::{AircraftPosition, PositionDb};
use as_elevation::{ElevationModel, ElevationPath, ElevationStore, ElevationTile};
use as_geo::maidenhead;
use as_geo::propagation::epsilon_from_heights;
use as_propagation::{PathParams, PropagationPath};
use chrono::{DateTime, TimeZone, Utc};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

const HEADER: &str = "Distance[km];Lat[deg];Lon[deg];Elevation[m];Min_h1[m];Min_h2[m];Min_h[m];Max_h[m];F1[m];eps1[deg];eps2[deg];eps1_min[deg];eps2_min[deg];ElevationModel";

/// JO50 tiles with a ramp of 100 m + 1 m per grid cell column, so the profile is not flat.
fn tiles() -> Vec<ElevationTile> {
    let mut v = Vec::new();
    for a in 'A'..='X' {
        for b in 'A'..='X' {
            let index = format!("JO50{a}{b}");
            let r = maidenhead::bounds_from_loc(&index).unwrap();
            let base = 100 + (b as i16 - 'A' as i16) * 5;
            v.push(
                ElevationTile::new(
                    &index,
                    i32::from(base),
                    r.min_lat,
                    r.min_lon,
                    i32::from(base) + 10,
                    r.min_lat + 0.01,
                    r.min_lon + 0.02,
                    2,
                    2,
                    vec![base, base, base, base + 10],
                    Utc.with_ymd_and_hms(2026, 11, 1, 12, 0, 0).unwrap(),
                )
                .unwrap(),
            );
        }
    }
    v
}

fn params() -> PathParams {
    PathParams {
        lat1: 50.5,
        lon1: 11.0,
        h1: 150.0,
        lat2: 50.6,
        lon2: 11.2,
        h2: 210.0,
        qrg_ghz: 10.368,
        radius_km: 6371.0 * 4.0 / 3.0,
        f1_clearance: 0.6,
        step_width_m: 1000.0,
        local_obstruction: f64::MIN,
    }
}

fn entry() -> PathEntry {
    PathEntry {
        index: 0,
        call: "DX0AAA".into(),
        path: PropagationPath::new(params(), 0.001, 0.002, true),
        terrain: Vec::new(),
        my_gain_dbi: 0.0,
        dx_gain_dbi: 0.0,
    }
}

fn ctx() -> (JobCtx, Receiver<ServiceEvent>) {
    let (tx, rx) = channel();
    (JobCtx::new(1, Arc::new(AtomicBool::new(false)), tx), rx)
}

fn events(rx: &Receiver<ServiceEvent>) -> Vec<JobEvent> {
    rx.try_iter()
        .filter_map(|e| match e {
            ServiceEvent::Job { event, .. } => Some(event),
            _ => None,
        })
        .collect()
}

#[test]
fn path_csv_row_count_and_14_columns() {
    let dir = tempfile::tempdir().unwrap();
    ElevationStore::open(dir.path())
        .unwrap()
        .insert_tiles_atomic(ElevationModel::Globe, &tiles())
        .unwrap();
    let (ctx, rx) = ctx();
    analysis::run(
        &ctx,
        dir.path(),
        AnalysisJob::ExportPath {
            entry: Box::new(entry()),
            model: ElevationModel::Globe,
            max_alt_m: 12200.0,
            my_call: "DL/MY0AAA".into(),
            dx_call: "DX0AAA".into(),
        },
    );
    let file = dir
        .path()
        .join("Tmp/Path Information DL_MY0AAA to DX0AAA.csv");
    let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{file:?}: {e}"));
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], HEADER);
    let dist = entry().path.distance();
    let step = ElevationModel::Globe.default_step_width_m();
    let count = (dist * 1000.0 / step) as usize + 1;
    assert_eq!(lines.len() - 1, count);
    for l in &lines {
        assert_eq!(l.split(';').count(), 14, "{l}");
    }
    assert!(lines[1].ends_with(";GLOBE"));
    assert!(lines[1].starts_with("0;"));
    assert!(lines[2].starts_with("0.5;"));
    let ev = events(&rx);
    assert!(
        matches!(ev.last(), Some(JobEvent::Done(s)) if s.contains("Path Information DL_MY0AAA to DX0AAA.csv")),
        "{ev:?}"
    );
}

#[test]
fn path_csv_eps_values() {
    let pp = PropagationPath::new(params(), 0.001, 0.002, true);
    let mut elv = ElevationPath::new(50.5, 11.0, 50.6, 11.2, 1000.0);
    for (i, v) in elv.path.iter_mut().enumerate() {
        *v = 100 + i as i16 * 3;
    }
    let mut out = Vec::new();
    let cancel = AtomicBool::new(false);
    assert!(write_path_csv(&mut out, &pp, &elv, ElevationModel::Globe, 12200.0, &cancel).unwrap());
    let text = String::from_utf8(out).unwrap();
    let row: Vec<&str> = text.lines().nth(1 + 5).unwrap().split(';').collect();
    let p = params();
    let d = pp.distance();
    let e = f64::from(elv.path[5]);
    let deg = |r: f64| r / std::f64::consts::PI * 180.0;
    let num = |i: usize| row[i].parse::<f64>().unwrap();
    assert_eq!(num(0), 5.0);
    assert_eq!(num(3), e);
    assert_eq!(num(7), 12200.0);
    let eps1 = deg(epsilon_from_heights(p.h1, 5.0, e, p.radius_km));
    let eps2 = deg(epsilon_from_heights(p.h2, d - 5.0, e, p.radius_km));
    assert!((num(9) - eps1).abs() < 1e-12, "{} vs {eps1}", row[9]);
    assert!((num(10) - eps2).abs() < 1e-12, "{} vs {eps2}", row[10]);
    assert!((num(11) - deg(0.001)).abs() < 1e-12);
    assert!((num(12) - deg(0.002)).abs() < 1e-12);
    // Min_h is the larger of Min_h1 and Min_h2
    assert_eq!(num(6), num(4).max(num(5)));
    assert_eq!(row[13], "GLOBE");
}

#[test]
fn path_csv_cancel_stops_the_export() {
    let pp = PropagationPath::new(params(), 0.001, 0.002, true);
    let elv = ElevationPath::new(50.5, 11.0, 50.6, 11.2, 1000.0);
    let cancel = AtomicBool::new(true);
    let mut out = Vec::new();
    assert!(!write_path_csv(&mut out, &pp, &elv, ElevationModel::Globe, 1.0, &cancel).unwrap());
}

#[test]
fn file_names() {
    assert_eq!(
        path_file_name("A/B", "C/D"),
        "Path Information A_B to C_D.csv"
    );
    let t = |h, m, s| Utc.with_ymd_and_hms(2024, 5, 1, h, m, s).unwrap();
    assert_eq!(
        plane_file_name("ABC123", t(1, 2, 3), t(13, 14, 15)),
        "Plane History_ABC123_20240501_010203_to_20240501_131415.csv"
    );
}

#[test]
fn file_names_are_valid_on_windows() {
    let bad = "A/B\\C:D*E?F\"G<H>I|J";
    assert_eq!(
        path_file_name(bad, "X"),
        "Path Information A_B_C_D_E_F_G_H_I_J to X.csv"
    );
    let t = Utc.with_ymd_and_hms(2024, 5, 1, 1, 2, 3).unwrap();
    let n = plane_file_name(bad, t, t);
    assert!(
        !n.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']),
        "{n}"
    );
}

struct Lines;
impl Lookup for Lines {
    fn airline_by_icao(&self, icao: &str) -> bool {
        icao == "DLH"
    }
    fn airline_by_iata(&self, _: &str) -> bool {
        false
    }
    fn registration_by_reg(&self, _: &str) -> bool {
        false
    }
    fn airport_by_icao(&self, _: &str) -> bool {
        false
    }
    fn type_by_icao(&self, _: &str) -> bool {
        false
    }
    fn registration_min_len(&self) -> usize {
        2
    }
    fn type_icao_min_len(&self) -> usize {
        2
    }
}

#[test]
fn plane_lists_filtered() {
    let hexes = ["abc123", "ABCDEF", "XYZ123", "12345", "1234567", "ABCDEF"]
        .map(String::from)
        .to_vec();
    let calls = ["DLH123", "DLH", "DLH-12", "XXX999", "dlh9ab"]
        .map(String::from)
        .to_vec();
    let cancel = AtomicBool::new(false);
    let (h, c) = filter_plane_lists(hexes, calls, &Lines, &cancel).unwrap();
    // upper-cased, 6 hex digits, no duplicates
    assert_eq!(h, ["ABC123", "ABCDEF"]);
    // at least 4 characters, no '-', known airline
    assert_eq!(c, ["DLH123", "DLH9AB"]);
}

fn at(s: i64) -> DateTime<Utc> {
    Utc.timestamp_opt(1_700_000_000 + s, 0).unwrap()
}

fn row(hex: &str, call: &str, lat: f64, lon: f64, s: i64) -> AircraftPosition {
    AircraftPosition {
        hex: hex.into(),
        call: call.into(),
        lat,
        lon,
        alt_ft: 30000.0,
        track: 90.0,
        speed_kts: 400.0,
        last_updated: at(s),
    }
}

fn plane_csv(rows: &[AircraftPosition]) -> Vec<String> {
    let mut out = Vec::new();
    assert!(write_plane_csv(&mut out, rows, &AtomicBool::new(false)).unwrap());
    String::from_utf8(out)
        .unwrap()
        .lines()
        .map(String::from)
        .collect()
}

#[test]
fn plane_history_dist_and_av_speed() {
    let rows = [
        row("AAAAAA", "DLH1", 50.0, 8.0, 0),
        row("AAAAAA", "DLH1", 50.0, 8.1, 360),
    ];
    let l = plane_csv(&rows);
    assert_eq!(
        l[0],
        "time;hex;call;lat[deg];lon[deg];alt[m];track[deg];speed[kmh];dist[km];av_speed[km/h]"
    );
    let f0: Vec<&str> = l[1].split(';').collect();
    let f1: Vec<&str> = l[2].split(';').collect();
    assert_eq!(f0.len(), 10);
    assert_eq!(f0[0], at(0).format("%Y-%m-%d %H:%M:%S").to_string());
    assert_eq!(f0[5], format!("{:.8}", as_aircraft::units::ft_m(30000.0)));
    assert_eq!(f0[7], format!("{:.8}", as_aircraft::units::kts_kmh(400.0)));
    assert_eq!((f0[8], f0[9]), ("0.00000000", "0.00000000"));
    let d = as_geo::latlon::distance(50.0, 8.0, 50.0, 8.1);
    assert_eq!(f1[8], format!("{d:.8}"));
    // 360 s = 0.1 h
    assert_eq!(f1[9], format!("{:.8}", d / 0.1));
}

#[test]
fn plane_history_same_second_writes_zero_speed() {
    let rows = [
        row("AAAAAA", "DLH1", 50.0, 8.0, 0),
        row("AAAAAA", "DLH1", 50.0, 8.1, 0),
        row("AAAAAA", "DLH1", 50.0, 8.1, 0),
    ];
    let l = plane_csv(&rows);
    let f2: Vec<&str> = l[2].split(';').collect();
    let f3: Vec<&str> = l[3].split(';').collect();
    // a non-positive hour difference writes 0, not Infinity
    assert_eq!(f2[9], "0.00000000", "{}", l[2]);
    // same place, same second: 0 / 0 writes 0, not NaN
    assert_eq!((f3[8], f3[9]), ("0.00000000", "0.00000000"), "{}", l[3]);
}

#[test]
fn plane_history_by_call_mixes_hexes() {
    let dir = tempfile::tempdir().unwrap();
    let db = PositionDb::open(dir.path()).unwrap();
    db.bulk_insert(&[
        row("AAAAAA", "DLH1", 50.0, 8.0, 0),
        row("BBBBBB", "DLH1", 51.0, 9.0, 60),
        row("CCCCCC", "OTHER", 52.0, 9.0, 90),
    ])
    .unwrap();
    drop(db);
    let (ctx, rx) = ctx();
    analysis::run(
        &ctx,
        dir.path(),
        AnalysisJob::ExportPlane {
            key: HexOrCall::Call("DLH1".into()),
            from: at(-10),
            to: at(100),
        },
    );
    let file = dir
        .path()
        .join(format!("Tmp/{}", plane_file_name("DLH1", at(-10), at(100))));
    let text = std::fs::read_to_string(&file).unwrap();
    let l: Vec<&str> = text.lines().collect();
    assert_eq!(l.len(), 3, "{l:?}");
    assert!(l[1].contains(";AAAAAA;") && l[2].contains(";BBBBBB;"));
    let b: Vec<&str> = l[2].split(';').collect();
    // each hex's first row is zero: no cross-hex distance jump
    assert_eq!((b[8], b[9]), ("0.00000000", "0.00000000"), "{}", l[2]);
    assert!(matches!(events(&rx).last(), Some(JobEvent::Done(_))));
}

#[test]
fn plane_history_by_call_differences_within_a_hex() {
    let dir = tempfile::tempdir().unwrap();
    let db = PositionDb::open(dir.path()).unwrap();
    db.bulk_insert(&[
        row("AAAAAA", "DLH1", 50.0, 8.0, 0),
        row("BBBBBB", "DLH1", 51.0, 9.0, 60),
        row("AAAAAA", "DLH1", 50.0, 8.1, 120),
    ])
    .unwrap();
    drop(db);
    let (ctx, rx) = ctx();
    analysis::run(
        &ctx,
        dir.path(),
        AnalysisJob::ExportPlane {
            key: HexOrCall::Call("DLH1".into()),
            from: at(-10),
            to: at(200),
        },
    );
    let file = dir
        .path()
        .join(format!("Tmp/{}", plane_file_name("DLH1", at(-10), at(200))));
    let text = std::fs::read_to_string(&file).unwrap();
    let l: Vec<&str> = text.lines().collect();
    assert_eq!(l.len(), 4, "{l:?}");
    let a0: Vec<&str> = l[1].split(';').collect();
    let b0: Vec<&str> = l[2].split(';').collect();
    let a1: Vec<&str> = l[3].split(';').collect();
    assert!(a0[1] == "AAAAAA" && b0[1] == "BBBBBB" && a1[1] == "AAAAAA");
    // first row of each hex is zero
    assert_eq!((a0[8], a0[9]), ("0.00000000", "0.00000000"));
    assert_eq!((b0[8], b0[9]), ("0.00000000", "0.00000000"));
    // the second AAAAAA row differences against the previous AAAAAA row, not BBBBBB
    let d = as_geo::latlon::distance(50.0, 8.0, 50.0, 8.1);
    assert_eq!(a1[8], format!("{d:.8}"));
    // 120 s = 1/30 h
    assert_eq!(a1[9], format!("{:.8}", d / (1.0 / 30.0)));
    assert!(matches!(events(&rx).last(), Some(JobEvent::Done(_))));
}

#[test]
fn plane_lists_job_sends_filtered_lists() {
    let dir = tempfile::tempdir().unwrap();
    let db = PositionDb::open(dir.path()).unwrap();
    db.bulk_insert(&[
        row("aaaaaa", "X", 50.0, 8.0, 0),
        row("BBBBBB", "X", 50.0, 8.0, 0),
        row("ZZ", "X", 50.0, 8.0, 5),
    ])
    .unwrap();
    drop(db);
    let (ctx, rx) = ctx();
    analysis::run(
        &ctx,
        dir.path(),
        AnalysisJob::PlaneLists {
            from: at(-10),
            to: at(100),
        },
    );
    let lists = events(&rx)
        .into_iter()
        .find_map(|e| match e {
            JobEvent::PlaneLists { hexes, calls } => Some((hexes, calls)),
            _ => None,
        })
        .expect("PlaneLists event");
    assert_eq!(lists.0, ["AAAAAA", "BBBBBB"]);
    assert!(lists.1.is_empty());
}

// --- Options Path page: elevation path CSV (`btn_Options_Path_Export_Click`) ---

use airscout::exports::{write_elevation_path_csv, ElevationPathExport};
use airscout::maintenance::{self, MaintenanceJob};
use airscout::services::{open_data, Paths};
use as_geo::latlon::{self, GPoint};
use as_settings::{ElevationEnabled, Settings};

const ELEVATION_HEADER: &str = "Distance[km];Lat[deg];Lon[deg];Elevation[m]";

#[test]
fn path_csv_matches_csharp_loop() {
    let start = GPoint::new(50.02, 10.04);
    let mut out = Vec::new();
    write_elevation_path_csv(&mut out, start, 45.0, 90.0, &[100, 110]).unwrap();
    let text = String::from_utf8(out).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], ELEVATION_HEADER);
    let rows = &lines[1..];
    // `j < StepWidth / 10`: 9 rows per point.
    assert_eq!(rows.len(), 18);
    let cols = |row: &str| row.split(';').map(str::to_owned).collect::<Vec<_>>();
    let first = cols(rows[0]);
    assert_eq!(first[0], "0.00000000");
    assert_eq!(first[1], format!("{:.8}", start.lat));
    assert_eq!(first[2], format!("{:.8}", start.lon));
    assert_eq!(first[3], "100");
    // (i + j * 10 / 90) * 90 / 1000 for i = 0, j = 1.
    assert_eq!(cols(rows[1])[0], format!("{:.8}", 0.01));
    let tenth = cols(rows[9]);
    assert_eq!(tenth[0], "0.09000000");
    let p = latlon::destination_point(start.lat, start.lon, 45.0, 0.09);
    assert_eq!(tenth[1], format!("{:.8}", p.lat));
    assert_eq!(tenth[2], format!("{:.8}", p.lon));
    for (k, row) in rows.iter().enumerate() {
        let c = cols(row);
        assert_eq!(c.len(), 4, "{row}");
        assert_eq!(c[3], if k < 9 { "100" } else { "110" }, "row {}", k + 1);
    }
}

/// Committed settings with TE1ST and TE2ST in JO50 and only GLOBE enabled.
fn export_settings() -> Settings {
    Settings {
        my_call: "TE1ST".into(),
        my_lat: 50.02,
        my_lon: 10.04,
        dx_call: "TE2ST".into(),
        dx_lat: 50.5,
        dx_lon: 11.0,
        path_best_case_elevation: false,
        elevation_enabled: ElevationEnabled::only(ElevationModel::Globe),
        ..Settings::default()
    }
}

fn out_file(paths: &Paths) -> std::path::PathBuf {
    paths
        .data_dir
        .join("Tmp")
        .join("Path Information TE1ST to TE2ST.csv")
}

/// Row counts of the station tables and of the GLOBE elevation paths.
fn db_rows(paths: &Paths) -> (u64, u64, u64) {
    let station = |t: &str| {
        paths
            .stations
            .with_conn(|c| as_db::row_count(c, t))
            .unwrap()
    };
    let elevation_paths = paths
        .store
        .with_conn(ElevationModel::Globe, |c| {
            Ok(as_db::row_count(c, "ElevationPath")?)
        })
        .unwrap();
    (station("Location"), station("QRV"), elevation_paths)
}

/// Run the export job of `s` writing to the default file; the events it sent.
fn run_export(paths: &Paths, s: &Settings) -> Vec<JobEvent> {
    let (ctx, rx) = ctx();
    let job = ElevationPathExport::from_settings(s, out_file(paths));
    maintenance::run(
        &ctx,
        paths,
        MaintenanceJob::ExportElevationPath(Box::new(job)),
    );
    events(&rx)
}

/// The export refused: no file, no database row, the settings untouched, one message.
fn assert_refused(paths: &Paths, s: &Settings, want: &str) {
    let before = db_rows(paths);
    let committed = s.clone();
    let ev = run_export(paths, s);
    assert!(!out_file(paths).exists(), "file written");
    assert_eq!(db_rows(paths), before, "database changed");
    assert_eq!(*s, committed);
    assert_eq!(ev.len(), 1, "{ev:?}");
    match &ev[0] {
        JobEvent::Failed(text) => {
            assert!(text.contains(want), "{text:?}");
            assert!(
                !text.contains(&*paths.data_dir.to_string_lossy()),
                "{text:?}"
            );
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn invalid_dx_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let paths = open_data(dir.path()).unwrap();
    paths
        .store
        .insert_tiles_atomic(ElevationModel::Globe, &tiles())
        .unwrap();
    let mut s = export_settings();
    s.dx_call = "T".into();
    assert_refused(&paths, &s, "DX");
    let mut s = export_settings();
    s.dx_lat = 95.0;
    assert_refused(&paths, &s, "DX");
}

#[test]
fn missing_tiles_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let paths = open_data(dir.path()).unwrap();
    assert_refused(&paths, &export_settings(), "elevation");
}

#[test]
fn no_model_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let paths = open_data(dir.path()).unwrap();
    paths
        .store
        .insert_tiles_atomic(ElevationModel::Globe, &tiles())
        .unwrap();
    let mut s = export_settings();
    s.elevation_enabled = ElevationEnabled {
        globe: false,
        srtm3: false,
        srtm1: false,
        aster3: false,
        aster1: false,
    };
    assert_refused(&paths, &s, "No elevation model enabled.");
}

#[test]
fn export_on_fresh_store_with_tiles() {
    let dir = tempfile::tempdir().unwrap();
    // The tiles are stored through one handle; the export opens the data afresh, so the
    // store's in-memory COMPLETE flag is unset and `prepare_area` never ran.
    ElevationStore::open(dir.path())
        .unwrap()
        .insert_tiles_atomic(ElevationModel::Globe, &tiles())
        .unwrap();
    let paths = open_data(dir.path()).unwrap();
    let before = db_rows(&paths);
    let s = export_settings();
    let ev = run_export(&paths, &s);
    let text = std::fs::read_to_string(out_file(&paths)).unwrap_or_else(|e| panic!("{e}: {ev:?}"));
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], ELEVATION_HEADER);
    let step = ElevationModel::Globe.default_step_width_m();
    let d = latlon::distance(s.my_lat, s.my_lon, s.dx_lat, s.dx_lon);
    let points = (d * 1000.0 / step) as usize + 1;
    let per_point = (0..).take_while(|j| (*j as f64) < step / 10.0).count();
    assert_eq!(lines.len() - 1, points * per_point);
    assert!(lines[1].starts_with("0.00000000;50.02000000;10.04000000;"));
    // Read-only: no station, QRV or elevation path row.
    assert_eq!(db_rows(&paths), before);
    assert!(
        matches!(ev.last(), Some(JobEvent::Done(t)) if t.contains("Path Information TE1ST to TE2ST.csv")),
        "{ev:?}"
    );
}
