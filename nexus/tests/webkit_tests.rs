//! Headless tests for the WebKit runtime's filesystem contract.
//!
//! Nothing here needs a display: no session, no view, no GTK call. The graphical
//! behaviour lives in `tests/webkit_graphical.rs`.

use std::fs;
use std::path::PathBuf;

use uuid::Uuid;

use nexus::models::app::BrowserEngine;
use nexus::models::profile::Profile;
use nexus::profiles::{ProfileOwner, ProfileState, ProfileStore};
use nexus::webkit::{self, ProfileStorage};

struct Fixture {
    store: ProfileStore,
    root: PathBuf,
    app_id: Uuid,
    profile: Profile,
}

impl Fixture {
    fn new(label: &str, engine: BrowserEngine) -> Self {
        let root = std::env::temp_dir().join(format!("nexus-webkit-{label}-{}", Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let store = ProfileStore::new(root.clone());
        let app_id = Uuid::new_v4();
        let profile_id = Uuid::new_v4();
        let owner = ProfileOwner::new(app_id, profile_id, engine);
        let layout = store.create(&owner).unwrap();
        let profile = Profile {
            id: profile_id,
            engine,
            storage_path: layout.root().to_string_lossy().into_owned(),
            created_at: "2026-12-10T00:00:00Z".into(),
        };
        Self {
            store,
            root,
            app_id,
            profile,
        }
    }

    fn prepare(&self) -> nexus::error::Result<ProfileStorage> {
        ProfileStorage::prepare(&self.store, self.app_id, &self.profile)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn engine_reports_the_installed_webkitgtk_major_and_minor_version() {
    let version = webkit::engine_version();
    let mut parts = version.split('.');
    let major: u32 = parts.next().unwrap().parse().expect("major version");
    let minor: u32 = parts.next().unwrap().parse().expect("minor version");
    assert_eq!(major, 2, "expected WebKitGTK 2.x, got {version}");
    assert!(
        minor >= 40,
        "NetworkSession with data/cache directories needs WebKitGTK 2.40+, got {version}"
    );
}

#[test]
fn storage_is_derived_from_the_profile_uuid_and_is_not_world_readable() {
    let fixture = Fixture::new("layout", BrowserEngine::WebKit);
    let storage = fixture.prepare().unwrap();

    let expected_root = fixture
        .store
        .layout(fixture.profile.id)
        .unwrap()
        .root()
        .join("webkit");
    assert_eq!(storage.engine_dir(), expected_root);
    assert_eq!(storage.data_dir(), expected_root.join("data"));
    assert_eq!(storage.cache_dir(), expected_root.join("cache"));
    assert_eq!(storage.cookie_db(), expected_root.join("cookies.sqlite"));
    assert!(
        storage.cookie_db().starts_with(fixture.root.as_path()),
        "every WebKit path must stay inside the profiles directory"
    );

    for dir in [
        storage.engine_dir(),
        storage.data_dir(),
        storage.cache_dir(),
    ] {
        assert!(dir.is_dir(), "{} must exist", dir.display());
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for dir in [
            storage.engine_dir(),
            storage.data_dir(),
            storage.cache_dir(),
        ] {
            let mode = fs::metadata(dir).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o700, "{} must be private", dir.display());
        }
    }

    // Preparing twice is idempotent and yields the same layout.
    let again = fixture.prepare().unwrap();
    assert_eq!(storage, again);
}

#[test]
fn an_automatic_profile_uses_the_webkit_layout() {
    let fixture = Fixture::new("auto", BrowserEngine::Auto);
    let storage = fixture.prepare().unwrap();
    assert_eq!(
        storage.engine_dir(),
        fixture
            .store
            .layout(fixture.profile.id)
            .unwrap()
            .root()
            .join("webkit")
    );
    // The stored preference is not rewritten by launching.
    assert_eq!(
        fixture.store.inspect(fixture.profile.id).unwrap(),
        ProfileState::Valid(ProfileOwner::new(
            fixture.app_id,
            fixture.profile.id,
            BrowserEngine::Auto
        ))
    );
}

#[test]
fn a_missing_profile_root_is_recreated_empty() {
    let fixture = Fixture::new("missing", BrowserEngine::WebKit);
    let root = fixture
        .store
        .layout(fixture.profile.id)
        .unwrap()
        .root()
        .to_path_buf();
    fs::remove_dir_all(&root).unwrap();

    let storage = fixture.prepare().unwrap();
    assert!(storage.engine_dir().is_dir());
    assert_eq!(
        fixture.store.inspect(fixture.profile.id).unwrap(),
        ProfileState::Valid(ProfileOwner::new(
            fixture.app_id,
            fixture.profile.id,
            BrowserEngine::WebKit
        ))
    );
}

#[test]
fn a_corrupt_profile_is_reported_and_never_replaced() {
    let fixture = Fixture::new("corrupt", BrowserEngine::WebKit);
    let owner_file = fixture
        .store
        .layout(fixture.profile.id)
        .unwrap()
        .owner_file();
    fs::write(&owner_file, b"{ not json").unwrap();
    fs::write(owner_file.parent().unwrap().join("Cookies"), b"keep me").unwrap();

    let error = fixture.prepare().unwrap_err().to_string();
    assert!(
        error.contains("corrupt"),
        "error should name the corruption: {error}"
    );
    assert_eq!(
        fs::read(owner_file.parent().unwrap().join("Cookies")).unwrap(),
        b"keep me",
        "existing data must survive a refused start"
    );
    assert!(!owner_file.parent().unwrap().join("webkit").exists());
}

#[test]
fn a_foreign_directory_is_never_adopted() {
    let fixture = Fixture::new("foreign", BrowserEngine::WebKit);
    let root = fixture
        .store
        .layout(fixture.profile.id)
        .unwrap()
        .root()
        .to_path_buf();
    fs::remove_dir_all(&root).unwrap();
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("Cookies"), b"not ours").unwrap();

    let error = fixture.prepare().unwrap_err().to_string();
    assert!(error.contains("not created by NEXUS"), "{error}");
    assert_eq!(fs::read(root.join("Cookies")).unwrap(), b"not ours");
    assert!(!root.join("webkit").exists());
}

#[test]
fn a_chromium_profile_is_refused_instead_of_being_opened_by_webkit() {
    let fixture = Fixture::new("chromium", BrowserEngine::Chromium);
    let error = fixture.prepare().unwrap_err().to_string();
    assert!(error.contains("Chromium"), "{error}");
}

#[test]
fn a_profile_owned_by_another_application_is_refused() {
    let fixture = Fixture::new("other-owner", BrowserEngine::WebKit);
    let error = ProfileStorage::prepare(&fixture.store, Uuid::new_v4(), &fixture.profile)
        .unwrap_err()
        .to_string();
    assert!(error.contains("belongs to application"), "{error}");
}
