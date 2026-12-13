//! XDG paths and the user settings file.
//!
//! Data, configuration and cache live in separate directories so that clearing
//! the cache can never destroy application records.

use std::fs;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

use crate::error::{NexusError, Result};

/// Resolved locations for every file NEXUS owns.
#[derive(Debug, Clone)]
pub struct Paths {
    data_dir: PathBuf,
    config_dir: PathBuf,
    cache_dir: PathBuf,
}

impl Paths {
    /// Resolves the XDG directories. No filesystem changes are made here.
    pub fn discover() -> Result<Self> {
        let dirs = ProjectDirs::from("", "", "nexus").ok_or_else(|| {
            NexusError::Config("cannot determine XDG directories (is HOME set?)".into())
        })?;
        Ok(Self {
            data_dir: dirs.data_dir().to_path_buf(),
            config_dir: dirs.config_dir().to_path_buf(),
            cache_dir: dirs.cache_dir().to_path_buf(),
        })
    }

    /// Builds an explicit layout, used by tests to avoid touching the real home.
    pub fn rooted_at(data_dir: PathBuf, config_dir: PathBuf, cache_dir: PathBuf) -> Self {
        Self {
            data_dir,
            config_dir,
            cache_dir,
        }
    }

    /// Creates the directory layout. Existing directories are left untouched.
    pub fn ensure(&self) -> Result<()> {
        for dir in [
            self.data_dir(),
            self.config_dir(),
            self.cache_dir(),
            &self.profiles_dir(),
            &self.icons_dir(),
            &self.downloads_dir(),
            &self.logs_dir(),
        ] {
            fs::create_dir_all(dir).map_err(|error| {
                NexusError::Config(format!("cannot create {}: {error}", dir.display()))
            })?;
        }
        Ok(())
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn config_dir(&self) -> &Path {
        &self.config_dir
    }

    pub fn cache_dir(&self) -> &Path {
        &self.cache_dir
    }

    pub fn database_file(&self) -> PathBuf {
        self.data_dir.join("nexus.db")
    }

    pub fn profiles_dir(&self) -> PathBuf {
        self.data_dir.join("profiles")
    }

    pub fn icons_dir(&self) -> PathBuf {
        self.data_dir.join("icons")
    }

    pub fn downloads_dir(&self) -> PathBuf {
        self.data_dir.join("downloads")
    }

    /// Downloads of one application.
    ///
    /// The component is the stable internal application id, never a display
    /// name, URL or server-provided value. Keeping the rule here means the
    /// download capability itself never builds a path from an identifier.
    pub fn app_downloads_dir(&self, app_id: uuid::Uuid) -> PathBuf {
        self.downloads_dir().join(app_id.to_string())
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.data_dir.join("logs")
    }

    pub fn log_file(&self) -> PathBuf {
        self.logs_dir().join("nexus.log")
    }

    pub fn settings_file(&self) -> PathBuf {
        self.config_dir.join("settings.toml")
    }

    /// Path a future engine profile would use. Never created in Phase 1.
    pub fn profile_storage_path(&self, profile_id: uuid::Uuid) -> PathBuf {
        self.profiles_dir().join(profile_id.to_string())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum StartupBehavior {
    /// Do nothing at startup. The only behaviour Phase 1 implements.
    #[default]
    Nothing,
    /// Recorded intent only: reopening keep-alive apps is not implemented.
    ReopenKeepAlive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemePreference {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub startup: StartupBehavior,
    pub theme: ThemePreference,
    /// Tracing filter used at startup when `RUST_LOG` is not set.
    pub log_level: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            startup: StartupBehavior::Nothing,
            theme: ThemePreference::System,
            log_level: "info".to_string(),
        }
    }
}

impl Settings {
    /// Loads settings, falling back to defaults when the file is absent.
    ///
    /// A malformed file is reported to the caller rather than replaced, so the
    /// user does not silently lose their configuration.
    pub fn load(path: &Path) -> Result<Self> {
        match fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).map_err(|error| {
                NexusError::Config(format!("invalid {}: {error}", path.display()))
            }),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(NexusError::Config(format!(
                "cannot read {}: {error}",
                path.display()
            ))),
        }
    }

    /// Writes settings atomically enough for a single-user desktop app: write a
    /// sibling temporary file, then rename it over the destination.
    pub fn save(&self, path: &Path) -> Result<()> {
        let text = toml::to_string_pretty(self)
            .map_err(|error| NexusError::Config(format!("cannot serialise settings: {error}")))?;
        let parent = path
            .parent()
            .ok_or_else(|| NexusError::Config("settings path has no parent".into()))?;
        fs::create_dir_all(parent)?;
        let temp = path.with_extension("toml.tmp");
        fs::write(&temp, text)?;
        fs::rename(&temp, path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip() {
        let dir = std::env::temp_dir().join(format!("nexus-settings-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.toml");

        let settings = Settings {
            theme: ThemePreference::Dark,
            log_level: "debug".into(),
            ..Settings::default()
        };
        settings.save(&path).unwrap();

        let loaded = Settings::load(&path).unwrap();
        assert_eq!(loaded, settings);
        assert!(!dir.join("settings.toml.tmp").exists());

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn missing_file_yields_defaults() {
        let path =
            std::env::temp_dir().join(format!("nexus-missing-{}.toml", uuid::Uuid::new_v4()));
        assert_eq!(Settings::load(&path).unwrap(), Settings::default());
    }

    #[test]
    fn malformed_file_is_an_error() {
        let dir = std::env::temp_dir().join(format!("nexus-bad-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.toml");
        fs::write(&path, "theme = [not toml").unwrap();
        assert!(Settings::load(&path).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}
