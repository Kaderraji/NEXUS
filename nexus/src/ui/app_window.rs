//! The real WebKitGTK window for one application.
//!
//! This module is glue, not engine code: it owns the native window, routes what
//! a [`WebEvent`] means through the lifecycle coordinator, and keeps the
//! runtime's lifetime equal to the window's. Everything WebKit-specific comes
//! from [`crate::webkit`].
//!
//! ## Coordinator boundary
//!
//! No lifecycle row is written here directly. A request (open, retry) is a
//! `Trigger::Request { presence: NoRuntime }` because the embedded runtime is
//! created only by this window: before the build there is provably no runtime
//! for the application. An observation (load, web-process end, window close) is
//! a `Trigger::Observed`. Both go through
//! `decide` → `commit_plan` → `accept`/`accept_for`, so a row is only written
//! when the plan committed, and a terminal plan retires exactly the token that
//! produced it. A callback carries the token it was created with; a retired or
//! replaced generation is dropped before the decision table is reached.
//!
//! ## Lifetime
//!
//! The shared [`Surface`] holds only weak references to widgets and a strong
//! reference to the [`WebRuntime`]. Handlers connected to the window and its
//! buttons hold the `Rc<Surface>`; the window therefore drops the surface, and
//! with it the runtime and the web process, when it is destroyed. No handler
//! holds the window strongly.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use glib::Propagation;

use crate::application::AppContext;
use crate::core::coordinator::{
    self, Action, Decision, Engine, Observation, Plan, Presence, Request, RuntimeIdentity,
    RuntimeToken, Trigger,
};
use crate::core::lifecycle::AppState;
use crate::error::NexusError;
use crate::models::app::AppConfig;
use crate::models::profile::Profile;
use crate::webkit::{self, WebEvent, WebRuntime};

struct Surface {
    config: AppConfig,
    profile: Profile,
    context: Rc<AppContext>,
    runtime: RefCell<Option<WebRuntime>>,
    window: glib::WeakRef<adw::ApplicationWindow>,
    stack: glib::WeakRef<gtk::Stack>,
    status: glib::WeakRef<adw::StatusPage>,
    retry: glib::WeakRef<gtk::Button>,
    spinner: glib::WeakRef<gtk::Spinner>,
    content: glib::WeakRef<gtk::Box>,
    /// Non-blocking failure banner. A main-frame navigation error while the
    /// runtime is alive is shown here, so the live view is never hidden behind
    /// a status page whose Retry cannot act on an `Active` row (M5.4).
    banner: glib::WeakRef<adw::Banner>,
    /// Set when the application row is being deleted: the window closes without
    /// writing lifecycle events for a row that no longer exists.
    deleted: Cell<bool>,
    /// The coordinator token this window's runtime was accepted under. `None`
    /// before the first accepted spawn and after every terminal plan.
    token: Cell<Option<RuntimeToken>>,
    /// The verified identity of the current runtime: the `WebView` instance and
    /// the process-local incarnation that created it. Preserved in
    /// `LastKnownRuntime` when a terminal plan retires the token.
    identity: Cell<Option<RuntimeIdentity>>,
    /// Incremented for every runtime. Signals carry the generation they were
    /// created in, so a callback queued by a replaced view cannot change the
    /// state of its successor.
    generation: Cell<u64>,
}

