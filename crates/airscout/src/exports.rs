//! CSV exports: the path information of the SINGLE path (`btn_Analysis_Path_SaveToFile_Click`,
//! MapDlg.cs:6694-6825), the history of one plane (`PlaneHistoryDlg`, PlaneHistoryDlg.cs:66-165)
//! and the elevation path of the Options Path page (`btn_Options_Path_Export_Click`,
//! OptionsDlg.cs:2071-2163).
//!
//! Numbers are written culture-independent (the C# uses the current UI culture). The CSV
//! separator is the constant `;`.

use crate::best_case::effective_position_with;
use crate::history_download::{dir_id, DirId};
use crate::jobs::{JobCtx, JobEvent};
use crate::services::{path_bbox, sea_file, Paths};
use crate::ui::dialogs::horizon::CSV_SEPARATOR;
use as_aircraft::check::Lookup;
use as_aircraft::convert;
use as_aircraft::db::AircraftDb;
use as_aircraft::positions::{AircraftPosition, PositionDb};
use as_aircraft::units::{ft_m, kts_kmh};
use as_elevation::{
    check_area, Coverage, ElevationError, ElevationModel, ElevationPath, ElevationStore,
};
use as_geo::latlon::GPoint;
use as_geo::maidenhead::check_lat_lon;
use as_geo::{latlon, propagation::epsilon_from_heights};
use as_propagation::PropagationPath;
use as_settings::{ElevationEnabled, Settings};
use chrono::{DateTime, Utc};
use std::collections::HashMap;
use std::fs;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// What the plane history is looked up by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HexOrCall {
    Hex(String),
    Call(String),
}

impl HexOrCall {
    pub fn text(&self) -> &str {
        match self {
            Self::Hex(s) | Self::Call(s) => s,
        }
    }
}

/// How the C# writes `Infinity`, `-Infinity` and `NaN`; `finite` formats everything else.
fn special(v: f64, finite: impl FnOnce(f64) -> String) -> String {
    if v.is_nan() {
        "NaN".into()
    } else if v.is_infinite() {
        if v > 0.0 { "Infinity" } else { "-Infinity" }.into()
    } else {
        finite(v)
    }
}

/// `double.ToString()`: the shortest text that reads back as the same value.
fn shortest(v: f64) -> String {
    special(v, |v| v.to_string())
}

/// `ToString("F8")`.
pub(crate) fn f8(v: f64) -> String {
    special(v, |v| format!("{v:.8}"))
}

/// `ToString("F2")`.
pub(crate) fn f2(v: f64) -> String {
    special(v, |v| format!("{v:.2}"))
}

/// A file name part without path separators and without characters Windows forbids in file
/// names (`MyCall.Replace("/", "_")` and the like).
pub(crate) fn flat(s: &str) -> String {
    s.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_")
}

/// `Path Information <my> to <dx>.csv`.
pub fn path_file_name(my_call: &str, dx_call: &str) -> String {
    format!(
        "Path Information {} to {}.csv",
        flat(my_call),
        flat(dx_call)
    )
}

/// `Plane History_<key>_<from>_to_<to>.csv`.
pub fn plane_file_name(key: &str, from: DateTime<Utc>, to: DateTime<Utc>) -> String {
    let f = "%Y%m%d_%H%M%S";
    format!(
        "Plane History_{}_{}_to_{}.csv",
        flat(key),
        from.format(f),
        to.format(f)
    )
}

const PATH_COLUMNS: [&str; 14] = [
    "Distance[km]",
    "Lat[deg]",
    "Lon[deg]",
    "Elevation[m]",
    "Min_h1[m]",
    "Min_h2[m]",
    "Min_h[m]",
    "Max_h[m]",
    "F1[m]",
    "eps1[deg]",
    "eps2[deg]",
    "eps1_min[deg]",
    "eps2_min[deg]",
    "ElevationModel",
];

