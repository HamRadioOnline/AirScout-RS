//! `airscout --clean`: port of `CleanupDlg.cs:42-104` and `MapDlg.cs:632-646`.
//!
//! The dialog runs before any database is opened. Nothing is deleted without the explicit
//! "Continue" action. Only the exact computed targets are removed: never `data_dir` itself, never
//! a glob. Foreign files in the data directory survive.
//!
//! Deviations (findings): the targets are computed before anything is deleted (the C# resets the
//! settings first and then reads the DB directories from the reset values, `:49-63`); the C# Log,
//! legacy Elevation and Plugin directories do not exist in the port; the settings are reset by
//! writing the defaults over the settings file, never by deleting it (owner Decision 7, option
//! 1), because the settings live in the OS config directory, which may lie outside the data
//! directory; every deleted target is a direct child of the data directory; a symbolic link is
//! refused, never followed.

use crate::calculator::stamp_file_in;
use crate::maintenance::{data_dir_unsafe, DbId};
use crate::services::sea_file;
use crate::tiles;
use as_elevation::ElevationModel;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};

/// `--clean`, `/CLEAN` or `-CLEAN` (case-insensitive) as the first argument after the program
/// name (`MapDlg.cs:632-640` checks `args[1]` only). `args` includes the program name.
pub fn clean_flag(args: &[String]) -> bool {
    args.get(1)
        .is_some_and(|a| matches!(a.to_uppercase().as_str(), "/CLEAN" | "-CLEAN" | "--CLEAN"))
}

/// What to erase (`CleanupDlg.Designer.cs:59-160`). The C# boxes start ticked, `cb_TmpFiles`
/// included (`:123-125`); the Rust-only tile cache starts unticked, because with the network off
/// by default the cache is the only map source (D-057).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CleanupChoice {
    pub settings: bool,
    pub aircraft_db: bool,
    pub scoutbase_db: bool,
    pub tmp: bool,
    pub tiles: bool,
}

impl Default for CleanupChoice {
    fn default() -> Self {
        Self {
            settings: true,
            aircraft_db: true,
            scoutbase_db: true,
            tmp: true,
            tiles: false,
        }
    }
}

/// A database file with its SQLite `-wal` and `-shm` companions.
fn db_files(out: &mut Vec<PathBuf>, data_dir: &Path, db: DbId) {
    let name = db.file_name();
    out.push(data_dir.join(&name));
    out.push(data_dir.join(format!("{name}-wal")));
    out.push(data_dir.join(format!("{name}-shm")));
}

/// What one clean-up does: reset the settings, then delete `targets`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CleanupPlan {
    /// "User Settings": write the defaults over the settings file (never a delete).
    pub reset_settings: bool,
    /// The exact paths to delete, each a direct child of the data directory.
    pub targets: Vec<PathBuf>,
}

/// The plan for `c`, computed without touching the file system.
pub fn plan(c: &CleanupChoice, data_dir: &Path) -> CleanupPlan {
    CleanupPlan {
        reset_settings: c.settings,
        targets: targets(c, data_dir),
    }
}

/// The exact paths to delete for `c`: direct children of `data_dir` only.
fn targets(c: &CleanupChoice, data_dir: &Path) -> Vec<PathBuf> {
    let mut v = Vec::new();
    if c.aircraft_db {
        for db in [DbId::Aircraft, DbId::Positions, DbId::Signals] {
            db_files(&mut v, data_dir, db);
        }
    }
    if c.scoutbase_db {
        for db in DbId::all() {
            if !matches!(db, DbId::Aircraft | DbId::Positions | DbId::Signals) {
                db_files(&mut v, data_dir, db);
            }
        }
        // per-model caches the port writes next to the databases (the C# deletes whole dirs)
        for m in ElevationModel::ALL {
            v.push(sea_file(data_dir, m));
            v.push(stamp_file_in(data_dir, m));
            // the square zips kept by "Keep downloaded elevation tiles" (`<data>/<MODEL>/`)
            v.push(data_dir.join(m.dir_name()));
        }
    }
    if c.tmp {
        v.push(data_dir.join("Tmp"));
        v.push(data_dir.join("tmp"));
    }
    if c.tiles {
        v.push(tiles::tiles_cache_dir(data_dir));
    }
    v
}

