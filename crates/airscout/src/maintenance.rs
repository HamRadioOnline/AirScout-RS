//! Database maintenance jobs: sizes, table lists, clearing and viewing tables, deleting the
//! precalculated paths, the map tile cache and single stations (`OptionsDlg.cs:296-520`,
//! `DatabaseMaintenanceDlg.cs`, `DeleteSingleStationDlg.cs`), and the read-only jobs of the
//! Options pages (coverage, elevation grid, elevation path export).
//!
//! Every destructive job is only started by the app after an explicit confirmation. Table names
//! reach SQL only through `as_db` (checked against `sqlite_master`, quoted).

use crate::coverage;
use crate::jobs::{JobCtx, JobEvent};
use crate::services::Paths;
use crate::tiles;
use as_aircraft::db::AircraftDb;
use as_aircraft::positions::PositionDb;
use as_elevation::ElevationModel;
use as_geo::band::Band;
use as_geo::latlon::GRect;
use as_maps::TileStore;
use as_settings::ElevationEnabled;
use as_signals::SignalDb;
use std::path::{Path, PathBuf};

/// Rows the read-only table view loads (the C# loads all; not reproduced).
pub const VIEW_LIMIT: usize = 10_000;

/// A database of the data directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DbId {
    Stations,
    Aircraft,
    Positions,
    Signals,
    Elevation(ElevationModel),
    Propagation(ElevationModel),
    /// The map tile store ([`tiles::store_path`]). Not in [`DbId::all`]: the cleanup deletes
    /// every database listed there, and the tile store is the map's cache.
    MapTiles,
}

impl DbId {
    /// The rows of the Options `gb_Options_Database_Info` box, in the C# order
    /// (`tab_Options_Database_Enter`, `OptionsDlg.cs:296-343`).
    pub fn options_rows() -> [DbId; 11] {
        use ElevationModel::{Aster1, Aster3, Globe, Srtm1, Srtm3};
        [
            DbId::Stations,
            DbId::Aircraft,
            DbId::Propagation(Globe),
            DbId::Propagation(Srtm3),
            DbId::Propagation(Srtm1),
            DbId::Elevation(Globe),
            DbId::Elevation(Srtm3),
            DbId::Elevation(Srtm1),
            DbId::Elevation(Aster3),
            DbId::Elevation(Aster1),
            DbId::MapTiles,
        ]
    }

    /// The databases the C# Info box does not list: the rows of the Rust-only "Further
    /// Databases" group (Decision 6).
    pub fn rust_only_rows() -> [DbId; 4] {
        [
            DbId::Positions,
            DbId::Signals,
            DbId::Propagation(ElevationModel::Aster3),
            DbId::Propagation(ElevationModel::Aster1),
        ]
    }

    /// All databases the cleanup may delete (every one but the map tile store).
    pub fn all() -> Vec<DbId> {
        let mut v = vec![
            DbId::Stations,
            DbId::Aircraft,
            DbId::Positions,
            DbId::Signals,
        ];
        v.extend(ElevationModel::ALL.map(DbId::Elevation));
        v.extend(ElevationModel::ALL.map(DbId::Propagation));
        v
    }

    /// File name inside the data directory.
    pub fn file_name(self) -> String {
        match self {
            DbId::Stations => "stations.db3".into(),
            DbId::Aircraft => "aircrafts.db3".into(),
            DbId::Positions => "aircraftpositions.db3".into(),
            DbId::Signals => "signals.db3".into(),
            DbId::Elevation(m) => m.db_file_name(),
            DbId::Propagation(m) => format!("propagation_{}", m.db_file_name()),
            DbId::MapTiles => "maptiles.gmdb".into(),
        }
    }

    /// `Database.Name`, verbatim (the C# aircraft name is overwritten by a copy-paste, finding #140).
    pub fn title(self) -> String {
        match self {
            DbId::Stations => "ScoutBase Station Database".into(),
            DbId::Aircraft => "AirScout Aircraft Database".into(),
            DbId::Positions => "AirScout Aircraft Position Database".into(),
            DbId::Signals => "Scoutbase Signal Database".into(),
            DbId::Elevation(_) => "ScoutBase Elevation Database".into(),
            DbId::Propagation(_) => "ScoutBase Propagation Database".into(),
            DbId::MapTiles => "ScoutBase Map Database (GMaps.NET)".into(),
        }
    }

    /// [`Self::title`] with the elevation model, to tell the databases of one kind apart.
    pub fn label(self) -> String {
        match self {
            DbId::Elevation(m) | DbId::Propagation(m) => {
                format!("{} {}", self.title(), m.dir_name())
            }
            _ => self.title(),
        }
    }

