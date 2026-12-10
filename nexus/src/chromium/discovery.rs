//! Discovery of installed Chrome and Brave executables.
//!
//! NEXUS only uses browsers that are already installed. Discovery is
//! deterministic: it looks at `PATH` first and then at the distribution paths,
//! resolves the executable to its canonical path, and asks the browser for its
//! version with a bounded subprocess. Nothing is downloaded or installed, and no
//! path ever comes from a URL or a web page.
//!
//! The launch path and the canonical path are both kept. Ubuntu ships
//! `/usr/bin/google-chrome` and `/usr/bin/brave-browser` as shell wrappers around
//! `/opt/google/chrome/chrome` and `/opt/brave.com/brave/brave`; the wrapper is
//! the supported entry point (it sets `CHROME_WRAPPER`), so NEXUS launches it and
//! uses the canonical path only for reporting.

use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use crate::chromium::exec;
use crate::chromium::Brand;

/// An installed browser NEXUS can launch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledBrowser {
    pub brand: Brand,
    /// The path NEXUS launches; may be a wrapper script.
    pub executable: PathBuf,
    /// The resolved target of the executable.
    pub canonical: PathBuf,
    /// Version as reported by `--version`.
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DiscoveryError {
    #[error("{brand} was not found; install it or choose an installed browser", brand = .0.label())]
    NotFound(Brand),

    #[error("no supported browser was found ({details})")]
    NoneAvailable { details: String },

    #[error("'{}' cannot be used: {reason}", path.display())]
    NotExecutable { path: PathBuf, reason: String },

    #[error("'{}' did not report a usable version: {reason}", path.display())]
    VersionFailed { path: PathBuf, reason: String },

    #[error("'{}' reports itself as {reported}, not {}", path.display(), brand.label())]
    WrongBrowser {
        path: PathBuf,
        brand: Brand,
        reported: String,
    },
}

/// Where to look for browsers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Search {
    /// Directories searched for the candidate executable names.
    pub dirs: Vec<PathBuf>,
    /// Exact paths tried after the directories.
    pub extra_paths: Vec<PathBuf>,
}

impl Search {
    /// The process environment: every `PATH` entry, then distribution paths.
    ///
    /// The extra locations exist because a desktop session launched from a menu
    /// does not always inherit a `PATH` that contains `/snap/bin`.
    pub fn from_environment() -> Self {
        let mut dirs = Vec::new();
        if let Some(path) = std::env::var_os("PATH") {
            dirs.extend(std::env::split_paths(&path));
        }
        for extra in ["/usr/bin", "/usr/local/bin", "/snap/bin"] {
            let path = PathBuf::from(extra);
            if !dirs.contains(&path) {
                dirs.push(path);
            }
        }
        Self {
            dirs,
            extra_paths: Brand::ALL
                .iter()
                .flat_map(|brand| brand.absolute_paths().iter().map(PathBuf::from))
                .collect(),
        }
    }

    /// A search limited to `dirs`, with no distribution fallbacks. Tests use
    /// this so an installed browser on the host cannot leak into them.
    pub fn new(dirs: Vec<PathBuf>) -> Self {
        Self {
            dirs,
            extra_paths: Vec::new(),
        }
    }

    /// Candidate paths for `brand`, in preference order.
    fn candidates(&self, brand: Brand) -> Vec<PathBuf> {
        let mut paths = Vec::new();
        for name in brand.executable_names() {
            for dir in &self.dirs {
                let candidate = dir.join(name);
                if !paths.contains(&candidate) {
                    paths.push(candidate);
                }
            }
        }
        for absolute in brand.absolute_paths() {
            let path = PathBuf::from(absolute);
            if self.extra_paths.contains(&path) && !paths.contains(&path) {
                paths.push(path);
            }
        }
        paths
    }

