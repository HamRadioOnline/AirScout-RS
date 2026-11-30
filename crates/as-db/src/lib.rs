//! Thin SQLite helpers shared by the AirScout-RS data crates.
#![forbid(unsafe_code)]

mod maintenance;

use rusqlite::{Connection, Transaction, TransactionBehavior};
use std::fmt;
use std::path::Path;
use std::time::{Duration, Instant};

pub use maintenance::{
    clear_table, row_count, select_non_blob, table_list, view_snapshot, ViewSnapshot,
};

pub use rusqlite;

/// Errors returned by versioned database open and migration helpers.
#[derive(Debug)]
pub enum DbError {
    /// The database's `PRAGMA user_version` is newer than this build supports.
    SchemaAhead { actual: i64, supported: i64 },
    /// Underlying SQLite error.
    Sqlite(rusqlite::Error),
}

impl fmt::Display for DbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SchemaAhead { actual, supported } => write!(
                f,
                "database schema version {actual} is newer than supported version {supported}"
            ),
            Self::Sqlite(err) => fmt::Display::fmt(err, f),
        }
    }
}

impl std::error::Error for DbError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::SchemaAhead { .. } => None,
            Self::Sqlite(err) => Some(err),
        }
    }
}

impl From<rusqlite::Error> for DbError {
    fn from(err: rusqlite::Error) -> Self {
        Self::Sqlite(err)
    }
}

/// Initialization options for versioned databases.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InitOptions {
    /// Set `PRAGMA auto_vacuum = FULL` when initializing a brand-new database (`page_count == 0`).
    /// Existing databases keep their current `auto_vacuum` mode.
    pub auto_vacuum_full: bool,
}

impl InitOptions {
    /// Enable `PRAGMA auto_vacuum = FULL` when initializing a fresh database.
    pub const fn with_auto_vacuum_full(mut self) -> Self {
        self.auto_vacuum_full = true;
        self
    }
}

/// Busy timeout for every file connection, and the retry budget for the WAL switch.
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

fn is_retryable(err: &rusqlite::Error) -> bool {
    matches!(
        err,
        rusqlite::Error::SqliteFailure(e, _)
            if matches!(
                e.code,
                rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked
            )
    )
}

/// Switch to WAL, retrying SQLITE_BUSY/SQLITE_LOCKED within one [`BUSY_TIMEOUT`] deadline.
/// The switch upgrades a read transaction to a write, and SQLite skips the busy handler on
/// that upgrade, so a concurrent opener holding RESERVED (e.g. its migration recheck) fails
/// it immediately.
fn enable_wal(conn: &Connection) -> rusqlite::Result<()> {
    enable_wal_within(conn, BUSY_TIMEOUT, |_| {})
}

/// Each attempt's busy timeout is clamped to the time left before `budget` expires, and the
/// connection's normal [`BUSY_TIMEOUT`] is restored afterwards. `on_busy` runs after every
/// retryable failure that will be retried (test hook).
fn enable_wal_within(
    conn: &Connection,
    budget: Duration,
    mut on_busy: impl FnMut(&rusqlite::Error),
) -> rusqlite::Result<()> {
    let deadline = Instant::now() + budget;
    let mut delay = Duration::from_millis(1);
    let result = loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if let Err(err) = conn.busy_timeout(remaining) {
            break Err(err);
        }
        match conn.pragma_update(None, "journal_mode", "WAL") {
            Err(err) if is_retryable(&err) => {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    break Err(err);
                }
                on_busy(&err);
                std::thread::sleep(delay.min(remaining));
                if Instant::now() >= deadline {
                    break Err(err);
                }
                delay = (delay * 2).min(Duration::from_millis(50));
            }
            result => break result,
        }
    };
    let restored = conn.busy_timeout(BUSY_TIMEOUT);
    result.and(restored)
}

fn open_file(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open(path)?;
    conn.busy_timeout(BUSY_TIMEOUT)?;
    Ok(conn)
}

/// Open (or create) a SQLite database file, creating parent directories.
pub fn open(path: &Path) -> rusqlite::Result<Connection> {
    if let Some(parent) = path.parent() {
        // Errors surface on open; ignore here to keep the rusqlite error type.
        let _ = std::fs::create_dir_all(parent);
    }
    let conn = open_file(path)?;
    enable_wal(&conn)?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    Ok(conn)
}

/// Open an in-memory database (tests, temporary caches).
pub fn open_in_memory() -> rusqlite::Result<Connection> {
    Connection::open_in_memory()
}

/// Read `PRAGMA user_version`.
pub fn user_version(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row("PRAGMA user_version", [], |r| r.get(0))
}

fn page_count(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row("PRAGMA page_count", [], |r| r.get(0))
}

