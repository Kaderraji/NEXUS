//! Chromium-family runtime: external Chrome and Brave windows managed by NEXUS.
//!
//! NEXUS does not embed Chromium. It launches an installed browser with a
//! dedicated `--user-data-dir` and `--app=<url>`, then *observes* the process and
//! the window it created. Chromium owns its windows and its process tree; NEXUS
//! owns only the metadata that says which of its applications that browser
//! belongs to.
//!
//! ## Ownership
//!
//! ```text
//! NEXUS application (UUID)
//!   └─ profile (UUID) ── <profiles>/<profile-uuid>/chromium/
//!                           ├─ browser.json      which browser owns this profile
//!                           └─ (Chromium user-data-dir: cookies, storage, …)
//! ChromiumHost ── one Runtime per open application
//!   ├─ initial child process (may be a wrapper script)
//!   ├─ browser main process (PID + start time, found by profile marker)
//!   └─ managed X11 application windows (_NET_WM_PID → main process)
//! ```
//!
//! ## Lifecycle
//!
//! `Launching` records the accepted request. `Active` requires evidence: a normal
//! X11 window whose `_NET_WM_PID` is the browser main process that carries this
//! application's profile marker. A successful `spawn()` is never enough — the
//! launch may have joined an existing instance, and Brave's wrapper keeps a shell
//! process alive while the browser runs.
//!
//! Closing the window while the browser keeps running is `Active → Idle`: the
//! process, its profile and its identity are untouched, so nothing was unloaded.
//! The runtime only ends when the browser itself does, which is
//! `Idle → Unloading → Unloaded` for a clean shutdown and `Idle → Crashed`
//! otherwise. A window that disappears and a browser that exits in the same
//! scan is a single end: `Active → Unloading → Unloaded`. An
//! abrupt end is `Crashed` and needs an explicit recovery. The two are told apart
//! by Chromium's own `SingletonLock`, which a clean shutdown removes and an
//! abrupt termination leaves behind, plus the child exit status when NEXUS owns
//! the real browser process (Chrome's wrapper `exec`s, Brave's does not).
//!
//! ## Threads
//!
//! GTK stays on the main context. `/proc` scans, executable discovery and the
//! browser launch run on one worker thread, driven by explicit requests; results
//! come back through a channel that the main context drains. Nothing here polls
//! on its own, and nothing touches a GTK object off the main thread.

pub mod discovery;
pub mod exec;
pub mod process;
pub mod profile;
pub mod x11;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::rc::{Rc, Weak};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::application::AppContext;
use crate::core::lifecycle::AppState;
use crate::error::NexusError;
use crate::models::app::{validate_web_url, AppConfig, BrowserEngine};

pub use discovery::{DiscoveryError, InstalledBrowser, Search};
pub use process::ProcessIdentity;
pub use profile::ChromiumProfile;

/// How often the monitor wakes the main context.
const TICK: Duration = Duration::from_millis(250);
/// One `/proc` and window scan per second while a runtime is tracked.
const SCAN_EVERY_TICKS: u32 = 4;
/// How long a launch may take before its first window is considered missing.
const STARTUP_TIMEOUT: Duration = Duration::from_secs(15);
/// How long the worker may spend resolving a browser before the request is
/// considered failed.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(25);
/// Consecutive empty scans that mean "the window closed" while the process is
/// still alive (Chromium may keep running in the background).
const EMPTY_POLL_LIMIT: u32 = 2;

/// A supported browser product. Both use Chromium, but their profiles are not
/// interchangeable, so the choice is recorded per profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Brand {
    Chrome,
    Brave,
}

impl Brand {
    pub const ALL: [Brand; 2] = [Brand::Chrome, Brand::Brave];

    pub fn as_str(self) -> &'static str {
        match self {
            Brand::Chrome => "chrome",
            Brand::Brave => "brave",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Brand::Chrome => "Google Chrome",
            Brand::Brave => "Brave Browser",
        }
    }

    /// Executable names looked up in `PATH`.
    pub fn executable_names(self) -> &'static [&'static str] {
        match self {
            Brand::Chrome => &["google-chrome", "google-chrome-stable"],
            Brand::Brave => &["brave-browser", "brave-browser-stable"],
        }
    }

    /// Distribution paths used when the desktop session has a thin `PATH`.
    pub fn absolute_paths(self) -> &'static [&'static str] {
        match self {
            Brand::Chrome => &["/opt/google/chrome/google-chrome"],
            Brand::Brave => &["/opt/brave.com/brave/brave", "/snap/bin/brave"],
        }
    }

    /// Basenames of the real browser binary, used to reject wrapper scripts.
    pub fn process_basenames(self) -> &'static [&'static str] {
        match self {
            Brand::Chrome => &["chrome"],
            Brand::Brave => &["brave"],
        }
    }

    /// `WM_CLASS` class component of this browser's windows.
    pub fn window_class(self) -> &'static str {
        match self {
            Brand::Chrome => "Google-chrome",
            Brand::Brave => "Brave-browser",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "chrome" => Some(Brand::Chrome),
            "brave" => Some(Brand::Brave),
            _ => None,
        }
    }
}

