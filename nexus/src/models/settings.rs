//! Per-application preferences stored in `app_preferences`.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppPreferences {
    pub app_id: Uuid,
    pub restore_on_startup: bool,
    pub notifications_enabled: bool,
}

impl AppPreferences {
    pub fn defaults_for(app_id: Uuid) -> Self {
        Self {
            app_id,
            restore_on_startup: false,
            notifications_enabled: true,
        }
    }
}