pub fn build(
    config: &AppConfig,
    _state: AppState,
    context: Rc<AppContext>,
) -> adw::ApplicationWindow {
    let window = adw::ApplicationWindow::builder()
        .default_width(980)
        .default_height(760)
        .build();
    window.set_title(Some(&config.name));

    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&adw::WindowTitle::new(
        &config.name,
        &format!("WebKitGTK {}", webkit::engine_version()),
    )));

    let spinner = gtk::Spinner::new();
    spinner.set_tooltip_text(Some("Loading"));
    header.pack_start(&spinner);

    let reload = gtk::Button::from_icon_name("view-refresh-symbolic");
    reload.add_css_class("flat");
    reload.set_tooltip_text(Some("Reload page"));
    header.pack_end(&reload);

    let delete = gtk::Button::from_icon_name("user-trash-symbolic");
    delete.add_css_class("flat");
    delete.set_tooltip_text(Some("Delete application"));
    header.pack_end(&delete);
    toolbar.add_top_bar(&header);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.set_vexpand(true);
    content.set_hexpand(true);

    let status_page = adw::StatusPage::new();
    status_page.set_vexpand(true);
    status_page.set_hexpand(true);

    let retry = gtk::Button::with_label("Retry");
    retry.add_css_class("pill");
    retry.add_css_class("suggested-action");
    retry.set_halign(gtk::Align::Center);
    status_page.set_child(Some(&retry));

    // The banner lives beside the WebView container, not inside it: replacing
    // the runtime clears `content`, which must not remove the banner.
    let banner = adw::Banner::new("The page could not be loaded");
    banner.set_button_label(Some("Reload"));
    banner.set_revealed(false);
    let browser_page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    browser_page.append(&banner);
    browser_page.append(&content);

    let stack = gtk::Stack::new();
    stack.set_vexpand(true);
    stack.add_named(&browser_page, Some("browser"));
    stack.add_named(&status_page, Some("status"));
    stack.set_visible_child_name("browser");
    toolbar.set_content(Some(&stack));
    window.set_content(Some(&toolbar));

    let profile = {
        let registry = context.registry.borrow();
        match registry.profile(config.id) {
            Ok(Some(profile)) => profile,
            Ok(None) => {
                let surface = Surface {
                    config: config.clone(),
                    profile: placeholder_profile(config),
                    context: Rc::clone(&context),
                    runtime: RefCell::new(None),
                    window: window.downgrade(),
                    stack: stack.downgrade(),
                    status: status_page.downgrade(),
                    retry: retry.downgrade(),
                    spinner: spinner.downgrade(),
                    content: content.downgrade(),
                    banner: banner.downgrade(),
                    deleted: Cell::new(false),
                    token: Cell::new(None),
                    identity: Cell::new(None),
                    generation: Cell::new(0),
                };
                show_status(
                    &surface,
                    "Profile not found",
                    "The application has no profile row. Its window cannot start.",
                    "Close",
                );
                return window;
            }
            Err(error) => {
                tracing::error!(%error, "profile lookup failed");
                let surface = Surface {
                    config: config.clone(),
                    profile: placeholder_profile(config),
                    context: Rc::clone(&context),
                    runtime: RefCell::new(None),
                    window: window.downgrade(),
                    stack: stack.downgrade(),
                    status: status_page.downgrade(),
                    retry: retry.downgrade(),
                    spinner: spinner.downgrade(),
                    content: content.downgrade(),
                    banner: banner.downgrade(),
                    deleted: Cell::new(false),
                    token: Cell::new(None),
                    identity: Cell::new(None),
                    generation: Cell::new(0),
                };
                show_status(
                    &surface,
                    "Profile unavailable",
                    &format!("The profile could not be read: {error}"),
                    "Close",
                );
                return window;
            }
        }
    };

    let surface = Rc::new(Surface {
        config: config.clone(),
        profile,
        context,
        runtime: RefCell::new(None),
        window: window.downgrade(),
        stack: stack.downgrade(),
        status: status_page.downgrade(),
        retry: retry.downgrade(),
        spinner: spinner.downgrade(),
        content: content.downgrade(),
        banner: banner.downgrade(),
        deleted: Cell::new(false),
        token: Cell::new(None),
        identity: Cell::new(None),
        generation: Cell::new(0),
    });

    {
        let surface = Rc::clone(&surface);
        reload.connect_clicked(move |_| {
            if let Some(runtime) = surface.runtime.borrow().as_ref() {
                runtime.reload();
            }
        });
    }

    {
        let surface = Rc::clone(&surface);
        delete.connect_clicked(move |_| confirm_delete(&surface));
    }

    {
        let surface = Rc::clone(&surface);
        banner.connect_button_clicked(move |banner| {
            banner.set_revealed(false);
            // Reload the registered address on the *same* live runtime. This is
            // a navigation, never a second WebView or session.
            let url = surface
                .context
                .registry
                .borrow()
                .require_app(surface.config.id)
                .map(|app| app.url)
                .unwrap_or_else(|_| surface.config.url.clone());
            if let Some(runtime) = surface.runtime.borrow().as_ref() {
                if let Err(error) = runtime.load(&url) {
                    tracing::warn!(%error, "could not reload after a navigation failure");
                }
            }
        });
    }

    {
        let surface = Rc::clone(&surface);
        retry.connect_clicked(move |_| {
            // The button is only reachable from a terminal or installed row.
            // The decision table selects the row from the state; `Recover`
            // exists to make the intent explicit, and both produce the same
            // plan in this table.
            let request = match surface.context.registry.borrow().state(surface.config.id) {
                Ok(AppState::Crashed) => Some(Request::Recover),
                Ok(AppState::Installed | AppState::Unloaded | AppState::Error) => Some(Request::Open),
                _ => None,
            };
            if let Some(request) = request {
                request_runtime(&surface, request);
            }
        });
    }

    {
        let surface = Rc::clone(&surface);
        window.connect_close_request(move |_| {
            shutdown(&surface);
            Propagation::Proceed
        });
    }

    request_runtime(&surface, Request::Open);
    window
}

