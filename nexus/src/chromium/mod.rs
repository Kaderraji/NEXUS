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
//! ## Lifecycle routing (M3.3)
//!
//! No state is written from a guess. Every request first **probes** (see
//! [`owner`]), then asks the coordinator's pure table what that evidence means,
//! commits the plan through the registry, and only then performs the action:
//!
//! ```text
//! probe → decide(state, Chromium, Request/Reconcile) → commit_plan → accept
//!       → Spawn (launch) | Track (adopt, start nothing) | None | Refused
//! scan  → decide_observed → commit_plan → accept_for(token)   (terminal retires)
//! ```
//!
//! Consequences that the older adapter got wrong:
//!
//! * A restart never writes a false `Crashed`: the row is probed first and a
//!   positively attributed runtime is adopted with a zero-step plan.
//! * A failed X11 enumeration is `Uncertain`, never an empty window list, so it
//!   can never debounce into `Idle`.
//! * Incomplete ownership evidence refuses launch and adoption, and allocates or
//!   retires no token.
//! * A terminal plan retires the callback token through `accept_for` and the
//!   verified process identity stays in the coordinator, so a later request can
//!   re-adopt the live process with a fresh generation.
//!
//! Closing the window while the browser keeps running is `Active → Idle`: the
//! process, its profile and its identity are untouched, so nothing was unloaded.
//! The runtime only ends when the browser itself does, which is
//! `Idle → Unloading → Unloaded` for a clean shutdown and `Idle → Crashed`
//! otherwise.
//!
//! ## Threads
//!
//! GTK stays on the main context. `/proc`/X11 probing, executable discovery and
//! the browser launch run on one worker thread, driven by explicit requests;
//! results come back through a channel that the main context drains. Nothing here
//! polls on its own, and nothing touches a GTK object off the main thread.

pub mod discovery;
pub mod exec;
pub mod owner;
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
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::application::AppContext;
use crate::core::coordinator::{
    self, Action, Decision, Engine, Intent, LifecycleCoordinator, Observation, Plan, Presence,
    RuntimeIdentity, RuntimeToken, Trigger, Uncertainty,
};
use crate::core::lifecycle::AppState;
use crate::error::NexusError;
use crate::models::app::{validate_web_url, AppConfig, BrowserEngine};
use owner::EvidenceSource;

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
///
/// This is observation policy for a *successful* empty enumeration only. A
/// failed enumeration is never counted here (M3.3 §5).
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Launching,
    Running,
    /// The browser process is alive but no application window is attributed.
    /// The runtime is still ours: the process, its profile and its identity are
    /// unchanged, so this is `Idle`, not `Unloaded`.
    Idle,
}

/// Whether this process started the runtime or adopted one that already ran.
///
/// The startup deadline belongs to a spawn only. An adopted runtime is a
/// positively verified live process; a missing window is an observation gap,
/// not a failed launch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RuntimeOrigin {
    Spawned,
    Adopted,
}

/// Bounded startup-reconciliation retry policy.
///
/// Chrome can briefly expose a second verified main process while it starts.
/// That observation is ambiguous, not a competing owner, so a later complete
/// observation must be allowed to adopt. Twelve attempts, half a second apart,
/// cover the startup transient without polling forever.
const RECONCILE_RETRY_LIMIT: u32 = 12;
const RECONCILE_RETRY_DELAY: Duration = Duration::from_millis(500);
const RECONCILE_RETRY_TICK: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReconcileOutcome {
    ResolutionObserved,
    Uncertain,
    Skipped,
}

#[derive(Debug, Clone, Copy)]
struct ReconcileRetry {
    attempts: u32,
    next_at: Instant,
}

/// Only rows that claim a runtime are reconciled.
fn reconcile_state_eligible(state: AppState) -> bool {
    matches!(
        state,
        AppState::Launching
            | AppState::Recovering
            | AppState::Active
            | AppState::Idle
            | AppState::Unloading
    )
}

fn next_reconcile_attempt(attempts: u32) -> Option<u32> {
    (attempts < RECONCILE_RETRY_LIMIT).then_some(attempts + 1)
}

/// The monitor phase of an adopted runtime.
///
/// A window that is not attributed yet does not make the runtime a failed
/// launch, so an adopted runtime starts `Idle` and the scans look for a window.
fn phase_after_bind(windows: usize) -> Phase {
    if windows > 0 {
        Phase::Running
    } else {
        Phase::Idle
    }
}

/// Only a runtime this process spawned has a startup deadline.
fn startup_deadline_applies(origin: RuntimeOrigin, phase: Phase) -> bool {
    origin == RuntimeOrigin::Spawned && phase == Phase::Launching
}

struct Runtime {
    app_id: Uuid,
    /// The coordinator's authority to observe this runtime. Replaced only by a
    /// new `Spawn`/`Track`; retired by a terminal plan.
    token: RuntimeToken,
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
    origin: RuntimeOrigin,
}

impl Runtime {
    fn user_data_dir(&self) -> &Path {
        self.profile.user_data_dir()
    }
}

/// The coordinator's opaque identity for a Chromium process.
fn runtime_identity(identity: ProcessIdentity) -> RuntimeIdentity {
    RuntimeIdentity {
        handle: u64::from(identity.pid),
        incarnation: identity.start_ticks,
    }
}

enum WorkRequest {
    Probe(Box<ProbeRequest>),
    Launch(Box<LaunchRequest>),
    Scan(ScanRequest),
}

struct ProbeRequest {
    app_id: Uuid,
    profile: ChromiumProfile,
    /// The browser recorded for this profile, if any.
    recorded: Option<(Brand, PathBuf)>,
    /// A verified lock-owner sample from an earlier probe.
    sample: Option<owner::OwnerSample>,
}

struct LaunchRequest {
    app_id: Uuid,
    generation: u64,
    url: String,
    profile: ChromiumProfile,
    brand: Brand,
    executable: PathBuf,
    version: String,
}

struct ScanRequest {
    /// Binds this dispatch to exactly one in-flight state. A response from a
    /// previous worker generation can never clear a newer scan.
    scan_id: u64,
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
    Probed(Box<ProbeOutcome>),
    ProbeUnavailable {
        app_id: Uuid,
        message: String,
    },
    Launched(Box<LaunchOutcome>),
    LaunchFailed {
        app_id: Uuid,
        generation: u64,
        message: String,
        alive: bool,
        identity: Option<ProcessIdentity>,
    },
    Scanned(ScanReport),
}

/// A completed probe: everything the main context needs to decide.
struct ProbeOutcome {
    app_id: Uuid,
    brand: Brand,
    executable: PathBuf,
    version: String,
    profile: ChromiumProfile,
    inspection: owner::Inspection,
}

struct LaunchOutcome {
    app_id: Uuid,
    generation: u64,
    /// The process NEXUS started. NEXUS never signals it; the handle exists so a
    /// non-zero exit status can classify the end and the child can be reaped.
    child: Option<Child>,
    main: Option<ProcessIdentity>,
    windows: Vec<u64>,
}

struct ScanReport {
    scan_id: u64,
    observations: Vec<ScanObservation>,
    window_failure: Option<String>,
}

/// One tracked runtime's scanner evidence.
struct ScanObservation {
    app_id: Uuid,
    generation: u64,
    main: Option<ProcessIdentity>,
    liveness: process::Liveness,
    windows: Vec<u64>,
    /// The window enumeration failed this round.
    window_failure: bool,
    lock_present: bool,
    /// Set when NEXUS cannot decide from this evidence (unreadable `/proc`, a
    /// replacement owner, an unreadable lock during a dead-owner check).
    uncertain: Option<Uncertainty>,
}

/// Resolves the browser a probe should use: the recorded one, or the default.
fn resolve_browser(
    recorded: &Option<(Brand, PathBuf)>,
) -> std::result::Result<(Brand, PathBuf, String), String> {
    match recorded {
        Some((brand, executable)) => discovery::verify_recorded(*brand, executable)
            .map(|found| (found.brand, found.executable, found.version))
            .map_err(|error| error.to_string()),
        None => {
            let search = Search::from_environment();
            discovery::discover_default_in(&search)
                .map(|found| (found.brand, found.executable, found.version))
                .map_err(|error| error.describe(&search))
        }
    }
}

/// Runs in the worker thread: read ownership and window evidence, start nothing.
fn probe(request: ProbeRequest) -> Response {
    let (brand, executable, version) = match resolve_browser(&request.recorded) {
        Ok(found) => found,
        Err(message) => {
            return Response::ProbeUnavailable {
                app_id: request.app_id,
                message,
            }
        }
    };

    let window_evidence = window_evidence();
    let inspection = owner::inspect(
        &owner::LiveSource,
        request.profile.user_data_dir(),
        brand,
        &request.profile.singleton_lock(),
        request.sample,
        &window_evidence,
    );

    Response::Probed(Box::new(ProbeOutcome {
        app_id: request.app_id,
        brand,
        executable,
        version,
        profile: request.profile,
        inspection,
    }))
}

/// One window enumeration. A failure is carried as evidence, never as an empty
/// list: the two mean different things.
fn window_evidence() -> owner::WindowEvidence {
    match x11::list_windows() {
        Ok(windows) => owner::WindowEvidence::Complete(windows),
        Err(error) => owner::WindowEvidence::Unavailable(error),
    }
}

