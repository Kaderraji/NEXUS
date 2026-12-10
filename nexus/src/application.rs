//! Application bootstrap: XDG paths, logging, database, GTK application.
//!
//! There is no async runtime. Everything runs on the GLib main context, and
//! that is the only place GTK objects are ever touched.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;

use crate::chromium::ChromiumHost;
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
    /// External Chrome/Brave runtimes. Holds only a weak handle back to this
    /// context, so it never keeps the application alive.
    pub chromium: Rc<ChromiumHost>,
    /// Weak handle to the dashboard window.
    ///
    /// The context must not keep the dashboard alive: the dashboard already
    /// owns this context, and a strong callback here would close a reference
    /// cycle (`context -> callback -> dashboard -> context`). The dashboard
    /// registers a `refresh` window action instead, so the only edge from the
    /// context to the UI is weak.
    pub dashboard: RefCell<Option<glib::WeakRef<adw::ApplicationWindow>>>,
}

impl AppContext {
    /// Opens the database and builds the shared context.
    ///
    /// Public so the graphical integration tests can drive the real window and
    /// lifecycle code against a temporary data directory instead of the user's.
    pub fn build(paths: Paths) -> Result<Rc<Self>> {
        let settings = Settings::load(&paths.settings_file())?;
        let mut connection = database::open(&paths.database_file())?;
        let schema_version = database::run_migrations(&mut connection)?;
        tracing::info!(schema_version, "database ready");

        let registry = AppRegistry::new(connection, paths.profiles_dir());
        let context = Rc::new(Self {
            paths,
            application: RefCell::new(None),
            registry: RefCell::new(registry),
            settings: RefCell::new(settings),
            windows: WindowManager::new(),
            chromium: ChromiumHost::new(),
            dashboard: RefCell::new(None),
        });
        context.chromium.attach(&context);
        Ok(context)
    }

    /// Tells the user that something failed, without retrying it.
    ///
    /// The message is always logged. It is also shown as a dialog when a
    /// dashboard window exists; headless runs (tests, a shutdown in progress)
    /// have none and must not create one.
    pub fn report_problem(&self, title: &str, message: &str) {
        tracing::warn!(title, message, "problem reported to the user");
        let window = self
            .dashboard
            .borrow()
            .as_ref()
            .and_then(glib::WeakRef::upgrade);
        let Some(window) = window else {
            return;
        };
        let dialog = adw::AlertDialog::new(Some(title), Some(message));
        dialog.add_response("close", "Close");
        dialog.set_default_response(Some("close"));
        dialog.set_close_response("close");
        dialog.present(Some(&window));
    }

    /// Asks the dashboard to re-read the database, if it still exists.
    ///
    /// `activate_action` is a no-op once the window is gone, so callers do not
    /// have to track the dashboard's lifetime.
    pub fn refresh_dashboard(&self) {
        let window = self
            .dashboard
            .borrow()
            .as_ref()
            .and_then(glib::WeakRef::upgrade);
        if let Some(window) = window {
            // The action lives on the window's own action group, so it is
            // activated without the `win.` prefix that child widgets use.
            gtk::prelude::ActionGroupExt::activate_action(&window, "refresh", None);
        } else {
            tracing::debug!("no dashboard to refresh");
        }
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