/// Routes one user request through the coordinator and starts the runtime only
/// when the accepted plan asks for a spawn.
fn request_runtime(surface: &Rc<Surface>, request: Request) {
    let app_id = surface.config.id;
    let state = match surface.context.registry.borrow().state(app_id) {
        Ok(state) => state,
        Err(error) => {
            tracing::error!(%error, "cannot read the lifecycle state");
            show_status(
                surface,
                "Cannot start",
                &format!("The application could not be read: {error}"),
                "Retry",
            );
            return;
        }
    };

    // An embedded runtime is created only by this window and destroyed with it,
    // so a request can only be made where there is no runtime to probe.
    // `decide_request` accepts exactly `NoRuntime` for WebKit; every other
    // presence is an adapter contract violation. A runtime still attached to a
    // terminal row is dropped by `start_runtime` only after a spawn was
    // accepted, so a refused request never destroys it.
    let decision = coordinator::decide(
        state,
        Engine::WebKit,
        &Trigger::Request {
            request,
            presence: Presence::NoRuntime,
        },
    );
    let steps = steps_of(&decision);
    let committed = match surface
        .context
        .registry
        .borrow_mut()
        .commit_plan(app_id, &steps)
    {
        Ok(committed) => committed,
        Err(error) => {
            tracing::warn!(%error, from = ?state, "the request plan was not recorded");
            show_status(surface, "Cannot start", &error.to_string(), "Retry");
            return;
        }
    };
    let plan = match surface
        .context
        .webkit_coordinator
        .borrow_mut()
        .accept(committed, decision)
    {
        Ok(plan) => plan,
        Err(error) => {
            tracing::error!(%error, "the request plan was refused by the coordinator");
            show_status(surface, "Cannot start", &error.to_string(), "Retry");
            return;
        }
    };

    match plan {
        Plan::Act {
            transitions,
            action: Action::Spawn { token },
        } => {
            surface.token.set(Some(token));
            note(surface, &transitions);
            start_runtime(surface, token);
        }
        Plan::Act {
            transitions,
            action,
        } => {
            // `NoRuntime` never produces `Track`/`None` with work to do; keep
            // the committed row consistent instead of silently dropping it.
            tracing::debug!(?action, ?transitions, "request produced no spawn");
            note(surface, &transitions);
        }
        Plan::Refused {
            transitions,
            problem,
            ..
        } => {
            tracing::warn!(
                title = %problem.title,
                message = %problem.message,
                "request refused"
            );
            note(surface, &transitions);
            show_status(surface, "Cannot start", &problem.message, "Retry");
        }
        Plan::Nothing => {}
    }
}

