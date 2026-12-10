//! Profile storage: deterministic directories for per-application website data.
//!
//! A profile is identified by a UUID and owned by exactly one application
//! (`applications.profile_id` is the single source of the relationship). This
//! module owns the filesystem side only: path derivation, creation, inspection
//! and validity. It never starts a browser engine, never writes engine files and
//! never deletes a profile that might hold user data.
//!
//! ## Layout
//!
//! ```text
//! <data_dir>/profiles/
//!   └─ <profile-uuid>/           0700
//!        ├─ owner.json           0600
//!        ├─ webkit/              only when the WebKit adapter initialises it
//!        └─ chromium/            only when the Chromium adapter initialises it
//! ```
//!
//! Phase 2B.1 creates the profile root and `owner.json`; it deliberately does
//! not create `webkit/` or `chromium/`, because those are engine layouts and
//! creating them without an engine would be a claim NEXUS cannot back.

use std::fs;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{NexusError, Result};
use crate::models::app::BrowserEngine;
use crate::models::profile::Profile;

/// Metadata file written by NEXUS into every profile it creates.
pub const OWNER_FILE: &str = "owner.json";
/// Version of the owner-file format, not of the schema.
pub const OWNER_SCHEMA: u32 = 1;

/// Identity written into a profile root when NEXUS creates it.
///
/// The file is the only way to tell "a directory NEXUS made" from "a directory
/// that happens to sit at the expected path". Without it, a mistaken
/// `--user-data-dir` or a restored backup could be adopted and written into.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileOwner {
    pub schema: u32,
    pub app_id: Uuid,
    pub profile_id: Uuid,
    pub engine: BrowserEngine,
    pub created_by: String,
}

impl ProfileOwner {
    /// Owner record for a freshly created profile.
    pub fn new(app_id: Uuid, profile_id: Uuid, engine: BrowserEngine) -> Self {
        Self {
            schema: OWNER_SCHEMA,
            app_id,
            profile_id,
            engine,
            created_by: format!("nexus/{}", env!("CARGO_PKG_VERSION")),
        }
    }
}

/// What is actually on disk at a profile path.
///
/// `Unavailable` is deliberately distinct from `Corrupt`: the first is an I/O
/// problem (permissions, a full disk) and may be transient, the second is data
/// that does not describe this application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileState {
    /// No directory at the derived path.
    Missing,
    /// Directory exists, is empty, and has no owner file. This is what a crash
    /// between `mkdir` and the owner write leaves behind, so it is adoptable.
    Empty,
    /// Owner file present and consistent with the expected identity.
    Valid(ProfileOwner),
    /// Directory holds data NEXUS did not create.
    Foreign,
    /// Owner file present but unreadable as NEXUS metadata, or it names another
    /// application/profile, or the path is not a plain directory.
    Corrupt(String),
    /// The directory exists but could not be inspected.
    Unavailable(String),
}

/// A validated profile directory path derived from a profile UUID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileLayout {
    root: PathBuf,
}

