//! History from a URL: a generic downloader for per-day archives of ADS-B snapshots
//! (`HistoryFromURLDlg`, `MapDlg.cs:8653-8920`). There is no default URL: the user supplies it.
//!
//! The archive is a zip with one `acList` JSON per step (`<date>-HHMMZ.json`). The entries are
//! read in memory straight from the zip (the C# extraction is commented out, :8730-8734).

use crate::background::strip_query;
use crate::jobs::{JobCtx, JobEvent};
use as_aircraft::db::{AircraftDb, AircraftType};
use as_aircraft::position_files::read_csv;
use as_aircraft::positions::PositionDb;
use as_aircraft::{check, PlaneCategory, PlaneInfo};
use as_settings::Area;
use as_settings::Settings;
use chrono::{DateTime, NaiveDate, Utc};
use serde_json::Value;
use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

/// Free space the job needs before it starts (MapDlg.cs:8875-8878).
const MIN_FREE_BYTES: u64 = 50 * 1024 * 1024 * 1024;
/// Largest uncompressed size read from one zip entry; bigger ones are skipped (zip bomb guard).
pub const MAX_ENTRY_BYTES: u64 = 256 * 1024 * 1024;
/// No data for this long ends the download as stalled.
pub const STALL: Duration = Duration::from_secs(60);
/// Longest a transfer thread lives (a day archive is about 8 GB).
const MAX_TRANSFER: Duration = Duration::from_secs(12 * 3600);
const POLL: Duration = Duration::from_millis(100);
const CHUNK: usize = 1000;

/// `base` + `/` (if missing) + `<date>.zip` (MapDlg.cs:8880-8890); a `?query` of `base` stays
/// last.
pub fn archive_url(base: &str, date: NaiveDate) -> String {
    // a query belongs after the file name (the C# concatenates blindly)
    let (path, query) = base.split_at(base.find('?').unwrap_or(base.len()));
    let slash = if path.ends_with('/') { "" } else { "/" };
    format!("{path}{slash}{}.zip{query}", date.format("%Y-%m-%d"))
}

/// `<date>-HHMMZ.json` for every step of the day (MapDlg.cs:8740-8750).
pub fn step_entry_names(date: NaiveDate, step_min: u32) -> Vec<String> {
    (0..1440u32)
        .step_by(step_min.max(1) as usize)
        .map(|i| {
            format!(
                "{}-{:02}{:02}Z.json",
                date.format("%Y-%m-%d"),
                i / 60,
                i % 60
            )
        })
        .collect()
}

fn str_of(o: &serde_json::Map<String, Value>, k: &str) -> Option<String> {
    o.get(k).and_then(Value::as_str).map(str::to_string)
}

/// A number or numeric string. Absent or null is `Ok(None)`; any other type is an error, which
/// drops the record (the C# conversion throws and its `catch` skips the plane).
fn num_of(o: &serde_json::Map<String, Value>, k: &str) -> Result<Option<f64>, ()> {
    match o.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => n.as_f64().map(Some).ok_or(()),
        Some(Value::String(s)) => s.trim().parse::<f64>().map(Some).map_err(|_| ()),
        Some(_) => Err(()),
    }
}

/// `ReadPropertyDoubleToInt`: truncated, `int.MinValue` when absent or out of range.
fn int_of(o: &serde_json::Map<String, Value>, k: &str) -> Result<f64, ()> {
    Ok(match num_of(o, k)? {
        Some(d) if d >= i32::MIN as f64 && d <= i32::MAX as f64 => d.trunc(),
        _ => i32::MIN as f64,
    })
}

fn plane_of(
    o: &serde_json::Map<String, Value>,
    types: &dyn Fn(&str) -> Option<AircraftType>,
) -> Result<PlaneInfo, ()> {
    let type_code = str_of(o, "Type").unwrap_or_default();
    let (manufacturer, model, category) = match types(&type_code) {
        Some(t) => (t.manufacturer, t.model, t.category),
        None => ("[unknown]".into(), "[unknown]".into(), PlaneCategory::None),
    };
    let time = num_of(o, "PosTime")?
        .and_then(|ms| DateTime::from_timestamp_millis(ms as i64))
        .unwrap_or(DateTime::<Utc>::MIN_UTC);
    Ok(PlaneInfo {
        time,
        call: str_of(o, "Call").unwrap_or_default(),
        reg: str_of(o, "Reg").unwrap_or_default(),
        hex: str_of(o, "Icao").unwrap_or_default(),
        // ReadPropertyDouble: `double.MinValue` when absent
        lat: num_of(o, "Lat")?.unwrap_or(f64::MIN),
        lon: num_of(o, "Long")?.unwrap_or(f64::MIN),
        track: int_of(o, "Trak")?,
        // "GAlt", the altitude corrected by air pressure, not "Alt" (MapDlg.cs:8776)
        alt_ft: int_of(o, "GAlt")?,
        speed_kts: int_of(o, "Spd")?,
        type_code,
        manufacturer,
        model,
        category,
        ..PlaneInfo::default()
    })
}

/// The planes of `root.acList[]` (MapDlg.cs:8752-8800); the type is completed from `types`.
/// A text that is not JSON, or has no `acList` array, gives no planes.
pub fn parse_aclist(json: &str, types: &dyn Fn(&str) -> Option<AircraftType>) -> Vec<PlaneInfo> {
    let Ok(root) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    let Some(list) = root.get("acList").and_then(Value::as_array) else {
        return Vec::new();
    };
    list.iter()
        .filter_map(Value::as_object)
        .filter_map(|o| plane_of(o, types).ok())
        .collect()
}

/// The altitude and area limits of the live feed, copied from the settings. (The job carries
/// this instead of `Settings`, whose `Debug` output holds credentials.)
#[derive(Debug, Clone, PartialEq)]
pub struct Filter {
    pub min_alt_m: i32,
    pub max_alt_m: i32,
    pub area: Area,
}

impl Filter {
    pub fn from_settings(s: &Settings) -> Self {
        Self {
            min_alt_m: s.planes_min_alt_m,
            max_alt_m: s.planes_max_alt_m,
            area: s.area,
        }
    }

