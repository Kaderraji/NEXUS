//! Chooses the engine an application opens with.
//!
//! `Chromium` opens an external Chrome/Brave window managed by
//! [`crate::chromium`]. `WebKit` opens the embedded window built in Phase 2B.2.
//! `Auto` keeps its Phase 2B.2 behaviour — it resolves to WebKit at launch time
//! and the stored preference is left untouched, because this phase does not
//! authorise a deterministic rule that would silently pick Chromium.

use std::rc::Rc;

use crate::application::AppContext;
use crate::core::lifecycle::AppState;
use crate::models::app::{AppConfig, BrowserEngine};

pub fn open(config: &AppConfig, context: Rc<AppContext>) {
    match config.engine {
        BrowserEngine::Chromium => {
            if let Err(error) = context.chromium.open(config) {
                tracing::error!(%error, app = %config.id, "cannot open a Chromium application");
                context.report_problem("Cannot start the application", &error.to_string());
            }
        }
        BrowserEngine::WebKit | BrowserEngine::Auto => {
            let state = context
                .registry
                .borrow()
                .state(config.id)
                .unwrap_or(AppState::Error);
            let manager = Rc::clone(&context.windows);
            manager.present(config, state, Rc::clone(&context));
        }
    }
}
