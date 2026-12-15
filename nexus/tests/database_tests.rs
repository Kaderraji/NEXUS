//! Schema, migration, constraint and repository behaviour.

use nexus::core::events::LifecycleEvent;
use nexus::core::lifecycle::AppState;
use nexus::database;
use nexus::database::repositories::{
    AppRepository, LifecycleRepository, PreferencesRepository, ProfileRepository,
};
use nexus::models::app::{AppConfig, BrowserEngine};
use nexus::models::profile::Profile;
use rusqlite::{params, Connection};
use uuid::Uuid;

fn migrated() -> Connection {
    let mut connection = database::open_in_memory().unwrap();
    let version = database::run_migrations(&mut connection).unwrap();
    assert_eq!(version, 3);
    connection
}

/// Every application now needs a profile row it can reference. These tests
/// exercise the repositories directly, so they insert the profile first.
fn insert_profile(connection: &Connection, app: &AppConfig) {
    ProfileRepository::new(connection)
        .insert(&Profile {
            id: app.profile_id,
            engine: app.engine,
            storage_path: format!("/tmp/nexus-test-profiles/{}", app.profile_id),
            created_at: app.created_at.clone(),
        })
        .unwrap();
}

#[test]
fn migrations_create_schema_and_are_idempotent() {
    let mut connection = database::open_in_memory().unwrap();
    assert_eq!(database::run_migrations(&mut connection).unwrap(), 3);
    // Running again must not fail or reapply.
    assert_eq!(database::run_migrations(&mut connection).unwrap(), 3);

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

    insert_profile(&connection, &app);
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

    insert_profile(&connection, &app);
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
    insert_profile(&connection, &app);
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
    insert_profile(&connection, &app);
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
    insert_profile(&connection, &app);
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

// --- schema version 2: profile foreign key -----------------------------------

/// Builds a database exactly as Phase 1 shipped it: version 1, one application,
/// one profile, its preferences and one lifecycle event.
fn version_one_database(orphan: bool) -> (Connection, Uuid, Uuid) {
    let connection = database::open_in_memory().unwrap();
    connection
        .execute_batch(include_str!("../data/migrations/001_initial.sql"))
        .unwrap();
    connection.pragma_update(None, "user_version", 1).unwrap();

    let app_id = Uuid::new_v4();
    let profile_id = Uuid::new_v4();
    let created = "2026-12-09T10:00:00Z";

    connection
        .execute(
            "INSERT INTO profiles (id, engine, storage_path, created_at)
             VALUES (?1, 'webkit', ?2, ?3)",
            params![
                profile_id.to_string(),
                format!("/tmp/nexus-test-profiles/{profile_id}"),
                created
            ],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO applications
             (id, name, url, engine, profile_id, background_enabled, keep_alive,
              created_at, updated_at)
             VALUES (?1, 'Chat', 'https://chat.example.com/', 'webkit', ?2, 1, 1, ?3, ?3)",
            params![
                app_id.to_string(),
                if orphan {
                    Uuid::new_v4().to_string()
                } else {
                    profile_id.to_string()
                },
                created
            ],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO app_preferences (app_id, restore_on_startup, notifications_enabled)
             VALUES (?1, 1, 0)",
            params![app_id.to_string()],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO lifecycle_events
             (app_id, previous_state, next_state, event_time, details)
             VALUES (?1, 'installed', 'launching', ?2, 'phase 1')",
            params![app_id.to_string(), created],
        )
        .unwrap();

    (connection, app_id, profile_id)
}

#[test]
fn schema_upgrade_from_v1_preserves_every_existing_row() {
    let (mut connection, app_id, profile_id) = version_one_database(false);
    assert_eq!(database::run_migrations(&mut connection).unwrap(), 3);

    // The application row survived with its identity and profile link.
    let (name, url, engine, stored_profile, keep_alive, background): (
        String,
        String,
        String,
        String,
        i64,
        i64,
    ) = connection
        .query_row(
            "SELECT name, url, engine, profile_id, keep_alive, background_enabled
             FROM applications WHERE id = ?1",
            params![app_id.to_string()],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                ))
            },
        )
        .unwrap();
    assert_eq!(name, "Chat");
    assert_eq!(url, "https://chat.example.com/");
    assert_eq!(engine, "webkit");
    assert_eq!(
        stored_profile,
        profile_id.to_string(),
        "profile UUID preserved"
    );
    assert_eq!(keep_alive, 1);
    assert_eq!(background, 1);

    // Preferences and lifecycle history were not cascaded away by the rebuild.
    let preferences: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM app_preferences WHERE app_id = ?1",
            params![app_id.to_string()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(preferences, 1);

    let events: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM lifecycle_events WHERE app_id = ?1",
            params![app_id.to_string()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(events, 1);

    // The foreign key exists in the rebuilt table.
    let referenced: String = connection
        .query_row(
            "SELECT \"table\" FROM pragma_foreign_key_list('applications')
             WHERE \"from\" = 'profile_id'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(referenced, "profiles");

    // The dashboard index was recreated with the table.
    let indexes: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master
             WHERE type = 'index' AND name = 'idx_applications_name'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(indexes, 1);

    // And the schema is internally consistent.
    let violations: i64 = connection
        .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(violations, 0);

    // Idempotent: a second run changes nothing.
    assert_eq!(database::run_migrations(&mut connection).unwrap(), 3);
    let applications: i64 = connection
        .query_row("SELECT COUNT(*) FROM applications", [], |row| row.get(0))
        .unwrap();
    assert_eq!(applications, 1);
}

#[test]
fn migration_refuses_an_application_with_no_profile() {
    let (mut connection, app_id, _profile_id) = version_one_database(true);

    let error = database::run_migrations(&mut connection).unwrap_err();
    assert!(
        matches!(error, nexus::error::NexusError::Data(_)),
        "expected a data error, got {error}"
    );

    // Rejected migrations must leave the previous version and every row intact.
    let version: i64 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap();
    assert_eq!(version, 1);
    let applications: i64 = connection
        .query_row("SELECT COUNT(*) FROM applications", [], |row| row.get(0))
        .unwrap();
    assert_eq!(applications, 1);
    let events: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM lifecycle_events WHERE app_id = ?1",
            params![app_id.to_string()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(events, 1);

    // The connection is handed back with enforcement restored.
    let foreign_keys: i64 = connection
        .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
        .unwrap();
    assert_eq!(foreign_keys, 1);
}

#[test]
fn unknown_profile_references_are_rejected_after_the_migration() {
    let connection = migrated();
    let app = AppConfig::new(
        "Orphan",
        "https://example.com",
        BrowserEngine::Auto,
        Uuid::new_v4(),
    )
    .unwrap();

    let error = AppRepository::new(&connection).insert(&app).unwrap_err();
    assert!(matches!(error, nexus::error::NexusError::Data(_)));
    assert!(AppRepository::new(&connection)
        .get(app.id)
        .unwrap()
        .is_none());
}

#[test]
fn profile_deletion_is_restricted_while_an_application_references_it() {
    let connection = migrated();
    let app = AppConfig::new(
        "Chat",
        "https://chat.example.com",
        BrowserEngine::WebKit,
        Uuid::new_v4(),
    )
    .unwrap();
    ProfileRepository::new(&connection)
        .insert(&Profile {
            id: app.profile_id,
            engine: app.engine,
            storage_path: "/tmp/profile".into(),
            created_at: app.created_at.clone(),
        })
        .unwrap();
    AppRepository::new(&connection).insert(&app).unwrap();

    let blocked = connection.execute(
        "DELETE FROM profiles WHERE id = ?1",
        params![app.profile_id.to_string()],
    );
    assert!(
        blocked.is_err(),
        "a referenced profile must not be deletable"
    );
    assert!(ProfileRepository::new(&connection)
        .get(app.profile_id)
        .unwrap()
        .is_some());

    // Once the application is gone the profile row can be removed explicitly.
    AppRepository::new(&connection).delete(app.id).unwrap();
    assert!(connection
        .execute(
            "DELETE FROM profiles WHERE id = ?1",
            params![app.profile_id.to_string()]
        )
        .is_ok());
}

// --- schema version 3: one owner per profile ---------------------------------

/// Builds a version-2 database (foreign key present, uniqueness absent) with one
/// profile, one application, its preferences and one lifecycle event.
///
/// 001 and 002 are replayed the way the runner does — foreign keys disabled for
/// the rebuild — and rows are inserted afterwards, because 002 drops and
/// recreates `applications`.
fn version_two_database() -> (Connection, Uuid, Uuid) {
    let connection = database::open_in_memory().unwrap();
    connection
        .execute_batch("PRAGMA foreign_keys = OFF;")
        .unwrap();
    connection
        .execute_batch(include_str!("../data/migrations/001_initial.sql"))
        .unwrap();
    connection
        .execute_batch(include_str!("../data/migrations/002_profile_integrity.sql"))
        .unwrap();
    connection
        .execute_batch("PRAGMA foreign_keys = ON;")
        .unwrap();
    connection.pragma_update(None, "user_version", 2).unwrap();

    let app_id = Uuid::new_v4();
    let profile_id = Uuid::new_v4();
    let created = "2026-12-10T09:00:00Z";

    connection
        .execute(
            "INSERT INTO profiles (id, engine, storage_path, created_at)
             VALUES (?1, 'chromium', ?2, ?3)",
            params![
                profile_id.to_string(),
                format!("/tmp/nexus-test-profiles/{profile_id}"),
                created
            ],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO applications
             (id, name, url, engine, profile_id, background_enabled, keep_alive,
              created_at, updated_at)
             VALUES (?1, 'Chat', 'https://chat.example.com/', 'chromium', ?2, 0, 1, ?3, ?3)",
            params![app_id.to_string(), profile_id.to_string(), created],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO app_preferences (app_id, restore_on_startup, notifications_enabled)
             VALUES (?1, 1, 1)",
            params![app_id.to_string()],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO lifecycle_events
             (app_id, previous_state, next_state, event_time)
             VALUES (?1, 'installed', 'launching', ?2)",
            params![app_id.to_string(), created],
        )
        .unwrap();

    (connection, app_id, profile_id)
}

#[test]
fn schema_v3_adds_a_unique_index_and_preserves_records() {
    let (mut connection, app_id, profile_id) = version_two_database();
    assert_eq!(database::run_migrations(&mut connection).unwrap(), 3);

    // Every row is still there.
    let applications: i64 = connection
        .query_row("SELECT COUNT(*) FROM applications", [], |row| row.get(0))
        .unwrap();
    assert_eq!(applications, 1);
    let profiles: i64 = connection
        .query_row("SELECT COUNT(*) FROM profiles", [], |row| row.get(0))
        .unwrap();
    assert_eq!(profiles, 1);
    let preferences: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM app_preferences WHERE app_id = ?1",
            params![app_id.to_string()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(preferences, 1);
    let events: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM lifecycle_events WHERE app_id = ?1",
            params![app_id.to_string()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(events, 1);

    // Ownership is unchanged.
    let stored_profile: String = connection
        .query_row(
            "SELECT profile_id FROM applications WHERE id = ?1",
            params![app_id.to_string()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(stored_profile, profile_id.to_string());

    // The unique index exists, covers profile_id, and is unique.
    let (index_name, unique): (String, i64) = connection
        .query_row(
            "SELECT name, \"unique\" FROM pragma_index_list('applications')
             WHERE name = 'idx_applications_profile'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(index_name, "idx_applications_profile");
    assert_eq!(unique, 1);

    let columns: String = connection
        .query_row(
            "SELECT name FROM pragma_index_info('idx_applications_profile')",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(columns, "profile_id");

    // Foreign keys and the schema remain consistent.
    let violations: i64 = connection
        .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(violations, 0);
    let integrity: String = connection
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .unwrap();
    assert_eq!(integrity, "ok");

    // Idempotent.
    assert_eq!(database::run_migrations(&mut connection).unwrap(), 3);
}

#[test]
fn migration_refuses_duplicate_profile_ownership() {
    let (mut connection, _app_id, profile_id) = version_two_database();

    // Version 2 has a foreign key but no uniqueness, so this is legal there.
    let second = AppConfig::new(
        "Second",
        "https://second.example.com",
        BrowserEngine::Chromium,
        profile_id,
    )
    .unwrap();
    // The profile row is shared, not duplicated: that is the state the
    // migration must refuse to encode.
    AppRepository::new(&connection).insert(&second).unwrap();

    let error = database::run_migrations(&mut connection).unwrap_err();
    let message = error.to_string();
    assert!(
        message.contains("duplicate_profile_owners"),
        "the failure must name the invariant, got: {message}"
    );

    // Nothing changed: version, rows, and no half-created index.
    let version: i64 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap();
    assert_eq!(version, 2);
    let applications: i64 = connection
        .query_row("SELECT COUNT(*) FROM applications", [], |row| row.get(0))
        .unwrap();
    assert_eq!(applications, 2);
    let index: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master
             WHERE type = 'index' AND name = 'idx_applications_profile'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(index, 0);

    // The connection is usable and still enforces foreign keys.
    let foreign_keys: i64 = connection
        .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
        .unwrap();
    assert_eq!(foreign_keys, 1);
}

#[test]
fn a_profile_cannot_be_owned_by_two_applications() {
    let connection = migrated();
    let first = AppConfig::new(
        "First",
        "https://first.example.com",
        BrowserEngine::WebKit,
        Uuid::new_v4(),
    )
    .unwrap();
    insert_profile(&connection, &first);
    AppRepository::new(&connection).insert(&first).unwrap();

    // Same profile id, different application: rejected by the unique index.
    let second = AppConfig::new(
        "Second",
        "https://second.example.com",
        BrowserEngine::WebKit,
        first.profile_id,
    )
    .unwrap();
    let error = AppRepository::new(&connection).insert(&second).unwrap_err();
    assert!(matches!(error, nexus::error::NexusError::Data(_)));
    assert!(AppRepository::new(&connection)
        .get(second.id)
        .unwrap()
        .is_none());
    assert_eq!(
        AppRepository::new(&connection).list().unwrap().len(),
        1,
        "the rejected insert must not add a row"
    );

    // Different profiles for different applications remain fine.
    let third = AppConfig::new(
        "Third",
        "https://third.example.com",
        BrowserEngine::WebKit,
        Uuid::new_v4(),
    )
    .unwrap();
    insert_profile(&connection, &third);
    AppRepository::new(&connection).insert(&third).unwrap();
    assert_eq!(AppRepository::new(&connection).list().unwrap().len(), 2);
}

// --- schema downgrade protection (M10.1) ------------------------------------
//
// A newer build may have written a schema this build does not know. The check
// must refuse it before anything writes, and it must leave the file unchanged.

/// A private directory under the system temp root: these tests need a real file
/// because the guarantee is about the bytes on disk.
fn downgrade_root(label: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("nexus-m101-{label}-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&root).unwrap();
    root
}

/// Writes a database the way another NEXUS build would have left it: one table
/// with one row, stamped with a schema version this build may not support.
fn database_stamped(path: &std::path::Path, version: i64) {
    let connection = Connection::open(path).unwrap();
    connection
        .execute_batch("CREATE TABLE future_data (id INTEGER PRIMARY KEY, note TEXT NOT NULL);")
        .unwrap();
    connection
        .execute(
            "INSERT INTO future_data (note) VALUES ('from a newer build')",
            [],
        )
        .unwrap();
    connection
        .pragma_update(None, "user_version", version)
        .unwrap();
}

#[test]
fn the_supported_schema_version_follows_the_migration_list() {
    assert_eq!(database::SUPPORTED_SCHEMA_VERSION, 3);
}

#[test]
fn a_fresh_database_has_version_zero_and_migrates_to_the_supported_version() {
    let path = downgrade_root("fresh").join("nexus.db");
    let mut connection = database::open(&path).unwrap();
    assert_eq!(database::verify_supported(&connection).unwrap(), 0);
    assert_eq!(
        database::run_migrations(&mut connection).unwrap(),
        database::SUPPORTED_SCHEMA_VERSION
    );
    assert_eq!(
        connection
            .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
            .unwrap(),
        3
    );
}

#[test]
fn a_database_at_the_supported_version_is_accepted_unchanged() {
    let path = downgrade_root("current").join("nexus.db");
    let mut connection = database::open(&path).unwrap();
    database::run_migrations(&mut connection).unwrap();
    drop(connection);

    let mut reopened = database::open(&path).unwrap();
    assert_eq!(database::verify_supported(&reopened).unwrap(), 3);
    assert_eq!(database::run_migrations(&mut reopened).unwrap(), 3);
}

#[test]
fn an_older_supported_schema_migrates_normally_from_disk() {
    let path = downgrade_root("older").join("nexus.db");
    let connection = Connection::open(&path).unwrap();
    connection
        .execute_batch(include_str!("../data/migrations/001_initial.sql"))
        .unwrap();
    connection.pragma_update(None, "user_version", 1).unwrap();
    drop(connection);

    let mut connection = database::open(&path).unwrap();
    assert_eq!(database::run_migrations(&mut connection).unwrap(), 3);
}

fn assert_too_new<T: std::fmt::Debug>(result: Result<T, nexus::error::NexusError>, found: i64) {
    match result {
        Err(nexus::error::NexusError::SchemaTooNew {
            found: got,
            supported,
        }) => {
            assert_eq!(got, found);
            assert_eq!(supported, 3);
        }
        other => panic!("expected SchemaTooNew, got {other:?}"),
    }
}

#[test]
fn a_newer_schema_is_refused_before_any_migration() {
    let path = downgrade_root("newer").join("nexus.db");
    database_stamped(&path, 4);
    assert_too_new(database::open(&path).map(|_| ()), 4);

    // The runner refuses too, even on a connection opened without the guard.
    let mut raw = Connection::open(&path).unwrap();
    assert_too_new(database::run_migrations(&mut raw), 4);
    let version: i64 = raw
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap();
    assert_eq!(version, 4);
}

#[test]
fn a_newer_schema_is_left_byte_for_byte_unchanged() {
    let root = downgrade_root("bytes");
    let path = root.join("nexus.db");
    database_stamped(&path, 4);
    let before = std::fs::read(&path).unwrap();

    assert!(database::open(&path).is_err());
    // A refused database must not leave journal or WAL files either.
    assert!(
        !root.join("nexus.db-wal").exists(),
        "no WAL file may be created"
    );
    assert!(
        !root.join("nexus.db-shm").exists(),
        "no shm file may be created"
    );

    let after = std::fs::read(&path).unwrap();
    assert_eq!(before, after, "the refused database must not change");
}

#[test]
fn a_refused_newer_schema_records_no_version_or_tables() {
    let path = downgrade_root("writes").join("nexus.db");
    database_stamped(&path, 4);
    assert!(database::open(&path).is_err());

    let connection = Connection::open(&path).unwrap();
    let version: i64 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap();
    assert_eq!(version, 4, "the version must not be rewritten");
    let rows: i64 = connection
        .query_row("SELECT COUNT(*) FROM future_data", [], |row| row.get(0))
        .unwrap();
    assert_eq!(rows, 1, "existing rows must survive");
    let lifecycle_tables: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name IN
             ('applications', 'profiles', 'app_preferences', 'lifecycle_events')",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(lifecycle_tables, 0, "no migration may create tables");
}

#[test]
fn an_unreadable_schema_version_is_reported_explicitly() {
    let path = downgrade_root("corrupt").join("nexus.db");
    std::fs::write(&path, b"this file is not an SQLite database").unwrap();

    match database::open(&path) {
        Err(nexus::error::NexusError::SchemaUnreadable { reason }) => {
            assert!(!reason.is_empty(), "the reason must be reported");
        }
        other => panic!("expected SchemaUnreadable, got {:?}", other.err()),
    }
    assert_eq!(
        std::fs::read(&path).unwrap(),
        b"this file is not an SQLite database",
        "a corrupt file must not be modified"
    );
}

#[test]
fn a_negative_schema_version_is_refused_as_unreadable() {
    let path = downgrade_root("negative").join("nexus.db");
    database_stamped(&path, -1);
    assert!(matches!(
        database::open(&path),
        Err(nexus::error::NexusError::SchemaUnreadable { .. })
    ));
}

#[test]
fn a_supported_database_replaced_after_a_refusal_opens_normally() {
    let root = downgrade_root("replace");
    let path = root.join("nexus.db");
    database_stamped(&path, 4);
    assert!(database::open(&path).is_err());

    // The user restores a database from a build this one understands.
    let good = root.join("good.db");
    let mut connection = database::open(&good).unwrap();
    database::run_migrations(&mut connection).unwrap();
    drop(connection);
    std::fs::rename(&good, &path).unwrap();

    let mut connection = database::open(&path).unwrap();
    assert_eq!(database::verify_supported(&connection).unwrap(), 3);
    assert_eq!(database::run_migrations(&mut connection).unwrap(), 3);
}