    pub fn keep(&self, p: &PlaneInfo) -> bool {
        let a = &self.area;
        check::plane(p)
            && p.alt_m() >= f64::from(self.min_alt_m)
            && p.alt_m() <= f64::from(self.max_alt_m)
            && p.lat >= a.min_lat
            && p.lat <= a.max_lat
            && p.lon >= a.min_lon
            && p.lon <= a.max_lon
    }
}

/// `check::plane`, the altitude window and the area of `s` (MapDlg.cs:8800-8815).
pub fn keep(p: &PlaneInfo, s: &Settings) -> bool {
    Filter::from_settings(s).keep(p)
}

/// Free space of the volume that holds a directory.
pub trait DiskSpace {
    fn available(&self, dir: &Path) -> io::Result<u64>;
}

/// The real disk, through `fs4`.
pub struct Fs4Disk;

impl DiskSpace for Fs4Disk {
    fn available(&self, dir: &Path) -> io::Result<u64> {
        fs4::available_space(dir)
    }
}

/// Run directories of this process are `<pid>-<n>` with `n` from this counter.
static RUNS: AtomicU64 = AtomicU64::new(0);

/// Destinations a copy of this process is writing (`publish_with`, case 3). The guard is per
/// process: another AirScout process sees the copy's exclusive `File::lock` instead, where the
/// platform honours it. Where it does not, that process can briefly see a half-written copy (it
/// then reports the archive as unreadable and keeps it).
static PUBLISHING: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Default::default);

/// The C# "Not enough disk space to run this operation." with the folder it means.
fn no_space(dir: &Path) -> String {
    format!(
        "Not enough disk space to run this operation: {}",
        dir.display()
    )
}

/// The free space of `dir` could not be read.
fn unknown_space(dir: &Path, e: &io::Error) -> String {
    format!("cannot read the free disk space of {}: {e}", dir.display())
}

/// Largest piece a cross-device copy writes before it checks the cancel flag again.
const COPY_CHUNK: u64 = 1024 * 1024;

fn changed(p: &Path) -> String {
    format!("staging changed: {}", p.display())
}

/// `p` is a real directory: no symbolic link.
fn real_dir(p: &Path) -> Result<(), String> {
    match fs::symlink_metadata(p) {
        Ok(m) if m.is_dir() => Ok(()),
        Ok(_) => Err(format!(
            "{} is a symbolic link or not a directory",
            p.display()
        )),
        Err(e) => Err(format!("cannot read {}: {e}", p.display())),
    }
}

/// What identifies a directory across a rename: device and inode on Unix.
#[cfg(unix)]
pub(crate) type DirId = (u64, u64);

#[cfg(unix)]
pub(crate) fn dir_id(m: &fs::Metadata) -> DirId {
    use std::os::unix::fs::MetadataExt;
    (m.dev(), m.ino())
}

/// Elsewhere the creation time, best effort (std has no stable file index there).
#[cfg(not(unix))]
pub(crate) type DirId = Option<std::time::SystemTime>;

#[cfg(not(unix))]
pub(crate) fn dir_id(m: &fs::Metadata) -> DirId {
    m.created().ok()
}

/// The per-run staging directory `<data>/Tmp/HistoryStaging/<pid>-<n>`: the `.part` file, the
/// downloaded archive and the CSV of one run. It owns every removal of the run, and each one
/// is checked immediately before it (`check`); a swap of an ancestor of the data directory
/// between the check and the call is the residual race the plan accepts.
pub struct Staging {
    pub dir: PathBuf,
    data: PathBuf,
    /// The canonical data directory and its identity, pinned at staging: a data directory
    /// replaced later (renamed away, a link or another directory in its place) fails `check`.
    canon: PathBuf,
    id: DirId,
    names: Vec<String>,
    done: bool,
}

/// A fresh staging directory for one run, made with `create_dir` (never reused). Refused when
/// `<data>/Tmp`, `HistoryStaging` or the run directory is a symbolic link or not a directory,
/// or when the run directory does not lie inside the data directory.
pub fn stage(data_dir: &Path) -> Result<Staging, String> {
    fs::create_dir_all(data_dir)
        .map_err(|e| format!("cannot create {}: {e}", data_dir.display()))?;
    let canon = fs::canonicalize(data_dir)
        .map_err(|e| format!("cannot read {}: {e}", data_dir.display()))?;
    let id = match fs::symlink_metadata(&canon) {
        Ok(m) if m.is_dir() => dir_id(&m),
        Ok(_) => return Err(format!("{} is not a directory", canon.display())),
        Err(e) => return Err(format!("cannot read {}: {e}", canon.display())),
    };
    let tmp = data_dir.join("Tmp");
    let root = tmp.join("HistoryStaging");
    for d in [&tmp, &root] {
        match fs::create_dir(d) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("cannot create {}: {e}", d.display())),
        }
        real_dir(d)?;
    }
    let pid = std::process::id();
    let dir = loop {
        let d = root.join(format!("{pid}-{}", RUNS.fetch_add(1, Ordering::Relaxed)));
        match fs::create_dir(&d) {
            Ok(()) => break d,
            // left by an earlier process with the same pid: take the next number
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("cannot create {}: {e}", d.display())),
        }
    };
    let s = Staging {
        dir,
        data: data_dir.to_path_buf(),
        canon,
        id,
        names: Vec::new(),
        done: false,
    };
    s.check()?;
    Ok(s)
}

impl Staging {
    /// Record the run's own file names: `<stem>.zip.part`, `<stem>.zip`, `<stem>.csv`.
    pub(crate) fn claim(&mut self, stem: &str) {
        self.names = ["zip.part", "zip", "csv"]
            .iter()
            .map(|x| format!("{stem}.{x}"))
            .collect();
    }

    /// The data directory still resolves to the canonical directory pinned at staging, which
    /// is still the same directory; the canonical run directory lies inside it; and
    /// `<data>/Tmp`, `HistoryStaging` and the run directory are real directories (no symbolic
    /// link).
    fn check(&self) -> Result<(), String> {
        let data = fs::canonicalize(&self.data).map_err(|_| changed(&self.data))?;
        if data != self.canon {
            return Err(changed(&self.data));
        }
        match fs::symlink_metadata(&self.canon) {
            Ok(m) if m.is_dir() && dir_id(&m) == self.id => {}
            _ => return Err(changed(&self.data)),
        }
        let tmp = self.data.join("Tmp");
        let root = tmp.join("HistoryStaging");
        for p in [&tmp, &root, &self.dir] {
            real_dir(p).map_err(|_| changed(p))?;
        }
        let run = fs::canonicalize(&self.dir).map_err(|_| changed(&self.dir))?;
        if run == self.canon || !run.starts_with(&self.canon) {
            return Err(changed(&self.dir));
        }
        Ok(())
    }

