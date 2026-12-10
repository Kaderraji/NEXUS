//! The application registry: the single place that creates, updates, deletes
//! and transitions applications. UI code never talks to SQL directly.
//!
//! Profile lifecycle lives here too, because it must be transactional with the
//! application row:
//!
//! * creating an application creates its profile directory and `owner.json`
//!   before the rows are written, and rolls the directory back if the insert
//!   fails;
//! * changing an application's engine creates a **new** profile and leaves the
//!   old row and directory untouched;
//! * deleting an application never touches profile storage.

use std::path::PathBuf;

use rusqlite::Connection;
use uuid::Uuid;

use crate::core::events::LifecycleEvent;
use crate::core::lifecycle::AppState;
use crate::database::repositories::{
    AppRepository, LifecycleRepository, PreferencesRepository, ProfileRepository,
};
use crate::error::{NexusError, Result};
use crate::models::app::{timestamp_now, AppConfig, BrowserEngine};
use crate::models::profile::Profile;
use crate::profiles::{ProfileOwner, ProfileStore};

pub struct AppRegistry {
    connection: Connection,
    profiles: ProfileStore,
}

impl AppRegistry {
    pub fn new(connection: Connection, profiles_root: PathBuf) -> Self {
        Self {
            connection,
            profiles: ProfileStore::new(profiles_root),
        }
    }

    /// Creates the application, its engine profile and its preference row.
    ///
    /// The profile directory (0700) and `owner.json` (0600) are created first so
    /// a failure surfaces before any row exists; a failed insert removes the
    /// directory again, but only because this call created it and it holds
    /// nothing but the owner file.
    pub fn create_app(
        &mut self,
        name: &str,
        url: &str,
        engine: BrowserEngine,
    ) -> Result<AppConfig> {
        let profile_id = Uuid::new_v4();
        let app = AppConfig::new(name, url, engine, profile_id)?;
        let owner = ProfileOwner::new(app.id, profile_id, engine);
        let layout = self.profiles.create(&owner)?;

        if let Err(error) = self.insert_new(&app) {
            if let Err(cleanup) = self.profiles.discard_new(&layout) {
                tracing::warn!(%cleanup, "could not roll back a newly created profile directory");
            }
            return Err(error);
        }

        tracing::info!(app_id = %app.id, name = %app.name, "application created");
        Ok(app)
    }

    fn insert_new(&mut self, app: &AppConfig) -> Result<()> {
        let profile = self.profile_record(app.profile_id, app.engine, &app.created_at)?;
        let transaction = self.connection.transaction()?;
        ProfileRepository::new(&transaction).insert(&profile)?;
        AppRepository::new(&transaction).insert(app)?;
        PreferencesRepository::new(&transaction).insert_defaults(app.id)?;
        transaction.commit()?;
        Ok(())
    }

    /// Builds the profile row for an application with a derived storage path.
    fn profile_record(
        &self,
        profile_id: Uuid,
        engine: BrowserEngine,
        created_at: &str,
    ) -> Result<Profile> {
        let layout = self.profiles.layout(profile_id)?;
        Ok(Profile {
            id: profile_id,
            engine,
            storage_path: layout.root().to_string_lossy().into_owned(),
            created_at: created_at.to_string(),
        })
    }

    pub fn list_apps(&self) -> Result<Vec<AppConfig>> {
        AppRepository::new(&self.connection).list()
    }

    pub fn get_app(&self, id: Uuid) -> Result<Option<AppConfig>> {
        AppRepository::new(&self.connection).get(id)
    }

    pub fn require_app(&self, id: Uuid) -> Result<AppConfig> {
        self.get_app(id)?
            .ok_or_else(|| NexusError::NotFound(format!("application {id}")))
    }

    /// The profile record an application points at, if both rows exist.
    ///
    /// The runtime needs the row (storage path, engine preference), not just the
    /// UUID, because the path is re-validated against the profile UUID before
    /// anything is written.
    pub fn profile(&self, app_id: Uuid) -> Result<Option<Profile>> {
        let Some(app) = self.get_app(app_id)? else {
            return Ok(None);
        };
        ProfileRepository::new(&self.connection).get(app.profile_id)
    }

