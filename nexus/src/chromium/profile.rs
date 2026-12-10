//! Chromium profile layout and the browser choice recorded for it.
//!
//! A Chromium profile uses the same profile root as any other engine
//! (`<profiles>/<profile-uuid>/`), with one engine directory inside it:
//!
//! ```text
//! <profiles>/<profile-uuid>/         0700, owner.json (written by ProfileStore)
//!   └─ chromium/                     0700, passed to --user-data-dir
//!        └─ browser.json             0600, which browser this profile belongs to
//! ```
//!
//! `browser.json` exists because `applications.engine` only records the engine
//! *family*: Chrome and Brave are both `chromium`, and a profile's website data
//! cannot move between them. Recording the choice once means a later launch uses
//! the same browser, and a browser that disappeared is reported as an error
//! instead of being silently replaced by the other one.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::chromium::Brand;
use crate::error::{NexusError, Result};
use crate::models::app::{timestamp_now, BrowserEngine};
use crate::models::profile::Profile;
use crate::profiles::{ProfileOwner, ProfileState, ProfileStore};

/// Directory name of the Chromium layout inside a profile root.
pub const ENGINE_DIR: &str = "chromium";
/// File recording the browser family that owns this profile.
pub const BROWSER_FILE: &str = "browser.json";
/// Version of the browser-record format, not of the database schema.
pub const BROWSER_SCHEMA: u32 = 1;
/// Chromium's own singleton marker inside the user-data directory.
pub const SINGLETON_LOCK: &str = "SingletonLock";

/// The browser a profile was last launched with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectedBrowser {
    pub schema: u32,
    pub brand: Brand,
    /// The executable NEXUS launched (possibly a wrapper script).
    pub executable: String,
    pub version: String,
    pub recorded_at: String,
}

/// A validated Chromium directory for one application profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChromiumProfile {
    root: PathBuf,
    user_data_dir: PathBuf,
}

impl ChromiumProfile {
    /// Derives the Chromium layout for `profile` and makes sure it is safe.
    ///
    /// The profile root is owned by [`ProfileStore`], which refuses foreign,
    /// corrupt and reassigned directories. This function only adds the engine
    /// directory, and never replaces a profile that already holds data.
    ///
    /// `Auto` is refused: the engine must be resolved before a profile is
    /// written, and silently treating `auto` as Chromium would point the browser
    /// at a directory no engine has claimed.
    pub fn prepare(store: &ProfileStore, app_id: Uuid, profile: &Profile) -> Result<Self> {
        if profile.engine != BrowserEngine::Chromium {
            return Err(NexusError::Profile(format!(
                "profile {} is not a Chromium profile (engine {})",
                profile.id,
                profile.engine.as_str()
            )));
        }

        let layout = store.verify_record(profile)?;
        match store.inspect(profile.id)? {
            ProfileState::Valid(owner) => {
                if owner.app_id != app_id {
                    return Err(NexusError::Profile(format!(
                        "{} belongs to application {}, not {app_id}",
                        layout.root().display(),
                        owner.app_id
                    )));
                }
                if owner.engine != profile.engine {
                    return Err(NexusError::Profile(format!(
                        "{} is owned by a {} profile but the application records {}",
                        layout.root().display(),
                        owner.engine.as_str(),
                        profile.engine.as_str()
                    )));
                }
            }
            ProfileState::Missing | ProfileState::Empty => {
                store.create(&ProfileOwner::new(app_id, profile.id, profile.engine))?;
                tracing::warn!(
                    profile = %profile.id,
                    "chromium profile storage was missing or incomplete; recreated empty"
                );
            }
            ProfileState::Foreign => {
                return Err(NexusError::Profile(format!(
                    "{} is not empty and was not created by NEXUS",
                    layout.root().display()
                )))
            }
            ProfileState::Corrupt(reason) => {
                return Err(NexusError::Profile(format!(
                    "{} is corrupt: {reason}",
                    layout.root().display()
                )))
            }
            ProfileState::Unavailable(reason) => {
                return Err(NexusError::Profile(format!(
                    "{} is unavailable: {reason}",
                    layout.root().display()
                )))
            }
        }

        let user_data_dir = layout.root().join(ENGINE_DIR);
        ensure_private_dir(&user_data_dir)?;
        Ok(Self {
            root: layout.root().to_path_buf(),
            user_data_dir,
        })
    }

    /// The directory passed to `--user-data-dir`.
    pub fn user_data_dir(&self) -> &Path {
        &self.user_data_dir
    }

