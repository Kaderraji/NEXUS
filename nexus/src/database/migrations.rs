//! Schema migrations tracked with `PRAGMA user_version`.
//!
//! Each migration runs inside a transaction that also bumps the version, so a
//! failure leaves the database at the previous version instead of half-migrated.

use rusqlite::Connection;

use crate::error::Result;

/// Ordered migrations. Never edit a published entry; append a new one.
const MIGRATIONS: &[(i64, &str)] = &[(1, include_str!("../../data/migrations/001_initial.sql"))];

/// Applies pending migrations and returns the resulting schema version.
pub fn run(connection: &mut Connection) -> Result<i64> {
    let mut version: i64 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;

    for (target, sql) in MIGRATIONS {
        if *target <= version {
            continue;
        }
        let transaction = connection.transaction()?;
        transaction.execute_batch(sql)?;
        transaction.pragma_update(None, "user_version", *target)?;
        transaction.commit()?;
        tracing::info!(version = *target, "applied migration");
        version = *target;
    }

    Ok(version)
}