    /// `<run dir>/<name>` if it is a regular file, `None` if it does not exist.
    fn own_file(&self, name: &str) -> Result<Option<PathBuf>, String> {
        let p = self.dir.join(name);
        if Path::new(name).file_name() != Some(std::ffi::OsStr::new(name)) {
            return Err(changed(&p));
        }
        match fs::symlink_metadata(&p) {
            Ok(m) if m.file_type().is_file() => Ok(Some(p)),
            Ok(_) => Err(changed(&p)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("cannot read {}: {e}", p.display())),
        }
    }

    /// Remove `<run dir>/<name>`, checked immediately before the call.
    fn remove_own(&self, name: &str) -> Result<(), String> {
        let nothing = |e: String| format!("{e}, nothing removed");
        self.check().map_err(nothing)?;
        let Some(p) = self.own_file(name).map_err(nothing)? else {
            return Ok(());
        };
        fs::remove_file(&p).map_err(|e| format!("cannot remove {}: {e}", p.display()))
    }

    /// Rename `from` to `to` inside the run directory, checked immediately before the call.
    fn rename_own(&self, from: &str, to: &str) -> Result<(), String> {
        let nothing = |e: String| format!("{e}, nothing renamed");
        self.check().map_err(nothing)?;
        let src = self
            .own_file(from)
            .map_err(nothing)?
            .ok_or_else(|| format!("{} is missing", self.dir.join(from).display()))?;
        let dst = self.dir.join(to);
        if fs::symlink_metadata(&dst).is_ok() {
            return Err(nothing(changed(&dst)));
        }
        fs::rename(&src, &dst).map_err(|e| format!("cannot rename {}: {e}", src.display()))
    }

    /// Create `<run dir>/<name>` for reading and writing; it must not exist (`create_new`
    /// neither truncates nor follows a final symbolic link). Checked immediately before.
    fn create_own(&self, name: &str) -> Result<File, String> {
        self.check().map_err(|e| format!("{e}, nothing created"))?;
        let p = self.dir.join(name);
        OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&p)
            .map_err(|e| format!("cannot write {}: {e}", p.display()))
    }

    /// Remove the run's own files, then the run directory (never recursive).
    fn cleanup(&mut self) -> Result<(), String> {
        self.done = true;
        let mut first = None;
        for n in std::mem::take(&mut self.names) {
            if let Err(e) = self.remove_own(&n) {
                first.get_or_insert(e);
            }
        }
        if let Some(e) = first {
            return Err(e);
        }
        self.check().map_err(|e| format!("{e}, nothing removed"))?;
        fs::remove_dir(&self.dir).map_err(|e| format!("{} kept: {e}", self.dir.display()))
    }

    /// Remove the run's own files (`<stem>.zip.part`, `<stem>.zip`, `<stem>.csv`) and then the
    /// run directory with `remove_dir`, so a directory that holds anything else stays.
    pub fn finish(mut self) -> Result<(), String> {
        self.cleanup()
    }
}

impl Drop for Staging {
    /// A panic or an exit that skipped `finish`: the same cleanup, best effort.
    fn drop(&mut self) {
        if !self.done {
            if let Err(e) = self.cleanup() {
                eprintln!("warning: history download staging left in place: {e}");
            }
        }
    }
}

/// How `publish` placed a staged file in the destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Published {
    /// A hard link: the destination is the staged file.
    Linked,
    /// A new file with the staged bytes (another device, or no hard links).
    Copied,
    /// A file of that name was there already; it was kept untouched.
    AlreadyThere,
}

/// The file operations of `publish_with`, a test seam: `publish` passes the real ones.
pub(crate) struct PublishIo<'a> {
    pub link: &'a dyn Fn(&Path, &Path) -> io::Result<()>,
    /// Writes one chunk of at most 1 MiB.
    pub write: &'a dyn Fn(&mut File, &[u8]) -> io::Result<()>,
    pub sync: &'a dyn Fn(&File) -> io::Result<()>,
    /// Free space of the volume that holds a directory.
    pub available: &'a dyn Fn(&Path) -> io::Result<u64>,
}

fn link_file(staged: &Path, dest: &Path) -> io::Result<()> {
    fs::hard_link(staged, dest)
}

fn write_chunk(f: &mut File, b: &[u8]) -> io::Result<()> {
    f.write_all(b)
}

fn sync_file(f: &File) -> io::Result<()> {
    f.sync_all()
}

/// Place `staged` at `dest` without ever replacing a file there.
pub fn publish(staged: &Path, dest: &Path, ctx: &JobCtx) -> Result<Published, String> {
    publish_with(
        staged,
        dest,
        ctx,
        PublishIo {
            link: &link_file,
            write: &write_chunk,
            sync: &sync_file,
            available: &|d| Fs4Disk.available(d),
        },
    )
}

/// `publish` with its file operations. A hard link first (atomic, and it fails instead of
/// replacing); on another error a copy into a file made with `create_new`. A file that is
/// already at `dest`, or that a copy of this process is still writing, is kept untouched.
pub(crate) fn publish_with(
    staged: &Path,
    dest: &Path,
    ctx: &JobCtx,
    io: PublishIo,
) -> Result<Published, String> {
    match (io.link)(staged, dest) {
        Ok(()) => return Ok(Published::Linked),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(Published::AlreadyThere),
        Err(_) => {}
    }
    let size = fs::metadata(staged)
        .map_err(|e| format!("cannot read {}: {e}", staged.display()))?
        .len();
    let parent = match dest.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let free = (io.available)(parent).map_err(|e| unknown_space(parent, &e))?;
    if free < size {
        return Err(no_space(parent));
    }
    let mut src =
        File::open(staged).map_err(|e| format!("cannot read {}: {e}", staged.display()))?;
    let Some(busy) = Busy::enter(dest) else {
        return Ok(Published::AlreadyThere);
    };
    let mut out = match OpenOptions::new().write(true).create_new(true).open(dest) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(Published::AlreadyThere),
        Err(e) => return Err(format!("cannot write {}: {e}", dest.display())),
    };
    // other processes see the copy as busy where the platform supports the lock
    let locked = out.lock().is_ok();
    let copied = copy_chunks(&mut src, &mut out, ctx, &io);
    if locked {
        let _ = out.unlock();
    }
    drop(out);
    drop(busy);
    copied.map(|()| Published::Copied).map_err(|reason| {
        format!(
            "the copy to {} did not complete: {reason}; the file is kept and checked again on \
             the next start",
            dest.display()
        )
    })
}