impl ProfileLayout {
    /// Builds the layout for `profile_id` under `profiles_root`.
    ///
    /// The root must be absolute and must not contain `.` or `..` components,
    /// so a path from configuration can never escape its parent.
    pub fn new(profiles_root: &Path, profile_id: Uuid) -> Result<Self> {
        validate_root(profiles_root)?;
        Ok(Self {
            root: profiles_root.join(profile_id.to_string()),
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn owner_file(&self) -> PathBuf {
        self.root.join(OWNER_FILE)
    }

    /// Engine-specific directory, created by the engine adapter, never here.
    pub fn engine_dir(&self, engine: BrowserEngine) -> Result<PathBuf> {
        match engine {
            BrowserEngine::WebKit => Ok(self.root.join("webkit")),
            BrowserEngine::Chromium => Ok(self.root.join("chromium")),
            BrowserEngine::Auto => Err(NexusError::Profile(
                "automatic engine has no profile layout until it is resolved".into(),
            )),
        }
    }
}

/// Filesystem operations for the profiles directory.
#[derive(Debug, Clone)]
pub struct ProfileStore {
    root: PathBuf,
}

impl ProfileStore {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn layout(&self, profile_id: Uuid) -> Result<ProfileLayout> {
        ProfileLayout::new(&self.root, profile_id)
    }

    /// Inspects a profile without modifying it.
    pub fn inspect(&self, profile_id: Uuid) -> Result<ProfileState> {
        let layout = self.layout(profile_id)?;
        match fs::symlink_metadata(layout.root()) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(ProfileState::Missing),
            Err(error) => Ok(ProfileState::Unavailable(error.to_string())),
            Ok(metadata) if metadata.file_type().is_symlink() => Ok(ProfileState::Corrupt(
                "profile path is a symbolic link".into(),
            )),
            Ok(metadata) if !metadata.is_dir() => Ok(ProfileState::Corrupt(
                "profile path is not a directory".into(),
            )),
            Ok(_) => self.inspect_directory(&layout, profile_id),
        }
    }

    fn inspect_directory(&self, layout: &ProfileLayout, profile_id: Uuid) -> Result<ProfileState> {
        match fs::read_to_string(layout.owner_file()) {
            Ok(text) => match serde_json::from_str::<ProfileOwner>(&text) {
                Ok(owner) if owner.profile_id != profile_id => Ok(ProfileState::Corrupt(format!(
                    "owner file names profile {}, expected {profile_id}",
                    owner.profile_id
                ))),
                Ok(owner) if owner.schema != OWNER_SCHEMA => Ok(ProfileState::Corrupt(format!(
                    "owner file schema {} is not {OWNER_SCHEMA}",
                    owner.schema
                ))),
                Ok(owner) => Ok(ProfileState::Valid(owner)),
                Err(error) => Ok(ProfileState::Corrupt(format!(
                    "unreadable owner file: {error}"
                ))),
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Ok(self.inspect_without_owner(layout))
            }
            Err(error) => Ok(ProfileState::Unavailable(format!(
                "cannot read {}: {error}",
                layout.owner_file().display()
            ))),
        }
    }

    fn inspect_without_owner(&self, layout: &ProfileLayout) -> ProfileState {
        match fs::read_dir(layout.root()) {
            Err(error) => ProfileState::Unavailable(format!(
                "cannot list {}: {error}",
                layout.root().display()
            )),
            Ok(entries) => match entries.take(1).next() {
                // An empty directory is a half-finished creation, not a profile.
                None => ProfileState::Empty,
                Some(_) => ProfileState::Foreign,
            },
        }
    }

    /// Creates the profile directory and its owner file.
    ///
    /// Existing profiles are never replaced:
    ///
    /// * `Missing` → create directory (0700) and owner file (0600);
    /// * `Empty` → adopt by writing the owner file (a crash leaves this state);
    /// * `Valid` with the same identity → idempotent success;
    /// * `Valid` with another identity, `Foreign`, `Corrupt` → error, untouched.
    pub fn create(&self, owner: &ProfileOwner) -> Result<ProfileLayout> {
        let layout = self.layout(owner.profile_id)?;
        match self.inspect(owner.profile_id)? {
            ProfileState::Missing => {
                fs::create_dir_all(layout.root()).map_err(|error| {
                    NexusError::Profile(format!(
                        "cannot create {}: {error}",
                        layout.root().display()
                    ))
                })?;
                set_mode(layout.root(), 0o700)?;
            }
            ProfileState::Empty => {}
            ProfileState::Valid(existing) if existing == *owner => return Ok(layout),
            ProfileState::Valid(existing) => {
                return Err(NexusError::Profile(format!(
                    "{} already belongs to application {} (profile {}), not {}",
                    layout.root().display(),
                    existing.app_id,
                    existing.profile_id,
                    owner.app_id
                )))
            }
            ProfileState::Foreign => {
                return Err(NexusError::Profile(format!(
                    "{} is not empty and was not created by NEXUS; refusing to use it",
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

        write_owner(&layout, owner)?;
        Ok(layout)
    }

    /// Checks that a stored profile record still describes the derived path.
    ///
    /// The database is not trusted input: a row whose `storage_path` points
    /// somewhere else would otherwise make NEXUS write outside the profiles
    /// directory.
    pub fn verify_record(&self, profile: &Profile) -> Result<ProfileLayout> {
        let expected = self.layout(profile.id)?;
        let recorded = Path::new(&profile.storage_path);
        if !recorded.is_absolute() {
            return Err(NexusError::Profile(format!(
                "profile {} has a relative storage path: {}",
                profile.id, profile.storage_path
            )));
        }
        if has_unsafe_components(recorded) {
            return Err(NexusError::Profile(format!(
                "profile {} has an unsafe storage path: {}",
                profile.id, profile.storage_path
            )));
        }
        if recorded != expected.root() {
            return Err(NexusError::Profile(format!(
                "profile {} is recorded at {} but belongs at {}",
                profile.id,
                recorded.display(),
                expected.root().display()
            )));
        }
        Ok(expected)
    }

    /// Removes a directory this process has just created for a failed insert.
    ///
    /// Refuses to touch anything that holds more than the owner file, so a
    /// rollback can never destroy data. This is not the profile deletion
    /// feature; that operation does not exist yet.
    pub fn discard_new(&self, layout: &ProfileLayout) -> Result<()> {
        if !layout.root().exists() {
            return Ok(());
        }
        let entries = fs::read_dir(layout.root())
            .map_err(|error| NexusError::Profile(format!("cannot list profile: {error}")))?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|error| NexusError::Profile(format!("cannot list profile: {error}")))?;
        let only_owner = entries.len() == 1
            && entries[0]
                .file_name()
                .to_str()
                .map(|name| name == OWNER_FILE)
                .unwrap_or(false);
        if !only_owner && !entries.is_empty() {
            return Err(NexusError::Profile(format!(
                "refusing to remove {}: it contains data",
                layout.root().display()
            )));
        }
        fs::remove_dir_all(layout.root()).map_err(|error| {
            NexusError::Profile(format!(
                "cannot remove {}: {error}",
                layout.root().display()
            ))
        })
    }
}

fn validate_root(root: &Path) -> Result<()> {
    if !root.is_absolute() {
        return Err(NexusError::Profile(format!(
            "profiles directory must be absolute: {}",
            root.display()
        )));
    }
    if has_unsafe_components(root) {
        return Err(NexusError::Profile(format!(
            "profiles directory contains unsafe components: {}",
            root.display()
        )));
    }
    Ok(())
}

fn has_unsafe_components(path: &Path) -> bool {
    // `Path::components` normalises `.` away, so the textual check is required
    // to reject `/tmp/./profiles` as well as `/tmp/../etc`.
    let textual = path
        .to_string_lossy()
        .split(std::path::MAIN_SEPARATOR)
        .any(|part| part == "." || part == "..");
    textual
        || path
            .components()
            .any(|component| matches!(component, Component::ParentDir | Component::Prefix(_)))
}

fn write_owner(layout: &ProfileLayout, owner: &ProfileOwner) -> Result<()> {
    let text = serde_json::to_string_pretty(owner)
        .map_err(|error| NexusError::Profile(format!("cannot serialise owner file: {error}")))?;
    let temporary = layout.root().join("owner.json.tmp");
    fs::write(&temporary, text)
        .map_err(|error| NexusError::Profile(format!("cannot write owner file: {error}")))?;
    set_mode(&temporary, 0o600)?;
    fs::rename(&temporary, layout.owner_file())
        .map_err(|error| NexusError::Profile(format!("cannot install owner file: {error}")))?;
    Ok(())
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

    fn store(label: &str) -> (ProfileStore, PathBuf) {
        let root = std::env::temp_dir().join(format!("nexus-profiles-{label}-{}", Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        (ProfileStore::new(root.clone()), root)
    }

    #[test]
    fn paths_are_stable_and_derived_from_the_uuid() {
        let (store, root) = store("layout");
        let id = Uuid::new_v4();
        let first = store.layout(id).unwrap();
        let second = store.layout(id).unwrap();
        assert_eq!(first.root(), second.root());
        assert_eq!(first.root(), root.join(id.to_string()));
        assert_eq!(first.owner_file(), first.root().join(OWNER_FILE));
        assert_eq!(
            first.engine_dir(BrowserEngine::WebKit).unwrap(),
            first.root().join("webkit")
        );
        assert_eq!(
            first.engine_dir(BrowserEngine::Chromium).unwrap(),
            first.root().join("chromium")
        );
        assert!(first.engine_dir(BrowserEngine::Auto).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn relative_and_traversing_roots_are_rejected() {
        assert!(ProfileLayout::new(Path::new("relative/profiles"), Uuid::new_v4()).is_err());
        assert!(ProfileLayout::new(Path::new("/tmp/../etc"), Uuid::new_v4()).is_err());
        assert!(ProfileLayout::new(Path::new("/tmp/./profiles"), Uuid::new_v4()).is_err());
        assert!(ProfileLayout::new(Path::new("/tmp/profiles"), Uuid::new_v4()).is_ok());
    }

    #[test]
    fn create_writes_an_owner_file_and_restrictive_modes() {
        let (store, root) = store("create");
        let owner = ProfileOwner::new(Uuid::new_v4(), Uuid::new_v4(), BrowserEngine::WebKit);
        let layout = store.create(&owner).unwrap();

        assert_eq!(
            store.inspect(owner.profile_id).unwrap(),
            ProfileState::Valid(owner.clone())
        );
        assert!(layout.owner_file().is_file());

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let dir = fs::metadata(layout.root()).unwrap().permissions().mode() & 0o777;
            let file = fs::metadata(layout.owner_file())
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(dir, 0o700, "profile directory must not be world-readable");
            assert_eq!(file, 0o600, "owner file must not be world-readable");
        }

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn create_is_idempotent_for_the_same_owner() {
        let (store, root) = store("idempotent");
        let owner = ProfileOwner::new(Uuid::new_v4(), Uuid::new_v4(), BrowserEngine::Auto);
        store.create(&owner).unwrap();
        store.create(&owner).unwrap();
        assert_eq!(
            store.inspect(owner.profile_id).unwrap(),
            ProfileState::Valid(owner)
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn empty_and_missing_profiles_are_distinguished_and_adoptable() {
        let (store, root) = store("empty");
        let id = Uuid::new_v4();
        assert_eq!(store.inspect(id).unwrap(), ProfileState::Missing);

        // A crash between mkdir and the owner write leaves exactly this.
        fs::create_dir(store.layout(id).unwrap().root()).unwrap();
        assert_eq!(store.inspect(id).unwrap(), ProfileState::Empty);

        let owner = ProfileOwner::new(Uuid::new_v4(), id, BrowserEngine::WebKit);
        store.create(&owner).unwrap();
        assert_eq!(store.inspect(id).unwrap(), ProfileState::Valid(owner));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn foreign_directories_are_never_taken_over() {
        let (store, root) = store("foreign");
        let id = Uuid::new_v4();
        let layout = store.layout(id).unwrap();
        fs::create_dir_all(layout.root()).unwrap();
        fs::write(layout.root().join("Cookies"), b"not ours").unwrap();

        assert_eq!(store.inspect(id).unwrap(), ProfileState::Foreign);
        let owner = ProfileOwner::new(Uuid::new_v4(), id, BrowserEngine::Chromium);
        let error = store.create(&owner).unwrap_err();
        assert!(matches!(error, NexusError::Profile(_)));
        assert!(
            layout.root().join("Cookies").is_file(),
            "foreign data must survive"
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_corrupt_owner_file_is_reported_and_not_overwritten() {
        let (store, root) = store("corrupt");
        let id = Uuid::new_v4();
        let layout = store.layout(id).unwrap();
        fs::create_dir_all(layout.root()).unwrap();
        fs::write(layout.owner_file(), b"{ not json").unwrap();

        assert!(matches!(
            store.inspect(id).unwrap(),
            ProfileState::Corrupt(_)
        ));
        let owner = ProfileOwner::new(Uuid::new_v4(), id, BrowserEngine::WebKit);
        assert!(store.create(&owner).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn owner_file_naming_another_profile_is_corrupt() {
        let (store, root) = store("mismatch");
        let id = Uuid::new_v4();
        let other = ProfileOwner::new(Uuid::new_v4(), Uuid::new_v4(), BrowserEngine::WebKit);
        let layout = store.layout(id).unwrap();
        fs::create_dir_all(layout.root()).unwrap();
        fs::write(layout.owner_file(), serde_json::to_string(&other).unwrap()).unwrap();

        match store.inspect(id).unwrap() {
            ProfileState::Corrupt(reason) => assert!(reason.contains("owner file names profile")),
            other => panic!("expected Corrupt, got {other:?}"),
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn an_owned_profile_is_not_reassigned_to_another_application() {
        let (store, root) = store("reassign");
        let profile_id = Uuid::new_v4();
        let first = ProfileOwner::new(Uuid::new_v4(), profile_id, BrowserEngine::WebKit);
        store.create(&first).unwrap();

        // A second application trying to take over the same profile directory.
        let second = ProfileOwner::new(Uuid::new_v4(), profile_id, BrowserEngine::WebKit);
        let error = store.create(&second).unwrap_err();
        assert!(matches!(error, NexusError::Profile(_)));

        // The owner is unchanged and nothing was written.
        assert_eq!(
            store.inspect(profile_id).unwrap(),
            ProfileState::Valid(first)
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn stored_paths_that_escape_the_profiles_directory_are_rejected() {
        let (store, root) = store("verify");
        let id = Uuid::new_v4();
        let mut profile = Profile {
            id,
            engine: BrowserEngine::WebKit,
            storage_path: store
                .layout(id)
                .unwrap()
                .root()
                .to_string_lossy()
                .into_owned(),
            created_at: "2026-12-10T00:00:00Z".into(),
        };
        assert!(store.verify_record(&profile).is_ok());

        profile.storage_path = "/etc".into();
        assert!(store.verify_record(&profile).is_err());

        profile.storage_path = "profiles/x".into();
        assert!(store.verify_record(&profile).is_err());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn discard_new_refuses_to_remove_profile_data() {
        let (store, root) = store("discard");
        let id = Uuid::new_v4();
        let owner = ProfileOwner::new(Uuid::new_v4(), id, BrowserEngine::WebKit);
        let layout = store.create(&owner).unwrap();

        // Only the owner file: a fresh, empty profile is removable.
        store.discard_new(&layout).unwrap();
        assert!(!layout.root().exists());

        // A profile with engine data is not.
        let layout = store.create(&owner).unwrap();
        fs::write(layout.root().join("Cookies"), b"data").unwrap();
        assert!(store.discard_new(&layout).is_err());
        assert!(layout.root().exists());

        fs::remove_dir_all(root).unwrap();
    }
}
