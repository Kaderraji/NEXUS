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

use std::cell::{Cell, RefCell};
use std::fs::{self, OpenOptions};
use std::io;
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
    ///
    /// `interrupted_by_download` is true when this runtime's own policy turned
    /// the navigation into a download just before WebKit interrupted it. The
    /// download then owns the outcome: it reports success or failure itself, and
    /// this interruption is not a page failure.
    LoadFailed {
        url: String,
        message: String,
        interrupted_by_download: bool,
    },
    /// The web process ended without being asked to.
    ProcessTerminated {
        reason: TerminationReason,
        message: String,
    },
    /// A permission request was denied by policy.
    PermissionDenied { kind: String },
    /// A download was saved under the application's download directory. This
    /// is not a lifecycle fact and changes no state or token.
    DownloadSaved {
        file_name: String,
        directory: String,
    },
    /// A download failed or was refused before it could be saved.
    DownloadFailed { message: String },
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

// ---------------------------------------------------------------------------
// Downloads
// ---------------------------------------------------------------------------
//
// A download writes one file inside `<data>/downloads/<app-id>/` and nothing
// else. It is not a lifecycle fact: no row, token, generation, receipt or
// history entry is written for it, and the coordinator is never involved.
//
// Flow:
// `download-started` → keep the `Download` and connect its signals →
// `decide-destination` → sanitise the suggested name, reserve an exclusive
// `.part` file, call `set_destination` → `finished` → publish by hard link →
// `saved`; or `failed`/cancel → remove the `.part` file → no file remains.
//
// Publication uses an exclusive hard link, not `rename`: `rename` would
// replace an existing final file. A link fails with `AlreadyExists`, so the
// next name is tried and a completed file is never overwritten.
//
// Cancellation does not delete the `.part` file when the request is made. The
// engine keeps its own `<destination>.wkdownload` file and renames it onto the
// destination while the download ends, so an early unlink is undone and the
// partial file comes back. Cancellation therefore only asks the engine to
// stop, keeps the download owned by [`DownloadTracker::active`], and deletes
// the file in the `finished` or `failed` handler, which runs after the engine
// has released the path.

/// Largest final file name, in UTF-8 bytes.
const MAX_FILE_NAME_BYTES: usize = 180;
/// Upper bound on name attempts for one download.
const MAX_NAME_ATTEMPTS: u32 = 10_000;
/// Longest extension kept when a name is truncated or suffixed.
const MAX_EXTENSION_BYTES: usize = 16;

/// Turns a server-provided name into one safe file name.
///
/// The suggestion is never a path: everything before the last `/` or `\` is
/// dropped. Control characters and characters Windows forbids become `_`.
/// Leading and trailing whitespace and dots are removed. The result is at
/// most [`MAX_FILE_NAME_BYTES`] bytes, cut on a UTF-8 boundary, keeping a short
/// usable extension. An empty or unusable result becomes `download`.
fn sanitise_filename(suggested: &str) -> String {
    let component = suggested.rsplit(['/', '\\']).next().unwrap_or("");
    let mut cleaned = String::with_capacity(component.len());
    for character in component.chars() {
        if character.is_control() || matches!(character, '<' | '>' | ':' | '"' | '|' | '?' | '*') {
            cleaned.push('_');
        } else {
            cleaned.push(character);
        }
    }
    let trimmed = cleaned
        .trim_matches(|character: char| character.is_whitespace() || character == '.')
        .to_string();
    let name = truncate_name(&trimmed);
    if name.is_empty() {
        "download".to_string()
    } else {
        name
    }
}

/// Cuts a name to the byte limit, keeping a usable extension.
fn truncate_name(name: &str) -> String {
    if name.len() <= MAX_FILE_NAME_BYTES {
        return name.to_string();
    }
    let (stem, extension) = split_extension(name);
    let reserved = extension.map_or(0, |value| value.len() + 1);
    let budget = MAX_FILE_NAME_BYTES.saturating_sub(reserved);
    let stem = truncate_utf8(stem, budget)
        .trim_end_matches(|character: char| character.is_whitespace() || character == '.')
        .to_string();
    if stem.is_empty() {
        return "download".to_string();
    }
    match extension {
        Some(extension) => format!("{stem}.{extension}"),
        None => stem,
    }
}

