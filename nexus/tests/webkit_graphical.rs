//! Graphical WebKitGTK integration tests.
//!
//! These need a display and a real WebKitGTK runtime, so they are marked
//! `#[ignore]` and are **not** part of `cargo test`: the ordinary suite runs
//! headless. Run them with:
//!
//! ```text
//! cargo test --test webkit_graphical -- --ignored --test-threads=1 --nocapture
//! ```
//!
//! under an X server (Xephyr/Xvfb) with `WEBKIT_DISABLE_DMABUF_RENDERER=1` on
//! drivers without DMA-BUF support.
//!
//! Every fixture is a disposable directory under the system temp directory. The
//! only network peer is a tiny HTTP server on `127.0.0.1` serving two constant
//! documents, so no live account or credential is ever involved.
//!
//! Restart tests spawn the test binary itself twice (write phase, read phase) so
//! "restart NEXUS" means a genuinely new process, not a new window.

use std::cell::RefCell;
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Once};
use std::time::{Duration, Instant};

use adw::prelude::*;
use uuid::Uuid;
use webkit6::prelude::*;

use nexus::application::AppContext;
use nexus::config::settings::Paths;
use nexus::core::lifecycle::AppState;
use nexus::models::app::{AppConfig, BrowserEngine};
use nexus::webkit::{WebEvent, WebRuntime};

// ---------------------------------------------------------------------------
// fixture
// ---------------------------------------------------------------------------

fn unique_dir(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!("nexus-2b2-{label}-{}", Uuid::new_v4()))
}

fn gtk() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        adw::init().expect("cannot initialise GTK for the graphical tests");
    });
}

struct Home {
    dir: PathBuf,
    context: Rc<AppContext>,
}

impl Home {
    fn create(label: &str) -> Self {
        let dir = unique_dir(label);
        fs::create_dir_all(&dir).unwrap();
        Self::open(dir)
    }

    /// Fixture for tests that only spawn child processes and never create a
    /// widget in this process. Keeping GTK uninitialised here avoids sharing an
    /// X connection with the children.
    fn create_without_gtk(label: &str) -> Self {
        let dir = unique_dir(label);
        fs::create_dir_all(&dir).unwrap();
        let paths = Paths::rooted_at(dir.join("data"), dir.join("config"), dir.join("cache"));
        paths.ensure().unwrap();
        let context = AppContext::build(paths).unwrap();
        Self { dir, context }
    }

    fn open(dir: PathBuf) -> Self {
        gtk();
        let paths = Paths::rooted_at(dir.join("data"), dir.join("config"), dir.join("cache"));
        paths.ensure().unwrap();
        let context = AppContext::build(paths).unwrap();
        Self { dir, context }
    }

    fn create_app(&self, name: &str, url: &str) -> AppConfig {
        self.context
            .registry
            .borrow_mut()
            .create_app(name, url, BrowserEngine::WebKit)
            .unwrap()
    }

    fn state(&self, id: Uuid) -> AppState {
        self.context.registry.borrow().state(id).unwrap()
    }

    fn profile_root(&self, app: &AppConfig) -> PathBuf {
        self.context
            .registry
            .borrow()
            .profile(app.id)
            .unwrap()
            .expect("profile row")
            .storage_path
            .into()
    }
}

// ---------------------------------------------------------------------------
// HTTP server (test-only; NEXUS itself never serves anything)
// ---------------------------------------------------------------------------

const PAGE: &str = r#"<!doctype html><html><head><meta charset="utf-8">
<title>NEXUS test page</title></head><body><h1>NEXUS test page</h1></body></html>"#;

const SERVICE_WORKER: &str = r#"self.addEventListener('install', event => {
  event.waitUntil(self.skipWaiting());
});
self.addEventListener('activate', event => {
  event.waitUntil(self.clients.claim());
});"#;

struct Server {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
}

