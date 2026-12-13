//! Application bootstrap: XDG paths, logging, database, GTK application.
//!
//! There is no async runtime. Everything runs on the GLib main context, and
//! that is the only place GTK objects are ever touched.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;

use crate::chromium::ChromiumHost;
use crate::config::settings::{Paths, Settings, ThemePreference};
use crate::core::coordinator::LifecycleCoordinator;
use crate::core::instance_lock::{InstanceLock, InstanceLockError};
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
    /// Token authority for the embedded WebKit runtimes.
    ///
    /// The Chromium host owns its own coordinator: an application has exactly
    /// one engine, so two engine-scoped token spaces are equivalent to one
    /// shared space and cannot allocate for each other's applications. Every
    /// WebKit window routes its request and observation plans through this
    /// instance, on the GLib main context.
    pub webkit_coordinator: RefCell<LifecycleCoordinator>,
    /// Weak handle to the dashboard window.
    ///
    /// The context must not keep the dashboard alive: the dashboard already
    /// owns this context, and a strong callback here would close a reference
    /// cycle (`context -> callback -> dashboard -> context`). The dashboard
    /// registers a `refresh` window action instead, so the only edge from the
    /// context to the UI is weak.
    pub dashboard: RefCell<Option<glib::WeakRef<adw::ApplicationWindow>>>,
    /// The process-held ownership of this database/profile domain. It is kept
    /// for the whole life of the context; dropping the last handle releases the
    /// operating-system lock.
    pub ownership: Arc<InstanceLock>,
}

impl AppContext {
    /// Opens the database and builds the shared context.
    ///
    /// Public so the graphical integration tests can drive the real window and
    /// lifecycle code against a temporary data directory instead of the user's.
    pub fn build(paths: Paths) -> Result<Rc<Self>> {
        let ownership = acquire_ownership(&paths)?;
        Self::build_with_ownership(paths, ownership)
    }

    /// Builds the context with a lock the caller already acquired.
    ///
    /// `run` uses this so the startup test barrier sits between ownership and
    /// any database access. Only a caller holding the lock can reach the
    /// runtime-owning initialisation below.
    fn build_with_ownership(paths: Paths, ownership: Arc<InstanceLock>) -> Result<Rc<Self>> {
        let settings = Settings::load(&paths.settings_file())?;
        let mut connection = database::open(&paths.database_file())?;
        let schema_version = database::run_migrations(&mut connection)?;
        tracing::info!(schema_version, "database ready");

        let registry = AppRegistry::new(connection, paths.profiles_dir());
        let context = Rc::new(Self {
            paths,
            ownership,
            application: RefCell::new(None),
            registry: RefCell::new(registry),
            settings: RefCell::new(settings),
            windows: WindowManager::new(),
            chromium: ChromiumHost::new(),
            webkit_coordinator: RefCell::new(LifecycleCoordinator::new()),
            dashboard: RefCell::new(None),
        });
        context.chromium.attach(&context);
        // Probe the runtimes a previous NEXUS process left behind *before* any
        // recovery transition exists: a live browser is adopted, not crashed and
        // duplicated, and an uncertain probe writes nothing.
        context.chromium.reconcile();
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

/// Test-only startup hooks for the M7.1 closeout.
///
/// Both hooks are inert unless their environment variable is set, so a normal
/// launch never pauses or fails here. They exist so an integration test can
/// hold a real primary between ownership acquisition and context construction,
/// and can force a failure at that exact boundary.
fn startup_test_gate() -> Result<()> {
    if let Some(directory) = std::env::var_os("NEXUS_TEST_START_BARRIER") {
        let directory = std::path::PathBuf::from(directory);
        std::fs::write(directory.join("ready"), b"")?;
        let release = directory.join("release");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        // Keep the main context turning: the registered application must still
        // answer a secondary's D-Bus registration while the test holds it here.
        let context = glib::MainContext::default();
        while !release.exists() {
            if std::time::Instant::now() >= deadline {
                return Err(NexusError::Config(
                    "the test startup barrier was not released in time".into(),
                ));
            }
            while context.iteration(false) {}
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    if std::env::var_os("NEXUS_TEST_FAIL_BEFORE_CONTEXT").is_some() {
        return Err(NexusError::Config(
            "injected startup failure after ownership acquisition".into(),
        ));
    }
    Ok(())
}

/// Acquires the process-held database ownership.
///
/// Contention is a checked, fail-closed condition: the caller exits without
/// building a context. Permission and I/O failures stay ordinary errors so the
/// startup message says what is wrong with the path.
fn acquire_ownership(paths: &Paths) -> Result<Arc<InstanceLock>> {
    InstanceLock::acquire(paths.data_dir()).map_err(|error| match error {
        InstanceLockError::Contention { .. } => NexusError::DatabaseOwned(error.to_string()),
        other => NexusError::Config(format!("cannot acquire database ownership: {other}")),
    })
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

    // Ownership is established before anything that can open the database,
    // reconcile a runtime, or start a worker. A second process may register as
    // a remote GApplication, but it must never build a runtime-owning context.
    let app = adw::Application::builder().application_id(APP_ID).build();
    app.register(None::<&gtk::gio::Cancellable>)
        .map_err(|error| NexusError::Config(format!("cannot register {APP_ID}: {error}")))?;
    if app.is_remote() {
        tracing::info!(
            application_id = APP_ID,
            "another NEXUS instance is primary; forwarding activation and exiting"
        );
        // `run()` on a remote application forwards the activation request to
        // the primary instance and returns without emitting local startup.
        return Ok(app.run());
    }
    tracing::info!(
        application_id = APP_ID,
        "primary NEXUS instance acquired; runtime initialisation may begin"
    );

    // GApplication ownership is not enough across D-Bus sessions. Acquire the
    // database/profile domain lock before the startup barrier and before any
    // database or runtime initialisation. A process that loses this race must
    // not build a runtime-owning context, reconcile or write lifecycle state.
    let ownership = match acquire_ownership(&paths) {
        Ok(lock) => lock,
        Err(NexusError::DatabaseOwned(message)) => {
            tracing::warn!(
                %message,
                "this NEXUS instance will not manage runtimes"
            );
            return Ok(glib::ExitCode::SUCCESS);
        }
        Err(error) => return Err(error),
    };

    startup_test_gate()?;

    let context = AppContext::build_with_ownership(paths, ownership)?;
    apply_theme(context.settings.borrow().theme);

    let dashboard: Rc<RefCell<Option<adw::ApplicationWindow>>> = Rc::new(RefCell::new(None));
    let activate_context = Rc::clone(&context);
    let activate_slot = Rc::clone(&dashboard);
    app.connect_activate(move |application| {
        *activate_context.application.borrow_mut() = Some(application.clone());

        if let Some(window) = activate_slot.borrow().as_ref() {
            window.present();
            tracing::info!("activation presented the existing dashboard");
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