/// Runs in the worker thread: spawn a browser NEXUS has decided to start.
///
/// The ownership guard is repeated here on purpose: a browser may have started
/// between the probe and this spawn, and a second instance would break the
/// per-profile singleton contract.
fn launch(request: LaunchRequest) -> Response {
    let existing = process::find_by_profile(request.profile.user_data_dir(), request.brand);
    if let Some(existing) = existing.first() {
        return Response::LaunchFailed {
            app_id: request.app_id,
            generation: request.generation,
            message: format!(
                "{} started with this application's profile while the launch was being prepared \
                 (pid {}); NEXUS will not start a second instance and will not stop that process",
                request.brand.label(),
                existing.identity.pid
            ),
            alive: true,
            identity: Some(existing.identity),
        };
    }

    let arguments = match launch_args(request.profile.user_data_dir(), &request.url) {
        Ok(arguments) => arguments,
        Err(error) => {
            return Response::LaunchFailed {
                app_id: request.app_id,
                generation: request.generation,
                message: error.to_string(),
                alive: false,
                identity: None,
            }
        }
    };

    // No shell: the executable is a resolved path and the URL is one argument.
    let child = Command::new(&request.executable)
        .args(&arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let child = match child {
        Ok(child) => child,
        Err(error) => {
            return Response::LaunchFailed {
                app_id: request.app_id,
                generation: request.generation,
                message: format!("cannot start '{}': {error}", request.executable.display()),
                alive: false,
                identity: None,
            }
        }
    };

    // The main process may already be visible; if not, the monitor finds it.
    let main = process::main_process(request.profile.user_data_dir(), request.brand)
        .map(|process| process.identity);
    let windows = main
        .map(|main| {
            x11::app_windows_of(main.pid, request.brand)
                .map(|windows| windows.into_iter().map(|window| window.id).collect())
                .unwrap_or_default()
        })
        .unwrap_or_default();

    tracing::info!(
        app = %request.app_id,
        brand = request.brand.as_str(),
        executable = %request.executable.display(),
        version = %request.version,
        child = child.id(),
        "chromium runtime launched"
    );

    Response::Launched(Box::new(LaunchOutcome {
        app_id: request.app_id,
        generation: request.generation,
        child: Some(child),
        main,
        windows,
    }))
}

/// Test-only pause point inside the worker's scan.
///
/// It lets a unit test hold one scan in flight at a known point. The gate is
/// armed for one exact scan identity, so a concurrently running test can never
/// be paused by it. It is compiled only for this crate's own tests and is inert
/// unless a test arms a matching scan id.
#[cfg(test)]
pub(crate) struct ScanTestGate {
    state: std::sync::Mutex<(bool, bool)>,
    changed: std::sync::Condvar,
}

#[cfg(test)]
impl ScanTestGate {
    pub(crate) fn new() -> Self {
        Self {
            state: std::sync::Mutex::new((false, false)),
            changed: std::sync::Condvar::new(),
        }
    }

    /// Announces arrival and waits for the release, with a 30 s bound so a
    /// broken test can never hang the worker forever.
    fn enter(&self) {
        let deadline = Instant::now() + Duration::from_secs(30);
        let mut state = self.state.lock().unwrap();
        state.0 = true;
        self.changed.notify_all();
        while !state.1 {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            let (guard, timeout) = self.changed.wait_timeout(state, left).unwrap();
            state = guard;
            if timeout.timed_out() {
                break;
            }
        }
    }

    /// Blocks until the scan has reached the pause point.
    pub(crate) fn wait_until_entered(&self) {
        let deadline = Instant::now() + Duration::from_secs(30);
        let mut state = self.state.lock().unwrap();
        while !state.0 {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            let (guard, _) = self.changed.wait_timeout(state, left).unwrap();
            state = guard;
        }
    }

    pub(crate) fn release(&self) {
        let mut state = self.state.lock().unwrap();
        state.1 = true;
        self.changed.notify_all();
    }
}

#[cfg(test)]
static SCAN_TEST_GATE: std::sync::Mutex<Option<(u64, std::sync::Arc<ScanTestGate>)>> =
    std::sync::Mutex::new(None);

#[cfg(test)]
fn arm_scan_gate(scan_id: u64, gate: std::sync::Arc<ScanTestGate>) {
    *SCAN_TEST_GATE.lock().unwrap() = Some((scan_id, gate));
}

/// Consumes the armed gate when it belongs to this dispatch.
#[cfg(test)]
fn take_scan_gate(scan_id: u64) -> Option<std::sync::Arc<ScanTestGate>> {
    let mut armed = SCAN_TEST_GATE.lock().unwrap();
    match armed.as_ref() {
        Some((id, _)) if *id == scan_id => armed.take().map(|(_, gate)| gate),
        _ => None,
    }
}

/// Runs in the worker thread: one `/proc` and one window scan for tracked
/// runtimes.
fn scan(request: ScanRequest) -> Response {
    #[cfg(test)]
    if let Some(gate) = take_scan_gate(request.scan_id) {
        gate.enter();
    }

    let evidence = window_evidence();
    let window_failure = match &evidence {
        owner::WindowEvidence::Complete(_) => None,
        owner::WindowEvidence::Unavailable(error) => Some(error.to_string()),
    };

    let mut observations = Vec::new();
    for target in request.targets {
        let mut uncertain = None;
        let main = match target.main {
            Some(identity) => match process::liveness(&identity) {
                process::Liveness::Alive => Some(identity),
                process::Liveness::Unknown => {
                    uncertain = Some(Uncertainty::EvidenceUnavailable);
                    Some(identity)
                }
                process::Liveness::Dead => {
                    // The identity is gone. Before recording an end, check
                    // whether a different verified owner took the profile: that
                    // is a conflicting snapshot, not a crash.
                    let inspection = owner::inspect(
                        &owner::LiveSource,
                        &target.user_data_dir,
                        target.brand,
                        &target.lock,
                        None,
                        &evidence,
                    );
                    if inspection.adoption_allowed() {
                        uncertain = Some(Uncertainty::ConflictingIdentity);
                    } else if let Presence::Uncertain { reason } = inspection.presence {
                        uncertain = Some(reason);
                    }
                    None
                }
            },
            None => {
                // A launch whose browser had not appeared yet: look for it.
                let inspection = owner::inspect(
                    &owner::LiveSource,
                    &target.user_data_dir,
                    target.brand,
                    &target.lock,
                    None,
                    &evidence,
                );
                match inspection.presence {
                    Presence::LiveWindow { .. } | Presence::LiveWindowless => inspection.identity,
                    Presence::Uncertain { reason } => {
                        uncertain = Some(reason);
                        None
                    }
                    Presence::NoRuntime | Presence::Gone { .. } => None,
                }
            }
        };

        let liveness = match (main, uncertain) {
            (Some(_), Some(Uncertainty::EvidenceUnavailable)) => process::Liveness::Unknown,
            (Some(identity), _) => process::liveness(&identity),
            (None, _) => process::Liveness::Dead,
        };
        let windows = match main {
            Some(identity) if liveness == process::Liveness::Alive => {
                evidence.windows_of(identity, target.brand)
            }
            _ => Vec::new(),
        };
        let lock_present = !matches!(
            owner::LiveSource.lock(&target.lock),
            owner::LockRead::Absent
        );

        observations.push(ScanObservation {
            app_id: target.app_id,
            generation: target.generation,
            main,
            liveness,
            windows,
            window_failure: window_failure.is_some(),
            lock_present,
            uncertain,
        });
    }

    Response::Scanned(ScanReport {
        scan_id: request.scan_id,
        observations,
        window_failure,
    })
}

fn run_worker(requests: Receiver<WorkRequest>, responses: Sender<Response>) {
    while let Ok(request) = requests.recv() {
        let response = match request {
            WorkRequest::Probe(request) => probe(*request),
            WorkRequest::Launch(request) => launch(*request),
            WorkRequest::Scan(request) => scan(request),
        };
        if responses.send(response).is_err() {
            break;
        }
    }
}

/// Manages the external Chromium runtimes of this NEXUS process.
pub struct ChromiumHost {
    runtimes: RefCell<HashMap<Uuid, Runtime>>,
    /// Requests whose probe is in flight, before any runtime exists.
    probes: RefCell<HashMap<Uuid, Instant>>,
    /// Verified lock-owner samples, kept per application across probes so a
    /// reused PID can later be classified as verified death.
    samples: RefCell<HashMap<Uuid, owner::OwnerSample>>,
    /// Problems already reported, keyed by application and title. The episode
    /// separates two occurrences of the same title across a confirmed recovery,
    /// so a monitor failure is deduplicated only within one failure episode.
    reported: RefCell<HashMap<(Uuid, String), u64>>,
    coordinator: RefCell<LifecycleCoordinator>,
    context: RefCell<Weak<AppContext>>,
    requests: RefCell<Option<Sender<WorkRequest>>>,
    responses: RefCell<Option<Receiver<Response>>>,
    /// The worker thread, kept so a panic or normal exit is observable even
    /// while no request is being dispatched.
    worker: RefCell<Option<JoinHandle<()>>>,
    timer: RefCell<Option<glib::SourceId>>,
    ticks: Cell<u32>,
    /// The scan this host is waiting for, if any. It is bound to the exact
    /// dispatch rather than a boolean, so an old response cannot clear it.
    scan_in_flight: Cell<Option<u64>>,
    next_scan_id: Cell<u64>,
    x11_warned: Cell<bool>,
    /// Bumped for every application after a successful scan. A monitor failure
    /// after that point is a new episode and must be reportable again.
    monitor_episode: RefCell<HashMap<Uuid, u64>>,
    /// Applications whose startup reconciliation is still ambiguous. Bounded,
    /// cancelled by any newer binding or request.
    reconcile_retries: RefCell<HashMap<Uuid, ReconcileRetry>>,
    reconcile_timer: RefCell<Option<glib::SourceId>>,
}

impl ChromiumHost {
    pub fn new() -> Rc<Self> {
        Rc::new(Self {
            runtimes: RefCell::new(HashMap::new()),
            probes: RefCell::new(HashMap::new()),
            samples: RefCell::new(HashMap::new()),
            reported: RefCell::new(HashMap::new()),
            monitor_episode: RefCell::new(HashMap::new()),
            reconcile_retries: RefCell::new(HashMap::new()),
            reconcile_timer: RefCell::new(None),
            coordinator: RefCell::new(LifecycleCoordinator::new()),
            context: RefCell::new(Weak::new()),
            requests: RefCell::new(None),
            responses: RefCell::new(None),
            worker: RefCell::new(None),
            timer: RefCell::new(None),
            ticks: Cell::new(0),
            scan_in_flight: Cell::new(None),
            next_scan_id: Cell::new(0),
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
    /// Nothing is written and nothing is spawned here: the request probes the
    /// runtime first, and the probe's evidence decides whether to launch, adopt
    /// or refuse. The returned error is only for the immediate cases known before
    /// the probe starts (missing profile, unusable state).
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
        if self.probes.borrow().contains_key(&config.id) {
            tracing::debug!(app = %config.id, "a runtime probe is already in flight");
            return Ok(());
        }
        // A user request is fresher evidence than a startup retry.
        self.reconcile_retries.borrow_mut().remove(&config.id);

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

        if state == AppState::Unloading {
            return Err(ChromiumError::Message(format!(
                "{} is still unloading; open it again once it has stopped",
                app.name
            )));
        }

        let chromium_profile = {
            let registry = context.registry.borrow();
            ChromiumProfile::prepare(registry.profile_store(), app.id, &profile)?
        };
        let selected = chromium_profile.selected()?;

        self.ensure_worker();
        self.ensure_monitor();
        self.probes.borrow_mut().insert(app.id, Instant::now());

        let request = WorkRequest::Probe(Box::new(ProbeRequest {
            app_id: app.id,
            recorded: selected.map(|selected| (selected.brand, PathBuf::from(selected.executable))),
            sample: self.samples.borrow().get(&app.id).copied(),
            profile: chromium_profile,
        }));
        if let Err(error) = self.send(request) {
            self.probes.borrow_mut().remove(&app.id);
            return Err(error);
        }

        context.refresh_dashboard();
        tracing::info!(app = %app.id, engine = "chromium", "runtime probe requested");
        Ok(())
    }

    /// Probes every Chromium row that claims a runtime, before any recovery
    /// transition exists.
    ///
    /// A positively attributed runtime is adopted with a zero-step plan (no
    /// `Crashed`, no spawn); an uncertain probe writes nothing. When the evidence
    /// is ambiguous, a bounded retry re-probes with fresh evidence instead of
    /// giving up after one observation: Chrome can briefly expose a second main
    /// process during startup, and that is not a reason to leave a live runtime
    /// unmanaged. A genuinely competing owner stays uncertain and is never
    /// adopted. No process is ever started here — `decide_reconcile` truncates
    /// any spawn tail.
    pub fn reconcile(self: &Rc<Self>) {
        let Some(context) = self.context.borrow().upgrade() else {
            return;
        };
        let apps = match context.registry.borrow().list_apps() {
            Ok(apps) => apps,
            Err(error) => {
                tracing::warn!(%error, "cannot list applications for startup reconciliation");
                return;
            }
        };

        let mut ambiguous = Vec::new();
        for app in apps {
            if self.reconcile_app(&app) == ReconcileOutcome::Uncertain {
                ambiguous.push(app.id);
            }
        }
        for app_id in ambiguous {
            tracing::info!(
                %app_id,
                max_attempts = RECONCILE_RETRY_LIMIT,
                delay_ms = RECONCILE_RETRY_DELAY.as_millis(),
                "runtime evidence is ambiguous; reconciliation will retry"
            );
            self.schedule_reconcile_retry(app_id, 1);
        }
        self.arm_reconcile_timer();
    }

    /// One reconciliation pass for one application.
    ///
    /// All guards are released before `apply_plan` refreshes the dashboard, so a
    /// retry can run from the main context without re-entering a borrow.
    fn reconcile_app(self: &Rc<Self>, app: &AppConfig) -> ReconcileOutcome {
        if app.engine != BrowserEngine::Chromium {
            return ReconcileOutcome::Skipped;
        }
        // A tracked runtime or an in-flight probe is newer than this pass. Never
        // re-adopt it or allocate a second generation from a stale observation.
        if self.runtimes.borrow().contains_key(&app.id)
            || self.probes.borrow().contains_key(&app.id)
        {
            return ReconcileOutcome::Skipped;
        }
        let Some(context) = self.context.borrow().upgrade() else {
            return ReconcileOutcome::Skipped;
        };
        let state = match context.registry.borrow().state(app.id) {
            Ok(state) => state,
            Err(error) => {
                tracing::warn!(app = %app.id, %error, "cannot read the lifecycle state");
                return ReconcileOutcome::Skipped;
            }
        };
        if !reconcile_state_eligible(state) {
            return ReconcileOutcome::Skipped;
        }

        let profile = {
            let registry = context.registry.borrow();
            match registry
                .profile(app.id)
                .ok()
                .flatten()
                .map(|profile| ChromiumProfile::prepare(registry.profile_store(), app.id, &profile))
            {
                Some(Ok(profile)) => profile,
                Some(Err(error)) => {
                    tracing::warn!(app = %app.id, %error, "cannot prepare the profile for reconciliation");
                    return ReconcileOutcome::Skipped;
                }
                None => return ReconcileOutcome::Skipped,
            }
        };
        let recorded = match profile.selected() {
            Ok(selected) => {
                selected.map(|selected| (selected.brand, PathBuf::from(selected.executable)))
            }
            Err(error) => {
                tracing::warn!(app = %app.id, %error, "cannot read the recorded browser");
                return ReconcileOutcome::Skipped;
            }
        };
        let (brand, _executable, _version) = match resolve_browser(&recorded) {
            Ok(found) => found,
            Err(message) => {
                tracing::warn!(app = %app.id, %message, "cannot resolve a browser for reconciliation");
                return ReconcileOutcome::Skipped;
            }
        };

        let evidence = window_evidence();
        let sample = self.samples.borrow().get(&app.id).copied();
        let inspection = owner::inspect(
            &owner::LiveSource,
            profile.user_data_dir(),
            brand,
            &profile.singleton_lock(),
            sample,
            &evidence,
        );
        if let Some(sample) = inspection.sample {
            self.samples.borrow_mut().insert(app.id, sample);
        }
        let uncertain = matches!(inspection.presence, Presence::Uncertain { .. });

        let decision = coordinator::decide(
            state,
            Engine::Chromium,
            &Trigger::Reconcile {
                presence: inspection.presence,
            },
        );
        debug_assert_ne!(
            decision.intent,
            Intent::Spawn,
            "reconciliation must never start a runtime"
        );

        let steps = steps_of(&decision);
        let committed = match context.registry.borrow_mut().commit_plan(app.id, &steps) {
            Ok(committed) => committed,
            Err(error) => {
                tracing::warn!(app = %app.id, %error, "reconciliation could not be recorded");
                return ReconcileOutcome::Skipped;
            }
        };
        match self.coordinator.borrow_mut().accept(committed, decision) {
            Ok(plan) => self.apply_plan(app.id, app, plan, Some(&inspection), None, Some(brand)),
            Err(error) => {
                tracing::error!(app = %app.id, %error, "reconciliation was refused");
                return ReconcileOutcome::Skipped;
            }
        }

        if uncertain {
            ReconcileOutcome::Uncertain
        } else {
            ReconcileOutcome::ResolutionObserved
        }
    }

    fn schedule_reconcile_retry(&self, app_id: Uuid, attempts: u32) {
        self.reconcile_retries.borrow_mut().insert(
            app_id,
            ReconcileRetry {
                attempts,
                next_at: Instant::now() + RECONCILE_RETRY_DELAY,
            },
        );
    }

    /// Arms the single retry timer. Idempotent while it is running; the callback
    /// holds only a weak handle, so dropping the host cancels the work safely.
    fn arm_reconcile_timer(self: &Rc<Self>) {
        if self.reconcile_retries.borrow().is_empty() || self.reconcile_timer.borrow().is_some() {
            return;
        }
        let weak = Rc::downgrade(self);
        let source = glib::timeout_add_local(RECONCILE_RETRY_TICK, move || {
            let Some(host) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            host.run_reconcile_retries();
            if host.reconcile_retries.borrow().is_empty() {
                *host.reconcile_timer.borrow_mut() = None;
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
        *self.reconcile_timer.borrow_mut() = Some(source);
    }

    /// Runs every retry that is due. A retry never overlaps work that already
    /// resolved the application: a tracked runtime or an in-flight probe cancels
    /// it, so an older observation cannot overwrite a newer result.
    fn run_reconcile_retries(self: &Rc<Self>) {
        let now = Instant::now();
        let due: Vec<(Uuid, u32)> = self
            .reconcile_retries
            .borrow()
            .iter()
            .filter(|(_, retry)| retry.next_at <= now)
            .map(|(app_id, retry)| (*app_id, retry.attempts))
            .collect();

        for (app_id, attempts) in due {
            if self.runtimes.borrow().contains_key(&app_id)
                || self.probes.borrow().contains_key(&app_id)
            {
                self.reconcile_retries.borrow_mut().remove(&app_id);
                tracing::debug!(%app_id, "a newer request resolved this application; retry dropped");
                continue;
            }
            let Some(context) = self.context.borrow().upgrade() else {
                self.reconcile_retries.borrow_mut().remove(&app_id);
                continue;
            };
            let app = match context.registry.borrow().get_app(app_id) {
                Ok(Some(app)) => app,
                Ok(None) => {
                    self.reconcile_retries.borrow_mut().remove(&app_id);
                    continue;
                }
                Err(error) => {
                    tracing::warn!(%app_id, %error, "cannot read the application for a retry");
                    self.reconcile_retries.borrow_mut().remove(&app_id);
                    continue;
                }
            };
            let state = match context.registry.borrow().state(app_id) {
                Ok(state) => state,
                Err(_) => {
                    self.reconcile_retries.borrow_mut().remove(&app_id);
                    continue;
                }
            };
            if !reconcile_state_eligible(state) {
                self.reconcile_retries.borrow_mut().remove(&app_id);
                continue;
            }

            match self.reconcile_app(&app) {
                ReconcileOutcome::Uncertain => match next_reconcile_attempt(attempts) {
                    Some(next) => self.schedule_reconcile_retry(app_id, next),
                    None => {
                        self.reconcile_retries.borrow_mut().remove(&app_id);
                        tracing::warn!(
                            %app_id,
                            attempts,
                            "reconciliation is still ambiguous after the bounded retries; \
                             open the application to probe again"
                        );
                    }
                },
                ReconcileOutcome::ResolutionObserved | ReconcileOutcome::Skipped => {
                    self.reconcile_retries.borrow_mut().remove(&app_id);
                }
            }
        }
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

    /// True while a runtime probe is in flight, before any runtime exists.
    pub fn is_probing(&self, app_id: Uuid) -> bool {
        self.probes.borrow().contains_key(&app_id)
    }

    /// The coordinator's current generation for an application, for tests.
    pub fn current_token(&self, app_id: Uuid) -> Option<RuntimeToken> {
        self.coordinator.borrow().current_token(app_id)
    }

    /// The identity the coordinator kept after a terminal plan retired the
    /// token, for tests and diagnostics.
    pub fn last_known_identity(&self, app_id: Uuid) -> Option<ProcessIdentity> {
        self.coordinator
            .borrow()
            .last_known_runtime(app_id)
            .and_then(|runtime| runtime.identity)
            .and_then(|identity| {
                Some(ProcessIdentity {
                    pid: u32::try_from(identity.handle).ok()?,
                    start_ticks: identity.incarnation,
                })
            })
    }

    /// Starts the single worker thread this host uses for probing, launching
    /// and scanning. Idempotent: repeated calls never create a second worker.
    ///
    /// Returns `false` when the thread could not be started. Callers that need
    /// monitoring treat that as an explicit, visible failure rather than as a
    /// successful monitor with no engine behind it.
    fn ensure_worker(&self) -> bool {
        self.reap_finished_worker();
        if self.requests.borrow().is_some() {
            return true;
        }
        let (request_sender, request_receiver) = mpsc::channel();
        let (response_sender, response_receiver) = mpsc::channel();
        let spawn = std::thread::Builder::new()
            .name("nexus-chromium".into())
            .spawn(move || run_worker(request_receiver, response_sender));
        match spawn {
            Ok(handle) => {
                *self.requests.borrow_mut() = Some(request_sender);
                *self.responses.borrow_mut() = Some(response_receiver);
                *self.worker.borrow_mut() = Some(handle);
                true
            }
            Err(error) => {
                tracing::error!(%error, "cannot start the chromium worker");
                false
            }
        }
    }

    /// Detaches the request/response channels and releases any scan bound to
    /// them. The worker may still be unwinding, so it is never joined here; the
    /// next tick starts a replacement.
    fn detach_worker(&self, reason: &str) {
        let had_scan = self.scan_in_flight.take().is_some();
        self.requests.borrow_mut().take();
        self.responses.borrow_mut().take();
        if self.worker.borrow_mut().take().is_some() {
            tracing::warn!(reason, had_scan, "detached the Chromium worker");
        } else if had_scan {
            tracing::warn!(reason, "released an in-flight scan after worker loss");
        }
    }

    /// Joins a worker that has already finished, without blocking the main
    /// context. This is how a panic or a channel-closed exit is noticed even
    /// when no request is being sent at that moment.
    fn reap_finished_worker(&self) {
        let finished = self
            .worker
            .borrow()
            .as_ref()
            .is_some_and(JoinHandle::is_finished);
        if !finished {
            return;
        }
        let handle = self.worker.borrow_mut().take();
        if let Some(handle) = handle {
            let _ = handle.join();
        }
        self.detach_worker("the Chromium worker thread finished");
    }

    /// Dispatches one request. A dead worker is detached so the next
    /// `ensure_worker` (the monitor retries every tick) can start a fresh one;
    /// the failure is returned, never swallowed by the caller.
    fn send(&self, request: WorkRequest) -> std::result::Result<(), ChromiumError> {
        let sender =
            self.requests.borrow().as_ref().cloned().ok_or_else(|| {
                ChromiumError::Message("the Chromium worker is not running".into())
            })?;
        match sender.send(request) {
            Ok(()) => Ok(()),
            Err(_) => {
                // The worker thread ended. Drop both channel halves and any
                // in-flight scan bound to it so a later `ensure_worker` can
                // create a replacement, and make the loss explicit to caller.
                self.detach_worker("the Chromium worker stopped before receiving a request");
                Err(ChromiumError::Message(
                    "the Chromium worker stopped; the request was not executed".into(),
                ))
            }
        }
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
        self.runtimes.borrow().is_empty() && self.probes.borrow().is_empty()
    }

    fn tick(self: &Rc<Self>) {
        self.reap_finished_worker();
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
        let mut disconnected = false;
        loop {
            match receiver.try_recv() {
                Ok(Response::Probed(outcome)) => self.apply_probe(*outcome),
                Ok(Response::ProbeUnavailable { app_id, message }) => {
                    self.probes.borrow_mut().remove(&app_id);
                    tracing::error!(app = %app_id, %message, "chromium probe could not start");
                    self.report(app_id, "Could not start the application", &message);
                }
                Ok(Response::Launched(outcome)) => self.apply_launch(*outcome),
                Ok(Response::LaunchFailed {
                    app_id,
                    generation,
                    message,
                    alive,
                    identity,
                }) => self.apply_launch_failure(app_id, generation, &message, alive, identity),
                Ok(Response::Scanned(report)) => {
                    let matches = self.scan_in_flight.get() == Some(report.scan_id);
                    if matches {
                        self.scan_in_flight.set(None);
                    } else {
                        tracing::debug!(
                            scan_id = report.scan_id,
                            current = ?self.scan_in_flight.get(),
                            "dropping a scan result from a superseded dispatch"
                        );
                    }
                    self.confirm_monitor_success(&report);
                    self.apply_scan(report);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        if disconnected {
            // The worker ended while this receiver was open. Every request it
            // accepted is gone with it, so nothing may remain in flight.
            self.scan_in_flight.set(None);
            self.detach_worker("the Chromium response channel disconnected");
        } else {
            *self.responses.borrow_mut() = Some(receiver);
        }
    }

    /// Stops tracking applications whose row was deleted.
    ///
    /// The browser is left exactly as it is: deleting an application never
    /// terminates a process and never removes profile data.
    fn prune_deleted(&self) {
        if self.runtimes.borrow().is_empty()
            && self.probes.borrow().is_empty()
            && self.reconcile_retries.borrow().is_empty()
        {
            return;
        }
        let Some(context) = self.context.borrow().upgrade() else {
            return;
        };
        let mut tracked: Vec<Uuid> = self.runtimes.borrow().keys().copied().collect();
        tracked.extend(self.probes.borrow().keys().copied());
        tracked.extend(self.reconcile_retries.borrow().keys().copied());
        tracked.sort_unstable();
        tracked.dedup();
        for app_id in tracked {
            let exists = context
                .registry
                .borrow()
                .get_app(app_id)
                .map(|app| app.is_some())
                .unwrap_or(true);
            if !exists {
                self.runtimes.borrow_mut().remove(&app_id);
                self.probes.borrow_mut().remove(&app_id);
                self.reconcile_retries.borrow_mut().remove(&app_id);
                self.samples.borrow_mut().remove(&app_id);
                self.clear_reported(app_id);
                tracing::info!(%app_id, "application deleted; stopped tracking its browser");
            }
        }
    }

    fn request_scan(&self) {
        self.reap_finished_worker();
        if self.scan_in_flight.get().is_some() {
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
                    generation: runtime.token.generation,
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
        // A runtime bound after a restart has no worker unless the bind (or
        // this monitor) started one. Starting it here is idempotent and is the
        // bounded recovery path if the original thread ever failed to start.
        if !self.ensure_worker() {
            self.report_monitor_failure(
                targets[0].app_id,
                "Monitoring unavailable",
                "NEXUS could not start the worker that watches external browsers; the lifecycle \
                 state may be stale until it can start",
            );
            return;
        }
        let first = targets[0].app_id;
        let scan_id = self.next_scan_id.get().wrapping_add(1);
        self.next_scan_id.set(scan_id);
        match self.send(WorkRequest::Scan(ScanRequest { scan_id, targets })) {
            Ok(()) => {
                self.scan_in_flight.set(Some(scan_id));
            }
            Err(error) => {
                tracing::warn!(%error, "the chromium scan could not be dispatched");
                self.report_monitor_failure(
                    first,
                    "Monitoring unavailable",
                    &format!(
                        "NEXUS could not observe an external browser ({error}); the lifecycle state \
                         may be stale while the worker is restarted"
                    ),
                );
            }
        }
    }

    /// Reports a monitor-dispatch problem once per failure episode. A
    /// successful scan advances the episode, so the same failure after recovery
    /// is reportable again without repeating the dialog every tick.
    fn report_monitor_failure(&self, app_id: Uuid, title: &str, message: &str) {
        let episode = *self.monitor_episode.borrow().get(&app_id).unwrap_or(&0);
        self.report_episode(app_id, title, message, episode);
    }

    /// A completed scan is confirmed recovery for its applications. Advancing
    /// the episode is what makes a later identical monitor failure visible.
    fn confirm_monitor_success(&self, report: &ScanReport) {
        for observation in &report.observations {
            *self
                .monitor_episode
                .borrow_mut()
                .entry(observation.app_id)
                .or_insert(0) += 1;
        }
    }

    fn enforce_timeouts(self: &Rc<Self>) {
        let now = Instant::now();
        let mut stale_probes: Vec<Uuid> = Vec::new();
        for (app_id, started) in self.probes.borrow().iter() {
            if now.duration_since(*started) > REQUEST_TIMEOUT {
                stale_probes.push(*app_id);
            }
        }
        for app_id in stale_probes {
            self.probes.borrow_mut().remove(&app_id);
            tracing::warn!(%app_id, "the browser probe did not finish in time");
            self.report(
                app_id,
                "Could not start the application",
                "NEXUS could not read the runtime evidence in time; nothing was started",
            );
        }

        let mut failed: Vec<(Uuid, RuntimeToken, String, bool)> = Vec::new();
        for runtime in self.runtimes.borrow().values() {
            if let Some(pending) = runtime.pending {
                if now.duration_since(pending) > REQUEST_TIMEOUT {
                    failed.push((
                        runtime.app_id,
                        runtime.token,
                        "the browser did not finish starting within 25 seconds".into(),
                        false,
                    ));
                }
                continue;
            }
            if startup_deadline_applies(runtime.origin, runtime.phase)
                && now.duration_since(runtime.launched_at) > STARTUP_TIMEOUT
            {
                failed.push((
                    runtime.app_id,
                    runtime.token,
                    format!(
                        "no application window appeared within {} seconds. The browser process \
                         may still be running; NEXUS will not stop it.",
                        STARTUP_TIMEOUT.as_secs()
                    ),
                    true,
                ));
            }
        }

        for (app_id, token, message, alive) in failed {
            let matches = self
                .runtimes
                .borrow()
                .get(&app_id)
                .is_some_and(|runtime| runtime.token == token);
            if matches {
                tracing::warn!(%app_id, %message, "chromium runtime timed out");
                let identity = self
                    .runtimes
                    .borrow()
                    .get(&app_id)
                    .and_then(|runtime| runtime.main);
                self.fail(app_id, token, identity, &message, alive);
            }
        }
    }

    /// Applies a probe result: decide, commit, accept, then act.
    fn apply_probe(self: &Rc<Self>, outcome: ProbeOutcome) {
        let app_id = outcome.app_id;
        self.probes.borrow_mut().remove(&app_id);

        let Some(context) = self.context.borrow().upgrade() else {
            return;
        };
        if let Some(sample) = outcome.inspection.sample {
            self.samples.borrow_mut().insert(app_id, sample);
        }
        let app = match context.registry.borrow().get_app(app_id) {
            Ok(Some(app)) => app,
            Ok(None) => return,
            Err(error) => {
                tracing::warn!(%app_id, %error, "cannot read the application");
                return;
            }
        };
        let state = context
            .registry
            .borrow()
            .state(app_id)
            .unwrap_or(AppState::Installed);

        tracing::debug!(
            app = %app_id,
            presence = ?outcome.inspection.presence,
            lock = ?outcome.inspection.lock,
            "ownership probe"
        );

        let decision = coordinator::decide(
            state,
            Engine::Chromium,
            &Trigger::Request {
                request: coordinator::Request::Open,
                presence: outcome.inspection.presence,
            },
        );
        let steps = steps_of(&decision);
        let committed = match context.registry.borrow_mut().commit_plan(app_id, &steps) {
            Ok(committed) => committed,
            Err(error) => {
                tracing::warn!(%app_id, %error, "the probe result could not be recorded");
                self.report(
                    app_id,
                    "Could not record the application state",
                    &error.to_string(),
                );
                return;
            }
        };
        match self.coordinator.borrow_mut().accept(committed, decision) {
            Ok(plan) => self.apply_plan(
                app_id,
                &app,
                plan,
                Some(&outcome.inspection),
                Some(&outcome),
                Some(outcome.brand),
            ),
            Err(error) => tracing::error!(%app_id, %error, "the probe plan was refused"),
        }
    }

    /// Performs a plan produced on the request/reconcile path.
    ///
    /// `inspection` is present when the plan came from a probe (adoption needs
    /// the verified identity and windows); `outcome` carries the resolved
    /// browser for a spawn.
    fn apply_plan(
        self: &Rc<Self>,
        app_id: Uuid,
        app: &AppConfig,
        plan: Plan,
        inspection: Option<&owner::Inspection>,
        outcome: Option<&ProbeOutcome>,
        brand: Option<Brand>,
    ) {
        let brand = outcome.map(|outcome| outcome.brand).or(brand);
        match plan {
            Plan::Nothing => {}
            Plan::Refused {
                transitions,
                track,
                problem,
            } => {
                self.report(app_id, &problem.title, &problem.message);
                match track {
                    Some(token) => {
                        self.bind(app_id, token, brand, inspection, &transitions, outcome)
                    }
                    None => self.note(app_id, &transitions),
                }
            }
            Plan::Act {
                transitions,
                action,
            } => match action {
                Action::None => {
                    if !transitions.is_empty() {
                        self.clear_reported(app_id);
                    }
                    self.note(app_id, &transitions);
                }
                Action::Track { token } => {
                    self.clear_reported(app_id);
                    self.bind(app_id, token, brand, inspection, &transitions, outcome);
                }
                Action::Spawn { token } => {
                    self.clear_reported(app_id);
                    let Some(outcome) = outcome else {
                        tracing::error!(%app_id, "a spawn plan lost its probe result");
                        return;
                    };
                    self.spawn(token, app, outcome);
                }
            },
        }
        self.refresh();
    }

    /// Binds a verified live runtime for monitoring. Starts nothing.
    fn bind(
        self: &Rc<Self>,
        app_id: Uuid,
        token: RuntimeToken,
        brand: Option<Brand>,
        inspection: Option<&owner::Inspection>,
        _transitions: &[AppState],
        outcome: Option<&ProbeOutcome>,
    ) {
        let Some(inspection) = inspection else {
            tracing::error!(%app_id, "an adoption plan lost its inspection");
            return;
        };
        if !inspection.adoption_allowed() {
            tracing::error!(%app_id, "an adoption plan was accepted without verified ownership");
            return;
        }
        // Adoption is not a launch. A live adopted runtime with no attributed
        // window is `Idle` so the scan keeps observing it; only a runtime this
        // process spawned may be failed by the startup deadline.
        let phase = phase_after_bind(inspection.windows.len());
        let profile = match outcome
            .map(|outcome| outcome.profile.clone())
            .or_else(|| self.profile_for(app_id))
        {
            Some(profile) => profile,
            None => return,
        };
        if let Some(outcome) = outcome {
            if let Err(error) =
                profile.record_selected(outcome.brand, &outcome.executable, &outcome.version)
            {
                tracing::warn!(%error, "could not record the browser choice for this profile");
            }
        }
        let runtime = Runtime {
            app_id,
            token,
            profile,
            brand,
            child: None,
            main: inspection.identity,
            windows: inspection.windows.clone(),
            launched_at: Instant::now(),
            pending: None,
            empty_polls: 0,
            phase,
            origin: RuntimeOrigin::Adopted,
        };
        self.runtimes.borrow_mut().insert(app_id, runtime);
        self.reconcile_retries.borrow_mut().remove(&app_id);
        // Adoption must bring its own worker: `open` returns early for an
        // already-tracked application, so a restart never reaches the worker
        // startup there. Without this the monitor timer would tick forever and
        // every scan would be silently dropped.
        if !self.ensure_worker() {
            self.report(
                app_id,
                "Monitoring unavailable",
                "NEXUS adopted the running browser but could not start the worker that watches it; \
                 the lifecycle state may be stale until the worker can start",
            );
        }
        self.ensure_monitor();
        tracing::info!(
            %app_id,
            generation = token.generation,
            windows = inspection.windows.len(),
            "adopted an existing runtime without starting a process"
        );
    }

    fn profile_for(&self, app_id: Uuid) -> Option<ChromiumProfile> {
        let context = self.context.borrow().upgrade()?;
        let registry = context.registry.borrow();
        let profile = registry.profile(app_id).ok().flatten()?;
        ChromiumProfile::prepare(registry.profile_store(), app_id, &profile).ok()
    }

    /// Starts the browser for an accepted `Spawn` plan.
    fn spawn(self: &Rc<Self>, token: RuntimeToken, app: &AppConfig, outcome: &ProbeOutcome) {
        let profile = outcome.profile.clone();
        if let Err(error) =
            profile.record_selected(outcome.brand, &outcome.executable, &outcome.version)
        {
            tracing::warn!(%error, "could not record the browser choice for this profile");
        }
        let runtime = Runtime {
            app_id: app.id,
            token,
            profile,
            brand: Some(outcome.brand),
            child: None,
            main: None,
            windows: Vec::new(),
            launched_at: Instant::now(),
            pending: Some(Instant::now()),
            empty_polls: 0,
            phase: Phase::Launching,
            origin: RuntimeOrigin::Spawned,
        };
        self.runtimes.borrow_mut().insert(app.id, runtime);
        self.reconcile_retries.borrow_mut().remove(&app.id);

        let request = WorkRequest::Launch(Box::new(LaunchRequest {
            app_id: app.id,
            generation: token.generation,
            url: app.url.clone(),
            profile: outcome.profile.clone(),
            brand: outcome.brand,
            executable: outcome.executable.clone(),
            version: outcome.version.clone(),
        }));
        if let Err(error) = self.send(request) {
            self.runtimes.borrow_mut().remove(&app.id);
            self.fail(app.id, token, None, &error.to_string(), false);
        }
        self.ensure_monitor();
    }

    fn apply_launch(self: &Rc<Self>, outcome: LaunchOutcome) {
        let update = {
            let mut runtimes = self.runtimes.borrow_mut();
            let Some(runtime) = runtimes.get_mut(&outcome.app_id) else {
                return;
            };
            if runtime.token.generation != outcome.generation {
                tracing::debug!(
                    app = %outcome.app_id,
                    "ignoring a launch result from a replaced runtime generation"
                );
                return;
            }
            runtime.pending = None;
            runtime.child = outcome.child;
            runtime.main = outcome.main;
            runtime.windows = outcome.windows.clone();
            if !runtime.windows.is_empty() {
                runtime.phase = Phase::Running;
            }
            (runtime.token, runtime.main)
        };
        let (token, identity) = update;

        if !outcome.windows.is_empty() {
            self.record_observation(
                outcome.app_id,
                token,
                identity,
                Observation::WindowAttributed {
                    windows: outcome.windows.len(),
                },
            );
        } else {
            tracing::debug!(
                app = %outcome.app_id,
                "the launch produced no window yet; the scan keeps looking"
            );
        }
        self.refresh();
    }

    fn apply_launch_failure(
        self: &Rc<Self>,
        app_id: Uuid,
        generation: u64,
        message: &str,
        alive: bool,
        identity: Option<ProcessIdentity>,
    ) {
        let matches = self
            .runtimes
            .borrow()
            .get(&app_id)
            .is_some_and(|runtime| runtime.token.generation == generation);
        if !matches {
            return;
        }
        let token = self
            .runtimes
            .borrow()
            .get(&app_id)
            .map(|runtime| runtime.token);
        let Some(token) = token else {
            return;
        };
        tracing::error!(%app_id, %message, "chromium launch failed");
        self.fail(app_id, token, identity, message, alive);
    }

    /// Records a failed runtime attempt through the coordinator: `Error` is
    /// terminal, so `accept_for` retires the token and keeps the identity.
    fn fail(
        self: &Rc<Self>,
        app_id: Uuid,
        token: RuntimeToken,
        identity: Option<ProcessIdentity>,
        message: &str,
        alive: bool,
    ) {
        self.record_observation(
            app_id,
            token,
            identity,
            Observation::LaunchFailed {
                reason: message.to_string(),
                alive,
            },
        );
        self.ensure_monitor();
    }

    fn apply_scan(self: &Rc<Self>, report: ScanReport) {
        if let Some(error) = &report.window_failure {
            if !self.x11_warned.replace(true) {
                tracing::warn!(
                    %error,
                    "cannot read the X11 window list; runtime state stays unchanged"
                );
            }
        } else {
            self.x11_warned.set(false);
        }

        for observation in report.observations {
            self.apply_scan_observation(observation);
        }
    }

    fn apply_scan_observation(self: &Rc<Self>, observation: ScanObservation) {
        let prepared = {
            let mut runtimes = self.runtimes.borrow_mut();
            let Some(runtime) = runtimes.get_mut(&observation.app_id) else {
                return;
            };
            if runtime.token.generation != observation.generation {
                tracing::debug!(
                    app = %observation.app_id,
                    "dropping a monitor event from a replaced runtime generation"
                );
                return;
            }
            if runtime.pending.is_some() {
                tracing::debug!(
                    app = %observation.app_id,
                    "scan for a launch that is still in flight"
                );
                return;
            }
            if let Some(main) = observation.main {
                runtime.main = Some(main);
            }
            if !observation.window_failure && observation.uncertain.is_none() {
                runtime.windows = observation.windows.clone();
            }

            let child_failed = runtime
                .child
                .as_mut()
                .and_then(|child| child.try_wait().ok().flatten())
                .is_some_and(|status| !status.success());

            tracing::debug!(
                app = %observation.app_id,
                liveness = ?observation.liveness,
                windows = observation.windows.len(),
                phase = ?runtime.phase,
                uncertain = ?observation.uncertain,
                "chromium observation"
            );

            let event = classify_scan(runtime.phase, &observation, child_failed);
            let event = match event {
                ScanEvent::EmptyPoll => {
                    runtime.empty_polls = runtime.empty_polls.saturating_add(1);
                    if runtime.empty_polls < EMPTY_POLL_LIMIT {
                        return;
                    }
                    runtime.empty_polls = 0;
                    ScanEvent::Observe(Observation::WindowGone)
                }
                other => other,
            };
            (runtime.token, runtime.main, event)
        };

        let (token, identity, event) = prepared;
        match event {
            ScanEvent::Nothing | ScanEvent::EmptyPoll => {}
            ScanEvent::Observe(observation) => {
                self.record_observation(token.app_id, token, identity, observation)
            }
        }
    }

    /// One observation through the coordinator: filter, decide, commit, accept.
    ///
    /// A failed commit keeps the runtime entry and the token, so the next scan
    /// retries the same evidence (M3.1 §5.3). A terminal plan retires the token
    /// inside `accept_for` and releases the runtime entry afterwards.
    fn record_observation(
        self: &Rc<Self>,
        app_id: Uuid,
        token: RuntimeToken,
        identity: Option<ProcessIdentity>,
        observation: Observation,
    ) {
        let Some(context) = self.context.borrow().upgrade() else {
            return;
        };
        let state = match context.registry.borrow().state(app_id) {
            Ok(state) => state,
            Err(error) => {
                tracing::warn!(%app_id, %error, "cannot read the lifecycle state");
                return;
            }
        };
        // Layer 1 of the engine filter: the adapter never presents an
        // observation Chromium cannot produce. `observe` repeats the check.
        if !coordinator::observation_is_supported(Engine::Chromium, &observation) {
            tracing::error!(%app_id, "refusing to emit a wrong-engine observation");
            return;
        }
        // §5.5 re-bind: a tracked runtime whose row is already terminal has no
        // observation row of its own. When its window appears, adopt it through
        // the request row with a fresh generation instead of leaving a live
        // runtime attached to an `Unloaded`/`Error` claim forever.
        if let Observation::WindowAttributed { windows } = &observation {
            if matches!(state, AppState::Unloaded | AppState::Error) {
                self.rebind(app_id, state, *windows);
                return;
            }
        }

        let decision =
            match self
                .coordinator
                .borrow()
                .observe(&token, state, Engine::Chromium, &observation)
            {
                Ok(decision) => decision,
                Err(NexusError::StaleRuntimeToken { .. }) => {
                    tracing::debug!(%app_id, "dropping an observation from a retired token");
                    // Only its own entry: a newer generation must never be removed
                    // by a delayed callback from the one it replaced.
                    let own = self
                        .runtimes
                        .borrow()
                        .get(&app_id)
                        .is_some_and(|runtime| runtime.token == token);
                    if own {
                        self.runtimes.borrow_mut().remove(&app_id);
                    }
                    return;
                }
                Err(error) => {
                    tracing::error!(%app_id, %error, "the observation was rejected");
                    return;
                }
            };
        // A terminal row has no end row of its own. The process is gone, so the
        // adapter releases its entry; the coordinator token stays process-local
        // and is replaced by the next accepted request.
        if decision.transitions.is_empty()
            && matches!(&observation, Observation::RuntimeEnded { .. })
            && matches!(
                state,
                AppState::Unloaded | AppState::Crashed | AppState::Error
            )
        {
            let own = self
                .runtimes
                .borrow()
                .get(&app_id)
                .is_some_and(|runtime| runtime.token == token);
            if own {
                self.runtimes.borrow_mut().remove(&app_id);
                tracing::info!(%app_id, "released a tracked runtime on a terminal row");
            }
            return;
        }

        let steps = steps_of(&decision);
        let committed = match context.registry.borrow_mut().commit_plan(app_id, &steps) {
            Ok(committed) => committed,
            Err(error) => {
                tracing::warn!(
                    %app_id,
                    %error,
                    "could not record the observation; keeping the runtime for the next scan"
                );
                return;
            }
        };
        let plan = self.coordinator.borrow_mut().accept_for(
            &token,
            identity.map(runtime_identity),
            committed,
            decision,
        );
        match plan {
            Ok(Plan::Nothing) => {}
            Ok(Plan::Act { transitions, .. }) => {
                if !transitions.is_empty() {
                    self.clear_reported(app_id);
                }
                self.note(app_id, &transitions)
            }
            Ok(Plan::Refused {
                transitions,
                problem,
                ..
            }) => {
                self.report(app_id, &problem.title, &problem.message);
                self.note(app_id, &transitions);
            }
            Err(error) => tracing::error!(%app_id, %error, "the observation plan was refused"),
        }
        self.refresh();
    }

    /// Re-binds a tracked runtime whose row is already terminal (§5.5).
    fn rebind(self: &Rc<Self>, app_id: Uuid, state: AppState, windows: usize) {
        let Some(context) = self.context.borrow().upgrade() else {
            return;
        };
        let decision = coordinator::decide(
            state,
            Engine::Chromium,
            &Trigger::Request {
                request: coordinator::Request::Open,
                presence: Presence::LiveWindow { windows },
            },
        );
        let steps = steps_of(&decision);
        let committed = match context.registry.borrow_mut().commit_plan(app_id, &steps) {
            Ok(committed) => committed,
            Err(error) => {
                tracing::warn!(%app_id, %error, "could not re-bind the runtime");
                return;
            }
        };
        match self.coordinator.borrow_mut().accept(committed, decision) {
            Ok(Plan::Act {
                transitions,
                action: Action::Track { token },
            }) => {
                if let Some(runtime) = self.runtimes.borrow_mut().get_mut(&app_id) {
                    runtime.token = token;
                }
                self.note(app_id, &transitions);
                tracing::info!(%app_id, "re-bound a tracked runtime that showed its window");
            }
            Ok(plan) => tracing::debug!(%app_id, ?plan, "the re-bind produced no tracking plan"),
            Err(error) => tracing::error!(%app_id, %error, "the re-bind was refused"),
        }
        self.refresh();
    }

    /// Applies the phase consequences of a committed plan and releases the
    /// runtime entry once a terminal state has been recorded.
    fn note(&self, app_id: Uuid, transitions: &[AppState]) {
        let terminal = transitions.last().copied().is_some_and(|state| {
            matches!(
                state,
                AppState::Unloaded | AppState::Crashed | AppState::Error
            )
        });
        if terminal {
            if self.runtimes.borrow_mut().remove(&app_id).is_some() {
                tracing::info!(%app_id, "runtime released; its identity stays with the coordinator");
            }
            return;
        }
        if let Some(runtime) = self.runtimes.borrow_mut().get_mut(&app_id) {
            match transitions.last() {
                Some(AppState::Active) => {
                    runtime.phase = Phase::Running;
                    runtime.empty_polls = 0;
                }
                Some(AppState::Idle) => {
                    runtime.phase = Phase::Idle;
                    runtime.empty_polls = 0;
                }
                _ => {}
            }
        }
    }

    /// Reports a problem to the user, once per title for the same application
    /// and episode. Ordinary problems use episode 0; monitor failures use the
    /// episode advanced by a confirmed scan.
    fn report(&self, app_id: Uuid, title: &str, message: &str) {
        self.report_episode(app_id, title, message, 0);
    }

    fn report_episode(&self, app_id: Uuid, title: &str, message: &str, episode: u64) {
        let key = (app_id, title.to_string());
        if self.reported.borrow().get(&key) == Some(&episode) {
            tracing::debug!(%app_id, title, episode, "suppressing a repeated problem");
            return;
        }
        self.reported.borrow_mut().insert(key, episode);
        if let Some(context) = self.context.borrow().upgrade() {
            context.report_problem(title, message);
        }
    }

    fn clear_reported(&self, app_id: Uuid) {
        self.reported
            .borrow_mut()
            .retain(|(reported_app, _), _| *reported_app != app_id);
    }

    fn refresh(&self) {
        if let Some(context) = self.context.borrow().upgrade() {
            context.refresh_dashboard();
        }
    }
}

impl Drop for ChromiumHost {
    fn drop(&mut self) {
        // The retry callback holds only a weak handle, so it cannot resurrect a
        // dropped host. Removing the source makes shutdown explicit as well.
        if let Some(source) = self.reconcile_timer.borrow_mut().take() {
            source.remove();
        }
        self.reconcile_retries.borrow_mut().clear();
    }
}

/// What one scan says about a tracked runtime, before the decision table.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ScanEvent {
    /// No lifecycle fact this round (no window yet, still running, uncertain).
    Nothing,
    /// A successful empty enumeration: one more empty poll.
    EmptyPoll,
    Observe(Observation),
}

/// Maps one scan report onto a coordinator observation.
///
/// The rules that matter:
///
/// * a failed enumeration produces **no** event, so nothing can debounce into
///   `Idle` (M3.3 §5);
/// * an uncertain or unreadable probe produces no event and no transition;
/// * a dead process outranks window evidence, because a window for a dead PID is
///   stale;
/// * an empty complete enumeration becomes `WindowGone` only after the debounce,
///   which is observation policy for a real window close.
fn classify_scan(phase: Phase, observation: &ScanObservation, child_failed: bool) -> ScanEvent {
    if observation.uncertain.is_some() {
        return ScanEvent::Nothing;
    }
    match observation.liveness {
        process::Liveness::Unknown => ScanEvent::Nothing,
        process::Liveness::Dead => ScanEvent::Observe(Observation::RuntimeEnded {
            clean: Some(!observation.lock_present && !child_failed),
        }),
        process::Liveness::Alive => {
            if observation.window_failure {
                return ScanEvent::Nothing;
            }
            let windows = observation.windows.len();
            match phase {
                Phase::Launching => {
                    if windows > 0 {
                        ScanEvent::Observe(Observation::WindowAttributed { windows })
                    } else {
                        ScanEvent::Nothing
                    }
                }
                Phase::Running => {
                    if windows > 0 {
                        ScanEvent::Nothing
                    } else {
                        ScanEvent::EmptyPoll
                    }
                }
                Phase::Idle => {
                    if windows > 0 {
                        ScanEvent::Observe(Observation::WindowAttributed { windows })
                    } else {
                        ScanEvent::Nothing
                    }
                }
            }
        }
    }
}

/// The exact committed steps a decision asks for, in write order.
fn steps_of(decision: &Decision) -> Vec<(AppState, Option<&str>)> {
    decision
        .transitions
        .iter()
        .map(|transition| (transition.to, transition.details.as_deref()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- M8.2-A: bounded, evidence-driven reconciliation retries ----------

    #[test]
    fn ambiguous_startup_evidence_is_retried_and_a_unique_owner_is_adopted() {
        let reconcile = |presence| Trigger::Reconcile { presence };

        // Chrome's short-lived second main process: ambiguous, nothing written,
        // nothing tracked, no spawn and no token.
        let ambiguous = coordinator::decide(
            AppState::Active,
            Engine::Chromium,
            &reconcile(Presence::Uncertain {
                reason: Uncertainty::MultipleCandidates { count: 2 },
            }),
        );
        assert!(ambiguous.transitions.is_empty());
        assert_eq!(ambiguous.intent, Intent::None);
        assert!(ambiguous.problem.is_some());

        // The same ambiguity repeated never becomes adoption.
        for _ in 0..RECONCILE_RETRY_LIMIT {
            let again = coordinator::decide(
                AppState::Active,
                Engine::Chromium,
                &reconcile(Presence::Uncertain {
                    reason: Uncertainty::MultipleCandidates { count: 2 },
                }),
            );
            assert!(again.transitions.is_empty());
            assert_eq!(again.intent, Intent::None);
        }

        // One fresh, complete observation sees exactly one verified owner.
        let unique = coordinator::decide(
            AppState::Active,
            Engine::Chromium,
            &reconcile(Presence::LiveWindowless),
        );
        assert_eq!(unique.intent, Intent::Track);
        assert_eq!(
            unique
                .transitions
                .iter()
                .map(|step| step.to)
                .collect::<Vec<_>>(),
            vec![AppState::Idle]
        );
    }

    #[test]
    fn the_startup_retry_budget_is_bounded_and_only_claims_runtime_rows() {
        assert_eq!(next_reconcile_attempt(1), Some(2));
        assert_eq!(
            next_reconcile_attempt(RECONCILE_RETRY_LIMIT - 1),
            Some(RECONCILE_RETRY_LIMIT)
        );
        assert_eq!(next_reconcile_attempt(RECONCILE_RETRY_LIMIT), None);
        assert_eq!(next_reconcile_attempt(RECONCILE_RETRY_LIMIT + 5), None);

        for state in [
            AppState::Launching,
            AppState::Recovering,
            AppState::Active,
            AppState::Idle,
            AppState::Unloading,
        ] {
            assert!(reconcile_state_eligible(state), "{state:?}");
        }
        for state in [
            AppState::Installed,
            AppState::Unloaded,
            AppState::Crashed,
            AppState::Error,
        ] {
            assert!(!reconcile_state_eligible(state), "{state:?}");
        }
    }

    // --- M8.2-B: adoption has no spawn deadline ----------------------

    #[test]
    fn an_adopted_windowless_runtime_is_idle_and_has_no_startup_deadline() {
        assert_eq!(phase_after_bind(0), Phase::Idle);
        assert_eq!(phase_after_bind(1), Phase::Running);

        assert!(startup_deadline_applies(
            RuntimeOrigin::Spawned,
            Phase::Launching
        ));
        assert!(!startup_deadline_applies(
            RuntimeOrigin::Adopted,
            Phase::Idle
        ));
        // An adopted runtime is never put in `Launching`; if it ever were, the
        // deadline still must not apply.
        assert!(!startup_deadline_applies(
            RuntimeOrigin::Adopted,
            Phase::Launching
        ));
        assert!(!startup_deadline_applies(
            RuntimeOrigin::Spawned,
            Phase::Idle
        ));

        // A window that becomes attributable after the old deadline threshold
        // moves the still-monitored Idle runtime to Active.
        let progressed = coordinator::decide(
            AppState::Idle,
            Engine::Chromium,
            &Trigger::Observed(Observation::WindowAttributed { windows: 1 }),
        );
        assert_eq!(progressed.intent, Intent::None);
        assert_eq!(
            progressed
                .transitions
                .iter()
                .map(|step| step.to)
                .collect::<Vec<_>>(),
            vec![AppState::Active]
        );
    }

    #[test]
    fn dropping_the_host_cancels_a_pending_reconcile_timer() {
        let host = ChromiumHost::new();
        host.reconcile_retries.borrow_mut().insert(
            uuid::Uuid::new_v4(),
            ReconcileRetry {
                attempts: 1,
                next_at: Instant::now() + RECONCILE_RETRY_DELAY,
            },
        );
        host.arm_reconcile_timer();
        assert!(host.reconcile_timer.borrow().is_some());
        drop(host);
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

    // --- Scan mapping (headless, M3.1 §7.1 A2/A3/A4) ---------------------

    fn running(windows: usize, failure: bool) -> ScanObservation {
        ScanObservation {
            app_id: Uuid::nil(),
            generation: 1,
            main: Some(ProcessIdentity {
                pid: 10,
                start_ticks: 20,
            }),
            liveness: process::Liveness::Alive,
            windows: (0..windows as u64).collect(),
            window_failure: failure,
            lock_present: true,
            uncertain: None,
        }
    }

    #[test]
    fn a_failed_window_enumeration_never_becomes_idle() {
        for _ in 0..EMPTY_POLL_LIMIT * 3 {
            assert_eq!(
                classify_scan(Phase::Running, &running(0, true), false),
                ScanEvent::Nothing,
                "a failed enumeration must not count as an empty poll"
            );
        }
        // Even when it arrives for a runtime that already has no window.
        assert_eq!(
            classify_scan(Phase::Idle, &running(0, true), false),
            ScanEvent::Nothing
        );
        assert_eq!(
            classify_scan(Phase::Launching, &running(0, true), false),
            ScanEvent::Nothing
        );
    }

    #[test]
    fn a_complete_empty_enumeration_is_what_debounces_to_idle() {
        assert_eq!(
            classify_scan(Phase::Running, &running(0, false), false),
            ScanEvent::EmptyPoll
        );
        assert_eq!(
            classify_scan(Phase::Running, &running(1, false), false),
            ScanEvent::Nothing
        );
    }

    #[test]
    fn a_later_window_activates_an_idle_runtime() {
        assert_eq!(
            classify_scan(Phase::Idle, &running(2, false), false),
            ScanEvent::Observe(Observation::WindowAttributed { windows: 2 })
        );
        assert_eq!(
            classify_scan(Phase::Launching, &running(1, false), false),
            ScanEvent::Observe(Observation::WindowAttributed { windows: 1 })
        );
    }

    #[test]
    fn a_dead_process_outranks_window_evidence_and_is_never_uncertain() {
        let mut dead = running(0, true);
        dead.liveness = process::Liveness::Dead;
        dead.lock_present = true;
        assert_eq!(
            classify_scan(Phase::Running, &dead, false),
            ScanEvent::Observe(Observation::RuntimeEnded { clean: Some(false) })
        );

        dead.lock_present = false;
        assert_eq!(
            classify_scan(Phase::Running, &dead, false),
            ScanEvent::Observe(Observation::RuntimeEnded { clean: Some(true) })
        );

        // A child that exited non-zero is an abrupt end even without a lock.
        assert_eq!(
            classify_scan(Phase::Running, &dead, true),
            ScanEvent::Observe(Observation::RuntimeEnded { clean: Some(false) })
        );

        // Unreadable /proc is not death.
        let mut unknown = running(0, false);
        unknown.liveness = process::Liveness::Unknown;
        assert_eq!(
            classify_scan(Phase::Running, &unknown, false),
            ScanEvent::Nothing
        );
    }

    #[test]
    fn uncertain_scan_evidence_produces_no_observation() {
        let mut uncertain = running(1, false);
        uncertain.uncertain = Some(Uncertainty::ConflictingIdentity);
        assert_eq!(
            classify_scan(Phase::Running, &uncertain, false),
            ScanEvent::Nothing
        );
        assert_eq!(
            classify_scan(Phase::Launching, &uncertain, false),
            ScanEvent::Nothing
        );
    }

    // --- M7 scan identity and worker recovery ---------------------------

    fn host_with_response_channel() -> (Rc<ChromiumHost>, Sender<Response>) {
        let host = ChromiumHost::new();
        let (sender, receiver) = mpsc::channel();
        *host.responses.borrow_mut() = Some(receiver);
        (host, sender)
    }

    fn empty_scan(scan_id: u64, app_id: Uuid) -> Response {
        Response::Scanned(ScanReport {
            scan_id,
            observations: vec![ScanObservation {
                app_id,
                generation: 1,
                main: None,
                liveness: process::Liveness::Dead,
                windows: Vec::new(),
                window_failure: false,
                lock_present: false,
                uncertain: None,
            }],
            window_failure: None,
        })
    }

    #[test]
    fn a_scan_result_clears_only_its_own_dispatch() {
        let (host, sender) = host_with_response_channel();
        host.scan_in_flight.set(Some(2));

        sender.send(empty_scan(1, Uuid::nil())).unwrap();
        host.drain_responses();
        assert_eq!(
            host.scan_in_flight.get(),
            Some(2),
            "an old response cleared a newer scan"
        );

        sender.send(empty_scan(2, Uuid::nil())).unwrap();
        host.drain_responses();
        assert_eq!(host.scan_in_flight.get(), None);
    }

    #[test]
    fn a_disconnected_worker_releases_the_in_flight_scan() {
        let (host, sender) = host_with_response_channel();
        host.scan_in_flight.set(Some(9));
        drop(sender);

        host.drain_responses();
        assert_eq!(host.scan_in_flight.get(), None);
        assert!(host.responses.borrow().is_none());
        assert!(host.requests.borrow().is_none());
    }

    #[test]
    fn a_result_delivered_before_disconnect_is_processed_then_released() {
        let (host, sender) = host_with_response_channel();
        host.scan_in_flight.set(Some(4));
        sender.send(empty_scan(4, Uuid::nil())).unwrap();
        drop(sender);

        host.drain_responses();
        assert_eq!(host.scan_in_flight.get(), None);
        assert!(host.responses.borrow().is_none());
    }

    #[test]
    fn a_dispatch_to_a_dead_worker_detaches_without_staying_in_flight() {
        let host = ChromiumHost::new();
        let (sender, receiver) = mpsc::channel();
        drop(receiver);
        *host.requests.borrow_mut() = Some(sender);
        host.scan_in_flight.set(Some(1));

        let result = host.send(WorkRequest::Scan(ScanRequest {
            scan_id: 1,
            targets: Vec::new(),
        }));
        assert!(result.is_err());
        assert_eq!(host.scan_in_flight.get(), None);
        assert!(host.requests.borrow().is_none());
        assert!(host.responses.borrow().is_none());
    }

    #[test]
    fn a_finished_worker_is_reaped_before_another_scan() {
        let host = ChromiumHost::new();
        let handle = std::thread::spawn(|| {});
        handle.join().unwrap();
        let handle = std::thread::spawn(|| {});
        std::thread::sleep(Duration::from_millis(25));
        *host.worker.borrow_mut() = Some(handle);
        host.scan_in_flight.set(Some(3));

        host.reap_finished_worker();
        assert_eq!(host.scan_in_flight.get(), None);
        assert!(host.worker.borrow().is_none());
    }

    #[test]
    fn a_later_scan_succeeds_after_worker_recovery() {
        let (host, sender) = host_with_response_channel();
        host.scan_in_flight.set(Some(1));
        drop(sender);
        host.drain_responses();
        assert_eq!(host.scan_in_flight.get(), None);

        let (sender, receiver) = mpsc::channel();
        *host.responses.borrow_mut() = Some(receiver);
        host.scan_in_flight.set(Some(2));
        sender.send(empty_scan(2, Uuid::nil())).unwrap();
        host.drain_responses();
        assert_eq!(host.scan_in_flight.get(), None);
        assert!(host.responses.borrow().is_some());
    }

    #[test]
    fn repeated_worker_loss_and_replacement_is_bounded() {
        let host = ChromiumHost::new();
        for scan_id in 1..=3 {
            assert!(host.ensure_worker(), "a replacement worker did not start");
            assert!(host.requests.borrow().is_some());
            host.scan_in_flight.set(Some(scan_id));
            host.detach_worker("test worker loss");
            assert_eq!(host.scan_in_flight.get(), None);
            assert!(host.requests.borrow().is_none());
            assert!(host.responses.borrow().is_none());
        }
    }

    #[test]
    fn a_second_scan_cannot_start_while_one_is_in_flight() {
        let host = ChromiumHost::new();
        host.scan_in_flight.set(Some(7));
        host.next_scan_id.set(11);

        host.request_scan();
        assert_eq!(host.scan_in_flight.get(), Some(7));
        assert_eq!(host.next_scan_id.get(), 11);
    }

    // --- M7.5 shutdown during scan and delayed results ------------------

    /// A real Chromium profile on disk, which a scan can inspect.
    fn chromium_profile_on_disk() -> (Uuid, ChromiumProfile, PathBuf) {
        use crate::models::profile::Profile;
        use crate::profiles::{ProfileOwner, ProfileStore};

        let root = std::env::temp_dir().join(format!("nexus-scan-gate-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let store = ProfileStore::new(root.clone());
        let app_id = Uuid::new_v4();
        let profile_id = Uuid::new_v4();
        store
            .create(&ProfileOwner::new(
                app_id,
                profile_id,
                BrowserEngine::Chromium,
            ))
            .unwrap();
        let record = Profile {
            id: profile_id,
            engine: BrowserEngine::Chromium,
            storage_path: store
                .layout(profile_id)
                .unwrap()
                .root()
                .to_string_lossy()
                .into_owned(),
            created_at: "2026-12-11T00:00:00Z".into(),
        };
        let chromium = ChromiumProfile::prepare(&store, app_id, &record).unwrap();
        (app_id, chromium, root)
    }

    fn host_with_tracked_runtime(generation: u64) -> (Rc<ChromiumHost>, Uuid, PathBuf) {
        let (app_id, profile, root) = chromium_profile_on_disk();
        let host = ChromiumHost::new();
        host.runtimes.borrow_mut().insert(
            app_id,
            Runtime {
                app_id,
                token: RuntimeToken { app_id, generation },
                profile,
                brand: Some(Brand::Chrome),
                child: None,
                main: None,
                windows: vec![1],
                launched_at: Instant::now(),
                pending: None,
                empty_polls: 0,
                phase: Phase::Running,
                origin: RuntimeOrigin::Spawned,
            },
        );
        (host, app_id, root)
    }

    fn host_with_tracked_runtime_and_channel(
        generation: u64,
    ) -> (Rc<ChromiumHost>, Uuid, Sender<Response>, PathBuf) {
        let (host, app_id, root) = host_with_tracked_runtime(generation);
        let (sender, receiver) = mpsc::channel();
        *host.responses.borrow_mut() = Some(receiver);
        (host, app_id, sender, root)
    }

    fn scan_report(scan_id: u64, app_id: Uuid, generation: u64, windows: Vec<u64>) -> Response {
        Response::Scanned(ScanReport {
            scan_id,
            observations: vec![ScanObservation {
                app_id,
                generation,
                main: None,
                liveness: process::Liveness::Alive,
                windows,
                window_failure: false,
                lock_present: true,
                uncertain: None,
            }],
            window_failure: None,
        })
    }

    /// Joins a worker without risking an unbounded test hang.
    fn join_with_timeout(handle: JoinHandle<()>) -> bool {
        let (done, wait) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = handle.join();
            let _ = done.send(());
        });
        wait.recv_timeout(Duration::from_secs(10)).is_ok()
    }

    /// Bounded wait for the worker that the host still keeps to finish.
    fn wait_until_worker_finishes(host: &Rc<ChromiumHost>) -> bool {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let finished = host
                .worker
                .borrow()
                .as_ref()
                .is_some_and(JoinHandle::is_finished);
            if finished {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::yield_now();
        }
    }

    /// Bounded wait for a dispatched scan to be drained and released.
    fn drain_until_scan_completes(host: &Rc<ChromiumHost>) {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            host.drain_responses();
            if host.scan_in_flight.get().is_none() {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "the dispatched scan did not complete"
            );
            std::thread::yield_now();
        }
    }

    #[test]
    fn a_shutdown_during_an_in_flight_scan_releases_it_and_a_new_host_can_scan() {
        let (host, app_id, root) = host_with_tracked_runtime(1);
        let gate = std::sync::Arc::new(ScanTestGate::new());
        // A unique scan identity, so a test running in parallel cannot consume
        // this gate.
        host.next_scan_id.set(100);
        arm_scan_gate(101, gate.clone());
        assert!(host.ensure_worker());
        let worker = host.worker.borrow_mut().take().unwrap();
        let weak = Rc::downgrade(&host);

        host.request_scan();
        assert_eq!(
            host.scan_in_flight.get(),
            Some(101),
            "the scan was not dispatched"
        );
        gate.wait_until_entered();

        // A second request while the scan is held must not overlap it.
        host.request_scan();
        assert_eq!(host.scan_in_flight.get(), Some(101));
        assert_eq!(host.next_scan_id.get(), 101);
        assert!(host.runtimes.borrow().contains_key(&app_id));

        // Shut the host down while the scan is still in flight. The receiver
        // goes with the host, so the completed scan has nowhere to go.
        assert!(weak.upgrade().is_some());
        drop(host);
        assert!(weak.upgrade().is_none(), "the host survived its shutdown");
        gate.release();
        assert!(
            join_with_timeout(worker),
            "the worker did not end after its host was dropped"
        );

        // A new host has no inherited in-flight marker and scans successfully.
        let (host, _app_id, root2) = host_with_tracked_runtime(1);
        assert_eq!(
            host.scan_in_flight.get(),
            None,
            "a new host inherited an in-flight marker"
        );
        assert!(host.ensure_worker());
        host.request_scan();
        assert_eq!(host.scan_in_flight.get(), Some(1));
        drain_until_scan_completes(&host);
        assert_eq!(host.scan_in_flight.get(), None);

        std::fs::remove_dir_all(root).unwrap();
        std::fs::remove_dir_all(root2).unwrap();
    }

    #[test]
    fn a_worker_termination_during_an_in_flight_scan_clears_it_and_recovery_succeeds() {
        let (host, app_id, root) = host_with_tracked_runtime(1);
        let gate = std::sync::Arc::new(ScanTestGate::new());
        host.next_scan_id.set(200);
        arm_scan_gate(201, gate.clone());
        assert!(host.ensure_worker());

        host.request_scan();
        assert_eq!(host.scan_in_flight.get(), Some(201));
        gate.wait_until_entered();

        // The worker is terminated while the scan is in flight: its response
        // channel is lost, so the result can never reach the host.
        assert!(host.responses.borrow_mut().take().is_some());
        gate.release();
        assert!(
            wait_until_worker_finishes(&host),
            "the worker did not end after its channel was lost"
        );

        // The next tick reaps it and releases the marker and both channels.
        host.reap_finished_worker();
        assert_eq!(
            host.scan_in_flight.get(),
            None,
            "the in-flight scan stayed bound to a dead worker"
        );
        assert!(host.requests.borrow().is_none());
        assert!(host.responses.borrow().is_none());
        assert!(host.runtimes.borrow().contains_key(&app_id));

        // Recovery is bounded: exactly one replacement scan, which completes.
        assert!(host.ensure_worker());
        host.request_scan();
        assert_eq!(
            host.scan_in_flight.get(),
            Some(202),
            "a stale marker blocked the replacement scan"
        );
        assert_eq!(
            host.next_scan_id.get(),
            202,
            "termination allowed an overlapping scan"
        );
        drain_until_scan_completes(&host);
        assert_eq!(host.scan_in_flight.get(), None);
        assert!(host.runtimes.borrow().contains_key(&app_id));

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_delayed_scan_from_a_failed_worker_cannot_disturb_the_current_scan() {
        let (host, app_id, sender, root) = host_with_tracked_runtime_and_channel(5);
        host.next_scan_id.set(1);
        host.scan_in_flight.set(Some(1)); // scan A dispatched

        // Scan A's worker fails before A's result is delivered. The stale
        // report below can only be replayed onto the current channel by the
        // test; a real worker owns a private channel pair.
        host.detach_worker("test: scan A's worker failed");
        assert_eq!(host.scan_in_flight.get(), None);

        // Replacement scan B gets a new identity and completes successfully.
        let (sender_b, receiver_b) = mpsc::channel();
        *host.responses.borrow_mut() = Some(receiver_b);
        // A request channel the test controls, so B is dispatched without a
        // real worker thread.
        let (request_sender, _request_receiver) = mpsc::channel();
        *host.requests.borrow_mut() = Some(request_sender);
        host.next_scan_id.set(2);
        host.scan_in_flight.set(Some(2));
        assert!(host
            .send(WorkRequest::Scan(ScanRequest {
                scan_id: 2,
                targets: Vec::new(),
            }))
            .is_ok());

        // A's delayed result arrives while B is in flight. Its runtime
        // generation was replaced by A's failure, so it must change nothing.
        sender_b.send(scan_report(1, app_id, 4, vec![7])).unwrap();
        host.drain_responses();
        assert_eq!(
            host.scan_in_flight.get(),
            Some(2),
            "the delayed result cleared the current in-flight scan"
        );
        // The episode counter still advances once per delivered report. It
        // only controls duplicate-dialog suppression and never a lifecycle
        // transition; a superseded report cannot reach a live channel in
        // production (see the report's limitations).
        assert_eq!(host.monitor_episode.borrow().get(&app_id), Some(&1));
        {
            let runtimes = host.runtimes.borrow();
            let runtime = runtimes.get(&app_id).unwrap();
            assert_eq!(runtime.token.generation, 5);
            assert_eq!(
                runtime.windows,
                vec![1],
                "stale evidence replaced the windows"
            );
            assert_eq!(runtime.phase, Phase::Running);
        }

        // B completes: it clears its own dispatch and records its own windows.
        sender_b.send(scan_report(2, app_id, 5, vec![9])).unwrap();
        host.drain_responses();
        assert_eq!(host.scan_in_flight.get(), None);
        assert_eq!(host.runtimes.borrow()[&app_id].windows, vec![9]);
        assert_eq!(host.monitor_episode.borrow().get(&app_id), Some(&2));

        // Replaying A after B's completion must not clear, overwrite or
        // re-open anything, and must not leave a false in-flight marker.
        let after_b = {
            let runtimes = host.runtimes.borrow();
            let runtime = runtimes.get(&app_id).unwrap();
            (
                runtime.token.generation,
                runtime.windows.clone(),
                runtime.phase,
            )
        };
        sender_b.send(scan_report(1, app_id, 4, vec![7])).unwrap();
        host.drain_responses();
        assert_eq!(host.scan_in_flight.get(), None);
        assert_eq!(host.next_scan_id.get(), 2);
        assert_eq!(host.runtimes.borrow().len(), 1);
        {
            let runtimes = host.runtimes.borrow();
            let runtime = runtimes.get(&app_id).unwrap();
            assert_eq!(
                (
                    runtime.token.generation,
                    runtime.windows.clone(),
                    runtime.phase
                ),
                after_b,
                "the delayed result mutated the runtime state"
            );
        }

        // A subsequent scan still works on the current generation.
        host.next_scan_id.set(3);
        host.scan_in_flight.set(Some(3));
        sender_b.send(scan_report(3, app_id, 5, vec![9])).unwrap();
        host.drain_responses();
        assert_eq!(host.scan_in_flight.get(), None);
        assert_eq!(host.runtimes.borrow()[&app_id].windows, vec![9]);

        drop(sender);
        std::fs::remove_dir_all(root).unwrap();
    }

    // --- M7 failure episodes -------------------------------------------

    #[test]
    fn the_same_problem_is_deduplicated_within_one_episode() {
        let host = ChromiumHost::new();
        let app = Uuid::nil();
        host.report(app, "Monitoring unavailable", "first");
        host.report(app, "Monitoring unavailable", "second");
        assert_eq!(
            host.reported
                .borrow()
                .get(&(app, "Monitoring unavailable".into())),
            Some(&0)
        );
        assert_eq!(host.reported.borrow().len(), 1);
    }

    #[test]
    fn a_confirmed_scan_advances_the_monitor_episode() {
        let host = ChromiumHost::new();
        let app = Uuid::nil();
        host.report_monitor_failure(app, "Monitoring unavailable", "before");
        let report = ScanReport {
            scan_id: 1,
            observations: vec![ScanObservation {
                app_id: app,
                generation: 1,
                main: None,
                liveness: process::Liveness::Dead,
                windows: Vec::new(),
                window_failure: false,
                lock_present: false,
                uncertain: None,
            }],
            window_failure: None,
        };
        host.confirm_monitor_success(&report);
        host.report_monitor_failure(app, "Monitoring unavailable", "after");

        assert_eq!(
            host.reported
                .borrow()
                .get(&(app, "Monitoring unavailable".into())),
            Some(&1),
            "the same failure after recovery was suppressed"
        );
        assert_eq!(host.monitor_episode.borrow().get(&app), Some(&1));
    }

    #[test]
    fn repeated_failure_and_recovery_cycles_stay_bounded() {
        let host = ChromiumHost::new();
        let app = Uuid::nil();
        for cycle in 1..=5 {
            host.report_monitor_failure(app, "Monitoring unavailable", "failure");
            let report = ScanReport {
                scan_id: cycle,
                observations: vec![ScanObservation {
                    app_id: app,
                    generation: 1,
                    main: None,
                    liveness: process::Liveness::Dead,
                    windows: Vec::new(),
                    window_failure: false,
                    lock_present: false,
                    uncertain: None,
                }],
                window_failure: None,
            };
            host.confirm_monitor_success(&report);
            assert_eq!(host.monitor_episode.borrow().get(&app), Some(&cycle));
        }
        assert_eq!(host.reported.borrow().len(), 1);
        assert_eq!(
            host.reported
                .borrow()
                .get(&(app, "Monitoring unavailable".into())),
            Some(&4)
        );
    }

    #[test]
    fn different_problem_titles_do_not_collapse() {
        let host = ChromiumHost::new();
        let app = Uuid::nil();
        host.report(app, "Monitoring unavailable", "one");
        host.report(app, "Could not start the application", "two");
        assert_eq!(host.reported.borrow().len(), 2);
    }
}