/// Builds the runtime the accepted spawn plan authorised.
fn start_runtime(surface: &Rc<Surface>, token: RuntimeToken) {
    let app_id = surface.config.id;

    // The URL may have been edited while the window was open (the Retry flow
    // fixes a wrong URL), so the registry is the source of truth, not the copy
    // this window was built with.
    let app = match surface
        .context
        .registry
        .borrow()
        .require_app(app_id)
    {
        Ok(app) => app,
        Err(error) => {
            tracing::error!(%error, app = %app_id, "cannot re-read the application");
            record_runtime_end(surface, token);
            show_status(
                surface,
                "Cannot start",
                &format!("The application could not be read: {error}"),
                "Retry",
            );
            return;
        }
    };
    if let Some(window) = surface.window.upgrade() {
        window.set_title(Some(&app.name));
    }

    // A fresh generation must not inherit the previous runtime's failure
    // presentation. The banner is hidden even when the build below fails: its
    // own status page is the terminal presentation.
    clear_banner(surface);

    // Replacing the runtime outside a WebKit signal is safe: this is called from
    // the entry point or a button click, never from inside the view's own
    // handlers.
    surface.runtime.borrow_mut().take();
    if let Some(content) = surface.content.upgrade() {
        while let Some(child) = content.first_child() {
            content.remove(&child);
        }
    }
    if let Some(spinner) = surface.spinner.upgrade() {
        spinner.start();
    }
    if let Some(stack) = surface.stack.upgrade() {
        stack.set_visible_child_name("browser");
    }

    let generation = surface.generation.get() + 1;
    surface.generation.set(generation);
    surface.identity.set(None);
    let weak = Rc::downgrade(surface);
    let runtime = {
        let registry = surface.context.registry.borrow();
        WebRuntime::open(
            registry.profile_store(),
            app.id,
            &surface.profile,
            &app.url,
            surface.context.paths.app_downloads_dir(app.id),
            move |event| {
                if let Some(surface) = weak.upgrade() {
                    // The generation drops a callback from a replaced view; the
                    // token drops one from a retired generation. Both checks
                    // happen before the decision table is reached.
                    if callback_is_current(
                        surface.generation.get(),
                        generation,
                        surface.token.get(),
                        token,
                    ) {
                        handle_event(&surface, token, event);
                    }
                }
            },
        )
    };

    match runtime {
        Ok(runtime) => {
            surface.identity.set(Some(RuntimeIdentity {
                handle: runtime.view().as_ptr() as u64,
                incarnation: generation,
            }));
            if let Some(content) = surface.content.upgrade() {
                runtime.view().set_vexpand(true);
                runtime.view().set_hexpand(true);
                content.append(runtime.view());
            }
            *surface.runtime.borrow_mut() = Some(runtime);
        }
        Err(error) => {
            tracing::error!(%error, app = %app_id, "webkit runtime failed to start");
            if let Some(spinner) = surface.spinner.upgrade() {
                spinner.stop();
            }
            // The launch produced no runtime. WebKit has no asynchronous
            // `LaunchFailed` observation (`open` is synchronous and returns
            // `Err`), so the evidence is an unfinished launch: the table maps it
            // to `Error` and retires this token, keeping no invented identity.
            record_runtime_end(surface, token);
            show_status(
                surface,
                "Could not start the application",
                &error.to_string(),
                "Retry",
            );
        }
    }
}