/// The exact arguments NEXUS passes to a managed browser.
///
/// Each argument is justified:
///
/// * `--user-data-dir=<profile>` — the application's own profile, so cookies,
///   storage and sessions can never mix with the user's browser;
/// * `--app=<url>` — the registered address as a single argument, so a URL can
///   never contribute an argument of its own;
/// * `--ozone-platform=x11` — the approved X11/XWayland mode, which is what makes
///   window attribution possible; NEXUS's own GTK window is unaffected;
/// * `--no-first-run`, `--no-default-browser-check` — suppress the first-run
///   dialogs that would otherwise open unrelated windows.
///
/// There is deliberately no `--remote-debugging-port`, no `--no-sandbox` and no
/// other security-relaxing flag.
pub fn launch_args(
    user_data_dir: &Path,
    url: &str,
) -> std::result::Result<Vec<OsString>, ChromiumError> {
    validate_web_url(url).map_err(|error| ChromiumError::Message(error.to_string()))?;
    let mut profile_argument = OsString::from("--user-data-dir=");
    profile_argument.push(user_data_dir);
    Ok(vec![
        profile_argument,
        OsString::from(format!("--app={url}")),
        OsString::from("--ozone-platform=x11"),
        OsString::from("--no-first-run"),
        OsString::from("--no-default-browser-check"),
    ])
}

#[derive(Debug, thiserror::Error)]
pub enum ChromiumError {
    #[error("{0}")]
    Message(String),