    /// The profile root, for diagnostics. Never passed to the browser.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Reads the recorded browser, if any.
    ///
    /// A record that cannot be read is an error rather than `None`: treating it
    /// as "no choice yet" would let the next launch silently pick the other
    /// browser and point it at data it cannot read.
    pub fn selected(&self) -> Result<Option<SelectedBrowser>> {
        let path = self.user_data_dir.join(BROWSER_FILE);
        match fs::read_to_string(&path) {
            Ok(text) => {
                let record: SelectedBrowser = serde_json::from_str(&text).map_err(|error| {
                    NexusError::Profile(format!(
                        "cannot read the browser record in {}: {error}",
                        path.display()
                    ))
                })?;
                if record.schema != BROWSER_SCHEMA {
                    return Err(NexusError::Profile(format!(
                        "the browser record in {} has schema {}, expected {BROWSER_SCHEMA}",
                        path.display(),
                        record.schema
                    )));
                }
                Ok(Some(record))
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(NexusError::Profile(format!(
                "cannot read the browser record in {}: {error}",
                path.display()
            ))),
        }
    }

    /// Records which browser now owns this profile.
    ///
    /// Written atomically so an interrupted launch cannot leave a truncated
    /// record that the next launch would reject.
    pub fn record_selected(&self, brand: Brand, executable: &Path, version: &str) -> Result<()> {
        let record = SelectedBrowser {
            schema: BROWSER_SCHEMA,
            brand,
            executable: executable.to_string_lossy().into_owned(),
            version: version.to_string(),
            recorded_at: timestamp_now(),
        };
        let text = serde_json::to_string_pretty(&record).map_err(|error| {
            NexusError::Profile(format!("cannot serialise the browser record: {error}"))
        })?;
        let temporary = self.user_data_dir.join("browser.json.tmp");
        fs::write(&temporary, text).map_err(|error| {
            NexusError::Profile(format!("cannot write the browser record: {error}"))
        })?;
        set_mode(&temporary, 0o600)?;
        fs::rename(&temporary, self.user_data_dir.join(BROWSER_FILE)).map_err(|error| {
            NexusError::Profile(format!("cannot install the browser record: {error}"))
        })?;
        Ok(())
    }

    /// Chromium's singleton lock, if the browser left one behind.
    ///
    /// NEXUS reads this to tell a clean exit from an abrupt one and never
    /// deletes it while a process might own it.
    pub fn singleton_lock(&self) -> PathBuf {
        self.user_data_dir.join(SINGLETON_LOCK)
    }
}

fn ensure_private_dir(path: &Path) -> Result<()> {
    fs::create_dir_all(path).map_err(|error| {
        NexusError::Profile(format!("cannot create {}: {error}", path.display()))
    })?;
    set_mode(path, 0o700)
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).map_err(|error| {
        NexusError::Profile(format!(
            "cannot set mode {mode:o} on {}: {error}",
            path.display()
        ))
    })
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) -> Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A profile whose owner file already names `app_id`.
    fn setup(label: &str) -> (ProfileStore, PathBuf, Uuid, Profile) {
        let root = std::env::temp_dir().join(format!("nexus-chromium-{label}-{}", Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let store = ProfileStore::new(root.clone());
        let profile_id = Uuid::new_v4();
        let app_id = Uuid::new_v4();
        store
            .create(&ProfileOwner::new(
                app_id,
                profile_id,
                BrowserEngine::Chromium,
            ))
            .unwrap();
        let profile = Profile {
            id: profile_id,
            engine: BrowserEngine::Chromium,
            storage_path: store
                .layout(profile_id)
                .unwrap()
                .root()
                .to_string_lossy()
                .into_owned(),
            created_at: "2026-12-10T00:00:00Z".into(),
        };
        (store, root, app_id, profile)
    }

    #[test]
    fn prepare_creates_a_private_user_data_directory() {
        let (store, root, app_id, profile) = setup("prepare");
        let chromium = ChromiumProfile::prepare(&store, app_id, &profile).unwrap();

        assert_eq!(
            chromium.user_data_dir(),
            store.layout(profile.id).unwrap().root().join(ENGINE_DIR)
        );
        assert!(chromium.user_data_dir().is_dir());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(chromium.user_data_dir())
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o700);
        }

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn prepare_refuses_another_application_and_other_engines() {
        let (store, root, app_id, profile) = setup("foreign-app");
        ChromiumProfile::prepare(&store, app_id, &profile).unwrap();
        assert!(ChromiumProfile::prepare(&store, Uuid::new_v4(), &profile).is_err());

        let mut webkit = profile.clone();
        webkit.engine = BrowserEngine::WebKit;
        assert!(ChromiumProfile::prepare(&store, app_id, &webkit).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_browser_record_round_trips_and_is_private() {
        let (store, root, app_id, profile) = setup("record");
        let chromium = ChromiumProfile::prepare(&store, app_id, &profile).unwrap();
        assert_eq!(chromium.selected().unwrap(), None);

        chromium
            .record_selected(Brand::Brave, Path::new("/usr/bin/brave-browser"), "1.2.3")
            .unwrap();
        let record = chromium.selected().unwrap().unwrap();
        assert_eq!(record.brand, Brand::Brave);
        assert_eq!(record.executable, "/usr/bin/brave-browser");
        assert_eq!(record.version, "1.2.3");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(chromium.user_data_dir().join(BROWSER_FILE))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn an_unreadable_browser_record_is_an_error_not_an_empty_slot() {
        let (store, root, app_id, profile) = setup("bad-record");
        let chromium = ChromiumProfile::prepare(&store, app_id, &profile).unwrap();
        fs::write(chromium.user_data_dir().join(BROWSER_FILE), b"{ not json").unwrap();

        assert!(matches!(chromium.selected(), Err(NexusError::Profile(_))));
        fs::remove_dir_all(root).unwrap();
    }
}
