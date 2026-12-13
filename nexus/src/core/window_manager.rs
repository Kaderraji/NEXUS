//! Tracks one native window per application.
//!
//! GTK objects stay on the GLib main context: this type is only used from UI
//! callbacks and never crosses a thread boundary.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use adw::prelude::*;
use glib::Propagation;
use uuid::Uuid;

use crate::application::AppContext;
use crate::core::lifecycle::AppState;
use crate::models::app::AppConfig;

pub struct WindowManager {
    windows: RefCell<HashMap<Uuid, adw::ApplicationWindow>>,
}

impl WindowManager {
    pub fn new() -> Rc<Self> {
        Rc::new(Self {
            windows: RefCell::new(HashMap::new()),
        })
    }

    /// Presents the existing window for this application, or builds one.
    pub fn present(self: &Rc<Self>, config: &AppConfig, state: AppState, context: Rc<AppContext>) {
        if let Some(window) = self.windows.borrow().get(&config.id) {
            window.present();
            return;
        }

        let window = crate::ui::app_window::build(config, state, context);
        let id = config.id;
        let weak = Rc::downgrade(self);
        window.connect_close_request(move |_| {
            if let Some(manager) = weak.upgrade() {
                manager.windows.borrow_mut().remove(&id);
                tracing::debug!(%id, "application window closed");
            }
            Propagation::Proceed
        });
        self.windows.borrow_mut().insert(id, window.clone());

        tracing::info!(%id, name = %config.name, "application window opened");
        window.present();
    }

    pub fn open_count(&self) -> usize {
        self.windows.borrow().len()
    }

    pub fn close_all(&self) {
        // The close-request handler above removes the window from this same
        // map. Drain the map into an owned list and release the borrow first,
        // so that handler never runs while the map is mutably borrowed.
        let windows: Vec<adw::ApplicationWindow> = {
            let mut map = self.windows.borrow_mut();
            map.drain().map(|(_, window)| window).collect()
        };
        for window in windows {
            window.close();
        }
    }
}
