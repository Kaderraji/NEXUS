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
use std::path::{Path, PathBuf};

use nexus::chromium::{
    discovery, launch_args, process, Brand, ChromiumProfile, DiscoveryError, InstalledBrowser,
    Search,
};
use nexus::models::app::BrowserEngine;
use nexus::webkit::ProfileStorage;

/// The discovery contract every installed browser must satisfy.
fn assert_browser_contract(brand: Brand, found: &InstalledBrowser) {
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

/// Discovers `brand` and checks the contract.
///
/// `Ok(None)` means one thing only: no candidate for `brand` exists anywhere in
/// `search`, so the browser is not installed. Every other error — an unusable
/// executable, a failed version probe, a wrapper that reports another product —
/// is returned, so a genuine discovery failure can never become a skip.
fn check_installed(
    brand: Brand,
    search: &Search,
) -> Result<Option<InstalledBrowser>, DiscoveryError> {
    match discovery::discover_in(brand, search) {
        Ok(found) => {
            assert_browser_contract(brand, &found);
            Ok(Some(found))
        }
        Err(DiscoveryError::NotFound(missing)) if missing == brand => Ok(None),
        Err(error) => Err(error),
    }
}

/// Chrome is the required browser for this suite: the default-selection and
/// recorded-browser tests launch it. Its absence therefore fails, so a host
/// with no supported browser cannot report success.
fn check_required_browser(brand: Brand, search: &Search) {
    match check_installed(brand, search) {
        Ok(Some(_)) => {}
        Ok(None) => panic!(
            "{} The {} discovery check fails instead of skipping, because this suite launches it",
            DiscoveryError::NotFound(brand).describe(search),
            brand.label()
        ),
        Err(error) => panic!("{}: {error}", error.describe(search)),
    }
}

/// Brave is optional on a host: GitHub's `ubuntu-26.04` runner installs Chrome
/// but not Brave. Only a genuinely absent Brave is skipped, and the reason is
/// printed. CI runs the discovery test with `--nocapture` so this line is
/// visible in the hosted log; without Brave it says `SKIP`, never tested.
/// An installed Brave that cannot be discovered still fails.
fn check_optional_browser(brand: Brand, search: &Search) {
    match check_installed(brand, search) {
        Ok(Some(_)) => {}
        Ok(None) => println!(
            "chromium_tests: SKIP {} discovery (not installed; not tested): {}",
            brand.label(),
            DiscoveryError::NotFound(brand).describe(search)
        ),
        Err(error) => panic!("{}: {error}", error.describe(search)),
    }
}

#[test]
fn chrome_is_discovered_on_this_host() {
    check_required_browser(Brand::Chrome, &Search::from_environment());
}

#[test]
fn brave_is_discovered_when_installed() {
    check_optional_browser(Brand::Brave, &Search::from_environment());
}

/// Writes an executable stub that answers `--version` with `line`.
fn stub(dir: &Path, name: &str, line: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, format!("#!/bin/sh\necho '{line}'\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

/// The skip decision is deterministic and does not depend on this host.
#[test]
fn the_skip_decision_separates_an_absent_browser_from_a_broken_one() {
    // Chrome and Brave installed: both are discovered through one code path.
    let both = common::temp_root("chromium-both");
    stub(&both, "google-chrome", "Google Chrome 1.2.3.4");
    stub(&both, "brave-browser", "Brave Browser 1.2.3.4");
    let search = Search::new(vec![both.clone()]);
    assert!(check_installed(Brand::Chrome, &search).unwrap().is_some());
    assert!(check_installed(Brand::Brave, &search).unwrap().is_some());

    // Chrome only: Brave is absent, the one case that may skip. Chrome still runs.
    let chrome_only = common::temp_root("chromium-chrome-only");
    stub(&chrome_only, "google-chrome", "Google Chrome 1.2.3.4");
    let search = Search::new(vec![chrome_only.clone()]);
    assert!(check_installed(Brand::Chrome, &search).unwrap().is_some());
    assert!(check_installed(Brand::Brave, &search).unwrap().is_none());

    // Brave only: Chrome is absent, which its test turns into a failure.
    let brave_only = common::temp_root("chromium-brave-only");
    stub(&brave_only, "brave-browser", "Brave Browser 1.2.3.4");
    let search = Search::new(vec![brave_only.clone()]);
    assert!(check_installed(Brand::Brave, &search).unwrap().is_some());
    assert!(check_installed(Brand::Chrome, &search).unwrap().is_none());

    // Neither browser: both are absent, which is never a passing host.
    let empty = common::temp_root("chromium-neither");
    let search = Search::new(vec![empty.clone()]);
    assert!(check_installed(Brand::Chrome, &search).unwrap().is_none());
    assert!(check_installed(Brand::Brave, &search).unwrap().is_none());

    // The same two results drive the test bodies: the optional check prints a
    // skip reason and returns, the required check panics.
    check_optional_browser(Brand::Brave, &Search::new(vec![chrome_only.clone()]));
    for absent in [&brave_only, &empty] {
        assert!(
            std::panic::catch_unwind(|| {
                check_required_browser(Brand::Chrome, &Search::new(vec![absent.clone()]))
            })
            .is_err(),
            "a host without Chrome must fail, not pass"
        );
    }

    for dir in [both, chrome_only, brave_only, empty] {
        let _ = fs::remove_dir_all(dir);
    }
}

/// An installed browser with the wrong identity is a failure, never a skip.
#[test]
fn a_misreported_browser_is_a_failure_not_a_skip() {
    let dir = common::temp_root("chromium-swapped");
    stub(&dir, "google-chrome", "Brave Browser 1.2.3.4");
    stub(&dir, "brave-browser", "Google Chrome 1.2.3.4");
    let search = Search::new(vec![dir.clone()]);

    assert!(
        matches!(
            check_installed(Brand::Chrome, &search),
            Err(DiscoveryError::WrongBrowser { .. })
        ),
        "a Chrome path that reports Brave must fail, not skip"
    );
    assert!(
        matches!(
            check_installed(Brand::Brave, &search),
            Err(DiscoveryError::WrongBrowser { .. })
        ),
        "a Brave path that reports Chrome must fail, not skip"
    );

    let _ = fs::remove_dir_all(dir);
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
