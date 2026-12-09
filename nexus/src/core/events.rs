//! Persisted lifecycle transitions.
//!
//! Lifecycle history is the source of truth for an application's current state:
//! there is no redundant `state` column to drift out of sync with the log.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::core::lifecycle::AppState;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LifecycleEvent {
    /// `None` until the row has been written.
    pub id: Option<i64>,
    pub app_id: Uuid,
    pub previous_state: Option<AppState>,
    pub next_state: AppState,
    pub event_time: String,
    /// Free-form context (for example `"manual"`); never secrets.
    pub details: Option<String>,
}