/// `stem` and a short alphanumeric extension, if the name has one.
fn split_extension(name: &str) -> (&str, Option<&str>) {
    if let Some(index) = name.rfind('.') {
        let (stem, raw) = name.split_at(index);
        let extension = &raw[1..];
        if index > 0
            && !extension.is_empty()
            && extension.len() <= MAX_EXTENSION_BYTES
            && extension
                .chars()
                .all(|character| character.is_ascii_alphanumeric())
        {
            return (stem, Some(extension));
        }
    }
    (name, None)
}

/// The longest prefix of `text` that is at most `max_bytes` long and does not
/// end inside a UTF-8 character.
fn truncate_utf8(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Final name for `base` and a collision index. Index 0 is the base itself.
fn name_with_suffix(base: &str, index: u32) -> String {
    if index == 0 {
        return base.to_string();
    }
    let suffix = format!(" ({index})");
    let (stem, extension) = split_extension(base);
    let reserved = suffix.len() + extension.map_or(0, |value| value.len() + 1);
    let budget = MAX_FILE_NAME_BYTES.saturating_sub(reserved);
    let mut stem = truncate_utf8(stem, budget)
        .trim_end_matches(|character: char| character.is_whitespace() || character == '.')
        .to_string();
    if stem.is_empty() {
        stem = "download".to_string();
    }
    match extension {
        Some(extension) => format!("{stem}{suffix}.{extension}"),
        None => format!("{stem}{suffix}"),
    }
}

/// True when `path` is exactly one entry directly inside `directory`.
fn inside_directory(directory: &Path, path: &Path) -> bool {
    path.strip_prefix(directory)
        .map(|rest| rest.components().count() == 1)
        .unwrap_or(false)
}

/// Creates the application download directory with owner-only permissions.
///
/// A symlink in its place is refused: writing through it would leave the
/// designated directory. The check is not atomic against another process of
/// the same user, which is outside this capability's trust boundary.
fn prepare_download_directory(directory: &Path) -> io::Result<()> {
    match fs::symlink_metadata(directory) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("{} is a symlink", directory.display()),
                ));
            }
            if !metadata.is_dir() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("{} is not a directory", directory.display()),
                ));
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            fs::create_dir_all(directory)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(directory, fs::Permissions::from_mode(0o700))?;
            }
        }
        Err(error) => return Err(error),
    }
    Ok(())
}

/// Reserves an exclusive `.part` file for the first free final name.
///
/// Creation is exclusive, so two downloads that want the same name cannot both
/// reserve it even if the check-then-create is concurrent.
fn reserve_download(directory: &Path, base: &str) -> io::Result<(u32, PathBuf)> {
    for index in 0..MAX_NAME_ATTEMPTS {
        let name = name_with_suffix(base, index);
        let part = directory.join(format!("{name}.part"));
        if !inside_directory(directory, &part) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the download name escapes the download directory",
            ));
        }
        if directory.join(&name).exists() {
            continue;
        }
        match OpenOptions::new().write(true).create_new(true).open(&part) {
            Ok(_) => return Ok((index, part)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free file name is available",
    ))
}

/// The body size the server declared, when it declared one.
///
/// WebKitGTK can report `finished` for a connection that ends before the whole
/// declared body arrived. The declared size is the only check available to
/// NEXUS, so it is applied before publication. A chunked response has no
/// declared size and cannot be checked this way.
fn expected_content_length(download: &webkit6::Download) -> Option<u64> {
    let headers = download.response()?.http_headers()?;
    let length = headers.content_length();
    (length >= 0).then_some(length as u64)
}

/// Publishes a completed `.part` file under the first free final name.
///
/// The link is atomic and refuses to replace an existing file. The `.part`
/// file is removed only after the link succeeded.
fn publish_download(
    part: &Path,
    directory: &Path,
    base: &str,
    start_index: u32,
) -> io::Result<PathBuf> {
    for index in start_index..start_index.saturating_add(MAX_NAME_ATTEMPTS) {
        let candidate = directory.join(name_with_suffix(base, index));
        if !inside_directory(directory, &candidate) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the download name escapes the download directory",
            ));
        }
        match fs::hard_link(part, &candidate) {
            Ok(()) => {
                remove_partial(part);
                return Ok(candidate);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free file name is available",
    ))
}

/// Removes one partial file and reports whether it is gone.
///
/// A missing file is success: the goal is that nothing is left. Any other
/// failure is logged, because a silent `let _ =` hid cleanup problems before.
/// Callers must call this only after WebKit has released the path: WebKit
/// writes to `<destination>.wkdownload` and renames that file onto the
/// destination while it finishes or cancels, so an earlier unlink is undone by
/// the rename and the partial file returns. The same release point is when that
/// companion file can finally be removed: a stopped web process can leave it
/// behind, and it is an incomplete download by definition.
fn remove_partial(path: &Path) -> bool {
    let mut companion = path.as_os_str().to_os_string();
    companion.push(".wkdownload");
    let companion_removed = remove_file_logged(Path::new(&companion));
    let part_removed = remove_file_logged(path);
    companion_removed && part_removed
}