impl Server {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        std::thread::spawn(move || {
            while !flag.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        // Accepted sockets inherit O_NONBLOCK from the listener;
                        // reading a request that has not fully arrived must block
                        // instead of failing the response.
                        let _ = stream.set_nonblocking(false);
                        std::thread::spawn(move || {
                            let _ = respond(stream);
                        });
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        Self { addr, stop }
    }

    fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.addr)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

fn respond(mut stream: TcpStream) -> std::io::Result<()> {
    let mut request = [0u8; 4096];
    let read = stream.read(&mut request)?;
    let request = String::from_utf8_lossy(&request[..read]);
    let path = request
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .unwrap_or("/");
    let (content_type, body) = if path.starts_with("/sw.js") {
        ("application/javascript", SERVICE_WORKER)
    } else {
        ("text/html; charset=utf-8", PAGE)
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
        std::thread::sleep(Duration::from_millis(5));
    }
    done()
}

fn eval(view: &webkit6::WebView, script: &str) -> Result<String, String> {
    let slot: Rc<RefCell<Option<Result<String, String>>>> = Rc::new(RefCell::new(None));
    {
        let slot = Rc::clone(&slot);
        view.evaluate_javascript(
            script,
            None,
            None,
            None::<&webkit6::gio::Cancellable>,
            move |result| {
                *slot.borrow_mut() = Some(match result {
                    Ok(value) => Ok(value.to_str().to_string()),
                    Err(error) => Err(error.to_string()),
                });
            },
        );
    }
    pump_until(Duration::from_secs(10), || slot.borrow().is_some());
    let result = slot.borrow_mut().take();
    result.unwrap_or_else(|| Err("javascript evaluation timed out".into()))
}

fn eval_ok(view: &webkit6::WebView, script: &str) -> String {
    eval(view, script).unwrap_or_else(|error| panic!("javascript failed: {error}"))
}

fn wait_true(view: &webkit6::WebView, expression: &str, timeout: Duration) -> bool {
    pump_until(
        timeout,
        || matches!(eval(view, expression), Ok(value) if value.trim() == "true"),
    )
}

#[derive(Default)]
struct Events {
    seen: RefCell<Vec<WebEvent>>,
}

impl Events {
    fn handle(&self, event: WebEvent) {
        self.seen.borrow_mut().push(event);
    }

