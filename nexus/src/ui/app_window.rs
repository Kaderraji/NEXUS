//! The real WebKitGTK window for one application.
//!
//! This module is glue, not engine code: it owns the native window, decides what
//! a [`WebEvent`] means for the application's lifecycle state, and keeps the
//! runtime's lifetime equal to the window's. Everything WebKit-specific comes
//! from [`crate::webkit`].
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
use crate::core::lifecycle::AppState;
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
    /// Set when the application row is being deleted: the window closes without
    /// writing lifecycle events for a row that no longer exists.
    deleted: Cell<bool>,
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

    let stack = gtk::Stack::new();
    stack.set_vexpand(true);
    stack.add_named(&content, Some("browser"));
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
                    deleted: Cell::new(false),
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
                    deleted: Cell::new(false),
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
        deleted: Cell::new(false),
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
        retry.connect_clicked(move |_| {
            let next = match surface.context.registry.borrow().state(surface.config.id) {
                Ok(AppState::Crashed) => Some(AppState::Recovering),
                Ok(AppState::Error) => Some(AppState::Launching),
                _ => None,
            };
            launch(&surface, next);
        });
    }

    {
        let surface = Rc::clone(&surface);
        window.connect_close_request(move |_| {
            shutdown(&surface);
            Propagation::Proceed
        });
    }

    let entry = entry_state(&surface);
    launch(&surface, Some(entry));
    window
}

/// The state the window should move to before its runtime is built.
///
/// `Active`/`Idle` here means a previous NEXUS process (or a crashed window)
/// left the row believing a runtime exists. That runtime is gone, so the state
/// is first recorded as `Crashed` and the window then recovers into a new one.
fn entry_state(surface: &Surface) -> AppState {
    let state = match surface.context.registry.borrow().state(surface.config.id) {
        Ok(state) => state,
        Err(error) => {
            tracing::error!(%error, "cannot read lifecycle state");
            return AppState::Launching;
        }
    };

    match state {
        AppState::Installed | AppState::Unloaded | AppState::Error => AppState::Launching,
        AppState::Crashed => AppState::Recovering,
        AppState::Active | AppState::Idle => {
            transition(
                surface,
                AppState::Crashed,
                "no runtime was running for this window",
            );
            AppState::Recovering
        }
        // A stale `Launching`/`Recovering` (NEXUS exited mid-launch) is already
        // the right state; a `Unloading` row has no window to reopen.
        AppState::Launching => AppState::Launching,
        AppState::Recovering => AppState::Recovering,
        AppState::Unloading => AppState::Error,
    }
}

/// Records a transition, logging rather than propagating: a rejected transition
/// must not leave a window without content.
fn transition(surface: &Surface, next: AppState, details: &str) {
    match surface
        .context
        .registry
        .borrow_mut()
        .transition(surface.config.id, next, Some(details))
    {
        Ok(_) => {}
        Err(error) => tracing::warn!(%error, from = ?next, "lifecycle transition refused"),
    }
}