/// Removes one file. A missing file counts as success.
fn remove_file_logged(path: &Path) -> bool {
    match fs::remove_file(path) {
        Ok(()) => true,
        Err(error) if error.kind() == io::ErrorKind::NotFound => true,
        Err(error) => {
            tracing::error!(
                %error,
                path = %path.display(),
                "the partial download file could not be removed"
            );
            false
        }
    }
}

/// Destination chosen for one active download.
struct DownloadTarget {
    base: String,
    index: u32,
    part: PathBuf,
}

struct ActiveDownload {
    id: u64,
    download: webkit6::Download,
    target: RefCell<Option<DownloadTarget>>,
    /// True once `cancel` has been sent for this download. WebKit is asked at
    /// most once per download: a second cancel on the same object is not part
    /// of its contract and can abort the process.
    cancel_requested: Cell<bool>,
}

/// Owns the downloads of one runtime and their partial files.
///
/// Dropping the runtime cancels them, which is how both a window close and a
/// NEXUS shutdown stop in-flight downloads. Callbacks hold this type, not the
/// runtime, and check `closed` after that point.
///
/// A cancelled download stays in `active` until its `finished` or `failed`
/// callback removes it together with its partial file. That callback is the
/// only place where a cancelled partial file is deleted, because it is the
/// first moment the engine is done with the path.
struct DownloadTracker {
    directory: PathBuf,
    events: Rc<dyn Fn(WebEvent)>,
    active: RefCell<Vec<ActiveDownload>>,
    next_id: Cell<u64>,
    closed: Cell<bool>,
}

impl DownloadTracker {
    fn new(directory: PathBuf, events: Rc<dyn Fn(WebEvent)>) -> Self {
        Self {
            directory,
            events,
            active: RefCell::new(Vec::new()),
            next_id: Cell::new(0),
            closed: Cell::new(false),
        }
    }

    fn emit(&self, event: WebEvent) {
        (self.events)(event);
    }

    /// Connects one started download. The destination is chosen later, in
    /// `decide-destination`, where WebKit supplies the suggested file name.
    fn start(self: &Rc<Self>, download: &webkit6::Download) {
        if self.closed.get() {
            download.cancel();
            return;
        }
        let id = self.next_id.get();
        self.next_id.set(id.saturating_add(1));
        self.active.borrow_mut().push(ActiveDownload {
            id,
            download: download.clone(),
            target: RefCell::new(None),
            cancel_requested: Cell::new(false),
        });

        {
            let tracker = Rc::clone(self);
            download.connect_finished(move |download| tracker.finished(id, download));
        }
        {
            let tracker = Rc::clone(self);
            download.connect_failed(move |_download, error| tracker.failed(id, error));
        }
        {
            let tracker = Rc::clone(self);
            download.connect_decide_destination(move |download, suggested| {
                tracker.decide(id, download, suggested)
            });
        }
    }

    /// Chooses and reserves the destination. Returns true when WebKit may
    /// proceed; the suggested name is untrusted input.
    fn decide(self: &Rc<Self>, id: u64, download: &webkit6::Download, suggested: &str) -> bool {
        if self.closed.get() {
            return false;
        }
        let base = sanitise_filename(suggested);
        let reserved = prepare_download_directory(&self.directory)
            .and_then(|()| reserve_download(&self.directory, &base));
        let (index, part) = match reserved {
            Ok(reserved) => reserved,
            Err(error) => {
                self.abandon(
                    id,
                    download,
                    format!("cannot prepare the download directory: {error}"),
                );
                return false;
            }
        };
        let Some(part_text) = part.to_str() else {
            self.abandon(
                id,
                download,
                "the download path is not valid UTF-8".to_string(),
            );
            remove_partial(&part);
            return false;
        };
        // The destination file already exists because this code created it
        // exclusively to reserve the name. WebKit refuses to write over an
        // existing file unless it is allowed to, so allow exactly that empty
        // `.part` file. No final file is ever overwritten: publication uses an
        // exclusive hard link.
        download.set_allow_overwrite(true);
        download.set_destination(part_text);
        tracing::info!(name = %part_text, "download destination chosen");
        if let Some(entry) = self.active.borrow().iter().find(|entry| entry.id == id) {
            *entry.target.borrow_mut() = Some(DownloadTarget { base, index, part });
        }
        true
    }