/// Write the path table: one row per elevation point. `Ok(false)` if `cancel` was set (the C#
/// loop ignores it, finding). The C# header has 14 columns but its rows only 13 (the model name
/// is missing): the rows here have all 14.
pub fn write_path_csv(
    w: &mut dyn Write,
    path: &PropagationPath,
    elv: &ElevationPath,
    model: ElevationModel,
    max_alt_m: f64,
    cancel: &AtomicBool,
) -> io::Result<bool> {
    let sep = CSV_SEPARATOR;
    writeln!(w, "{}", PATH_COLUMNS.join(sep))?;
    let p = &path.params;
    let total = path.distance();
    let deg = |rad: f64| rad / std::f64::consts::PI * 180.0;
    for i in 0..elv.count {
        if i.is_multiple_of(256) && cancel.load(Ordering::Relaxed) {
            return Ok(false);
        }
        let dist = i as f64 * elv.step_width_m / 1000.0;
        let pt = path
            .info_point(dist)
            .ok_or_else(|| io::Error::other("the path has no step width"))?;
        let e = f64::from(elv.path[i]);
        let cols = [
            dist,
            pt.lat,
            pt.lon,
            e,
            pt.h1,
            pt.h2,
            pt.h1.max(pt.h2),
            max_alt_m,
            pt.f1,
            deg(epsilon_from_heights(p.h1, dist, e, p.radius_km)),
            deg(epsilon_from_heights(p.h2, total - dist, e, p.radius_km)),
            deg(path.eps1_min),
            deg(path.eps2_min),
        ];
        for c in cols {
            write!(w, "{}{sep}", shortest(c))?;
        }
        writeln!(w, "{}", model.dir_name())?;
    }
    Ok(true)
}

/// Write the history of one plane. `dist` and `av_speed` are 0 in the first row of each hex; a
/// zero or negative time difference writes `0` for `av_speed` (a literal `Infinity`/`NaN` would
/// break spreadsheet readers). `Ok(false)` if cancelled.
pub fn write_plane_csv(
    w: &mut dyn Write,
    rows: &[AircraftPosition],
    cancel: &AtomicBool,
) -> io::Result<bool> {
    writeln!(
        w,
        "time;hex;call;lat[deg];lon[deg];alt[m];track[deg];speed[kmh];dist[km];av_speed[km/h]"
    )?;
    let clean = |s: &str| s.replace([';', '\r', '\n'], " ");
    let mut prev_by_hex: HashMap<&str, &AircraftPosition> = HashMap::new();
    for (i, r) in rows.iter().enumerate() {
        if i.is_multiple_of(1024) && cancel.load(Ordering::Relaxed) {
            return Ok(false);
        }
        let (mut dist, mut av_speed) = (0.0, 0.0);
        if let Some(prev) = prev_by_hex.get(r.hex.as_str()) {
            dist = latlon::distance(prev.lat, prev.lon, r.lat, r.lon);
            let hours = (r.last_updated - prev.last_updated).num_seconds() as f64 / 3600.0;
            av_speed = if hours <= 0.0 { 0.0 } else { dist / hours };
        }
        prev_by_hex.insert(r.hex.as_str(), r);
        writeln!(
            w,
            "{};{};{};{};{};{};{};{};{};{}",
            r.last_updated.format("%Y-%m-%d %H:%M:%S"),
            clean(&r.hex),
            clean(&r.call),
            f8(r.lat),
            f8(r.lon),
            f8(ft_m(r.alt_ft)),
            f8(r.track),
            f8(kts_kmh(r.speed_kts)),
            f8(dist),
            f8(av_speed)
        )?;
    }
    Ok(true)
}