/// Builds a fresh runtime, replacing any previous one.
///
/// `next` is recorded first; it is the state this launch departs from
/// (`Launching` for a normal start, `Recovering` after a crash).
fn launch(surface: &Rc<Surface>, next: Option<AppState>) {
    if let Some(next) = next {
        if let Err(error) =
            surface
                .context
                .registry
                .borrow_mut()
                .transition(surface.config.id, next, None)
        {
            show_status(
                surface,
                "Cannot start",
                &format!("The application is not in a state that can start: {error}"),
                "Retry",
            );
            return;
        }
    }

    // The URL may have been edited while the window was open (the Retry flow
    // fixes a wrong URL), so the registry is the source of truth, not the copy
    // this window was built with.
    let app = match surface
        .context
        .registry
        .borrow()
        .require_app(surface.config.id)
    {
        Ok(app) => app,
        Err(error) => {
            tracing::error!(%error, app = %surface.config.id, "cannot re-read the application");
            show_status(
                surface,
                "Cannot start",
                &format!("The application could not be read: {error}"),
                "Retry",
            );
            transition(surface, AppState::Error, &error.to_string());
            return;
        }
    };
    if let Some(window) = surface.window.upgrade() {
        window.set_title(Some(&app.name));
    }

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
    let weak = Rc::downgrade(surface);
    let runtime = {
        let registry = surface.context.registry.borrow();
        WebRuntime::open(
            registry.profile_store(),
            app.id,
            &surface.profile,
            &app.url,
            move |event| {
                if let Some(surface) = weak.upgrade() {
                    if surface.generation.get() == generation {
                        handle_event(&surface, event);
                    }
                }
            },
        )
    };

    match runtime {
        Ok(runtime) => {
            if let Some(content) = surface.content.upgrade() {
                runtime.view().set_vexpand(true);
                runtime.view().set_hexpand(true);
                content.append(runtime.view());
            }
            *surface.runtime.borrow_mut() = Some(runtime);
        }
        Err(error) => {
            tracing::error!(%error, app = %surface.config.id, "webkit runtime failed to start");
            if let Some(spinner) = surface.spinner.upgrade() {
                spinner.stop();
            }
            show_status(
                surface,
                "Could not start the application",
                &error.to_string(),
                "Retry",
            );
            transition(surface, AppState::Error, &error.to_string());
        }
    }
}

fn handle_event(surface: &Rc<Surface>, event: WebEvent) {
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
            // That is not the application's page and must not make it Active.
            if !url.starts_with("http://") && !url.starts_with("https://") {
                return;
            }
            let state = surface.context.registry.borrow().state(surface.config.id);
            match state {
                Ok(AppState::Launching) | Ok(AppState::Recovering) => {
                    transition(surface, AppState::Active, "first main-frame load finished");
                    surface.context.refresh_dashboard();
                }
                _ => {}
            }
        }
        WebEvent::LoadFailed { message, .. } => {
            if let Some(spinner) = surface.spinner.upgrade() {
                spinner.stop();
            }
            let state = surface.context.registry.borrow().state(surface.config.id);
            if matches!(state, Ok(AppState::Launching) | Ok(AppState::Recovering)) {
                transition(surface, AppState::Error, &message);
                surface.context.refresh_dashboard();
            }
            show_status(surface, "Could not load the page", &message, "Retry");
        }
        WebEvent::ProcessTerminated { reason, message } => {
            if !reason.is_failure() {
                return;
            }
            if let Some(spinner) = surface.spinner.upgrade() {
                spinner.stop();
            }
            let state = surface.context.registry.borrow().state(surface.config.id);
            match state {
                Ok(AppState::Active) | Ok(AppState::Idle) => {
                    transition(surface, AppState::Crashed, &message);
                    surface.context.refresh_dashboard();
                }
                Ok(AppState::Launching) | Ok(AppState::Recovering) => {
                    transition(surface, AppState::Error, &message);
                    surface.context.refresh_dashboard();
                }
                _ => {}
            }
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
            // the next idle iteration.
            let surface = Rc::clone(surface);
            glib::idle_add_local_once(move || {
                let _ = surface.runtime.borrow_mut().take();
            });
        }
        WebEvent::PermissionDenied { kind } => {
            tracing::info!(kind = %kind, "permission request denied by policy");
        }
        WebEvent::DownloadBlocked { .. } | WebEvent::NavigationBlocked { .. } => {}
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

/// Records the end of the runtime and drops it.
///
/// A normal window close destroys the page, so an `Active`/`Idle` application
/// goes through `Unloading` to `Unloaded`. Closing while the first load is still
/// in flight cannot reach `Unloading` from the state machine; it is recorded as
/// `Error`, from which an explicit launch is possible.
fn shutdown(surface: &Surface) {
    let state = surface.context.registry.borrow().state(surface.config.id);
    if !surface.deleted.get() {
        match state {
            Ok(AppState::Active) | Ok(AppState::Idle) => {
                transition(surface, AppState::Unloading, "window closed");
                transition(surface, AppState::Unloaded, "window destroyed");
            }
            Ok(AppState::Launching) => {
                transition(
                    surface,
                    AppState::Error,
                    "window closed before the first load finished",
                );
            }
            _ => {}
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
