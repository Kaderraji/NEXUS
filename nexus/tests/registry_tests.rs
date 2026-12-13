//! Registry: creation, lookup, update and deletion semantics.

mod common;

use nexus::error::NexusError;
use nexus::models::app::{BrowserEngine, ValidationError};

#[test]
fn create_app_writes_application_profile_and_preferences() {
    let (mut registry, root) = common::registry("create");
    let app = registry
        .create_app(
            "WhatsApp",
            "https://web.whatsapp.com",
            BrowserEngine::WebKit,
        )
        .unwrap();

    assert_eq!(app.name, "WhatsApp");
    assert_eq!(app.url, "https://web.whatsapp.com/");
    assert_eq!(app.engine, BrowserEngine::WebKit);
    assert!(!app.background_enabled);
    assert!(!app.keep_alive);
    assert_eq!(app.created_at, app.updated_at);

    let loaded = registry.get_app(app.id).unwrap().unwrap();
    assert_eq!(loaded, app);

    // Schema v2: the profile directory and its owner file are created with the
    // application, under a path derived from the profile UUID.
    let layout = nexus::profiles::ProfileLayout::new(&root, app.profile_id).unwrap();
    assert!(layout.root().is_dir());
    assert!(layout.owner_file().is_file());
    assert_eq!(layout.root(), root.join(app.profile_id.to_string()));

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn list_is_empty_initially_and_sorted_by_name() {
    let (mut registry, root) = common::registry("list");
    assert!(registry.list_apps().unwrap().is_empty());

    registry
        .create_app("zeta", "https://example.com", BrowserEngine::Auto)
        .unwrap();
    registry
        .create_app("Alpha", "https://example.org", BrowserEngine::Auto)
        .unwrap();

    let names: Vec<String> = registry
        .list_apps()
        .unwrap()
        .into_iter()
        .map(|app| app.name)
        .collect();
    assert_eq!(names, vec!["Alpha".to_string(), "zeta".to_string()]);

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn invalid_input_is_rejected_before_writing() {
    let (mut registry, root) = common::registry("invalid");

    let error = registry
        .create_app("   ", "https://example.com", BrowserEngine::Auto)
        .unwrap_err();
    assert!(matches!(
        error,
        NexusError::Validation(ValidationError::EmptyName)
    ));

    let error = registry
        .create_app("Bad", "javascript:alert(1)", BrowserEngine::Auto)
        .unwrap_err();
    assert!(matches!(
        error,
        NexusError::Validation(ValidationError::UnsupportedScheme(_))
    ));

    assert!(registry.list_apps().unwrap().is_empty());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn update_normalises_and_persists() {
    let (mut registry, root) = common::registry("update");
    let mut app = registry
        .create_app("Gmail", "https://mail.google.com", BrowserEngine::Auto)
        .unwrap();

    app.name = "  Gmail (work)  ".into();
    app.url = "https://mail.google.com/mail/u/1/".into();
    app.keep_alive = true;
    let saved = registry.update_app(app.clone()).unwrap();

    assert_eq!(saved.name, "Gmail (work)");
    assert!(saved.keep_alive);
    let reloaded = registry.get_app(app.id).unwrap().unwrap();
    assert_eq!(reloaded.name, "Gmail (work)");
    assert_eq!(reloaded.url, "https://mail.google.com/mail/u/1/");

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn update_of_unknown_application_reports_not_found() {
    let (mut registry, root) = common::registry("missing");
    let mut app = registry
        .create_app("Temp", "https://example.com", BrowserEngine::Auto)
        .unwrap();
    let deleted = app.id;
    registry.delete_app(deleted).unwrap();

    app.name = "Temp 2".into();
    assert!(matches!(
        registry.update_app(app).unwrap_err(),
        NexusError::NotFound(_)
    ));

    assert!(registry.get_app(deleted).unwrap().is_none());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn delete_reports_whether_a_row_was_removed() {
    let (mut registry, root) = common::registry("delete");
    let app = registry
        .create_app(
            "Discord",
            "https://discord.com/app",
            BrowserEngine::Chromium,
        )
        .unwrap();

    assert!(registry.delete_app(app.id).unwrap());
    assert!(!registry.delete_app(app.id).unwrap());
    assert!(registry.get_app(app.id).unwrap().is_none());

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn distinct_applications_get_distinct_ids_and_profiles() {
    let (mut registry, root) = common::registry("distinct");
    let first = registry
        .create_app("One", "https://example.com", BrowserEngine::Auto)
        .unwrap();
    let second = registry
        .create_app("Two", "https://example.org", BrowserEngine::Auto)
        .unwrap();

    assert_ne!(first.id, second.id);
    assert_ne!(first.profile_id, second.profile_id);
    assert_eq!(registry.list_apps().unwrap().len(), 2);

    let _ = std::fs::remove_dir_all(root);
}

// --- Atomic lifecycle plans ------------------------------------------------

use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Barrier};
use std::thread;
use std::time::Duration;

use nexus::core::lifecycle::AppState;
use rusqlite::{params, Connection, TransactionBehavior};
use uuid::Uuid;

/// A timestamp the second-granular clock cannot produce, so "did not touch"
/// is exact rather than a same-second coincidence.
const SENTINEL: &str = "1999-01-01T00:00:00Z";

/// A temporary directory and the database path inside it. `open_in_memory`
/// cannot back two connections, so the competing-writer tests need a file.
fn file_db(label: &str) -> (PathBuf, PathBuf) {
    let root = common::temp_root(label);
    let path = root.join("nexus.db");
    (root, path)
}

/// A migrated registry over `path` with an explicit busy timeout.
fn file_registry(path: &Path, root: &Path, busy: Duration) -> nexus::core::AppRegistry {
    let mut connection = nexus::database::open(path).expect("open file database");
    connection.busy_timeout(busy).expect("set busy timeout");
    nexus::database::run_migrations(&mut connection).expect("run migrations");
    nexus::core::AppRegistry::new(connection, root.to_path_buf())
}

fn set_updated_at(path: &Path, id: Uuid, value: &str) {
    let connection = Connection::open(path).unwrap();
    let changed = connection
        .execute(
            "UPDATE applications SET updated_at = ?2 WHERE id = ?1",
            params![id.to_string(), value],
        )
        .unwrap();
    assert_eq!(changed, 1, "the application row must exist");
}

#[test]
fn a_multi_step_plan_commits_every_step_in_order() {
    let (mut registry, root) = common::registry("plan-order");
    let app = registry
        .create_app("Mail", "https://mail.example", BrowserEngine::Chromium)
        .unwrap();

    let receipt = registry
        .commit_plan(
            app.id,
            &[
                (AppState::Launching, Some("launch requested")),
                (AppState::Active, None),
            ],
        )
        .unwrap();

    assert_eq!(receipt.app_id(), app.id);
    assert_eq!(
        receipt.steps().to_vec(),
        vec![
            (AppState::Launching, Some("launch requested".to_string())),
            (AppState::Active, None),
        ]
    );

    let history = registry.history(app.id).unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].previous_state, Some(AppState::Installed));
    assert_eq!(history[0].next_state, AppState::Launching);
    assert_eq!(history[0].details.as_deref(), Some("launch requested"));
    assert_eq!(history[1].previous_state, Some(AppState::Launching));
    assert_eq!(history[1].next_state, AppState::Active);
    assert_eq!(history[1].details, None);
    assert_eq!(registry.state(app.id).unwrap(), AppState::Active);

    let stored = registry.get_app(app.id).unwrap().unwrap();
    assert_eq!(stored.updated_at, history[1].event_time);

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn an_invalid_first_step_writes_nothing() {
    let (mut registry, root) = common::registry("plan-invalid-first");
    let app = registry
        .create_app("Mail", "https://mail.example", BrowserEngine::WebKit)
        .unwrap();
    let updated_before = registry.get_app(app.id).unwrap().unwrap().updated_at;

    let error = registry
        .commit_plan(app.id, &[(AppState::Active, None)])
        .unwrap_err();

    assert!(matches!(error, NexusError::InvalidTransition { .. }));
    assert!(registry.history(app.id).unwrap().is_empty());
    assert_eq!(registry.state(app.id).unwrap(), AppState::Installed);
    assert_eq!(
        registry.get_app(app.id).unwrap().unwrap().updated_at,
        updated_before
    );

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn an_invalid_later_step_rolls_back_earlier_steps() {
    let (mut registry, root) = common::registry("plan-invalid-later");
    let app = registry
        .create_app("Mail", "https://mail.example", BrowserEngine::WebKit)
        .unwrap();
    let updated_before = registry.get_app(app.id).unwrap().unwrap().updated_at;

    // `Launching` is valid from `Installed`; `Idle` is not valid from
    // `Launching`, so the whole plan must be discarded.
    let error = registry
        .commit_plan(
            app.id,
            &[(AppState::Launching, None), (AppState::Idle, None)],
        )
        .unwrap_err();

    assert!(matches!(error, NexusError::InvalidTransition { .. }));
    assert!(registry.history(app.id).unwrap().is_empty());
    assert_eq!(registry.state(app.id).unwrap(), AppState::Installed);
    assert_eq!(
        registry.get_app(app.id).unwrap().unwrap().updated_at,
        updated_before
    );

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_plan_for_a_missing_application_reports_not_found() {
    let (mut registry, root) = common::registry("plan-missing");
    let missing = Uuid::new_v4();

    assert!(matches!(
        registry
            .commit_plan(missing, &[(AppState::Launching, None)])
            .unwrap_err(),
        NexusError::NotFound(_)
    ));
    // The empty plan is not a loophole: it still proves the row exists.
    assert!(matches!(
        registry.commit_plan(missing, &[]).unwrap_err(),
        NexusError::NotFound(_)
    ));

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn an_empty_plan_is_a_no_write_success() {
    let (root, path) = file_db("empty-plan");
    let mut registry = file_registry(&path, &root, Duration::from_secs(5));
    let app = registry
        .create_app("Mail", "https://mail.example", BrowserEngine::Chromium)
        .unwrap();
    set_updated_at(&path, app.id, SENTINEL);

    let receipt = registry.commit_plan(app.id, &[]).unwrap();

    assert_eq!(receipt.app_id(), app.id);
    assert!(receipt.steps().is_empty());
    assert!(receipt.into_states().is_empty());
    assert!(registry.history(app.id).unwrap().is_empty());
    assert_eq!(registry.state(app.id).unwrap(), AppState::Installed);
    assert_eq!(
        registry.get_app(app.id).unwrap().unwrap().updated_at,
        SENTINEL,
        "an empty plan must not touch updated_at"
    );

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_failed_plan_leaves_history_and_timestamp_untouched() {
    let (root, path) = file_db("rollback");
    let mut registry = file_registry(&path, &root, Duration::from_secs(5));
    let app = registry
        .create_app("Mail", "https://mail.example", BrowserEngine::WebKit)
        .unwrap();
    set_updated_at(&path, app.id, SENTINEL);

    let error = registry
        .commit_plan(
            app.id,
            &[(AppState::Launching, None), (AppState::Idle, None)],
        )
        .unwrap_err();

    assert!(matches!(error, NexusError::InvalidTransition { .. }));
    assert!(registry.history(app.id).unwrap().is_empty());
    assert_eq!(registry.state(app.id).unwrap(), AppState::Installed);
    assert_eq!(
        registry.get_app(app.id).unwrap().unwrap().updated_at,
        SENTINEL
    );

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_competing_writer_validates_against_the_latest_committed_state() {
    let (root, path) = file_db("competing-writer");
    let mut registry = file_registry(&path, &root, Duration::from_secs(5));
    let app = registry
        .create_app("Mail", "https://mail.example", BrowserEngine::Chromium)
        .unwrap();
    registry
        .commit_plan(
            app.id,
            &[(AppState::Launching, None), (AppState::Active, None)],
        )
        .unwrap();

    // ---- Writer B: its own connection, opened before the lock is taken. ----
    let mut connection = nexus::database::open(&path).unwrap();
    let (blocked_tx, blocked_rx) = mpsc::channel::<()>();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let mut signalled = false;
    connection
        .busy_handler(Some(move |_attempts: i32| {
            if signalled {
                return false; // a second contention must fail, never hang
            }
            signalled = true;
            blocked_tx.send(()).ok();
            release_rx.recv().is_ok()
        }))
        .unwrap();

    let gate = Arc::new(Barrier::new(2));
    let (result_tx, result_rx) = mpsc::channel::<(
        Result<Vec<AppState>, NexusError>,
        usize,
        AppState,
    )>();
    let worker = {
        let gate = Arc::clone(&gate);
        let root = root.clone();
        let id = app.id;
        thread::spawn(move || {
            let mut b = nexus::core::AppRegistry::new(connection, root);
            gate.wait();
            let outcome = b
                .commit_plan(
                    id,
                    &[(AppState::Unloading, None), (AppState::Unloaded, None)],
                )
                .map(|receipt| receipt.into_states());
            result_tx
                .send((outcome, b.history(id).unwrap().len(), b.state(id).unwrap()))
                .unwrap();
        })
    };

    // ---- Writer A: an independent connection holding the write lock. ----
    let mut writer_a = Connection::open(&path).unwrap();
    writer_a.busy_timeout(Duration::from_secs(5)).unwrap();
    let tx = writer_a
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .unwrap();

    // A reads and validates B's plan against the current state, under the lock.
    let current: String = tx
        .query_row(
            "SELECT next_state FROM lifecycle_events
             WHERE app_id = ?1 ORDER BY id DESC LIMIT 1",
            params![app.id.to_string()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(current, "active");
    AppState::parse(&current)
        .unwrap()
        .check_transition(AppState::Unloading)
        .unwrap();
    AppState::Unloading
        .check_transition(AppState::Unloaded)
        .unwrap();

    gate.wait(); // A owns the lock before B attempts its own
    blocked_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("writer B must block at lock acquisition before reading");

    // A commits the sequence that invalidates B's plan, plus the sentinel.
    for (previous, next) in [("active", "unloading"), ("unloading", "unloaded")] {
        tx.execute(
            "INSERT INTO lifecycle_events
             (app_id, previous_state, next_state, event_time, details)
             VALUES (?1, ?2, ?3, ?4, NULL)",
            params![app.id.to_string(), previous, next, "1999-01-01T00:00:01Z"],
        )
        .unwrap();
    }
    tx.execute(
        "UPDATE applications SET updated_at = ?2 WHERE id = ?1",
        params![app.id.to_string(), SENTINEL],
    )
    .unwrap();
    tx.commit().unwrap();
    release_tx.send(()).unwrap();

    let (outcome, history, state) = result_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("writer B must return after A commits");
    worker.join().unwrap();

    assert!(
        matches!(outcome, Err(NexusError::InvalidTransition { .. })),
        "B must validate against the committed state, got {outcome:?}"
    );
    assert_eq!(history, 4, "A wrote two events; B wrote none");
    assert_eq!(state, AppState::Unloaded);
    assert_eq!(
        registry.get_app(app.id).unwrap().unwrap().updated_at,
        SENTINEL,
        "B must not touch updated_at"
    );

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_held_write_lock_returns_busy_and_writes_nothing() {
    let (root, path) = file_db("held-lock");
    let mut registry = file_registry(&path, &root, Duration::from_secs(5));
    let app = registry
        .create_app("Mail", "https://mail.example", BrowserEngine::Chromium)
        .unwrap();
    registry
        .commit_plan(
            app.id,
            &[(AppState::Launching, None), (AppState::Active, None)],
        )
        .unwrap();
    let before = registry.history(app.id).unwrap().len();
    set_updated_at(&path, app.id, SENTINEL);

    // B keeps the production path but a 50 ms timeout, so contention surfaces
    // as SQLITE_BUSY instead of waiting for A.
    let mut b = file_registry(&path, &root, Duration::from_millis(50));

    let mut holder = Connection::open(&path).unwrap();
    let tx = holder
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .unwrap();

    let error = b
        .commit_plan(app.id, &[(AppState::Crashed, None)])
        .unwrap_err();
    assert!(is_busy(&error), "expected SQLITE_BUSY, got {error:?}");
    assert_eq!(b.history(app.id).unwrap().len(), before);
    assert_eq!(b.state(app.id).unwrap(), AppState::Active);
    assert_eq!(
        b.get_app(app.id).unwrap().unwrap().updated_at,
        SENTINEL,
        "the rollback left updated_at untouched"
    );

    tx.rollback().unwrap();

    // The same plan succeeds once the lock is free: nothing was consumed.
    b.commit_plan(app.id, &[(AppState::Crashed, None)]).unwrap();
    assert_eq!(b.state(app.id).unwrap(), AppState::Crashed);

    let _ = std::fs::remove_dir_all(root);
}

fn is_busy(error: &NexusError) -> bool {
    matches!(
        error,
        NexusError::Database(rusqlite::Error::SqliteFailure(code, _))
            if matches!(
                code.code,
                rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked
            )
    )
}