/// The two combo lists of the dialog (`bw_GetHexAndCalls_ProgressChanged`): hexes by `To_Hex`,
/// calls by `To_Call` with the airline check; sorted, without duplicates. `None` if cancelled.
pub fn filter_plane_lists(
    hexes: Vec<String>,
    calls: Vec<String>,
    lookup: &dyn Lookup,
    cancel: &AtomicBool,
) -> Option<(Vec<String>, Vec<String>)> {
    let cancelled = |i: usize| i.is_multiple_of(1000) && cancel.load(Ordering::Relaxed);
    let mut h = Vec::new();
    for (i, s) in hexes.iter().enumerate() {
        if cancelled(i) {
            return None;
        }
        h.extend(convert::to_hex(s));
    }
    let mut c = Vec::new();
    for (i, s) in calls.iter().enumerate() {
        if cancelled(i) {
            return None;
        }
        c.extend(convert::to_call(s, true, lookup));
    }
    for v in [&mut h, &mut c] {
        v.sort();
        v.dedup();
    }
    Some((h, c))
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// `name` is exactly one normal file name component: not empty, no separator, not `.`/`..`,
/// not absolute.
fn is_file_name(name: &str) -> bool {
    let mut parts = Path::new(name).components();
    !name.contains(['/', '\\'])
        && matches!(
            (parts.next(), parts.next()),
            (Some(std::path::Component::Normal(n)), None) if n == name
        )
}

/// Numbers the temporary files of [`write_tmp`] within the process.
static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Write `<data_dir>/Tmp/<name>` with `body` and return that path; `Ok(None)` if `body` was
/// cancelled. `Tmp` is created when missing (Decision 4, D-055); one that a concurrent export
/// created first is used if it is a real folder. Every export into `Tmp` (the path, plane,
/// crossing and horizon CSVs) goes through here. A `name` that is not exactly one plain file
/// name is refused. A `Tmp` that is a symbolic link, is no folder or does not resolve to a
/// folder directly in the canonical data directory is refused. Each step re-checks `Tmp` by
/// path: before the temporary file is opened, before the publish and before the cleanup it must
/// still be the folder checked first (same identity, no link, same canonical path), else the
/// step is refused. `body` writes a new temporary file in `Tmp` (made with `create_new`) that
/// then replaces the entry of that name, so a file of that name is replaced and a link of that
/// name is replaced, never written through. A failed or cancelled write removes only that
/// temporary file, and only while `Tmp` passes the same check. The checks are path-based, not
/// directory-relative: a local process that swaps `Tmp` between the last check and the open,
/// rename or removal is outside the threat model, as the staging race of plan Decision 4. The
/// error is one line, `<Tmp>: <reason>` (D-058).
pub(crate) fn write_tmp(
    data_dir: &Path,
    name: &str,
    body: impl FnOnce(&mut dyn Write) -> io::Result<bool>,
) -> Result<Option<PathBuf>, String> {
    write_tmp_with(data_dir, name, &|_| {}, &|_| {}, body)
}

/// [`write_tmp`] with test seams: `before_create` runs just before a missing `Tmp` is
/// created, `before_publish` just before the revalidation that precedes the rename; both get
/// the `Tmp` path.
fn write_tmp_with(
    data_dir: &Path,
    name: &str,
    before_create: &dyn Fn(&Path),
    before_publish: &dyn Fn(&Path),
    body: impl FnOnce(&mut dyn Write) -> io::Result<bool>,
) -> Result<Option<PathBuf>, String> {
    let tmp = data_dir.join("Tmp");
    let fail = |why: &dyn std::fmt::Display| {
        format!("{}: {why}", tmp.display()).replace(['\r', '\n'], " ")
    };
    if !is_file_name(name) {
        return Err(fail(&format_args!("{name:?} is no plain file name")));
    }
    let root = fs::canonicalize(data_dir).map_err(|e| fail(&e))?;
    // `Tmp` itself, never a link; its identity as checked here.
    let checked = || -> Result<DirId, String> {
        match fs::symlink_metadata(&tmp) {
            Ok(m) if m.is_dir() => Ok(dir_id(&m)),
            Ok(_) => Err(fail(&"the folder is a symbolic link or no folder")),
            Err(e) => Err(fail(&e)),
        }
    };
    let id = match fs::symlink_metadata(&tmp) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            before_create(&tmp);
            match fs::create_dir(&tmp) {
                // another export made it first: fine if it is a real folder
                Ok(()) => checked()?,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => checked()?,
                Err(e) => return Err(fail(&e)),
            }
        }
        Err(e) => return Err(fail(&e)),
        Ok(_) => checked()?,
    };
    // The canonical `Tmp` lies directly in the canonical data directory.
    let inside = || -> Result<PathBuf, String> {
        let dir = fs::canonicalize(&tmp).map_err(|e| fail(&e))?;
        if dir.parent() == Some(root.as_path()) {
            Ok(dir)
        } else {
            Err(fail(&"the folder lies outside the data folder"))
        }
    };
    let dir = inside()?;
    // still the folder checked above, no link, at the canonical path found above
    let same = || checked().ok() == Some(id) && inside().ok().as_ref() == Some(&dir);
    if !same() {
        return Err(fail(&"the folder changed during the export"));
    }
    let n = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let part = dir.join(format!(".{name}.{}-{n}.part", std::process::id()));
    let file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&part)
        .map_err(|e| fail(&e))?;
    let mut w = BufWriter::new(file);
    let written = body(&mut w).and_then(|done| {
        let file = w.into_inner().map_err(io::IntoInnerError::into_error)?;
        if done {
            file.sync_all()?;
            drop(file);
            before_publish(&tmp);
            if !same() {
                return Err(io::Error::other("the folder changed during the export"));
            }
            fs::rename(&part, dir.join(name))?;
        }
        Ok(done)
    });
    // Only the temporary file this call created, with the same check as before the rename, so
    // an entry of that name in a replacement `Tmp` is never removed.
    let remove_part = || {
        if same() {
            let _ = fs::remove_file(&part);
        }
    };
    match written {
        Ok(true) => Ok(Some(tmp.join(name))),
        Ok(false) => {
            remove_part();
            Ok(None)
        }
        Err(e) => {
            remove_part();
            Err(fail(&e))
        }
    }
}