fn init_schema(conn: &Connection, steps: &[&str], options: InitOptions) -> Result<(), DbError> {
    let supported = i64::try_from(steps.len()).unwrap_or(i64::MAX);
    // Inspect user_version on the raw connection before any app-changing pragmas.
    let initial = user_version(conn)?;
    if initial > supported {
        return Err(DbError::SchemaAhead {
            actual: initial,
            supported,
        });
    }
    // On a fresh database (page_count == 0), PRAGMA auto_vacuum = FULL must run before
    // BEGIN IMMEDIATE because BEGIN IMMEDIATE establishes page 1 with auto_vacuum = 0.
    // If another opener already wrote page 1 before this pragma executes, SQLite leaves
    // the existing file untouched and the locked recheck below rejects schema-ahead.
    if options.auto_vacuum_full && page_count(conn)? == 0 {
        conn.pragma_update(None, "auto_vacuum", "FULL")?;
    }
    // Always recheck under an immediate transaction, including when initial == supported,
    // so a concurrent upgrade behind a migration lock is observed before startup completes.
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    let current = user_version(&tx)?;
    if current > supported {
        return Err(DbError::SchemaAhead {
            actual: current,
            supported,
        });
    }
    let current = current.max(0) as usize;
    if current < steps.len() {
        for step in &steps[current..] {
            tx.execute_batch(step)?;
        }
        tx.pragma_update(None, "user_version", supported)?;
        tx.commit()?;
    } else {
        drop(tx);
    }
    Ok(())
}

/// Open (or create) a versioned SQLite database file, creating parent directories,
/// rejecting schemas ahead of `steps.len()` before any mutating pragmas, running pending
/// migrations under an immediate transaction, and applying WAL/synchronous defaults afterwards.
pub fn open_versioned(path: &Path, steps: &[&str]) -> Result<Connection, DbError> {
    open_versioned_with(path, steps, InitOptions::default())
}

/// Like [`open_versioned`], with explicit [`InitOptions`].
pub fn open_versioned_with(
    path: &Path,
    steps: &[&str],
    options: InitOptions,
) -> Result<Connection, DbError> {
    if let Some(parent) = path.parent() {
        // Errors surface on open; ignore here to keep the error contract consistent.
        let _ = std::fs::create_dir_all(parent);
    }
    let conn = open_file(path)?;
    init_schema(&conn, steps, options)?;
    enable_wal(&conn)?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    Ok(conn)
}

/// Open and initialize a versioned in-memory SQLite database.
pub fn open_in_memory_versioned(steps: &[&str]) -> Result<Connection, DbError> {
    open_in_memory_versioned_with(steps, InitOptions::default())
}

/// Like [`open_in_memory_versioned`], with explicit [`InitOptions`].
pub fn open_in_memory_versioned_with(
    steps: &[&str],
    options: InitOptions,
) -> Result<Connection, DbError> {
    let conn = Connection::open_in_memory()?;
    init_schema(&conn, steps, options)?;
    Ok(conn)
}

/// Apply schema steps in order. Step `i` (0-based) runs only if `user_version <= i`;
/// afterwards `user_version` equals `steps.len()`. Rejects any schema newer than
/// `steps.len()` with [`DbError::SchemaAhead`] before mutating the database.
pub fn migrate(conn: &Connection, steps: &[&str]) -> Result<(), DbError> {
    init_schema(conn, steps, InitOptions::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn journal_mode(conn: &Connection) -> String {
        conn.query_row("PRAGMA journal_mode", [], |r| r.get::<_, String>(0))
            .unwrap()
            .to_lowercase()
    }

    fn holder_with_reserved_lock(path: &Path) -> Connection {
        let holder = Connection::open(path).unwrap();
        holder
            .execute_batch("CREATE TABLE t (x INTEGER); BEGIN IMMEDIATE; INSERT INTO t VALUES (1);")
            .unwrap();
        holder
    }

    #[test]
    fn wal_switch_retries_after_an_observed_busy_attempt() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("observed.db3");
        let mut holder = Some(holder_with_reserved_lock(&path));
        let conn = open_file(&path).unwrap();
        enable_wal_within(&conn, BUSY_TIMEOUT, |err| {
            assert!(is_retryable(err));
            if let Some(holder) = holder.take() {
                holder.execute_batch("COMMIT").unwrap();
            }
        })
        .unwrap();
        assert!(holder.is_none(), "the first WAL attempt must have hit BUSY");
        assert_eq!(journal_mode(&conn), "wal");
    }

    #[test]
    fn wal_switch_gives_up_at_one_deadline_and_restores_the_busy_timeout() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("deadline.db3");
        let holder = holder_with_reserved_lock(&path);
        let conn = open_file(&path).unwrap();
        let start = Instant::now();
        let mut escalated = false;
        // Fast RESERVED failures until shortly before the deadline, then an EXCLUSIVE lock
        // that makes the last attempt wait in SQLite's busy handler.
        let err = enable_wal_within(&conn, BUSY_TIMEOUT, |_| {
            if !escalated && start.elapsed() >= BUSY_TIMEOUT - Duration::from_millis(500) {
                holder
                    .execute_batch("COMMIT; BEGIN EXCLUSIVE; INSERT INTO t VALUES (2);")
                    .unwrap();
                escalated = true;
            }
        })
        .unwrap_err();
        let elapsed = start.elapsed();
        assert!(is_retryable(&err), "{err}");
        assert!(escalated);
        // SQLite's busy handler sleeps in steps of up to 100 ms and hosted runners are slow,
        // so allow 2 s of slack: the old per-attempt timeout overran to about 10 s.
        assert!(
            elapsed < BUSY_TIMEOUT + Duration::from_secs(2),
            "WAL retry overran its deadline: {elapsed:?}"
        );
        let restored: i64 = conn
            .query_row("PRAGMA busy_timeout", [], |row| row.get(0))
            .unwrap();
        assert_eq!(restored, BUSY_TIMEOUT.as_millis() as i64);

        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            holder.execute_batch("COMMIT").unwrap();
        });
        conn.execute("INSERT INTO t VALUES (3)", []).unwrap();
        release.join().unwrap();
    }
}