    fn loaded(&self) -> bool {
        self.seen
            .borrow()
            .iter()
            .any(|event| matches!(event, WebEvent::Loaded { .. }))
    }
}

fn open_runtime(home: &Home, app: &AppConfig, url: &str) -> (WebRuntime, Rc<Events>) {
    let events = Rc::new(Events::default());
    let sink = Rc::clone(&events);
    let profile = home
        .context
        .registry
        .borrow()
        .profile(app.id)
        .unwrap()
        .expect("profile row");
    let runtime = WebRuntime::open(
        home.context.registry.borrow().profile_store(),
        app.id,
        &profile,
        url,
        move |event| sink.handle(event),
    )
    .unwrap();
    (runtime, events)
}

/// Runs the test binary itself as a child for the restart tests.
fn run_child(home: &Home, app: &AppConfig, url: &str, test: &str) -> String {
    let executable = std::env::current_exe().expect("test executable");
    let output = Command::new(executable)
        .args([
            "--exact",
            test,
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .env("NEXUS_TEST_HOME", &home.dir)
        .env("NEXUS_TEST_APP", app.id.to_string())
        .env("NEXUS_TEST_URL", url)
        .output()
        .expect("spawn child test");
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(
        output.status.success(),
        "child {test} failed\n--- stdout ---\n{stdout}\n--- stderr ---\n{stderr}"
    );
    stdout
}

/// Extracts `prefix<value>` from a line of captured child output.
///
/// The test harness writes its own `test ...` progress line without a trailing
/// newline, so a `println!` from the child can share that line.
fn marker(output: &str, prefix: &str) -> Option<String> {
    output.lines().find_map(|line| {
        line.find(prefix)
            .map(|index| line[index + prefix.len()..].trim().to_string())
    })
}

fn child_home() -> (Home, AppConfig, String) {
    let dir = PathBuf::from(std::env::var("NEXUS_TEST_HOME").expect("NEXUS_TEST_HOME"));
    let app_id: Uuid = std::env::var("NEXUS_TEST_APP")
        .expect("NEXUS_TEST_APP")
        .parse()
        .unwrap();
    let url = std::env::var("NEXUS_TEST_URL").expect("NEXUS_TEST_URL");
    let home = Home::open(dir);
    let app = home.context.registry.borrow().require_app(app_id).unwrap();
    (home, app, url)
}

// ---------------------------------------------------------------------------
// JavaScript snippets
// ---------------------------------------------------------------------------

const WRITE_STATE: &str = r#"
(function () {
  document.cookie = 'nexus_test=persist; path=/; max-age=3600';
  localStorage.setItem('nexus_test', 'persist');
  window.__idb = 'pending';
  const request = indexedDB.open('nexus_test', 1);
  request.onupgradeneeded = () => request.result.createObjectStore('kv');
  request.onsuccess = () => {
    const db = request.result;
    const tx = db.transaction('kv', 'readwrite');
    tx.objectStore('kv').put('persist', 'key');
    tx.oncomplete = () => { window.__idb = 'written'; db.close(); };
    tx.onerror = () => { window.__idb = 'error'; db.close(); };
  };
  request.onerror = () => { window.__idb = 'error'; };
  window.__sw = 'pending';
  navigator.serviceWorker.register('/sw.js')
    .then(registration => { window.__sw = registration.scope; })
    .catch(error => { window.__sw = 'error:' + String(error); });
  1;
})();
"#;

const READ_STATE: &str = r#"
(function () {
  window.__state = null;
  const read = { cookie: document.cookie, local: localStorage.getItem('nexus_test') };
  const request = indexedDB.open('nexus_test', 1);
  // Keep the schema identical to the writer so a later write in the same
  // profile is not blocked by a store-less database.
  request.onupgradeneeded = () => { request.result.createObjectStore('kv'); };
  request.onsuccess = () => {
    const db = request.result;
    if (!db.objectStoreNames.contains('kv')) {
      read.idb = 'missing';
      window.__state = read;
      db.close();
      return;
    }
    const tx = db.transaction('kv', 'readonly');
    const get = tx.objectStore('kv').get('key');
    get.onsuccess = () => {
      read.idb = get.result === undefined ? 'missing' : get.result;
      db.close();
      window.__state = read;
      window.__idb = read.idb;
    };
    get.onerror = () => { read.idb = 'error'; db.close(); window.__state = read; };
  };
  request.onerror = () => { read.idb = 'missing'; window.__state = read; };
  1;
})();
"#;

fn read_state(view: &webkit6::WebView) -> String {
    eval_ok(view, READ_STATE);
    let ok = pump_until(Duration::from_secs(10), || {
        eval(
            view,
            "window.__state !== null && typeof window.__state !== 'undefined'",
        )
        .map(|value| value.trim() == "true")
        .unwrap_or(false)
    });
    assert!(ok, "indexedDB read did not finish");
    eval_ok(view, "JSON.stringify(window.__state)")
}

fn wait_sw(view: &webkit6::WebView) -> String {
    let ok = pump_until(Duration::from_secs(10), || {
        eval(
            view,
            "typeof window.__sw === 'string' && window.__sw !== 'pending'",
        )
        .map(|value| value.trim() == "true")
        .unwrap_or(false)
    });
    assert!(ok, "service worker registration did not settle");
    eval_ok(view, "window.__sw")
}

fn sw_registrations(view: &webkit6::WebView) -> i64 {
    eval_ok(
        view,
        "navigator.serviceWorker.getRegistrations().then(r => { window.__sw_count = r.length; }); 1;",
    );
    pump_until(Duration::from_secs(10), || {
        eval(view, "typeof window.__sw_count === 'number'")
            .map(|value| value.trim() == "true")
            .unwrap_or(false)
    });
    eval_ok(view, "String(window.__sw_count)")
        .parse()
        .unwrap_or(-1)
}

// ---------------------------------------------------------------------------
// restart phases (run as child processes)
// ---------------------------------------------------------------------------

fn child_writes_persistent_state() {
    let (home, app, url) = child_home();
    let (runtime, events) = open_runtime(&home, &app, &url);
    assert!(pump_until(Duration::from_secs(20), || events.loaded()));

    let view = runtime.view();
    eval_ok(view, WRITE_STATE);
    assert!(wait_true(
        view,
        "window.__idb === 'written'",
        Duration::from_secs(10)
    ));
    let sw = wait_sw(view);
    assert!(
        sw.starts_with("http"),
        "service worker registration failed: {sw}"
    );
    println!("WROTE cookie=persist local=persist idb=written sw={sw}");
    drop(runtime);
    // Give the cookie jar a moment to flush before the process exits.
    pump_until(Duration::from_millis(400), || false);
}

fn child_reads_persistent_state() {
    let (home, app, url) = child_home();
    let (runtime, events) = open_runtime(&home, &app, &url);
    assert!(pump_until(Duration::from_secs(20), || events.loaded()));

    let view = runtime.view();
    let state = read_state(view);
    let registrations = sw_registrations(view);
    println!("RESULT={state}");
    println!("SW={registrations}");
}

// ---------------------------------------------------------------------------
// A. persistence across a full restart
// ---------------------------------------------------------------------------

fn cookies_local_storage_indexeddb_and_service_worker_survive_a_restart() {
    let home = Home::create_without_gtk("restart");
    let server = Server::start();
    let app = home.create_app("Restart", &server.url("/"));
    let url = server.url("/");

    let write = run_child(&home, &app, &url, "child_writes_persistent_state");
    assert!(write.contains("WROTE cookie=persist"), "{write}");

    let read = run_child(&home, &app, &url, "child_reads_persistent_state");
    let state_text = marker(&read, "RESULT=").expect("child printed RESULT");
    let state: serde_json::Value = serde_json::from_str(&state_text).unwrap();
    let sw: i64 = marker(&read, "SW=")
        .and_then(|value| value.parse().ok())
        .expect("child printed SW count");

    println!("restart state: {state} sw_registrations={sw}");
    assert!(
        state["cookie"]
            .as_str()
            .unwrap_or("")
            .contains("nexus_test=persist"),
        "cookie did not survive the restart: {state}"
    );
    assert_eq!(state["local"], "persist", "localStorage did not survive");
    assert_eq!(state["idb"], "persist", "IndexedDB did not survive");
    assert!(sw >= 1, "service worker registration did not survive: {sw}");

    fs::remove_dir_all(&home.dir).ok();
}

// ---------------------------------------------------------------------------
// B/C. isolation and simultaneous runtimes
// ---------------------------------------------------------------------------

fn profiles_do_not_share_cookies_local_storage_or_indexeddb() {
    let home = Home::create("isolation");
    let server = Server::start();
    let url = server.url("/");
    let a = home.create_app("A", &url);
    let b = home.create_app("B", &url);

    let (runtime_a, events_a) = open_runtime(&home, &a, &url);
    let (runtime_b, events_b) = open_runtime(&home, &b, &url);
    assert!(
        pump_until(Duration::from_secs(20), || events_a.loaded()
            && events_b.loaded()),
        "A={:?} B={:?}",
        events_a.seen.borrow(),
        events_b.seen.borrow()
    );

    eval_ok(runtime_a.view(), WRITE_STATE);
    assert!(wait_true(
        runtime_a.view(),
        "window.__idb === 'written'",
        Duration::from_secs(10)
    ));
    wait_sw(runtime_a.view());

    let state_b = read_state(runtime_b.view());
    let parsed: serde_json::Value = serde_json::from_str(&state_b).unwrap();
    assert!(
        !parsed["cookie"]
            .as_str()
            .unwrap_or("")
            .contains("nexus_test"),
        "B can read A's cookie: {state_b}"
    );
    assert!(
        parsed["local"].is_null(),
        "B can read A's localStorage: {state_b}"
    );
    assert_eq!(
        parsed["idb"], "missing",
        "B can see A's IndexedDB: {state_b}"
    );
    assert_eq!(
        sw_registrations(runtime_b.view()),
        0,
        "B inherited A's service worker"
    );

    // Opposite direction.
    eval_ok(runtime_b.view(), WRITE_STATE);
    assert!(wait_true(
        runtime_b.view(),
        "window.__idb === 'written'",
        Duration::from_secs(10)
    ));
    let state_a = read_state(runtime_a.view());
    let parsed: serde_json::Value = serde_json::from_str(&state_a).unwrap();
    assert_eq!(
        parsed["cookie"].as_str().unwrap_or(""),
        "nexus_test=persist",
        "A's jar was polluted by B: {state_a}"
    );
    assert_eq!(parsed["local"], "persist", "A lost its own localStorage");
    drop(runtime_a);
    drop(runtime_b);
    fs::remove_dir_all(&home.dir).ok();
}

fn three_applications_run_in_independent_windows_and_one_can_close_alone() {
    let home = Home::create("three");
    let server = Server::start();
    let url = server.url("/");
    let apps: Vec<AppConfig> = (0..3)
        .map(|index| home.create_app(&format!("App {index}"), &url))
        .collect();

    let mut runtimes = Vec::new();
    let mut events = Vec::new();
    for app in &apps {
        let (runtime, sink) = open_runtime(&home, app, &url);
        runtimes.push(runtime);
        events.push(sink);
    }
    assert!(pump_until(Duration::from_secs(25), || {
        events.iter().all(|events| events.loaded())
    }));

    let sessions: Vec<String> = runtimes.iter().map(|runtime| runtime.uri()).collect();
    assert_eq!(
        sessions
            .iter()
            .filter(|uri| uri.starts_with("http"))
            .count(),
        3
    );
    assert!(runtimes.iter().all(|runtime| runtime.is_responsive()));

    let dirs: Vec<PathBuf> = apps.iter().map(|app| home.profile_root(app)).collect();
    assert_eq!(
        dirs.iter().collect::<std::collections::HashSet<_>>().len(),
        3,
        "each application must own a distinct profile"
    );

    // Closing one runtime must not disturb the others.
    let third = runtimes.pop().unwrap();
    drop(third);
    assert!(runtimes.iter().all(|runtime| runtime.is_responsive()));
    for runtime in &runtimes {
        assert_eq!(eval_ok(runtime.view(), "1+1"), "2");
    }

    drop(runtimes);
    fs::remove_dir_all(&home.dir).ok();
}

// ---------------------------------------------------------------------------
// window helpers
// ---------------------------------------------------------------------------

fn build_window(home: &Home, app: &AppConfig) -> adw::ApplicationWindow {
    let state = home.state(app.id);
    nexus::ui::app_window::build(app, state, Rc::clone(&home.context))
}

fn walk(widget: &gtk::Widget, visit: &mut dyn FnMut(&gtk::Widget)) {
    visit(widget);
    let mut child = widget.first_child();
    while let Some(current) = child {
        walk(&current, visit);
        child = current.next_sibling();
    }
}

fn find_button(window: &adw::ApplicationWindow, label: &str) -> Option<gtk::Button> {
    let mut found = None;
    walk(window.upcast_ref::<gtk::Widget>(), &mut |widget| {
        if found.is_none() {
            if let Some(button) = widget.downcast_ref::<gtk::Button>() {
                if button.label().map(|text| text == label).unwrap_or(false) {
                    found = Some(button.clone());
                }
            }
        }
    });
    found
}

fn find_web_view(window: &adw::ApplicationWindow) -> Option<webkit6::WebView> {
    let mut found = None;
    walk(window.upcast_ref::<gtk::Widget>(), &mut |widget| {
        if found.is_none() {
            if let Some(view) = widget.downcast_ref::<webkit6::WebView>() {
                found = Some(view.clone());
            }
        }
    });
    found
}

// ---------------------------------------------------------------------------
// process helpers
// ---------------------------------------------------------------------------

fn process_table() -> Vec<(i32, i32, String)> {
    let mut rows = Vec::new();
    let Ok(entries) = fs::read_dir("/proc") else {
        return rows;
    };
    for entry in entries.flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<i32>() else {
            continue;
        };
        let Ok(status) = fs::read_to_string(format!("/proc/{pid}/status")) else {
            continue;
        };
        let ppid = status
            .lines()
            .find_map(|line| line.strip_prefix("PPid:\t").map(str::trim))
            .and_then(|value| value.parse::<i32>().ok())
            .unwrap_or(0);
        let cmdline = fs::read(format!("/proc/{pid}/cmdline"))
            .map(|bytes| String::from_utf8_lossy(&bytes).replace('\0', " "))
            .unwrap_or_default();
        rows.push((pid, ppid, cmdline));
    }
    rows
}

fn descendants(root: i32) -> Vec<i32> {
    let table = process_table();
    let mut result = vec![root];
    let mut changed = true;
    while changed {
        changed = false;
        for (pid, ppid, _) in &table {
            if result.contains(ppid) && !result.contains(pid) {
                result.push(*pid);
                changed = true;
            }
        }
    }
    result
}

fn web_process_pids() -> Vec<i32> {
    let mine = std::process::id() as i32;
    let tree = descendants(mine);
    process_table()
        .into_iter()
        .filter(|(pid, _, cmdline)| tree.contains(pid) && cmdline.contains("WebKitWebProcess"))
        .map(|(pid, _, _)| pid)
        .collect()
}

fn pss_kib(pid: i32) -> u64 {
    let Ok(rollup) = fs::read_to_string(format!("/proc/{pid}/smaps_rollup")) else {
        return 0;
    };
    rollup
        .lines()
        .find_map(|line| line.strip_prefix("Pss:"))
        .and_then(|value| value.split_whitespace().next())
        .and_then(|value| value.parse().ok())
        .unwrap_or(0)
}

fn pss_tree_kib() -> u64 {
    descendants(std::process::id() as i32)
        .into_iter()
        .map(pss_kib)
        .sum()
}

fn kill_web_processes() -> usize {
    let pids = web_process_pids();
    for pid in &pids {
        let _ = Command::new("kill").args(["-9", &pid.to_string()]).status();
    }
    pids.len()
}

// ---------------------------------------------------------------------------
// D. activation, unload, reopen
// ---------------------------------------------------------------------------

fn window_activation_unload_and_reopen_follow_the_lifecycle() {
    let home = Home::create("lifecycle");
    let server = Server::start();
    let app = home.create_app("Lifecycle", &server.url("/"));
    assert_eq!(home.state(app.id), AppState::Installed);

    let window = build_window(&home, &app);
    window.present();
    assert!(
        pump_until(Duration::from_secs(20), || home.state(app.id)
            == AppState::Active),
        "state did not become Active, it is {:?}",
        home.state(app.id)
    );

    window.close();
    assert!(
        pump_until(Duration::from_secs(10), || home.state(app.id)
            == AppState::Unloaded),
        "state after close is {:?}",
        home.state(app.id)
    );

    // Reopening uses the same profile and starts a new web process.
    let window = build_window(&home, &app);
    window.present();
    assert!(pump_until(Duration::from_secs(20), || {
        home.state(app.id) == AppState::Active
    }));
    assert!(
        home.profile_root(&app)
            .join("webkit/cookies.sqlite")
            .is_file(),
        "reopening must reuse the persistent cookie database"
    );
    window.close();

    let history = home
        .context
        .registry
        .borrow()
        .history(app.id)
        .unwrap()
        .into_iter()
        .map(|event| event.next_state.as_str())
        .collect::<Vec<_>>();
    println!("lifecycle after close/reopen: {history:?}");
    assert_eq!(
        history,
        vec![
            "launching",
            "active",
            "unloading",
            "unloaded",
            "launching",
            "active",
            "unloading",
            "unloaded"
        ]
    );
    fs::remove_dir_all(&home.dir).ok();
}

// ---------------------------------------------------------------------------
// E. load failure, explicit retry
// ---------------------------------------------------------------------------

fn a_network_failure_is_recorded_and_retry_recovers_after_the_url_is_fixed() {
    let home = Home::create("retry");
    let server = Server::start();
    // `.invalid` is reserved by RFC 2606 and never resolves; the load fails
    // with a network error without depending on a local port being closed.
    let app = home.create_app("Unreachable", "http://nexus.invalid/");

    let window = build_window(&home, &app);
    window.present();
    assert!(
        pump_until(Duration::from_secs(30), || home.state(app.id)
            == AppState::Error),
        "state is {:?}, expected Error",
        home.state(app.id)
    );

    let mut fixed = app.clone();
    fixed.url = server.url("/");
    home.context
        .registry
        .borrow_mut()
        .update_app(fixed)
        .unwrap();

    let retry = find_button(&window, "Retry").expect("the error page offers Retry");
    retry.emit_clicked();
    assert!(
        pump_until(Duration::from_secs(20), || home.state(app.id)
            == AppState::Active),
        "retry did not recover, state is {:?}",
        home.state(app.id)
    );
    let view = find_web_view(&window).expect("a web view after recovery");
    assert!(eval_ok(&view, "location.href").starts_with("http://127.0.0.1"));
    window.close();
    fs::remove_dir_all(&home.dir).ok();
}

// ---------------------------------------------------------------------------
// F. web process crash and explicit recovery
// ---------------------------------------------------------------------------

fn a_crashed_web_process_is_detected_and_recovered_without_losing_the_profile() {
    let home = Home::create("crash");
    let server = Server::start();
    let app = home.create_app("Crashy", &server.url("/"));
    let window = build_window(&home, &app);
    window.present();
    assert!(pump_until(Duration::from_secs(20), || {
        home.state(app.id) == AppState::Active
    }));

    let view = find_web_view(&window).expect("web view");
    eval_ok(
        &view,
        "document.cookie = 'survives=yes; path=/; max-age=3600'; 1",
    );
    let before = web_process_pids();
    assert!(
        !before.is_empty(),
        "no WebKitWebProcess found under the test process"
    );

    let killed = kill_web_processes();
    println!("killed web processes: {before:?} ({killed})");
    assert!(
        pump_until(Duration::from_secs(40), || home.state(app.id)
            == AppState::Crashed),
        "state after kill is {:?}, expected Crashed",
        home.state(app.id)
    );

    // Experiment: can the crashed view be revived with reload(), or does the
    // runtime have to be rebuilt? The answer decides the recovery path below.
    view.reload();
    let revived = pump_until(Duration::from_secs(10), || {
        view.is_web_process_responsive() && !web_process_pids().is_empty()
    });
    println!(
        "reload_after_crash revived={revived} processes={:?}",
        web_process_pids()
    );

    let recover = find_button(&window, "Recover").expect("the crash page offers Recover");
    recover.emit_clicked();
    assert!(
        pump_until(Duration::from_secs(30), || home.state(app.id)
            == AppState::Active),
        "recovery did not reach Active, state is {:?}",
        home.state(app.id)
    );

    let view = find_web_view(&window).expect("a rebuilt web view");
    let cookie = eval_ok(&view, "document.cookie");
    assert!(
        cookie.contains("survives=yes"),
        "the cookie written before the crash is gone: {cookie:?}"
    );
    window.close();
    fs::remove_dir_all(&home.dir).ok();
}

// ---------------------------------------------------------------------------
// G. navigation policy
// ---------------------------------------------------------------------------

fn navigation_to_a_local_file_is_refused() {
    let home = Home::create("navigation");
    let server = Server::start();
    let url = server.url("/");
    let app = home.create_app("Navigation", &url);
    let (runtime, events) = open_runtime(&home, &app, &url);
    assert!(pump_until(Duration::from_secs(20), || events.loaded()));

    // A page-initiated navigation from http to a local file is refused by
    // WebKit's local-resource rule before the navigation-policy callback, so no
    // NEXUS event is involved; the only requirement is that the page does not
    // move.
    eval_ok(runtime.view(), "location.href = 'file:///etc/passwd'; 1");
    pump_until(Duration::from_secs(2), || false);
    let uri = runtime.uri();
    assert!(
        uri.starts_with("http://127.0.0.1"),
        "page navigated to {uri}"
    );

    // The explicit navigation API applies the application's URL validation
    // before WebKit sees the target.
    let error = runtime.load("file:///etc/passwd").unwrap_err().to_string();
    assert!(
        error.contains("unsupported URL scheme: file"),
        "unexpected validation error: {error}"
    );

    // A scheme WebKit does submit to the policy callback is reported and
    // refused there; `ftp` is not permitted by NEXUS and is never loaded.
    eval_ok(runtime.view(), "location.href = 'ftp://example.com/'; 1");
    assert!(
        pump_until(Duration::from_secs(10), || {
            events
                .seen
                .borrow()
                .iter()
                .any(|event| matches!(event, WebEvent::NavigationBlocked { .. }))
        }),
        "no NavigationBlocked event was reported"
    );
    assert_eq!(
        runtime.uri(),
        uri,
        "the page navigated away after a refused target"
    );
    drop(runtime);
    fs::remove_dir_all(&home.dir).ok();
}

// ---------------------------------------------------------------------------
// H. resource measurement (prints; no assertion on memory)
// ---------------------------------------------------------------------------

fn measure_runtime_memory_and_launch_cost() {
    let home = Home::create("measure");
    let server = Server::start();
    let url = server.url("/");
    let apps: Vec<AppConfig> = (0..5)
        .map(|index| home.create_app(&format!("Measure {index}"), &url))
        .collect();

    println!("MEASURE baseline pss_kib={}", pss_tree_kib());

    let mut runtimes = Vec::new();
    let mut sinks = Vec::new();
    for (index, app) in apps.iter().enumerate() {
        let started = Instant::now();
        let (runtime, events) = open_runtime(&home, app, &url);
        assert!(pump_until(Duration::from_secs(20), || events.loaded()));
        let launch = started.elapsed();
        runtimes.push(runtime);
        sinks.push(events);
        println!(
            "MEASURE cold_launch={} pss_kib={} launch_ms={}",
            index + 1,
            pss_tree_kib(),
            launch.as_millis()
        );
    }

    for (index, runtime) in runtimes.iter().enumerate() {
        let seen_before = sinks[index].seen.borrow().len();
        let started = Instant::now();
        runtime.reload();
        // `reload()` only queues the load; wait for the Finished signal so the
        // reported duration covers an actual page load.
        let ok = pump_until(Duration::from_secs(20), || {
            runtime.view().is_web_process_responsive()
                && sinks[index].seen.borrow()[seen_before..]
                    .iter()
                    .any(|event| matches!(event, WebEvent::Loaded { .. }))
        });
        assert!(ok, "reload did not finish");
        println!(
            "MEASURE reload={} reload_ms={} pss_kib={}",
            index + 1,
            started.elapsed().as_millis(),
            pss_tree_kib()
        );
    }

    drop(runtimes);
    pump_until(Duration::from_millis(800), || false);
    println!("MEASURE after_close pss_kib={}", pss_tree_kib());

    // Reopening the same profile is the warm launch path (persisted storage,
    // new session and web process).
    let started = Instant::now();
    let (runtime, events) = open_runtime(&home, &apps[0], &url);
    assert!(pump_until(Duration::from_secs(20), || events.loaded()));
    println!(
        "MEASURE reopen_launch launch_ms={} pss_kib={}",
        started.elapsed().as_millis(),
        pss_tree_kib()
    );
    drop(runtime);
    pump_until(Duration::from_millis(800), || false);
    fs::remove_dir_all(&home.dir).ok();
}

// ---------------------------------------------------------------------------
// harness
// ---------------------------------------------------------------------------
//
// GTK may only be initialised on, and used from, one thread. libtest runs every
// test on a fresh worker thread, so the first test would initialise GTK and the
// next would panic with "libadwaita may only be used from the main thread".
// This target therefore uses `harness = false` and runs the selected tests
// sequentially on the process main thread.
//
// `cargo test -- --ignored` runs the public tests; the two `child_*` phases run
// only in the processes the restart test spawns. Without `--ignored` nothing is
// executed, so the ordinary headless suite still ignores this file.

const TESTS: [(&str, fn(), bool); 10] = [
    (
        "child_writes_persistent_state",
        child_writes_persistent_state,
        true,
    ),
    (
        "child_reads_persistent_state",
        child_reads_persistent_state,
        true,
    ),
    (
        "cookies_local_storage_indexeddb_and_service_worker_survive_a_restart",
        cookies_local_storage_indexeddb_and_service_worker_survive_a_restart,
        false,
    ),
    (
        "profiles_do_not_share_cookies_local_storage_or_indexeddb",
        profiles_do_not_share_cookies_local_storage_or_indexeddb,
        false,
    ),
    (
        "three_applications_run_in_independent_windows_and_one_can_close_alone",
        three_applications_run_in_independent_windows_and_one_can_close_alone,
        false,
    ),
    (
        "window_activation_unload_and_reopen_follow_the_lifecycle",
        window_activation_unload_and_reopen_follow_the_lifecycle,
        false,
    ),
    (
        "a_network_failure_is_recorded_and_retry_recovers_after_the_url_is_fixed",
        a_network_failure_is_recorded_and_retry_recovers_after_the_url_is_fixed,
        false,
    ),
    (
        "a_crashed_web_process_is_detected_and_recovered_without_losing_the_profile",
        a_crashed_web_process_is_detected_and_recovered_without_losing_the_profile,
        false,
    ),
    (
        "navigation_to_a_local_file_is_refused",
        navigation_to_a_local_file_is_refused,
        false,
    ),
    (
        "measure_runtime_memory_and_launch_cost",
        measure_runtime_memory_and_launch_cost,
        false,
    ),
];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.iter().any(|arg| arg == "--ignored") {
        println!(
            "webkit_graphical: {} graphical tests skipped; run with `cargo test --test webkit_graphical -- --ignored --test-threads=1 --nocapture`",
            TESTS.iter().filter(|(_, _, internal)| !internal).count()
        );
        return;
    }

    let exact = args
        .iter()
        .position(|arg| arg == "--exact")
        .and_then(|index| args.get(index + 1))
        .cloned();
    let filters: Vec<&str> = args
        .iter()
        .filter(|arg| !arg.starts_with('-'))
        .map(String::as_str)
        .collect();

    // A child process is told so by the restart test; its `child_*` phase is
    // then the only test to run. In the parent, those phases are internal.
    let child_phase = std::env::var_os("NEXUS_TEST_HOME").is_some();
    // `--exact` is used by the restart tests with a full test name; when it is
    // combined with a shorter string (as a person would), treat it as a filter.
    let exact = exact.filter(|exact| TESTS.iter().any(|(name, _, _)| name == exact));

    let selected: Vec<(&str, fn())> = TESTS
        .iter()
        .filter(|(name, _, internal)| match &exact {
            Some(exact) => name == exact,
            None if *internal => child_phase,
            None => filters.is_empty() || filters.iter().any(|filter| name.contains(filter)),
        })
        .map(|(name, test, _)| (*name, *test))
        .collect();

    if selected.is_empty() {
        eprintln!("webkit_graphical: no test matched the selection");
        std::process::exit(1);
    }

    // Every test initialises GTK through `Home::open`; doing it below on this
    // thread means every GTK and WebKit object is created here as well.
    let mut failures = 0;
    let total = selected.len();
    for (name, test) in selected {
        print!("test {name} ... ");
        let _ = std::io::Write::flush(&mut std::io::stdout());
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(test));
        match outcome {
            Ok(()) => println!("ok"),
            Err(_) => {
                println!("FAILED");
                failures += 1;
            }
        }
    }

    println!();
    if failures == 0 {
        println!("{total} test(s) passed");
    } else {
        println!("{failures} test(s) failed");
        std::process::exit(1);
    }
}
