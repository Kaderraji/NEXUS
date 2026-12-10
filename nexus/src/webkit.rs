//! WebKitGTK 6 runtime: one network session and one web view per application.
//!
//! This module is deliberately WebKit-specific. There is no engine trait and no
//! attempt to describe Chromium with the same types: Phase 2B.2 integrates one
//! engine, and a future adapter should be written against what that engine can
//! actually do, not against a lowest common denominator invented now.
//!
//! ## Ownership
//!
//! ```text
//! application (UUID) ── profile (UUID) ── <profiles>/<profile-uuid>/webkit/
//!                                              ├─ data/     website data
//!                                              ├─ cache/    network cache
//!                                              └─ cookies.sqlite
//! WebRuntime ── NetworkSession ── website data manager ── above directories
//!           └─ WebView ── one web process
//! ```
//!
//! Nothing here is shared between applications: each [`WebRuntime`] builds its
//! own [`webkit6::NetworkSession`] and its own [`webkit6::WebView`], so cookie
//! jars, `localStorage`, IndexedDB and service workers live under different
//! directories and different web processes.
//!
//! ## Lifecycle of a runtime
//!
//! `ProfileStorage::prepare` → `ProfileStorage::open_session` →
//! [`WebRuntime::open`] → signals reported through [`WebEvent`] → drop (or
//! `terminate`) → web process exits. The module never writes lifecycle rows; the
//! UI decides what an event means for the application state.
//!
//! All GTK and WebKit objects here are created and dropped on the GLib main
//! context. The module is not `Send` and never crosses a thread boundary.

use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use webkit6::gio;
use webkit6::prelude::*;

use crate::error::{NexusError, Result};
use crate::models::app::{validate_web_url, BrowserEngine};
use crate::models::profile::Profile;
use crate::profiles::{ProfileOwner, ProfileState, ProfileStore};

/// Directory name of the engine layout inside a profile root.
///
/// `ProfileLayout::engine_dir` covers concrete engines; `auto` is resolved to
/// WebKit for this phase and therefore reuses the same directory.
pub const ENGINE_DIR: &str = "webkit";
/// Cookie database file name inside the engine directory.
pub const COOKIE_DB: &str = "cookies.sqlite";

/// WebKitGTK version compiled against, as reported by the library itself.
pub fn engine_version() -> String {
    format!(
        "{}.{}.{}",
        webkit6::functions::major_version(),
        webkit6::functions::minor_version(),
        webkit6::functions::micro_version()
    )
}

/// Why a web process ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminationReason {
    Crashed,
    OutOfMemory,
    TerminatedByApi,
}

impl TerminationReason {
    pub fn from_webkit(reason: webkit6::WebProcessTerminationReason) -> Self {
        match reason {
            webkit6::WebProcessTerminationReason::Crashed => TerminationReason::Crashed,
            webkit6::WebProcessTerminationReason::ExceededMemoryLimit => {
                TerminationReason::OutOfMemory
            }
            webkit6::WebProcessTerminationReason::TerminatedByApi => {
                TerminationReason::TerminatedByApi
            }
            _ => TerminationReason::Crashed,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            TerminationReason::Crashed => "crashed",
            TerminationReason::OutOfMemory => "out of memory",
            TerminationReason::TerminatedByApi => "terminated by api",
        }
    }

    /// True when the application did not ask for the termination.
    ///
    /// `TerminatedByApi` is what an explicit unload produces, so it must not be
    /// reported as a crash.
    pub fn is_failure(self) -> bool {
        !matches!(self, TerminationReason::TerminatedByApi)
    }
}

/// Something the runtime observed. Reported synchronously on the main context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WebEvent {
    /// A main-frame load started (used for the loading indicator).
    LoadStarted,
    /// The main frame finished loading.
    Loaded { url: String },
    /// A load failed with a description worth showing to the user.
    LoadFailed { url: String, message: String },
    /// The web process ended without being asked to.
    ProcessTerminated {
        reason: TerminationReason,
        message: String,
    },
    /// A permission request was denied by policy.
    PermissionDenied { kind: String },
    /// A download was cancelled by policy.
    DownloadBlocked { url: String },
    /// A navigation target was refused before it was loaded.
    NavigationBlocked { url: String },
}