fn handle_event(surface: &Rc<Surface>, token: RuntimeToken, event: WebEvent) {
    match event {
        WebEvent::LoadStarted => {
            if let Some(spinner) = surface.spinner.upgrade() {
                spinner.start();
            }
        }
        WebEvent::Loaded { url } => {
            if let Some(spinner) = surface.spinner.upgrade() {
                spinner.stop();
            }
            // Every view starts by finishing an internal `about:blank` load.
            // The table records nothing for a non-http(s) target, so the event
            // is forwarded as evidence rather than filtered here.
            let url_ok = url.starts_with("http://") || url.starts_with("https://");
            observe(surface, token, Observation::LoadFinished { url_ok });
        }
        WebEvent::LoadFailed {
            message,
            interrupted_by_download,
            ..
        } => {
            if let Some(spinner) = surface.spinner.upgrade() {
                spinner.stop();
            }
            // This runtime's own download replaced the navigation. The
            // interruption is expected, and the download reports whether the
            // launch actually produced a file, so the page failure is not
            // recorded. A genuine load failure still takes the path below.
            if interrupted_by_download {
                tracing::info!(
                    app_id = %surface.config.id,
                    "the load was interrupted by a download; the download reports the outcome"
                );
                return;
            }
            observe(
                surface,
                token,
                Observation::LoadFailed {
                    message: message.clone(),
                },
            );
            // A download converts its navigation into an interrupted load, so
            // WebKit reports `Frame load interrupted` next to the download
            // result. That report is a normal part of saving a file and must
            // not replace the download message the user needs.
            if message.contains("Frame load interrupted") {
                return;
            }
            // A live runtime keeps its view. The decision table records nothing
            // for `Active + LoadFailed`, so a status page here would hide a
            // healthy runtime behind a Retry button that the table refuses.
            // Show a banner with a real recovery action instead.
            if surface.token.get().is_some() {
                if let Some(banner) = surface.banner.upgrade() {
                    banner.set_button_label(Some("Reload"));
                    banner.set_title(&format!("Could not load the page: {message}"));
                    banner.set_revealed(true);
                }
            } else {
                show_status(surface, "Could not load the page", &message, "Retry");
            }
        }
        WebEvent::ProcessTerminated { reason, message } => {
            if !reason.is_failure() {
                return;
            }
            if let Some(spinner) = surface.spinner.upgrade() {
                spinner.stop();
            }
            observe(
                surface,
                token,
                Observation::RuntimeEnded {
                    clean: Some(false),
                },
            );
            show_status(
                surface,
                "The application stopped",
                &format!(
                    "The web process ended ({message}). The profile is intact; \
                     recover to start a new web process."
                ),
                "Recover",
            );
            // The view cannot be reused after a crash, and dropping it inside
            // its own `web-process-terminated` signal is unsafe. Take it out on
            // the next idle iteration. The token was retired by the committed
            // `Crashed` plan, so later signals from this view are dropped.
            let surface = Rc::clone(surface);
            glib::idle_add_local_once(move || {
                let _ = surface.runtime.borrow_mut().take();
            });
        }
        WebEvent::PermissionDenied { kind } => {
            tracing::info!(kind = %kind, "permission request denied by policy");
        }
        WebEvent::DownloadSaved {
            file_name,
            directory,
        } => {
            if let Some(banner) = surface.banner.upgrade() {
                banner.set_button_label(None);
                banner.set_title(&format!("Saved {file_name} to {directory}"));
                banner.set_revealed(true);
            }
            // A download result is not a lifecycle fact for a running runtime.
            // It completes a launch only when that launch had no page to show,
            // and the decision table makes that the only edge it records.
            observe(surface, token, Observation::DownloadOutcome { saved: true });
        }
        WebEvent::DownloadFailed { message } => {
            if let Some(banner) = surface.banner.upgrade() {
                banner.set_button_label(None);
                banner.set_title(&format!("Download failed: {message}"));
                banner.set_revealed(true);
            }
            observe(surface, token, Observation::DownloadOutcome { saved: false });
        }
        WebEvent::NavigationBlocked { .. } => {}
    }
}

