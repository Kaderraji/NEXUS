//! Engine profile metadata.
//!
//! ## Ownership
//!
//! A profile belongs to exactly one application. The relationship is stored in
//! one place only — `applications.profile_id` — and the database enforces it
//! with a foreign key (schema version 2). There is deliberately no
//! `profiles.app_id`: a second copy of the same edge could disagree with the
//! first, and `profiles LEFT JOIN applications` already answers "is this
//! profile still owned?".
//!
//! ## Engine compatibility
//!
//! `engine` records the engine whose data layout the profile holds. Website data
//! is not portable between engines: a WebKit `NetworkSession` directory is not a
//! Chromium `--user-data-dir`. An application may therefore change engine only
//! by receiving a **new** profile; the old row and directory stay on disk,
//! unreferenced, so switching back is possible and no data is destroyed.
//!
//! ## Availability
//!
//! Whether the directory exists, is valid or is corrupt is *derived* from the
//! filesystem (`crate::profiles`) and never stored. A cached column would drift
//! the moment a user moved a file or a backup restored an older directory.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::models::app::BrowserEngine;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub id: Uuid,
    pub engine: BrowserEngine,
    /// Absolute path under the XDG data directory, derived from `id`.
    pub storage_path: String,
    pub created_at: String,
}

impl Profile {
    /// True when this profile's data layout belongs to `engine`.
    ///
    /// `Auto` only matches `Auto`: an unresolved engine has no data layout yet,
    /// and treating it as compatible with a concrete engine would point an
    /// application at storage that engine never created.
    pub fn matches_engine(&self, engine: BrowserEngine) -> bool {
        self.engine == engine
    }
}
