//! Schema, migration, constraint and repository behaviour.

use nexus::core::events::LifecycleEvent;
use nexus::core::lifecycle::AppState;
use nexus::database;
use nexus::database::repositories::{
    AppRepository, LifecycleRepository, PreferencesRepository, ProfileRepository,
};
use nexus::models::app::{AppConfig, BrowserEngine};
use nexus::models::profile::Profile;
use rusqlite::Connection;
use uuid::Uuid;

fn migrated() -> Connection {
    let mut connection = database::open_in_memory().unwrap();
    let version = database::run_migrations(&mut connection).unwrap();
    assert_eq!(version, 1);
    connection
}

#[test]
fn migrations_create_schema_and_are_idempotent() {
    let mut connection = database::open_in_memory().unwrap();
    assert_eq!(database::run_migrations(&mut connection).unwrap(), 1);
    // Running again must not fail or reapply.
    assert_eq!(database::run_migrations(&mut connection).unwrap(), 1);

    let tables: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master
             WHERE type = 'table' AND name IN
             ('applications', 'profiles', 'app_preferences', 'lifecycle_events')",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(tables, 4);
}

#[test]
fn application_crud_round_trip() {
    let connection = migrated();
    let repository = AppRepository::new(&connection);
    let app = AppConfig::new(
        "Mail",
        "https://mail.google.com/",
        BrowserEngine::WebKit,
        Uuid::new_v4(),
    )
    .unwrap();

    repository.insert(&app).unwrap();
    assert_eq!(repository.get(app.id).unwrap().as_ref(), Some(&app));

    let mut updated = app.clone();
    updated.name = "Mail (work)".into();
    updated.keep_alive = true;
    repository.update(&updated).unwrap();
    assert_eq!(repository.get(app.id).unwrap().unwrap().name, "Mail (work)");
    assert!(repository.get(app.id).unwrap().unwrap().keep_alive);

    let listed = repository.list().unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, app.id);

    assert!(repository.delete(app.id).unwrap());
    assert!(repository.get(app.id).unwrap().is_none());
    assert!(!repository.delete(app.id).unwrap());
}

#[test]
fn duplicate_ids_are_rejected() {
    let connection = migrated();
    let repository = AppRepository::new(&connection);
    let app = AppConfig::new(
        "Discord",
        "https://discord.com/app",
        BrowserEngine::Auto,
        Uuid::new_v4(),
    )
    .unwrap();

    repository.insert(&app).unwrap();
    let error = repository.insert(&app).unwrap_err();
    assert!(matches!(error, nexus::error::NexusError::Data(_)));
}

#[test]
fn update_of_missing_record_is_not_found() {
    let connection = migrated();
    let repository = AppRepository::new(&connection);
    let app = AppConfig::new(
        "Ghost",
        "https://example.com",
        BrowserEngine::Auto,
        Uuid::new_v4(),
    )
    .unwrap();
    let error = repository.update(&app).unwrap_err();
    assert!(matches!(error, nexus::error::NexusError::NotFound(_)));
}

#[test]
fn foreign_keys_are_enforced() {
    let connection = migrated();
    let preferences = PreferencesRepository::new(&connection);
    assert!(preferences.insert_defaults(Uuid::new_v4()).is_err());
}

#[test]
fn engine_values_are_constrained_by_the_schema() {
    let connection = migrated();
    let result = connection.execute(
        "INSERT INTO profiles (id, engine, storage_path, created_at)
         VALUES (?1, 'gecko', '/tmp/x', '2026-12-09T00:00:00Z')",
        [Uuid::new_v4().to_string()],
    );
    assert!(result.is_err(), "unknown engines must be rejected");
}