/// Job `ExportPath`: the elevation path of the SINGLE path is found or created in the store,
/// then the table is written to `<data>/Tmp/Path Information <my> to <dx>.csv`.
pub fn export_path(
    ctx: &JobCtx,
    dir: &Path,
    entry: &crate::app::PathEntry,
    model: ElevationModel,
    max_alt_m: f64,
    my_call: &str,
    dx_call: &str,
) -> Result<(), String> {
    ctx.progress("Getting elevation path...");
    let store = ElevationStore::open(dir).map_err(err)?;
    let p = &entry.path.params;
    let elv = store
        .find_or_create_path(
            model,
            p.lat1,
            p.lon1,
            p.lat2,
            p.lon2,
            model.default_step_width_m(),
            true,
            Some(&ctx.cancel),
        )
        .map_err(err)?;
    let Some(elv) = elv else {
        // cancelled
        return Ok(());
    };
    ctx.progress("Writing path information...");
    let name = path_file_name(my_call, dx_call);
    let written = write_tmp(dir, &name, |w| {
        write_path_csv(w, &entry.path, &elv, model, max_alt_m, &ctx.cancel)
    })?;
    if let Some(path) = written {
        ctx.send(JobEvent::Done(format!(
            "{} points written to {}",
            elv.count,
            path.display()
        )));
    }
    Ok(())
}

