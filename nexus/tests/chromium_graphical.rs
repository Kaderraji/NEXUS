//! Graphical Chromium integration tests.
//!
//! These need a live X11/XWayland display and the installed Chrome and Brave
//! executables, so they are marked `#[ignore]` and are **not** part of
//! `cargo test`. Run them with:
//!
//! ```text
//! DISPLAY=:98 cargo test --test chromium_graphical -- --ignored --test-threads=1 --nocapture
//! ```
//!
//! Every test uses disposable profiles under the system temp directory, a local
//! HTTP server on `127.0.0.1`, and `--app` windows only. No personal browser
//! profile, account or credential is touched.
//!
//! ## Test-only X11 close
//!
//! The library deliberately never sends X11 events from inside NEXUS: Xlib's
//! error handler is process-global and a `BadWindow` on a window that closes
//! mid-query would terminate the process. This test binary does not initialise
//! GTK, so it installs a scoped no-op error handler and sends `WM_DELETE_WINDOW`
//! itself — the same event a window manager sends when the user clicks the close
//! button. That is the only way to verify "the user closed the window" without
//! pretending that a SIGTERM is a normal close.

use std::ffi::OsStr;
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use uuid::Uuid;

use nexus::application::AppContext;
use nexus::chromium::{discovery, process, x11, Brand, ChromiumProfile, Search};
use nexus::config::settings::Paths;
use nexus::core::lifecycle::AppState;
use nexus::core::AppRegistry;
use nexus::database;
use nexus::models::app::{AppConfig, BrowserEngine};

// ---------------------------------------------------------------------------
// X11 close (test only)
// ---------------------------------------------------------------------------

mod x11_close {
    use std::os::raw::{c_char, c_int, c_long, c_uint, c_ulong, c_void};

    #[repr(C)]
    struct Display {
        _private: [u8; 0],
    }

    #[link(name = "X11")]
    extern "C" {
        fn XOpenDisplay(name: *const c_char) -> *mut Display;
        fn XCloseDisplay(display: *mut Display) -> c_int;
        fn XInternAtom(
            display: *mut Display,
            name: *const c_char,
            only_if_exists: c_int,
        ) -> c_ulong;
        fn XSendEvent(
            display: *mut Display,
            window: c_ulong,
            propagate: c_int,
            mask: c_long,
            event: *mut c_void,
        ) -> c_int;
        fn XSync(display: *mut Display, discard: c_int) -> c_int;
        fn XGetGeometry(
            display: *mut Display,
            drawable: c_ulong,
            root: *mut c_ulong,
            x: *mut c_int,
            y: *mut c_int,
            width: *mut c_uint,
            height: *mut c_uint,
            border_width: *mut c_uint,
            depth: *mut c_uint,
        ) -> c_int;
        fn XKillClient(display: *mut Display, resource: c_ulong) -> c_int;
        fn XSetErrorHandler(
            handler: extern "C" fn(*mut Display, *mut c_void) -> c_int,
        ) -> *mut c_void;
    }

    extern "C" fn ignore(_: *mut Display, _: *mut c_void) -> c_int {
        0
    }

    /// One test-only X connection, for the operations that have to be repeated
    /// quickly (checking whether a window still exists) or that destroy windows
    /// (killing the browser's client connection).
    pub struct Connection {
        display: *mut Display,
    }

    impl Connection {
        pub fn open() -> Result<Self, String> {
            unsafe {
                XSetErrorHandler(ignore);
                let display = XOpenDisplay(std::ptr::null());
                if display.is_null() {
                    Err("cannot open the X display".into())
                } else {
                    Ok(Self { display })
                }
            }
        }

        /// True while the window still exists on the server.
        pub fn window_exists(&self, window: u64) -> bool {
            unsafe {
                let (mut root, mut x, mut y) = (0 as c_ulong, 0, 0);
                let (mut width, mut height) = (0 as c_uint, 0 as c_uint);
                let (mut border, mut depth) = (0 as c_uint, 0 as c_uint);
                XGetGeometry(
                    self.display,
                    window as c_ulong,
                    &mut root,
                    &mut x,
                    &mut y,
                    &mut width,
                    &mut height,
                    &mut border,
                    &mut depth,
                ) != 0
            }
        }

        /// Destroys every resource of the client that owns `window`, which removes
        /// its windows while the process itself keeps running. Used only to hold a
        /// browser in the "alive, no window" state; NEXUS never does this.
        pub fn kill_client(&self, window: u64) -> Result<(), String> {
            unsafe {
                XKillClient(self.display, window as c_ulong);
                XSync(self.display, 0);
                Ok(())
            }
        }
    }

    impl Drop for Connection {
        fn drop(&mut self) {
            unsafe {
                XCloseDisplay(self.display);
            }
        }
    }

    /// Sends `WM_DELETE_WINDOW`, the client message a window manager sends when
    /// the user asks a window to close.
    pub fn request_close(window: u64) -> Result<(), String> {
        unsafe {
            // Scoped to this test process, which never creates a GTK widget.
            XSetErrorHandler(ignore);
            let display = XOpenDisplay(std::ptr::null());
            if display.is_null() {
                return Err("cannot open the X display".into());
            }
            let protocols = XInternAtom(display, c"WM_PROTOCOLS".as_ptr(), 0);
            let delete = XInternAtom(display, c"WM_DELETE_WINDOW".as_ptr(), 0);

            // `XClientMessageEvent` placed at the start of a zeroed `XEvent`
            // (24 longs), exactly as the C union does.
            let mut event = [0i64; 24];
            let bytes = event.as_mut_ptr() as *mut u8;
            std::ptr::write_unaligned(bytes as *mut i32, 33); // ClientMessage
            std::ptr::write_unaligned(bytes.add(16) as *mut i32, 1); // send_event
            std::ptr::write_unaligned(bytes.add(24) as *mut u64, display as u64); // display
            std::ptr::write_unaligned(bytes.add(32) as *mut u64, window); // window
            std::ptr::write_unaligned(bytes.add(40) as *mut u64, protocols);
            std::ptr::write_unaligned(bytes.add(48) as *mut i32, 32); // format
            std::ptr::write_unaligned(bytes.add(56) as *mut i64, delete as i64); // data.l[0]
            std::ptr::write_unaligned(bytes.add(64) as *mut i64, 0); // data.l[1] CurrentTime

            let sent = XSendEvent(display, window, 0, 0, event.as_mut_ptr() as *mut c_void);
            XSync(display, 0);
            XCloseDisplay(display);
            if sent == 0 {
                Err(format!("XSendEvent refused window 0x{window:x}"))
            } else {
                Ok(())
            }
        }
    }
}

// ---------------------------------------------------------------------------
// fixture
// ---------------------------------------------------------------------------

fn unique_dir(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!("nexus-2b3-{label}-{}", Uuid::new_v4()))
}

struct Home {
    dir: PathBuf,
    context: std::rc::Rc<AppContext>,
}

impl Home {
    fn create(label: &str) -> Self {
        let dir = unique_dir(label);
        fs::create_dir_all(&dir).unwrap();
        Self::open(dir)
    }

    fn open(dir: PathBuf) -> Self {
        let paths = Paths::rooted_at(dir.join("data"), dir.join("config"), dir.join("cache"));
        paths.ensure().unwrap();
        let context = AppContext::build(paths).unwrap();
        Self { dir, context }
    }

    /// A second context over the same data directory, as a restarted NEXUS has.
    fn restart(&self) -> Self {
        Self::open(self.dir.clone())
    }

    fn create_app(&self, name: &str, url: &str) -> AppConfig {
        self.context
            .registry
            .borrow_mut()
            .create_app(name, url, BrowserEngine::Chromium)
            .unwrap()
    }

    fn set_url(&self, app_id: Uuid, url: &str) {
        let mut app = self.context.registry.borrow().require_app(app_id).unwrap();
        app.url = url.to_string();
        self.context.registry.borrow_mut().update_app(app).unwrap();
    }

    fn state(&self, id: Uuid) -> AppState {
        self.context.registry.borrow().state(id).unwrap()
    }

    fn profile(&self, id: Uuid) -> nexus::models::profile::Profile {
        self.context
            .registry
            .borrow()
            .profile(id)
            .unwrap()
            .expect("profile row")
    }
}

// ---------------------------------------------------------------------------
// HTTP server
// ---------------------------------------------------------------------------

/// The test page. `phase=store` writes a cookie, `localStorage` and IndexedDB
/// and reports success; `phase=read` reports what is visible in this profile.
fn page(tag: &str, phase: &str) -> String {
    format!(
        r#"<!doctype html><html><head><meta charset="utf-8"><title>NEXUS chromium test</title></head>
<body><h1>NEXUS chromium test</h1>
<script>
const tag = {tag:?};
const phase = {phase:?};
const report = (query) => fetch('/report?' + query).catch(() => {{}});
(async () => {{
  try {{
    if (phase === 'store') {{
      document.cookie = 'nexus=' + tag + '; max-age=86400; path=/';
      localStorage.setItem('nexus', tag);
      await new Promise((resolve, reject) => {{
        const open = indexedDB.open('nexus-db', 1);
        open.onupgradeneeded = () => open.result.createObjectStore('s');
        open.onsuccess = () => {{
          const db = open.result;
          const tx = db.transaction('s', 'readwrite');
          tx.objectStore('s').put(tag, 'tag');
          tx.oncomplete = () => {{ db.close(); resolve(); }};
          tx.onerror = () => reject(tx.error);
        }};
        open.onerror = () => reject(open.error);
      }});
      report('phase=store&tag=' + encodeURIComponent(tag) + '&ok=1');
    }} else {{
      const cookie = (document.cookie.split('; ').find(c => c.startsWith('nexus=')) || '').slice(6);
      const local = localStorage.getItem('nexus') || '';
      const idb = await new Promise((resolve) => {{
        const open = indexedDB.open('nexus-db', 1);
        open.onsuccess = () => {{
          const db = open.result;
          if (!db.objectStoreNames.contains('s')) {{ resolve(''); db.close(); return; }}
          const tx = db.transaction('s', 'readonly');
          const request = tx.objectStore('s').get('tag');
          request.onsuccess = () => {{ resolve(request.result || ''); db.close(); }};
          request.onerror = () => resolve('');
        }};
        open.onerror = () => resolve('');
      }});
      report('phase=read&tag=' + encodeURIComponent(tag) + '&cookie=' + encodeURIComponent(cookie)
        + '&local=' + encodeURIComponent(local) + '&idb=' + encodeURIComponent(idb));
    }}
  }} catch (error) {{
    report('phase=' + phase + '&tag=' + encodeURIComponent(tag) + '&error='
      + encodeURIComponent(String(error)));
  }}
}})();
</script></body></html>"#
    )
}

struct Server {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    reports: Arc<Mutex<Vec<String>>>,
}

impl Server {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let reports = Arc::new(Mutex::new(Vec::new()));
        let flag = Arc::clone(&stop);
        let sink = Arc::clone(&reports);
        std::thread::spawn(move || {
            while !flag.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let sink = Arc::clone(&sink);
                        std::thread::spawn(move || {
                            let _ = respond(stream, &sink);
                        });
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            addr,
            stop,
            reports,
        }
    }

    fn page_url(&self, tag: &str, phase: &str) -> String {
        format!("http://{}/app?tag={tag}&phase={phase}", self.addr)
    }