    /// `Database.Description` (`StationDatabase.cs:48-52`, `AircraftDatabase.cs:50-54`,
    /// `ElevationDatabase.cs:125-130`, `PropagationDatabase.cs:90-94`, `MapDatabase.cs:56-57`).
    pub fn description(self) -> &'static str {
        match self {
            DbId::Stations => {
                "The Scoutbase Station Database is containing location and QRV infos. Each information has a unique key: \n\
                 callsign and 6-digit Maidenhead locator square. \n\
                 The database is periodically updated from a global web resource. The user can modify / add entries via user interface."
            }
            DbId::Aircraft => {
                "Holds all aircraft, airline and airport information.\n\
                 The information is updated periodically from a global web resource.\n\
                 The user cannot change any item."
            }
            DbId::Positions => "Holds aircraft position history.",
            DbId::Signals => "Holds recorded signal strength information",
            DbId::Elevation(_) => {
                "The Scoutbase Elevation Database is containing various elevation information.\n\
                 The basic elevation information is kept unique per  6digit-Maidenhead Locator and is updated periodically from a global web resource.\n\
                 The path and horizon information are unique per one oder between two geographical locations.\n\
                 These values are (pre-)calculated and stored at runtime.\n\
                 All values are based on a distinct elevation model either GLOBE, SRTM3, SRTM1 or ASTER."
            }
            DbId::Propagation(_) => {
                "The Scoutbase Propagation Database is containing propagation path and horizon information.\n\
                 The info is unique for one single or between two geographical locations, heights, frequency, F1-Clearance and calculation stepwidth.\n\
                 All calculations are based on a distinct elevation model GLOBE, SRTM3, SRTM1 or ASTER.\n\
                 All values are (pre-)calculated and stored at runtime."
            }
            DbId::MapTiles => {
                "The Scoutbase Map Database is containing map tiles and is serviced mainly from GMaps.NET library.\n\
                 This object provides an interface for direct reading from / writing to database."
            }
        }
    }
}

/// What the maintenance dialogs ask a worker thread to do.
#[derive(Debug, Clone, PartialEq)]
pub enum MaintenanceJob {
    /// File path and size [MB] of every database.
    Sizes,
    /// Tables of a database with description and row count.
    Tables(DbId),
    /// Delete all rows of a table; answered with the fresh table list.
    ClearTable(DbId, String),
    /// The first [`VIEW_LIMIT`] rows of a table, without BLOB columns.
    View(DbId, String),
    /// `ElevationPathDeleteAll` for all five models.
    DeleteElevationPaths,
    /// `PropagationPathDeleteAll` for all five models.
    DeletePropagationPaths,
    /// Remove the map tile cache directory.
    DeleteMapTiles,
    /// Remove the location and all QRV entries of one station.
    DeleteStation { call: String, loc: String },
    /// Stations whose call matches the LIKE pattern.
    Locations(String),
    /// Which tiles of `model`'s catalogue on `base_url` (restricted to `area`) the database has
    /// (`OptionsDlg.cs:1356-1461`). Downloads the small `files.zip`; read-only otherwise. The
    /// app starts it on entering a model page while "Download missing elevation data" is on,
    /// and from the "Show coverage" button.
    Coverage {
        model: ElevationModel,
        base_url: String,
        area: GRect,
    },
    /// The elevation of the grid cells over `rect` for `model` (`MapStationDlg.cs:288-336`).
    ElevationGrid { rect: GRect, model: ElevationModel },
    /// Preload the map tiles (from the provider's mirror) and the elevation squares of the
    /// area for offline use (`download_area`; owner request). The app starts it only from the
    /// "Download data for the area" dialog's Start button.
    DownloadArea {
        /// The map part: the mirror URL and max zoom, when the Maps box is checked and the
        /// provider has a mirror.
        maps: Option<(String, u8)>,
        /// The elevation part: the base URL, when the Elevation box is checked.
        elevation: Option<String>,
        /// The enabled elevation models.
        models: ElevationEnabled,
        /// The models whose downloaded square zips are kept ("Keep downloaded elevation
        /// tiles").
        keep_tiles: ElevationEnabled,
        area: GRect,
    },
    /// Write the elevation path of the committed My and DX stations to a CSV file
    /// (`btn_Options_Path_Export_Click`, Decision 8). Reads the databases only; the app starts
    /// it only from the Path page's "Export" button and the file picker.
    ExportElevationPath(Box<crate::exports::ElevationPathExport>),
}