fn copy_chunks(src: &mut File, out: &mut File, ctx: &JobCtx, io: &PublishIo) -> Result<(), String> {
    let mut buf = Vec::with_capacity(COPY_CHUNK as usize);
    loop {
        if ctx.cancelled() {
            return Err("cancelled".into());
        }
        buf.clear();
        let n = Read::by_ref(src)
            .take(COPY_CHUNK)
            .read_to_end(&mut buf)
            .map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        (io.write)(out, &buf).map_err(|e| e.to_string())?;
    }
    (io.sync)(out).map_err(|e| e.to_string())
}

/// The key of `dest` in `PUBLISHING`: its canonical directory and its name.
fn busy_key(dest: &Path) -> PathBuf {
    match (dest.parent(), dest.file_name()) {
        (Some(d), Some(n)) => {
            let d = if d.as_os_str().is_empty() {
                Path::new(".")
            } else {
                d
            };
            fs::canonicalize(d)
                .map(|d| d.join(n))
                .unwrap_or_else(|_| dest.to_path_buf())
        }
        _ => dest.to_path_buf(),
    }
}

fn publishing() -> std::sync::MutexGuard<'static, HashSet<PathBuf>> {
    PUBLISHING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The `PUBLISHING` entry of one copy, removed on drop.
struct Busy(PathBuf);

impl Busy {
    /// `None` when a copy of this process already writes `dest`.
    fn enter(dest: &Path) -> Option<Busy> {
        let key = busy_key(dest);
        publishing().insert(key.clone()).then_some(Busy(key))
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        publishing().remove(&self.0);
    }
}

/// A copy of this process has reserved `dest` (it may not exist yet), or a file (a dangling
/// link included) is there: the existing-file rule applies.
fn taken(dest: &Path) -> bool {
    publishing().contains(&busy_key(dest)) || fs::symlink_metadata(dest).is_ok()
}

/// The existing-file rule for `<stem>.zip` in the destination: a file that a copy is still
/// writing (or has reserved) is not read; an unreadable one is kept and reported for removal.
fn open_existing(dest: &Path, dir: &Path, stem: &str) -> Result<zip::ZipArchive<File>, String> {
    let busy = || {
        format!(
            "another download is still writing {}; wait for it to finish, then start again",
            dest.display()
        )
    };
    if publishing().contains(&busy_key(dest)) {
        return Err(busy());
    }
    let f = File::open(dest)
        .map_err(|e| format!("cannot open {stem}.zip in {}: {e}", dir.display()))?;
    match f.try_lock_shared() {
        Ok(()) => {}
        Err(fs::TryLockError::WouldBlock) => return Err(busy()),
        // no lock on this platform or file system: the per-process guard only
        Err(fs::TryLockError::Error(_)) => {}
    }
    zip::ZipArchive::new(f).map_err(|_| {
        format!(
            "{stem}.zip in {} is not a readable zip archive; remove it, then start again",
            dir.display()
        )
    })
}

/// What the user asked for.
#[derive(Clone)]
pub struct DownloadRequest {
    pub url_base: String,
    pub date: NaiveDate,
    pub step_min: u32,
    /// Receives the zip and the csv; nothing in it is replaced or removed.
    pub dir: PathBuf,
    pub filter: Filter,
}

impl std::fmt::Debug for DownloadRequest {
    /// The URL without its query string: it can carry credentials.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DownloadRequest")
            .field("url_base", &strip_query(&self.url_base))
            .field("date", &self.date)
            .field("step_min", &self.step_min)
            .field("dir", &self.dir)
            .finish_non_exhaustive()
    }
}

/// Read at most `cap` bytes: `None` if the stream is longer.
pub fn read_capped(r: impl Read, cap: u64) -> io::Result<Option<Vec<u8>>> {
    let mut buf = Vec::new();
    r.take(cap + 1).read_to_end(&mut buf)?;
    Ok((buf.len() as u64 <= cap).then_some(buf))
}

enum Msg {
    Head(Option<u64>),
    Chunk(Vec<u8>),
    End,
    Err(String),
}

/// The transfer, on its own thread so that the job can poll the cancel flag while the socket
/// blocks. It stops when the receiver is gone.
fn fetch(url: &str, tx: &SyncSender<Msg>) {
    let shown = strip_query(url);
    let get = || -> Result<(), String> {
        let client = reqwest::blocking::Client::builder()
            .user_agent(as_net::user_agent())
            .connect_timeout(Duration::from_secs(15))
            // reqwest 0.12 blocking has no read timeout: the job ends a stall itself (`stall`);
            // this total limit only bounds a transfer thread whose job is gone
            .timeout(MAX_TRANSFER)
            .build()
            .map_err(|e| {
                format!(
                    "cannot start download: {}",
                    strip_query(&e.without_url().to_string())
                )
            })?;
        let mut resp = client.get(url).send().map_err(|e| {
            format!(
                "cannot reach {shown}: {}",
                strip_query(&e.without_url().to_string())
            )
        })?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {} from {shown}", resp.status().as_u16()));
        }
        if tx.send(Msg::Head(resp.content_length())).is_err() {
            return Ok(());
        }
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = resp.read(&mut buf).map_err(|e| {
                format!(
                    "download of {shown} failed: {}",
                    strip_query(&e.to_string())
                )
            })?;
            if n == 0 {
                return Ok(());
            }
            if tx.send(Msg::Chunk(buf[..n].to_vec())).is_err() {
                return Ok(());
            }
        }
    };
    let _ = tx.send(match get() {
        Ok(()) => Msg::End,
        Err(e) => Msg::Err(e),
    });
}