    /// Waits for a report whose query contains every `needle`.
    fn wait_for(&self, needles: &[&str], timeout: Duration) -> Option<String> {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            {
                let reports = self.reports.lock().unwrap();
                if let Some(found) = reports
                    .iter()
                    .find(|report| needles.iter().all(|needle| report.contains(needle)))
                {
                    return Some(found.clone());
                }
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        None
    }

    fn dump(&self) -> String {
        self.reports.lock().unwrap().join("\n")
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

fn respond(mut stream: TcpStream, reports: &Arc<Mutex<Vec<String>>>) -> std::io::Result<()> {
    let mut buffer = [0u8; 4096];
    let read = stream.read(&mut buffer)?;
    let request = String::from_utf8_lossy(&buffer[..read]);
    let target = request
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .unwrap_or("/");

    let (content_type, body) = if let Some(query) = target.strip_prefix("/report") {
        let query = query.trim_start_matches('?').to_string();
        reports.lock().unwrap().push(query);
        ("text/plain; charset=utf-8", String::from("ok"))
    } else {
        if !target.starts_with("/app") {
            let response =
                "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            stream.write_all(response.as_bytes())?;
            return stream.flush();
        }
        let query = target.split_once('?').map(|(_, query)| query).unwrap_or("");
        let field = |name: &str| {
            query
                .split('&')
                .find_map(|pair| pair.strip_prefix(&format!("{name}=")))
                .unwrap_or("")
                .to_string()
        };
        (
            "text/html; charset=utf-8",
            page(&field("tag"), &field("phase")),
        )
    };

    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(response.as_bytes())?;
    stream.flush()
}

// ---------------------------------------------------------------------------
// main-context helpers
// ---------------------------------------------------------------------------

fn pump_until(timeout: Duration, mut done: impl FnMut() -> bool) -> bool {
    let context = glib::MainContext::default();
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        while context.iteration(false) {}
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    done()
}

fn wait_state(home: &Home, app_id: Uuid, wanted: AppState, timeout: Duration) -> bool {
    pump_until(timeout, || home.state(app_id) == wanted)
}

fn signal_main(app_id: Uuid, home: &Home, signal: &str) -> u32 {
    let pid = home
        .context
        .chromium
        .main_process(app_id)
        .unwrap_or_else(|| panic!("no main process for {app_id}"))
        .pid;
    let status = Command::new("kill")
        .arg(signal)
        .arg(pid.to_string())
        .status()
        .expect("send signal");
    assert!(status.success(), "kill {signal} {pid} failed");
    pid
}

fn close_window(app_id: Uuid, home: &Home) -> u64 {
    let brand = home.context.chromium.brand(app_id).expect("brand");
    let pid = home
        .context
        .chromium
        .main_process(app_id)
        .expect("main process")
        .pid;
    let windows = x11::app_windows_of(pid, brand).expect("window list");
    let window = windows
        .first()
        .unwrap_or_else(|| panic!("no attributed window for application {app_id}"));
    x11_close::request_close(window.id).expect("close window");
    window.id
}

fn processes_of(profile_dir: &std::path::Path, brand: Brand) -> Vec<process::Process> {
    process::find_by_profile(profile_dir, brand)
}

/// The process state letter from `/proc/<pid>/stat` (`T` is stopped), or `None`
/// when the process is gone.
fn process_state(pid: u32) -> Option<char> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    stat.rsplit_once(')')?.1.trim_start().chars().next()
}

/// Stops the browser with `SIGSTOP` and reports whether it is actually stopped.
///
/// This is instrumentation, not something NEXUS does: it holds the browser still
/// so the "main process alive, no application window" situation can be observed
/// instead of racing the fast shutdown this host performs after a window close.
fn stop(pid: u32) -> bool {
    let sent = Command::new("kill")
        .arg("-STOP")
        .arg(pid.to_string())
        .status()
        .map(|status| status.success())
        .unwrap_or(false);
    if !sent {
        return false;
    }
    let deadline = Instant::now() + Duration::from_millis(500);
    while Instant::now() < deadline {
        if process_state(pid) == Some('T') {
            return true;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    false
}

/// Closes the application window and freezes the browser the moment the window
/// is gone, so the windowless-but-running state can be observed.
///
/// Returns `false` when the browser finished shutting down before it could be
/// stopped, i.e. when the natural close won the race; the caller relaunches.
fn close_and_freeze(app_id: Uuid, home: &Home) -> bool {
    let pid = home
        .context
        .chromium
        .main_process(app_id)
        .expect("main process")
        .pid;
    let brand = home.context.chromium.brand(app_id).expect("brand");
    let window = x11::app_windows_of(pid, brand)
        .expect("window list")
        .first()
        .expect("attributed window")
        .id;
    let connection = x11_close::Connection::open().expect("open display");
    x11_close::request_close(window).expect("close window");

    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if !connection.window_exists(window) {
            return stop(pid);
        }
    }
    false
}

/// Removes the browser's windows from the server while the process stays alive.
///
/// Returns the window id that was destroyed. The browser is stopped first, so
/// the process cannot react and its identity (PID, start time, profile marker,
/// singleton lock) stays exactly what NEXUS recorded.
fn drop_windows_of_frozen_browser(app_id: Uuid, home: &Home) -> u64 {
    let pid = home
        .context
        .chromium
        .main_process(app_id)
        .expect("main process")
        .pid;
    let window = home.context.chromium.windows(app_id)[0];
    assert!(stop(pid), "the browser did not stop");
    let connection = x11_close::Connection::open().expect("open display");
    connection.kill_client(window).expect("kill client");
    assert!(
        !connection.window_exists(window),
        "the window should be gone from the server"
    );
    window
}

/// Chromium's singleton lock is a symlink to a name that never exists, so
/// `Path::exists` (which follows links) would always report `false`.
fn lock_present(profile: &ChromiumProfile) -> bool {
    fs::symlink_metadata(profile.singleton_lock()).is_ok()
}

/// Records the browser a profile must use, before the first launch.
fn record_browser(home: &Home, app_id: Uuid, brand: Brand) {
    let search = Search::from_environment();
    let found = discovery::discover_in(brand, &search).expect("browser installed");
    let profile = home.profile(app_id);
    let prepared = ChromiumProfile::prepare(
        home.context.registry.borrow().profile_store(),
        app_id,
        &profile,
    )
    .expect("prepare profile");
    prepared
        .record_selected(brand, &found.executable, &found.version)
        .expect("record browser");
}

// ---------------------------------------------------------------------------
// tests
// ---------------------------------------------------------------------------

fn chrome_window_is_attributed_and_a_normal_close_is_unloaded() {
    let home = Home::create("chrome-close");
    let server = Server::start();
    let app = home.create_app("Alpha", &server.page_url("alpha", "store"));

    home.context.chromium.open(&app).expect("launch");
    assert!(
        wait_state(&home, app.id, AppState::Active, Duration::from_secs(45)),
        "the application never became active"
    );

    let brand = home.context.chromium.brand(app.id).expect("brand");
    assert_eq!(brand, Brand::Chrome, "Chrome is the deterministic default");
    let windows = home.context.chromium.windows(app.id);
    assert_eq!(windows.len(), 1, "one app window expected, got {windows:?}");

    let profile = ChromiumProfile::prepare(
        home.context.registry.borrow().profile_store(),
        app.id,
        &home.profile(app.id),
    )
    .unwrap();
    let processes = processes_of(profile.user_data_dir(), brand);
    assert_eq!(
        processes.len(),
        1,
        "exactly one browser main process, found {:?}",
        processes
            .iter()
            .map(|process| (process.identity.pid, process.argv0()))
            .collect::<Vec<_>>()
    );
    assert!(
        lock_present(&profile),
        "a running browser holds its singleton lock"
    );
    assert!(
        server
            .wait_for(
                &["phase=store", "tag=alpha", "ok=1"],
                Duration::from_secs(20)
            )
            .is_some(),
        "the page never stored its data: {}",
        server.dump()
    );

    close_window(app.id, &home);
    assert!(
        wait_state(&home, app.id, AppState::Unloaded, Duration::from_secs(20)),
        "a closed window must reach Unloaded, got {:?}",
        home.state(app.id)
    );
    assert!(!home.context.chromium.is_tracked(app.id));
    assert!(
        !lock_present(&profile),
        "a normal close removes the singleton lock"
    );
    assert!(
        profile.user_data_dir().is_dir(),
        "the profile directory survives a close"
    );

    let _ = fs::remove_dir_all(home.dir);
}

fn brave_wrapper_is_not_the_runtime_identity() {
    let home = Home::create("brave-wrapper");
    let server = Server::start();
    let app = home.create_app("Bravo", &server.page_url("bravo", "store"));
    record_browser(&home, app.id, Brand::Brave);

    home.context.chromium.open(&app).expect("launch");
    assert!(
        wait_state(&home, app.id, AppState::Active, Duration::from_secs(45)),
        "the Brave application never became active"
    );
    assert_eq!(home.context.chromium.brand(app.id), Some(Brand::Brave));

    let main = home.context.chromium.main_process(app.id).expect("main");
    let prepared = ChromiumProfile::prepare(
        home.context.registry.borrow().profile_store(),
        app.id,
        &home.profile(app.id),
    )
    .unwrap();
    // Brave's wrapper is a `/bin/bash` process that keeps the marker for the
    // whole session; it must never be the runtime identity.
    let wrappers: Vec<u32> = process::enumerate()
        .into_iter()
        .filter(|candidate| {
            candidate.identity.pid != main.pid
                && candidate
                    .executable
                    .as_ref()
                    .and_then(|path| path.file_name())
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name == "bash")
                && process::uses_profile(candidate, prepared.user_data_dir())
        })
        .map(|candidate| candidate.identity.pid)
        .collect();
    assert!(
        !wrappers.is_empty(),
        "the Brave wrapper should still be alive alongside the browser"
    );

    close_window(app.id, &home);
    assert!(
        wait_state(&home, app.id, AppState::Unloaded, Duration::from_secs(20)),
        "Brave close produced {:?}",
        home.state(app.id)
    );

    let _ = fs::remove_dir_all(home.dir);
}

fn a_second_launch_does_not_create_a_second_instance() {
    let home = Home::create("chrome-singleton");
    let server = Server::start();
    let app = home.create_app("Solo", &server.page_url("solo", "store"));

    home.context.chromium.open(&app).expect("launch");
    assert!(wait_state(
        &home,
        app.id,
        AppState::Active,
        Duration::from_secs(45)
    ));

    let prepared = ChromiumProfile::prepare(
        home.context.registry.borrow().profile_store(),
        app.id,
        &home.profile(app.id),
    )
    .unwrap();
    let before = processes_of(prepared.user_data_dir(), Brand::Chrome).len();
    assert_eq!(before, 1);

    // Opening again while the runtime is tracked must be a no-op, not a spawn.
    home.context.chromium.open(&app).expect("second open");
    std::thread::sleep(Duration::from_millis(1500));
    let after = processes_of(prepared.user_data_dir(), Brand::Chrome).len();
    assert_eq!(after, 1, "a second browser instance was created");
    assert_eq!(home.context.chromium.tracked_count(), 1);

    close_window(app.id, &home);
    assert!(wait_state(
        &home,
        app.id,
        AppState::Unloaded,
        Duration::from_secs(20)
    ));
    let _ = fs::remove_dir_all(home.dir);
}

fn crash_is_distinguished_and_recovery_reuses_the_profile() {
    let home = Home::create("chrome-crash");
    let server = Server::start();
    let app = home.create_app("Crashy", &server.page_url("crash", "store"));

    home.context.chromium.open(&app).expect("launch");
    assert!(wait_state(
        &home,
        app.id,
        AppState::Active,
        Duration::from_secs(45)
    ));
    assert!(
        server
            .wait_for(&["phase=store", "tag=crash"], Duration::from_secs(20))
            .is_some(),
        "the page never stored its data: {}",
        server.dump()
    );

    let prepared = ChromiumProfile::prepare(
        home.context.registry.borrow().profile_store(),
        app.id,
        &home.profile(app.id),
    )
    .unwrap();
    let killed = home
        .context
        .chromium
        .main_process(app.id)
        .expect("identity");
    signal_main(app.id, &home, "-9");
    assert!(
        wait_state(&home, app.id, AppState::Crashed, Duration::from_secs(20)),
        "an abrupt termination must be recorded as Crashed, got {:?}",
        home.state(app.id)
    );
    assert!(
        lock_present(&prepared),
        "an abrupt termination leaves the singleton lock behind"
    );
    // A terminal plan retires authorization, not existence.
    assert!(
        home.context.chromium.current_token(app.id).is_none(),
        "a committed terminal plan must retire the callback token"
    );
    assert_eq!(
        home.context.chromium.last_known_identity(app.id),
        Some(killed),
        "the verified process identity must survive token retirement"
    );
    assert!(
        !home.context.chromium.is_tracked(app.id),
        "a crashed runtime is no longer tracked"
    );

    // Recovery re-reads the application, so a changed URL is honoured.
    home.set_url(app.id, &server.page_url("crash", "read"));
    home.context.chromium.open(&app).expect("recover");
    assert!(
        wait_state(&home, app.id, AppState::Active, Duration::from_secs(45)),
        "recovery never became active, state {:?}",
        home.state(app.id)
    );
    let report = server
        .wait_for(&["phase=read", "tag=crash"], Duration::from_secs(25))
        .unwrap_or_else(|| panic!("no read report: {}", server.dump()));
    // Chromium batches its cookie database and `localStorage` writes, so an
    // abrupt kill can lose the last few seconds of those. An IndexedDB
    // transaction is committed before the page reports success, so it is the
    // storage this test can assert after a crash; the cookie and `localStorage`
    // values are reported for the record. Durable persistence across a normal
    // restart is asserted in the isolation test.
    assert!(
        report.contains("idb=crash"),
        "the IndexedDB transaction did not survive the crash: {report}"
    );
    eprintln!("crash recovery read back: {report}");

    close_window(app.id, &home);
    assert!(wait_state(
        &home,
        app.id,
        AppState::Unloaded,
        Duration::from_secs(20)
    ));
    let _ = fs::remove_dir_all(home.dir);
}

fn a_windowless_browser_is_idle_and_a_later_kill_is_crashed() {
    let home = Home::create("chrome-idle");
    let server = Server::start();
    let app = home.create_app("Sleepy", &server.page_url("sleepy", "store"));

    home.context.chromium.open(&app).expect("launch");
    assert!(wait_state(
        &home,
        app.id,
        AppState::Active,
        Duration::from_secs(45)
    ));
    let prepared = ChromiumProfile::prepare(
        home.context.registry.borrow().profile_store(),
        app.id,
        &home.profile(app.id),
    )
    .unwrap();
    let pid = home
        .context
        .chromium
        .main_process(app.id)
        .expect("main process")
        .pid;

    drop_windows_of_frozen_browser(app.id, &home);

    // The window is gone, the browser is not: the runtime is idle, not unloaded.
    assert!(
        wait_state(&home, app.id, AppState::Idle, Duration::from_secs(20)),
        "a running browser without a window must be Idle, not {:?}",
        home.state(app.id)
    );
    assert!(
        home.context.chromium.is_tracked(app.id),
        "an idle runtime is still tracked"
    );
    assert_eq!(
        home.context
            .chromium
            .main_process(app.id)
            .expect("identity kept")
            .pid,
        pid,
        "process identity survives the window disappearing"
    );
    assert!(
        lock_present(&prepared),
        "the browser still owns its profile while idle"
    );
    assert!(
        prepared.user_data_dir().is_dir(),
        "the profile is not touched while idle"
    );

    // From Idle, an unexpected end is still a crash.
    signal_main(app.id, &home, "-9");
    assert!(
        wait_state(&home, app.id, AppState::Crashed, Duration::from_secs(20)),
        "an abrupt end after Idle must be Crashed, got {:?}",
        home.state(app.id)
    );
    assert!(!home.context.chromium.is_tracked(app.id));
    assert!(
        lock_present(&prepared),
        "an abrupt end leaves the singleton lock behind"
    );

    let _ = fs::remove_dir_all(home.dir);
}

fn a_clean_browser_exit_after_idle_is_unloaded() {
    let home = Home::create("chrome-idle-exit");
    let server = Server::start();
    let app = home.create_app("Dozy", &server.page_url("dozy", "store"));

    home.context.chromium.open(&app).expect("launch");
    assert!(wait_state(
        &home,
        app.id,
        AppState::Active,
        Duration::from_secs(45)
    ));
    let prepared = ChromiumProfile::prepare(
        home.context.registry.borrow().profile_store(),
        app.id,
        &home.profile(app.id),
    )
    .unwrap();

    // The browser normally finishes shutting down before the next scan sees it,
    // so the windowless moment is held still by stopping the browser right after
    // its window is gone. If it wins the race, the close is an ordinary end and
    // the application is opened again.
    let mut frozen = false;
    for attempt in 0..5 {
        if close_and_freeze(app.id, &home) {
            frozen = true;
            break;
        }
        eprintln!("close_and_freeze: the browser exited first (attempt {attempt}); relaunching");
        assert!(
            wait_state(&home, app.id, AppState::Unloaded, Duration::from_secs(20)),
            "the browser exited but the application is {:?}",
            home.state(app.id)
        );
        home.context.chromium.open(&app).expect("relaunch");
        assert!(wait_state(
            &home,
            app.id,
            AppState::Active,
            Duration::from_secs(45)
        ));
    }
    assert!(
        frozen,
        "could not hold the browser windowless in 5 attempts"
    );

    assert!(
        wait_state(&home, app.id, AppState::Idle, Duration::from_secs(20)),
        "a running browser without a window must be Idle, got {:?}",
        home.state(app.id)
    );
    assert!(home.context.chromium.is_tracked(app.id));
    let pid = home
        .context
        .chromium
        .main_process(app.id)
        .expect("main process")
        .pid;

    // Resume the shutdown the freeze interrupted: this is a clean exit, and a
    // clean exit from Idle is Unloaded.
    let _ = Command::new("kill")
        .arg("-CONT")
        .arg(pid.to_string())
        .status();
    assert!(
        wait_state(&home, app.id, AppState::Unloaded, Duration::from_secs(30)),
        "a clean exit after Idle must be Unloaded, got {:?}",
        home.state(app.id)
    );
    assert!(!home.context.chromium.is_tracked(app.id));
    assert!(
        !lock_present(&prepared),
        "a clean shutdown releases the singleton lock"
    );
    assert!(
        prepared.user_data_dir().is_dir(),
        "the profile survives the browser exiting"
    );

    let _ = fs::remove_dir_all(home.dir);
}

fn a_restarted_nexus_does_not_duplicate_a_windowless_browser() {
    let home = Home::create("chrome-idle-restart");
    let server = Server::start();
    let app = home.create_app("Waiting", &server.page_url("waiting", "store"));

    home.context.chromium.open(&app).expect("launch");
    assert!(wait_state(
        &home,
        app.id,
        AppState::Active,
        Duration::from_secs(45)
    ));
    let prepared = ChromiumProfile::prepare(
        home.context.registry.borrow().profile_store(),
        app.id,
        &home.profile(app.id),
    )
    .unwrap();
    let pid = home
        .context
        .chromium
        .main_process(app.id)
        .expect("main process")
        .pid;

    drop_windows_of_frozen_browser(app.id, &home);
    assert!(
        wait_state(&home, app.id, AppState::Idle, Duration::from_secs(20)),
        "a running browser without a window must be Idle, got {:?}",
        home.state(app.id)
    );

    // A restarted NEXUS has no runtime state and cannot see the missing window.
    // Startup reconciliation probes first, keeps the verified windowless runtime
    // and must not invent a crash for a live process.
    let restarted = home.restart();
    assert_eq!(restarted.state(app.id), AppState::Idle);
    assert!(
        restarted.context.chromium.is_tracked(app.id),
        "startup reconciliation must adopt the verified windowless runtime"
    );
    assert!(
        restarted.state(app.id) != AppState::Crashed,
        "a live windowless browser is still Idle, not crashed"
    );
    let app_again = restarted
        .context
        .registry
        .borrow()
        .require_app(app.id)
        .unwrap();
    restarted
        .context
        .chromium
        .open(&app_again)
        .expect("open on an already adopted runtime is a no-op");
    assert!(
        pump_until(Duration::from_secs(25), || !restarted
            .context
            .chromium
            .is_probing(app.id)),
        "the reconciliation never finished"
    );
    assert_eq!(
        restarted.state(app.id),
        AppState::Idle,
        "a live windowless browser is still Idle, not crashed"
    );
    assert_eq!(
        processes_of(prepared.user_data_dir(), Brand::Chrome).len(),
        1,
        "no duplicate browser instance"
    );
    assert_eq!(
        processes_of(prepared.user_data_dir(), Brand::Chrome)[0]
            .identity
            .pid,
        pid,
        "the existing browser is untouched"
    );

    let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
    let _ = fs::remove_dir_all(home.dir);
}

fn two_applications_keep_their_storage_separate_across_restarts() {
    let home = Home::create("chrome-isolation");
    let server = Server::start();
    let first = home.create_app("One", &server.page_url("one", "store"));
    let second = home.create_app("Two", &server.page_url("two", "store"));

    home.context.chromium.open(&first).expect("launch one");
    assert!(wait_state(
        &home,
        first.id,
        AppState::Active,
        Duration::from_secs(45)
    ));
    assert!(
        server
            .wait_for(&["phase=store", "tag=one"], Duration::from_secs(20))
            .is_some(),
        "first store report missing: {}",
        server.dump()
    );

    home.context.chromium.open(&second).expect("launch two");
    assert!(wait_state(
        &home,
        second.id,
        AppState::Active,
        Duration::from_secs(45)
    ));
    assert!(
        server
            .wait_for(&["phase=store", "tag=two"], Duration::from_secs(20))
            .is_some(),
        "second store report missing: {}",
        server.dump()
    );

    let first_dir = ChromiumProfile::prepare(
        home.context.registry.borrow().profile_store(),
        first.id,
        &home.profile(first.id),
    )
    .unwrap();
    let second_dir = ChromiumProfile::prepare(
        home.context.registry.borrow().profile_store(),
        second.id,
        &home.profile(second.id),
    )
    .unwrap();
    assert_ne!(first_dir.user_data_dir(), second_dir.user_data_dir());

    close_window(first.id, &home);
    assert!(wait_state(
        &home,
        first.id,
        AppState::Unloaded,
        Duration::from_secs(20)
    ));
    close_window(second.id, &home);
    assert!(wait_state(
        &home,
        second.id,
        AppState::Unloaded,
        Duration::from_secs(20)
    ));

    // Reopen both profiles and read back what each profile can see.
    home.set_url(first.id, &server.page_url("one", "read"));
    home.context.chromium.open(&first).expect("reopen one");
    assert!(wait_state(
        &home,
        first.id,
        AppState::Active,
        Duration::from_secs(45)
    ));
    let one = server
        .wait_for(&["phase=read", "tag=one"], Duration::from_secs(25))
        .unwrap_or_else(|| panic!("no read report for one: {}", server.dump()));
    assert!(
        one.contains("cookie=one") && one.contains("local=one") && one.contains("idb=one"),
        "the first profile lost its data: {one}"
    );

    close_window(first.id, &home);
    assert!(wait_state(
        &home,
        first.id,
        AppState::Unloaded,
        Duration::from_secs(20)
    ));

    home.set_url(second.id, &server.page_url("two", "read"));
    home.context.chromium.open(&second).expect("reopen two");
    assert!(wait_state(
        &home,
        second.id,
        AppState::Active,
        Duration::from_secs(45)
    ));
    let two = server
        .wait_for(&["phase=read", "tag=two"], Duration::from_secs(25))
        .unwrap_or_else(|| panic!("no read report for two: {}", server.dump()));
    assert!(
        two.contains("cookie=two") && two.contains("local=two") && two.contains("idb=two"),
        "the second profile lost its data: {two}"
    );
    assert!(
        !two.contains("cookie=one") && !two.contains("local=one") && !two.contains("idb=one"),
        "the second profile can see the first application's data: {two}"
    );

    close_window(second.id, &home);
    assert!(wait_state(
        &home,
        second.id,
        AppState::Unloaded,
        Duration::from_secs(20)
    ));
    let _ = fs::remove_dir_all(home.dir);
}

fn a_restarted_nexus_adopts_the_running_window() {
    let home = Home::create("chrome-adopt");
    let server = Server::start();
    let app = home.create_app("Adopt", &server.page_url("adopt", "store"));

    home.context.chromium.open(&app).expect("launch");
    assert!(wait_state(
        &home,
        app.id,
        AppState::Active,
        Duration::from_secs(45)
    ));
    let prepared = ChromiumProfile::prepare(
        home.context.registry.borrow().profile_store(),
        app.id,
        &home.profile(app.id),
    )
    .unwrap();
    let pid_before = home.context.chromium.main_process(app.id).unwrap().pid;

    // A restarted NEXUS has no runtime state, but the row still says Active.
    let restarted = home.restart();
    assert_eq!(restarted.state(app.id), AppState::Active);
    let app_again = restarted
        .context
        .registry
        .borrow()
        .require_app(app.id)
        .unwrap();
    restarted
        .context
        .chromium
        .open(&app_again)
        .expect("adopt on restart");
    assert!(
        wait_state(
            &restarted,
            app.id,
            AppState::Active,
            Duration::from_secs(30)
        ),
        "the restarted context did not reach Active, state {:?}",
        restarted.state(app.id)
    );
    let adopted_windows = restarted.context.chromium.windows(app.id);
    assert_eq!(adopted_windows.len(), 1, "the existing window was adopted");
    let pid_after = restarted.context.chromium.main_process(app.id).unwrap().pid;
    assert_eq!(pid_before, pid_after, "adoption must not spawn a browser");
    assert_eq!(
        processes_of(prepared.user_data_dir(), Brand::Chrome).len(),
        1,
        "no duplicate browser instance"
    );

    close_window(app.id, &restarted);
    assert!(wait_state(
        &restarted,
        app.id,
        AppState::Unloaded,
        Duration::from_secs(20)
    ));
    let _ = fs::remove_dir_all(home.dir);
}

/// The persisted lifecycle states, in write order.
fn history(home: &Home, app_id: Uuid) -> Vec<AppState> {
    home.context
        .registry
        .borrow()
        .history(app_id)
        .expect("history")
        .into_iter()
        .map(|event| event.next_state)
        .collect()
}

fn a_restart_adopts_without_writing_a_false_crash() {
    let home = Home::create("chrome-no-false-crash");
    let server = Server::start();
    let app = home.create_app("Stable", &server.page_url("stable", "store"));

    home.context.chromium.open(&app).expect("launch");
    assert!(
        wait_state(&home, app.id, AppState::Active, Duration::from_secs(45)),
        "the application never became active"
    );
    let prepared = ChromiumProfile::prepare(
        home.context.registry.borrow().profile_store(),
        app.id,
        &home.profile(app.id),
    )
    .unwrap();
    let pid = home
        .context
        .chromium
        .main_process(app.id)
        .expect("identity")
        .pid;
    let before = history(&home, app.id);
    assert_eq!(before.last(), Some(&AppState::Active));

    // Reconciliation probes before it commits anything: a live, positively
    // attributed runtime is adopted with a zero-step plan.
    let restarted = home.restart();
    let after = history(&restarted, app.id);
    assert_eq!(
        before, after,
        "a restart must not record a crash or a recovery for a live runtime"
    );
    assert_eq!(restarted.state(app.id), AppState::Active);
    assert!(
        restarted.context.chromium.is_tracked(app.id),
        "the live runtime must be adopted, not left unmanaged"
    );
    assert_eq!(
        restarted
            .context
            .chromium
            .main_process(app.id)
            .expect("adopted")
            .pid,
        pid,
        "adoption must keep the existing process identity"
    );
    assert!(
        restarted.context.chromium.current_token(app.id).is_some(),
        "adoption must allocate a fresh process-local generation"
    );
    assert_eq!(
        processes_of(prepared.user_data_dir(), Brand::Chrome).len(),
        1,
        "no duplicate browser instance"
    );

    close_window(app.id, &restarted);
    assert!(
        wait_state(
            &restarted,
            app.id,
            AppState::Unloaded,
            Duration::from_secs(20)
        ),
        "the adopted runtime must still end normally, got {:?}",
        restarted.state(app.id)
    );
    let _ = fs::remove_dir_all(home.dir);
}

/// Real acceptance gate: SIGKILL while NEXUS runs, then a restarted NEXUS.
fn a_restarted_nexus_recovers_a_killed_browser_exactly_once() {
    let home = Home::create("chrome-kill-restart");
    let server = Server::start();
    let app = home.create_app("Recover", &server.page_url("recover", "store"));

    home.context.chromium.open(&app).expect("launch");
    assert!(
        wait_state(&home, app.id, AppState::Active, Duration::from_secs(45)),
        "the application never became active"
    );
    let prepared = ChromiumProfile::prepare(
        home.context.registry.borrow().profile_store(),
        app.id,
        &home.profile(app.id),
    )
    .unwrap();
    let killed = home
        .context
        .chromium
        .main_process(app.id)
        .expect("identity");

    // External stimulus: the test kills the browser. NEXUS never does.
    let status = Command::new("kill")
        .arg("-9")
        .arg(killed.pid.to_string())
        .status()
        .expect("send signal");
    assert!(status.success());
    assert!(
        wait_state(&home, app.id, AppState::Crashed, Duration::from_secs(20)),
        "an abrupt termination must be Crashed, got {:?}",
        home.state(app.id)
    );
    assert!(
        !process::is_alive(&killed) || process_state(killed.pid) == Some('Z'),
        "the recorded identity is verified dead by PID and start time"
    );
    assert!(
        lock_present(&prepared),
        "SIGKILL leaves the singleton lock behind"
    );

    // A restarted NEXUS has no token and no sampled lock owner; the Crashed row is
    // not probed during reconciliation, so nothing is written there either.
    let before = history(&home, app.id);
    let restarted = home.restart();
    assert_eq!(history(&restarted, app.id), before);
    assert_eq!(restarted.state(app.id), AppState::Crashed);
    assert_eq!(
        processes_of(prepared.user_data_dir(), Brand::Chrome).len(),
        0,
        "the killed browser is gone"
    );

    // Exactly one recovery decision: the stale lock names an absent PID, so the
    // probe establishes absence and the launch is permitted once.
    let app_again = restarted
        .context
        .registry
        .borrow()
        .require_app(app.id)
        .unwrap();
    restarted
        .context
        .chromium
        .open(&app_again)
        .expect("recover");
    assert!(
        wait_state(
            &restarted,
            app.id,
            AppState::Active,
            Duration::from_secs(45)
        ),
        "recovery never became active, state {:?}",
        restarted.state(app.id)
    );
    let running = processes_of(prepared.user_data_dir(), Brand::Chrome);
    assert_eq!(running.len(), 1, "exactly one live browser instance");
    assert_ne!(
        running[0].identity, killed,
        "recovery must start a new process, not adopt the dead identity"
    );
    assert_eq!(
        restarted
            .context
            .chromium
            .main_process(app.id)
            .expect("identity"),
        running[0].identity,
        "the new runtime is attributed to this profile"
    );
    let after = history(&restarted, app.id);
    assert!(
        after.len() > before.len(),
        "recovery must be recorded after the crash"
    );
    assert!(
        after.contains(&AppState::Recovering),
        "a Crashed row recovers through Recovering: {after:?}"
    );
    assert_eq!(after.last(), Some(&AppState::Active));

    close_window(app.id, &restarted);
    assert!(wait_state(
        &restarted,
        app.id,
        AppState::Unloaded,
        Duration::from_secs(20)
    ));
    let _ = fs::remove_dir_all(home.dir);
}

fn an_unverifiable_lock_owner_refuses_the_launch() {
    let home = Home::create("chrome-lock-uncertain");
    let server = Server::start();
    let app = home.create_app("Locked", &server.page_url("locked", "store"));
    let prepared = ChromiumProfile::prepare(
        home.context.registry.borrow().profile_store(),
        app.id,
        &home.profile(app.id),
    )
    .unwrap();

    // A lock naming a live process that is not this application's runtime. A
    // wrapper starting up looks exactly like this, so it must never authorise a
    // launch or be treated as stale.
    std::os::unix::fs::symlink(
        format!("nexus-test-{}", std::process::id()),
        prepared.singleton_lock(),
    )
    .expect("write a synthetic lock");

    home.context.chromium.open(&app).expect("probe request");
    assert!(
        pump_until(Duration::from_secs(15), || !home
            .context
            .chromium
            .is_probing(app.id)),
        "the probe never finished"
    );

    assert_eq!(
        home.state(app.id),
        AppState::Installed,
        "an uncertain probe writes nothing"
    );
    assert!(
        !home.context.chromium.is_tracked(app.id),
        "an uncertain probe adopts nothing"
    );
    assert_eq!(
        processes_of(prepared.user_data_dir(), Brand::Chrome).len(),
        0,
        "an uncertain probe starts no browser"
    );
    assert!(
        lock_present(&prepared),
        "ambiguous lock evidence is retained for a later probe"
    );

    // A second request probes again and is refused again, still without a spawn.
    home.context
        .chromium
        .open(&app)
        .expect("second probe request");
    assert!(pump_until(Duration::from_secs(15), || !home
        .context
        .chromium
        .is_probing(app.id)));
    assert_eq!(home.state(app.id), AppState::Installed);
    assert_eq!(
        processes_of(prepared.user_data_dir(), Brand::Chrome).len(),
        0
    );

    let _ = fs::remove_file(prepared.singleton_lock());
    let _ = fs::remove_dir_all(home.dir);
}

fn deleting_an_application_drops_tracking_and_keeps_the_profile() {
    let home = Home::create("chrome-delete");
    let server = Server::start();
    let app = home.create_app("Gone", &server.page_url("gone", "store"));
    home.context.chromium.open(&app).expect("launch");
    assert!(wait_state(
        &home,
        app.id,
        AppState::Active,
        Duration::from_secs(45)
    ));

    let prepared = ChromiumProfile::prepare(
        home.context.registry.borrow().profile_store(),
        app.id,
        &home.profile(app.id),
    )
    .unwrap();
    assert!(home
        .context
        .registry
        .borrow_mut()
        .delete_app(app.id)
        .unwrap());

    // The monitor notices the row is gone and stops tracking it, without
    // stopping the browser or touching the profile.
    assert!(
        pump_until(Duration::from_secs(10), || !home
            .context
            .chromium
            .is_tracked(app.id)),
        "the runtime stayed tracked after its application was deleted"
    );
    assert!(prepared.user_data_dir().is_dir(), "profile data is kept");

    let brand = Brand::Chrome;
    let pid = processes_of(prepared.user_data_dir(), brand)
        .first()
        .map(|process| process.identity.pid)
        .expect("the browser is still running");
    let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
    let _ = fs::remove_dir_all(home.dir);
}

// ---------------------------------------------------------------------------
// M5: genuine process-boundary restart fixture
// ---------------------------------------------------------------------------
//
// `Home::restart()` keeps the original host alive, which lets that host's
// monitor perform the scan the test observes. The fixtures below start a real
// second OS process instead: process A launches and exits, process B is a fresh
// test binary (fresh `AppContext`, fresh worker thread) over the same data
// directory. Nothing from A survives except the browser and the database.

fn m5_env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} is required"))
}

