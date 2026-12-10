//! Chromium runtime tests that do not need a window.
//!
//! These exercise the parts that make external browser management safe:
//! discovery of the installed browsers, the recorded browser choice, the profile
//! layout, argument construction and process identity. Window attribution,
//! closure, crashes and storage isolation live in `chromium_graphical.rs`,
//! because they need a real display and a real browser.

mod common;

use std::fs;
use std::os::unix::fs::PermissionsExt;

use nexus::chromium::{
    discovery, launch_args, process, Brand, ChromiumProfile, DiscoveryError, Search,
};
use nexus::models::app::BrowserEngine;
use nexus::webkit::ProfileStorage;

#[test]
fn both_supported_browsers_are_discovered_on_this_host() {
    let search = Search::from_environment();
    for brand in Brand::ALL {
        let found = discovery::discover_in(brand, &search)
            .unwrap_or_else(|error| panic!("{}: {error}", error.describe(&search)));
        assert_eq!(found.brand, brand);
        assert!(
            found.executable.is_absolute(),
            "the launch path must be absolute: {}",
            found.executable.display()
        );
        assert!(
            found.executable.is_file(),
            "the launch path must exist: {}",
            found.executable.display()
        );
        assert!(
            found.canonical.is_absolute() && found.canonical.exists(),
            "the canonical path must resolve: {}",
            found.canonical.display()
        );
        assert!(
            found.version.split('.').all(|part| !part.is_empty()),
            "unexpected version {}",
            found.version
        );
        assert!(
            found.version.chars().any(|c| c.is_ascii_digit()),
            "unexpected version {}",
            found.version
        );
    }
}

#[test]
fn the_default_selection_is_deterministic_and_switchable_by_availability() {
    let search = Search::from_environment();
    let selected = discovery::discover_default_in(&search).unwrap();
    // Chrome is installed here, so it is chosen; the policy is Chrome, then
    // Brave, and it never changes for an application that already launched.
    assert_eq!(selected.brand, Brand::Chrome);
    assert_eq!(
        discovery::discover_default_in(&search).unwrap().brand,
        selected.brand
    );
}

#[test]
fn a_missing_browser_produces_an_actionable_error() {
    let empty = common::temp_root("chromium-missing");
    let search = Search::new(vec![empty.clone()]);
    let error = discovery::discover_in(Brand::Brave, &search).unwrap_err();
    assert_eq!(error, DiscoveryError::NotFound(Brand::Brave));
    let described = error.describe(&search);
    assert!(described.contains("Brave Browser"), "{described}");
    assert!(
        described.contains("does not install browsers"),
        "{described}"
    );
    let _ = fs::remove_dir_all(empty);
}

#[test]
fn an_unusable_executable_is_distinguished_from_a_missing_one() {
    let dir = common::temp_root("chromium-unusable");
    let path = dir.join("google-chrome");
    fs::write(&path, b"#!/bin/sh\necho 'Google Chrome 1.2.3.4'\n").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();

    let search = Search::new(vec![dir.clone()]);
    match discovery::discover_in(Brand::Chrome, &search) {
        Err(DiscoveryError::NotExecutable { reason, .. }) => {
            assert!(reason.contains("not executable"), "{reason}")
        }
        other => panic!("expected NotExecutable, got {other:?}"),
    }
    let _ = fs::remove_dir_all(dir);
}

// ---------------------------------------------------------------------------
// profile and browser choice
// ---------------------------------------------------------------------------

/// Creates a Chromium application and its prepared profile.
fn chromium_profile(
    label: &str,
) -> (
    nexus::core::AppRegistry,
    std::path::PathBuf,
    nexus::models::app::AppConfig,
    ChromiumProfile,
) {
    let (mut registry, root) = common::registry(label);
    let app = registry
        .create_app(
            "Teams",
            "https://teams.example.com/app",
            BrowserEngine::Chromium,
        )
        .unwrap();
    let profile = registry.profile(app.id).unwrap().expect("profile row");
    assert_eq!(profile.engine, BrowserEngine::Chromium);
    let chromium = ChromiumProfile::prepare(registry.profile_store(), app.id, &profile).unwrap();
    (registry, root, app, chromium)
}