impl MaintenanceJob {
    /// True if the job removes data: it only runs after a confirmation.
    pub fn destructive(&self) -> bool {
        matches!(
            self,
            MaintenanceJob::ClearTable(..)
                | MaintenanceJob::DeleteElevationPaths
                | MaintenanceJob::DeletePropagationPaths
                | MaintenanceJob::DeleteMapTiles
                | MaintenanceJob::DeleteStation { .. }
        )
    }

    /// The question of the confirmation (`OptionsDlg.cs:376-401`, `DatabaseMaintenanceDlg.cs:53`,
    /// `:68`). The C# asks nothing before deleting map tiles; the port does. `View` only reads,
    /// but asks as the C# does (it may be slow).
    pub fn confirmation(&self) -> Option<(&'static str, String)> {
        Some(match self {
            MaintenanceJob::ClearTable(_, t) => (
                "Delete All Entries",
                format!("Do you really want to delete all entries of table {t}?"),
            ),
            MaintenanceJob::View(..) => (
                "Database Edit",
                "CAUTION! Pressing \"View\" on large databases may take a long time to open the edit dialog.\n\nDo you really want to continue?".into(),
            ),
            MaintenanceJob::DeleteElevationPaths => (
                "Delete all elevation paths",
                "Are you sure to delete all precalculated elevation paths from database?".into(),
            ),
            MaintenanceJob::DeletePropagationPaths => (
                "Delete all propagation paths",
                "Are you sure to delete all precalculated propagation paths from database?".into(),
            ),
            MaintenanceJob::DeleteMapTiles => (
                "Delete all map tiles",
                "Are you sure to delete all cached map tiles? They are downloaded again when needed.".into(),
            ),
            MaintenanceJob::DeleteStation { call, loc } => (
                "Delete Single Station",
                format!("Do you really want to delete {call} {loc} from the station database?"),
            ),
            _ => return None,
        })
    }
}

/// `TableDescriptions` of the databases (`ElevationDatabase.cs:133-136`,
/// `StationDatabase.cs:53-55`, `PropagationDatabase.cs:95-96`, `AircraftDatabase.cs:58-62`,
/// `MapDatabase.cs:59-60`).
/// Other tables give `"[not found]"`.
pub fn table_description(table: &str) -> &'static str {
    match table {
        "Elevation" => "Holds elevation information per 6digit Maidenhead Locator.",
        "ElevationPath" => "Holds elevation path information between two locations.",
        "ElevationHorizon" => "Holds elevation horizon information for one location.",
        "LocalObstruction" => "Holds local obstruction information for one location.",
        "Location" => "Holds location information.",
        "QRV" => "Holds QRV information.",
        "Table_last_updated" => "Holds Timestamps of last update.",
        "PropagationPath" => "Holds propagation path information.",
        "PropagationHorizon" => "Holds propagation horizon information.",
        "AircraftRegistrations" => "Holds aircraft registration information.",
        "AircraftTypes" => "Holds aircraft type information.",
        "Aircrafts" => "Holds basic aircraft information.",
        "Airlines" => "Holds airline information.",
        "Airports" => "Holds airport information.",
        "Tiles" => "Holds map tile inoformation.",
        "TilesData" => "Holds map tile data.",
        _ => "[not found]",
    }
}

/// The LIKE pattern of the Delete Single Station call field: the text upper-cased and trimmed,
/// at least two characters (`DeleteSingleStationDlg.cs:34-40, :58`).
pub fn locations_pattern(text: &str) -> Option<String> {
    let t = text.trim().to_uppercase();
    (t.chars().count() >= 2).then(|| format!("%{t}%"))
}

