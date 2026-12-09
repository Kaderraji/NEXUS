//! Application bootstrap: XDG paths, logging, database, GTK application.
//!
//! There is no async runtime. Everything runs on the GLib main context, and
//! that is the only place GTK objects are ever touched.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;

use crate::config::settings::{Paths, Settings, ThemePreference};
use crate::core::window_manager::WindowManager;
use crate::core::AppRegistry;
use crate::database;
use crate::error::{NexusError, Result};

pub const APP_ID: &str = "io.github.kaderraji.Nexus";

/// Shared state handed to every UI callback.
///
/// `RefCell` is safe here because all access happens on the GLib main context,
/// which is single-threaded. No GTK object is ever sent to another thread.
pub struct AppContext {
    pub paths: Paths,
    pub application: RefCell<Option<adw::Application>>,
    pub registry: RefCell<AppRegistry>,
    pub settings: RefCell<Settings>,
    pub windows: Rc<WindowManager>,
    /// Set by the dashboard so other windows can ask it to re-read the database.
    pub refresh_dashboard: RefCell<Option<Rc<dyn Fn()>>>,
}

impl AppContext {
    fn build(paths: Paths) -> Result<Rc<Self>> {
        let settings = Settings::load(&paths.settings_file())?;
        let mut connection = database::open(&paths.database_file())?;
        let schema_version = database::run_migrations(&mut connection)?;
        tracing::info!(schema_version, "database ready");

        let registry = AppRegistry::new(connection, paths.profiles_dir());
        Ok(Rc::new(Self {
            paths,
            application: RefCell::new(None),
            registry: RefCell::new(registry),
            settings: RefCell::new(settings),
            windows: WindowManager::new(),
            refresh_dashboard: RefCell::new(None),
        }))
    }

    /// Persists settings and applies the theme immediately.
    pub fn save_settings(&self) -> Result<()> {
        let theme = {
            let settings = self.settings.borrow();
            settings.save(&self.paths.settings_file())?;
            settings.theme
        };
        apply_theme(theme);
        Ok(())
    }
}

pub fn apply_theme(theme: ThemePreference) {
    let scheme = match theme {
        ThemePreference::System => adw::ColorScheme::Default,
        ThemePreference::Light => adw::ColorScheme::PreferLight,
        ThemePreference::Dark => adw::ColorScheme::PreferDark,
    };
    adw::StyleManager::default().set_color_scheme(scheme);
}

pub fn run() -> Result<glib::ExitCode> {
    let paths = Paths::discover()?;
    paths.ensure()?;

    // The logger needs the level, which comes from settings, which needs a
    // readable path — all resolved before any GTK call.
    let settings = Settings::load(&paths.settings_file())?;
    crate::logging::init(&paths.log_file(), &settings.log_level)?;
    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        data_dir = %paths.data_dir().display(),
        "NEXUS starting"
    );

    adw::init().map_err(|error| NexusError::Config(format!("cannot initialise GTK: {error}")))?;

    let context = AppContext::build(paths)?;
    apply_theme(context.settings.borrow().theme);

    let app = adw::Application::builder().application_id(APP_ID).build();

    let dashboard: Rc<RefCell<Option<adw::ApplicationWindow>>> = Rc::new(RefCell::new(None));
    let activate_context = Rc::clone(&context);
    let activate_slot = Rc::clone(&dashboard);
    app.connect_activate(move |application| {
        *activate_context.application.borrow_mut() = Some(application.clone());

        if let Some(window) = activate_slot.borrow().as_ref() {
            window.present();
            return;
        }
        let window = crate::ui::dashboard::build(application, Rc::clone(&activate_context));
        *activate_slot.borrow_mut() = Some(window.clone());
        window.present();
    });

    let shutdown_context = Rc::clone(&context);
    app.connect_shutdown(move |_| {
        shutdown_context.windows.close_all();
        tracing::info!("NEXUS shutting down");
    });

    let exit_code = app.run();
    tracing::info!(?exit_code, "NEXUS exited");
    Ok(exit_code)
}