    #[error(transparent)]
    Nexus(#[from] NexusError),
}

/// What the launch must record before it starts, given the current state.
///
/// `None` means the state has no meaningful launch (only `Unloading`).
pub fn entry_transitions(state: AppState) -> Option<Vec<AppState>> {
    match state {
        AppState::Installed | AppState::Unloaded | AppState::Error => {
            Some(vec![AppState::Launching])
        }
        AppState::Crashed => Some(vec![AppState::Recovering]),
        // A row left `Active` means a previous NEXUS process owned a window it
        // cannot show any more; the stale claim is reconciled before spawning.
        AppState::Active => Some(vec![AppState::Crashed, AppState::Recovering]),
        // `Idle` says "the browser is running without a window", which may still
        // be true. Nothing is recorded up front: the launch looks for the
        // process first and either adopts its window or refuses to duplicate it.
        AppState::Idle => Some(Vec::new()),
        // A stale `Launching`/`Recovering` is already the right state.
        AppState::Launching | AppState::Recovering => Some(Vec::new()),
        AppState::Unloading => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Launching,
    Running,
    /// The browser process is alive but no application window is attributed.
    /// The runtime is still ours: the process, its profile and its identity are
    /// unchanged, so this is `Idle`, not `Unloaded`.
    Idle,
}

struct Runtime {
    app_id: Uuid,
    generation: u64,
    profile: ChromiumProfile,
    brand: Option<Brand>,
    child: Option<Child>,
    main: Option<ProcessIdentity>,
    windows: Vec<u64>,
    launched_at: Instant,
    /// Set while the worker resolves the browser and spawns it.
    pending: Option<Instant>,
    empty_polls: u32,
    phase: Phase,
}

impl Runtime {
    fn user_data_dir(&self) -> &Path {
        self.profile.user_data_dir()
    }
}

enum Request {
    Launch(Box<LaunchRequest>),
    Scan(ScanRequest),
}

struct LaunchRequest {
    app_id: Uuid,
    generation: u64,
    url: String,
    profile: ChromiumProfile,
    recorded: Option<(Brand, PathBuf)>,
}

struct ScanRequest {
    targets: Vec<ScanTarget>,
}

struct ScanTarget {
    app_id: Uuid,
    generation: u64,
    brand: Brand,
    user_data_dir: PathBuf,
    lock: PathBuf,
    main: Option<ProcessIdentity>,
}

enum Response {
    Launched(Box<LaunchOutcome>),
    LaunchFailed {
        app_id: Uuid,
        generation: u64,
        message: String,
    },
    Scanned(ScanReport),
}

struct LaunchOutcome {
    app_id: Uuid,
    generation: u64,
    brand: Brand,
    executable: PathBuf,
    version: String,
    child: Option<Child>,
    main: Option<ProcessIdentity>,
    windows: Vec<u64>,
    /// True when an existing managed window was adopted instead of launching.
    adopted: bool,
}

struct ScanReport {
    observations: Vec<Observation>,
    x11_error: Option<String>,
}

struct Observation {
    app_id: Uuid,
    generation: u64,
    main: Option<ProcessIdentity>,
    main_alive: bool,
    windows: Vec<u64>,
    lock_present: bool,
    lock_owner: Option<u32>,
}

/// Runs in the worker thread: resolve the browser, refuse to duplicate an
/// existing instance, and spawn.
fn launch_externally(request: LaunchRequest) -> Response {
    let LaunchRequest {
        app_id,
        generation,
        url,
        profile,
        recorded,
    } = request;

    let (brand, executable, version) = match recorded {
        Some((brand, executable)) => match discovery::verify_recorded(brand, &executable) {
            Ok(found) => (found.brand, found.executable, found.version),
            Err(error) => {
                return Response::LaunchFailed {
                    app_id,
                    generation,
                    message: error.to_string(),
                }
            }
        },
        None => {
            let search = Search::from_environment();
            match discovery::discover_default_in(&search) {
                Ok(found) => (found.brand, found.executable, found.version),
                Err(error) => {
                    return Response::LaunchFailed {
                        app_id,
                        generation,
                        message: error.describe(&search),
                    }
                }
            }
        }
    };

    // A launch request must never produce a second browser instance for the same
    // profile. Chromium's singleton mechanism would join the running process, so
    // a successful `spawn()` would prove nothing.
    let existing = process::find_by_profile(profile.user_data_dir(), brand);
    if let Some(existing) = existing.first() {
        let windows: Vec<u64> = x11::app_windows_of(existing.identity.pid, brand)
            .map(|windows| windows.into_iter().map(|window| window.id).collect())
            .unwrap_or_default();
        if windows.is_empty() {
            return Response::LaunchFailed {
                app_id,
                generation,
                message: format!(
                    "{} is already running with this application's profile (pid {}), but NEXUS \
                     could not find a window it can attribute to it. NEXUS will not start a \
                     second instance and will not stop that process.",
                    brand.label(),
                    existing.identity.pid
                ),
            };
        }
        tracing::info!(
            app = %app_id,
            pid = existing.identity.pid,
            windows = windows.len(),
            "adopting an existing browser window"
        );
        return Response::Launched(Box::new(LaunchOutcome {
            app_id,
            generation,
            brand,
            executable,
            version,
            child: None,
            main: Some(existing.identity),
            windows,
            adopted: true,
        }));
    }

    let arguments = match launch_args(profile.user_data_dir(), &url) {
        Ok(arguments) => arguments,
        Err(error) => {
            return Response::LaunchFailed {
                app_id,
                generation,
                message: error.to_string(),
            }
        }
    };

    // No shell: the executable is a resolved path and the URL is one argument.
    let child = Command::new(&executable)
        .args(&arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let child = match child {
        Ok(child) => child,
        Err(error) => {
            return Response::LaunchFailed {
                app_id,
                generation,
                message: format!("cannot start '{}': {error}", executable.display()),
            }
        }
    };

    // The main process may already be visible; if not, the monitor finds it.
    let main =
        process::main_process(profile.user_data_dir(), brand).map(|process| process.identity);
    let windows: Vec<u64> = main
        .and_then(|main| {
            x11::app_windows_of(main.pid, brand).ok().map(|windows| {
                windows
                    .into_iter()
                    .map(|window| window.id)
                    .collect::<Vec<u64>>()
            })
        })
        .unwrap_or_default();

    tracing::info!(
        app = %app_id,
        brand = brand.as_str(),
        executable = %executable.display(),
        child = child.id(),
        "chromium runtime launched"
    );

    Response::Launched(Box::new(LaunchOutcome {
        app_id,
        generation,
        brand,
        executable,
        version,
        child: Some(child),
        main,
        windows,
        adopted: false,
    }))
}

/// Runs in the worker thread: one `/proc` scan and one window scan.
fn scan(request: ScanRequest) -> Response {
    let (windows, x11_error) = match x11::list_windows() {
        Ok(windows) => (windows, None),
        Err(error) => (Vec::new(), Some(error.to_string())),
    };

    let mut observations = Vec::new();
    for target in request.targets {
        let (main, main_alive) = match target.main {
            Some(identity) if process::is_alive(&identity) => (Some(identity), true),
            Some(_) => (None, false),
            None => match process::main_process(&target.user_data_dir, target.brand) {
                Some(found) => (Some(found.identity), true),
                None => (None, false),
            },
        };

        let managed: Vec<u64> = match main {
            Some(main) => windows
                .iter()
                .filter(|window| {
                    window.pid == Some(main.pid)
                        && window.is_app_window()
                        && window.matches_brand(target.brand)
                })
                .map(|window| window.id)
                .collect(),
            None => Vec::new(),
        };

        let lock = process::singleton_lock_owner(&target.lock);
        observations.push(Observation {
            app_id: target.app_id,
            generation: target.generation,
            main,
            main_alive,
            windows: managed,
            lock_present: lock.is_some(),
            lock_owner: lock.flatten(),
        });
    }

    Response::Scanned(ScanReport {
        observations,
        x11_error,
    })
}

fn run_worker(requests: Receiver<Request>, responses: Sender<Response>) {
    while let Ok(request) = requests.recv() {
        let response = match request {
            Request::Launch(request) => launch_externally(*request),
            Request::Scan(request) => scan(request),
        };
        if responses.send(response).is_err() {
            break;
        }
    }
}

/// Manages the external Chromium runtimes of this NEXUS process.
pub struct ChromiumHost {
    runtimes: RefCell<HashMap<Uuid, Runtime>>,
    context: RefCell<Weak<AppContext>>,
    requests: RefCell<Option<Sender<Request>>>,
    responses: RefCell<Option<Receiver<Response>>>,
    timer: RefCell<Option<glib::SourceId>>,
    ticks: Cell<u32>,
    generation: Cell<u64>,
    in_flight: Cell<bool>,
    x11_warned: Cell<bool>,
}

impl ChromiumHost {
    pub fn new() -> Rc<Self> {
        Rc::new(Self {
            runtimes: RefCell::new(HashMap::new()),
            context: RefCell::new(Weak::new()),
            requests: RefCell::new(None),
            responses: RefCell::new(None),
            timer: RefCell::new(None),
            ticks: Cell::new(0),
            generation: Cell::new(0),
            in_flight: Cell::new(false),
            x11_warned: Cell::new(false),
        })
    }

    /// Connects the host to the window/registry context it reports to.
    ///
    /// A weak handle keeps the context from owning its own manager.
    pub fn attach(&self, context: &Rc<AppContext>) {
        *self.context.borrow_mut() = Rc::downgrade(context);
    }

    /// Opens (or recovers) the application in an external browser window.
    ///
    /// The request is recorded as `Launching`/`Recovering` before anything is
    /// spawned, and the actual launch happens on the worker thread. Failures are
    /// reported to the user; the returned error is for the immediate cases that
    /// are known before the worker starts (missing profile, unusable state).
    pub fn open(self: &Rc<Self>, config: &AppConfig) -> std::result::Result<(), ChromiumError> {
        let context = self
            .context
            .borrow()
            .upgrade()
            .ok_or_else(|| ChromiumError::Message("NEXUS is shutting down".into()))?;

        if self.runtimes.borrow().contains_key(&config.id) {
            tracing::info!(app = %config.id, "chromium runtime is already tracked");
            context.refresh_dashboard();
            return Ok(());
        }

        let (app, profile, state) = {
            let registry = context.registry.borrow();
            let app = registry.require_app(config.id)?;
            let profile = registry.profile(app.id)?;
            let state = registry.state(app.id)?;
            (app, profile, state)
        };

        if app.engine != BrowserEngine::Chromium {
            return Err(ChromiumError::Message(format!(
                "{} is not registered with the Chromium engine",
                app.name
            )));
        }
        let profile = profile.ok_or_else(|| {
            ChromiumError::Message(format!(
                "{} has no profile row, so it has no storage to run in",
                app.name
            ))
        })?;

        let Some(states) = entry_transitions(state) else {
            return Err(ChromiumError::Message(format!(
                "{} is still unloading; open it again once it has stopped",
                app.name
            )));
        };

        let chromium_profile = {
            let registry = context.registry.borrow();
            ChromiumProfile::prepare(registry.profile_store(), app.id, &profile)?
        };
        let selected = chromium_profile.selected()?;

        {
            let mut registry = context.registry.borrow_mut();
            for next in &states {
                registry.transition(app.id, *next, Some("external browser requested"))?;
            }
        }

        self.ensure_worker();
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        let runtime = Runtime {
            app_id: app.id,
            generation,
            brand: selected.as_ref().map(|selected| selected.brand),
            profile: chromium_profile.clone(),
            child: None,
            main: None,
            windows: Vec::new(),
            launched_at: Instant::now(),
            pending: Some(Instant::now()),
            empty_polls: 0,
            phase: Phase::Launching,
        };
        self.runtimes.borrow_mut().insert(app.id, runtime);

        let request = Request::Launch(Box::new(LaunchRequest {
            app_id: app.id,
            generation,
            url: app.url.clone(),
            profile: chromium_profile,
            recorded: selected
                .as_ref()
                .map(|selected| (selected.brand, PathBuf::from(&selected.executable))),
        }));
        if let Err(error) = self.send(request) {
            self.runtimes.borrow_mut().remove(&app.id);
            let mut registry = context.registry.borrow_mut();
            let _ = registry.transition(app.id, AppState::Error, Some(&error.to_string()));
            return Err(error);
        }

        self.ensure_monitor();
        context.refresh_dashboard();
        tracing::info!(app = %app.id, engine = "chromium", "launch recorded");
        Ok(())
    }

    /// True when this application has a tracked external runtime.
    pub fn is_tracked(&self, app_id: Uuid) -> bool {
        self.runtimes.borrow().contains_key(&app_id)
    }

    /// The managed windows of a tracked runtime, for diagnostics and tests.
    pub fn windows(&self, app_id: Uuid) -> Vec<u64> {
        self.runtimes
            .borrow()
            .get(&app_id)
            .map(|runtime| runtime.windows.clone())
            .unwrap_or_default()
    }

    /// The browser main process of a tracked runtime, once identified.
    pub fn main_process(&self, app_id: Uuid) -> Option<ProcessIdentity> {
        self.runtimes
            .borrow()
            .get(&app_id)
            .and_then(|runtime| runtime.main)
    }

    /// The browser a tracked runtime runs, once known.
    pub fn brand(&self, app_id: Uuid) -> Option<Brand> {
        self.runtimes
            .borrow()
            .get(&app_id)
            .and_then(|runtime| runtime.brand)
    }

    pub fn tracked_count(&self) -> usize {
        self.runtimes.borrow().len()
    }

    fn ensure_worker(&self) {
        if self.requests.borrow().is_some() {
            return;
        }
        let (request_sender, request_receiver) = mpsc::channel();
        let (response_sender, response_receiver) = mpsc::channel();
        let spawn = std::thread::Builder::new()
            .name("nexus-chromium".into())
            .spawn(move || run_worker(request_receiver, response_sender));
        match spawn {
            Ok(_) => {
                *self.requests.borrow_mut() = Some(request_sender);
                *self.responses.borrow_mut() = Some(response_receiver);
            }
            Err(error) => tracing::error!(%error, "cannot start the chromium worker"),
        }
    }

    fn send(&self, request: Request) -> std::result::Result<(), ChromiumError> {
        let sender =
            self.requests.borrow().as_ref().cloned().ok_or_else(|| {
                ChromiumError::Message("the Chromium worker is not running".into())
            })?;
        sender
            .send(request)
            .map_err(|_| ChromiumError::Message("the Chromium worker stopped".into()))
    }

    fn ensure_monitor(self: &Rc<Self>) {
        if self.timer.borrow().is_some() {
            return;
        }
        let weak = Rc::downgrade(self);
        let id = glib::timeout_add_local(TICK, move || {
            let Some(host) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            host.tick();
            if host.is_idle() {
                *host.timer.borrow_mut() = None;
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
        *self.timer.borrow_mut() = Some(id);
    }

    fn is_idle(&self) -> bool {
        self.runtimes.borrow().is_empty()
    }

    fn tick(self: &Rc<Self>) {
        self.drain_responses();
        self.prune_deleted();
        self.ticks.set(self.ticks.get() + 1);
        if self.ticks.get().is_multiple_of(SCAN_EVERY_TICKS) {
            self.request_scan();
        }
        self.enforce_timeouts();
    }

    fn drain_responses(self: &Rc<Self>) {
        let receiver = self.responses.borrow_mut().take();
        let Some(receiver) = receiver else {
            return;
        };
        loop {
            match receiver.try_recv() {
                Ok(Response::Launched(outcome)) => self.apply_launch(*outcome),
                Ok(Response::LaunchFailed {
                    app_id,
                    generation,
                    message,
                }) => self.apply_launch_failure(app_id, generation, &message),
                Ok(Response::Scanned(report)) => {
                    self.in_flight.set(false);
                    self.apply_scan(report);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => break,
            }
        }
        *self.responses.borrow_mut() = Some(receiver);
    }

    /// Stops tracking applications whose row was deleted.
    ///
    /// The browser is left exactly as it is: deleting an application never
    /// terminates a process and never removes profile data.
    fn prune_deleted(&self) {
        if self.runtimes.borrow().is_empty() {
            return;
        }
        let Some(context) = self.context.borrow().upgrade() else {
            return;
        };
        let tracked: Vec<Uuid> = self.runtimes.borrow().keys().copied().collect();
        for app_id in tracked {
            let exists = context
                .registry
                .borrow()
                .get_app(app_id)
                .map(|app| app.is_some())
                .unwrap_or(true);
            if !exists {
                self.runtimes.borrow_mut().remove(&app_id);
                tracing::info!(%app_id, "application deleted; stopped tracking its browser");
            }
        }
    }

    fn request_scan(&self) {
        if self.in_flight.get() {
            return;
        }
        let targets: Vec<ScanTarget> = self
            .runtimes
            .borrow()
            .values()
            .filter(|runtime| runtime.pending.is_none())
            .filter_map(|runtime| {
                runtime.brand.map(|brand| ScanTarget {
                    app_id: runtime.app_id,
                    generation: runtime.generation,
                    brand,
                    user_data_dir: runtime.user_data_dir().to_path_buf(),
                    lock: runtime.profile.singleton_lock(),
                    main: runtime.main,
                })
            })
            .collect();
        if targets.is_empty() {
            return;
        }
        if self.send(Request::Scan(ScanRequest { targets })).is_ok() {
            self.in_flight.set(true);
        }
    }

    fn enforce_timeouts(self: &Rc<Self>) {
        let now = Instant::now();
        let mut failed: Vec<(Uuid, u64, String, bool)> = Vec::new();
        // The flag says whether the end is reported as a crash; a launch that
        // never produced a window is an `Error`, not a crash.
        for runtime in self.runtimes.borrow().values() {
            if let Some(pending) = runtime.pending {
                if now.duration_since(pending) > REQUEST_TIMEOUT {
                    failed.push((
                        runtime.app_id,
                        runtime.generation,
                        "the browser did not finish starting within 25 seconds".into(),
                        false,
                    ));
                }
                continue;
            }
            if runtime.phase == Phase::Launching
                && now.duration_since(runtime.launched_at) > STARTUP_TIMEOUT
            {
                failed.push((
                    runtime.app_id,
                    runtime.generation,
                    format!(
                        "no application window appeared within {} seconds. The browser process \
                         may still be running; NEXUS will not stop it.",
                        STARTUP_TIMEOUT.as_secs()
                    ),
                    true,
                ));
            }
        }

        for (app_id, generation, message, running) in failed {
            if self
                .runtimes
                .borrow()
                .get(&app_id)
                .is_some_and(|runtime| runtime.generation == generation)
            {
                tracing::warn!(%app_id, %message, "chromium runtime timed out");
                self.runtimes.borrow_mut().remove(&app_id);
                self.fail(app_id, &message, running);
            }
        }
    }

    fn apply_launch(self: &Rc<Self>, outcome: LaunchOutcome) {
        let matches = self
            .runtimes
            .borrow()
            .get(&outcome.app_id)
            .is_some_and(|runtime| runtime.generation == outcome.generation);
        if !matches {
            tracing::debug!(
                app = %outcome.app_id,
                "ignoring a launch result from a replaced runtime generation"
            );
            return;
        }
        let Some(mut runtime) = self.runtimes.borrow_mut().remove(&outcome.app_id) else {
            return;
        };

        runtime.pending = None;
        runtime.brand = Some(outcome.brand);
        runtime.child = outcome.child;
        runtime.main = outcome.main;
        runtime.windows = outcome.windows;
        runtime.phase = if runtime.windows.is_empty() {
            Phase::Launching
        } else {
            Phase::Running
        };

        if let Err(error) =
            runtime
                .profile
                .record_selected(outcome.brand, &outcome.executable, &outcome.version)
        {
            tracing::warn!(%error, "could not record the browser choice for this profile");
        }

        let became_active = runtime.phase == Phase::Running;
        let app_id = runtime.app_id;
        if outcome.adopted {
            tracing::info!(%app_id, "adopted an existing browser window instead of launching");
        }
        self.runtimes.borrow_mut().insert(app_id, runtime);

        if became_active {
            self.transition(app_id, &[AppState::Active], "browser window attributed");
            self.refresh();
        }
    }

    fn apply_launch_failure(self: &Rc<Self>, app_id: Uuid, generation: u64, message: &str) {
        let matches = self
            .runtimes
            .borrow()
            .get(&app_id)
            .is_some_and(|runtime| runtime.generation == generation);
        if !matches {
            return;
        }
        self.runtimes.borrow_mut().remove(&app_id);
        tracing::error!(%app_id, %message, "chromium launch failed");
        self.fail(app_id, message, false);
    }

    fn apply_scan(self: &Rc<Self>, report: ScanReport) {
        if let Some(error) = &report.x11_error {
            if !self.x11_warned.replace(true) {
                tracing::warn!(%error, "cannot read the X11 window list");
            }
        } else {
            self.x11_warned.set(false);
        }

        for observation in report.observations {
            self.apply_observation(observation);
        }
    }

    fn apply_observation(self: &Rc<Self>, observation: Observation) {
        let mut ended: Option<(Uuid, End)> = None;
        let mut activated: Option<Uuid> = None;
        let mut idled: Option<Uuid> = None;
        {
            let mut runtimes = self.runtimes.borrow_mut();
            let Some(runtime) = runtimes.get_mut(&observation.app_id) else {
                return;
            };
            if runtime.generation != observation.generation {
                tracing::debug!(
                    app = %observation.app_id,
                    "dropping a monitor event from a replaced runtime generation"
                );
                return;
            }
            if runtime.pending.is_some() {
                tracing::debug!(app = %observation.app_id, "scan for a launch that is still in flight");
                return;
            }
            tracing::debug!(
                app = %observation.app_id,
                main_alive = observation.main_alive,
                windows = observation.windows.len(),
                phase = ?runtime.phase,
                "chromium observation"
            );

            if observation.main.is_some() {
                runtime.main = observation.main;
            } else if !observation.main_alive {
                runtime.main = None;
            }
            runtime.windows = observation.windows.clone();

            match runtime.phase {
                Phase::Launching => {
                    if !runtime.windows.is_empty() {
                        runtime.phase = Phase::Running;
                        runtime.empty_polls = 0;
                        activated = Some(runtime.app_id);
                    } else if !observation.main_alive {
                        ended = Some((
                            runtime.app_id,
                            End::Crashed("the browser exited before its window appeared".into()),
                        ));
                    }
                }
                Phase::Running => {
                    if runtime.windows.is_empty() {
                        runtime.empty_polls += 1;
                    } else {
                        runtime.empty_polls = 0;
                    }

                    if !observation.main_alive {
                        ended = Some((runtime.app_id, classify_exit(runtime, &observation)));
                    } else if runtime.empty_polls >= EMPTY_POLL_LIMIT {
                        // The window is gone but the browser is not: it has not
                        // been destroyed, so it is idle, not unloaded. Two
                        // empty polls absorb the moments during a normal
                        // shutdown when the window is already gone and the
                        // process is still on its way out.
                        runtime.phase = Phase::Idle;
                        idled = Some(runtime.app_id);
                    }
                }
                Phase::Idle => {
                    if !runtime.windows.is_empty() {
                        runtime.phase = Phase::Running;
                        runtime.empty_polls = 0;
                        activated = Some(runtime.app_id);
                    } else if !observation.main_alive {
                        ended = Some((runtime.app_id, classify_exit(runtime, &observation)));
                    }
                }
            }
        }

        if let Some(app_id) = activated {
            self.transition(app_id, &[AppState::Active], "browser window attributed");
            self.refresh();
            return;
        }

        if let Some(app_id) = idled {
            self.transition(
                app_id,
                &[AppState::Idle],
                "the application window closed; the browser process is still running",
            );
            self.refresh();
            return;
        }

        let Some((app_id, end)) = ended else {
            return;
        };

        if self
            .runtimes
            .borrow()
            .get(&app_id)
            .is_some_and(|runtime| runtime.phase == Phase::Launching)
        {
            // A launch that never produced a window is a failed launch, not a
            // crash of a running application.
            self.runtimes.borrow_mut().remove(&app_id);
            self.fail(
                app_id,
                "the browser exited before its window appeared",
                false,
            );
            return;
        }

        self.runtimes.borrow_mut().remove(&app_id);
        match end {
            End::Unloaded(details) => {
                self.transition(app_id, &[AppState::Unloading, AppState::Unloaded], details);
            }
            End::Crashed(message) => {
                self.fail(app_id, &message, true);
            }
        }
        self.refresh();
    }

    /// Records `Error` and tells the user, without retrying anything.
    fn fail(self: &Rc<Self>, app_id: Uuid, message: &str, crashed: bool) {
        let (target, detail) = if crashed {
            (AppState::Crashed, message)
        } else {
            (AppState::Error, message)
        };
        // A failed *attempt* on an `Idle` application is not a lost runtime: the
        // browser it describes may still be running without a window, and `Idle`
        // has no `Error` edge because that claim would be a guess. A crash is
        // different — `Idle → Crashed` is exactly the real evidence.
        let current = self
            .context
            .borrow()
            .upgrade()
            .and_then(|context| context.registry.borrow().state(app_id).ok());
        if crashed || current != Some(AppState::Idle) {
            self.transition(app_id, &[target], detail);
        }
        if let Some(context) = self.context.borrow().upgrade() {
            context.refresh_dashboard();
            let title = if crashed {
                "The application stopped"
            } else {
                "Could not start the application"
            };
            context.report_problem(title, message);
        }
    }

    fn transition(&self, app_id: Uuid, states: &[AppState], details: &str) {
        let Some(context) = self.context.borrow().upgrade() else {
            return;
        };
        let mut registry = context.registry.borrow_mut();
        if registry.get_app(app_id).ok().flatten().is_none() {
            tracing::info!(%app_id, "application no longer exists; dropping its runtime state");
            return;
        }
        for next in states {
            if let Err(error) = registry.transition(app_id, *next, Some(details)) {
                tracing::warn!(%error, state = next.as_str(), "lifecycle transition refused");
            }
        }
    }

    fn refresh(&self) {
        if let Some(context) = self.context.borrow().upgrade() {
            context.refresh_dashboard();
        }
    }
}

enum End {
    Unloaded(&'static str),
    Crashed(String),
}

/// Tells a normal browser shutdown from an abrupt one.
///
/// * The child exit status is authoritative when NEXUS owns the real browser
///   process (Chrome's wrapper `exec`s, so a signal or a non-zero status means
///   the browser did not shut down normally).
/// * Otherwise Chromium's `SingletonLock` decides: a clean shutdown removes it,
///   an abrupt termination leaves it behind. Brave's wrapper masks the browser's
///   exit status with `|| true`, so this is the only signal available there.
fn classify_exit(runtime: &mut Runtime, observation: &Observation) -> End {
    if let Some(child) = runtime.child.as_mut() {
        if let Ok(Some(status)) = child.try_wait() {
            if !status.success() {
                return End::Crashed(format!("the browser exited with {status}"));
            }
        }
    }
    if observation.lock_present {
        let owner = observation
            .lock_owner
            .map(|pid| format!(" (singleton lock still names pid {pid})"))
            .unwrap_or_default();
        return End::Crashed(format!(
            "the browser stopped without releasing its profile{owner}, which is how an abrupt \
             termination looks"
        ));
    }
    End::Unloaded("the browser shut down and released its profile")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_state_has_a_defined_launch_entry() {
        assert_eq!(
            entry_transitions(AppState::Installed),
            Some(vec![AppState::Launching])
        );
        assert_eq!(
            entry_transitions(AppState::Unloaded),
            Some(vec![AppState::Launching])
        );
        assert_eq!(
            entry_transitions(AppState::Error),
            Some(vec![AppState::Launching])
        );
        assert_eq!(
            entry_transitions(AppState::Crashed),
            Some(vec![AppState::Recovering])
        );
        // A row that claims to be running with no runtime is a stale NEXUS row.
        assert_eq!(
            entry_transitions(AppState::Active),
            Some(vec![AppState::Crashed, AppState::Recovering])
        );
        // `Idle` may still be accurate: the browser can be alive without a
        // window. The launch reconciles the process before spawning anything.
        assert_eq!(entry_transitions(AppState::Idle), Some(Vec::new()));
        // Resuming keeps the state that is already recorded.
        assert_eq!(entry_transitions(AppState::Launching), Some(Vec::new()));
        assert_eq!(entry_transitions(AppState::Recovering), Some(Vec::new()));
        assert_eq!(entry_transitions(AppState::Unloading), None);
    }

    #[test]
    fn entry_transitions_are_valid_in_order() {
        for state in AppState::ALL {
            let Some(states) = entry_transitions(state) else {
                continue;
            };
            let mut current = state;
            for next in states {
                current
                    .check_transition(next)
                    .unwrap_or_else(|error| panic!("{state:?}: {error}"));
                current = next;
            }
        }
    }

    #[test]
    fn launch_arguments_are_exactly_the_reviewed_set() {
        let args = launch_args(
            Path::new("/home/user/.local/share/nexus/profiles/abc/chromium"),
            "https://example.com/inbox?x=1&y=2",
        )
        .unwrap();
        let args: Vec<String> = args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();

        assert_eq!(
            args,
            vec![
                "--user-data-dir=/home/user/.local/share/nexus/profiles/abc/chromium".to_string(),
                "--app=https://example.com/inbox?x=1&y=2".to_string(),
                "--ozone-platform=x11".to_string(),
                "--no-first-run".to_string(),
                "--no-default-browser-check".to_string(),
            ]
        );
        // No remote debugging, no sandbox relaxation, no window-size override.
        for forbidden in [
            "--remote-debugging-port",
            "--no-sandbox",
            "--disable-web-security",
            "--user-data-dir=/home/user/.config",
        ] {
            assert!(
                !args.iter().any(|arg| arg == forbidden),
                "{forbidden} must never be passed"
            );
        }
    }

    #[test]
    fn a_url_is_always_one_argument_even_with_metacharacters() {
        let args = launch_args(
            Path::new("/tmp/profile with spaces/chromium"),
            "https://example.com/?q=$(touch /tmp/pwned)&next=1",
        )
        .unwrap();
        assert_eq!(args.len(), 5);
        assert_eq!(
            args[1],
            OsString::from("--app=https://example.com/?q=$(touch /tmp/pwned)&next=1")
        );
        assert_eq!(
            args[0],
            OsString::from("--user-data-dir=/tmp/profile with spaces/chromium")
        );
    }

    #[test]
    fn a_non_web_url_is_refused_before_a_browser_exists() {
        assert!(launch_args(Path::new("/tmp/p"), "file:///etc/passwd").is_err());
        assert!(launch_args(Path::new("/tmp/p"), "javascript:alert(1)").is_err());
        assert!(launch_args(Path::new("/tmp/p"), "not a url").is_err());
    }

    #[test]
    fn brands_have_distinct_executables_and_window_classes() {
        assert_ne!(
            Brand::Chrome.executable_names()[0],
            Brand::Brave.executable_names()[0]
        );
        assert_ne!(Brand::Chrome.window_class(), Brand::Brave.window_class());
        assert_eq!(Brand::parse("brave"), Some(Brand::Brave));
        assert_eq!(Brand::parse("chromium"), None);
        for brand in Brand::ALL {
            assert!(!brand.process_basenames().is_empty());
            assert!(brand.executable_names().iter().all(|name| !name.is_empty()));
        }
    }
}