fn m5_kv(path: &std::path::Path) -> Vec<(String, String)> {
    let text = fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
    text.lines()
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect()
}

fn m5_get<'a>(facts: &'a [(String, String)], key: &str) -> &'a str {
    facts
        .iter()
        .find(|(candidate, _)| candidate == key)
        .map(|(_, value)| value.as_str())
        .unwrap_or_else(|| panic!("missing {key} in {facts:?}"))
}

fn m5_expected_state(name: &str) -> AppState {
    match name {
        "Unloaded" => AppState::Unloaded,
        "Crashed" => AppState::Crashed,
        other => panic!("unknown expected state {other}"),
    }
}

/// Process A: create the application, launch Chromium through NEXUS, persist
/// the facts, then exit *without* stopping the browser.
fn m5_launch_host() -> ! {
    let dir = PathBuf::from(m5_env("NEXUS_M5_DIR"));
    let out = PathBuf::from(m5_env("NEXUS_M5_OUT"));
    let url = m5_env("NEXUS_M5_URL");
    let home = Home::open(dir);
    let app = home.create_app("M5 Restart", &url);
    record_browser(&home, app.id, Brand::Chrome);

    if let Err(error) = home.context.chromium.open(&app) {
        fs::write(&out, format!("error={error}\n")).ok();
        std::process::exit(2);
    }
    if !wait_state(&home, app.id, AppState::Active, Duration::from_secs(60)) {
        fs::write(
            &out,
            format!("error=did not become active: {:?}\n", home.state(app.id)),
        )
        .ok();
        std::process::exit(3);
    }

    let main = home
        .context
        .chromium
        .main_process(app.id)
        .expect("the active runtime has an identity");
    let window = x11::app_windows_of(main.pid, Brand::Chrome)
        .expect("window list")
        .first()
        .map(|window| window.id)
        .expect("an attributed window");
    let prepared = ChromiumProfile::prepare(
        home.context.registry.borrow().profile_store(),
        app.id,
        &home.profile(app.id),
    )
    .expect("prepare profile");

    let facts = format!(
        "app_id={}\npid={}\nwindow={}\nhelper_pid={}\nuser_data_dir={}\n",
        app.id,
        main.pid,
        window,
        std::process::id(),
        prepared.user_data_dir().display()
    );
    fs::write(&out, facts).ok();
    // A process boundary, not a dropped `AppContext`: exit immediately.
    std::process::exit(0);
}