    /// Filesystem access for the engine adapter. Read-only by construction: the
    /// store's mutating methods are only reachable through the registry.
    pub fn profile_store(&self) -> &ProfileStore {
        &self.profiles
    }

    /// Re-validates and normalises before writing.
    ///
    /// Ownership is never reassigned by an ordinary update. An engine change is
    /// the one case that yields a different profile: the new engine cannot use
    /// the old engine's data, so a new profile row and directory are created and
    /// the previous profile is left in place, unreferenced.
    pub fn update_app(&mut self, app: AppConfig) -> Result<AppConfig> {
        let mut app = app.normalized()?;
        let existing = self.require_app(app.id)?;
        app.updated_at = timestamp_now();

        if existing.engine == app.engine {
            app.profile_id = existing.profile_id;
            AppRepository::new(&self.connection).update(&app)?;
            tracing::info!(app_id = %app.id, "application updated");
            return Ok(app);
        }

        let new_profile_id = Uuid::new_v4();
        let owner = ProfileOwner::new(app.id, new_profile_id, app.engine);
        let layout = self.profiles.create(&owner)?;
        app.profile_id = new_profile_id;
        let profile = self.profile_record(new_profile_id, app.engine, &app.updated_at)?;

        if let Err(error) = self.replace_profile(&app, &profile) {
            if let Err(cleanup) = self.profiles.discard_new(&layout) {
                tracing::warn!(%cleanup, "could not roll back a newly created profile directory");
            }
            return Err(error);
        }

        tracing::info!(
            app_id = %app.id,
            from = existing.engine.as_str(),
            to = app.engine.as_str(),
            old_profile = %existing.profile_id,
            new_profile = %new_profile_id,
            "engine changed; previous profile retained"
        );
        Ok(app)
    }

    fn replace_profile(&mut self, app: &AppConfig, profile: &Profile) -> Result<()> {
        let transaction = self.connection.transaction()?;
        ProfileRepository::new(&transaction).insert(profile)?;
        AppRepository::new(&transaction).update(app)?;
        transaction.commit()?;
        Ok(())
    }

    /// Deletes the application. Preference rows and lifecycle history cascade;
    /// the engine profile row and its directory are intentionally kept.
    pub fn delete_app(&mut self, id: Uuid) -> Result<bool> {
        let deleted = AppRepository::new(&self.connection).delete(id)?;
        if deleted {
            tracing::info!(app_id = %id, "application deleted; profile retained");
        }
        Ok(deleted)
    }

    /// Current state derived from the newest lifecycle event.
    pub fn state(&self, id: Uuid) -> Result<AppState> {
        Ok(LifecycleRepository::new(&self.connection)
            .latest_state(id)?
            .unwrap_or(AppState::Installed))
    }

    /// Validates and records a transition. An invalid transition writes nothing.
    pub fn transition(
        &mut self,
        id: Uuid,
        next: AppState,
        details: Option<&str>,
    ) -> Result<AppState> {
        self.require_app(id)?;
        let previous = self.state(id)?;
        previous.check_transition(next)?;

        let event = LifecycleEvent {
            id: None,
            app_id: id,
            previous_state: Some(previous),
            next_state: next,
            event_time: timestamp_now(),
            details: details.map(str::to_string),
        };

        let transaction = self.connection.transaction()?;
        LifecycleRepository::new(&transaction).insert(&event)?;
        AppRepository::new(&transaction).touch(id, &event.event_time)?;
        transaction.commit()?;

        tracing::info!(
            app_id = %id,
            from = previous.as_str(),
            to = next.as_str(),
            "lifecycle transition"
        );
        Ok(next)
    }

    pub fn history(&self, id: Uuid) -> Result<Vec<LifecycleEvent>> {
        LifecycleRepository::new(&self.connection).history(id)
    }
}
