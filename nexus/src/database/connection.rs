//! SQLite connection setup.
//!
//! Foreign keys are enabled per connection (SQLite defaults them off), WAL is
//! used for the on-disk database, and a busy timeout tolerates a second reader.

use std::fs;
use std::path::Path;
use std::time::Duration;

use rusqlite::Connection;

use crate::database::migrations;
use crate::error::Result;

const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

pub fn open(path: &Path) -> Result<Connection> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let connection = Connection::open(path)?;
    // Fail closed before the first statement that can change the file. WAL mode
    // is persistent once set, so switching it on a database from a newer build
    // would already modify that database. Reading `user_version` does not.
    migrations::verify_supported(&connection)?;
    configure(&connection, true)?;
    Ok(connection)
}

/// In-memory database for isolated tests.
pub fn open_in_memory() -> Result<Connection> {
    let connection = Connection::open_in_memory()?;
    configure(&connection, false)?;
    Ok(connection)
}

fn configure(connection: &Connection, persistent: bool) -> Result<()> {
    connection.execute_batch("PRAGMA foreign_keys = ON;")?;
    connection.busy_timeout(BUSY_TIMEOUT)?;

    if persistent {
        let mode: String =
            connection.query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))?;
        if !mode.eq_ignore_ascii_case("wal") {
            tracing::warn!(mode, "database is not running in WAL mode");
        }
    }

    Ok(())
}