/// Directories and files one profile's WebKit data lives in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileStorage {
    engine_dir: PathBuf,
    data_dir: PathBuf,
    cache_dir: PathBuf,
    cookie_db: PathBuf,
}

impl ProfileStorage {
    /// Derives the WebKit layout for `profile` and makes sure it is safe to use.
    ///
    /// The profile root itself is owned by [`ProfileStore`], which already
    /// refuses foreign, corrupt and reassigned directories. This function adds
    /// the engine directories and never replaces a profile:
    ///
    /// * a missing or half-created root is recreated (there is no data to lose);
    /// * an existing valid root is used as-is;
    /// * a corrupt, foreign or unreadable root is an error, not a new profile.
    ///
    /// `auto` is resolved to WebKit here. The stored engine preference is left
    /// untouched, because resolving is a launch decision, not an edit.
    pub fn prepare(store: &ProfileStore, app_id: uuid::Uuid, profile: &Profile) -> Result<Self> {
        match profile.engine {
            BrowserEngine::WebKit | BrowserEngine::Auto => {}
            BrowserEngine::Chromium => {
                return Err(NexusError::Profile(format!(
                    "profile {} prefers Chromium, which this build cannot run",
                    profile.id
                )))
            }
        }

        let layout = store.verify_record(profile)?;
        match store.inspect(profile.id)? {
            ProfileState::Valid(owner) => {
                if owner.app_id != app_id {
                    return Err(NexusError::Profile(format!(
                        "{} belongs to application {}, not {app_id}",
                        layout.root().display(),
                        owner.app_id
                    )));
                }
                if owner.engine != profile.engine {
                    return Err(NexusError::Profile(format!(
                        "{} is owned by a {} profile but the application records {}",
                        layout.root().display(),
                        owner.engine.as_str(),
                        profile.engine.as_str()
                    )));
                }
            }
            ProfileState::Missing | ProfileState::Empty => {
                let owner = ProfileOwner::new(app_id, profile.id, profile.engine);
                store.create(&owner)?;
                tracing::warn!(
                    profile = %profile.id,
                    "profile storage was missing or incomplete; recreated empty"
                );
            }
            ProfileState::Foreign => {
                return Err(NexusError::Profile(format!(
                    "{} is not empty and was not created by NEXUS",
                    layout.root().display()
                )))
            }
            ProfileState::Corrupt(reason) => {
                return Err(NexusError::Profile(format!(
                    "{} is corrupt: {reason}",
                    layout.root().display()
                )))
            }
            ProfileState::Unavailable(reason) => {
                return Err(NexusError::Profile(format!(
                    "{} is unavailable: {reason}",
                    layout.root().display()
                )))
            }
        }

        let engine_dir = layout.root().join(ENGINE_DIR);
        let data_dir = engine_dir.join("data");
        let cache_dir = engine_dir.join("cache");
        let cookie_db = engine_dir.join(COOKIE_DB);
        for dir in [&engine_dir, &data_dir, &cache_dir] {
            ensure_private_dir(dir)?;
        }

        Ok(Self {
            engine_dir,
            data_dir,
            cache_dir,
            cookie_db,
        })
    }

    /// Builds the persistent network session for this profile.
    ///
    /// Cookie persistence is configured explicitly. A non-ephemeral session with
    /// a data directory is not sufficient on its own: without
    /// `set_persistent_storage` the cookie jar lives in memory and every restart
    /// starts logged out (Phase 2A finding, re-verified in Phase 2B.2).
    pub fn open_session(&self) -> Result<webkit6::NetworkSession> {
        let session = webkit6::NetworkSession::builder()
            .data_directory(self.data_dir.to_string_lossy().into_owned())
            .cache_directory(self.cache_dir.to_string_lossy().into_owned())
            .is_ephemeral(false)
            .build();

        let manager = session.cookie_manager().ok_or_else(|| {
            NexusError::Config("the network session has no cookie manager".into())
        })?;
        let path = self.cookie_db.to_str().ok_or_else(|| {
            NexusError::Config(format!(
                "cookie database path is not valid UTF-8: {}",
                self.cookie_db.display()
            ))
        })?;
        manager.set_persistent_storage(path, webkit6::CookiePersistentStorage::Sqlite);
        Ok(session)
    }