    fn describe(&self) -> String {
        self.dirs
            .iter()
            .chain(self.extra_paths.iter())
            .map(|path| path.display().to_string())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// What a browser reported about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    /// The version number, for example `158.0.8127.107`.
    pub version: String,
    /// The product named in the output; `None` when it is neither supported
    /// product (for example a plain Chromium build).
    pub product: Option<Brand>,
}

/// Discovers `brand`, returning the first usable installation.
///
/// A candidate that exists but is unusable (`NotExecutable`, `VersionFailed`,
/// `WrongBrowser`) is remembered and reported if no later candidate works, so
/// the reason is actionable instead of a bare "not found".
pub fn discover_in(brand: Brand, search: &Search) -> Result<InstalledBrowser, DiscoveryError> {
    let mut first_problem: Option<DiscoveryError> = None;

    for candidate in search.candidates(brand) {
        let metadata = match std::fs::metadata(&candidate) {
            Ok(metadata) => metadata,
            Err(_) => continue,
        };
        if !metadata.is_file() {
            first_problem.get_or_insert_with(|| DiscoveryError::NotExecutable {
                path: candidate.clone(),
                reason: "not a regular file".into(),
            });
            continue;
        }
        if metadata.permissions().mode() & 0o111 == 0 {
            first_problem.get_or_insert_with(|| DiscoveryError::NotExecutable {
                path: candidate.clone(),
                reason: "not executable".into(),
            });
            continue;
        }
        let canonical = match std::fs::canonicalize(&candidate) {
            Ok(path) => path,
            Err(error) => {
                first_problem.get_or_insert_with(|| DiscoveryError::NotExecutable {
                    path: candidate.clone(),
                    reason: format!("cannot resolve: {error}"),
                });
                continue;
            }
        };

        match probe(&candidate) {
            Ok(reported) if reported.product == Some(brand) => {
                return Ok(InstalledBrowser {
                    brand,
                    executable: candidate,
                    canonical,
                    version: reported.version,
                });
            }
            Ok(reported) => {
                first_problem.get_or_insert_with(|| DiscoveryError::WrongBrowser {
                    path: candidate.clone(),
                    brand,
                    reported: reported.version,
                });
                continue;
            }
            Err(error) => {
                first_problem.get_or_insert(error);
                continue;
            }
        }
    }

    Err(first_problem.unwrap_or(DiscoveryError::NotFound(brand)))
}

/// Discovers the default browser: Chrome, then Brave.
///
/// This is the deterministic selection policy when both are installed. It is
/// used once, when a profile has no recorded browser yet; after that the record
/// in the profile decides, so a later install of Chrome cannot move an existing
/// Brave application.
pub fn discover_default_in(search: &Search) -> Result<InstalledBrowser, DiscoveryError> {
    match discover_in(Brand::Chrome, search) {
        Ok(browser) => Ok(browser),
        Err(chrome_error) => match discover_in(Brand::Brave, search) {
            Ok(browser) => Ok(browser),
            Err(brave_error) => Err(DiscoveryError::NoneAvailable {
                details: format!("Google Chrome: {chrome_error}; Brave Browser: {brave_error}"),
            }),
        },
    }
}

/// Checks a browser recorded earlier, without switching to another one.
pub fn verify_recorded(
    brand: Brand,
    executable: &Path,
) -> Result<InstalledBrowser, DiscoveryError> {
    let metadata = std::fs::metadata(executable).map_err(|error| DiscoveryError::NotExecutable {
        path: executable.to_path_buf(),
        reason: format!(
            "the recorded {brand} executable is missing ({error}); NEXUS does not switch browsers automatically",
            brand = brand.label()
        ),
    })?;
    if !metadata.is_file() || metadata.permissions().mode() & 0o111 == 0 {
        return Err(DiscoveryError::NotExecutable {
            path: executable.to_path_buf(),
            reason: "the recorded executable is not executable".into(),
        });
    }
    let canonical =
        std::fs::canonicalize(executable).map_err(|error| DiscoveryError::NotExecutable {
            path: executable.to_path_buf(),
            reason: format!("cannot resolve: {error}"),
        })?;
    let reported = probe(executable).map_err(|error| DiscoveryError::VersionFailed {
        path: executable.to_path_buf(),
        reason: error.to_string(),
    })?;
    if reported.product != Some(brand) {
        return Err(DiscoveryError::WrongBrowser {
            path: executable.to_path_buf(),
            brand,
            reported: reported.version,
        });
    }
    Ok(InstalledBrowser {
        brand,
        executable: executable.to_path_buf(),
        canonical,
        version: reported.version,
    })
}

/// Asks the browser for its version. Bounded; never runs a shell.
pub fn probe(executable: &Path) -> Result<Probe, DiscoveryError> {
    let output = exec::run(
        executable,
        &[OsString::from("--version")],
        exec::TOOL_TIMEOUT,
    )
    .map_err(|error| DiscoveryError::VersionFailed {
        path: executable.to_path_buf(),
        reason: error.to_string(),
    })?;
    let text = if output.stdout.trim().is_empty() {
        output.stderr
    } else {
        output.stdout
    };
    let version = parse_version(&text).ok_or_else(|| DiscoveryError::VersionFailed {
        path: executable.to_path_buf(),
        reason: format!("no version number in {text:?}"),
    })?;
    Ok(Probe {
        product: brand_of_version(&text),
        version,
    })
}

/// Extracts the version number from `--version` output.
///
/// Chrome prints `Google Chrome 158.0.8127.107`; Brave prints
/// `Brave Browser 158.1.100.62`. The version is the last whitespace-separated
/// token made only of digits and dots.
pub fn parse_version(text: &str) -> Option<String> {
    let line = text.lines().find(|line| !line.trim().is_empty())?;
    let token = line.split_whitespace().rev().find(|token| {
        token.chars().all(|c| c.is_ascii_digit() || c == '.') && token.contains('.')
    })?;
    if token.starts_with('.') || token.ends_with('.') {
        return None;
    }
    Some(token.to_string())
}

/// Which browser a version string describes.
///
/// Chromium itself is intentionally not mapped to either brand: only the two
/// supported products may own a profile.
pub fn brand_of_version(text: &str) -> Option<Brand> {
    let lower = text.to_lowercase();
    if lower.contains("brave") {
        Some(Brand::Brave)
    } else if lower.contains("chrome") && !lower.contains("chromium") {
        Some(Brand::Chrome)
    } else {
        None
    }
}

impl DiscoveryError {
    /// A multi-line, actionable description for the UI.
    pub fn describe(&self, search: &Search) -> String {
        let searched = search.describe();
        match self {
            DiscoveryError::NotFound(brand) => format!(
                "{} is not installed. NEXUS does not install browsers; install {} or add it to PATH (searched {searched}).",
                brand.label(),
                brand.label(),
            ),
            DiscoveryError::NoneAvailable { details } => format!(
                "No supported browser is installed. {details}. NEXUS does not install browsers; \
                 install Google Chrome or Brave Browser, or add one to PATH (searched {searched})."
            ),
            other => other.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(label: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("nexus-discovery-{label}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn script(dir: &Path, name: &str, body: &str, executable: bool) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        let mode = if executable { 0o755 } else { 0o644 };
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
        path
    }

    #[test]
    fn versions_are_parsed_from_real_output_shape() {
        assert_eq!(
            parse_version("Google Chrome 158.0.8127.107 \n").as_deref(),
            Some("158.0.8127.107")
        );
        assert_eq!(
            parse_version("Brave Browser 158.1.100.62\n").as_deref(),
            Some("158.1.100.62")
        );
        assert_eq!(parse_version("garbage\n"), None);
        assert_eq!(parse_version(""), None);
    }

    #[test]
    fn brands_are_identified_by_product_name() {
        assert_eq!(
            brand_of_version("Google Chrome 158.0.8127.107"),
            Some(Brand::Chrome)
        );
        assert_eq!(
            brand_of_version("Brave Browser 158.1.100.62"),
            Some(Brand::Brave)
        );
        assert_eq!(brand_of_version("Chromium 140.0.0.0"), None);
        assert_eq!(brand_of_version("Something 1.0.0"), None);
    }

    #[test]
    fn a_wrapper_script_is_resolved_and_launched_as_found() {
        let dir = temp_dir("wrapper");
        let path = script(
            &dir,
            "google-chrome",
            "echo 'Google Chrome 999.1.2.3'",
            true,
        );
        let found = discover_in(Brand::Chrome, &Search::new(vec![dir.clone()])).unwrap();
        assert_eq!(found.executable, path);
        assert_eq!(found.canonical, std::fs::canonicalize(&path).unwrap());
        assert_eq!(found.version, "999.1.2.3");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_missing_browser_is_reported_as_missing() {
        let dir = temp_dir("missing");
        let error = discover_in(Brand::Brave, &Search::new(vec![dir.clone()])).unwrap_err();
        assert_eq!(error, DiscoveryError::NotFound(Brand::Brave));
        assert!(error
            .describe(&Search::new(vec![dir.clone()]))
            .contains("not installed"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_non_executable_file_is_reported_and_not_used() {
        let dir = temp_dir("not-executable");
        script(&dir, "google-chrome", "echo 'Google Chrome 1.2.3'", false);
        let error = discover_in(Brand::Chrome, &Search::new(vec![dir.clone()])).unwrap_err();
        match error {
            DiscoveryError::NotExecutable { reason, .. } => {
                assert!(reason.contains("not executable"))
            }
            other => panic!("expected NotExecutable, got {other:?}"),
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_executable_that_cannot_report_a_version_is_rejected() {
        let dir = temp_dir("bad-version");
        script(&dir, "google-chrome", "exit 1", true);
        let error = discover_in(Brand::Chrome, &Search::new(vec![dir.clone()])).unwrap_err();
        assert!(matches!(error, DiscoveryError::VersionFailed { .. }));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_wrong_browser_product_is_not_accepted_under_the_other_name() {
        let dir = temp_dir("wrong-brand");
        script(
            &dir,
            "google-chrome",
            "echo 'Brave Browser 158.1.100.62'",
            true,
        );
        let error = discover_in(Brand::Chrome, &Search::new(vec![dir.clone()])).unwrap_err();
        assert!(matches!(error, DiscoveryError::WrongBrowser { .. }));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_default_selection_prefers_chrome_then_brave() {
        let dir = temp_dir("default");
        // Only Brave is available.
        script(&dir, "brave-browser", "echo 'Brave Browser 7.0.0.1'", true);
        let search = Search::new(vec![dir.clone()]);
        assert_eq!(discover_default_in(&search).unwrap().brand, Brand::Brave);

        // Adding Chrome switches the default, deterministically.
        script(&dir, "google-chrome", "echo 'Google Chrome 8.0.0.1'", true);
        assert_eq!(discover_default_in(&search).unwrap().brand, Brand::Chrome);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_recorded_browser_is_verified_and_never_replaced() {
        let dir = temp_dir("recorded");
        let path = script(&dir, "brave-browser", "echo 'Brave Browser 5.4.3.2'", true);
        let verified = verify_recorded(Brand::Brave, &path).unwrap();
        assert_eq!(verified.version, "5.4.3.2");

        let error = verify_recorded(Brand::Brave, &dir.join("gone")).unwrap_err();
        match error {
            DiscoveryError::NotExecutable { reason, .. } => {
                assert!(reason.contains("does not switch browsers"));
            }
            other => panic!("expected NotExecutable, got {other:?}"),
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
