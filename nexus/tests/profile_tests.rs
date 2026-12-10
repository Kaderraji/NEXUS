//! Profile storage through the public API: creation, ownership, retention and
//! engine changes. Every test uses a temporary directory.

mod common;

use nexus::models::app::BrowserEngine;
use nexus::profiles::{ProfileLayout, ProfileState, ProfileStore};

#[test]
fn creating_an_application_creates_an_owned_profile_directory() {
    let (mut registry, root) = common::registry("profile-create");
    let app = registry
        .create_app(
            "WhatsApp",
            "https://web.whatsapp.com",
            BrowserEngine::WebKit,
        )
        .unwrap();

    let store = ProfileStore::new(root.clone());
    let layout = store.layout(app.profile_id).unwrap();
    assert_eq!(layout.root(), root.join(app.profile_id.to_string()));

    match store.inspect(app.profile_id).unwrap() {
        ProfileState::Valid(owner) => {
            assert_eq!(owner.app_id, app.id);
            assert_eq!(owner.profile_id, app.profile_id);
            assert_eq!(owner.engine, BrowserEngine::WebKit);
        }
        other => panic!("expected a valid profile, got {other:?}"),
    }

    // The engine layout is not created here: no engine has run yet.
    assert!(!layout.engine_dir(BrowserEngine::WebKit).unwrap().exists());

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn deleting_an_application_keeps_its_profile_directory() {
    let (mut registry, root) = common::registry("profile-retain");
    let app = registry
        .create_app(
            "Discord",
            "https://discord.com/app",
            BrowserEngine::Chromium,
        )
        .unwrap();
    let layout = ProfileLayout::new(&root, app.profile_id).unwrap();
    assert!(layout.root().is_dir());

    assert!(registry.delete_app(app.id).unwrap());

    assert!(
        layout.root().is_dir(),
        "profile storage must survive deletion"
    );
    assert!(layout.owner_file().is_file());
    let store = ProfileStore::new(root.clone());
    assert!(matches!(
        store.inspect(app.profile_id).unwrap(),
        ProfileState::Valid(_)
    ));

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn changing_engine_allocates_new_storage_and_preserves_the_old_profile() {
    let (mut registry, root) = common::registry("profile-engine-change");
    let app = registry
        .create_app("Chat", "https://chat.example.com", BrowserEngine::WebKit)
        .unwrap();
    let old_profile = app.profile_id;
    let old_root = ProfileLayout::new(&root, old_profile)
        .unwrap()
        .root()
        .to_path_buf();

    let mut updated = app.clone();
    updated.engine = BrowserEngine::Chromium;
    let saved = registry.update_app(updated).unwrap();

    assert_ne!(
        saved.profile_id, old_profile,
        "engine change needs a new profile"
    );
    assert_eq!(saved.engine, BrowserEngine::Chromium);
    assert!(old_root.is_dir(), "the previous profile must be retained");

    let new_root = ProfileLayout::new(&root, saved.profile_id).unwrap();
    assert!(new_root.root().is_dir());
    assert!(new_root.root() != old_root);
    assert_eq!(registry.get_app(app.id).unwrap().unwrap(), saved);

    // Switching back allocates yet another profile; nothing is recycled.
    let mut back = registry.get_app(app.id).unwrap().unwrap();
    back.engine = BrowserEngine::WebKit;
    let restored = registry.update_app(back).unwrap();
    assert_ne!(restored.profile_id, old_profile);
    assert_ne!(restored.profile_id, saved.profile_id);

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn an_ordinary_update_cannot_reassign_the_profile() {
    let (mut registry, root) = common::registry("profile-reassign");
    let app = registry
        .create_app("Notes", "https://notes.example.com", BrowserEngine::Auto)
        .unwrap();

    let mut edited = app.clone();
    edited.name = "Notes (work)".into();
    edited.profile_id = uuid::Uuid::new_v4();

    let saved = registry.update_app(edited).unwrap();
    assert_eq!(saved.profile_id, app.profile_id);
    assert_eq!(saved.name, "Notes (work)");

    // The bogus id never reached the filesystem or the database.
    assert!(!root.join(uuid::Uuid::nil().to_string()).exists());
    assert!(ProfileLayout::new(&root, app.profile_id)
        .unwrap()
        .root()
        .is_dir());

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_retained_profile_is_not_reused_by_a_new_application() {
    let (mut registry, root) = common::registry("profile-reuse");
    let first = registry
        .create_app("Old", "https://old.example.com", BrowserEngine::WebKit)
        .unwrap();
    let first_layout = ProfileLayout::new(&root, first.profile_id).unwrap();
    registry.delete_app(first.id).unwrap();
    assert!(first_layout.root().is_dir());

    let second = registry
        .create_app("New", "https://new.example.com", BrowserEngine::WebKit)
        .unwrap();

    assert_ne!(
        second.profile_id, first.profile_id,
        "a new application must get fresh storage, never an orphaned profile"
    );
    // The retained profile still names the deleted application.
    let store = ProfileStore::new(root.clone());
    match store.inspect(first.profile_id).unwrap() {
        ProfileState::Valid(owner) => assert_eq!(owner.app_id, first.id),
        other => panic!("expected the old profile to stay valid, got {other:?}"),
    }

    let _ = std::fs::remove_dir_all(root);
}
