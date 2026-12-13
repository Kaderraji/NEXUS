//! SQL access. One repository per table group; all statements are prepared.
//!
//! These types borrow a connection so they can also run inside a transaction
//! (`Transaction` dereferences to `Connection`).

use rusqlite::types::Type;
use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::core::events::LifecycleEvent;
use crate::error::{NexusError, Result};
use crate::models::app::{AppConfig, BrowserEngine, ValidationError};
use crate::models::profile::Profile;
use crate::models::settings::AppPreferences;
use uuid::Uuid;

pub struct AppRepository<'a> {
    connection: &'a Connection,
}

impl<'a> AppRepository<'a> {
    pub fn new(connection: &'a Connection) -> Self {
        Self { connection }
    }

    pub fn insert(&self, app: &AppConfig) -> Result<()> {
        self.connection
            .execute(
                "INSERT INTO applications
                 (id, name, url, engine, profile_id, background_enabled, keep_alive, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    app.id.to_string(),
                    app.name,
                    app.url,
                    app.engine.as_str(),
                    app.profile_id.to_string(),
                    app.background_enabled as i64,
                    app.keep_alive as i64,
                    app.created_at,
                    app.updated_at,
                ],
            )
            .map_err(map_constraint("application id already exists"))?;
        Ok(())
    }

    pub fn get(&self, id: Uuid) -> Result<Option<AppConfig>> {
        let app = self
            .connection
            .query_row(
                "SELECT id, name, url, engine, profile_id, background_enabled, keep_alive,
                        created_at, updated_at
                 FROM applications WHERE id = ?1",
                params![id.to_string()],
                map_app,
            )
            .optional()?;
        Ok(app)
    }

    pub fn list(&self) -> Result<Vec<AppConfig>> {
        let mut statement = self.connection.prepare(
            "SELECT id, name, url, engine, profile_id, background_enabled, keep_alive,
                    created_at, updated_at
             FROM applications ORDER BY name COLLATE NOCASE, id",
        )?;
        let apps = statement
            .query_map([], map_app)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(apps)
    }

    pub fn update(&self, app: &AppConfig) -> Result<()> {
        let changed = self.connection.execute(
            "UPDATE applications
             SET name = ?2, url = ?3, engine = ?4, profile_id = ?5,
                 background_enabled = ?6, keep_alive = ?7, updated_at = ?8
             WHERE id = ?1",
            params![
                app.id.to_string(),
                app.name,
                app.url,
                app.engine.as_str(),
                app.profile_id.to_string(),
                app.background_enabled as i64,
                app.keep_alive as i64,
                app.updated_at,
            ],
        )?;
        if changed == 0 {
            return Err(NexusError::NotFound(format!("application {}", app.id)));
        }
        Ok(())
    }

    /// Returns `true` when a row was removed.
    pub fn delete(&self, id: Uuid) -> Result<bool> {
        let changed = self.connection.execute(
            "DELETE FROM applications WHERE id = ?1",
            params![id.to_string()],
        )?;
        Ok(changed > 0)
    }

    pub fn touch(&self, id: Uuid, updated_at: &str) -> Result<()> {
        self.connection.execute(
            "UPDATE applications SET updated_at = ?2 WHERE id = ?1",
            params![id.to_string(), updated_at],
        )?;
        Ok(())
    }

    /// Fails unless exactly `expected` application rows carry `id`.
    ///
    /// `touch` ignores its affected-row count, so an `UPDATE` against a deleted
    /// row succeeds with zero rows. Inside the writer's `BEGIN IMMEDIATE`
    /// transaction this is a belt-and-braces check, but it is what makes the
    /// `NotFound` guarantee explicit rather than incidental.
    pub fn require_rowcount(&self, id: Uuid, expected: usize) -> Result<()> {
        let found: i64 = self.connection.query_row(
            "SELECT COUNT(*) FROM applications WHERE id = ?1",
            params![id.to_string()],
            |row| row.get(0),
        )?;
        if found != expected as i64 {
            return Err(NexusError::NotFound(format!("application {id}")));
        }
        Ok(())
    }
}

pub struct ProfileRepository<'a> {
    connection: &'a Connection,
}

impl<'a> ProfileRepository<'a> {
    pub fn new(connection: &'a Connection) -> Self {
        Self { connection }
    }

    pub fn insert(&self, profile: &Profile) -> Result<()> {
        self.connection
            .execute(
                "INSERT INTO profiles (id, engine, storage_path, created_at)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    profile.id.to_string(),
                    profile.engine.as_str(),
                    profile.storage_path,
                    profile.created_at,
                ],
            )
            .map_err(map_constraint("profile id already exists"))?;
        Ok(())
    }

    pub fn get(&self, id: Uuid) -> Result<Option<Profile>> {
        let profile = self
            .connection
            .query_row(
                "SELECT id, engine, storage_path, created_at FROM profiles WHERE id = ?1",
                params![id.to_string()],
                |row| {
                    Ok(Profile {
                        id: uuid_from(row, 0)?,
                        engine: engine_from(row, 1)?,
                        storage_path: row.get(2)?,
                        created_at: row.get(3)?,
                    })
                },
            )
            .optional()?;
        Ok(profile)
    }
}

pub struct PreferencesRepository<'a> {
    connection: &'a Connection,
}

impl<'a> PreferencesRepository<'a> {
    pub fn new(connection: &'a Connection) -> Self {
        Self { connection }
    }

