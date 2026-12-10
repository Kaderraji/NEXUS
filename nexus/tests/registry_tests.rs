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