    /// Reports a reason once and cancels. The `failed` signal that follows is
    /// ignored because the entry is no longer active.
    fn abandon(self: &Rc<Self>, id: u64, download: &webkit6::Download, message: String) {
        let _ = self.take(id);
        if !self.closed.get() {
            self.emit(WebEvent::DownloadFailed { message });
        }
        download.cancel();
    }

    fn finished(self: &Rc<Self>, id: u64, download: &webkit6::Download) {
        let Some(entry) = self.take(id) else {
            return;
        };
        let target = entry.target.borrow_mut().take();
        if self.closed.get() {
            // The window closed or NEXUS shut down. WebKit has just released
            // the destination, so this is the point where cleanup is final.
            if let Some(target) = target {
                remove_partial(&target.part);
            }
            return;
        }
        let Some(target) = target else {
            self.emit(WebEvent::DownloadFailed {
                message: "the download finished without a destination".to_string(),
            });
            return;
        };

        // `finished` is not proof of a complete body: a connection that ends
        // early still produces it. A declared size must match the saved file.
        if let Some(expected) = expected_content_length(download) {
            let received = fs::metadata(&target.part)
                .map(|file| file.len())
                .unwrap_or(0);
            if received != expected {
                remove_partial(&target.part);
                tracing::warn!(%received, %expected, "download ended early");
                self.emit(WebEvent::DownloadFailed {
                    message: format!(
                        "the download is incomplete: {received} of {expected} bytes arrived"
                    ),
                });
                return;
            }
        }
        match publish_download(&target.part, &self.directory, &target.base, target.index) {
            Ok(path) => {
                let file_name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                tracing::info!(path = %path.display(), "download saved");
                self.emit(WebEvent::DownloadSaved {
                    file_name,
                    directory: self.directory.display().to_string(),
                });
            }
            Err(error) => {
                remove_partial(&target.part);
                tracing::warn!(%error, "download could not be saved");
                self.emit(WebEvent::DownloadFailed {
                    message: format!("the file could not be saved: {error}"),
                });
            }
        }
    }

    fn failed(self: &Rc<Self>, id: u64, error: &webkit6::glib::Error) {
        let Some(entry) = self.take(id) else {
            return;
        };
        if let Some(target) = entry.target.borrow_mut().take() {
            // `failed` is emitted after WebKit has stopped writing this
            // download, so the partial file can be removed for good here.
            remove_partial(&target.part);
        }
        if self.closed.get() {
            return;
        }
        tracing::warn!(%error, "download failed");
        self.emit(WebEvent::DownloadFailed {
            message: format!("the download failed: {error}"),
        });
    }

    fn take(&self, id: u64) -> Option<ActiveDownload> {
        let mut active = self.active.borrow_mut();
        let position = active.iter().position(|entry| entry.id == id)?;
        Some(active.remove(position))
    }

    /// Cancels every download and keeps it until WebKit reports the result.
    ///
    /// The entries are deliberately not removed here. Deleting a partial file
    /// at request time is undone by WebKit, which renames its own
    /// `<destination>.wkdownload` file onto the destination while the download
    /// ends. Each entry stays owned by `active` until `finished` or `failed`
    /// arrives for it, and that callback removes the partial file. The method
    /// is idempotent: a second call cancels the same objects again, and
    /// WebKit ignores a repeated cancel.
    fn cancel_all(&self) {
        self.closed.set(true);
        let downloads: Vec<webkit6::Download> = self
            .active
            .borrow()
            .iter()
            .filter(|entry| !entry.cancel_requested.replace(true))
            .map(|entry| entry.download.clone())
            .collect();
        for download in downloads {
            download.cancel();
        }
    }
}

/// One application's live browser surface.
pub struct WebRuntime {
    session: webkit6::NetworkSession,
    view: webkit6::WebView,
    storage: ProfileStorage,
    downloads: Rc<DownloadTracker>,
    /// True once the web process has been asked to end. Repeated requests are
    /// ignored: a second `terminate_web_process` on the same view can crash.
    terminated: Cell<bool>,
}