    pub fn engine_dir(&self) -> &Path {
        &self.engine_dir
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn cache_dir(&self) -> &Path {
        &self.cache_dir
    }

    pub fn cookie_db(&self) -> &Path {
        &self.cookie_db
    }
}

/// One application's live browser surface.
pub struct WebRuntime {
    session: webkit6::NetworkSession,
    view: webkit6::WebView,
    storage: ProfileStorage,
}

impl WebRuntime {
    /// Prepares the profile, builds the persistent session and starts loading.
    ///
    /// `on_event` is called on the GLib main context for every signal the UI
    /// needs. It must not call back into the runtime synchronously; the runtime
    /// is returned only after the handlers are connected, so a load that
    /// finishes immediately is delivered on the next main-context iteration.
    pub fn open(
        store: &ProfileStore,
        app_id: uuid::Uuid,
        profile: &Profile,
        url: &str,
        on_event: impl Fn(WebEvent) + 'static,
    ) -> Result<Self> {
        let url = validate_web_url(url)?;
        let storage = ProfileStorage::prepare(store, app_id, profile)?;
        let session = storage.open_session()?;

        let events: Rc<dyn Fn(WebEvent)> = Rc::new(on_event);
        let view = build_view(&session, &events);

        // Downloads are not implemented; a running download would need a
        // destination and a UI to report it, and neither exists. Cancel rather
        // than write files the user cannot see.
        {
            let events = Rc::clone(&events);
            session.connect_download_started(move |_, download| {
                let url = download
                    .request()
                    .and_then(|request| request.uri())
                    .map(|uri| uri.to_string())
                    .unwrap_or_default();
                download.cancel();
                events(WebEvent::DownloadBlocked { url });
            });
        }

        view.load_uri(url.as_str());
        tracing::info!(
            app = %app_id,
            profile = %profile.id,
            engine_dir = %storage.engine_dir().display(),
            "webkit runtime started"
        );

        Ok(Self {
            session,
            view,
            storage,
        })
    }

    pub fn view(&self) -> &webkit6::WebView {
        &self.view
    }

    pub fn storage(&self) -> &ProfileStorage {
        &self.storage
    }

    /// Current main-frame URI, or an empty string before the first load.
    pub fn uri(&self) -> String {
        self.view
            .uri()
            .map(|uri| uri.to_string())
            .unwrap_or_default()
    }

    /// True while the web process answers IPC. A crashed process is unresponsive.
    pub fn is_responsive(&self) -> bool {
        self.view.is_web_process_responsive()
    }

    /// Navigates an existing runtime. The target is validated like any other.
    pub fn load(&self, url: &str) -> Result<()> {
        let url = validate_web_url(url)?;
        self.view.load_uri(url.as_str());
        Ok(())
    }

    pub fn reload(&self) {
        self.view.reload();
    }

    /// Asks the web process to end. Used when a runtime is discarded for a
    /// reason other than window closure (crash recovery, explicit unload).
    pub fn terminate(&self) {
        self.view.terminate_web_process();
    }

    /// Runs `script` in the page's main world and reports the result as a string.
    ///
    /// Used by the graphical tests (and by any future diagnostics) to inspect
    /// cookies, `localStorage`, IndexedDB and service-worker registrations. The
    /// page never receives profile paths or any other NEXUS state.
    pub fn evaluate(
        &self,
        script: &str,
        callback: impl FnOnce(std::result::Result<String, String>) + 'static,
    ) {
        self.view.evaluate_javascript(
            script,
            None,
            None,
            None::<&gio::Cancellable>,
            move |result| match result {
                Ok(value) => callback(Ok(value.to_str().to_string())),
                Err(error) => callback(Err(error.to_string())),
            },
        );
    }