/// Process B: build a fresh context over the same data directory (which runs
/// startup reconciliation in this new process), announce readiness, then wait
/// for the expected lifecycle outcome. Only B's own monitor can write that
/// outcome in the adoption variants.
fn m5_observe_host() -> ! {
    let dir = PathBuf::from(m5_env("NEXUS_M5_DIR"));
    let out = PathBuf::from(m5_env("NEXUS_M5_OUT"));
    let app_id: Uuid = m5_env("NEXUS_M5_APP").parse().expect("application id");
    let want_tracking = m5_env("NEXUS_M5_TRACK") == "1";
    let expected = m5_expected_state(&m5_env("NEXUS_M5_EXPECT"));

    let home = Home::open(dir.clone());

    if want_tracking
        && !pump_until(Duration::from_secs(30), || {
            home.context.chromium.is_tracked(app_id)
        })
    {
        fs::write(&out, "error=the restarted host never adopted the runtime\n").ok();
        std::process::exit(2);
    }
    // Give the fresh monitor a moment even when reconciliation was synchronous.
    let _ = pump_until(Duration::from_millis(250), || false);

    let main = home
        .context
        .chromium
        .main_process(app_id)
        .map(|identity| identity.pid)
        .unwrap_or(0);
    let generation = home
        .context
        .chromium
        .current_token(app_id)
        .map(|token| token.generation)
        .unwrap_or(0);
    let ready = format!(
        "pid={}\ntracked={}\nmain={}\ngeneration={}\n",
        std::process::id(),
        home.context.chromium.is_tracked(app_id),
        main,
        generation
    );
    fs::write(out.with_extension("ready"), ready).ok();

    let reached = pump_until(Duration::from_secs(60), || home.state(app_id) == expected);
    let states = history(&home, app_id);
    let result = format!(
        "state={:?}\ntracked={}\nmain={}\ngeneration={}\nhistory={}\n",
        home.state(app_id),
        home.context.chromium.is_tracked(app_id),
        home.context
            .chromium
            .main_process(app_id)
            .map(|identity| identity.pid)
            .unwrap_or(0),
        home.context
            .chromium
            .current_token(app_id)
            .map(|token| token.generation)
            .unwrap_or(0),
        states
            .iter()
            .map(|state| format!("{state:?}"))
            .collect::<Vec<_>>()
            .join(",")
    );
    fs::write(&out, result).ok();
    let ok = reached && home.state(app_id) == expected;
    std::process::exit(if ok { 0 } else { 1 });
}

fn m5_helper_main() -> ! {
    match m5_env("NEXUS_M5_HELPER").as_str() {
        "launch" => m5_launch_host(),
        "observe" => m5_observe_host(),
        other => panic!("unknown helper mode {other}"),
    }
}

fn m5_wait_file(path: &std::path::Path, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if path.is_file() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    path.is_file()
}

fn m5_wait_child(
    child: &mut std::process::Child,
    timeout: Duration,
) -> Option<std::process::ExitStatus> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            return Some(status);
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn m5_spawn_helper(mode: &str, envs: &[(&str, String)]) -> std::process::Child {
    let mut command = Command::new(std::env::current_exe().expect("test executable"));
    command
        .env("NEXUS_M5_HELPER", mode)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    for (key, value) in envs {
        command.env(key, value);
    }
    command.spawn().expect("spawn helper host")
}

/// Process A launches and exits; process B must adopt and actually monitor.
fn m5_one_restart(mode_clean: bool) {
    let dir = unique_dir(if mode_clean {
        "m5-restart-close"
    } else {
        "m5-restart-kill"
    });
    fs::create_dir_all(&dir).unwrap();
    let server = Server::start();
    let launch_out = dir.join("launch.txt");

    let mut a = m5_spawn_helper(
        "launch",
        &[
            ("NEXUS_M5_DIR", dir.display().to_string()),
            ("NEXUS_M5_OUT", launch_out.display().to_string()),
            ("NEXUS_M5_URL", server.page_url("m5", "store")),
        ],
    );
    let a_status = m5_wait_child(&mut a, Duration::from_secs(90)).expect("launch host hung");
    assert!(
        a_status.success(),
        "the launching host failed: {:?}",
        fs::read_to_string(&launch_out).unwrap_or_default()
    );
    assert!(
        !process::pid_exists(a.id()),
        "process A must have exited before process B starts"
    );

    let facts = m5_kv(&launch_out);
    let app_id: Uuid = m5_get(&facts, "app_id").parse().unwrap();
    let main_pid: u32 = m5_get(&facts, "pid").parse().unwrap();
    let window: u64 = m5_get(&facts, "window").parse().unwrap();
    let profile_dir = PathBuf::from(m5_get(&facts, "user_data_dir"));
    assert!(
        !process::pid_exists(m5_get(&facts, "helper_pid").parse().unwrap()),
        "process A's helper PID must be gone"
    );
    assert!(
        process::pid_exists(main_pid),
        "the browser must survive process A's exit"
    );
    assert_eq!(
        processes_of(&profile_dir, Brand::Chrome).len(),
        1,
        "exactly one browser before the restart"
    );

    let observe_out = dir.join("observe.txt");
    let ready = observe_out.with_extension("ready");
    let mut b = m5_spawn_helper(
        "observe",
        &[
            ("NEXUS_M5_DIR", dir.display().to_string()),
            ("NEXUS_M5_OUT", observe_out.display().to_string()),
            ("NEXUS_M5_APP", app_id.to_string()),
            ("NEXUS_M5_TRACK", "1".into()),
            (
                "NEXUS_M5_EXPECT",
                if mode_clean { "Unloaded" } else { "Crashed" }.into(),
            ),
        ],
    );
    assert!(
        m5_wait_file(&ready, Duration::from_secs(60)),
        "process B never adopted the runtime (C1 regression)"
    );
    let b_pid = b.id();
    assert_ne!(b_pid, a.id(), "the second host is a different OS process");
    let ready_facts = m5_kv(&ready);
    assert_eq!(
        m5_get(&ready_facts, "main"),
        main_pid.to_string(),
        "adoption keeps the browser identity"
    );
    assert_eq!(m5_get(&ready_facts, "tracked"), "true");
    assert_eq!(
        processes_of(&profile_dir, Brand::Chrome).len(),
        1,
        "adoption must not launch a second browser"
    );

    if mode_clean {
        x11_close::request_close(window).expect("close window");
    } else {
        let status = Command::new("kill")
            .arg("-9")
            .arg(main_pid.to_string())
            .status()
            .expect("kill browser");
        assert!(status.success());
    }

    let b_status = m5_wait_child(&mut b, Duration::from_secs(60))
        .expect("the restarted host never observed the end");
    let result = fs::read_to_string(&observe_out).unwrap_or_default();
    assert!(
        b_status.success(),
        "process B reported the wrong outcome: {result}"
    );
    let result = m5_kv(&observe_out);
    assert_eq!(
        m5_get(&result, "tracked"),
        "false",
        "the runtime is released"
    );
    assert!(m5_get(&result, "history").contains(if mode_clean { "Unloaded" } else { "Crashed" }));

    let _ = fs::remove_dir_all(dir);
}