/// Why `t` may not be deleted, or `None`. `t` must be a direct child of a safe `data_dir`
/// (empty, relative, root and home are unsafe, also when `data_dir` only resolves to a root or
/// the home); `data_dir` itself never. There is no exemption.
pub fn refusal(t: &Path, data_dir: &Path) -> Option<String> {
    let in_data =
        !data_dir_unsafe(data_dir) && t.parent() == Some(data_dir) && t.file_name().is_some();
    (!in_data).then(|| format!("{}: refused, outside the data directory", t.display()))
}

/// "User Settings" (`CleanupDlg.cs:46-55`): write `Settings::default()` over `settings_path`
/// through `Settings::save`, the normal atomic save of every Options OK. That save writes a
/// fresh temp file next to the settings file and renames it over the file; on a failure it
/// removes only that temp file of its own. No user file is deleted. A directory or a symbolic
/// link is refused and nothing is written. The defaults have `first_run` set, so the next start
/// runs the wizard, as after the C# delete.
pub fn reset_settings(settings_path: &Path) -> Result<(), String> {
    let name = settings_path.display();
    match std::fs::symlink_metadata(settings_path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(format!("{name}: {e}")),
        Ok(m) if m.file_type().is_symlink() => {
            return Err(format!("{name}: is a symbolic link, not reset"))
        }
        Ok(m) if m.is_dir() => return Err(format!("{name}: is a directory, not reset")),
        _ => {}
    }
    as_settings::Settings::default()
        .save(settings_path)
        .map_err(|e| e.to_string())
}

/// Why `t` may not be deleted because it is the settings file or a directory holding it, or
/// `None`. The settings file is never deleted, wherever it lies. `t` is compared in its given
/// form and with its parent resolved (its last component is not followed: `remove_one` never
/// follows a link); the settings path in its given form, with its parent resolved and fully
/// resolved. Components compare case-insensitively (a case-insensitive file system; refusing
/// too much is safe); on Unix the device and inode of `t` are compared with every ancestor of
/// the settings file as well.
fn settings_refusal(t: &Path, settings_path: &Path) -> Option<String> {
    let t_forms = [Some(t.to_path_buf()), parent_resolved(t)];
    let s_forms = [
        Some(settings_path.to_path_buf()),
        parent_resolved(settings_path),
        std::fs::canonicalize(settings_path).ok(),
    ];
    let by_path = t_forms.iter().flatten().any(|t| {
        s_forms
            .iter()
            .flatten()
            .any(|s| starts_with_ignore_case(s, t))
    });
    (by_path || same_file_as_ancestor(t, settings_path))
        .then(|| format!("{}: refused, holds the settings file", t.display()))
}

/// `p` with its parent canonical and its last component kept as given.
fn parent_resolved(p: &Path) -> Option<PathBuf> {
    let parent = std::fs::canonicalize(p.parent()?).ok()?;
    Some(parent.join(p.file_name()?))
}

/// `path` starts with `base`, comparing components without regard to case.
fn starts_with_ignore_case(path: &Path, base: &Path) -> bool {
    let key = |c: std::path::Component| c.as_os_str().to_string_lossy().to_lowercase();
    let (mut p, mut b) = (path.components(), base.components());
    loop {
        match (b.next(), p.next()) {
            (None, _) => return true,
            (Some(_), None) => return false,
            (Some(x), Some(y)) if key(x) != key(y) => return false,
            _ => {}
        }
    }
}

/// On Unix: `t` (not followed) is the same file as the settings file or one of its ancestors.
#[cfg(unix)]
fn same_file_as_ancestor(t: &Path, settings_path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Ok(tm) = std::fs::symlink_metadata(t) else {
        return false;
    };
    settings_path
        .ancestors()
        .any(|a| std::fs::metadata(a).is_ok_and(|m| m.dev() == tm.dev() && m.ino() == tm.ino()))
}

#[cfg(not(unix))]
fn same_file_as_ancestor(_t: &Path, _settings_path: &Path) -> bool {
    false
}

/// Remove one target. Named directories (`Tmp`, `tiles`, the per-model zip directories) are
/// removed recursively. A symbolic link is refused, never followed.
fn remove_one(path: &Path) -> Result<(), String> {
    let name = path.display();
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("{name}: {e}")),
        Ok(m) if m.file_type().is_symlink() => {
            Err(format!("{name}: is a symbolic link, not deleted"))
        }
        Ok(m) if m.is_dir() => std::fs::remove_dir_all(path).map_err(|e| format!("{name}: {e}")),
        Ok(_) => std::fs::remove_file(path).map_err(|e| format!("{name}: {e}")),
    }
}