/// A path shortened to its last two components for the Options tab (`GetDatabaseDir`).
pub fn shorten_path(path: &str) -> String {
    let parts: Vec<&str> = path.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
    if parts.len() <= 2 {
        path.to_string()
    } else {
        format!(".../{}/{}", parts[parts.len() - 2], parts[parts.len() - 1])
    }
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Run `job` in the calling thread, reporting through `ctx`. Errors become `JobEvent::Failed`.
pub fn run(ctx: &JobCtx, paths: &Paths, job: MaintenanceJob) {
    let r = match job {
        MaintenanceJob::Sizes => sizes(ctx, &paths.data_dir),
        MaintenanceJob::Tables(db) => tables(db, paths).map(|t| ctx.send(JobEvent::Tables(db, t))),
        MaintenanceJob::ClearTable(db, table) => clear_table(ctx, paths, db, &table),
        MaintenanceJob::View(db, table) => view(ctx, paths, db, &table),
        MaintenanceJob::DeleteElevationPaths => delete_paths(ctx, paths, true),
        MaintenanceJob::DeletePropagationPaths => delete_paths(ctx, paths, false),
        MaintenanceJob::DeleteMapTiles => delete_map_tiles(ctx, &paths.data_dir),
        MaintenanceJob::DeleteStation { call, loc } => delete_station(ctx, paths, &call, &loc),
        MaintenanceJob::Locations(pattern) => paths
            .stations
            .locations_like(&pattern)
            .map(|v| {
                let v = v.into_iter().map(|l| (l.call, l.loc)).collect();
                ctx.send(JobEvent::Locations(v));
            })
            .map_err(err),
        MaintenanceJob::Coverage {
            model,
            base_url,
            area,
        } => coverage::run_coverage(ctx, paths, model, &base_url, area),
        MaintenanceJob::ElevationGrid { rect, model } => {
            coverage::run_grid(ctx, paths, rect, model)
        }
        MaintenanceJob::DownloadArea {
            maps,
            elevation,
            models,
            keep_tiles,
            area,
        } => crate::download_area::run(ctx, paths, maps, elevation, models, keep_tiles, area),
        MaintenanceJob::ExportElevationPath(job) => {
            crate::exports::export_elevation_path(ctx, paths, &job)
        }
    };
    if let Err(e) = r {
        ctx.send(JobEvent::Failed(e));
    }
}

/// Run `f` with the connection of `db`. A database file that does not exist is not created.
fn with_db<R>(
    paths: &Paths,
    db: DbId,
    f: impl FnOnce(&as_db::rusqlite::Connection) -> as_db::rusqlite::Result<R>,
) -> Result<R, String> {
    let dir = &paths.data_dir;
    match db {
        DbId::Stations => paths.stations.with_conn(f).map_err(err),
        DbId::Elevation(m) => paths
            .store
            .with_conn(m, |c| f(c).map_err(as_elevation::ElevationError::from))
            .map_err(err),
        DbId::Propagation(m) => paths.engine.with_conn(m, f).map_err(err)?.map_err(err),
        DbId::Aircraft => {
            existing(dir, db)?;
            AircraftDb::open(dir)
                .map_err(err)?
                .with_conn(f)
                .map_err(err)
        }
        DbId::Positions => {
            existing(dir, db)?;
            PositionDb::open(dir)
                .map_err(err)?
                .with_conn(f)
                .map_err(err)
        }
        DbId::Signals => {
            existing(dir, db)?;
            SignalDb::open(dir).map_err(err)?.with_conn(f).map_err(err)
        }
        // Through the store, so the connection has `foreign_keys = ON` and clearing `Tiles`
        // cascades to `TilesData`.
        DbId::MapTiles => {
            existing(dir, db)?;
            TileStore::open(&tiles::store_path(dir))
                .map_err(err)?
                .with_conn(f)
                .map_err(err)
        }
    }
}

fn existing(dir: &Path, db: DbId) -> Result<(), String> {
    if dir.join(db.file_name()).is_file() {
        Ok(())
    } else {
        Err(format!("{} does not exist yet", db.file_name()))
    }
}

/// The sizes of the Options Database page: the C# Info rows and the Rust-only rows.
fn sizes(ctx: &JobCtx, dir: &Path) -> Result<(), String> {
    let v = DbId::options_rows()
        .into_iter()
        .chain(DbId::rust_only_rows())
        .map(|db| {
            let p = dir.join(db.file_name());
            let mb = std::fs::metadata(&p).map_or(0.0, |m| m.len() as f64 / 1024.0 / 1024.0);
            (db, p.display().to_string(), mb)
        })
        .collect();
    ctx.send(JobEvent::Sizes(v));
    Ok(())
}

fn tables(db: DbId, paths: &Paths) -> Result<Vec<(String, String, u64)>, String> {
    with_db(paths, db, |c| {
        as_db::table_list(c)?
            .into_iter()
            // #385: the station-import bookkeeping tables are internal, not user data
            .filter(|t| !as_stations::INTERNAL_TABLES.contains(&t.as_str()))
            .map(|t| {
                let n = as_db::row_count(c, &t)?;
                Ok((t.clone(), table_description(&t).to_string(), n))
            })
            .collect()
    })
}

fn clear_table(ctx: &JobCtx, paths: &Paths, db: DbId, table: &str) -> Result<(), String> {
    if ctx.cancelled() {
        return Ok(());
    }
    let n = if db == DbId::Stations {
        paths.stations.clear_table(table).map_err(err)?
    } else {
        with_db(paths, db, |c| as_db::clear_table(c, table))?
    };
    ctx.progress(format!("{n} entries deleted from table {table}"));
    ctx.send(JobEvent::Tables(db, tables(db, paths)?));
    Ok(())
}

fn view(ctx: &JobCtx, paths: &Paths, db: DbId, table: &str) -> Result<(), String> {
    let as_db::ViewSnapshot {
        columns,
        rows,
        total,
    } = with_db(paths, db, |c| as_db::view_snapshot(c, table, VIEW_LIMIT))?;
    ctx.send(JobEvent::View {
        columns,
        rows,
        total,
    });
    Ok(())
}

/// All five models; the C# does GLOBE, SRTM3 and SRTM1 only (`OptionsDlg.cs:385-403`; finding).
fn delete_paths(ctx: &JobCtx, paths: &Paths, elevation: bool) -> Result<(), String> {
    let mut total = 0;
    for m in ElevationModel::ALL {
        if ctx.cancelled() {
            return Ok(());
        }
        total += if elevation {
            paths.store.elevation_path_delete_all(m).map_err(err)?
        } else {
            paths.engine.path_delete_all(m).map_err(err)?
        };
    }
    let what = if elevation {
        "elevation"
    } else {
        "propagation"
    };
    ctx.send(JobEvent::Done(format!("{total} {what} paths deleted")));
    Ok(())
}

fn delete_map_tiles(ctx: &JobCtx, data_dir: &Path) -> Result<(), String> {
    if ctx.cancelled() {
        return Ok(());
    }
    clear_tile_cache(data_dir)?;
    ctx.send(JobEvent::Done("map tile cache deleted".into()));
    Ok(())
}

/// The directory `data_dir/tiles` if it is safe to remove: `data_dir` is a non-empty, non-root,
/// non-home path and the cache is exactly `tiles_cache_dir(data_dir)`.
fn safe_tile_dir(data_dir: &Path) -> Result<PathBuf, String> {
    let dir = tiles::tiles_cache_dir(data_dir);
    let bad = data_dir_unsafe(data_dir)
        || dir.file_name().and_then(|n| n.to_str()) != Some("tiles")
        || dir.parent() != Some(data_dir);
    if bad {
        return Err(format!(
            "refusing to delete tiles in {}",
            data_dir.display()
        ));
    }
    Ok(dir)
}

/// A data directory nothing may be deleted in: empty, relative, a root, a home directory
/// (`home_dirs`) or one of its ancestors, or a system folder (`system_roots`), also when it only resolves to one
/// of them (a symbolic link, a linked ancestor, `..`).
pub(crate) fn data_dir_unsafe(data_dir: &Path) -> bool {
    let homes = home_dirs(
        std::env::var_os("HOME").as_deref(),
        std::env::var_os("USERPROFILE").as_deref(),
    );
    dir_unsafe_homes(data_dir, &homes)
}

/// The home directories to protect: every non-empty one of `HOME` and the native profile
/// (`USERPROFILE`), the native profile first on Windows, so a `HOME` set elsewhere (or empty)
/// never hides the real profile.
pub(crate) fn home_dirs(
    home: Option<&std::ffi::OsStr>,
    profile: Option<&std::ffi::OsStr>,
) -> Vec<PathBuf> {
    let order = if cfg!(windows) {
        [profile, home]
    } else {
        [home, profile]
    };
    let mut out: Vec<PathBuf> = Vec::new();
    for h in order.into_iter().flatten().filter(|h| !h.is_empty()) {
        let h = PathBuf::from(h);
        if !out.contains(&h) {
            out.push(h);
        }
    }
    out
}

/// `dir_unsafe_homes` with one home directory (or none).
#[cfg(test)]
pub(crate) fn dir_unsafe(data_dir: &Path, home: Option<&Path>) -> bool {
    let homes: Vec<PathBuf> = home.map(Path::to_path_buf).into_iter().collect();
    dir_unsafe_homes(data_dir, &homes)
}

/// `data_dir_unsafe` with the home directories given (testable without changing the
/// environment). The data directory and its canonical form are compared with each home
/// directory, its canonical form and their ancestors, and with the system folders and their canonical forms;
/// on Unix also by device and inode, so a second name of one of them (a macOS Data-volume
/// alias) is refused too. A data directory that cannot be resolved for another reason than a
/// missing path is unsafe; a missing one holds nothing to delete, so the path checks alone apply.
pub(crate) fn dir_unsafe_homes(data_dir: &Path, homes: &[PathBuf]) -> bool {
    if data_dir.as_os_str().is_empty() || !data_dir.is_absolute() || data_dir.parent().is_none() {
        return true;
    }
    let real = match std::fs::canonicalize(data_dir) {
        Ok(p) => Some(p),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return true,
    };
    if real.as_deref().is_some_and(|r| r.parent().is_none()) {
        return true;
    }
    let homes: Vec<PathBuf> = homes
        .iter()
        .filter(|h| !h.as_os_str().is_empty())
        .flat_map(|h| [Some(h.to_path_buf()), std::fs::canonicalize(h).ok()])
        .flatten()
        .collect();
    let roots: Vec<PathBuf> = system_roots()
        .into_iter()
        .flat_map(|r| {
            let real = std::fs::canonicalize(&r).ok();
            [Some(r), real]
        })
        .flatten()
        .collect();
    // the home and every ancestor of it, and the system folders
    let refused = |d: &Path| {
        homes.iter().any(|h| h.ancestors().any(|a| a == d)) || roots.iter().any(|r| r == d)
    };
    std::iter::once(data_dir)
        .chain(real.as_deref())
        .any(refused)
        || same_dir_as_any(
            data_dir,
            homes
                .iter()
                .flat_map(|h| h.ancestors())
                .chain(roots.iter().map(PathBuf::as_path))
                .chain([Path::new("/")]),
        )
}

/// On Unix: `dir` (links followed) is the same directory, by device and inode, as one of
/// `protected` (links followed). This catches a second name no path comparison resolves, such as
/// the macOS Data-volume name `/System/Volumes/Data/private/var` of `/var`.
#[cfg(unix)]
fn same_dir_as_any<'a>(dir: &Path, protected: impl Iterator<Item = &'a Path>) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Ok(d) = std::fs::metadata(dir) else {
        return false;
    };
    protected
        .filter_map(|p| std::fs::metadata(p).ok())
        .any(|m| m.dev() == d.dev() && m.ino() == d.ino())
}

