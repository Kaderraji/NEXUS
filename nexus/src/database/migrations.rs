//! Schema migrations tracked with `PRAGMA user_version`.
//!
//! Each migration runs inside a transaction that also bumps the version, so a
//! failure leaves the database at the previous version instead of half-migrated.
//!
//! ## Why foreign keys are toggled around a migration
//!
//! SQLite cannot add a constraint to an existing table, so migrations that
//! change one rebuild it (`DROP TABLE` + `CREATE TABLE` + rename). With foreign
//! keys enabled, `DROP TABLE applications` performs an implicit `DELETE` and
//! the `ON DELETE CASCADE` clauses on `app_preferences` and `lifecycle_events`
//! would delete rows the migration must preserve.
//!
//! `PRAGMA foreign_keys` is a no-op inside a transaction, so it is switched off
//! *before* the transaction and back on afterwards. To keep the guarantee that
//! a migration cannot commit a broken schema, `PRAGMA foreign_key_check` is
//! evaluated inside the transaction before commit: any violation rolls the
//! whole migration back.

use rusqlite::Connection;

use crate::error::{NexusError, Result};

struct Migration {
    version: i64,
    sql: &'static str,
}

/// Ordered migrations. Never edit a published entry; append a new one.
const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        sql: include_str!("../../data/migrations/001_initial.sql"),
    },
    Migration {
        version: 2,
        sql: include_str!("../../data/migrations/002_profile_integrity.sql"),
    },
    Migration {
        version: 3,
        sql: include_str!("../../data/migrations/003_profile_uniqueness.sql"),
    },
];

/// Applies pending migrations and returns the resulting schema version.
pub fn run(connection: &mut Connection) -> Result<i64> {
    let mut version: i64 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;

    for migration in MIGRATIONS {
        if migration.version <= version {
            continue;
        }

        // Outside the transaction on purpose: the pragma is ignored otherwise.
        connection.execute_batch("PRAGMA foreign_keys = OFF;")?;
        let applied = apply(connection, migration);
        // Restore enforcement even when the migration failed, so the connection
        // is never handed back with foreign keys disabled.
        let restored = connection.execute_batch("PRAGMA foreign_keys = ON;");
        applied?;
        restored?;

        tracing::info!(version = migration.version, "applied migration");
        version = migration.version;
    }

    Ok(version)
}

fn apply(connection: &mut Connection, migration: &Migration) -> Result<()> {
    let transaction = connection.transaction()?;
    transaction.execute_batch(migration.sql).map_err(|error| {
        NexusError::Data(format!("migration {} failed: {error}", migration.version))
    })?;

    // With enforcement disabled for the rebuild, this is the only thing that
    // proves the new schema is consistent. It runs before commit, so a
    // violation discards the whole migration.
    let violations: i64 =
        transaction.query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |row| {
            row.get(0)
        })?;
    if violations > 0 {
        return Err(NexusError::Data(format!(
            "migration {} would leave {violations} foreign-key violation(s); rolled back",
            migration.version
        )));
    }

    transaction.pragma_update(None, "user_version", migration.version)?;
    transaction.commit()?;
    Ok(())
}