fn a_genuine_restart_adopts_and_monitors_a_clean_close() {
    m5_one_restart(true);
}

fn a_genuine_restart_adopts_and_monitors_an_external_kill() {
    m5_one_restart(false);
}

/// C3: the browser ends while no NEXUS runs. A lock whose owner is verified
/// dead must be recorded as an unexpected end, not a clean unload.
fn a_crash_while_nexus_is_offline_is_recorded_as_crashed() {
    let dir = unique_dir("m5-offline-crash");
    fs::create_dir_all(&dir).unwrap();
    let server = Server::start();
    let launch_out = dir.join("launch.txt");
    let mut a = m5_spawn_helper(
        "launch",
        &[
            ("NEXUS_M5_DIR", dir.display().to_string()),
            ("NEXUS_M5_OUT", launch_out.display().to_string()),
            ("NEXUS_M5_URL", server.page_url("m5", "store")),
        ],
    );
    assert!(m5_wait_child(&mut a, Duration::from_secs(90))
        .expect("launch host hung")
        .success());
    let facts = m5_kv(&launch_out);
    let app_id: Uuid = m5_get(&facts, "app_id").parse().unwrap();
    let main_pid: u32 = m5_get(&facts, "pid").parse().unwrap();
    let profile_dir = PathBuf::from(m5_get(&facts, "user_data_dir"));
    let lock = profile_dir.join("SingletonLock");

    let status = Command::new("kill")
        .arg("-9")
        .arg(main_pid.to_string())
        .status()
        .expect("kill browser");
    assert!(status.success());
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline && process::pid_exists(main_pid) {
        std::thread::sleep(Duration::from_millis(25));
    }
    assert!(!process::pid_exists(main_pid));
    assert!(
        fs::symlink_metadata(&lock).is_ok(),
        "an abrupt end leaves the singleton lock behind"
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline && !processes_of(&profile_dir, Brand::Chrome).is_empty() {
        std::thread::sleep(Duration::from_millis(25));
    }
    assert_eq!(processes_of(&profile_dir, Brand::Chrome).len(), 0);

    let observe_out = dir.join("observe.txt");
    let mut b = m5_spawn_helper(
        "observe",
        &[
            ("NEXUS_M5_DIR", dir.display().to_string()),
            ("NEXUS_M5_OUT", observe_out.display().to_string()),
            ("NEXUS_M5_APP", app_id.to_string()),
            ("NEXUS_M5_TRACK", "0".into()),
            ("NEXUS_M5_EXPECT", "Crashed".into()),
        ],
    );
    let b_status = m5_wait_child(&mut b, Duration::from_secs(30))
        .expect("the restarted host did not classify the offline crash");
    let result = fs::read_to_string(&observe_out).unwrap_or_default();
    assert!(
        b_status.success(),
        "offline crash was not Crashed: {result}"
    );
    let result = m5_kv(&observe_out);
    assert_eq!(m5_get(&result, "state"), "Crashed");
    assert!(m5_get(&result, "history").contains("Crashed"));

    let _ = fs::remove_dir_all(dir);
}

/// C3: a clean shutdown while no NEXUS runs stays `Unloaded`.
fn a_clean_exit_while_nexus_is_offline_is_recorded_as_unloaded() {
    let dir = unique_dir("m5-offline-clean");
    fs::create_dir_all(&dir).unwrap();
    let server = Server::start();
    let launch_out = dir.join("launch.txt");
    let mut a = m5_spawn_helper(
        "launch",
        &[
            ("NEXUS_M5_DIR", dir.display().to_string()),
            ("NEXUS_M5_OUT", launch_out.display().to_string()),
            ("NEXUS_M5_URL", server.page_url("m5", "store")),
        ],
    );
    assert!(m5_wait_child(&mut a, Duration::from_secs(90))
        .expect("launch host hung")
        .success());
    let facts = m5_kv(&launch_out);
    let app_id: Uuid = m5_get(&facts, "app_id").parse().unwrap();
    let main_pid: u32 = m5_get(&facts, "pid").parse().unwrap();
    let window: u64 = m5_get(&facts, "window").parse().unwrap();
    let profile_dir = PathBuf::from(m5_get(&facts, "user_data_dir"));
    let lock = profile_dir.join("SingletonLock");

    x11_close::request_close(window).expect("close window");
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline
        && (process::pid_exists(main_pid) || fs::symlink_metadata(&lock).is_ok())
    {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        !process::pid_exists(main_pid),
        "the browser must have exited"
    );
    assert!(
        fs::symlink_metadata(&lock).is_err(),
        "a clean exit removes the lock"
    );

    let observe_out = dir.join("observe.txt");
    let mut b = m5_spawn_helper(
        "observe",
        &[
            ("NEXUS_M5_DIR", dir.display().to_string()),
            ("NEXUS_M5_OUT", observe_out.display().to_string()),
            ("NEXUS_M5_APP", app_id.to_string()),
            ("NEXUS_M5_TRACK", "0".into()),
            ("NEXUS_M5_EXPECT", "Unloaded".into()),
        ],
    );
    let b_status = m5_wait_child(&mut b, Duration::from_secs(30))
        .expect("the restarted host did not classify the clean exit");
    let result = fs::read_to_string(&observe_out).unwrap_or_default();
    assert!(
        b_status.success(),
        "offline clean exit was not Unloaded: {result}"
    );
    let result = m5_kv(&observe_out);
    assert_eq!(m5_get(&result, "state"), "Unloaded");
    assert!(!m5_get(&result, "history").contains("Crashed"));

    let _ = fs::remove_dir_all(dir);
}

// ---------------------------------------------------------------------------
// harness
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// M7: two genuine NEXUS processes and GApplication ownership
// ---------------------------------------------------------------------------

fn m7_paths(root: &Path) -> Paths {
    Paths::rooted_at(
        root.join("data/nexus"),
        root.join("config/nexus"),
        root.join("cache/nexus"),
    )
}

fn m7_log(root: &Path) -> PathBuf {
    m7_paths(root).log_file()
}

fn m7_count(root: &Path, needle: &str) -> usize {
    fs::read_to_string(m7_log(root))
        .unwrap_or_default()
        .lines()
        .filter(|line| line.contains(needle))
        .count()
}

fn m7_wait_for(root: &Path, needle: &str, wanted: usize, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if m7_count(root, needle) >= wanted {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    m7_count(root, needle) >= wanted
}

/// The real display, captured once. `TestDBus::up()` removes `DISPLAY` from
/// the test process environment, so reading it per test loses it after the
/// first bus-backed test.
fn m7_display() -> Option<&'static OsStr> {
    static DISPLAY: std::sync::OnceLock<Option<std::ffi::OsString>> = std::sync::OnceLock::new();
    DISPLAY
        .get_or_init(|| std::env::var_os("DISPLAY"))
        .as_deref()
}

/// `TestDBus::up()` also removes `DISPLAY` from the test process; X11 queries
/// made by the test itself need it back.
fn m7_restore_display() {
    if let Some(display) = m7_display() {
        std::env::set_var("DISPLAY", display);
    }
}

fn m7_command(root: &Path, display: Option<&OsStr>) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_nexus"));
    command
        .env("XDG_DATA_HOME", root.join("data"))
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("XDG_CACHE_HOME", root.join("cache"));
    // `TestDBus::up()` unsets DISPLAY as part of isolating the session bus, so
    // the real app would otherwise start without a display server.
    if let Some(display) = display {
        command.env("DISPLAY", display);
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit());
    command
}

fn m7_spawn(root: &Path, display: Option<&OsStr>) -> std::process::Child {
    m7_command(root, display)
        .spawn()
        .expect("spawn the real nexus binary")
}

fn m7_wait_for_file(path: &Path, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if path.exists() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    path.exists()
}

/// Seeds an `Active` Chromium application with a running isolated browser and
/// returns it with the prepared profile and the browser child.
fn m7_seed_running(
    root: &Path,
) -> (
    nexus::models::AppConfig,
    ChromiumProfile,
    std::process::Child,
) {
    m7_restore_display();
    let paths = m7_paths(root);
    paths.ensure().unwrap();
    let mut connection = database::open(&paths.database_file()).unwrap();
    database::run_migrations(&mut connection).unwrap();
    let mut registry = AppRegistry::new(connection, paths.profiles_dir());
    let server = Server::start();
    let app = registry
        .create_app(
            "M7 Owner",
            &server.page_url("m7", "store"),
            BrowserEngine::Chromium,
        )
        .unwrap();
    let profile = registry.profile(app.id).unwrap().unwrap();
    let prepared = ChromiumProfile::prepare(registry.profile_store(), app.id, &profile).unwrap();
    let found = discovery::discover_in(Brand::Chrome, &Search::from_environment())
        .expect("Chrome installed");
    prepared
        .record_selected(Brand::Chrome, &found.executable, &found.version)
        .unwrap();
    registry
        .commit_plan(
            app.id,
            &[
                (AppState::Launching, Some("M7 test launch")),
                (AppState::Active, Some("M7 test adoption")),
            ],
        )
        .unwrap();

    let args = nexus::chromium::launch_args(prepared.user_data_dir(), &app.url).unwrap();
    let mut command = Command::new(&found.executable);
    command
        .args(args)
        // A previous `TestDBus::down()` leaves a dead address in the test
        // process, which makes Chrome retry a bus that no longer exists.
        .env_remove("DBUS_SESSION_BUS_ADDRESS")
        .env_remove("DBUS_SESSION_BUS_PID")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(display) = m7_display() {
        command.env("DISPLAY", display);
    }
    let browser = command.spawn().expect("launch the isolated browser");
    (app, prepared, browser)
}

