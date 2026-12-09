//! Engine profile metadata.
//!
//! Phase 1 records where a future engine profile *would* live. It never creates
//! the directory and never launches an engine.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::models::app::BrowserEngine;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub id: Uuid,
    pub engine: BrowserEngine,
    /// Absolute path under the XDG data directory. Not created in Phase 1.
    pub storage_path: String,
    pub created_at: String,
}