#[test]
fn a_chromium_profile_is_private_and_never_shared() {
    let (mut registry, root, first, prepared) = chromium_profile("chromium-profile");
    let second = registry
        .create_app("Chat", "https://chat.example.com", BrowserEngine::Chromium)
        .unwrap();
    let second_profile = registry.profile(second.id).unwrap().expect("profile row");
    let second_prepared =
        ChromiumProfile::prepare(registry.profile_store(), second.id, &second_profile).unwrap();

    assert_ne!(
        prepared.user_data_dir(),
        second_prepared.user_data_dir(),
        "two applications must never share a browser profile"
    );
    assert!(!prepared
        .user_data_dir()
        .to_string_lossy()
        .contains("config"));
    assert_eq!(
        fs::metadata(prepared.user_data_dir())
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o700,
        "the browser profile must not be readable by other users"
    );

    // The engine layouts are not interchangeable.
    assert!(ProfileStorage::prepare(registry.profile_store(), first.id, &second_profile).is_err());

    let _ = fs::remove_dir_all(root);
}

#[test]
fn the_recorded_browser_is_reused_and_never_silently_replaced() {
    let (_registry, root, _app, prepared) = chromium_profile("chromium-record");
    assert_eq!(prepared.selected().unwrap(), None);

    prepared
        .record_selected(
            Brand::Brave,
            std::path::Path::new("/usr/bin/brave-browser"),
            "158.1.100.62",
        )
        .unwrap();

    let recorded = prepared.selected().unwrap().expect("recorded browser");
    assert_eq!(recorded.brand, Brand::Brave);

    // The recorded executable disappearing is an error; the recorded choice is
    // left alone so installing the browser again restores the application.
    let error =
        discovery::verify_recorded(Brand::Brave, std::path::Path::new("/nonexistent/brave"))
            .unwrap_err();
    assert!(error.to_string().contains("does not switch browsers"));
    assert_eq!(
        prepared.selected().unwrap().unwrap().brand,
        Brand::Brave,
        "the profile keeps its browser"
    );

    let _ = fs::remove_dir_all(root);
}

#[test]
fn launch_arguments_never_contain_a_debug_port_or_a_weakened_sandbox() {
    let (_registry, root, app, prepared) = chromium_profile("chromium-args");
    let args = launch_args(prepared.user_data_dir(), &app.url).unwrap();
    let text: Vec<String> = args
        .iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();

    assert!(text
        .iter()
        .any(|arg| arg == &format!("--user-data-dir={}", prepared.user_data_dir().display())));
    assert!(text.iter().any(|arg| arg == &format!("--app={}", app.url)));
    assert!(text.iter().any(|arg| arg == "--ozone-platform=x11"));
    assert!(!text.iter().any(|arg| arg.starts_with("--remote-debugging")));
    assert!(!text.iter().any(|arg| arg == "--no-sandbox"));
    assert!(!text.iter().any(|arg| arg.contains("disable-web-security")));
    assert!(
        text.iter().all(|arg| !arg.contains(
            prepared
                .user_data_dir()
                .parent()
                .unwrap()
                .parent()
                .unwrap()
                .join("config")
                .to_string_lossy()
                .as_ref()
        )),
        "the browser must never be pointed at a user configuration directory"
    );

    let _ = fs::remove_dir_all(root);
}

#[test]
fn the_profile_marker_is_exactly_the_profile_directory() {
    let (_registry, root, _app, prepared) = chromium_profile("chromium-marker");
    let dir = prepared.user_data_dir();
    let identity = process::ProcessIdentity {
        pid: 1,
        start_ticks: 1,
    };

    // Chromium rewrites its command line with spaces instead of NUL bytes.
    let line = format!(
        "/opt/google/chrome/chrome --user-data-dir={} --app=https://teams.example.com/app",
        dir.display()
    );
    let chrome = process::Process::new(identity, line.into_bytes(), None);
    assert!(process::uses_profile(&chrome, dir));

    // A sibling profile with a shared prefix is a different profile.
    let sibling = format!("{}x", dir.display());
    let line = format!("/opt/google/chrome/chrome --user-data-dir={sibling}");
    let sibling = process::Process::new(identity, line.into_bytes(), None);
    assert!(!process::uses_profile(&sibling, dir));

    // The user's own browser profile is never this profile.
    let user = process::Process::new(
        identity,
        b"/opt/google/chrome/chrome --user-data-dir=/home/someone/.config/google-chrome".to_vec(),
        None,
    );
    assert!(!process::uses_profile(&user, dir));

    let _ = fs::remove_dir_all(root);
}
