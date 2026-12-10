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

use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use uuid::Uuid;

use nexus::application::AppContext;
use nexus::chromium::{discovery, process, x11, Brand, ChromiumProfile, Search};
use nexus::config::settings::Paths;
use nexus::core::lifecycle::AppState;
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
    // Opening the application must reconcile the existing process instead of
    // starting a second browser, and must not invent a crash for a live process.
    let restarted = home.restart();
    assert_eq!(restarted.state(app.id), AppState::Idle);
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
        .expect("reconcile on restart");
    assert!(
        pump_until(Duration::from_secs(25), || !restarted
            .context
            .chromium
            .is_tracked(app.id)),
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
// harness
// ---------------------------------------------------------------------------

const TESTS: &[(&str, fn())] = &[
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
