//! The application registry: the single place that creates, updates, deletes
//! and transitions applications. UI code never talks to SQL directly.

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

pub struct AppRegistry {
    connection: Connection,
    profiles_root: PathBuf,
}

impl AppRegistry {
    pub fn new(connection: Connection, profiles_root: PathBuf) -> Self {
        Self {
            connection,
            profiles_root,
        }
    }

    /// Creates the application and its engine profile in one transaction.
    /// The profile directory is not created: Phase 1 stores metadata only.
    pub fn create_app(
        &mut self,
        name: &str,
        url: &str,
        engine: BrowserEngine,
    ) -> Result<AppConfig> {
        let profile_id = Uuid::new_v4();
        let app = AppConfig::new(name, url, engine, profile_id)?;
        let profile = Profile {
            id: profile_id,
            engine,
            storage_path: self
                .profiles_root
                .join(profile_id.to_string())
                .to_string_lossy()
                .into_owned(),
            created_at: app.created_at.clone(),
        };

        let transaction = self.connection.transaction()?;
        ProfileRepository::new(&transaction).insert(&profile)?;
        AppRepository::new(&transaction).insert(&app)?;
        PreferencesRepository::new(&transaction).insert_defaults(app.id)?;
        transaction.commit()?;

        tracing::info!(app_id = %app.id, name = %app.name, "application created");
        Ok(app)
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

    /// Re-validates and normalises before writing.
    pub fn update_app(&mut self, app: AppConfig) -> Result<AppConfig> {
        let mut app = app.normalized()?;
        app.updated_at = timestamp_now();
        AppRepository::new(&self.connection).update(&app)?;
        tracing::info!(app_id = %app.id, "application updated");
        Ok(app)
    }

    /// Deletes the application. Preference rows and lifecycle history cascade;
    /// the engine profile row is intentionally kept.
    pub fn delete_app(&mut self, id: Uuid) -> Result<bool> {
        let deleted = AppRepository::new(&self.connection).delete(id)?;
        if deleted {
            tracing::info!(app_id = %id, "application deleted");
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