#[cfg(not(unix))]
fn same_dir_as_any<'a>(_dir: &Path, _protected: impl Iterator<Item = &'a Path>) -> bool {
    false
}

/// The well-known system folders `dir_unsafe` refuses: on Unix the fixed system roots, on
/// Windows the Windows and Program Files folders named by the environment.
pub(crate) fn system_roots() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    #[cfg(unix)]
    roots.extend(
        [
            "/usr",
            "/etc",
            "/var",
            "/bin",
            "/sbin",
            "/opt",
            "/System",
            "/Library",
            "/Applications",
            // macOS: the real home of /var, /etc and /tmp, and the Data volume root
            "/private",
            "/System/Volumes/Data",
        ]
        .map(PathBuf::from),
    );
    #[cfg(windows)]
    roots.extend(
        [
            "SystemRoot",
            "windir",
            "ProgramFiles",
            "ProgramFiles(x86)",
            "ProgramW6432",
        ]
        .into_iter()
        .filter_map(std::env::var_os)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from),
    );
    roots
}

/// Remove the walkers tile cache `data_dir/tiles` and nothing else. A symlink in its place is
/// refused, so it cannot lead out of the data directory. `remove_dir_all` does not follow links
/// inside the cache either: it removes the links.
pub fn clear_tile_cache(data_dir: &Path) -> Result<(), String> {
    let dir = safe_tile_dir(data_dir)?;
    // a file where the data directory should be: Unix reports "not a directory" for the path
    // below it, Windows reports "not found"; refuse it the same way on every OS
    if std::fs::metadata(data_dir).is_ok_and(|m| !m.is_dir()) {
        return Err(format!("{} is not a directory", data_dir.display()));
    }
    match std::fs::symlink_metadata(&dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(err(e)),
        Ok(m) if m.file_type().is_symlink() => {
            Err(format!("{} is a symbolic link: not deleted", dir.display()))
        }
        Ok(m) if !m.is_dir() => Err(format!("{} is not a directory", dir.display())),
        Ok(_) => std::fs::remove_dir_all(&dir).map_err(err),
    }
}