#[test]
fn deleting_an_application_cascades_but_keeps_the_profile() {
    let connection = migrated();
    let registry_app = AppConfig::new(
        "Chat",
        "https://web.telegram.org",
        BrowserEngine::Chromium,
        Uuid::new_v4(),
    )
    .unwrap();

    ProfileRepository::new(&connection)
        .insert(&Profile {
            id: registry_app.profile_id,
            engine: registry_app.engine,
            storage_path: "/tmp/profile".into(),
            created_at: registry_app.created_at.clone(),
        })
        .unwrap();
    AppRepository::new(&connection)
        .insert(&registry_app)
        .unwrap();
    PreferencesRepository::new(&connection)
        .insert_defaults(registry_app.id)
        .unwrap();

    assert!(AppRepository::new(&connection)
        .delete(registry_app.id)
        .unwrap());
    assert!(PreferencesRepository::new(&connection)
        .get(registry_app.id)
        .unwrap()
        .is_none());
    assert!(ProfileRepository::new(&connection)
        .get(registry_app.profile_id)
        .unwrap()
        .is_some());
}

#[test]
fn deleting_an_application_also_removes_its_lifecycle_history() {
    let connection = migrated();
    let app = AppConfig::new(
        "Chat",
        "https://chat.example.com",
        BrowserEngine::Auto,
        Uuid::new_v4(),
    )
    .unwrap();
    AppRepository::new(&connection).insert(&app).unwrap();

    let repository = LifecycleRepository::new(&connection);
    repository
        .insert(&LifecycleEvent {
            id: None,
            app_id: app.id,
            previous_state: Some(AppState::Installed),
            next_state: AppState::Launching,
            event_time: "2026-12-09T10:00:00Z".into(),
            details: None,
        })
        .unwrap();
    assert_eq!(repository.history(app.id).unwrap().len(), 1);

    assert!(AppRepository::new(&connection).delete(app.id).unwrap());
    assert!(
        repository.history(app.id).unwrap().is_empty(),
        "lifecycle history must cascade with the application"
    );
    assert_eq!(repository.latest_state(app.id).unwrap(), None);
}

#[test]
fn current_state_follows_insertion_order_not_wall_clock() {
    // A backwards clock jump must not resurrect an older state: the newest row
    // is authoritative, which is why the query orders by the autoincrement id.
    let connection = migrated();
    let app = AppConfig::new(
        "Notes",
        "https://notes.example.com",
        BrowserEngine::Auto,
        Uuid::new_v4(),
    )
    .unwrap();
    AppRepository::new(&connection).insert(&app).unwrap();

    let repository = LifecycleRepository::new(&connection);
    for (state, event_time) in [
        (AppState::Launching, "2026-12-09T10:00:00Z"),
        (AppState::Active, "2026-12-09T09:00:00Z"),
    ] {
        repository
            .insert(&LifecycleEvent {
                id: None,
                app_id: app.id,
                previous_state: None,
                next_state: state,
                event_time: event_time.into(),
                details: None,
            })
            .unwrap();
    }

    assert_eq!(
        repository.latest_state(app.id).unwrap(),
        Some(AppState::Active)
    );
}

#[test]
fn lifecycle_events_persist_in_order() {
    let connection = migrated();
    let app = AppConfig::new(
        "Video",
        "https://www.youtube.com",
        BrowserEngine::WebKit,
        Uuid::new_v4(),
    )
    .unwrap();
    AppRepository::new(&connection).insert(&app).unwrap();

    let repository = LifecycleRepository::new(&connection);
    for next in [AppState::Launching, AppState::Active] {
        repository
            .insert(&LifecycleEvent {
                id: None,
                app_id: app.id,
                previous_state: None,
                next_state: next,
                event_time: "2026-12-09T10:00:00Z".into(),
                details: Some("test".into()),
            })
            .unwrap();
    }

    let history = repository.history(app.id).unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].next_state, AppState::Launching);
    assert_eq!(history[1].next_state, AppState::Active);
    assert!(history[0].id.unwrap() < history[1].id.unwrap());
    assert_eq!(
        repository.latest_state(app.id).unwrap(),
        Some(AppState::Active)
    );
}