/// Job `PlaneLists`: the hexes and calls of the range for the dialog's combos.
pub fn plane_lists(
    ctx: &JobCtx,
    dir: &Path,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Result<(), String> {
    ctx.progress("Collecting data, please wait...");
    let db = PositionDb::open(dir).map_err(err)?;
    let hexes = db.get_all_hex(from, to).map_err(err)?;
    let calls = db.get_all_calls(from, to).map_err(err)?;
    let aircraft = AircraftDb::open(dir).map_err(err)?;
    let Some((hexes, calls)) = filter_plane_lists(hexes, calls, &aircraft, &ctx.cancel) else {
        return Ok(());
    };
    ctx.send(JobEvent::PlaneLists { hexes, calls });
    ctx.send(JobEvent::Done("Ready.".into()));
    Ok(())
}

/// Job `ExportPlane`: `<data>/Tmp/Plane History_<key>_<from>_to_<to>.csv`. Exporting by call
/// mixes the hexes that used the call, as the C# does.
pub fn export_plane(
    ctx: &JobCtx,
    dir: &Path,
    key: &HexOrCall,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Result<(), String> {
    ctx.progress("Getting positions...");
    let db = PositionDb::open(dir).map_err(err)?;
    let rows = match key {
        HexOrCall::Hex(h) => db.get_by_hex_in(h, from, to),
        HexOrCall::Call(c) => db.get_by_call_in(c, from, to),
    }
    .map_err(err)?;
    if ctx.cancelled() {
        return Ok(());
    }
    let name = plane_file_name(key.text(), from, to);
    let written = write_tmp(dir, &name, |w| write_plane_csv(w, &rows, &ctx.cancel))?;
    if let Some(path) = written {
        // `Say("Ready.")` after the save, with the written path (Decision 4, D-055)
        ctx.send(JobEvent::Done(format!(
            "Ready. Saved as {}.",
            path.display()
        )));
    }
    Ok(())
}

/// `Dlg.DefaultExt = "csv"` of the elevation path export.
pub const ELEVATION_PATH_EXTENSION: &str = "csv";

/// Write the elevation path table of the Options Path page, the C# loop of
/// `OptionsDlg.cs:2135-2152`: for each point `i` of `elevations` and each `j < step / 10`, the
/// distance `(i + j * 10 / step) * step / 1000` km from `start` on `bearing_deg`, its position
/// and the elevation of point `i`. A step width that is not finite and positive writes nothing
/// but the header.
pub fn write_elevation_path_csv(
    w: &mut impl Write,
    start: GPoint,
    bearing_deg: f64,
    step_width_m: f64,
    elevations: &[i16],
) -> io::Result<()> {
    // `int est = 10`: the rows per metre of step width.
    const EST: f64 = 10.0;
    writeln!(w, "Distance[km];Lat[deg];Lon[deg];Elevation[m]")?;
    if !(step_width_m.is_finite() && step_width_m > 0.0) {
        return Ok(());
    }
    for (i, elevation) in elevations.iter().enumerate() {
        let mut j = 0u32;
        while f64::from(j) < step_width_m / EST {
            let distance = (i as f64 + f64::from(j) * EST / step_width_m) * step_width_m / 1000.0;
            let p = latlon::destination_point(start.lat, start.lon, bearing_deg, distance);
            writeln!(
                w,
                "{};{};{};{elevation}",
                f8(distance),
                f8(p.lat),
                f8(p.lon)
            )?;
            j += 1;
        }
    }
    Ok(())
}

/// What the elevation path export reads: the **committed** My and DX stations, the effective
/// elevation model, `Path_BestCaseElevation` with the enabled models, and the output file
/// (Decision 8; the C# reads `Properties.Settings.Default`).
#[derive(Debug, Clone, PartialEq)]
pub struct ElevationPathExport {
    pub my_call: String,
    pub my: GPoint,
    pub dx_call: String,
    pub dx: GPoint,
    pub model: ElevationModel,
    pub best_case: bool,
    pub enabled: ElevationEnabled,
    pub out: PathBuf,
}

impl ElevationPathExport {
    /// The export of the committed settings `s` into `out`.
    pub fn from_settings(s: &Settings, out: PathBuf) -> Self {
        Self {
            my_call: s.my_call.clone(),
            my: GPoint::new(s.my_lat, s.my_lon),
            dx_call: s.dx_call.clone(),
            dx: GPoint::new(s.dx_lat, s.dx_lon),
            model: s.elevation_enabled.effective_model(),
            best_case: s.path_best_case_elevation,
            enabled: s.elevation_enabled,
            out,
        }
    }
}

/// The C# `Dlg.FileName` of the elevation path export: `Path Information <my> to <dx>.csv` of
/// the committed settings.
pub fn elevation_path_file_name(s: &Settings) -> String {
    path_file_name(&s.my_call, &s.dx_call)
}

const EXPORT_FAILED: &str = "Cannot export the path";

fn store_error(e: ElevationError) -> String {
    match e {
        ElevationError::Cancelled => "Path export cancelled.".into(),
        _ => format!("{EXPORT_FAILED}: the elevation database cannot be read."),
    }
}

/// Maintenance job `ExportElevationPath` (`btn_Options_Path_Export_Click`, Decision 8): resolve
/// My and DX like the path service (best case, nothing stored), check read-only that the
/// elevation tiles of the path area are there, find the path or compute it without saving, and
/// write [`write_elevation_path_csv`] to `job.out`. Nothing is written to a database or the
/// settings; before the file is created the job refuses with one sanitized error (no path).
pub fn export_elevation_path(
    ctx: &JobCtx,
    paths: &Paths,
    job: &ElevationPathExport,
) -> Result<(), String> {
    // `OptionsDlg.cs:2087-2089` returns silently on an invalid DX.
    if !as_stations::callsign::check(&job.dx_call) || !check_lat_lon(job.dx.lat, job.dx.lon) {
        return Err(format!(
            "{EXPORT_FAILED}: the DX call or position is not valid."
        ));
    }
    if !check_lat_lon(job.my.lat, job.my.lon) {
        return Err(format!("{EXPORT_FAILED}: the My position is not valid."));
    }
    let model = job.model;
    if model == ElevationModel::None {
        return Err("No elevation model enabled.".into());
    }
    let store = &paths.store;
    let invalid = |_| format!("{EXPORT_FAILED}: a station position is not valid.");
    let my =
        effective_position_with(store, job.best_case, &job.enabled, job.my).map_err(invalid)?;
    let dx =
        effective_position_with(store, job.best_case, &job.enabled, job.dx).map_err(invalid)?;
    let bounds =
        path_bbox(my, dx).map_err(|_| format!("{EXPORT_FAILED}: the path area is not valid."))?;
    let sea = sea_file(&paths.data_dir, model);
    let area = check_area(store, model, bounds, &sea, Some(&*ctx.cancel), &mut |_| {})
        .map_err(store_error)?;
    if !area.complete {
        return Err(format!(
            "{EXPORT_FAILED}: elevation tiles are missing for {}.",
            missing_squares_text(&area.missing)
        ));
    }
    ctx.progress("Getting elevation path...");
    let step = model.default_step_width_m();
    let found = store
        .find_path(model, my.lat, my.lon, dx.lat, dx.lon, step)
        .map_err(store_error)?;
    let elv = match found {
        Some(p) => p,
        // The tiles were checked above: the path is valid, but it is not stored.
        None => store
            .create_path_in(
                model,
                my.lat,
                my.lon,
                dx.lat,
                dx.lon,
                step,
                false,
                Some(&*ctx.cancel),
                Some(Coverage {
                    complete: true,
                    bounds,
                }),
            )
            .map_err(store_error)?
            .ok_or_else(|| "Path export cancelled.".to_string())?,
    };
    write_elevation_file(paths, job, my, &elv)?;
    let name = job
        .out
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    ctx.send(JobEvent::Done(format!(
        "{} points written to {name}",
        elv.count
    )));
    Ok(())
}

/// At most this many missing squares are named in the refusal; a long path can miss many.
const MISSING_SQUARES_SHOWN: usize = 5;

/// The missing squares for the refusal: the first [`MISSING_SQUARES_SHOWN`], then "and N more".
fn missing_squares_text(missing: &[String]) -> String {
    let shown = missing[..missing.len().min(MISSING_SQUARES_SHOWN)].join(", ");
    match missing.len().saturating_sub(MISSING_SQUARES_SHOWN) {
        0 => shown,
        more => format!("{shown} and {more} more"),
    }
}

/// Create `job.out` (and the data directory's `Tmp` folder when the file goes there) and write
/// the table of `elv` from `start`.
fn write_elevation_file(
    paths: &Paths,
    job: &ElevationPathExport,
    start: GPoint,
    elv: &ElevationPath,
) -> Result<(), String> {
    let tmp = paths.data_dir.join("Tmp");
    if job.out.parent() == Some(tmp.as_path()) {
        std::fs::create_dir_all(&tmp)
            .map_err(|_| format!("{EXPORT_FAILED}: the Tmp folder cannot be created."))?;
    }
    write_csv_file(&job.out, |w| {
        write_elevation_path_csv(w, start, elv.bearing12(), elv.step_width_m, &elv.path)
    })
}

/// Create `out`, run `write` on it and flush. When writing or flushing fails, the partial file
/// this call created is removed again; a refusal to create the file removes nothing.
fn write_csv_file(
    out: &Path,
    write: impl FnOnce(&mut BufWriter<std::fs::File>) -> io::Result<()>,
) -> Result<(), String> {
    let file = std::fs::File::create(out)
        .map_err(|_| format!("{EXPORT_FAILED}: the file cannot be created."))?;
    let mut w = BufWriter::new(file);
    let written = write(&mut w).and_then(|()| w.flush());
    drop(w);
    written.map_err(|_| {
        // Best effort: the error below is the message either way.
        let _ = std::fs::remove_file(out);
        format!("{EXPORT_FAILED}: the file cannot be written.")
    })
}

#[cfg(test)]
mod tests {
    use super::{missing_squares_text, write_csv_file, write_tmp, write_tmp_with};
    use std::io::{self, Write};

    const NAME: &str = "Path Information TE1ST to TE2ST.csv";

    fn names(dir: &std::path::Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn write_tmp_replaces_a_file_of_the_same_name() {
        // D-055: an export replaces a file of the same name without asking
        let data = tempfile::tempdir().unwrap();
        let tmp = data.path().join("Tmp");
        std::fs::create_dir(&tmp).unwrap();
        std::fs::write(tmp.join(NAME), "old\n").unwrap();
        let path = write_tmp(data.path(), NAME, |w| w.write_all(b"new\n").map(|()| true))
            .unwrap()
            .unwrap();
        assert_eq!(path, tmp.join(NAME));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new\n");
        assert_eq!(names(&tmp), [NAME]);
        // a missing Tmp is created; a cancelled body leaves no file behind
        let fresh = tempfile::tempdir().unwrap();
        let out = write_tmp(fresh.path(), NAME, |w| w.write_all(b"x").map(|()| false)).unwrap();
        assert_eq!(out, None);
        assert!(names(&fresh.path().join("Tmp")).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn write_tmp_refuses_a_linked_tmp() {
        let data = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(elsewhere.path(), data.path().join("Tmp")).unwrap();
        let out = write_tmp(data.path(), NAME, |w| w.write_all(b"new\n").map(|()| true));
        assert!(out.is_err(), "{out:?}");
        assert!(names(elsewhere.path()).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn write_tmp_does_not_write_through_a_linked_file() {
        let data = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let target = elsewhere.path().join("victim.txt");
        std::fs::write(&target, "keep\n").unwrap();
        let tmp = data.path().join("Tmp");
        std::fs::create_dir(&tmp).unwrap();
        std::os::unix::fs::symlink(&target, tmp.join(NAME)).unwrap();
        let path = write_tmp(data.path(), NAME, |w| w.write_all(b"new\n").map(|()| true))
            .unwrap()
            .unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "keep\n");
        assert!(!std::fs::symlink_metadata(&path)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new\n");
        assert_eq!(names(&tmp), [NAME]);
    }

    fn done(w: &mut dyn Write) -> io::Result<bool> {
        w.write_all(b"new\n").map(|()| true)
    }

    fn nothing(_: &std::path::Path) {}

    #[test]
    fn write_tmp_refuses_a_name_that_is_no_plain_file_name() {
        let data = tempfile::tempdir().unwrap();
        // an absolute name points into a separate fixture folder, never at `/`
        let other = tempfile::tempdir().unwrap();
        let abs = other.path().join("abs.csv");
        let abs = abs.to_str().unwrap();
        for bad in ["", ".", "..", "a/b", "../x.csv", abs, "a\\b.csv", "x.csv/"] {
            let out = write_tmp(data.path(), bad, done);
            let e = out.unwrap_err();
            assert!(e.contains("is no plain file name"), "{bad:?}: {e}");
        }
        assert!(!data.path().join("Tmp").exists());
        assert!(names(data.path()).is_empty());
        assert!(names(other.path()).is_empty());
    }

    #[test]
    fn write_tmp_accepts_a_tmp_made_by_a_concurrent_export() {
        let data = tempfile::tempdir().unwrap();
        let tmp = data.path().join("Tmp");
        let race = |t: &std::path::Path| std::fs::create_dir(t).unwrap();
        let path = write_tmp_with(data.path(), NAME, &race, &nothing, done)
            .unwrap()
            .unwrap();
        assert_eq!(path, tmp.join(NAME));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new\n");
    }

    #[cfg(unix)]
    #[test]
    fn write_tmp_refuses_a_link_made_by_a_concurrent_create() {
        let data = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let race = |t: &std::path::Path| std::os::unix::fs::symlink(elsewhere.path(), t).unwrap();
        let out = write_tmp_with(data.path(), NAME, &race, &nothing, done);
        assert!(out.is_err(), "{out:?}");
        assert!(names(elsewhere.path()).is_empty());
    }

    /// The `.part` file the call is writing in `dir`.
    fn part_in(dir: &std::path::Path) -> std::path::PathBuf {
        std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| p.to_string_lossy().ends_with(".part"))
            .unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn write_tmp_refuses_a_tmp_linked_away_before_the_publish() {
        let data = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let moved = elsewhere.path().join("moved");
        let swap = |t: &std::path::Path| {
            std::fs::rename(t, &moved).unwrap();
            std::os::unix::fs::symlink(&moved, t).unwrap();
        };
        let out = write_tmp_with(data.path(), NAME, &nothing, &swap, done);
        assert!(out.is_err(), "{out:?}");
        assert!(!moved.join(NAME).exists());
    }

    #[test]
    fn write_tmp_refuses_a_tmp_replaced_before_the_publish() {
        let data = tempfile::tempdir().unwrap();
        let old = data.path().join("Tmp.old");
        let swap = |t: &std::path::Path| {
            let part = part_in(t);
            std::fs::rename(t, &old).unwrap();
            std::fs::create_dir(t).unwrap();
            std::fs::rename(old.join(part.file_name().unwrap()), &part).unwrap();
        };
        let out = write_tmp_with(data.path(), NAME, &nothing, &swap, done);
        assert!(out.is_err(), "{out:?}");
        assert!(!data.path().join("Tmp").join(NAME).exists());
    }

    #[test]
    fn write_tmp_cleanup_keeps_a_file_in_a_replacement_tmp() {
        let data = tempfile::tempdir().unwrap();
        let old = data.path().join("Tmp.old");
        let swap = |t: &std::path::Path| {
            let part = part_in(t);
            std::fs::rename(t, &old).unwrap();
            std::fs::create_dir(t).unwrap();
            // a different file under the same .part name
            std::fs::write(&part, "keep\n").unwrap();
        };
        let out = write_tmp_with(data.path(), NAME, &nothing, &swap, done);
        assert!(out.unwrap_err().contains("the folder changed"));
        let tmp = data.path().join("Tmp");
        let part = part_in(&tmp);
        assert_eq!(std::fs::read_to_string(part).unwrap(), "keep\n");
        assert!(!tmp.join(NAME).exists());
    }

    #[test]
    fn failed_write_removes_the_partial_file() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("Path Information TE1ST to TE2ST.csv");
        let result = write_csv_file(&out, |w| {
            w.write_all(b"Distance[km];Lat[deg];Lon[deg];Elevation[m]\n")?;
            w.flush()?;
            Err(io::Error::other("disk full"))
        });
        assert!(result.unwrap_err().contains("the file cannot be written"));
        assert!(!out.exists(), "partial file left behind");
        // A complete write keeps the file.
        write_csv_file(&out, |w| w.write_all(b"done\n")).unwrap();
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "done\n");
    }

    #[test]
    fn missing_squares_are_capped() {
        let squares = |n: usize| (0..n).map(|i| format!("JO{i:02}")).collect::<Vec<_>>();
        assert_eq!(missing_squares_text(&squares(1)), "JO00");
        assert_eq!(
            missing_squares_text(&squares(5)),
            "JO00, JO01, JO02, JO03, JO04"
        );
        assert_eq!(
            missing_squares_text(&squares(48)),
            "JO00, JO01, JO02, JO03, JO04 and 43 more"
        );
    }
}