/// One observation through the coordinator: adapter filter, decision, durable
/// commit, then a generation-bound acceptance.
///
/// A failed commit keeps the token and the runtime: the next observation
/// re-forms the same evidence. `accept_for` retires the token only for a
/// committed terminal plan, and `note` clears the local handle afterwards.
fn observe(surface: &Rc<Surface>, token: RuntimeToken, observation: Observation) {
    let app_id = surface.config.id;
    if token.app_id != app_id {
        tracing::error!(
            %app_id,
            token_app = %token.app_id,
            "refusing an observation bound to another application"
        );
        return;
    }

    // Layer 1 of the engine filter: this adapter never presents an observation
    // WebKit cannot produce. `observe` repeats the check before any decision.
    if !coordinator::observation_is_supported(Engine::WebKit, &observation) {
        tracing::error!(%app_id, ?observation, "refusing to emit a wrong-engine observation");
        return;
    }

    let state = match surface.context.registry.borrow().state(app_id) {
        Ok(state) => state,
        Err(error) => {
            tracing::warn!(%app_id, %error, "cannot read the lifecycle state");
            return;
        }
    };
    let decision = match surface
        .context
        .webkit_coordinator
        .borrow()
        .observe(&token, state, Engine::WebKit, &observation)
    {
        Ok(decision) => decision,
        Err(NexusError::StaleRuntimeToken { .. }) => {
            tracing::debug!(
                %app_id,
                "dropping an observation from a retired or replaced runtime"
            );
            return;
        }
        Err(error) => {
            tracing::error!(%app_id, %error, "the observation was rejected");
            return;
        }
    };

    let steps = steps_of(&decision);
    let committed = match surface
        .context
        .registry
        .borrow_mut()
        .commit_plan(app_id, &steps)
    {
        Ok(committed) => committed,
        Err(error) => {
            tracing::warn!(
                %app_id,
                %error,
                "could not record the observation; keeping the callback token"
            );
            return;
        }
    };
    let identity = surface.identity.get();
    match surface
        .context
        .webkit_coordinator
        .borrow_mut()
        .accept_for(&token, identity, committed, decision)
    {
        Ok(Plan::Nothing) => {}
        Ok(Plan::Act { transitions, .. }) => note(surface, &transitions),
        Ok(Plan::Refused {
            transitions,
            problem,
            ..
        }) => {
            tracing::warn!(
                %app_id,
                title = %problem.title,
                message = %problem.message,
                "observation refused"
            );
            note(surface, &transitions);
        }
        Err(error) => tracing::error!(%app_id, %error, "the observation plan was refused"),
    }
}

/// Records that the runtime this token was bound to never started. Only used
/// when the synchronous build failed, so the current row is `Launching` or
/// `Recovering`; the table records `Error` there.
fn record_runtime_end(surface: &Rc<Surface>, token: RuntimeToken) {
    observe(
        surface,
        token,
        Observation::RuntimeEnded { clean: None },
    );
}

fn steps_of(decision: &Decision) -> Vec<(AppState, Option<&str>)> {
    decision
        .transitions
        .iter()
        .map(|step| (step.to, step.details.as_deref()))
        .collect()
}

fn is_terminal(state: AppState) -> bool {
    matches!(
        state,
        AppState::Unloaded | AppState::Crashed | AppState::Error
    )
}

/// Applies the phase consequences of a committed plan.
///
/// The token is relinquished only after `accept`/`accept_for` retired it for a
/// terminal plan; the identity has already been recorded with the coordinator.
fn note(surface: &Surface, transitions: &[AppState]) {
    if transitions.is_empty() {
        return;
    }
    if transitions.last().is_some_and(|state| is_terminal(*state)) {
        surface.token.set(None);
        surface.identity.set(None);
    }
    surface.context.refresh_dashboard();
}

/// True when a callback still belongs to the live view and its accepted
/// generation. This is the barrier that keeps an old failure callback from
/// presenting anything over a newer runtime.
fn callback_is_current(
    current_generation: u64,
    generation: u64,
    current_token: Option<RuntimeToken>,
    token: RuntimeToken,
) -> bool {
    current_generation == generation && current_token == Some(token)
}

fn clear_banner(surface: &Surface) {
    if let Some(banner) = surface.banner.upgrade() {
        banner.set_revealed(false);
    }
}

fn show_status(surface: &Surface, title: &str, description: &str, action: &str) {
    if let Some(status) = surface.status.upgrade() {
        status.set_title(title);
        status.set_description(Some(description));
        status.set_icon_name(Some(if action == "Recover" {
            "dialog-warning-symbolic"
        } else {
            "network-error-symbolic"
        }));
    }
    if let Some(retry) = surface.retry.upgrade() {
        retry.set_label(action);
        retry.set_visible(action != "Close");
    }
    if let Some(stack) = surface.stack.upgrade() {
        stack.set_visible_child_name("status");
    }
}