fn gb(b: u64) -> f64 {
    b as f64 / 1024.0 / 1024.0 / 1024.0
}

/// `HistoryDownloader_DownloadProgressChanged` (MapDlg.cs:8655-8670).
fn progress_text(got: u64, total: Option<u64>) -> String {
    match total.filter(|t| *t > 0) {
        Some(t) => format!(
            "Downloaded {:.2} GB of {:.2} GB  ({:.2}%).",
            gb(got),
            gb(t),
            got as f64 / t as f64 * 100.0
        ),
        None => format!("Downloaded {:.2} GB.", gb(got)),
    }
}

/// Stream the archive to `<stem>.zip.part` in the run directory and rename it to `<stem>.zip`
/// there on success. `Ok(false)` if cancelled. On an error or a cancel the `.part` file stays
/// for `Staging::finish`.
fn download(
    ctx: &JobCtx,
    url: &str,
    staging: &Staging,
    stem: &str,
    stall: Duration,
) -> Result<bool, String> {
    let part = format!("{stem}.zip.part");
    let file = staging.create_own(&part)?;
    let (tx, rx): (_, Receiver<Msg>) = sync_channel(16);
    let owned = url.to_string();
    std::thread::Builder::new()
        .name("history-download".into())
        .spawn(move || fetch(&owned, &tx))
        .map_err(|e| format!("cannot start download: {e}"))?;
    ctx.progress(format!("Downloading {}", strip_query(url)));
    let result = receive(ctx, &rx, file, &staging.dir.join(&part), stall);
    // the receiver is dropped on return: the transfer thread ends at its next chunk
    match result {
        Ok(true) => staging
            .rename_own(&part, &format!("{stem}.zip"))
            .map(|()| true),
        other => other,
    }
}