    /// Inserts default preferences. Fails if the application does not exist,
    /// which is how foreign-key enforcement is exercised in tests.
    pub fn insert_defaults(&self, app_id: Uuid) -> Result<()> {
        let preferences = AppPreferences::defaults_for(app_id);
        self.connection.execute(
            "INSERT INTO app_preferences (app_id, restore_on_startup, notifications_enabled)
             VALUES (?1, ?2, ?3)",
            params![
                preferences.app_id.to_string(),
                preferences.restore_on_startup as i64,
                preferences.notifications_enabled as i64,
            ],
        )?;
        Ok(())
    }

    pub fn get(&self, app_id: Uuid) -> Result<Option<AppPreferences>> {
        let preferences = self
            .connection
            .query_row(
                "SELECT app_id, restore_on_startup, notifications_enabled
                 FROM app_preferences WHERE app_id = ?1",
                params![app_id.to_string()],
                |row| {
                    Ok(AppPreferences {
                        app_id: uuid_from(row, 0)?,
                        restore_on_startup: row.get::<_, i64>(1)? != 0,
                        notifications_enabled: row.get::<_, i64>(2)? != 0,
                    })
                },
            )
            .optional()?;
        Ok(preferences)
    }
}

pub struct LifecycleRepository<'a> {
    connection: &'a Connection,
}

impl<'a> LifecycleRepository<'a> {
    pub fn new(connection: &'a Connection) -> Self {
        Self { connection }
    }

    pub fn insert(&self, event: &LifecycleEvent) -> Result<i64> {
        self.connection.execute(
            "INSERT INTO lifecycle_events (app_id, previous_state, next_state, event_time, details)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                event.app_id.to_string(),
                event.previous_state.map(|state| state.as_str()),
                event.next_state.as_str(),
                event.event_time,
                event.details,
            ],
        )?;
        Ok(self.connection.last_insert_rowid())
    }

    /// Oldest first, so callers can read it as a timeline.
    pub fn history(&self, app_id: Uuid) -> Result<Vec<LifecycleEvent>> {
        let mut statement = self.connection.prepare(
            "SELECT id, app_id, previous_state, next_state, event_time, details
             FROM lifecycle_events WHERE app_id = ?1 ORDER BY id ASC",
        )?;
        let events = statement
            .query_map(params![app_id.to_string()], |row| {
                let previous: Option<String> = row.get(2)?;
                let next: String = row.get(3)?;
                Ok((
                    row.get::<_, i64>(0)?,
                    uuid_from(row, 1)?,
                    previous,
                    next,
                    row.get::<_, String>(4)?,
                    row.get::<_, Option<String>>(5)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        events
            .into_iter()
            .map(|(id, app_id, previous, next, event_time, details)| {
                Ok(LifecycleEvent {
                    id: Some(id),
                    app_id,
                    previous_state: previous
                        .as_deref()
                        .map(crate::core::lifecycle::AppState::parse)
                        .transpose()?,
                    next_state: crate::core::lifecycle::AppState::parse(&next)?,
                    event_time,
                    details,
                })
            })
            .collect()
    }

    pub fn latest_state(&self, app_id: Uuid) -> Result<Option<crate::core::lifecycle::AppState>> {
        let state: Option<String> = self
            .connection
            .query_row(
                "SELECT next_state FROM lifecycle_events
                 WHERE app_id = ?1 ORDER BY id DESC LIMIT 1",
                params![app_id.to_string()],
                |row| row.get(0),
            )
            .optional()?;
        state
            .as_deref()
            .map(crate::core::lifecycle::AppState::parse)
            .transpose()
    }
}

fn map_app(row: &Row<'_>) -> rusqlite::Result<AppConfig> {
    Ok(AppConfig {
        id: uuid_from(row, 0)?,
        name: row.get(1)?,
        url: row.get(2)?,
        engine: engine_from(row, 3)?,
        profile_id: uuid_from(row, 4)?,
        background_enabled: row.get::<_, i64>(5)? != 0,
        keep_alive: row.get::<_, i64>(6)? != 0,
        created_at: row.get(7)?,
        updated_at: row.get(8)?,
    })
}

fn uuid_from(row: &Row<'_>, index: usize) -> rusqlite::Result<Uuid> {
    let raw: String = row.get(index)?;
    Uuid::parse_str(&raw).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(index, Type::Text, Box::new(error))
    })
}

fn engine_from(row: &Row<'_>, index: usize) -> rusqlite::Result<BrowserEngine> {
    let raw: String = row.get(index)?;
    BrowserEngine::parse(&raw).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(index, Type::Text, Box::new(error))
    })
}

/// Turns a unique-constraint violation into a domain error instead of leaking
/// raw SQLite codes to the UI.
fn map_constraint(message: &'static str) -> impl FnOnce(rusqlite::Error) -> NexusError {
    move |error| match &error {
        rusqlite::Error::SqliteFailure(code, _)
            if code.code == rusqlite::ErrorCode::ConstraintViolation =>
        {
            NexusError::Data(message.to_string())
        }
        _ => NexusError::Database(error),
    }
}

/// Used by [`ValidationError`] conversions in tests and by callers that need a
/// typed validation failure from a database read.
pub fn validation_error(error: ValidationError) -> NexusError {
    NexusError::Validation(error)
}