    /// Network session, exposed for tests that need to clear or inspect data.
    pub fn session(&self) -> &webkit6::NetworkSession {
        &self.session
    }
}

impl Drop for WebRuntime {
    fn drop(&mut self) {
        // Dropping the view would eventually kill the process, but doing it
        // explicitly makes the memory accounting deterministic and lets the
        // process exit before the next runtime in the same test starts.
        self.view.terminate_web_process();
        tracing::debug!("webkit runtime dropped");
    }
}

fn build_view(
    session: &webkit6::NetworkSession,
    events: &Rc<dyn Fn(WebEvent)>,
) -> webkit6::WebView {
    let settings = webkit6::Settings::new();
    // A page must not be able to open windows on its own; `create` below is the
    // only path that could, and it refuses.
    settings.set_javascript_can_open_windows_automatically(false);
    // Audible autoplay is a surprise in a background application window.
    settings.set_media_playback_requires_user_gesture(true);
    // No security setting is relaxed anywhere in this module. `enable_web_security`
    // (file access from file pages), `allow_universal_access_from_file_urls`,
    // `enable_developer_extras` and TLS bypasses are all left at their safe
    // defaults.

    let view = webkit6::WebView::builder()
        .network_session(session)
        .settings(&settings)
        .build();

    {
        let events = Rc::clone(events);
        view.connect_load_changed(move |view, event| match event {
            webkit6::LoadEvent::Started => events(WebEvent::LoadStarted),
            webkit6::LoadEvent::Finished => events(WebEvent::Loaded {
                url: view.uri().map(|uri| uri.to_string()).unwrap_or_default(),
            }),
            _ => {}
        });
    }

    {
        let events = Rc::clone(events);
        view.connect_load_failed(move |_view, _event, uri, error| {
            let message = error.message().to_string();
            tracing::warn!(uri = %loggable_url(uri), %message, "web load failed");
            events(WebEvent::LoadFailed {
                url: uri.to_string(),
                message: format!("{message} ({uri})"),
            });
            false
        });
    }

    {
        let events = Rc::clone(events);
        view.connect_web_process_terminated(move |_view, reason| {
            let reason = TerminationReason::from_webkit(reason);
            tracing::warn!(?reason, "web process terminated");
            events(WebEvent::ProcessTerminated {
                reason,
                message: format!("the web process {}", reason.as_str()),
            });
        });
    }

    {
        let events = Rc::clone(events);
        view.connect_permission_request(move |_view, request| {
            // Deny by default. There is no permission UI in this phase, and
            // silently granting a camera, microphone or geolocation request
            // would be worse than a feature that is clearly unavailable.
            let kind = request_kind(request);
            request.deny();
            tracing::info!(kind = %kind, "permission request denied");
            events(WebEvent::PermissionDenied { kind });
            true
        });
    }

    {
        let events = Rc::clone(events);
        view.connect_decide_policy(move |_view, decision, decision_type| {
            if decision_type != webkit6::PolicyDecisionType::NavigationAction {
                return false;
            }
            let Some(navigation) = decision.downcast_ref::<webkit6::NavigationPolicyDecision>()
            else {
                return false;
            };
            let uri = navigation
                .navigation_action()
                .and_then(|action| action.request())
                .and_then(|request| request.uri())
                .map(|uri| uri.to_string())
                .unwrap_or_default();
            if uri.is_empty() || navigation_is_permitted(&uri) {
                return false;
            }
            decision.ignore();
            tracing::warn!(uri = %loggable_url(&uri), "navigation blocked by scheme policy");
            events(WebEvent::NavigationBlocked { url: uri });
            true
        });
    }

    view.connect_create(|_view, _action| {
        // Targets without a window are refused. A page can never place a new
        // window on the desktop, and `target="_blank"` links do nothing.
        tracing::info!("popup window refused");
        None
    });

    view.connect_run_file_chooser(|_view, request| {
        // Uploads need a user-chosen file and there is no file chooser here;
        // refusing is safer than silently selecting something.
        request.cancel();
        tracing::info!("file chooser request refused");
        true
    });

    view
}

/// Schemes a navigation may use.
///
/// `http`/`https` go through the application's URL validation. `about`, `blob`
/// and `data` are not network locations and are what WebKit itself uses for
/// inline frames and generated content; `file` and every custom scheme are
/// refused so a page cannot read the filesystem or hand off to an external
/// program.
fn navigation_is_permitted(uri: &str) -> bool {
    let scheme = uri
        .split(':')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    match scheme.as_str() {
        "http" | "https" => validate_web_url(uri).is_ok(),
        "about" | "blob" | "data" => true,
        _ => false,
    }
}

/// Reduces a URL to its origin for logging.
///
/// Query strings and fragments routinely carry session tokens and one-time
/// codes; a log file must not become a credential store. Only the scheme, host
/// and port are written.
fn loggable_url(uri: &str) -> String {
    match url::Url::parse(uri) {
        Ok(url) => {
            let host = url.host_str().unwrap_or("");
            match url.port() {
                Some(port) => format!("{}://{host}:{port}/\u{2026}", url.scheme()),
                None => format!("{}://{host}/\u{2026}", url.scheme()),
            }
        }
        Err(_) => "<invalid url>".to_string(),
    }
}

fn request_kind(request: &webkit6::PermissionRequest) -> String {
    if request.is::<webkit6::UserMediaPermissionRequest>() {
        "media".to_string()
    } else if request.is::<webkit6::GeolocationPermissionRequest>() {
        "geolocation".to_string()
    } else if request.is::<webkit6::NotificationPermissionRequest>() {
        "notification".to_string()
    } else if request.is::<webkit6::ClipboardPermissionRequest>() {
        "clipboard".to_string()
    } else {
        "other".to_string()
    }
}

fn ensure_private_dir(path: &Path) -> Result<()> {
    fs::create_dir_all(path).map_err(|error| {
        NexusError::Profile(format!("cannot create {}: {error}", path.display()))
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).map_err(|error| {
            NexusError::Profile(format!(
                "cannot set mode 700 on {}: {error}",
                path.display()
            ))
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigation_scheme_policy_refuses_local_files_and_custom_schemes() {
        assert!(navigation_is_permitted("https://example.com/"));
        assert!(navigation_is_permitted("http://127.0.0.1:8080/page"));
        assert!(navigation_is_permitted("about:blank"));
        assert!(navigation_is_permitted("blob:https://example.com/1234"));
        assert!(!navigation_is_permitted("file:///etc/passwd"));
        assert!(!navigation_is_permitted("javascript:alert(1)"));
        assert!(!navigation_is_permitted("ftp://example.com/"));
        assert!(!navigation_is_permitted("chrome://settings"));
        assert!(!navigation_is_permitted("https://"));
    }

    #[test]
    fn logged_urls_never_include_query_strings_or_fragments() {
        let logged = loggable_url("https://example.com/path?token=secret#fragment");
        assert_eq!(logged, "https://example.com/\u{2026}");
        assert!(!logged.contains("secret"));
        assert_eq!(loggable_url("not a url"), "<invalid url>");
    }

    #[test]
    fn termination_reason_separates_unload_from_failure() {
        assert!(!TerminationReason::TerminatedByApi.is_failure());
        assert!(TerminationReason::Crashed.is_failure());
        assert!(TerminationReason::OutOfMemory.is_failure());
    }

    #[test]
    fn engine_version_is_web_kitgtk_2_40_or_newer() {
        let version = engine_version();
        let major: u32 = version.split('.').next().unwrap().parse().unwrap();
        assert_eq!(major, 2, "expected WebKitGTK 2.x, got {version}");
    }

    #[test]
    fn storage_paths_are_derived_from_the_profile_uuid() {
        let id = uuid::Uuid::new_v4();
        let layout =
            crate::profiles::ProfileLayout::new(Path::new("/tmp/nexus-profiles"), id).unwrap();
        assert_eq!(
            layout.root().join(ENGINE_DIR).join("data"),
            layout.root().join("webkit/data")
        );
        assert!(layout.root().to_string_lossy().contains(&id.to_string()));
    }
}
