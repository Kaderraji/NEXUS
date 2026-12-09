//! Shared helpers: every test gets a fresh in-memory database and an isolated
//! profile root, so nothing touches the real XDG directories.

use std::path::PathBuf;

use nexus::core::AppRegistry;
use nexus::database;

/// Creates a unique temporary directory for profile paths.
pub fn temp_root(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "nexus-test-{label}-{}",
        uuid::Uuid::new_v4()
    ));
    std::fs::create_dir_all(&dir).expect("create temp root");
    dir
}

/// A migrated registry backed by an in-memory database.
pub fn registry(label: &str) -> (AppRegistry, PathBuf) {
    let root = temp_root(label);
    let mut connection = database::open_in_memory().expect("open in-memory database");
    database::run_migrations(&mut connection).expect("run migrations");
    (AppRegistry::new(connection, root.clone()), root)
}
