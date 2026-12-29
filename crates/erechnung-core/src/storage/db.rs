use rusqlite::{Connection, backup::Backup};
use std::path::Path;
use std::time::Duration;

use crate::error::{CoreError, CoreResult};
use crate::storage::migrations::migrations;
use crate::storage::paths::is_unc_path;

pub const DEFAULT_BUSY_TIMEOUT: Duration = Duration::from_secs(5);

/// Synchronous SQLite database handle shared by GUI and CLI.
///
/// Enforces ADR 0002 connection bootstrap on every opened connection:
/// - `busy_timeout(5s)`
/// - `PRAGMA journal_mode = WAL` (for file-backed databases)
/// - `PRAGMA foreign_keys = ON`
/// - `PRAGMA synchronous = FULL`
pub struct Database {
    pub(crate) conn: Connection,
}

impl Database {
    /// Open or create a file-backed SQLite database at `path`, run mandatory pragmas,
    /// and apply pending `PRAGMA user_version` migrations.
    pub fn open(path: &Path) -> CoreResult<Self> {
        if is_unc_path(path) {
            return Err(CoreError::UncDatabasePath {
                path: path.display().to_string(),
            });
        }
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }

        let mut conn = Connection::open(path)?;
        bootstrap_connection(&conn, true)?;
        migrations().to_latest(&mut conn)?;
        Ok(Self { conn })
    }

    /// Open an isolated in-memory SQLite database with migrations applied (for tests).
    pub fn open_in_memory() -> CoreResult<Self> {
        let mut conn = Connection::open_in_memory()?;
        bootstrap_connection(&conn, false)?;
        migrations().to_latest(&mut conn)?;
        Ok(Self { conn })
    }

    /// Read SQLite's `PRAGMA data_version` counter.
    /// Increments whenever *another* connection (e.g. CLI while GUI is open) commits a write.
    pub fn data_version(&self) -> CoreResult<i64> {
        let version: i64 = self
            .conn
            .query_row("PRAGMA data_version", [], |row| row.get(0))?;
        Ok(version)
    }

    /// Create a consistent, compacted, single-file live backup via SQLite `VACUUM INTO`.
    /// Safe to invoke while GUI or CLI holds open connections in WAL mode.
    pub fn vacuum_into(&self, dest: &Path) -> CoreResult<()> {
        if is_unc_path(dest) {
            return Err(CoreError::UncDatabasePath {
                path: dest.display().to_string(),
            });
        }
        if let Some(parent) = dest.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        if dest.exists() {
            std::fs::remove_file(dest)?;
        }
        let dest_str = dest.to_string_lossy();
        self.conn.execute("VACUUM INTO ?1", [dest_str.as_ref()])?;
        Ok(())
    }

    /// Create a live backup using SQLite's Online Backup API (`rusqlite` `backup` feature).
    pub fn backup_to(&self, dest: &Path) -> CoreResult<()> {
        if is_unc_path(dest) {
            return Err(CoreError::UncDatabasePath {
                path: dest.display().to_string(),
            });
        }
        if let Some(parent) = dest.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let mut dst_conn = Connection::open(dest)?;
        let backup = Backup::new(&self.conn, &mut dst_conn)?;
        backup.run_to_completion(100, Duration::from_millis(10), None)?;
        Ok(())
    }

    /// Expose the underlying `rusqlite::Connection` for read-only inspection in tests/diagnostics.
    pub fn connection(&self) -> &Connection {
        &self.conn
    }
}

fn bootstrap_connection(conn: &Connection, enable_wal: bool) -> CoreResult<()> {
    conn.busy_timeout(DEFAULT_BUSY_TIMEOUT)?;
    if enable_wal {
        conn.pragma_update(None, "journal_mode", "WAL")?;
    }
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.pragma_update(None, "synchronous", "FULL")?;
    Ok(())
}