fn delete_station(ctx: &JobCtx, paths: &Paths, call: &str, loc: &str) -> Result<(), String> {
    if call.trim().is_empty() || loc.trim().is_empty() {
        return Err("call and locator are required".into());
    }
    if ctx.cancelled() {
        return Ok(());
    }
    let st = &paths.stations;
    let l = st.location_delete(call, loc).map_err(err)?;
    let q = st.qrv_delete(call, loc, Band::All).map_err(err)?;
    ctx.send(JobEvent::Done(if l || q {
        format!("{call} {loc} deleted")
    } else {
        format!("{call} {loc} not found")
    }));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{table_description, DbId};
    use as_elevation::ElevationModel;
    use std::path::Path;

    #[test]
    fn cleanup_list_excludes_map_tiles() {
        // `cleanup.rs` deletes every database of `all()`; the map tile store is not one.
        assert!(!DbId::all().contains(&DbId::MapTiles));
    }

    #[test]
    fn map_tiles_tables_have_descriptions() {
        // `MapDatabase.cs:59-60`, verbatim (typo included).
        assert_eq!(table_description("Tiles"), "Holds map tile inoformation.");
        assert_eq!(table_description("TilesData"), "Holds map tile data.");
    }

    #[test]
    fn map_tiles_is_the_tile_store() {
        let db = DbId::MapTiles;
        assert_eq!(
            Path::new("/data").join(db.file_name()),
            crate::tiles::store_path(Path::new("/data"))
        );
        assert_eq!(db.title(), "ScoutBase Map Database (GMaps.NET)");
        assert_eq!(
            db.description(),
            "The Scoutbase Map Database is containing map tiles and is serviced mainly from GMaps.NET library.\n\
             This object provides an interface for direct reading from / writing to database."
        );
    }

    #[test]
    fn options_rows_follow_the_csharp_info_box() {
        use ElevationModel::*;
        assert_eq!(
            DbId::options_rows(),
            [
                DbId::Stations,
                DbId::Aircraft,
                DbId::Propagation(Globe),
                DbId::Propagation(Srtm3),
                DbId::Propagation(Srtm1),
                DbId::Elevation(Globe),
                DbId::Elevation(Srtm3),
                DbId::Elevation(Srtm1),
                DbId::Elevation(Aster3),
                DbId::Elevation(Aster1),
                DbId::MapTiles,
            ]
        );
        assert_eq!(
            DbId::rust_only_rows(),
            [
                DbId::Positions,
                DbId::Signals,
                DbId::Propagation(Aster3),
                DbId::Propagation(Aster1),
            ]
        );
        // Together the rows list every database of `all()` once, plus the tile store.
        let mut rows: Vec<DbId> = DbId::options_rows()
            .into_iter()
            .chain(DbId::rust_only_rows())
            .collect();
        rows.retain(|d| *d != DbId::MapTiles);
        assert_eq!(rows.len(), DbId::all().len());
        assert!(DbId::all().iter().all(|d| rows.contains(d)));
    }

    /// An alias of a fake home or of a root is as unsafe as the directory itself: the guard
    /// compares the resolved data directory with the home directory and its resolved form.
    #[cfg(unix)]
    #[test]
    fn aliases_of_home_and_root_are_unsafe() {
        use super::dir_unsafe;
        use std::os::unix::fs::symlink;
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("home");
        std::fs::create_dir_all(home.join("sub")).unwrap();
        let home_link = t.path().join("home-link");
        symlink(&home, &home_link).unwrap();
        let root_link = t.path().join("root-link");
        symlink("/", &root_link).unwrap();
        let parent_link = t.path().join("parent-link");
        symlink(t.path(), &parent_link).unwrap();
        let fake = Some(home.as_path());
        // the plain directories
        assert!(dir_unsafe(&home, fake));
        assert!(!dir_unsafe(&home.join("sub"), fake));
        // a data dir that is a symlink to the home or to the root
        assert!(dir_unsafe(&home_link, fake), "link to home");
        assert!(dir_unsafe(&root_link, fake), "link to /");
        // home reached through a linked ancestor, or through `..`
        assert!(
            dir_unsafe(&parent_link.join("home"), fake),
            "linked ancestor"
        );
        assert!(dir_unsafe(&home.join("sub").join(".."), fake), "dot-dot");
        // the home itself given as a link: its resolved form counts too
        assert!(
            dir_unsafe(&home, Some(home_link.as_path())),
            "home as a link"
        );
        // a missing data dir has nothing to resolve: the path checks alone apply
        assert!(!dir_unsafe(&home.join("missing"), fake));
    }

    /// Every ancestor of the home directory is unsafe (its direct children are other homes or
    /// system folders), also through an alias; a sibling of the home and a folder below it are not.
    #[test]
    fn ancestors_of_home_are_unsafe() {
        use super::dir_unsafe;
        let t = tempfile::tempdir().unwrap();
        let users = t.path().join("users");
        let home = users.join("te1st");
        std::fs::create_dir_all(home.join("sub")).unwrap();
        std::fs::create_dir_all(users.join("te2st")).unwrap();
        let fake = Some(home.as_path());
        assert!(dir_unsafe(&users, fake), "parent of home");
        assert!(dir_unsafe(t.path(), fake), "grandparent of home");
        assert!(
            dir_unsafe(&home.join("sub").join("..").join(".."), fake),
            "parent of home through dot-dot"
        );
        assert!(!dir_unsafe(&users.join("te2st"), fake), "sibling of home");
        assert!(!dir_unsafe(&home.join("sub"), fake), "below home");
        #[cfg(unix)]
        {
            let link = t.path().join("users-link");
            std::os::unix::fs::symlink(&users, &link).unwrap();
            assert!(dir_unsafe(&link, fake), "link to the parent of home");
            // home given as a link: the ancestors of its resolved form count too
            let home_link = t.path().join("home-link");
            std::os::unix::fs::symlink(&home, &home_link).unwrap();
            assert!(dir_unsafe(&users, Some(home_link.as_path())));
        }
    }

    /// The well-known system folders are unsafe whatever the home directory is.
    #[test]
    fn system_roots_are_unsafe() {
        use super::{dir_unsafe, system_roots};
        let roots = system_roots();
        #[cfg(unix)]
        for p in [
            "/usr",
            "/etc",
            "/var",
            "/bin",
            "/sbin",
            "/opt",
            "/System",
            "/Library",
            "/Applications",
            "/private",
            "/System/Volumes/Data",
        ] {
            assert!(roots.iter().any(|r| r == Path::new(p)), "{p} listed");
            assert!(dir_unsafe(Path::new(p), None), "{p} refused");
        }
        #[cfg(windows)]
        for var in ["SystemRoot", "ProgramFiles"] {
            if let Some(p) = std::env::var_os(var) {
                assert!(dir_unsafe(Path::new(&p), None), "{var} refused");
            }
        }
        assert!(!roots.is_empty());
        let t = tempfile::tempdir().unwrap();
        assert!(!dir_unsafe(&t.path().join("data"), None), "a plain folder");
    }

    /// A second name of a protected directory that no path comparison resolves (the macOS
    /// Data-volume names of `/var`, `/Users` and `/private`) is refused by its device and inode. Read-only:
    /// checked only where the alias exists and is the same directory.
    #[cfg(unix)]
    #[test]
    fn volume_aliases_of_protected_dirs_are_unsafe() {
        use super::dir_unsafe;
        use std::os::unix::fs::MetadataExt;
        let same = |a: &str, b: &str| match (std::fs::metadata(a), std::fs::metadata(b)) {
            (Ok(x), Ok(y)) => x.dev() == y.dev() && x.ino() == y.ino(),
            _ => false,
        };
        let home = Path::new("/Users/te1st");
        for (alias, dir) in [
            ("/System/Volumes/Data/private/var", "/var"),
            ("/System/Volumes/Data/Users", "/Users"),
            ("/System/Volumes/Data/private", "/private"),
        ] {
            if same(alias, dir) {
                assert!(dir_unsafe(Path::new(alias), Some(home)), "{alias} refused");
            }
        }
        // a folder below a protected directory stays safe
        let t = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(t.path().join("data")).unwrap();
        assert!(!dir_unsafe(&t.path().join("data"), Some(home)));
    }

    /// Both home variables count, an empty one is ignored, and the native profile comes first
    /// on Windows; every home and its ancestors are refused.
    #[test]
    fn every_home_variable_is_guarded() {
        use super::{dir_unsafe_homes, home_dirs};
        use std::ffi::OsStr;
        use std::path::PathBuf;
        let t = tempfile::tempdir().unwrap();
        let a = t.path().join("a").join("te1st");
        let b = t.path().join("b").join("te2st");
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        assert_eq!(
            home_dirs(Some(OsStr::new("")), Some(b.as_os_str())),
            vec![b.clone()],
            "empty HOME does not mask the profile"
        );
        let both = home_dirs(Some(a.as_os_str()), Some(b.as_os_str()));
        assert!(both.contains(&a) && both.contains(&b), "{both:?}");
        if cfg!(windows) {
            assert_eq!(both.first(), Some(&b), "native profile first");
        }
        assert_eq!(home_dirs(None, None), Vec::<PathBuf>::new());
        assert!(dir_unsafe_homes(&b, &both), "second home");
        assert!(
            dir_unsafe_homes(&t.path().join("b"), &both),
            "ancestor of second home"
        );
        assert!(!dir_unsafe_homes(&b.join("data"), &both), "below a home");
    }
}