/// Persists an explicit window close and returns the transitions to apply.
///
/// Every registry and coordinator guard is dropped before this returns, so the
/// caller can notify the UI (which re-enters the registry) without a live
/// borrow. A failed commit keeps the token; nothing is reported as closed.
fn record_window_close(surface: &Surface, token: RuntimeToken) -> Option<Vec<AppState>> {
    let app_id = surface.config.id;
    let state = match surface.context.registry.borrow().state(app_id) {
        Ok(state) => state,
        Err(error) => {
            tracing::warn!(%app_id, %error, "cannot read the lifecycle state");
            return None;
        }
    };
    let decision = coordinator::decide(
        state,
        Engine::WebKit,
        &Trigger::Observed(Observation::WindowClosed),
    );
    let steps = steps_of(&decision);
    let committed = match surface
        .context
        .registry
        .borrow_mut()
        .commit_plan(app_id, &steps)
    {
        Ok(committed) => committed,
        Err(error) => {
            tracing::warn!(
                %app_id,
                %error,
                "could not record the window close; the token is kept"
            );
            return None;
        }
    };
    let accepted = surface.context.webkit_coordinator.borrow_mut().accept_for(
        &token,
        surface.identity.get(),
        committed,
        decision,
    );
    match accepted {
        Ok(Plan::Nothing) => None,
        Ok(Plan::Act { transitions, .. }) | Ok(Plan::Refused { transitions, .. }) => {
            Some(transitions)
        }
        Err(error) => {
            tracing::error!(%app_id, %error, "the shutdown plan was refused");
            None
        }
    }
}

/// Records the end of the runtime and drops it.
///
/// A normal window close destroys the page, so an `Active`/`Idle` application
/// goes through `Unloading` to `Unloaded`. Closing while the first load is still
/// in flight cannot reach `Unloading` from `Launching`; the table records
/// `Error`, from which an explicit launch is possible.
fn shutdown(surface: &Surface) {
    if !surface.deleted.get() {
        // A window close is an explicit, adapter-owned end: dropping the view
        // destroys the embedded runtime. Route it through the coordinator so
        // only a committed terminal plan retires the token.
        if let Some(token) = surface.token.get() {
            // The commit and the acceptance both take guards. `note` refreshes
            // the dashboard, which re-enters the registry, so the guards must
            // be released before it runs. The helper therefore returns the
            // transitions instead of notifying inside the borrow scope.
            if let Some(transitions) = record_window_close(surface, token) {
                note(surface, &transitions);
            }
        }
        surface.context.refresh_dashboard();
    }

    if let Some(spinner) = surface.spinner.upgrade() {
        spinner.stop();
    }
    surface.runtime.borrow_mut().take();
}

fn confirm_delete(surface: &Rc<Surface>) {
    let Some(window) = surface.window.upgrade() else {
        return;
    };

    let surface = Rc::clone(surface);
    let name = surface.config.name.clone();
    crate::ui::dialogs::confirm_delete(
        &window,
        &name,
        Rc::clone(&surface.context),
        surface.config.id,
        move || {
            // The row is gone by now, so the close handler must not write
            // lifecycle events for it.
            surface.deleted.set(true);
            if let Some(window) = surface.window.upgrade() {
                window.close();
            }
        },
    );
}

/// A profile value used only when the real row is missing, so the error window
/// can be built without special-casing `Surface`.
fn placeholder_profile(config: &AppConfig) -> Profile {
    Profile {
        id: config.profile_id,
        engine: config.engine,
        storage_path: String::new(),
        created_at: config.created_at.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::callback_is_current;
    use crate::core::coordinator::RuntimeToken;

    fn token(generation: u64) -> RuntimeToken {
        RuntimeToken {
            app_id: uuid::Uuid::nil(),
            generation,
        }
    }

    #[test]
    fn a_callback_from_a_replaced_generation_is_not_current() {
        let live = token(2);
        assert!(callback_is_current(2, 2, Some(live), live));
        assert!(
            !callback_is_current(3, 2, Some(token(3)), live),
            "a callback from generation 2 was accepted by generation 3"
        );
    }

    #[test]
    fn a_callback_from_a_retired_token_is_not_current() {
        let retired = token(1);
        assert!(!callback_is_current(1, 1, None, retired));
        assert!(
            !callback_is_current(1, 1, Some(token(2)), retired),
            "a retired token was accepted by the live generation"
        );
    }
}