fn receive(
    ctx: &JobCtx,
    rx: &Receiver<Msg>,
    mut file: File,
    part: &Path,
    stall: Duration,
) -> Result<bool, String> {
    let (mut total, mut got) = (None, 0u64);
    let (mut last_data, mut last_report) = (Instant::now(), Instant::now());
    loop {
        if ctx.cancelled() {
            return Ok(false);
        }
        match rx.recv_timeout(POLL) {
            Ok(Msg::Head(t)) => total = t,
            Ok(Msg::Chunk(b)) => {
                file.write_all(&b)
                    .map_err(|e| format!("cannot write {}: {e}", part.display()))?;
                got += b.len() as u64;
                last_data = Instant::now();
                if last_report.elapsed() >= Duration::from_millis(250) {
                    ctx.progress(progress_text(got, total));
                    last_report = Instant::now();
                }
            }
            Ok(Msg::End) => break,
            Ok(Msg::Err(e)) => return Err(e),
            Err(RecvTimeoutError::Timeout) if last_data.elapsed() > stall => {
                return Err(format!(
                    "download stalled: no data for {} s",
                    stall.as_secs().max(1)
                ));
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Err("download ended unexpectedly".into()),
        }
    }
    file.flush().map_err(|e| e.to_string())?;
    drop(file);
    if total.is_some_and(|t| t != got) {
        return Err("download incomplete".into());
    }
    ctx.progress(progress_text(got, total));
    Ok(true)
}

/// `{time u};{call};{reg};{hex};{lat F8};{lon F8};{track};{alt};{speed};;;{type}` (MapDlg.cs:8817).
fn csv_row(p: &PlaneInfo) -> String {
    let clean = |s: &str| s.replace([';', '\r', '\n'], " ");
    format!(
        "{};{};{};{};{:.8};{:.8};{};{};{};;;{}",
        p.time.format("%Y-%m-%d %H:%M:%SZ"),
        clean(&p.call),
        clean(&p.reg),
        clean(&p.hex),
        p.lat,
        p.lon,
        p.track as i64,
        p.alt_ft as i64,
        p.speed_kts as i64,
        clean(&p.type_code)
    )
}

const CSV_HEADER: &str = "time;call;reg;hex;lat;lon;track;alt;speed;squawk;radar;type";

/// Run the job in the calling thread: download into a staging directory under the data
/// directory (unless the zip exists in `req.dir`), publish the zip, read the steps, write the
/// csv in the staging directory, import it and publish it. Errors become `JobEvent::Failed`; a cancelled job reports nothing more.
pub fn run(ctx: &JobCtx, data_dir: &Path, req: &DownloadRequest, disk: &dyn DiskSpace) {
    run_with_stall(ctx, data_dir, req, disk, STALL);
}

/// `run` with a custom stall limit (no data for that long ends the download).
pub fn run_with_stall(
    ctx: &JobCtx,
    data_dir: &Path,
    req: &DownloadRequest,
    disk: &dyn DiskSpace,
    stall: Duration,
) {
    if let Err(e) = run_inner(ctx, data_dir, req, disk, stall) {
        ctx.send(JobEvent::Failed(e));
    }
}

fn run_inner(
    ctx: &JobCtx,
    data_dir: &Path,
    req: &DownloadRequest,
    disk: &dyn DiskSpace,
    stall: Duration,
) -> Result<(), String> {
    std::fs::create_dir_all(&req.dir)
        .map_err(|e| format!("cannot create {}: {e}", req.dir.display()))?;
    let stem = req.date.format("%Y-%m-%d").to_string();
    let mut staging = stage(data_dir).map_err(|e| format!("cannot stage the download: {e}"))?;
    staging.claim(&stem);
    let outcome = run_staged(ctx, data_dir, req, disk, stall, &staging, &stem);
    let left = |r: String| format!("staging left in place: {r}");
    match (outcome, staging.finish()) {
        (Ok(Some(text)), Ok(())) => ctx.send(JobEvent::Done(text)),
        (Ok(Some(text)), Err(r)) => ctx.send(JobEvent::Done(format!("{text}; {}", left(r)))),
        (Ok(None), Ok(())) => {}
        (Ok(None), Err(r)) => return Err(format!("cancelled; {}", left(r))),
        (Err(e), Ok(())) => return Err(e),
        (Err(e), Err(r)) => return Err(format!("{e}; {}", left(r))),
    }
    Ok(())
}

/// The run inside its staging directory: the `Done` text, or `None` if cancelled.
fn run_staged(
    ctx: &JobCtx,
    data_dir: &Path,
    req: &DownloadRequest,
    disk: &dyn DiskSpace,
    stall: Duration,
    staging: &Staging,
    stem: &str,
) -> Result<Option<String>, String> {
    // Only the chosen folder needs the C# 50 GB (MapDlg.cs:8875-8878). The staging needs as
    // much as the archive and the CSV, which no one knows up front: a write that fails there
    // reports the staged file's path.
    let free = disk
        .available(&req.dir)
        .map_err(|e| unknown_space(&req.dir, &e))?;
    if free < MIN_FREE_BYTES {
        return Err(no_space(&req.dir));
    }
    let available = |d: &Path| disk.available(d);
    let io = || PublishIo {
        link: &link_file,
        write: &write_chunk,
        sync: &sync_file,
        available: &available,
    };
    let unpublished = |e: String| format!("{e}, nothing published");
    let name = format!("{stem}.zip");
    let dest_zip = req.dir.join(&name);
    // a reservation of a running copy and a dangling link count as a file: the rule below
    // reports them and keeps them
    let zip = if taken(&dest_zip) {
        open_existing(&dest_zip, &req.dir, stem)?
    } else {
        if !download(
            ctx,
            &archive_url(&req.url_base, req.date),
            staging,
            stem,
            stall,
        )? {
            return Ok(None);
        }
        let staged = staging.dir.join(&name);
        let fresh = File::open(&staged)
            .map_err(|e| format!("cannot open {name}: {e}"))
            .and_then(|f| {
                zip::ZipArchive::new(f)
                    .map_err(|e| format!("{name} is not a readable zip archive: {e}"))
            });
        match fresh {
            Err(e) => {
                // an unreadable fresh archive is dropped (`finish` reports a failed removal)
                let _ = staging.remove_own(&name);
                // a file of that name appeared during the transfer: the existing-file rule
                // decides, as it would for a valid fresh archive
                if !taken(&dest_zip) {
                    return Err(e);
                }
                open_existing(&dest_zip, &req.dir, stem)?
            }
            Ok(fresh) => {
                staging.check().map_err(unpublished)?;
                match publish_with(&staged, &dest_zip, ctx, io())? {
                    // a file of that name appeared during the transfer: it is used, untouched
                    Published::AlreadyThere => {
                        drop(fresh);
                        open_existing(&dest_zip, &req.dir, stem)?
                    }
                    Published::Linked | Published::Copied => fresh,
                }
            }
        }
    };
    let csv_name = format!("{stem}.csv");
    let csv_path = staging.dir.join(&csv_name);
    let mut csv = staging.create_own(&csv_name)?;
    let Some(stats) = write_csv(ctx, req, zip, &mut csv, &csv_path, data_dir)? else {
        return Ok(None);
    };
    if stats.present == 0 {
        return Err(format!(
            "none of the {} step files is in the archive",
            stats.present + stats.missing
        ));
    }
    ctx.progress(format!("Importing {}", csv_path.display()));
    // the run imports what it wrote itself, through its own handle
    let mut text = String::new();
    csv.seek(SeekFrom::Start(0))
        .and_then(|_| csv.read_to_string(&mut text))
        .map_err(|e| format!("cannot read {}: {e}", csv_path.display()))?;
    drop(csv);
    let rows = read_csv(&text)?.imported;
    let db = PositionDb::open(data_dir).map_err(|e| e.to_string())?;
    let mut stored = 0;
    for chunk in rows.chunks(CHUNK) {
        if ctx.cancelled() {
            return Ok(None);
        }
        stored += db.bulk_insert(chunk).map_err(|e| e.to_string())?;
    }
    ctx.progress(format!("{stored} positions stored"));
    let unusable = if stats.unusable > 0 {
        format!(", {} unusable", stats.unusable)
    } else {
        String::new()
    };
    let mut done = format!(
        "{} steps imported, {} missing{unusable}",
        stats.present, stats.missing
    );
    staging.check().map_err(unpublished)?;
    if publish_with(&csv_path, &req.dir.join(&csv_name), ctx, io())? == Published::AlreadyThere {
        done += &format!(
            "; {csv_name} in {} already existed and was kept",
            req.dir.display()
        );
    }
    Ok(Some(done))
}

struct StepStats {
    present: usize,
    missing: usize,
    /// Entries that are too large, unreadable or not JSON.
    unusable: usize,
}

/// Read every step entry and write the kept planes to `file` (the staged `csv_path`). `None`
/// if cancelled.
fn write_csv(
    ctx: &JobCtx,
    req: &DownloadRequest,
    mut zip: zip::ZipArchive<File>,
    file: &mut File,
    csv_path: &Path,
    data_dir: &Path,
) -> Result<Option<StepStats>, String> {
    ctx.progress("Reading the archive");
    let aircraft = AircraftDb::open(data_dir).map_err(|e| e.to_string())?;
    let types = |t: &str| aircraft.aircraft_type_find_by_icao(t).ok().flatten();
    let mut out = BufWriter::new(file);
    let io = |e: io::Error| format!("cannot write {}: {e}", csv_path.display());
    writeln!(out, "{CSV_HEADER}").map_err(io)?;
    let mut st = StepStats {
        present: 0,
        missing: 0,
        unusable: 0,
    };
    for entry in step_entry_names(req.date, req.step_min) {
        if ctx.cancelled() {
            return Ok(None);
        }
        ctx.progress(format!("Processing {entry}"));
        let Ok(zf) = zip.by_name(&entry) else {
            st.missing += 1;
            continue;
        };
        let json = match read_capped(zf, MAX_ENTRY_BYTES)
            .map(|b| b.and_then(|b| String::from_utf8(b).ok()))
        {
            Ok(Some(j)) => j,
            _ => {
                st.unusable += 1;
                continue;
            }
        };
        st.present += 1;
        for p in parse_aclist(&json, &types)
            .iter()
            .filter(|p| req.filter.keep(p))
        {
            writeln!(out, "{}", csv_row(p)).map_err(io)?;
        }
    }
    out.flush().map_err(io)?;
    Ok(Some(st))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::ServiceEvent;
    use std::sync::atomic::AtomicBool;
    use std::sync::mpsc::channel;
    use std::sync::Arc;

    const GB: u64 = 1024 * 1024 * 1024;
    const MIB: usize = 1024 * 1024;

    struct Plenty;

    impl DiskSpace for Plenty {
        fn available(&self, _dir: &Path) -> io::Result<u64> {
            Ok(60 * GB)
        }
    }

    fn ctx() -> (JobCtx, Receiver<ServiceEvent>, Arc<AtomicBool>) {
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        (JobCtx::new(7, cancel.clone(), tx), rx, cancel)
    }

    fn date() -> NaiveDate {
        NaiveDate::from_ymd_opt(2017, 7, 1).unwrap()
    }

    fn req(dir: &Path) -> DownloadRequest {
        DownloadRequest {
            // never contacted: the archive is in `dir`
            url_base: "http://127.0.0.1:1".into(),
            date: date(),
            step_min: 5,
            dir: dir.to_path_buf(),
            filter: Filter::from_settings(&Settings::default()),
        }
    }

    /// A valid archive with one step (2017-07-01 00:05:00Z) that the default filter keeps.
    fn archive() -> Vec<u8> {
        let mut w = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
        w.start_file(
            "2017-07-01-0005Z.json",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        w.write_all(
            br#"{"acList":[{"Icao":"3C6444","Call":"TE1ST","Lat":50.1,"Long":8.1,"Trak":90,"GAlt":30000,"Spd":400,"Type":"A320","PosTime":1498867500000}]}"#,
        )
        .unwrap();
        w.finish().unwrap().into_inner()
    }

    fn texts(rx: &Receiver<ServiceEvent>) -> Vec<JobEvent> {
        rx.try_iter()
            .filter_map(|e| match e {
                ServiceEvent::Job { event, .. } => Some(event),
                _ => None,
            })
            .collect()
    }

    fn other(_: &Path, _: &Path) -> io::Result<()> {
        Err(io::Error::other("cross-device link"))
    }

    fn plenty(_: &Path) -> io::Result<u64> {
        Ok(60 * GB)
    }

    fn std_write(f: &mut File, b: &[u8]) -> io::Result<()> {
        f.write_all(b)
    }

    fn std_sync(f: &File) -> io::Result<()> {
        f.sync_all()
    }

    fn stored(data: &Path) -> u64 {
        PositionDb::open(data).unwrap().count().unwrap()
    }

    #[test]
    fn cross_device_publish_copies_without_clobber() {
        let t = tempfile::tempdir().unwrap();
        let staged = t.path().join("staged.zip");
        fs::write(&staged, archive()).unwrap();
        let dest = t.path().join("dest.zip");
        let (c, _rx, _) = ctx();
        let io = || PublishIo {
            link: &other,
            write: &std_write,
            sync: &std_sync,
            available: &plenty,
        };
        assert_eq!(
            publish_with(&staged, &dest, &c, io()),
            Ok(Published::Copied)
        );
        assert_eq!(fs::read(&dest).unwrap(), archive());
        assert!(
            staged.exists(),
            "the staged copy goes with the run directory"
        );
        fs::write(&dest, b"other bytes").unwrap();
        assert_eq!(
            publish_with(&staged, &dest, &c, io()),
            Ok(Published::AlreadyThere)
        );
        assert_eq!(fs::read(&dest).unwrap(), b"other bytes");
    }

    struct Unreadable;

    impl DiskSpace for Unreadable {
        fn available(&self, _dir: &Path) -> io::Result<u64> {
            Err(io::Error::other("statvfs failed"))
        }
    }

    #[test]
    fn unreadable_free_space_names_the_folder() {
        let t = tempfile::tempdir().unwrap();
        let data = t.path().join("data");
        let dir = t.path().join("chosen");
        let (c, rx, _) = ctx();
        run(&c, &data, &req(&dir), &Unreadable);
        let failed: Vec<String> = texts(&rx)
            .into_iter()
            .filter_map(|e| match e {
                JobEvent::Failed(t) => Some(t),
                _ => None,
            })
            .collect();
        assert_eq!(failed.len(), 1, "{failed:?}");
        let e = &failed[0];
        assert!(e.contains("cannot read the free disk space"), "{e}");
        assert!(e.contains(&dir.display().to_string()), "{e}");

        let staged = t.path().join("staged.zip");
        fs::write(&staged, archive()).unwrap();
        let dest_dir = t.path().join("dest");
        fs::create_dir(&dest_dir).unwrap();
        let unreadable = |_: &Path| -> io::Result<u64> { Err(io::Error::other("statvfs failed")) };
        let e = publish_with(
            &staged,
            &dest_dir.join("dest.zip"),
            &c,
            PublishIo {
                link: &other,
                write: &std_write,
                sync: &std_sync,
                available: &unreadable,
            },
        )
        .unwrap_err();
        assert!(e.contains("cannot read the free disk space"), "{e}");
        assert!(e.contains(&dest_dir.display().to_string()), "{e}");
    }

    #[test]
    fn cancel_during_the_copy_stops_and_keeps_the_file() {
        let t = tempfile::tempdir().unwrap();
        let staged = t.path().join("staged.zip");
        fs::write(&staged, vec![7u8; 3 * MIB]).unwrap();
        let dest = t.path().join("dest.zip");
        let (c, _rx, cancel) = ctx();
        let chunks = Mutex::new(0usize);
        let write = |f: &mut File, b: &[u8]| {
            *chunks.lock().unwrap() += 1;
            f.write_all(b)?;
            cancel.store(true, Ordering::Relaxed);
            Ok(())
        };
        let e = publish_with(
            &staged,
            &dest,
            &c,
            PublishIo {
                link: &other,
                write: &write,
                sync: &std_sync,
                available: &plenty,
            },
        )
        .unwrap_err();
        assert!(e.contains(&dest.display().to_string()), "{e}");
        assert!(e.contains("did not complete: cancelled"), "{e}");
        assert_eq!(*chunks.lock().unwrap(), 1);
        assert_eq!(fs::metadata(&dest).unwrap().len(), MIB as u64);
    }

    #[test]
    fn failed_copy_is_checked_again_on_the_next_start() {
        let data = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let staged = data.path().join("staged.zip");
        fs::write(&staged, archive()).unwrap();
        let dest = out.path().join("2017-07-01.zip");
        let (c, _rx, _) = ctx();
        let write = |f: &mut File, b: &[u8]| {
            f.write_all(&b[..10])?;
            Err(io::Error::other("disk gone"))
        };
        let e = publish_with(
            &staged,
            &dest,
            &c,
            PublishIo {
                link: &other,
                write: &write,
                sync: &std_sync,
                available: &plenty,
            },
        )
        .unwrap_err();
        assert!(e.contains(&dest.display().to_string()), "{e}");
        assert!(e.contains("did not complete"), "{e}");
        assert!(!e.contains("remove it"), "{e}");
        assert_eq!(fs::metadata(&dest).unwrap().len(), 10);
        let (c, _rx, _) = ctx();
        let e = run_inner(&c, data.path(), &req(out.path()), &Plenty, STALL).unwrap_err();
        assert!(e.contains("not a readable zip archive; remove it"), "{e}");
        assert_eq!(fs::metadata(&dest).unwrap().len(), 10);
    }

    #[test]
    fn failed_sync_leaves_a_usable_archive() {
        let data = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let staged = data.path().join("staged.zip");
        fs::write(&staged, archive()).unwrap();
        let dest = out.path().join("2017-07-01.zip");
        let (c, _rx, _) = ctx();
        let sync = |_: &File| Err(io::Error::other("sync failed"));
        let e = publish_with(
            &staged,
            &dest,
            &c,
            PublishIo {
                link: &other,
                write: &std_write,
                sync: &sync,
                available: &plenty,
            },
        )
        .unwrap_err();
        assert!(e.contains("did not complete"), "{e}");
        assert!(!e.contains("remove it"), "{e}");
        assert_eq!(fs::read(&dest).unwrap(), archive());
        let (c, rx, _) = ctx();
        run_inner(&c, data.path(), &req(out.path()), &Plenty, STALL).unwrap();
        let ev = texts(&rx);
        assert!(
            ev.iter()
                .any(|e| matches!(e, JobEvent::Done(t) if t.starts_with("1 steps imported"))),
            "{ev:?}"
        );
        assert_eq!(stored(data.path()), 1);
    }

    #[test]
    fn reader_waits_for_a_running_copy() {
        let data = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let staged = data.path().join("staged.zip");
        fs::write(&staged, archive()).unwrap();
        let dest = out.path().join("2017-07-01.zip");
        let (running_tx, running) = channel::<()>();
        let (release, release_rx) = channel::<()>();
        let copier = {
            let (staged, dest) = (staged.clone(), dest.clone());
            std::thread::spawn(move || {
                let (c, _rx, _) = ctx();
                let write = |f: &mut File, b: &[u8]| {
                    let _ = running_tx.send(());
                    let _ = release_rx.recv_timeout(Duration::from_secs(20));
                    f.write_all(b)
                };
                publish_with(
                    &staged,
                    &dest,
                    &c,
                    PublishIo {
                        link: &other,
                        write: &write,
                        sync: &std_sync,
                        available: &plenty,
                    },
                )
            })
        };
        running
            .recv_timeout(Duration::from_secs(10))
            .expect("the copy is running");
        let (c, rx, _) = ctx();
        let e = run_inner(&c, data.path(), &req(out.path()), &Plenty, STALL).unwrap_err();
        assert!(e.contains("another download is still writing"), "{e}");
        assert!(
            !texts(&rx)
                .iter()
                .any(|e| matches!(e, JobEvent::Progress(t) if t == "Reading the archive")),
            "nothing is read"
        );
        assert!(dest.exists());
        release.send(()).unwrap();
        assert_eq!(copier.join().unwrap(), Ok(Published::Copied));
        let (c, _rx, _) = ctx();
        run_inner(&c, data.path(), &req(out.path()), &Plenty, STALL).unwrap();
        assert_eq!(stored(data.path()), 1);
        assert_eq!(fs::read(&dest).unwrap(), archive());
    }

    #[test]
    fn reserved_destination_is_busy_before_it_exists() {
        let data = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let dest = out.path().join("2017-07-01.zip");
        // a copy has reserved `dest` and has not created it yet
        let reserved = Busy::enter(&dest).expect("the reservation");
        assert!(fs::symlink_metadata(&dest).is_err());
        let (c, rx, _) = ctx();
        let e = run_inner(&c, data.path(), &req(out.path()), &Plenty, STALL).unwrap_err();
        assert!(e.contains("another download is still writing"), "{e}");
        assert!(e.contains(&dest.display().to_string()), "{e}");
        let ev = texts(&rx);
        assert!(
            !ev.iter()
                .any(|e| matches!(e, JobEvent::Progress(t) if t.starts_with("Downloading"))),
            "no transfer starts: {ev:?}"
        );
        assert!(fs::symlink_metadata(&dest).is_err());
        drop(reserved);
    }

    #[test]
    fn staging_removes_only_its_own_names() {
        let data = tempfile::tempdir().unwrap();
        let mut s = stage(data.path()).unwrap();
        s.claim("2017-07-01");
        let dir = s.dir.clone();
        assert!(dir.starts_with(data.path().join("Tmp").join("HistoryStaging")));
        for n in [
            "2017-07-01.zip.part",
            "2017-07-01.zip",
            "2017-07-01.csv",
            "x",
        ] {
            fs::write(dir.join(n), b"bytes").unwrap();
        }
        let e = s.finish().unwrap_err();
        assert!(e.contains(&dir.display().to_string()), "{e}");
        for n in ["2017-07-01.zip.part", "2017-07-01.zip", "2017-07-01.csv"] {
            assert!(!dir.join(n).exists(), "{n}");
        }
        assert_eq!(fs::read(dir.join("x")).unwrap(), b"bytes");
    }

    #[test]
    fn stage_never_reuses_a_run_directory() {
        let data = tempfile::tempdir().unwrap();
        let a = stage(data.path()).unwrap();
        let b = stage(data.path()).unwrap();
        assert_ne!(a.dir, b.dir);
        assert!(a.dir.is_dir() && b.dir.is_dir());
        a.finish().unwrap();
        b.finish().unwrap();
        let left = fs::read_dir(data.path().join("Tmp").join("HistoryStaging"))
            .unwrap()
            .count();
        assert_eq!(left, 0);
    }
}