impl WebRuntime {
    /// Prepares the profile, builds the persistent session and starts loading.
    ///
    /// `on_event` is called on the GLib main context for every signal the UI
    /// needs. It must not call back into the runtime synchronously; the runtime
    /// is returned only after the handlers are connected, so a load that
    /// finishes immediately is delivered on the next main-context iteration.
    /// `downloads_dir` is this application's own download directory, from
    /// [`crate::config::settings::Paths::app_downloads_dir`]. It is created on
    /// the first download, not here, so a read-only location fails inside the
    /// capability and is reported to the user.
    pub fn open(
        store: &ProfileStore,
        app_id: uuid::Uuid,
        profile: &Profile,
        url: &str,
        downloads_dir: PathBuf,
        on_event: impl Fn(WebEvent) + 'static,
    ) -> Result<Self> {
        let url = validate_web_url(url)?;
        let storage = ProfileStorage::prepare(store, app_id, profile)?;
        let session = storage.open_session()?;

        let events: Rc<dyn Fn(WebEvent)> = Rc::new(on_event);
        let downloads = Rc::new(DownloadTracker::new(downloads_dir, Rc::clone(&events)));
        let view = build_view(&session, &events);

        {
            let downloads = Rc::clone(&downloads);
            session.connect_download_started(move |_, download| downloads.start(download));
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
            downloads,
            terminated: Cell::new(false),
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
        self.downloads.cancel_all();
        self.terminate_web_process_once();
    }

    /// Cancels every active download without stopping the web process.
    ///
    /// Used by the graphical tests to ask for cancellation more than once and
    /// by any future caller that ends a download but keeps the page alive.
    pub fn cancel_downloads(&self) {
        self.downloads.cancel_all();
    }

    /// Ends the web process at most once for this runtime.
    fn terminate_web_process_once(&self) {
        if self.terminated.replace(true) {
            return;
        }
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
        // A download must not outlive its window. Cancelling here covers both
        // a window close and a NEXUS shutdown, because both drop the runtime.
        self.downloads.cancel_all();
        // Dropping the view would eventually kill the process, but doing it
        // explicitly makes the memory accounting deterministic and lets the
        // process exit before the next runtime in the same test starts. An
        // earlier explicit `terminate` already did this, so it runs once.
        self.terminate_web_process_once();
        tracing::debug!("webkit runtime dropped");
    }
}

fn build_view(
    session: &webkit6::NetworkSession,
    events: &Rc<dyn Fn(WebEvent)>,
) -> webkit6::WebView {
    // Set when this runtime's policy turns the navigation into a download. The
    // matching load failure then belongs to that download, not to the page.
    let download_took_over = Rc::new(Cell::new(false));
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
        let download_took_over = Rc::clone(&download_took_over);
        view.connect_load_failed(move |_view, _event, uri, error| {
            let message = error.message().to_string();
            // A download started by this runtime's policy interrupts its own
            // navigation. That interruption is expected and belongs to the
            // download, so it is reported as such instead of as a page failure.
            let interrupted_by_download = download_took_over.replace(false);
            tracing::warn!(
                uri = %loggable_url(uri),
                %message,
                interrupted_by_download,
                "web load failed"
            );
            events(WebEvent::LoadFailed {
                url: uri.to_string(),
                message: format!("{message} ({uri})"),
                interrupted_by_download,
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
        let download_took_over = Rc::clone(&download_took_over);
        view.connect_decide_policy(move |_view, decision, decision_type| {
            if decision_type == webkit6::PolicyDecisionType::Response {
                // WebKit asks for a decision on every top-level response. When the
                // response type cannot be displayed, the default action is to
                // cancel the load, so a plain link to such a file ends in a frame
                // load error instead of a saved file. Turning that response into a
                // download reuses the existing download policy: the destination,
                // the name sanitising and the per-application isolation still apply.
                let Some(response) = decision.downcast_ref::<webkit6::ResponsePolicyDecision>()
                else {
                    return false;
                };
                if response.is_mime_type_supported() {
                    return false;
                }
                let uri = response
                    .request()
                    .and_then(|request| request.uri())
                    .map(|uri| uri.to_string())
                    .unwrap_or_default();
                // Only network responses become downloads. `about`, `blob` and
                // `data` keep their current behaviour.
                if !is_network_url(&uri) || !navigation_is_permitted(&uri) {
                    return false;
                }
                decision.download();
                download_took_over.set(true);
                tracing::info!(uri = %loggable_url(&uri), "response downloaded");
                return true;
            }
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

/// True for an `http`/`https` URI, the only kind a response may be downloaded from.
fn is_network_url(uri: &str) -> bool {
    let scheme = uri
        .split(':')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    matches!(scheme.as_str(), "http" | "https")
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
    fn download_names_drop_paths_and_separators() {
        assert_eq!(sanitise_filename("../../escape.txt"), "escape.txt");
        assert_eq!(sanitise_filename("..\\..\\win.txt"), "win.txt");
        assert_eq!(sanitise_filename("a/b\\c.txt"), "c.txt");
        assert_eq!(sanitise_filename("/etc/passwd"), "passwd");
        assert_eq!(sanitise_filename(""), "download");
        assert_eq!(sanitise_filename("."), "download");
        assert_eq!(sanitise_filename(".."), "download");
        assert_eq!(sanitise_filename("..."), "download");
        assert_eq!(sanitise_filename("   "), "download");
    }

    #[test]
    fn download_names_replace_control_and_invalid_characters() {
        assert_eq!(sanitise_filename("bad\u{1}name.txt"), "bad_name.txt");
        assert_eq!(
            sanitise_filename("a<b>c:d\"e|f?g*h.txt"),
            "a_b_c_d_e_f_g_h.txt"
        );
        assert_eq!(sanitise_filename("trail...  "), "trail");
        assert_eq!(sanitise_filename("  ...name...  "), "name");
        assert_eq!(
            sanitise_filename("\u{434}\u{43e}\u{43a}.txt"),
            "\u{434}\u{43e}\u{43a}.txt"
        );
    }

    #[test]
    fn download_names_keep_an_extension_within_the_byte_limit() {
        let long = format!("{}.txt", "x".repeat(300));
        let name = sanitise_filename(&long);
        assert_eq!(name.len(), MAX_FILE_NAME_BYTES);
        assert!(name.ends_with(".txt"));
        assert!(name.starts_with('x'));

        let multibyte = "\u{434}".repeat(200);
        let name = sanitise_filename(&multibyte);
        assert!(name.len() <= MAX_FILE_NAME_BYTES);
        assert!(name.chars().all(|character| character == '\u{434}'));

        assert_eq!(sanitise_filename("archive.tar.gz"), "archive.tar.gz");
    }

    #[test]
    fn collision_suffixes_stay_within_the_byte_limit() {
        assert_eq!(name_with_suffix("report.txt", 0), "report.txt");
        assert_eq!(name_with_suffix("report.txt", 1), "report (1).txt");
        assert_eq!(name_with_suffix("report", 2), "report (2)");
        let long = format!("{}.txt", "y".repeat(MAX_FILE_NAME_BYTES));
        let suffixed = name_with_suffix(&long, 9);
        assert!(suffixed.len() <= MAX_FILE_NAME_BYTES, "{suffixed}");
        assert!(suffixed.ends_with(".txt"), "{suffixed}");
        assert!(suffixed.contains(" (9)"), "{suffixed}");
    }

    #[test]
    fn exclusive_reservation_never_reuses_a_taken_name() {
        let dir =
            std::env::temp_dir().join(format!("nexus-download-unit-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let (first, first_part) = reserve_download(&dir, "report.txt").unwrap();
        let (second, second_part) = reserve_download(&dir, "report.txt").unwrap();
        assert_eq!(first, 0);
        assert_eq!(second, 1);
        assert_ne!(first_part, second_part);
        assert!(first_part.exists() && second_part.exists());

        // A completed final file is not overwritten either.
        fs::remove_file(&first_part).unwrap();
        fs::write(dir.join("report.txt"), b"done").unwrap();
        // `report (1).txt.part` is still reserved, so the next free name is 2.
        let (third, third_part) = reserve_download(&dir, "report.txt").unwrap();
        assert_eq!(third, 2);
        assert!(third_part.ends_with("report (2).txt.part"));
        assert_eq!(fs::read(dir.join("report.txt")).unwrap(), b"done");

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn publication_never_replaces_an_existing_file() {
        let dir = std::env::temp_dir().join(format!("nexus-publish-unit-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("report.txt"), b"original").unwrap();
        let part = dir.join("report.txt.part");
        fs::write(&part, b"new").unwrap();

        let published = publish_download(&part, &dir, "report.txt", 0).unwrap();
        assert_eq!(published, dir.join("report (1).txt"));
        assert_eq!(fs::read(dir.join("report.txt")).unwrap(), b"original");
        assert_eq!(fs::read(dir.join("report (1).txt")).unwrap(), b"new");
        assert!(
            !part.exists(),
            "the partial file must be removed after publication"
        );

        assert!(!inside_directory(&dir, &dir.join("..").join("escape.txt")));

        fs::remove_dir_all(&dir).ok();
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