/// Run `plan`: reset the settings when asked, then delete the targets, and collect one error
/// text per failure. A missing target is not an error. Every target must pass `refusal` and
/// must be neither the settings file nor a directory holding it.
pub fn run(plan: &CleanupPlan, data_dir: &Path, settings_path: &Path) -> Result<(), Vec<String>> {
    let mut errors = Vec::new();
    if plan.reset_settings {
        if let Err(e) = reset_settings(settings_path) {
            errors.push(e);
        }
    }
    for t in &plan.targets {
        let refused = settings_refusal(t, settings_path).or_else(|| refusal(t, data_dir));
        if let Some(r) = refused {
            errors.push(r);
            continue;
        }
        if let Err(e) = remove_one(t) {
            errors.push(e);
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// How the dialog ended (`MapDlg.cs:637-646`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CleanupOutcome {
    /// Start the app: after a clean-up, or after Cancel (`DialogResult.Cancel`, nothing deleted).
    Proceed,
    /// The window was closed without a button (`DialogResult.Abort`): exit with -1.
    Abort,
}

/// What runs a [`CleanupPlan`]: [`run`], or a test runner (plan, data dir, settings path).
pub type CleanupRunner = fn(&CleanupPlan, &Path, &Path) -> Result<(), Vec<String>>;

/// Dialog state: pure, so it is testable without a display. The deletion runs on a worker
/// thread; `busy` is true from `apply` until `poll` has taken its result.
pub struct CleanupDlg {
    pub choice: CleanupChoice,
    /// Errors of the last run; non-empty means the button reads "Retry".
    pub errors: Vec<String>,
    pub outcome: Option<CleanupOutcome>,
    settings_path: PathBuf,
    data_dir: PathBuf,
    plan: CleanupPlan,
    runner: CleanupRunner,
    worker: Option<Receiver<Result<(), Vec<String>>>>,
}

impl CleanupDlg {
    pub fn new(settings_path: PathBuf, data_dir: PathBuf) -> Self {
        Self {
            choice: CleanupChoice::default(),
            errors: Vec::new(),
            outcome: None,
            settings_path,
            data_dir,
            plan: CleanupPlan::default(),
            runner: run,
            worker: None,
        }
    }

    /// Test hook: run the plan with `runner` instead of [`run`] (same arguments).
    #[doc(hidden)]
    pub fn set_runner(&mut self, runner: CleanupRunner) {
        self.runner = runner;
    }

    /// The data directory the dialog cleans.
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// A deletion is running: every button is ignored.
    pub fn busy(&self) -> bool {
        self.worker.is_some()
    }

    /// "Continue" / "Retry" (`btn_OK_Click`): compute the plan once, then run it on a worker
    /// thread. After errors the next call retries the same plan, the settings reset included,
    /// also when a box was toggled after the failure.
    pub fn apply(&mut self) {
        if self.outcome.is_some() || self.busy() {
            return;
        }
        if self.errors.is_empty() {
            self.plan = plan(&self.choice, &self.data_dir);
        }
        let (tx, rx) = channel();
        let (p, d, s, runner) = (
            self.plan.clone(),
            self.data_dir.clone(),
            self.settings_path.clone(),
            self.runner,
        );
        std::thread::spawn(move || {
            let _ = tx.send(runner(&p, &d, &s));
        });
        self.worker = Some(rx);
    }

    /// Take the result of the worker, if it is done. Call every frame.
    pub fn poll(&mut self) {
        let Some(rx) = &self.worker else { return };
        let res = match rx.try_recv() {
            Ok(r) => r,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(_) => Err(vec!["the cleanup thread ended unexpectedly".to_string()]),
        };
        self.worker = None;
        match res {
            Ok(()) => {
                self.errors.clear();
                self.outcome = Some(CleanupOutcome::Proceed);
            }
            Err(e) => self.errors = e,
        }
    }

    /// Start the app although some deletions failed.
    pub fn proceed_anyway(&mut self) {
        if self.outcome.is_none() && !self.busy() && !self.errors.is_empty() {
            self.outcome = Some(CleanupOutcome::Proceed);
        }
    }

    /// "Cancel" (`btn_Cancel_Click`): start the app, nothing is deleted.
    pub fn cancel(&mut self) {
        if self.outcome.is_none() && !self.busy() {
            self.outcome = Some(CleanupOutcome::Proceed);
        }
    }

    /// The window was closed (`FormClosing` without a button): abort. Ignored while busy.
    pub fn close(&mut self) {
        if self.outcome.is_none() && !self.busy() {
            self.outcome = Some(CleanupOutcome::Abort);
        }
    }
}
