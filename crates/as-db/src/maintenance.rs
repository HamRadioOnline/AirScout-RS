//! Table helpers of the database maintenance dialog (`ScoutBaseDatabase.cs:124-163`).
//!
//! A table name is never put into SQL unless it equals an entry of [`table_list`]; it is then
//! quoted as an identifier. Everything else is rejected.

use rusqlite::types::ValueRef;
use rusqlite::{Connection, Error, Result};

/// The tables of the database, without `sqlite_*` (`GetTableList`), ordered by name.
pub fn table_list(conn: &Connection) -> Result<Vec<String>> {
    let mut st = conn.prepare(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\' ORDER BY name",
    )?;
    let rows = st.query_map([], |r| r.get::<_, String>(0))?;
    rows.collect()
}

/// `table` as a quoted identifier, if it is a table of the database.
fn checked(conn: &Connection, table: &str) -> Result<String> {
    if table_list(conn)?.iter().any(|t| t == table) {
        Ok(format!("\"{}\"", table.replace('"', "\"\"")))
    } else {
        Err(Error::InvalidParameterName(format!(
            "unknown table: {table:?}"
        )))
    }
}

/// `TableRowCount`.
pub fn row_count(conn: &Connection, table: &str) -> Result<u64> {
    let t = checked(conn, table)?;
    let n: i64 = conn.query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0))?;
    Ok(n.max(0) as u64)
}

/// `ClearTable`: delete all rows in one transaction; returns how many.
pub fn clear_table(conn: &Connection, table: &str) -> Result<usize> {
    let t = checked(conn, table)?;
    let tx = conn.unchecked_transaction()?;
    let n = tx.execute(&format!("DELETE FROM {t}"), [])?;
    tx.commit()?;
    Ok(n)
}

/// The first `limit` rows of the columns whose declared type is not BLOB, as text (read only).
pub fn select_non_blob(
    conn: &Connection,
    table: &str,
    limit: usize,
) -> Result<(Vec<String>, Vec<Vec<String>>)> {
    let t = checked(conn, table)?;
    let cols: Vec<String> = {
        let mut st = conn.prepare("SELECT name, type FROM pragma_table_info(?1) ORDER BY cid")?;
        let rows = st.query_map([table], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        let mut v = Vec::new();
        for r in rows {
            let (name, ty) = r?;
            if !ty.eq_ignore_ascii_case("BLOB") {
                v.push(name);
            }
        }
        v
    };
    if cols.is_empty() {
        return Ok((cols, Vec::new()));
    }
    let list = cols
        .iter()
        .map(|c| format!("\"{}\"", c.replace('"', "\"\"")))
        .collect::<Vec<_>>()
        .join(", ");
    let mut st = conn.prepare(&format!("SELECT {list} FROM {t} LIMIT ?1"))?;
    let n = cols.len();
    let rows = st.query_map([limit as i64], |r| {
        (0..n)
            .map(|i| {
                Ok(match r.get_ref(i)? {
                    ValueRef::Null => String::new(),
                    ValueRef::Integer(v) => v.to_string(),
                    ValueRef::Real(v) => v.to_string(),
                    ValueRef::Text(b) => String::from_utf8_lossy(b).into_owned(),
                    ValueRef::Blob(_) => "[blob]".into(),
                })
            })
            .collect::<Result<Vec<_>>>()
    })?;
    Ok((cols, rows.collect::<Result<_>>()?))
}

/// The view of a table: the capped rows of [`select_non_blob`] and the row count of the whole
/// table ([`row_count`]), read from one snapshot.
#[derive(Clone, PartialEq, Eq)]
pub struct ViewSnapshot {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    /// The rows of the whole table; more than `rows.len()` when the view is capped.
    pub total: u64,
}

/// The column names and the counts only: a cell may hold a call sign or a position.
impl std::fmt::Debug for ViewSnapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ViewSnapshot")
            .field("columns", &self.columns)
            .field("rows", &self.rows.len())
            .field("total", &self.total)
            .finish()
    }
}

/// The first `limit` rows of `table` without its BLOB columns and the row count of the table,
/// read from one snapshot: both reads run in one deferred read transaction, so a writer that
/// commits in between changes neither.
pub fn view_snapshot(conn: &Connection, table: &str, limit: usize) -> Result<ViewSnapshot> {
    view_snapshot_with(conn, table, limit, || {})
}

/// [`view_snapshot`], running `between` after the count and before the rows are read.
fn view_snapshot_with(
    conn: &Connection,
    table: &str,
    limit: usize,
    between: impl FnOnce(),
) -> Result<ViewSnapshot> {
    let tx = conn.unchecked_transaction()?;
    let total = row_count(&tx, table)?;
    between();
    let (columns, rows) = select_non_blob(&tx, table, limit)?;
    tx.commit()?;
    Ok(ViewSnapshot {
        columns,
        rows,
        total,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A WAL database with table `T` of three rows, its file and a second connection.
    fn wal_db() -> (tempfile::TempDir, Connection, Connection) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("view.db3");
        let conn = Connection::open(&path).unwrap();
        conn.pragma_update(None, "journal_mode", "WAL").unwrap();
        conn.execute_batch(
            "CREATE TABLE T (Call TEXT, Loc TEXT, Data BLOB);
             INSERT INTO T VALUES ('TE1ST', 'JO50AA', x'00'), ('TE2ST', 'JO60AA', x'01'),
                                  ('TE3ST', 'JO50AA', NULL);",
        )
        .unwrap();
        let other = Connection::open(&path).unwrap();
        (dir, conn, other)
    }

    /// A row committed by another connection between the count and the rows is in neither.
    #[test]
    fn view_snapshot_is_one_read() {
        let (_dir, conn, other) = wal_db();
        let v = view_snapshot_with(&conn, "T", 10, || {
            other
                .execute("INSERT INTO T VALUES ('TE4ST', 'JO60AA', NULL)", [])
                .unwrap();
        })
        .unwrap();
        assert_eq!(v.columns, ["Call", "Loc"]);
        assert_eq!(v.total, 3);
        assert_eq!(v.rows.len(), 3);
        // The insert is committed: the next view sees it.
        let v = view_snapshot(&conn, "T", 10).unwrap();
        assert_eq!((v.total, v.rows.len()), (4, 4));
    }

    /// The total counts the whole table; the rows stop at the limit.
    #[test]
    fn view_snapshot_total_passes_the_limit() {
        let (_dir, conn, _other) = wal_db();
        let v = view_snapshot(&conn, "T", 2).unwrap();
        assert_eq!((v.total, v.rows.len()), (3, 2));
        assert!(view_snapshot(&conn, "nope", 2).is_err());
    }

    /// `Debug` shows the columns and the counts, never a cell (call signs, locators).
    #[test]
    fn view_snapshot_debug_hides_the_rows() {
        let (_dir, conn, _other) = wal_db();
        let v = view_snapshot(&conn, "T", 10).unwrap();
        let shown = format!("{v:?} {v:#?}");
        for cell in ["TE1ST", "TE2ST", "JO50AA", "JO60AA"] {
            assert!(!shown.contains(cell), "{cell} in {shown}");
        }
        assert!(shown.contains("Call") && shown.contains('3'), "{shown}");
    }
}