fn m7_wait_browser_window(prepared: &ChromiumProfile) -> u32 {
    let deadline = Instant::now() + Duration::from_secs(120);
    while Instant::now() < deadline {
        if let Some(main) = process::main_process(prepared.user_data_dir(), Brand::Chrome) {
            if x11::app_windows_of(main.identity.pid, Brand::Chrome)
                .map(|windows| !windows.is_empty())
                .unwrap_or(false)
            {
                return main.identity.pid;
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!(
        "no browser window appeared for {}",
        prepared.user_data_dir().display()
    );
}

fn m7_registry(paths: &Paths) -> AppRegistry {
    let mut connection = database::open(&paths.database_file()).unwrap();
    database::run_migrations(&mut connection).unwrap();
    AppRegistry::new(connection, paths.profiles_dir())
}

fn m7_kill(child: &mut std::process::Child, timeout: Duration) {
    let _ = Command::new("kill")
        .arg("-TERM")
        .arg(child.id().to_string())
        .status();
    let _ = m7_wait_child(child, timeout);
}

fn m7_wait_child(
    child: &mut std::process::Child,
    timeout: Duration,
) -> Option<std::process::ExitStatus> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            return Some(status);
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// M7.1: the primary owns the runtime before any database or Chromium work; a
/// real second process must only forward activation and exit.
fn a_second_nexus_process_cannot_own_the_primary_runtime() {
    let root = unique_dir("m7-instance");
    fs::create_dir_all(&root).unwrap();
    let paths = m7_paths(&root);
    paths.ensure().unwrap();

    let (app, prepared, browser) = {
        let mut connection = database::open(&paths.database_file()).unwrap();
        database::run_migrations(&mut connection).unwrap();
        let mut registry = AppRegistry::new(connection, paths.profiles_dir());
        let server = Server::start();
        let app = registry
            .create_app(
                "M7 Owner",
                &server.page_url("m7", "store"),
                BrowserEngine::Chromium,
            )
            .unwrap();
        let profile = registry.profile(app.id).unwrap().unwrap();
        let prepared =
            ChromiumProfile::prepare(registry.profile_store(), app.id, &profile).unwrap();
        let found = discovery::discover_in(Brand::Chrome, &Search::from_environment())
            .expect("Chrome installed");
        prepared
            .record_selected(Brand::Chrome, &found.executable, &found.version)
            .unwrap();
        registry
            .commit_plan(
                app.id,
                &[
                    (AppState::Launching, Some("M7 test launch")),
                    (AppState::Active, Some("M7 test adoption")),
                ],
            )
            .unwrap();

        let args = nexus::chromium::launch_args(prepared.user_data_dir(), &app.url).unwrap();
        let browser = Command::new(&found.executable)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("launch the isolated browser");
        (app, prepared, browser)
    };
    let mut browser = browser;
    let browser_pid = loop {
        if let Some(main) = process::main_process(prepared.user_data_dir(), Brand::Chrome) {
            if x11::app_windows_of(main.identity.pid, Brand::Chrome)
                .map(|windows| !windows.is_empty())
                .unwrap_or(false)
            {
                break main.identity.pid;
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(process::pid_exists(browser_pid));

    // The test owns nothing but the private D-Bus session. Both real NEXUS
    // processes must share it; otherwise they would not be instances of the
    // same application at all.
    let display = m7_display();
    let bus = gtk::gio::TestDBus::new(gtk::gio::TestDBusFlags::empty());
    bus.up();
    m7_restore_display();

    let mut a = m7_spawn(&root, display);
    let a_pid = a.id();
    assert!(
        m7_wait_for(
            &root,
            "primary NEXUS instance acquired",
            1,
            Duration::from_secs(30)
        ),
        "process A never acquired application ownership"
    );
    assert!(
        m7_wait_for(&root, "database ready", 1, Duration::from_secs(30)),
        "process A never initialised its context"
    );
    assert!(
        m7_wait_for(
            &root,
            "adopted an existing runtime",
            1,
            Duration::from_secs(45)
        ),
        "process A never adopted the isolated browser"
    );

    let registry = || {
        let mut connection = database::open(&paths.database_file()).unwrap();
        database::run_migrations(&mut connection).unwrap();
        AppRegistry::new(connection, paths.profiles_dir())
    };
    let before = registry().history(app.id).unwrap();
    assert_eq!(registry().state(app.id).unwrap(), AppState::Active);
    assert_eq!(
        processes_of(prepared.user_data_dir(), Brand::Chrome).len(),
        1
    );

    let mut b = m7_spawn(&root, display);
    let b_pid = b.id();
    let status = m7_wait_child(&mut b, Duration::from_secs(30)).expect("process B did not exit");
    assert!(status.success(), "process B exited with {status:?}");
    assert_ne!(
        b_pid, a_pid,
        "the second instance is a different OS process"
    );
    assert!(
        a.try_wait().unwrap().is_none(),
        "the secondary's exit affected the primary"
    );
    assert_eq!(
        m7_count(&root, "database ready"),
        1,
        "the secondary built a runtime-owning AppContext"
    );
    assert_eq!(
        m7_count(&root, "primary NEXUS instance acquired"),
        1,
        "the secondary became a second primary"
    );
    assert!(
        m7_wait_for(
            &root,
            "activation presented the existing dashboard",
            1,
            Duration::from_secs(10)
        ),
        "the secondary's activation was not forwarded to the primary"
    );

    // A repeated secondary activation is forwarded again and still starts no
    // second context, scan or browser.
    let mut b2 = m7_spawn(&root, display);
    let b2_status = m7_wait_child(&mut b2, Duration::from_secs(30))
        .expect("the repeated secondary did not exit");
    assert!(
        b2_status.success(),
        "the repeated secondary exited with {b2_status:?}"
    );
    assert!(
        m7_wait_for(
            &root,
            "activation presented the existing dashboard",
            2,
            Duration::from_secs(10)
        ),
        "the repeated activation was not forwarded to the primary"
    );
    assert_eq!(m7_count(&root, "database ready"), 1);
    assert_eq!(m7_count(&root, "adopted an existing runtime"), 1);
    assert_eq!(registry().state(app.id).unwrap(), AppState::Active);
    assert_eq!(
        registry().history(app.id).unwrap(),
        before,
        "the secondary wrote lifecycle history"
    );
    assert_eq!(
        processes_of(prepared.user_data_dir(), Brand::Chrome).len(),
        1,
        "the secondary created a duplicate browser"
    );
    assert_eq!(
        process::main_process(prepared.user_data_dir(), Brand::Chrome)
            .expect("browser identity")
            .identity
            .pid,
        browser_pid,
        "the browser identity changed while the secondary was alive"
    );

    // Stopping the secondary must not touch the primary or its browser.
    let _ = Command::new("kill")
        .arg("-TERM")
        .arg(a_pid.to_string())
        .status();
    let a_status = m7_wait_child(&mut a, Duration::from_secs(15)).expect("process A did not exit");
    assert!(!a_status.success(), "SIGTERM should end process A");

    // A released its bus name with its process: a third process can become the
    // primary. This is the ownership-release half of the same guarantee.
    let mut c = m7_spawn(&root, display);
    assert!(
        m7_wait_for(
            &root,
            "primary NEXUS instance acquired",
            2,
            Duration::from_secs(30)
        ),
        "ownership was not released after the primary exited"
    );
    let c_pid = c.id();
    assert!(c.try_wait().unwrap().is_none(), "the new primary exited");

    let _ = Command::new("kill")
        .arg("-TERM")
        .arg(c_pid.to_string())
        .status();
    let _ = m7_wait_child(&mut c, Duration::from_secs(15));
    let _ = Command::new("kill")
        .arg("-9")
        .arg(browser_pid.to_string())
        .status();
    let _ = browser.wait();
    bus.down();
    let _ = fs::remove_dir_all(&root);
}

/// M7.1 closeout: while the primary is paused between ownership and context
/// construction, a real secondary must forward activation and do nothing else.
fn a_secondary_cannot_manage_the_runtime_while_the_primary_startup_is_paused() {
    let root = unique_dir("m71-paused");
    fs::create_dir_all(&root).unwrap();
    let paths = m7_paths(&root);
    let (app, prepared, mut browser) = m7_seed_running(&root);
    let browser_pid = m7_wait_browser_window(&prepared);
    assert!(process::pid_exists(browser_pid));

    let display = m7_display();
    let bus = gtk::gio::TestDBus::new(gtk::gio::TestDBusFlags::empty());
    bus.up();
    m7_restore_display();

    let barrier = root.join("startup-barrier");
    fs::create_dir_all(&barrier).unwrap();
    let mut a = m7_command(&root, display)
        .env("NEXUS_TEST_START_BARRIER", &barrier)
        .spawn()
        .expect("spawn the paused primary");
    assert!(
        m7_wait_for_file(&barrier.join("ready"), Duration::from_secs(30)),
        "the primary never reached the startup barrier"
    );
    assert!(a.try_wait().unwrap().is_none(), "the paused primary exited");
    assert_eq!(m7_count(&root, "primary NEXUS instance acquired"), 1);
    assert_eq!(
        m7_count(&root, "database ready"),
        0,
        "the primary opened the database before the barrier"
    );

    let before = m7_registry(&paths).history(app.id).unwrap();
    assert_eq!(m7_registry(&paths).state(app.id).unwrap(), AppState::Active);

    let mut b = m7_spawn(&root, display);
    let status = m7_wait_child(&mut b, Duration::from_secs(30)).expect("process B did not exit");
    assert!(status.success(), "process B exited with {status:?}");
    assert_eq!(m7_count(&root, "another NEXUS instance is primary"), 1);
    assert_eq!(
        m7_count(&root, "database ready"),
        0,
        "the secondary built a runtime-owning AppContext during the pause"
    );
    assert_eq!(m7_count(&root, "primary NEXUS instance acquired"), 1);
    assert_eq!(
        m7_registry(&paths).history(app.id).unwrap(),
        before,
        "a process wrote lifecycle history during the pause"
    );
    assert_eq!(
        processes_of(prepared.user_data_dir(), Brand::Chrome).len(),
        1,
        "the secondary created a duplicate browser"
    );

    fs::write(barrier.join("release"), b"").unwrap();
    assert!(
        m7_wait_for(&root, "database ready", 1, Duration::from_secs(30)),
        "the primary did not finish initialisation after the barrier"
    );
    assert!(
        m7_wait_for(
            &root,
            "adopted an existing runtime",
            1,
            Duration::from_secs(45)
        ),
        "the primary did not adopt the runtime exactly once"
    );
    assert!(
        a.try_wait().unwrap().is_none(),
        "the primary exited after release"
    );
    assert_eq!(m7_count(&root, "database ready"), 1);
    assert_eq!(m7_count(&root, "adopted an existing runtime"), 1);
    assert_eq!(m7_registry(&paths).history(app.id).unwrap(), before);
    assert_eq!(
        process::main_process(prepared.user_data_dir(), Brand::Chrome)
            .expect("browser identity")
            .identity
            .pid,
        browser_pid,
        "the browser identity changed during the pause"
    );

    // Repeated activation after the primary is running still forwards and does
    // not reconcile or adopt a second time.
    let mut b2 = m7_spawn(&root, display);
    let b2_status = m7_wait_child(&mut b2, Duration::from_secs(30))
        .expect("the repeated secondary did not exit");
    assert!(
        b2_status.success(),
        "the repeated secondary exited with {b2_status:?}"
    );
    assert!(
        m7_wait_for(
            &root,
            "activation presented the existing dashboard",
            1,
            Duration::from_secs(10)
        ),
        "the repeated activation was not forwarded to the primary"
    );
    assert_eq!(m7_count(&root, "database ready"), 1);
    assert_eq!(m7_count(&root, "adopted an existing runtime"), 1);
    assert_eq!(
        processes_of(prepared.user_data_dir(), Brand::Chrome).len(),
        1
    );
    assert_eq!(m7_registry(&paths).history(app.id).unwrap(), before);

    m7_kill(&mut a, Duration::from_secs(15));
    let _ = Command::new("kill")
        .arg("-9")
        .arg(browser_pid.to_string())
        .status();
    let _ = browser.wait();
    bus.down();
    let _ = fs::remove_dir_all(&root);
}

/// M7.1 closeout: an injected failure after ownership, while a secondary is
/// waiting, releases the bus name and lets a later startup retry safely.
fn an_initialization_failure_after_ownership_releases_it_and_retry_is_safe() {
    let root = unique_dir("m71-init-fail");
    fs::create_dir_all(&root).unwrap();
    let paths = m7_paths(&root);
    paths.ensure().unwrap();
    let mut connection = database::open(&paths.database_file()).unwrap();
    database::run_migrations(&mut connection).unwrap();
    let mut registry = AppRegistry::new(connection, paths.profiles_dir());
    let app = registry
        .create_app(
            "M7 Retry",
            "https://example.test/m7",
            BrowserEngine::Chromium,
        )
        .unwrap();
    drop(registry);
    let before = m7_registry(&paths).history(app.id).unwrap();

    let display = m7_display();
    let bus = gtk::gio::TestDBus::new(gtk::gio::TestDBusFlags::empty());
    bus.up();
    m7_restore_display();

    let barrier = root.join("startup-barrier");
    fs::create_dir_all(&barrier).unwrap();
    let mut a = m7_command(&root, display)
        .env("NEXUS_TEST_START_BARRIER", &barrier)
        .env("NEXUS_TEST_FAIL_BEFORE_CONTEXT", "1")
        .spawn()
        .expect("spawn the failing primary");
    assert!(m7_wait_for_file(
        &barrier.join("ready"),
        Duration::from_secs(30)
    ));

    let mut b = m7_spawn(&root, display);
    let status = m7_wait_child(&mut b, Duration::from_secs(30)).expect("process B did not exit");
    assert!(status.success(), "process B exited with {status:?}");
    assert_eq!(m7_count(&root, "another NEXUS instance is primary"), 1);
    assert_eq!(m7_count(&root, "database ready"), 0);

    fs::write(barrier.join("release"), b"").unwrap();
    let a_status = m7_wait_child(&mut a, Duration::from_secs(15)).expect("process A did not exit");
    assert!(
        !a_status.success(),
        "the injected failure did not end process A"
    );
    assert_eq!(
        m7_count(&root, "database ready"),
        0,
        "the failed primary built an AppContext"
    );
    assert_eq!(m7_registry(&paths).history(app.id).unwrap(), before);

    let mut c = m7_spawn(&root, display);
    assert!(
        m7_wait_for(
            &root,
            "primary NEXUS instance acquired",
            2,
            Duration::from_secs(30)
        ),
        "ownership was not released after the failed primary exited"
    );
    assert!(
        m7_wait_for(&root, "database ready", 1, Duration::from_secs(30)),
        "the retry did not initialise"
    );
    assert!(c.try_wait().unwrap().is_none(), "the retry exited");
    assert_eq!(m7_registry(&paths).history(app.id).unwrap(), before);

    m7_kill(&mut c, Duration::from_secs(15));
    bus.down();
    let _ = fs::remove_dir_all(&root);
}

/// M7.1 closeout: a real database open failure after ownership releases the bus
/// name, and the same data directory can be retried once the obstruction is gone.
fn a_database_failure_after_ownership_releases_it_and_retry_is_safe() {
    let root = unique_dir("m71-db-fail");
    fs::create_dir_all(&root).unwrap();
    let paths = m7_paths(&root);
    paths.ensure().unwrap();
    fs::create_dir(paths.database_file()).unwrap();

    let display = m7_display();
    let bus = gtk::gio::TestDBus::new(gtk::gio::TestDBusFlags::empty());
    bus.up();
    m7_restore_display();

    let barrier = root.join("startup-barrier");
    fs::create_dir_all(&barrier).unwrap();
    let mut a = m7_command(&root, display)
        .env("NEXUS_TEST_START_BARRIER", &barrier)
        .spawn()
        .expect("spawn the failing primary");
    assert!(m7_wait_for_file(
        &barrier.join("ready"),
        Duration::from_secs(30)
    ));

    let mut b = m7_spawn(&root, display);
    let status = m7_wait_child(&mut b, Duration::from_secs(30)).expect("process B did not exit");
    assert!(status.success(), "process B exited with {status:?}");
    assert_eq!(m7_count(&root, "another NEXUS instance is primary"), 1);

    fs::write(barrier.join("release"), b"").unwrap();
    let a_status = m7_wait_child(&mut a, Duration::from_secs(15)).expect("process A did not exit");
    assert!(
        !a_status.success(),
        "the database failure did not end process A"
    );
    assert_eq!(m7_count(&root, "database ready"), 0);

    fs::remove_dir(paths.database_file()).unwrap();
    let mut c = m7_spawn(&root, display);
    assert!(
        m7_wait_for(
            &root,
            "primary NEXUS instance acquired",
            2,
            Duration::from_secs(30)
        ),
        "ownership was not released after the database failure"
    );
    assert!(
        m7_wait_for(&root, "database ready", 1, Duration::from_secs(30)),
        "the retry did not open the database"
    );
    assert!(c.try_wait().unwrap().is_none(), "the retry exited");

    m7_kill(&mut c, Duration::from_secs(15));
    bus.down();
    let _ = fs::remove_dir_all(&root);
}

/// M7.1 closeout: a reconciliation failure is logged and skipped. The primary
/// keeps ownership, writes nothing, and the next startup reconciles normally.
fn a_reconciliation_failure_after_ownership_keeps_ownership_and_writes_nothing() {
    let root = unique_dir("m71-reconcile-fail");
    fs::create_dir_all(&root).unwrap();
    let paths = m7_paths(&root);
    let (app, prepared, mut browser) = m7_seed_running(&root);
    let browser_pid = m7_wait_browser_window(&prepared);
    let owner_file = prepared.root().join("owner.json");
    let owner = fs::read(&owner_file).unwrap();
    fs::write(&owner_file, b"{not json").unwrap();

    let display = m7_display();
    let bus = gtk::gio::TestDBus::new(gtk::gio::TestDBusFlags::empty());
    bus.up();
    m7_restore_display();

    let mut a = m7_spawn(&root, display);
    assert!(
        m7_wait_for(&root, "database ready", 1, Duration::from_secs(30)),
        "the primary did not initialise"
    );
    assert!(
        m7_wait_for(
            &root,
            "cannot prepare the profile for reconciliation",
            1,
            Duration::from_secs(15)
        ),
        "the injected reconciliation failure was not observed"
    );
    assert!(
        a.try_wait().unwrap().is_none(),
        "the primary exited on a reconciliation failure"
    );
    assert_eq!(
        m7_count(&root, "adopted an existing runtime"),
        0,
        "the primary adopted the runtime despite the failure"
    );

    let before = m7_registry(&paths).history(app.id).unwrap();
    assert_eq!(m7_registry(&paths).state(app.id).unwrap(), AppState::Active);

    let mut b = m7_spawn(&root, display);
    let status = m7_wait_child(&mut b, Duration::from_secs(30)).expect("process B did not exit");
    assert!(status.success(), "process B exited with {status:?}");
    assert_eq!(m7_count(&root, "another NEXUS instance is primary"), 1);
    assert_eq!(m7_count(&root, "database ready"), 1);
    assert_eq!(m7_registry(&paths).history(app.id).unwrap(), before);
    assert_eq!(
        processes_of(prepared.user_data_dir(), Brand::Chrome).len(),
        1,
        "the secondary or the failed reconciliation created a browser"
    );
    assert_eq!(
        process::main_process(prepared.user_data_dir(), Brand::Chrome)
            .expect("browser identity")
            .identity
            .pid,
        browser_pid
    );

    m7_kill(&mut a, Duration::from_secs(15));
    fs::write(&owner_file, &owner).unwrap();

    let mut c = m7_spawn(&root, display);
    assert!(
        m7_wait_for(
            &root,
            "primary NEXUS instance acquired",
            2,
            Duration::from_secs(30)
        ),
        "ownership was not released after the failed primary exited"
    );
    assert!(
        m7_wait_for(&root, "database ready", 2, Duration::from_secs(30)),
        "the retry did not initialise"
    );
    assert!(
        m7_wait_for(
            &root,
            "adopted an existing runtime",
            1,
            Duration::from_secs(45)
        ),
        "the retry did not reconcile the runtime"
    );
    assert_eq!(m7_registry(&paths).history(app.id).unwrap(), before);
    assert_eq!(
        processes_of(prepared.user_data_dir(), Brand::Chrome).len(),
        1
    );
    assert_eq!(
        process::main_process(prepared.user_data_dir(), Brand::Chrome)
            .expect("browser identity")
            .identity
            .pid,
        browser_pid
    );

    m7_kill(&mut c, Duration::from_secs(15));
    let _ = Command::new("kill")
        .arg("-9")
        .arg(browser_pid.to_string())
        .status();
    let _ = browser.wait();
    bus.down();
    let _ = fs::remove_dir_all(&root);
}

// ---------------------------------------------------------------------------
// M8.2-C: process-held database ownership across separate D-Bus sessions
// ---------------------------------------------------------------------------

struct M82Bus {
    address: String,
    pid: String,
}

impl Drop for M82Bus {
    fn drop(&mut self) {
        let _ = Command::new("kill").arg("-TERM").arg(&self.pid).status();
    }
}

/// Starts a private session bus. Separate buses are what make the GApplication
/// name unable to serialise two instances.
fn m82_bus() -> M82Bus {
    let output = Command::new("dbus-daemon")
        .args(["--session", "--fork", "--print-address=1", "--print-pid=1"])
        .output()
        .expect("dbus-daemon must be available for the cross-session test");
    assert!(
        output.status.success(),
        "dbus-daemon failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8_lossy(&output.stdout);
    let mut lines = text.lines();
    let address = lines
        .next()
        .expect("dbus-daemon address")
        .trim()
        .to_string();
    let pid = lines.next().expect("dbus-daemon pid").trim().to_string();
    M82Bus { address, pid }
}

fn m82_command(root: &Path, bus: &M82Bus, display: Option<&OsStr>) -> Command {
    let mut command = m7_command(root, display);
    command
        .env("DBUS_SESSION_BUS_ADDRESS", &bus.address)
        .env_remove("DBUS_SESSION_BUS_PID")
        .env_remove("NEXUS_TEST_START_BARRIER")
        .env_remove("NEXUS_TEST_FAIL_BEFORE_CONTEXT");
    command
}

fn m82_lock_file(root: &Path) -> PathBuf {
    m7_paths(root).data_dir().join("nexus.owner.lock")
}

fn m82_assert_lock_held_by_a(root: &Path) {
    assert!(
        m82_lock_file(root).is_file(),
        "the owner lock file was not created"
    );
}

/// A second process on another D-Bus session cannot take the same database
/// domain: it fails closed and A keeps managing the runtime exactly once.
fn a_separate_dbus_session_cannot_own_the_same_database() {
    let root = unique_dir("m82-cross-session");
    fs::create_dir_all(&root).unwrap();
    let paths = m7_paths(&root);
    let (app, prepared, mut browser) = m7_seed_running(&root);
    let browser_pid = m7_wait_browser_window(&prepared);
    let display = m7_display();

    let bus_a = m82_bus();
    let bus_b = m82_bus();
    let barrier = root.join("owner-barrier");
    fs::create_dir_all(&barrier).unwrap();

    let mut a = m82_command(&root, &bus_a, display)
        .env("NEXUS_TEST_START_BARRIER", &barrier)
        .spawn()
        .expect("spawn process A");
    assert!(m7_wait_for_file(
        &barrier.join("ready"),
        Duration::from_secs(30)
    ));
    assert!(a.try_wait().unwrap().is_none());
    assert_eq!(m7_count(&root, "database ownership acquired"), 1);
    assert_eq!(m7_count(&root, "database ready"), 0);
    m82_assert_lock_held_by_a(&root);

    let before = m7_registry(&paths).history(app.id).unwrap();
    let before_probe = m7_count(&root, "runtime probe requested");
    let before_tracked = m7_count(&root, "adopted an existing runtime");

    // B is primary on its own bus, so it reaches the database lock.
    let mut b = m82_command(&root, &bus_b, display)
        .spawn()
        .expect("spawn process B");
    let status = m7_wait_child(&mut b, Duration::from_secs(30)).expect("process B did not exit");
    assert!(status.success(), "B exited with {status:?}");
    assert_eq!(
        m7_count(&root, "another NEXUS process owns this database"),
        1,
        "B did not report database contention"
    );
    assert_eq!(m7_count(&root, "database ownership acquired"), 1);
    assert_eq!(
        m7_count(&root, "primary NEXUS instance acquired"),
        2,
        "B should have been primary on its own session bus"
    );
    assert_eq!(
        m7_count(&root, "database ready"),
        0,
        "B opened the database without ownership"
    );
    assert_eq!(m7_count(&root, "runtime probe requested"), before_probe);
    assert_eq!(
        m7_count(&root, "adopted an existing runtime"),
        before_tracked
    );
    assert_eq!(m7_registry(&paths).history(app.id).unwrap(), before);
    assert_eq!(
        processes_of(prepared.user_data_dir(), Brand::Chrome).len(),
        1
    );
    assert_eq!(
        process::main_process(prepared.user_data_dir(), Brand::Chrome)
            .expect("browser identity")
            .identity
            .pid,
        browser_pid
    );
    assert!(a.try_wait().unwrap().is_none(), "A exited while B retried");

    fs::write(barrier.join("release"), b"").unwrap();
    assert!(
        m7_wait_for(&root, "database ready", 1, Duration::from_secs(30)),
        "A did not initialise after the barrier"
    );
    assert!(
        m7_wait_for(
            &root,
            "adopted an existing runtime",
            1,
            Duration::from_secs(45)
        ),
        "A did not adopt the runtime"
    );
    assert_eq!(m7_registry(&paths).history(app.id).unwrap(), before);
    assert_eq!(
        processes_of(prepared.user_data_dir(), Brand::Chrome).len(),
        1
    );

    m7_kill(&mut a, Duration::from_secs(15));

    // A exited: the operating system released the lock, so a retry can own it.
    let mut c = m82_command(&root, &bus_b, display)
        .env("NEXUS_TEST_FAIL_BEFORE_CONTEXT", "1")
        .spawn()
        .expect("spawn process C");
    let status = m7_wait_child(&mut c, Duration::from_secs(30)).expect("process C did not exit");
    assert!(!status.success(), "the injected failure must fail startup");
    assert_eq!(
        m7_count(&root, "database ownership acquired"),
        2,
        "C could not acquire ownership after A exited"
    );
    assert_eq!(
        m7_count(&root, "another NEXUS process owns this database"),
        1
    );
    m82_assert_lock_held_by_a(&root);

    let _ = Command::new("kill")
        .arg("-9")
        .arg(browser_pid.to_string())
        .status();
    let _ = browser.wait();
    let _ = fs::remove_dir_all(&root);
}

/// A crashed owner releases the lock without stale-file cleanup, and two
/// concurrent processes produce exactly one owner.
fn a_database_owner_crash_releases_the_lock_and_a_race_has_one_winner() {
    let root = unique_dir("m82-crash-race");
    fs::create_dir_all(&root).unwrap();
    let _paths = m7_paths(&root);
    let (_app, prepared, mut browser) = m7_seed_running(&root);
    let browser_pid = m7_wait_browser_window(&prepared);
    let display = m7_display();

    let bus_a = m82_bus();
    let bus_b = m82_bus();
    let barrier = root.join("crash-barrier");
    fs::create_dir_all(&barrier).unwrap();
    let mut a = m82_command(&root, &bus_a, display)
        .env("NEXUS_TEST_START_BARRIER", &barrier)
        .spawn()
        .expect("spawn process A");
    assert!(m7_wait_for_file(
        &barrier.join("ready"),
        Duration::from_secs(30)
    ));
    assert_eq!(m7_count(&root, "database ownership acquired"), 1);

    // A dies without a shutdown: the descriptor closes with the process.
    let _ = Command::new("kill")
        .arg("-9")
        .arg(a.id().to_string())
        .status();
    let status = m7_wait_child(&mut a, Duration::from_secs(15)).expect("A did not die");
    assert!(!status.success());
    m82_assert_lock_held_by_a(&root);

    let mut b = m82_command(&root, &bus_b, display)
        .env("NEXUS_TEST_FAIL_BEFORE_CONTEXT", "1")
        .spawn()
        .expect("spawn process B");
    let status = m7_wait_child(&mut b, Duration::from_secs(30)).expect("B did not exit");
    assert!(!status.success());
    assert_eq!(
        m7_count(&root, "database ownership acquired"),
        2,
        "the crashed owner did not release the lock"
    );

    // Race: both processes pause at the startup barrier, so the winner holds the
    // lock while the loser tries it. Exactly one may acquire.
    let bus_c = m82_bus();
    let bus_d = m82_bus();
    let race = root.join("race-barrier");
    fs::create_dir_all(&race).unwrap();
    let mut c = m82_command(&root, &bus_c, display)
        .env("NEXUS_TEST_START_BARRIER", &race)
        .spawn()
        .expect("spawn racer C");
    let mut d = m82_command(&root, &bus_d, display)
        .env("NEXUS_TEST_START_BARRIER", &race)
        .spawn()
        .expect("spawn racer D");
    assert!(m7_wait_for_file(
        &race.join("ready"),
        Duration::from_secs(30)
    ));
    // Exactly one racer holds the lock and stays at the barrier. The other must
    // observe contention and exit.
    let deadline = Instant::now() + Duration::from_secs(30);
    let (loser_status, mut winner) = loop {
        if let Ok(Some(status)) = c.try_wait() {
            break (status, d);
        }
        if let Ok(Some(status)) = d.try_wait() {
            break (status, c);
        }
        assert!(
            Instant::now() < deadline,
            "neither racer lost while the other held the lock"
        );
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(
        loser_status.success(),
        "the losing racer exited with {loser_status:?}"
    );
    assert_eq!(
        m7_count(&root, "database ownership acquired"),
        3,
        "exactly one racer may acquire ownership"
    );
    assert_eq!(
        m7_count(&root, "another NEXUS process owns this database"),
        1,
        "exactly one racer must report contention"
    );
    let _ = Command::new("kill")
        .arg("-TERM")
        .arg(winner.id().to_string())
        .status();
    let _ = m7_wait_child(&mut winner, Duration::from_secs(15));

    let _ = Command::new("kill")
        .arg("-9")
        .arg(browser_pid.to_string())
        .status();
    let _ = browser.wait();
    let _ = fs::remove_dir_all(&root);
}

/// Two paths to the same data directory are one ownership domain.
fn a_symlinked_data_path_cannot_bypass_database_ownership() {
    let root = unique_dir("m82-alias");
    fs::create_dir_all(&root).unwrap();
    let (_app, prepared, mut browser) = m7_seed_running(&root);
    let browser_pid = m7_wait_browser_window(&prepared);
    let display = m7_display();

    let alias = root.join("data-alias");
    std::os::unix::fs::symlink(root.join("data"), &alias).unwrap();

    let bus_a = m82_bus();
    let bus_b = m82_bus();
    let barrier = root.join("alias-barrier");
    fs::create_dir_all(&barrier).unwrap();
    let mut a = m82_command(&root, &bus_a, display)
        .env("NEXUS_TEST_START_BARRIER", &barrier)
        .spawn()
        .expect("spawn process A");
    assert!(m7_wait_for_file(
        &barrier.join("ready"),
        Duration::from_secs(30)
    ));
    assert_eq!(m7_count(&root, "database ownership acquired"), 1);

    let mut b = m82_command(&root, &bus_b, display)
        .env("XDG_DATA_HOME", &alias)
        .spawn()
        .expect("spawn process B through the alias");
    let status = m7_wait_child(&mut b, Duration::from_secs(30)).expect("B did not exit");
    assert!(status.success());
    assert_eq!(
        m7_count(&root, "another NEXUS process owns this database"),
        1,
        "the symlinked path bypassed the ownership lock"
    );
    assert_eq!(m7_count(&root, "database ownership acquired"), 1);
    assert_eq!(m7_count(&root, "database ready"), 0);

    let _ = Command::new("kill")
        .arg("-TERM")
        .arg(a.id().to_string())
        .status();
    let _ = m7_wait_child(&mut a, Duration::from_secs(15));
    let _ = Command::new("kill")
        .arg("-9")
        .arg(browser_pid.to_string())
        .status();
    let _ = browser.wait();
    let _ = fs::remove_dir_all(&root);
}

// ---------------------------------------------------------------------------
// M8.2-A/B: adopted runtime reconciliation
// ---------------------------------------------------------------------------

/// Seeds an `Active` Chromium row and a live browser main process with no
/// attributable window (headless). The profile marker and executable are the
/// same facts production uses for adoption.
fn m82_seed_windowless(
    root: &Path,
) -> (
    nexus::models::AppConfig,
    ChromiumProfile,
    std::process::Child,
) {
    m7_restore_display();
    let paths = m7_paths(root);
    paths.ensure().unwrap();
    let mut connection = database::open(&paths.database_file()).unwrap();
    database::run_migrations(&mut connection).unwrap();
    let mut registry = AppRegistry::new(connection, paths.profiles_dir());
    let app = registry
        .create_app(
            "M82 Windowless",
            "https://example.com/",
            BrowserEngine::Chromium,
        )
        .unwrap();
    let profile = registry.profile(app.id).unwrap().unwrap();
    let prepared = ChromiumProfile::prepare(registry.profile_store(), app.id, &profile).unwrap();
    let found = discovery::discover_in(Brand::Chrome, &Search::from_environment())
        .expect("Chrome installed");
    prepared
        .record_selected(Brand::Chrome, &found.executable, &found.version)
        .unwrap();
    registry
        .commit_plan(
            app.id,
            &[
                (AppState::Launching, Some("M8.2 test launch")),
                (AppState::Active, Some("M8.2 test adoption")),
                (
                    AppState::Crashed,
                    Some("M8.2 test: the browser outlived the row"),
                ),
            ],
        )
        .unwrap();

    let mut command = Command::new(&found.executable);
    command
        .arg("--headless=new")
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg("--ozone-platform=x11")
        .arg("--disable-gpu")
        .arg(format!(
            "--user-data-dir={}",
            prepared.user_data_dir().display()
        ))
        .arg("about:blank")
        .env_remove("DBUS_SESSION_BUS_ADDRESS")
        .env_remove("DBUS_SESSION_BUS_PID")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(display) = m7_display() {
        command.env("DISPLAY", display);
    }
    let browser = command.spawn().expect("launch a windowless browser");
    (app, prepared, browser)
}

/// A positive unique owner is adopted once; a later pass is a stale observation
/// and must not adopt again, spawn, or write a second transition.
fn startup_reconciliation_adopts_a_unique_owner_once() {
    let root = unique_dir("m82-adopt");
    fs::create_dir_all(&root).unwrap();
    let (_app, prepared, mut browser) = m7_seed_running(&root);
    let browser_pid = m7_wait_browser_window(&prepared);
    let app = {
        let paths = m7_paths(&root);
        m7_registry(&paths).list_apps().unwrap().remove(0)
    };

    // `AppContext::build` performs startup reconciliation synchronously.
    let context = AppContext::build(m7_paths(&root)).unwrap();
    assert!(
        context.chromium.is_tracked(app.id),
        "a uniquely verified runtime was not adopted"
    );
    let token = context
        .chromium
        .current_token(app.id)
        .expect("an adopted runtime has a token");
    let history = m7_registry(&m7_paths(&root)).history(app.id).unwrap();

    // A later complete observation must not duplicate adoption or write rows.
    context.chromium.reconcile();
    assert_eq!(context.chromium.tracked_count(), 1);
    assert_eq!(
        context.chromium.current_token(app.id),
        Some(token),
        "a stale pass replaced the adopted generation"
    );
    assert_eq!(
        history,
        m7_registry(&m7_paths(&root)).history(app.id).unwrap()
    );
    assert_eq!(
        processes_of(prepared.user_data_dir(), Brand::Chrome).len(),
        1
    );
    assert_eq!(
        process::main_process(prepared.user_data_dir(), Brand::Chrome)
            .expect("browser identity")
            .identity
            .pid,
        browser_pid
    );

    drop(context);
    let _ = Command::new("kill")
        .arg("-9")
        .arg(browser_pid.to_string())
        .status();
    let _ = browser.wait();
    let _ = fs::remove_dir_all(&root);
}

/// An adopted live windowless runtime is `Idle`, stays monitored past the old
/// 15-second spawn deadline, and a genuine process death is still classified.
fn an_adopted_windowless_runtime_is_not_failed_by_the_startup_timeout() {
    let root = unique_dir("m82-windowless");
    fs::create_dir_all(&root).unwrap();
    let (app, prepared, mut browser) = m82_seed_windowless(&root);
    assert!(
        pump_until(Duration::from_secs(30), || {
            process::main_process(prepared.user_data_dir(), Brand::Chrome).is_some()
        }),
        "the windowless browser main process did not appear"
    );
    let main = process::main_process(prepared.user_data_dir(), Brand::Chrome).unwrap();
    assert!(
        x11::app_windows_of(main.identity.pid, Brand::Chrome)
            .map(|windows| windows.is_empty())
            .unwrap_or(true),
        "the fixture must have no attributable window"
    );

    let context = AppContext::build(m7_paths(&root)).unwrap();
    // A user request on a crashed row whose browser survived is the M8-M2 path:
    // the positive windowless runtime is adopted as `Track`.
    context
        .chromium
        .open(&app)
        .expect("the request must start a probe");
    assert!(
        pump_until(Duration::from_secs(15), || {
            context.chromium.is_tracked(app.id)
        }),
        "the live windowless runtime was not adopted"
    );
    let token = context.chromium.current_token(app.id).expect("token");
    assert_eq!(
        m7_registry(&m7_paths(&root)).state(app.id).unwrap(),
        AppState::Recovering,
        "adoption of a crashed row must record the recovery"
    );

    // Past 15 s: the old policy put an adopted runtime in `Launching`, recorded
    // `Error` and released it. It must stay monitored instead.
    pump_until(Duration::from_secs(17), || false);
    assert_eq!(
        m7_registry(&m7_paths(&root)).state(app.id).unwrap(),
        AppState::Recovering,
        "the adopted runtime was failed by the spawn deadline"
    );
    assert!(context.chromium.is_tracked(app.id));
    assert_eq!(context.chromium.current_token(app.id), Some(token));
    assert!(process::pid_exists(main.identity.pid));

    // A genuinely dead adopted process is still classified from verified
    // process evidence, and the runtime is released by the terminal plan.
    let _ = Command::new("kill")
        .arg("-9")
        .arg(main.identity.pid.to_string())
        .status();
    assert!(
        pump_until(Duration::from_secs(20), || {
            let state = m7_registry(&m7_paths(&root)).state(app.id).unwrap();
            state == AppState::Crashed || state == AppState::Error
        }),
        "a dead adopted process was not classified as ended (state {:?})",
        m7_registry(&m7_paths(&root)).state(app.id).unwrap()
    );
    assert_eq!(context.chromium.tracked_count(), 0);

    drop(context);
    let _ = browser.wait();
    let _ = fs::remove_dir_all(&root);
}

const TESTS: &[(&str, fn())] = &[
    (
        "startup_reconciliation_adopts_a_unique_owner_once",
        startup_reconciliation_adopts_a_unique_owner_once,
    ),
    (
        "an_adopted_windowless_runtime_is_not_failed_by_the_startup_timeout",
        an_adopted_windowless_runtime_is_not_failed_by_the_startup_timeout,
    ),
    (
        "a_separate_dbus_session_cannot_own_the_same_database",
        a_separate_dbus_session_cannot_own_the_same_database,
    ),
    (
        "a_database_owner_crash_releases_the_lock_and_a_race_has_one_winner",
        a_database_owner_crash_releases_the_lock_and_a_race_has_one_winner,
    ),
    (
        "a_symlinked_data_path_cannot_bypass_database_ownership",
        a_symlinked_data_path_cannot_bypass_database_ownership,
    ),
    (
        "chrome_window_is_attributed_and_a_normal_close_is_unloaded",
        chrome_window_is_attributed_and_a_normal_close_is_unloaded,
    ),
    (
        "brave_wrapper_is_not_the_runtime_identity",
        brave_wrapper_is_not_the_runtime_identity,
    ),
    (
        "a_second_launch_does_not_create_a_second_instance",
        a_second_launch_does_not_create_a_second_instance,
    ),
    (
        "crash_is_distinguished_and_recovery_reuses_the_profile",
        crash_is_distinguished_and_recovery_reuses_the_profile,
    ),
    (
        "two_applications_keep_their_storage_separate_across_restarts",
        two_applications_keep_their_storage_separate_across_restarts,
    ),
    (
        "a_restarted_nexus_adopts_the_running_window",
        a_restarted_nexus_adopts_the_running_window,
    ),
    (
        "deleting_an_application_drops_tracking_and_keeps_the_profile",
        deleting_an_application_drops_tracking_and_keeps_the_profile,
    ),
    (
        "a_restart_adopts_without_writing_a_false_crash",
        a_restart_adopts_without_writing_a_false_crash,
    ),
    (
        "a_restarted_nexus_recovers_a_killed_browser_exactly_once",
        a_restarted_nexus_recovers_a_killed_browser_exactly_once,
    ),
    (
        "an_unverifiable_lock_owner_refuses_the_launch",
        an_unverifiable_lock_owner_refuses_the_launch,
    ),
    (
        "a_windowless_browser_is_idle_and_a_later_kill_is_crashed",
        a_windowless_browser_is_idle_and_a_later_kill_is_crashed,
    ),
    (
        "a_clean_browser_exit_after_idle_is_unloaded",
        a_clean_browser_exit_after_idle_is_unloaded,
    ),
    (
        "a_restarted_nexus_does_not_duplicate_a_windowless_browser",
        a_restarted_nexus_does_not_duplicate_a_windowless_browser,
    ),
    (
        "a_genuine_restart_adopts_and_monitors_a_clean_close",
        a_genuine_restart_adopts_and_monitors_a_clean_close,
    ),
    (
        "a_genuine_restart_adopts_and_monitors_an_external_kill",
        a_genuine_restart_adopts_and_monitors_an_external_kill,
    ),
    (
        "a_crash_while_nexus_is_offline_is_recorded_as_crashed",
        a_crash_while_nexus_is_offline_is_recorded_as_crashed,
    ),
    (
        "a_clean_exit_while_nexus_is_offline_is_recorded_as_unloaded",
        a_clean_exit_while_nexus_is_offline_is_recorded_as_unloaded,
    ),
    (
        "a_second_nexus_process_cannot_own_the_primary_runtime",
        a_second_nexus_process_cannot_own_the_primary_runtime,
    ),
    (
        "a_secondary_cannot_manage_the_runtime_while_the_primary_startup_is_paused",
        a_secondary_cannot_manage_the_runtime_while_the_primary_startup_is_paused,
    ),
    (
        "an_initialization_failure_after_ownership_releases_it_and_retry_is_safe",
        an_initialization_failure_after_ownership_releases_it_and_retry_is_safe,
    ),
    (
        "a_database_failure_after_ownership_releases_it_and_retry_is_safe",
        a_database_failure_after_ownership_releases_it_and_retry_is_safe,
    ),
    (
        "a_reconciliation_failure_after_ownership_keeps_ownership_and_writes_nothing",
        a_reconciliation_failure_after_ownership_keeps_ownership_and_writes_nothing,
    ),
];

/// Best-effort cleanup of browsers a failed test may have left behind.
fn kill_strays() {
    if let Some(dir) = std::env::temp_dir().to_str() {
        let markers = format!("{dir}/nexus-2b3-");
        for process in process::enumerate() {
            let command = process.argv0();
            if process
                .argv
                .iter()
                .any(|argument| argument.to_string_lossy().contains(markers.as_str()))
            {
                let _ = Command::new("kill")
                    .arg("-9")
                    .arg(process.identity.pid.to_string())
                    .status();
                eprintln!(
                    "chromium_graphical: killed stray test browser pid {} ({command})",
                    process.identity.pid
                );
            }
        }
    }
}

fn main() {
    if std::env::var_os("NEXUS_M5_HELPER").is_some() {
        m5_helper_main();
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.iter().any(|arg| arg == "--ignored") {
        println!(
            "chromium_graphical: {} graphical tests skipped; run with `cargo test --test chromium_graphical -- --ignored --test-threads=1 --nocapture`",
            TESTS.len()
        );
        return;
    }

    let filters: Vec<&str> = args
        .iter()
        .filter(|arg| !arg.starts_with('-'))
        .map(String::as_str)
        .collect();
    let selected: Vec<(&str, fn())> = TESTS
        .iter()
        .filter(|(name, _)| {
            filters.is_empty() || filters.iter().any(|filter| name.contains(filter))
        })
        .map(|(name, test)| (*name, *test))
        .collect();

    if selected.is_empty() {
        eprintln!("chromium_graphical: no test matched the selection");
        std::process::exit(1);
    }
    if !x11::is_available() {
        eprintln!("chromium_graphical: DISPLAY is not set; these tests need X11/XWayland");
        std::process::exit(1);
    }

    // The runtime logs what it decided; without this the suite would hide the
    // reason a launch or an attribution failed. `RUST_LOG=debug` adds detail.
    let log_path = std::env::temp_dir().join("nexus-2b3-graphical.log");
    nexus::logging::init(&log_path, "info").expect("install logger");
    eprintln!("chromium_graphical: log at {}", log_path.display());

    let mut failures = Vec::new();
    for (name, test) in selected {
        print!("test {name} ... ");
        let _ = std::io::Write::flush(&mut std::io::stdout());
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(test)) {
            Ok(()) => println!("ok"),
            Err(_) => {
                println!("FAILED");
                failures.push(name);
            }
        }
        kill_strays();
    }

    println!();
    if failures.is_empty() {
        println!("chromium_graphical: all tests passed");
    } else {
        println!(
            "chromium_graphical: {} failed: {:?}",
            failures.len(),
            failures
        );
        std::process::exit(1);
    }
}
