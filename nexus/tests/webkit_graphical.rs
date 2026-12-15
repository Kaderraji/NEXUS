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

use std::cell::{Cell, RefCell};
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, Once};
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

const ATTACHMENT: &str = "nexus download probe payload\n";

const UNDISPOSITIONED_BODY: &str = "nexus undispositioned payload\n";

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

/// A listener that accepts nothing: connections succeed and then wait forever.
///
/// Used to hold a page load in flight so a row stays `Recovering`/`Launching`
/// long enough to close its window deliberately; no timing assumption about
/// load duration is made beyond "it has not finished".
struct HangingServer {
    _listener: TcpListener,
}

impl HangingServer {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        Self {
            _listener: listener,
        }
    }

    fn url(&self) -> String {
        format!("http://{}/", self._listener.local_addr().unwrap())
    }
}

/// A one-shot server that holds one attachment response open until released.
///
/// The response headers and first half of the body are sent before `started`
/// becomes true. The remaining half is sent only after `release`. The test uses
/// this as a durable "download is in flight" point, so it does not have to
/// observe the short-lived `.part` file.
struct HeldDownload {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    started: Arc<AtomicBool>,
    release: Arc<(Mutex<bool>, Condvar)>,
}

impl HeldDownload {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let started = Arc::new(AtomicBool::new(false));
        let release = Arc::new((Mutex::new(false), Condvar::new()));
        let flag = Arc::clone(&stop);
        let started_thread = Arc::clone(&started);
        let release_thread = Arc::clone(&release);
        std::thread::spawn(move || {
            while !flag.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let started = Arc::clone(&started_thread);
                        let release = Arc::clone(&release_thread);
                        std::thread::spawn(move || {
                            let _ = respond_held_attachment(stream, 0, &started, &release);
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
            started,
            release,
        }
    }

    fn url(&self, index: usize) -> String {
        format!("http://{}/held/{index}", self.addr)
    }

    fn is_started(&self) -> bool {
        self.started.load(Ordering::SeqCst)
    }

    fn release(&self) {
        let (lock, ready) = &*self.release;
        *lock.lock().unwrap() = true;
        ready.notify_all();
    }
}

impl Drop for HeldDownload {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.release();
    }
}

fn respond_held_attachment(
    mut stream: TcpStream,
    index: usize,
    started: &AtomicBool,
    release: &(Mutex<bool>, Condvar),
) -> std::io::Result<()> {
    let body = attachment_body(index);
    let filename = percent_encode(&attachment_filename(index));
    let header = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename*=UTF-8''{filename}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    let bytes = body.as_bytes();
    stream.write_all(&bytes[..bytes.len() / 2])?;
    stream.flush()?;
    started.store(true, Ordering::SeqCst);
    let (lock, ready) = release;
    let mut released = lock.lock().unwrap();
    while !*released {
        let (guard, timeout) = ready
            .wait_timeout(released, Duration::from_secs(30))
            .unwrap();
        released = guard;
        if timeout.timed_out() {
            break;
        }
    }
    drop(released);
    stream.write_all(&bytes[bytes.len() / 2..])?;
    stream.flush()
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
    if let Some((mode, index)) = attachment_route(path) {
        return respond_attachment(stream, mode, index);
    }
    if path == "/file" || path == "/plain" {
        // A response the view cannot display, with no download disposition.
        // `/plain` is text/plain, which WebKit renders inline.
        let content_type = if path == "/file" {
            "application/octet-stream"
        } else {
            "text/plain"
        };
        let body = UNDISPOSITIONED_BODY;
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(response.as_bytes())?;
        return stream.flush();
    }
    if path == "/attachment" {
        // Fixed probe route, used by the M9 gate test.
        let body = ATTACHMENT;
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\"probe.bin\"\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(response.as_bytes())?;
        return stream.flush();
    }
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

/// `/attachment/<n>`, `/slow/<n>` and `/broken/<n>`: a real download response.
///
/// The name is sent with `filename*` (RFC 5987) so separators, control
/// characters and non-ASCII survive the header unchanged. `slow` sends half
/// the body, waits, then sends the rest; `broken` sends half and closes;
/// `stream` declares more bytes than it will ever send and keeps writing slowly
/// until the client goes away, so the download stays in flight.
fn attachment_route(path: &str) -> Option<(&'static str, usize)> {
    for (prefix, mode) in [
        ("/attachment/", "normal"),
        ("/slow/", "slow"),
        ("/broken/", "broken"),
        ("/stream/", "stream"),
    ] {
        if let Some(rest) = path.strip_prefix(prefix) {
            return rest.parse().ok().map(|index| (mode, index));
        }
    }
    None
}

fn attachment_filename(index: usize) -> String {
    match index {
        0 => "report.txt".to_string(),
        1 => "../../escape.txt".to_string(),
        2 => r"..\..\win.txt".to_string(),
        3 => String::new(),
        4 => ".".to_string(),
        5 => "..".to_string(),
        6 => "bad\u{1}name.txt".to_string(),
        7 => "a<b>c:d\"e|f?g*h.txt".to_string(),
        8 => "  ...name...  ".to_string(),
        9 => "\u{434}\u{43e}\u{43a}\u{443}\u{43c}\u{435}\u{43d}\u{442}.txt".to_string(),
        10 => format!("{}.txt", "x".repeat(200)),
        11 => "archive.tar.gz".to_string(),
        12 | 13 => "same.txt".to_string(),
        _ => "report.txt".to_string(),
    }
}

fn attachment_body(index: usize) -> String {
    format!("nexus attachment payload {index}\n")
}

fn percent_encode(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                encoded.push(*byte as char)
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

/// Bytes a `stream` response keeps sending after the body, in 4 KiB chunks.
const STREAM_CHUNKS: usize = 600;
const STREAM_CHUNK_BYTES: usize = 4096;

fn respond_attachment(mut stream: TcpStream, mode: &str, index: usize) -> std::io::Result<()> {
    let body = attachment_body(index);
    let filename = percent_encode(&attachment_filename(index));
    let declared = if mode == "stream" {
        body.len() + STREAM_CHUNKS * STREAM_CHUNK_BYTES
    } else {
        body.len()
    };
    let header = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename*=UTF-8''{filename}\r\nContent-Length: {declared}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(header.as_bytes())?;
    let bytes = body.as_bytes();
    match mode {
        "broken" => {
            stream.write_all(&bytes[..bytes.len() / 2])?;
            stream.flush()
        }
        "slow" => {
            stream.write_all(&bytes[..bytes.len() / 2])?;
            stream.flush()?;
            std::thread::sleep(Duration::from_millis(1500));
            stream.write_all(&bytes[bytes.len() / 2..])?;
            stream.flush()
        }
        // A transfer that cannot finish on its own: the declared length is
        // larger than the bytes that are sent, and the sender keeps writing
        // slowly until the client goes away. This keeps a download in flight
        // for as long as a cancellation test needs it, whatever the engine
        // does with a small buffered body.
        "stream" => {
            stream.write_all(bytes)?;
            stream.flush()?;
            let chunk = vec![b'x'; STREAM_CHUNK_BYTES];
            for _ in 0..STREAM_CHUNKS {
                if stream.write_all(&chunk).is_err() {
                    return Ok(());
                }
                let _ = stream.flush();
                std::thread::sleep(Duration::from_millis(25));
            }
            Ok(())
        }
        _ => {
            stream.write_all(bytes)?;
            stream.flush()
        }
    }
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
    let downloads = home.context.paths.app_downloads_dir(app.id);
    let runtime = WebRuntime::open(
        home.context.registry.borrow().profile_store(),
        app.id,
        &profile,
        url,
        downloads,
        move |event| sink.handle(event),
    )
    .unwrap();
    (runtime, events)
}

/// Runs the test binary itself as a child for the restart tests.
fn run_child(dir: &Path, app: &AppConfig, url: &str, test: &str) -> String {
    let executable = std::env::current_exe().expect("test executable");
    let output = Command::new(executable)
        .args([
            "--exact",
            test,
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .env("NEXUS_TEST_HOME", dir)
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
    let Home { dir, context } = Home::create_without_gtk("restart");
    let server = Server::start();
    let app = context
        .registry
        .borrow_mut()
        .create_app("Restart", &server.url("/"), BrowserEngine::WebKit)
        .unwrap();
    let url = server.url("/");
    // The child is a genuinely separate process: it must own the database
    // domain, so the parent releases its context (and the OS lock) first.
    drop(context);

    let write = run_child(&dir, &app, &url, "child_writes_persistent_state");
    assert!(write.contains("WROTE cookie=persist"), "{write}");

    let read = run_child(&dir, &app, &url, "child_reads_persistent_state");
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

    fs::remove_dir_all(&dir).ok();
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
    find_button_widget(window.upcast_ref::<gtk::Widget>(), label)
}

fn find_button_widget(root: &gtk::Widget, label: &str) -> Option<gtk::Button> {
    let mut found = None;
    walk(root, &mut |widget| {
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

fn toplevel_titled(title: &str) -> Option<adw::ApplicationWindow> {
    gtk::Window::list_toplevels()
        .into_iter()
        .find_map(|window| {
            let window = window.downcast::<adw::ApplicationWindow>().ok()?;
            (window.title().map(|text| text == title).unwrap_or(false)).then_some(window)
        })
}

/// The button of the currently presented confirmation dialog, if any.
fn dialog_delete_button() -> Option<gtk::Button> {
    gtk::Window::list_toplevels()
        .into_iter()
        .find_map(|window| find_button_widget(window.upcast_ref::<gtk::Widget>(), "Delete"))
}

fn list_row_count(window: &adw::ApplicationWindow) -> usize {
    let mut list = None;
    walk(window.upcast_ref::<gtk::Widget>(), &mut |widget| {
        if list.is_none() {
            if let Some(found) = widget.downcast_ref::<gtk::ListBox>() {
                list = Some(found.clone());
            }
        }
    });
    let Some(list) = list else {
        return 0;
    };
    let mut count = 0;
    let mut child = list.first_child();
    while let Some(current) = child {
        count += 1;
        child = current.next_sibling();
    }
    count
}

fn seed_states(home: &Home, id: Uuid, states: &[AppState]) {
    for state in states {
        home.context
            .registry
            .borrow_mut()
            .transition(id, *state, Some("seeded by the graphical test"))
            .unwrap();
    }
}

fn history_states(home: &Home, id: Uuid) -> Vec<String> {
    home.context
        .registry
        .borrow()
        .history(id)
        .unwrap()
        .into_iter()
        .map(|event| event.next_state.as_str().to_string())
        .collect()
}

fn find_banner(window: &adw::ApplicationWindow) -> Option<adw::Banner> {
    let mut found = None;
    walk(window.upcast_ref::<gtk::Widget>(), &mut |widget| {
        if found.is_none() {
            if let Some(banner) = widget.downcast_ref::<adw::Banner>() {
                found = Some(banner.clone());
            }
        }
    });
    found
}

fn count_web_views(window: &adw::ApplicationWindow) -> usize {
    let mut count = 0;
    walk(window.upcast_ref::<gtk::Widget>(), &mut |widget| {
        if widget.is::<webkit6::WebView>() {
            count += 1;
        }
    });
    count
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
    descendants_in(&process_table(), root)
}

fn descendants_in(table: &[(i32, i32, String)], root: i32) -> Vec<i32> {
    let mut result = vec![root];
    let mut changed = true;
    while changed {
        changed = false;
        for (pid, ppid, _) in table {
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
    let table = process_table();
    let tree = descendants_in(&table, mine);
    table
        .into_iter()
        .filter(|(pid, _, cmdline)| tree.contains(pid) && cmdline.contains("WebKitWebProcess"))
        .map(|(pid, _, _)| pid)
        .collect()
}

/// Parse field 22 (`starttime`) from `/proc/<pid>/stat`.
///
/// The command name is wrapped in parentheses and can contain spaces or
/// parentheses, so the fields are counted after the last closing parenthesis.
/// Field 3 follows that parenthesis, which makes `starttime` token index 19.
fn parse_proc_stat_start_time(stat: &str) -> Option<u64> {
    let close = stat.rfind(')')?;
    stat.get(close + 1..)?
        .split_whitespace()
        .nth(19)?
        .parse()
        .ok()
}

fn process_start_time(pid: i32) -> Option<u64> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    parse_proc_stat_start_time(&stat)
}

/// One process selected for the crash fixture.
///
/// `start_time` is Linux's per-process start tick from `/proc/<pid>/stat`.
/// It changes when a PID is reused, so it binds the signal to the process
/// observed in the snapshot, not merely to the PID number.
#[derive(Debug, Clone, PartialEq, Eq)]
struct WebKitProcessTarget {
    pid: i32,
    ppid: i32,
    cmdline: String,
    start_time: u64,
}

fn descendant_depth(table: &[(i32, i32, String)], root: i32, pid: i32) -> Option<usize> {
    let mut depth = 0;
    let mut current = pid;
    while current != root {
        depth += 1;
        let (_, ppid, _) = table.iter().find(|(candidate, _, _)| *candidate == current)?;
        current = *ppid;
        if depth > table.len() {
            return None;
        }
    }
    Some(depth)
}

/// Capture the one authoritative target snapshot for a crash test.
///
/// Only descendants of this test process whose command line identifies a
/// `WebKitWebProcess` are selected. This function is the only place the
/// destructive target set is built; signaling never scans for more processes.
fn web_process_targets() -> Vec<WebKitProcessTarget> {
    let mine = std::process::id() as i32;
    let table = process_table();
    let tree = descendants_in(&table, mine);
    let mut targets = Vec::new();
    for (pid, ppid, cmdline) in &table {
        let pid = *pid;
        let ppid = *ppid;
        if !tree.contains(&pid) || !cmdline.contains("WebKitWebProcess") {
            continue;
        }
        let Some(depth) = descendant_depth(&table, mine, pid) else {
            println!("web process snapshot: skip PID {pid}: process depth is unknown");
            continue;
        };
        match process_start_time(pid) {
            Some(start_time) => targets.push((
                depth,
                WebKitProcessTarget {
                    pid,
                    ppid,
                    cmdline: cmdline.clone(),
                    start_time,
                },
            )),
            None => println!(
                "web process snapshot: skip PID {pid}: process gone or start time unreadable"
            ),
        }
    }
    // Signal the deepest processes first. Killing a bwrap parent reparents its
    // children, which would make them fail the descendant check below before
    // they were signaled. Deepest-first keeps every remaining target owned by
    // this test process when it is validated.
    targets.sort_by(|(depth_a, target_a), (depth_b, target_b)| {
        depth_b.cmp(depth_a).then_with(|| target_a.pid.cmp(&target_b.pid))
    });
    targets.into_iter().map(|(_, target)| target).collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ProcessIdentity {
    start_time: u64,
    cmdline: String,
    is_descendant: bool,
}

trait ProcessInspector {
    fn identity(&self, pid: i32, root: i32) -> Option<ProcessIdentity>;
}

struct ProcfsInspector;

impl ProcessInspector for ProcfsInspector {
    fn identity(&self, pid: i32, root: i32) -> Option<ProcessIdentity> {
        // Read the table before the start time: a replacement process has a
        // different start time and is rejected by the snapshot comparison.
        let table = process_table();
        let (_, _, cmdline) = table.iter().find(|(candidate, _, _)| *candidate == pid)?;
        let is_descendant = descendants_in(&table, root).contains(&pid);
        let start_time = process_start_time(pid)?;
        Some(ProcessIdentity {
            start_time,
            cmdline: cmdline.clone(),
            is_descendant,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum TargetRejection {
    Invalid,
    Gone,
    IdentityChanged,
}

#[derive(Debug, Default, PartialEq, Eq)]
struct SignalReport {
    signaled: Vec<i32>,
    rejected: Vec<(i32, TargetRejection)>,
    signal_failed: Vec<i32>,
}

/// Signal only the processes in `targets`, after checking each identity.
///
/// A PID that is absent, invalid, no longer a descendant, no longer has a
/// `WebKitWebProcess` command line, or has a different start time is rejected
/// with a diagnostic and is never signaled. Newly discovered processes are
/// never considered, because this function does not scan `/proc`.
fn signal_web_process_targets<I, F>(
    targets: &[WebKitProcessTarget],
    root: i32,
    inspector: &I,
    mut signal: F,
) -> SignalReport
where
    I: ProcessInspector,
    F: FnMut(i32) -> bool,
{
    let mut report = SignalReport::default();
    for target in targets {
        if target.pid <= 0 || target.start_time == 0 {
            println!(
                "refusing invalid web process target: pid={} start_time={}",
                target.pid, target.start_time
            );
            report.rejected.push((target.pid, TargetRejection::Invalid));
            continue;
        }
        let Some(identity) = inspector.identity(target.pid, root) else {
            println!(
                "skip web process PID {}: process is already gone",
                target.pid
            );
            report.rejected.push((target.pid, TargetRejection::Gone));
            continue;
        };
        if identity.start_time != target.start_time
            || !identity.is_descendant
            || !identity.cmdline.contains("WebKitWebProcess")
        {
            println!(
                "refusing web process PID {}: identity changed \
                 (expected start_time {}, descendant true, WebKitWebProcess command line; \
                 observed start_time {}, descendant {}, command line {:?}); not signaling",
                target.pid,
                target.start_time,
                identity.start_time,
                identity.is_descendant,
                identity.cmdline
            );
            report
                .rejected
                .push((target.pid, TargetRejection::IdentityChanged));
            continue;
        }
        if signal(target.pid) {
            println!(
                "signaled web process PID {} (start_time {})",
                target.pid, target.start_time
            );
            report.signaled.push(target.pid);
        } else {
            println!(
                "failed to signal web process PID {}; not retrying",
                target.pid
            );
            report.signal_failed.push(target.pid);
        }
    }
    report
}

fn signal_pid(pid: i32) -> bool {
    Command::new("kill")
        .args(["-9", &pid.to_string()])
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

fn kill_web_process_targets(targets: &[WebKitProcessTarget]) -> SignalReport {
    let root = std::process::id() as i32;
    signal_web_process_targets(targets, root, &ProcfsInspector, signal_pid)
}

/// Internal regression checks for the crash fixture's process targeting.
///
/// This is marked internal in `TESTS`, so the normal 37-test suite does not
/// count it. Run it directly with `--exact` to exercise the targeting rules.
fn process_targeting_regression_checks() {
    struct FakeInspector(Vec<(i32, ProcessIdentity)>);
    impl ProcessInspector for FakeInspector {
        fn identity(&self, pid: i32, _root: i32) -> Option<ProcessIdentity> {
            self.0
                .iter()
                .find(|(candidate, _)| *candidate == pid)
                .map(|(_, identity)| identity.clone())
        }
    }

    fn target(pid: i32, start_time: u64) -> WebKitProcessTarget {
        WebKitProcessTarget {
            pid,
            ppid: 1,
            cmdline: "/usr/libexec/webkitgtk-6.0/WebKitWebProcess ".into(),
            start_time,
        }
    }

    fn identity(start_time: u64, cmdline: &str, is_descendant: bool) -> ProcessIdentity {
        ProcessIdentity {
            start_time,
            cmdline: cmdline.into(),
            is_descendant,
        }
    }

    let web = "/usr/libexec/webkitgtk-6.0/WebKitWebProcess ";

    // One stable target is signaled; a process visible to the inspector but
    // absent from the authoritative snapshot is never signaled.
    let fake = FakeInspector(vec![
        (100, identity(111, web, true)),
        (200, identity(222, web, true)),
    ]);
    let mut signaled = Vec::new();
    let report = signal_web_process_targets(&[target(100, 111)], 42, &fake, |pid| {
        signaled.push(pid);
        true
    });
    assert_eq!(report.signaled, vec![100]);
    assert_eq!(signaled, vec![100]);
    assert!(report.rejected.is_empty());

    // A PID that disappears before the signal is skipped safely.
    let fake = FakeInspector(Vec::new());
    let mut signaled = Vec::new();
    let report = signal_web_process_targets(&[target(100, 111)], 42, &fake, |pid| {
        signaled.push(pid);
        true
    });
    assert!(signaled.is_empty());
    assert!(report.signaled.is_empty());
    assert_eq!(
        report.rejected,
        vec![(100, TargetRejection::Gone)]
    );

    // The same PID with a different start time is a replacement: reject it.
    let fake = FakeInspector(vec![(100, identity(999, web, true))]);
    let mut signaled = Vec::new();
    let report = signal_web_process_targets(&[target(100, 111)], 42, &fake, |pid| {
        signaled.push(pid);
        true
    });
    assert!(signaled.is_empty());
    assert!(report.signaled.is_empty());
    assert_eq!(
        report.rejected,
        vec![(100, TargetRejection::IdentityChanged)]
    );

    // Ownership and command-line identity are checked again immediately
    // before the signal.
    let fake = FakeInspector(vec![
        (101, identity(333, web, false)),
        (102, identity(444, "/bin/bash ", true)),
    ]);
    let mut signaled = Vec::new();
    let report = signal_web_process_targets(
        &[target(101, 333), target(102, 444)],
        42,
        &fake,
        |pid| {
            signaled.push(pid);
            true
        },
    );
    assert!(signaled.is_empty());
    assert_eq!(
        report.rejected,
        vec![
            (101, TargetRejection::IdentityChanged),
            (102, TargetRejection::IdentityChanged)
        ]
    );

    // The whole stable set is still signaled.
    let fake = FakeInspector(vec![
        (100, identity(111, web, true)),
        (101, identity(333, web, true)),
    ]);
    let mut signaled = Vec::new();
    let report = signal_web_process_targets(
        &[target(100, 111), target(101, 333)],
        42,
        &fake,
        |pid| {
            signaled.push(pid);
            true
        },
    );
    assert_eq!(report.signaled, vec![100, 101]);
    assert_eq!(signaled, vec![100, 101]);
    assert!(report.rejected.is_empty());

    // Empty and invalid target sets never signal anything.
    let fake = FakeInspector(Vec::new());
    let mut signaled = Vec::new();
    let report = signal_web_process_targets(&[], 42, &fake, |pid| {
        signaled.push(pid);
        true
    });
    assert_eq!(report, SignalReport::default());
    assert!(signaled.is_empty());

    let report = signal_web_process_targets(
        &[target(0, 123), target(55, 0)],
        42,
        &fake,
        |pid| {
            signaled.push(pid);
            true
        },
    );
    assert!(signaled.is_empty());
    assert!(report.signaled.is_empty());
    assert_eq!(
        report.rejected,
        vec![
            (0, TargetRejection::Invalid),
            (55, TargetRejection::Invalid)
        ]
    );

    // Descendant depth drives the deepest-first order. A missing parent in the
    // table is reported as unknown rather than a guessed depth.
    let tree = vec![
        (1, 0, String::new()),
        (10, 1, String::new()),
        (11, 10, String::new()),
    ];
    assert_eq!(descendant_depth(&tree, 1, 10), Some(1));
    assert_eq!(descendant_depth(&tree, 1, 11), Some(2));
    assert_eq!(descendant_depth(&tree, 1, 99), None);

    // The `/proc/<pid>/stat` parser handles a command name with spaces and
    // reads field 22 (`starttime`) exactly.
    assert_eq!(
        parse_proc_stat_start_time(
            "123 (WebKit WebPro) S 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 987654 999"
        ),
        Some(987654)
    );
    assert_eq!(parse_proc_stat_start_time("not a stat line"), None);
    assert_eq!(parse_proc_stat_start_time("123 (short) S"), None);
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
    let targets = web_process_targets();
    let report = kill_web_process_targets(&targets);
    println!(
        "killed web processes: snapshot={} signaled={} rejected={} failed={} pids={:?}",
        targets.len(),
        report.signaled.len(),
        report.rejected.len(),
        report.signal_failed.len(),
        report.signaled
    );
    report.signaled.len()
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
// D2. Reopening a row that claims a runtime must not invent a crash
// ---------------------------------------------------------------------------

fn reopening_a_stale_active_row_records_the_end_and_reuses_the_profile() {
    let home = Home::create("stale-active");
    let server = Server::start();
    let app = home.create_app("Stale", &server.url("/"));

    // Simulate a previous NEXUS process that exited while this row said
    // `Active`. The embedded runtime did not survive it; the row is the only
    // claim left.
    seed_states(&home, app.id, &[AppState::Launching, AppState::Active]);
    assert_eq!(home.state(app.id), AppState::Active);

    // A genuine restart: the new context must not probe or write a WebKit row
    // it cannot see an embedded runtime for.
    let dir = home.dir.clone();
    drop(home);
    let home = Home::open(dir);
    assert_eq!(
        history_states(&home, app.id),
        vec!["launching", "active"],
        "startup reconciliation wrote a false event"
    );
    assert_eq!(home.state(app.id), AppState::Active);

    // Opening the window must record the end (the runtime is provably absent)
    // and start a new one -- never a `Crashed` it cannot know.
    let window = build_window(&home, &app);
    window.present();
    assert!(
        pump_until(Duration::from_secs(20), || home.state(app.id)
            == AppState::Active),
        "state is {:?}, expected Active",
        home.state(app.id)
    );

    let history = history_states(&home, app.id);
    assert_eq!(
        history,
        vec![
            "launching",
            "active",
            "unloading",
            "unloaded",
            "launching",
            "active"
        ],
        "reopening a stale row wrote an invented event"
    );
    assert!(
        !history.iter().any(|state| state == "crashed"),
        "a missing embedded runtime is not a crash: {history:?}"
    );

    let first = home
        .context
        .webkit_coordinator
        .borrow()
        .current_token(app.id)
        .expect("the reopened runtime has a token");
    assert!(home.context.webkit_coordinator.borrow().is_current(&first));

    window.close();
    assert!(pump_until(Duration::from_secs(10), || home.state(app.id)
        == AppState::Unloaded));
    assert!(home
        .context
        .webkit_coordinator
        .borrow()
        .current_token(app.id)
        .is_none());
    let retained = home
        .context
        .webkit_coordinator
        .borrow()
        .last_known_runtime(app.id)
        .cloned()
        .expect("the terminal close retains the runtime identity");
    assert_eq!(retained.retired_generation, first.generation);
    assert!(
        retained.identity.is_some(),
        "the WebKit runtime identity was not preserved"
    );

    // A second open allocates a strictly newer process-local generation and
    // clears the retained record.
    let window = build_window(&home, &app);
    window.present();
    assert!(pump_until(Duration::from_secs(20), || home.state(app.id)
        == AppState::Active));
    let second = home
        .context
        .webkit_coordinator
        .borrow()
        .current_token(app.id)
        .expect("the second runtime has a token");
    assert!(
        second.generation > first.generation,
        "a new runtime must get a fresh generation"
    );
    assert!(home
        .context
        .webkit_coordinator
        .borrow()
        .last_known_runtime(app.id)
        .is_none());
    window.close();
    assert!(pump_until(Duration::from_secs(10), || home.state(app.id)
        == AppState::Unloaded));
    fs::remove_dir_all(&home.dir).ok();
}

// ---------------------------------------------------------------------------
// D3. Closing the window during recovery ends the attempt explicitly
// ---------------------------------------------------------------------------

fn closing_the_window_during_recovery_records_error_and_retires_the_token() {
    let home = Home::create("recovering-close");
    let hanging = HangingServer::start();
    let app = home.create_app("Hanging", &hanging.url());
    seed_states(
        &home,
        app.id,
        &[AppState::Launching, AppState::Active, AppState::Crashed],
    );

    // `Crashed` + a request recovers into `Recovering`; the hanging load keeps
    // the row there so the close is unambiguous.
    let window = build_window(&home, &app);
    window.present();
    assert!(
        pump_until(Duration::from_secs(10), || home.state(app.id)
            == AppState::Recovering),
        "state is {:?}, expected Recovering",
        home.state(app.id)
    );
    let token = home
        .context
        .webkit_coordinator
        .borrow()
        .current_token(app.id)
        .expect("the recovery has a token");
    assert!(home.context.webkit_coordinator.borrow().is_current(&token));

    window.close();
    assert!(
        pump_until(Duration::from_secs(10), || home.state(app.id)
            == AppState::Error),
        "state after closing during recovery is {:?}, expected Error",
        home.state(app.id)
    );
    assert!(home
        .context
        .webkit_coordinator
        .borrow()
        .current_token(app.id)
        .is_none());
    let retained = home
        .context
        .webkit_coordinator
        .borrow()
        .last_known_runtime(app.id)
        .cloned()
        .expect("the aborted recovery retains the runtime identity");
    assert_eq!(retained.retired_generation, token.generation);
    assert!(retained.identity.is_some());

    assert_eq!(
        history_states(&home, app.id),
        vec!["launching", "active", "crashed", "recovering", "error"],
        "closing during recovery recorded the wrong history"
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

    // `Error` retires the callback token but must not destroy the still-live
    // view or invent a second runtime; the profile identity stays available.
    assert!(home
        .context
        .webkit_coordinator
        .borrow()
        .current_token(app.id)
        .is_none());
    let failed = home
        .context
        .webkit_coordinator
        .borrow()
        .last_known_runtime(app.id)
        .cloned()
        .expect("the failed runtime's identity is retained");
    assert!(failed.identity.is_some());
    assert!(
        find_web_view(&window).is_some(),
        "a load failure must not unload the runtime on its own"
    );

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
    let recovered = home
        .context
        .webkit_coordinator
        .borrow()
        .current_token(app.id)
        .expect("the retried runtime has a token");
    assert!(
        recovered.generation > failed.retired_generation,
        "a retry must not reuse the retired generation"
    );
    window.close();
    fs::remove_dir_all(&home.dir).ok();
}

/// C2: a main-frame navigation failure while the runtime is `Active` must not
/// hide the live view or leave an inert Retry. The banner reloads the same
/// runtime; no second WebView or session is created.
fn a_main_frame_failure_on_a_live_runtime_keeps_the_view_and_recovers() {
    let home = Home::create("live-load-failure");
    let server = Server::start();
    let app = home.create_app("Live", &server.url("/"));

    let window = build_window(&home, &app);
    window.present();
    assert!(
        pump_until(Duration::from_secs(30), || home.state(app.id)
            == AppState::Active),
        "state is {:?}, expected Active",
        home.state(app.id)
    );
    let view = find_web_view(&window).expect("a web view");
    assert!(wait_true(
        &view,
        "location.href.indexOf('127.0.0.1') >= 0",
        Duration::from_secs(30)
    ));
    let token = home
        .context
        .webkit_coordinator
        .borrow()
        .current_token(app.id)
        .expect("the live runtime has a token");

    // `.invalid` never resolves: a main-frame load failure, not a runtime end.
    view.load_uri("http://nexus.invalid/");
    assert!(
        pump_until(Duration::from_secs(20), || find_banner(&window)
            .is_some_and(|banner| banner.is_revealed())),
        "the failure was not shown without hiding the view"
    );
    assert_eq!(home.state(app.id), AppState::Active);
    assert_eq!(
        count_web_views(&window),
        1,
        "a navigation failure must not create a second WebView"
    );
    assert_eq!(
        home.context
            .webkit_coordinator
            .borrow()
            .current_token(app.id),
        Some(token),
        "the live runtime and its generation are unchanged"
    );
    let mut visible = None;
    walk(window.upcast_ref::<gtk::Widget>(), &mut |widget| {
        if let Some(stack) = widget.downcast_ref::<gtk::Stack>() {
            visible = stack.visible_child_name().map(|name| name.to_string());
        }
    });
    assert_eq!(
        visible.as_deref(),
        Some("browser"),
        "the live view stays visible instead of an inert status page"
    );

    let reload = find_button(&window, "Reload").expect("the banner offers Reload");
    reload.emit_clicked();
    assert!(
        pump_until(Duration::from_secs(20), || {
            home.state(app.id) == AppState::Active
                && eval_ok(&find_web_view(&window).expect("view"), "location.href")
                    .starts_with("http://127.0.0.1")
        }),
        "reloading did not return to the registered page, state is {:?}",
        home.state(app.id)
    );
    assert_eq!(
        count_web_views(&window),
        1,
        "recovery must reuse the one runtime"
    );
    assert_eq!(
        home.context
            .webkit_coordinator
            .borrow()
            .current_token(app.id),
        Some(token),
        "recovery is a navigation, not a rebuilt generation"
    );
    let history = history_states(&home, app.id);
    assert!(
        !history
            .iter()
            .any(|state| state == "crashed" || state == "error"),
        "a load failure must not be recorded as an ended runtime: {history:?}"
    );

    window.close();
    fs::remove_dir_all(&home.dir).ok();
}

/// M6-3: a banner from the failed generation must not survive the rebuild that
/// follows a crash. The terminal crash page is distinct, and the recovered
/// runtime starts with ordinary browser presentation.
fn a_fresh_runtime_clears_the_previous_failure_banner() {
    let home = Home::create("stale-banner");
    let server = Server::start();
    let app = home.create_app("Stale banner", &server.url("/"));
    let window = build_window(&home, &app);
    window.present();
    assert!(pump_until(Duration::from_secs(30), || home.state(app.id)
        == AppState::Active));

    let view = find_web_view(&window).expect("a web view");
    view.load_uri("http://nexus.invalid/");
    assert!(
        pump_until(Duration::from_secs(20), || find_banner(&window)
            .is_some_and(|banner| banner.is_revealed())),
        "the navigation failure banner was not shown"
    );

    let _killed = kill_web_processes();
    assert!(
        pump_until(Duration::from_secs(40), || home.state(app.id)
            == AppState::Crashed),
        "the runtime did not reach Crashed, state is {:?}",
        home.state(app.id)
    );
    let recover = find_button(&window, "Recover").expect("the crash page offers Recover");
    recover.emit_clicked();
    assert!(
        pump_until(Duration::from_secs(30), || home.state(app.id)
            == AppState::Active),
        "recovery did not reach Active, state is {:?}",
        home.state(app.id)
    );
    assert!(
        find_banner(&window).is_some_and(|banner| !banner.is_revealed()),
        "a banner from the replaced runtime remained visible"
    );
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
    let crashed_token = home
        .context
        .webkit_coordinator
        .borrow()
        .current_token(app.id)
        .expect("the live runtime has a token");
    let targets = web_process_targets();
    assert!(
        !targets.is_empty(),
        "no WebKitWebProcess found under the test process"
    );
    for target in &targets {
        println!(
            "web process target: pid={} ppid={} start_time={} cmdline={:?}",
            target.pid, target.ppid, target.start_time, target.cmdline
        );
    }

    let report = kill_web_process_targets(&targets);
    println!(
        "killed web processes: snapshot={} signaled={} rejected={} failed={} pids={:?}",
        targets.len(),
        report.signaled.len(),
        report.rejected.len(),
        report.signal_failed.len(),
        report.signaled
    );
    assert!(
        !report.signaled.is_empty(),
        "no WebKitWebProcess was signaled: {report:?}"
    );
    assert!(
        pump_until(Duration::from_secs(40), || home.state(app.id)
            == AppState::Crashed),
        "state after kill is {:?}, expected Crashed",
        home.state(app.id)
    );
    assert!(home
        .context
        .webkit_coordinator
        .borrow()
        .current_token(app.id)
        .is_none());
    assert!(home
        .context
        .webkit_coordinator
        .borrow()
        .last_known_runtime(app.id)
        .is_some_and(|runtime| runtime.identity.is_some()));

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
    // A revived process is not a revived lifecycle: the retired generation's
    // callbacks must leave the row `Crashed`.
    assert_eq!(
        home.state(app.id),
        AppState::Crashed,
        "a callback from the retired runtime mutated the row"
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
    let recovered = home
        .context
        .webkit_coordinator
        .borrow()
        .current_token(app.id)
        .expect("the recovered runtime has a token");
    assert!(
        recovered.generation > crashed_token.generation,
        "recovery must use a fresh generation, not the retired one"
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
// G2. M8.1 reentrancy regressions
// ---------------------------------------------------------------------------
//
// Each test reproduces the callback that re-enters a borrowed cell. Before the
// M8.1 fix the callback panics inside the GTK signal handler, so the panic
// cannot unwind: the whole test process aborts (exit 134). A passing test is
// therefore also proof that the borrow was released before the callback ran.

/// M8-H1: a shutdown closes every tracked window while the close handler
/// removes that same window from the manager.
fn closing_all_windows_closes_each_once_without_reentrant_borrow() {
    let home = Home::create("m81-close-all");
    let server = Server::start();
    let apps: Vec<AppConfig> = (0..2)
        .map(|index| home.create_app(&format!("Close All {index}"), &server.url("/")))
        .collect();

    for app in &apps {
        home.context
            .windows
            .present(app, home.state(app.id), Rc::clone(&home.context));
    }
    for app in &apps {
        assert!(
            pump_until(Duration::from_secs(20), || home.state(app.id)
                == AppState::Active),
            "{} did not become Active: {:?}",
            app.name,
            home.state(app.id)
        );
    }
    assert_eq!(home.context.windows.open_count(), 2);

    // A second handler on each close records that the window is closed once and
    // that the registry can be read from inside the reentrant close path.
    let mut counters = Vec::new();
    for app in &apps {
        let window = toplevel_titled(&app.name).expect("application window");
        let seen = Rc::new(Cell::new(0u32));
        let observed = Rc::new(Cell::new(None::<AppState>));
        {
            let seen = Rc::clone(&seen);
            let observed = Rc::clone(&observed);
            let context = Rc::clone(&home.context);
            let id = app.id;
            window.connect_close_request(move |_| {
                seen.set(seen.get() + 1);
                observed.set(context.registry.borrow().state(id).ok());
                glib::Propagation::Proceed
            });
        }
        counters.push((seen, observed));
    }

    home.context.windows.close_all();

    assert_eq!(
        home.context.windows.open_count(),
        0,
        "the manager did not empty its window map"
    );
    for (seen, observed) in &counters {
        assert_eq!(
            seen.get(),
            1,
            "every tracked window must receive exactly one close"
        );
        assert_eq!(
            observed.get(),
            Some(AppState::Unloaded),
            "the reentrant callback could not read the committed state"
        );
    }

    // A second shutdown must be safe and must not close anything again.
    home.context.windows.close_all();
    assert_eq!(home.context.windows.open_count(), 0);
    for (seen, _) in &counters {
        assert_eq!(seen.get(), 1);
    }

    for app in &apps {
        let history = history_states(&home, app.id);
        assert_eq!(
            &history[history.len() - 2..],
            &["unloading".to_string(), "unloaded".to_string()]
        );
    }
    drop(server);
    fs::remove_dir_all(&home.dir).ok();
}

/// M8-H2: a confirmed deletion refreshes the dashboard, which re-reads the
/// registry while the deletion path would still hold a mutable borrow.
fn deleting_an_application_refreshes_the_live_dashboard_without_reentrant_borrow() {
    let home = Home::create("m81-delete");
    let server = Server::start();
    let app = home.create_app("Delete Me", &server.url("/"));

    let application = adw::Application::builder()
        .application_id("io.github.kaderraji.Nexus.M81Test")
        .build();
    let dashboard = nexus::ui::dashboard::build(&application, Rc::clone(&home.context));
    dashboard.present();
    assert!(home.context.dashboard.borrow().is_some());
    assert_eq!(list_row_count(&dashboard), 1);

    let deleted = Rc::new(Cell::new(false));
    {
        let deleted = Rc::clone(&deleted);
        nexus::ui::dialogs::confirm_delete(
            &dashboard,
            &app.name,
            Rc::clone(&home.context),
            app.id,
            move || deleted.set(true),
        );
    }
    assert!(pump_until(Duration::from_secs(10), || {
        dialog_delete_button().is_some()
    }));
    dialog_delete_button()
        .expect("the delete button of the confirmation dialog")
        .emit_clicked();

    assert!(deleted.get(), "the confirmed deletion was not reported");
    assert!(
        home.context.registry.borrow().require_app(app.id).is_err(),
        "the application row survived the deletion"
    );
    assert_eq!(
        list_row_count(&dashboard),
        0,
        "the dashboard still lists the deleted application"
    );

    // The dialog destroys itself; wait so the next lookup cannot click a stale
    // button, then repeat with a row that does not exist.
    assert!(pump_until(Duration::from_secs(10), || {
        dialog_delete_button().is_none()
    }));
    let failed = Rc::new(Cell::new(false));
    let missing = Uuid::new_v4();
    {
        let failed = Rc::clone(&failed);
        nexus::ui::dialogs::confirm_delete(
            &dashboard,
            "Missing",
            Rc::clone(&home.context),
            missing,
            move || failed.set(true),
        );
    }
    assert!(pump_until(Duration::from_secs(10), || {
        dialog_delete_button().is_some()
    }));
    dialog_delete_button()
        .expect("delete button")
        .emit_clicked();
    assert!(
        !failed.get(),
        "a deletion that removed no rows reported success"
    );
    assert_eq!(list_row_count(&dashboard), 0);

    // A repeated refresh re-enters the registry again and must stay safe.
    home.context.refresh_dashboard();
    home.context.refresh_dashboard();
    assert_eq!(list_row_count(&dashboard), 0);
    assert_eq!(
        history_states(&home, app.id),
        Vec::<String>::new(),
        "the deleted application kept its history"
    );
    drop(server);
    fs::remove_dir_all(&home.dir).ok();
}

/// M8-H3: closing a WebKit application window commits `Unloading → Unloaded`
/// and then refreshes the live dashboard from the close path.
fn closing_a_window_with_a_live_dashboard_records_the_end_without_reentrant_borrow() {
    let home = Home::create("m81-window-close");
    let server = Server::start();
    let app = home.create_app("Close With Dashboard", &server.url("/"));

    let application = adw::Application::builder()
        .application_id("io.github.kaderraji.Nexus.M81Test")
        .build();
    let dashboard = nexus::ui::dashboard::build(&application, Rc::clone(&home.context));
    dashboard.present();
    assert!(home.context.dashboard.borrow().is_some());

    home.context
        .windows
        .present(&app, home.state(app.id), Rc::clone(&home.context));
    assert!(
        pump_until(Duration::from_secs(20), || home.state(app.id)
            == AppState::Active),
        "state did not become Active: {:?}",
        home.state(app.id)
    );

    let window = toplevel_titled(&app.name).expect("application window");
    window.close();

    assert!(
        pump_until(Duration::from_secs(10), || home.state(app.id)
            == AppState::Unloaded),
        "state after close is {:?}",
        home.state(app.id)
    );
    assert_eq!(home.context.windows.open_count(), 0);
    assert_eq!(
        history_states(&home, app.id),
        vec![
            "launching".to_string(),
            "active".to_string(),
            "unloading".to_string(),
            "unloaded".to_string()
        ]
    );
    assert_eq!(
        list_row_count(&dashboard),
        1,
        "the dashboard must still list the unloaded application"
    );

    // The token was retired only by that committed end: a new request starts a
    // fresh runtime generation and reaches Active again.
    home.context
        .windows
        .present(&app, home.state(app.id), Rc::clone(&home.context));
    assert!(
        pump_until(Duration::from_secs(20), || home.state(app.id)
            == AppState::Active),
        "reopening did not reach Active: {:?}",
        home.state(app.id)
    );
    let window = toplevel_titled(&app.name).expect("reopened window");
    window.close();
    assert!(pump_until(Duration::from_secs(10), || home.state(app.id)
        == AppState::Unloaded));
    assert_eq!(history_states(&home, app.id).len(), 8);
    drop(server);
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

// ---------------------------------------------------------------------------
// G4. WebKit download capability (M9)
// ---------------------------------------------------------------------------

fn app_download_dir(home: &Home, app: &AppConfig) -> PathBuf {
    home.context.paths.app_downloads_dir(app.id)
}

fn file_names(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(directory)
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok())
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// True while an incomplete download file exists in `directory`.
///
/// Two names count: the reserved `.part` file and the engine's own
/// `<destination>.wkdownload` file. Both are temporary, and cleanup is only
/// complete when neither is left. A file with any other name is a published
/// download.
fn any_part_file(directory: &Path) -> bool {
    file_names(directory)
        .iter()
        .any(|name| name.ends_with(".part") || name.ends_with(".wkdownload"))
}

fn saved_files(events: &Events) -> Vec<String> {
    events
        .seen
        .borrow()
        .iter()
        .filter_map(|event| match event {
            WebEvent::DownloadSaved { file_name, .. } => Some(file_name.clone()),
            _ => None,
        })
        .collect()
}

fn saved_directories(events: &Events) -> Vec<String> {
    events
        .seen
        .borrow()
        .iter()
        .filter_map(|event| match event {
            WebEvent::DownloadSaved { directory, .. } => Some(directory.clone()),
            _ => None,
        })
        .collect()
}

fn download_failures(events: &Events) -> Vec<String> {
    events
        .seen
        .borrow()
        .iter()
        .filter_map(|event| match event {
            WebEvent::DownloadFailed { message } => Some(message.clone()),
            _ => None,
        })
        .collect()
}

fn assert_safe_download_name(name: &str) {
    assert!(!name.is_empty(), "an empty saved name");
    assert!(
        !name.contains('/') && !name.contains('\\'),
        "a saved name contains a separator: {name:?}"
    );
    assert!(
        !name.chars().any(|character| character.is_control()),
        "a saved name contains a control character: {name:?}"
    );
    assert!(
        !name.starts_with('.') && !name.ends_with('.'),
        "a saved name has a leading or trailing dot: {name:?}"
    );
    assert_eq!(name.trim(), name, "a saved name is not trimmed: {name:?}");
    assert!(
        name.len() <= 180,
        "a saved name is {} bytes: {name:?}",
        name.len()
    );
}

// A. success ----------------------------------------------------------------

fn a_successful_download_saves_exact_bytes_in_the_application_directory() {
    let home = Home::create("download-success");
    let server = Server::start();
    let app = home.create_app("Download", &server.url("/"));
    let (runtime, events) = open_runtime(&home, &app, &server.url("/"));
    assert!(pump_until(Duration::from_secs(20), || events.loaded()));

    let directory = app_download_dir(&home, &app);
    runtime.load(&server.url("/slow/0")).unwrap();
    assert!(
        pump_until(Duration::from_secs(20), || any_part_file(&directory)),
        "no .part file appeared during the download"
    );
    assert!(
        !directory.join("report.txt").exists(),
        "the final file was visible before the download finished"
    );
    assert!(
        pump_until(Duration::from_secs(30), || !saved_files(&events).is_empty()),
        "no DownloadSaved event; failures={:?} files={:?}",
        download_failures(&events),
        file_names(&directory)
    );

    assert_eq!(saved_files(&events), vec!["report.txt".to_string()]);
    assert_eq!(
        fs::read(directory.join("report.txt")).unwrap(),
        attachment_body(0).as_bytes()
    );
    assert_eq!(file_names(&directory), vec!["report.txt".to_string()]);
    assert!(!any_part_file(&directory), "a .part file was left behind");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&directory).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700, "the download directory must be owner-only");
    }

    println!("DOWNLOAD saved=report.txt dir={}", directory.display());
    drop(runtime);
    fs::remove_dir_all(&home.dir).ok();
}

// B. sanitisation -----------------------------------------------------------

fn b_sanitised_filenames_stay_inside_the_application_directory() {
    let home = Home::create("download-names");
    let server = Server::start();
    let app = home.create_app("Names", &server.url("/"));
    let (runtime, events) = open_runtime(&home, &app, &server.url("/"));
    assert!(pump_until(Duration::from_secs(20), || events.loaded()));
    let directory = app_download_dir(&home, &app);

    for index in 0..12u32 {
        let before = saved_files(&events).len();
        runtime
            .load(&server.url(&format!("/attachment/{index}")))
            .unwrap();
        assert!(
            pump_until(Duration::from_secs(20), || saved_files(&events).len()
                > before),
            "no saved file for attachment case {index}"
        );
        let name = saved_files(&events).pop().expect("a saved name");
        assert_safe_download_name(&name);
        println!(
            "DOWNLOAD case={index} suggested={:?} saved={name:?}",
            attachment_filename(index as usize)
        );
        assert!(
            directory.join(&name).exists(),
            "case {index} was not saved inside the application directory"
        );
        assert_eq!(
            fs::read(directory.join(&name)).unwrap(),
            attachment_body(index as usize).as_bytes(),
            "case {index} saved the wrong bytes"
        );
        assert_eq!(
            file_names(&directory).len() as u32,
            index + 1,
            "case {index} left an unexpected file behind"
        );
    }

    for name in file_names(&directory) {
        assert_safe_download_name(&name);
    }
    drop(runtime);
    fs::remove_dir_all(&home.dir).ok();
}

// C. collision and exclusive creation ---------------------------------------

fn c_collisions_never_overwrite_and_concurrent_names_stay_distinct() {
    let home = Home::create("download-collision");
    let server = Server::start();
    let app = home.create_app("Collision", &server.url("/"));
    let (runtime, events) = open_runtime(&home, &app, &server.url("/"));
    assert!(pump_until(Duration::from_secs(20), || events.loaded()));
    let directory = app_download_dir(&home, &app);

    // The same suggested name twice, one after the other.
    for index in 0..2u32 {
        let before = saved_files(&events).len();
        runtime.load(&server.url("/attachment/0")).unwrap();
        assert!(
            pump_until(Duration::from_secs(20), || saved_files(&events).len()
                > before),
            "download {index} did not finish"
        );
    }
    assert_eq!(
        saved_files(&events),
        vec!["report.txt".to_string(), "report (1).txt".to_string()]
    );
    for name in ["report.txt", "report (1).txt"] {
        assert_eq!(
            fs::read(directory.join(name)).unwrap(),
            attachment_body(0).as_bytes()
        );
    }

    // Two downloads in flight at once, with the same suggested name.
    let before = saved_files(&events).len();
    let script = "for (const i of [12, 13]) {
         const frame = document.createElement('iframe');
         frame.src = '/slow/' + i;
         document.body.appendChild(frame);
       } 1";
    eval_ok(runtime.view(), script);
    assert!(
        pump_until(Duration::from_secs(30), || saved_files(&events).len()
            >= before + 2),
        "concurrent downloads did not both finish: {:?}",
        saved_files(&events)
    );
    let names: Vec<String> = saved_files(&events).into_iter().skip(before).collect();
    assert_eq!(names.len(), 2);
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(
        sorted,
        vec!["same (1).txt".to_string(), "same.txt".to_string()]
    );
    let mut bodies: Vec<Vec<u8>> = names
        .iter()
        .map(|name| fs::read(directory.join(name)).unwrap())
        .collect();
    bodies.sort();
    let mut expected = vec![
        attachment_body(12).into_bytes(),
        attachment_body(13).into_bytes(),
    ];
    expected.sort();
    assert_eq!(
        bodies, expected,
        "a concurrent download overwrote the other"
    );
    assert_eq!(file_names(&directory).len(), 4);

    println!("DOWNLOAD collision names={names:?}");
    drop(runtime);
    fs::remove_dir_all(&home.dir).ok();
}

// D. temporary files --------------------------------------------------------

fn d_a_failed_transfer_removes_its_partial_file() {
    let home = Home::create("download-broken");
    let server = Server::start();
    let app = home.create_app("Broken", &server.url("/"));
    let (runtime, events) = open_runtime(&home, &app, &server.url("/"));
    assert!(pump_until(Duration::from_secs(20), || events.loaded()));
    let directory = app_download_dir(&home, &app);

    runtime.load(&server.url("/broken/0")).unwrap();
    assert!(
        pump_until(Duration::from_secs(20), || !download_failures(&events)
            .is_empty()),
        "a broken transfer was not reported; saved={:?} files={:?}",
        saved_files(&events),
        file_names(&directory)
    );
    let failure = download_failures(&events).remove(0);
    assert!(
        failure.contains("incomplete"),
        "a truncated body was not reported as incomplete: {failure}"
    );
    assert!(
        saved_files(&events).is_empty(),
        "a broken transfer was saved"
    );
    // The failure is reported before cleanup finishes; wait for the result
    // instead of checking the directory immediately.
    assert!(
        pump_until(Duration::from_secs(20), || !any_part_file(&directory)),
        "the failure cleanup left a .part file: {:?}",
        file_names(&directory)
    );
    assert!(
        file_names(&directory).is_empty(),
        "a broken transfer left output: {:?}",
        file_names(&directory)
    );

    println!("DOWNLOAD broken message={failure:?}");
    drop(runtime);
    fs::remove_dir_all(&home.dir).ok();
}

fn d_stale_partial_files_are_never_published() {
    let home = Home::create("download-part");
    let server = Server::start();
    let app = home.create_app("Partial", &server.url("/"));
    let (runtime, events) = open_runtime(&home, &app, &server.url("/"));
    assert!(pump_until(Duration::from_secs(20), || events.loaded()));
    let directory = app_download_dir(&home, &app);

    // A stale .part file from an imagined crash: it must never be published
    // and must not be treated as a finished download. NEXUS does not own it,
    // so it is left in place; the next download takes the next free name.
    fs::create_dir_all(&directory).unwrap();
    fs::write(directory.join("report.txt.part"), b"stale").unwrap();

    runtime.load(&server.url("/attachment/0")).unwrap();
    assert!(
        pump_until(Duration::from_secs(20), || !saved_files(&events).is_empty()),
        "the download was not saved; failures={:?}",
        download_failures(&events)
    );
    assert_eq!(saved_files(&events).pop().unwrap(), "report (1).txt");
    assert!(
        !directory.join("report.txt").exists(),
        "a stale .part file was published"
    );
    assert_eq!(
        fs::read(directory.join("report.txt.part")).unwrap(),
        b"stale",
        "a stale .part file was changed"
    );
    assert_eq!(
        fs::read(directory.join("report (1).txt")).unwrap(),
        attachment_body(0).as_bytes()
    );

    println!("DOWNLOAD partial dir={:?}", file_names(&directory));
    drop(runtime);
    fs::remove_dir_all(&home.dir).ok();
}

// E. cancellation -----------------------------------------------------------

fn e_closing_the_window_cancels_an_in_flight_download() {
    let home = Home::create("download-close");
    let server = Server::start();
    let app = home.create_app("Close Download", &server.url("/"));
    let window = build_window(&home, &app);
    window.present();
    let view = find_web_view(&window).expect("a web view");
    assert!(pump_until(Duration::from_secs(20), || {
        view.uri()
            .map(|uri| uri.starts_with("http"))
            .unwrap_or(false)
            && !view.is_loading()
    }));
    let directory = app_download_dir(&home, &app);

    view.load_uri(&server.url("/stream/0"));
    assert!(
        pump_until(Duration::from_secs(20), || any_part_file(&directory)),
        "the slow download did not write a .part file"
    );

    let started = Instant::now();
    window.close();
    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_secs(5),
        "window close was blocked for {elapsed:?}"
    );
    assert_eq!(home.state(app.id), AppState::Unloaded);
    // Closing the window only requests cancellation. Cleanup finishes when the
    // engine reports the end of the download, so wait for that result and then
    // check the directory. The check is on the filesystem, not on a request.
    assert!(
        pump_until(Duration::from_secs(20), || !any_part_file(&directory)),
        ".part file left after close: {:?}",
        file_names(&directory)
    );
    assert!(
        !directory.join("report.txt").exists(),
        "a cancelled download was published"
    );
    assert!(
        file_names(&directory).is_empty(),
        "a cancelled download left output: {:?}",
        file_names(&directory)
    );
    println!("DOWNLOAD close elapsed_ms={}", elapsed.as_millis());
    fs::remove_dir_all(&home.dir).ok();
}

fn e_shutdown_cancels_an_in_flight_download() {
    let home = Home::create("download-shutdown");
    let server = Server::start();
    let app = home.create_app("Shutdown Download", &server.url("/"));
    home.context
        .windows
        .present(&app, AppState::Installed, Rc::clone(&home.context));
    let window = toplevel_titled("Shutdown Download").expect("the application window");
    let view = find_web_view(&window).expect("a web view");
    assert!(pump_until(Duration::from_secs(20), || {
        view.uri()
            .map(|uri| uri.starts_with("http"))
            .unwrap_or(false)
            && !view.is_loading()
    }));
    let directory = app_download_dir(&home, &app);

    view.load_uri(&server.url("/stream/0"));
    assert!(
        pump_until(Duration::from_secs(20), || any_part_file(&directory)),
        "the slow download did not write a .part file; uri={:?} loading={} files={:?}",
        view.uri(),
        view.is_loading(),
        file_names(&directory)
    );

    let started = Instant::now();
    home.context.windows.close_all();
    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_secs(5),
        "shutdown was blocked for {elapsed:?}"
    );
    assert_eq!(home.state(app.id), AppState::Unloaded);
    assert!(
        pump_until(Duration::from_secs(20), || !any_part_file(&directory)),
        ".part file left after shutdown: {:?}",
        file_names(&directory)
    );
    assert!(
        !directory.join("report.txt").exists(),
        "a cancelled download was published"
    );
    assert!(
        file_names(&directory).is_empty(),
        "shutdown left output: {:?}",
        file_names(&directory)
    );
    println!("DOWNLOAD shutdown elapsed_ms={}", elapsed.as_millis());
    fs::remove_dir_all(&home.dir).ok();
}

/// M10.6: a cancel that lands while the transfer is finishing must never
/// publish a short or corrupt final file. Either the download completed before
/// the cancel and its exact bytes are present, or it was cancelled and nothing
/// is present. A `.part` file must not survive either way.
fn e_cancellation_racing_with_completion_never_publishes_a_partial_file() {
    for attempt in 0..5 {
        let home = Home::create(&format!("download-race-{attempt}"));
        let server = Server::start();
        let app = home.create_app("Race Download", &server.url("/"));
        let (runtime, events) = open_runtime(&home, &app, &server.url("/"));
        assert!(pump_until(Duration::from_secs(20), || events.loaded()));
        let directory = app_download_dir(&home, &app);

        // Both sides of the race are exercised. Odd attempts cancel at once;
        // even attempts let the small transfer finish first, so the cancel
        // lands on an already published download.
        runtime
            .load(&server.url(&format!("/attachment/{attempt}")))
            .unwrap();
        if attempt % 2 == 0 {
            let _ = pump_until(Duration::from_secs(10), || !saved_files(&events).is_empty());
        }
        drop(runtime);

        assert!(
            pump_until(Duration::from_secs(20), || !any_part_file(&directory)),
            "race attempt {attempt} left a .part file: {:?}",
            file_names(&directory)
        );
        let names = file_names(&directory);
        assert!(
            names.len() <= 1,
            "race attempt {attempt} published more than one file: {names:?}"
        );
        for name in &names {
            assert!(!name.ends_with(".part"), "race left a partial file: {name}");
            assert_eq!(
                fs::read(directory.join(name)).unwrap(),
                attachment_body(attempt).as_bytes(),
                "race attempt {attempt} published an incomplete file: {name}"
            );
        }
        println!("DOWNLOAD race attempt={attempt} names={names:?}");
        fs::remove_dir_all(&home.dir).ok();
    }
}

/// M10.6: cancelling more than once, including during the runtime drop, must
/// not panic, publish twice or leave a temporary file.
fn e_repeated_cancellation_is_safe() {
    let home = Home::create("download-repeat-cancel");
    let server = Server::start();
    let app = home.create_app("Repeat Cancel", &server.url("/"));
    let (runtime, events) = open_runtime(&home, &app, &server.url("/"));
    assert!(pump_until(Duration::from_secs(20), || events.loaded()));
    let directory = app_download_dir(&home, &app);

    runtime.load(&server.url("/stream/0")).unwrap();
    assert!(
        pump_until(Duration::from_secs(20), || any_part_file(&directory)),
        "the slow download did not write a .part file"
    );

    // Three cancel requests: two explicit, then the one from the runtime
    // drop. None of them may panic, publish or leave a file behind.
    runtime.cancel_downloads();
    runtime.cancel_downloads();
    drop(runtime);

    assert!(
        pump_until(Duration::from_secs(20), || !any_part_file(&directory)),
        "repeated cancellation left a .part file: {:?}",
        file_names(&directory)
    );
    assert!(
        file_names(&directory).is_empty(),
        "repeated cancellation published or left output: {:?}",
        file_names(&directory)
    );
    assert!(
        saved_files(&events).is_empty(),
        "a cancelled download was reported as saved"
    );
    println!(
        "DOWNLOAD repeated cancel cleaned dir={:?}",
        file_names(&directory)
    );
    fs::remove_dir_all(&home.dir).ok();
}

// I. download outcome and dashboard state (M10.8) ---------------------------

/// Lifecycle history with the stored reason for each step.
fn history_details(home: &Home, id: Uuid) -> Vec<(String, String)> {
    home.context
        .registry
        .borrow()
        .history(id)
        .unwrap()
        .into_iter()
        .map(|event| {
            (
                event.next_state.as_str().to_string(),
                event.details.unwrap_or_default(),
            )
        })
        .collect()
}

/// Test 1: a start address that is a download completes the launch through the
/// saved file, not through the interrupted navigation.
fn i_a_successful_direct_download_does_not_create_an_error_state() {
    let home = Home::create("outcome-success");
    let server = Server::start();
    let app = home.create_app("Direct", &server.url("/attachment/0"));
    let window = build_window(&home, &app);
    window.present();
    let directory = app_download_dir(&home, &app);

    assert!(
        pump_until(Duration::from_secs(30), || {
            file_names(&directory) == vec!["report.txt".to_string()] && !any_part_file(&directory)
        }),
        "the direct download did not finish; state={:?} files={:?}",
        home.state(app.id),
        file_names(&directory)
    );
    assert_eq!(
        fs::read(directory.join("report.txt")).unwrap(),
        attachment_body(0).as_bytes()
    );
    assert!(pump_until(Duration::from_secs(10), || {
        home.state(app.id) == AppState::Active
    }));

    let details = history_details(&home, app.id);
    assert_eq!(
        details.last().unwrap().0,
        "active",
        "a saved download did not complete the launch: {details:?}"
    );
    assert!(
        details.iter().all(|(state, _)| state != "error"),
        "a successful download recorded an error: {details:?}"
    );
    assert!(
        details.last().unwrap().1.contains("saved a download"),
        "the reason does not name the download: {details:?}"
    );

    let banner = find_banner(&window).expect("a banner");
    assert!(banner.is_revealed(), "the saved-file banner is hidden");
    assert!(
        banner.title().starts_with("Saved report.txt"),
        "unexpected banner: {:?}",
        banner.title()
    );
    println!(
        "OUTCOME success state={:?} details={details:?}",
        home.state(app.id)
    );
    window.close();
    fs::remove_dir_all(&home.dir).ok();
}

/// Test 2: a genuine navigation failure is still an error.
fn i_a_genuine_navigation_failure_is_still_reported() {
    let home = Home::create("outcome-failure");
    // `.invalid` never resolves: a real network failure, with no download
    // involved and no dependence on a local port being closed.
    let app = home.create_app("Genuine", "http://nexus.invalid/");
    let window = build_window(&home, &app);
    window.present();
    let directory = app_download_dir(&home, &app);

    assert!(
        pump_until(Duration::from_secs(30), || home.state(app.id)
            == AppState::Error),
        "a genuine navigation failure was not recorded; history={:?}",
        history_states(&home, app.id)
    );
    let details = history_details(&home, app.id);
    assert_eq!(details.last().unwrap().0, "error");
    assert!(
        details.last().unwrap().1.contains("page failed to load"),
        "the recorded reason is not a page failure: {details:?}"
    );
    assert!(!directory.exists(), "a failed load created a download");
    println!("OUTCOME genuine failure details={details:?}");
    window.close();
    fs::remove_dir_all(&home.dir).ok();
}

/// Test 3: a direct download that fails does not make the launch successful.
fn i_a_failed_direct_download_is_not_a_successful_launch() {
    let home = Home::create("outcome-download-failure");
    let server = Server::start();
    let app = home.create_app("Broken Direct", &server.url("/broken/0"));
    let window = build_window(&home, &app);
    window.present();
    let directory = app_download_dir(&home, &app);

    assert!(
        pump_until(Duration::from_secs(30), || home.state(app.id)
            == AppState::Error),
        "a failed direct download was not recorded as a failure; history={:?}",
        history_states(&home, app.id)
    );
    let details = history_details(&home, app.id);
    assert_eq!(details.last().unwrap().0, "error");
    assert!(
        details.last().unwrap().1.contains("download failed"),
        "the recorded reason does not name the download: {details:?}"
    );
    assert!(
        details.iter().all(|(state, _)| state != "active"),
        "a failed download recorded an active launch: {details:?}"
    );
    assert!(
        pump_until(Duration::from_secs(20), || !any_part_file(&directory)),
        "a failed direct download left a partial file: {:?}",
        file_names(&directory)
    );
    assert!(
        file_names(&directory).is_empty(),
        "a failed direct download published a file: {:?}",
        file_names(&directory)
    );
    let banner = find_banner(&window).expect("a banner");
    assert!(banner.title().starts_with("Download failed:"));
    println!("OUTCOME failed download details={details:?}");
    window.close();
    fs::remove_dir_all(&home.dir).ok();
}

/// Test 4: a cancelled direct download is not a success and leaves nothing.
fn i_a_cancelled_direct_download_is_not_a_success() {
    let home = Home::create("outcome-cancelled");
    let server = Server::start();
    let app = home.create_app("Cancelled Direct", &server.url("/stream/0"));
    let window = build_window(&home, &app);
    window.present();
    let directory = app_download_dir(&home, &app);
    assert!(
        pump_until(Duration::from_secs(30), || any_part_file(&directory)),
        "the slow direct download did not start"
    );

    window.close();
    assert!(
        pump_until(Duration::from_secs(20), || !any_part_file(&directory)),
        "cancellation left a partial file: {:?}",
        file_names(&directory)
    );
    assert!(
        file_names(&directory).is_empty(),
        "a cancelled direct download published a file: {:?}",
        file_names(&directory)
    );
    let details = history_details(&home, app.id);
    assert!(
        details.iter().all(|(state, _)| state != "active"),
        "a cancelled download recorded an active launch: {details:?}"
    );
    assert_ne!(home.state(app.id), AppState::Active);
    println!(
        "OUTCOME cancelled state={:?} details={details:?}",
        home.state(app.id)
    );
    fs::remove_dir_all(&home.dir).ok();
}

/// Test 5: an ordinary page keeps the existing launch lifecycle.
fn i_ordinary_page_navigation_keeps_the_existing_lifecycle() {
    let home = Home::create("outcome-page");
    let server = Server::start();
    let app = home.create_app("Page", &server.url("/"));
    let window = build_window(&home, &app);
    window.present();
    let view = find_web_view(&window).expect("a web view");
    assert!(pump_until(Duration::from_secs(20), || home.state(app.id)
        == AppState::Active));
    assert!(pump_until(Duration::from_secs(20), || {
        view.uri()
            .map(|uri| uri.starts_with("http"))
            .unwrap_or(false)
            && !view.is_loading()
    }));
    let details = history_details(&home, app.id);
    assert_eq!(details.last().unwrap().0, "active");
    assert!(
        details.last().unwrap().1.contains("page finished loading"),
        "the ordinary launch reason changed: {details:?}"
    );
    assert!(!app_download_dir(&home, &app).exists());
    println!("OUTCOME page details={details:?}");
    window.close();
    fs::remove_dir_all(&home.dir).ok();
}

/// Test 6: a download outcome from a replaced runtime generation cannot change
/// the state of the newer launch. The adapter sends every observation through
/// this token check, so a delayed event from an old episode is refused here.
fn i_a_stale_download_outcome_cannot_change_a_newer_launch() {
    let home = Home::create("outcome-stale");
    let server = Server::start();
    let app = home.create_app("Stale", &server.url("/attachment/0"));
    let window = build_window(&home, &app);
    window.present();
    let directory = app_download_dir(&home, &app);
    assert!(pump_until(Duration::from_secs(30), || {
        file_names(&directory) == vec!["report.txt".to_string()]
    }));
    let old_token = home
        .context
        .webkit_coordinator
        .borrow()
        .current_token(app.id)
        .expect("the first runtime has a token");
    let old_generation = old_token.generation;

    // End the first episode and start a second one, as reopening the window does.
    window.close();
    assert!(pump_until(Duration::from_secs(20), || home.state(app.id)
        == AppState::Unloaded));
    let window = build_window(&home, &app);
    window.present();
    let new_token = home
        .context
        .webkit_coordinator
        .borrow()
        .current_token(app.id)
        .expect("the second runtime has a token");
    assert!(
        new_token.generation > old_generation,
        "the second launch did not get a newer generation"
    );
    let state_before = home.state(app.id);
    let history_before = history_states(&home, app.id);

    let stale = home.context.webkit_coordinator.borrow().observe(
        &old_token,
        state_before,
        nexus::core::coordinator::Engine::WebKit,
        &nexus::core::coordinator::Observation::DownloadOutcome { saved: false },
    );
    assert!(
        stale.is_err(),
        "a stale download outcome was accepted: {stale:?}"
    );
    assert_eq!(home.state(app.id), state_before);
    assert_eq!(history_states(&home, app.id), history_before);
    println!(
        "OUTCOME stale refused generation={old_generation}->{}",
        new_token.generation
    );
    window.close();
    fs::remove_dir_all(&home.dir).ok();
}

/// Test 7: a completion that races a cancellation is deterministic: either the
/// exact file is published, or nothing is. A partial file is never published and
/// a saved file never becomes an error.
fn i_a_completion_racing_a_cancellation_is_deterministic() {
    for attempt in 0..3 {
        let home = Home::create(&format!("outcome-race-{attempt}"));
        let server = Server::start();
        let app = home.create_app("Race", &server.url("/attachment/0"));
        let window = build_window(&home, &app);
        window.present();
        let directory = app_download_dir(&home, &app);
        // No wait for the transfer: closing now races the publication.
        let _ = pump_until(Duration::from_secs(10), || any_part_file(&directory));
        window.close();

        assert!(
            pump_until(Duration::from_secs(20), || !any_part_file(&directory)),
            "attempt {attempt} left a partial file: {:?}",
            file_names(&directory)
        );
        let names = file_names(&directory);
        assert!(names.len() <= 1, "attempt {attempt} published {names:?}");
        if let Some(name) = names.first() {
            assert_eq!(
                fs::read(directory.join(name)).unwrap(),
                attachment_body(0).as_bytes(),
                "attempt {attempt} published an incomplete file"
            );
        }
        let details = history_details(&home, app.id);
        if names.is_empty() {
            assert!(
                details.iter().all(|(state, _)| state != "active"),
                "attempt {attempt}: a cancelled download recorded an active launch: {details:?}"
            );
        } else {
            assert!(
                details.iter().all(|(state, _)| state != "error"),
                "attempt {attempt}: a published download recorded an error: {details:?}"
            );
        }
        println!(
            "OUTCOME race attempt={attempt} names={names:?} state={:?}",
            home.state(app.id)
        );
        fs::remove_dir_all(&home.dir).ok();
    }
}

// F. failure reporting ------------------------------------------------------

fn f_a_filesystem_failure_is_reported_and_changes_no_lifecycle_state() {
    let home = Home::create("download-failure");
    let server = Server::start();
    let app = home.create_app("Failure", &server.url("/"));
    let window = build_window(&home, &app);
    window.present();
    let view = find_web_view(&window).expect("a web view");
    assert!(pump_until(Duration::from_secs(20), || {
        view.uri()
            .map(|uri| uri.starts_with("http"))
            .unwrap_or(false)
            && !view.is_loading()
    }));
    let banner = find_banner(&window).expect("a banner");

    let state_before = home.state(app.id);
    let token_before = home
        .context
        .webkit_coordinator
        .borrow()
        .current_token(app.id)
        .expect("a live token");
    let history_before = history_states(&home, app.id);

    // The downloads directory exists but cannot be written to.
    let root = home.context.paths.downloads_dir();
    fs::create_dir_all(&root).unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&root, fs::Permissions::from_mode(0o500)).unwrap();

    view.load_uri(&server.url("/attachment/0"));
    let reported = pump_until(Duration::from_secs(20), || {
        banner.title().starts_with("Download failed:")
    });

    // Restore permission before asserting, so a failure still cleans up.
    fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(
        reported,
        "a filesystem failure produced no message; banner={:?} revealed={} state={:?}",
        banner.title(),
        banner.is_revealed(),
        home.state(app.id)
    );
    assert!(banner.is_revealed());
    println!("DOWNLOAD failure message={:?}", banner.title());
    assert!(!app_download_dir(&home, &app).exists());

    assert_eq!(home.state(app.id), state_before);
    assert_eq!(history_states(&home, app.id), history_before);
    let token_after = home
        .context
        .webkit_coordinator
        .borrow()
        .current_token(app.id)
        .expect("the token survived the download failure");
    assert_eq!(token_after.generation, token_before.generation);

    window.close();
    fs::remove_dir_all(&home.dir).ok();
}

fn f_a_symlinked_application_download_directory_is_refused() {
    let home = Home::create("download-symlink");
    let server = Server::start();
    let app = home.create_app("Symlink", &server.url("/"));
    let (runtime, events) = open_runtime(&home, &app, &server.url("/"));
    assert!(pump_until(Duration::from_secs(20), || events.loaded()));

    let outside = home.dir.join("outside");
    fs::create_dir_all(&outside).unwrap();
    let root = home.context.paths.downloads_dir();
    fs::create_dir_all(&root).unwrap();
    let application_dir = app_download_dir(&home, &app);
    std::os::unix::fs::symlink(&outside, &application_dir).unwrap();

    runtime.load(&server.url("/attachment/0")).unwrap();
    assert!(
        pump_until(Duration::from_secs(20), || !download_failures(&events)
            .is_empty()),
        "a symlinked download directory was not refused"
    );
    let message = download_failures(&events).remove(0);
    assert!(
        message.contains("symlink"),
        "unexpected refusal message: {message}"
    );
    assert!(
        file_names(&outside).is_empty(),
        "a download followed a symlink out of the application directory: {:?}",
        file_names(&outside)
    );
    println!("DOWNLOAD symlink refusal={message:?}");
    drop(runtime);
    fs::remove_dir_all(&home.dir).ok();
}

// G. isolation --------------------------------------------------------------

fn g_applications_download_into_separate_directories() {
    let home = Home::create("download-isolation");
    let server = Server::start();
    let first = home.create_app("Isolation A", &server.url("/"));
    let second = home.create_app("Isolation B", &server.url("/"));
    let (runtime_a, events_a) = open_runtime(&home, &first, &server.url("/"));
    let (runtime_b, events_b) = open_runtime(&home, &second, &server.url("/"));
    assert!(pump_until(Duration::from_secs(20), || events_a.loaded()
        && events_b.loaded()));

    runtime_a.load(&server.url("/attachment/0")).unwrap();
    assert!(
        pump_until(Duration::from_secs(20), || !saved_files(&events_a)
            .is_empty()
            || !download_failures(&events_a).is_empty()),
        "application A's download did not finish; failures={:?}",
        download_failures(&events_a)
    );
    assert_eq!(
        download_failures(&events_a),
        Vec::<String>::new(),
        "application A's download failed"
    );
    assert_eq!(saved_files(&events_a), vec!["report.txt".to_string()]);

    // B starts a slow download; closing A must not cancel it. The server holds
    // the response open until the test has a durable "request started" signal,
    // so no transient `.part` file has to be observed. Closing A happens while
    // B's response is still open; the durable DownloadSaved event then proves
    // the download completed after A went away.
    let held = HeldDownload::start();
    runtime_b.load(&held.url(0)).unwrap();
    assert!(
        pump_until(Duration::from_secs(20), || held.is_started()),
        "application B's download request did not start; failures={:?}",
        download_failures(&events_b)
    );
    assert!(
        saved_files(&events_b).is_empty(),
        "application B finished before the held response was released"
    );
    drop(runtime_a);
    held.release();

    assert!(
        pump_until(Duration::from_secs(30), || !saved_files(&events_b)
            .is_empty()
            || !download_failures(&events_b).is_empty()),
        "closing one application cancelled another application's download; failures={:?}",
        download_failures(&events_b)
    );
    assert_eq!(
        download_failures(&events_b),
        Vec::<String>::new(),
        "application B's download failed"
    );
    assert_eq!(saved_files(&events_b), vec!["report.txt".to_string()]);
    let directory_a = app_download_dir(&home, &first);
    let directory_b = app_download_dir(&home, &second);
    assert_ne!(directory_a, directory_b);
    assert!(directory_a.ends_with(first.id.to_string()));
    assert!(directory_b.ends_with(second.id.to_string()));
    assert_eq!(
        saved_directories(&events_a),
        vec![directory_a.display().to_string()],
        "application A's download was misattributed"
    );
    assert_eq!(
        saved_directories(&events_b),
        vec![directory_b.display().to_string()],
        "application B's download was misattributed"
    );
    for directory in [&directory_a, &directory_b] {
        assert_eq!(
            fs::read(directory.join("report.txt")).unwrap(),
            attachment_body(0).as_bytes()
        );
        assert!(
            !any_part_file(directory),
            "a temporary download artifact remains in {}: {:?}",
            directory.display(),
            file_names(directory)
        );
        assert_eq!(
            file_names(directory),
            vec!["report.txt".to_string()],
            "unexpected files remain in {}",
            directory.display()
        );
    }
    println!(
        "DOWNLOAD isolation a={} b={}",
        directory_a.display(),
        directory_b.display()
    );
    drop(runtime_b);
    fs::remove_dir_all(&home.dir).ok();
}

// H. M10.4: response policy for a top-level response the view cannot display.

fn h_a_top_level_response_without_a_disposition_is_downloaded() {
    let home = Home::create("download-undispositioned");
    let server = Server::start();
    let app = home.create_app("Undispositioned", &server.url("/"));
    let (runtime, events) = open_runtime(&home, &app, &server.url("/"));
    assert!(pump_until(Duration::from_secs(20), || events.loaded()));

    let directory = app_download_dir(&home, &app);
    runtime.load(&server.url("/file")).unwrap();
    assert!(
        pump_until(Duration::from_secs(30), || !saved_files(&events).is_empty()
            || !download_failures(&events).is_empty()),
        "no download result; files={:?}",
        file_names(&directory)
    );

    assert_eq!(download_failures(&events), Vec::<String>::new());
    let saved = saved_files(&events);
    assert_eq!(saved.len(), 1, "expected one saved file, got {saved:?}");
    assert_safe_download_name(&saved[0]);
    assert_eq!(
        fs::read(directory.join(&saved[0])).unwrap(),
        UNDISPOSITIONED_BODY.as_bytes()
    );
    assert_eq!(file_names(&directory), saved);
    assert!(!any_part_file(&directory), "a .part file was left behind");
    // WebKit reports the cancelled navigation of a download as `Frame load
    // interrupted`. That is the same report an attachment download already
    // produces; it must not become a different failure.
    for event in events.seen.borrow().iter() {
        if let WebEvent::LoadFailed { message, .. } = event {
            assert!(
                message.contains("interrupted"),
                "an unexpected load failure accompanied the download: {message}"
            );
        }
    }

    println!("DOWNLOAD undispositioned saved={:?}", saved);
    drop(runtime);
    fs::remove_dir_all(&home.dir).ok();
}

fn h_a_displayable_response_still_loads_and_downloads_nothing() {
    let home = Home::create("download-plain");
    let server = Server::start();
    let app = home.create_app("Plain", &server.url("/"));
    let (runtime, events) = open_runtime(&home, &app, &server.url("/"));
    assert!(pump_until(Duration::from_secs(20), || events.loaded()));

    let directory = app_download_dir(&home, &app);
    runtime.load(&server.url("/plain")).unwrap();
    assert!(pump_until(Duration::from_secs(20), || {
        events
            .seen
            .borrow()
            .iter()
            .filter(|event| matches!(event, WebEvent::Loaded { .. }))
            .count()
            >= 2
    }));

    assert!(
        saved_files(&events).is_empty(),
        "a text response was downloaded"
    );
    assert!(!any_part_file(&directory));
    assert!(
        file_names(&directory).is_empty(),
        "the download directory is not empty: {:?}",
        file_names(&directory)
    );

    println!("PLAIN loaded, no download");
    drop(runtime);
    fs::remove_dir_all(&home.dir).ok();
}

// ---------------------------------------------------------------------------
// G3. M9 download falsification probe
// ---------------------------------------------------------------------------
//
// Evidence for the M9 C1 gate only. This probe does not change NEXUS: it builds
// its own ephemeral session and records what WebKit does. It must not go
// through `WebRuntime::open`, whose handler cancels every download.

#[derive(Default)]
struct DownloadProbe {
    started_url: RefCell<String>,
    destination_before: RefCell<Option<String>>,
    destination_after: RefCell<Option<String>>,
    existed_at_start: Cell<bool>,
    finished: Cell<bool>,
    failure: RefCell<Option<String>>,
}

fn download_started_fires_and_the_destination_is_accepted() {
    gtk();
    let dir = unique_dir("download-probe");
    fs::create_dir_all(&dir).unwrap();
    let target = dir.join("probe.bin");
    let server = Server::start();

    let session = webkit6::NetworkSession::new_ephemeral();
    let view = webkit6::WebView::builder()
        .network_session(&session)
        .build();
    let window = gtk::Window::new();
    window.set_default_size(400, 300);
    window.set_child(Some(&view));
    window.present();

    let probe = Rc::new(DownloadProbe::default());
    {
        let probe = Rc::clone(&probe);
        let target = target.clone();
        session.connect_download_started(move |_, download| {
            let url = download
                .request()
                .and_then(|request| request.uri())
                .map(|uri| uri.to_string())
                .unwrap_or_default();
            *probe.started_url.borrow_mut() = url;
            *probe.destination_before.borrow_mut() =
                download.destination().map(|value| value.to_string());

            download.set_destination(target.to_str().expect("utf-8 destination"));
            *probe.destination_after.borrow_mut() =
                download.destination().map(|value| value.to_string());
            probe.existed_at_start.set(target.exists());

            {
                let probe = Rc::clone(&probe);
                download.connect_finished(move |_| probe.finished.set(true));
            }
            {
                let probe = Rc::clone(&probe);
                download.connect_failed(move |_, error| {
                    *probe.failure.borrow_mut() = Some(error.to_string());
                });
            }
        });
    }

    view.load_uri(&server.url("/attachment"));
    assert!(
        pump_until(Duration::from_secs(20), || probe.finished.get()
            || probe.failure.borrow().is_some()),
        "the download did not finish or fail within 20 s"
    );

    let failure = probe.failure.borrow().clone();
    println!(
        "PROBE started_url={:?} destination_before={:?} destination_after={:?} existed_at_start={} finished={} failure={:?}",
        probe.started_url.borrow(),
        probe.destination_before.borrow(),
        probe.destination_after.borrow(),
        probe.existed_at_start.get(),
        probe.finished.get(),
        failure
    );

    assert!(
        !probe.started_url.borrow().is_empty(),
        "download_started did not fire for an attachment response"
    );
    assert!(failure.is_none(), "the download failed: {failure:?}");
    assert!(probe.finished.get(), "the download did not reach finished");
    assert_eq!(
        probe.destination_after.borrow().as_deref(),
        target.to_str(),
        "WebKit did not accept the destination set on the download"
    );
    assert!(
        !probe.existed_at_start.get(),
        "the destination existed before any data was written"
    );
    let written = fs::read(&target).unwrap_or_else(|error| panic!("no downloaded file: {error}"));
    assert_eq!(
        written,
        ATTACHMENT.as_bytes(),
        "the downloaded bytes differ from the served payload"
    );

    window.close();
    fs::remove_dir_all(&dir).ok();
}

const TESTS: [(&str, fn(), bool); 40] = [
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
        "process_targeting_regression_checks",
        process_targeting_regression_checks,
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
        "reopening_a_stale_active_row_records_the_end_and_reuses_the_profile",
        reopening_a_stale_active_row_records_the_end_and_reuses_the_profile,
        false,
    ),
    (
        "closing_the_window_during_recovery_records_error_and_retires_the_token",
        closing_the_window_during_recovery_records_error_and_retires_the_token,
        false,
    ),
    (
        "a_network_failure_is_recorded_and_retry_recovers_after_the_url_is_fixed",
        a_network_failure_is_recorded_and_retry_recovers_after_the_url_is_fixed,
        false,
    ),
    (
        "a_main_frame_failure_on_a_live_runtime_keeps_the_view_and_recovers",
        a_main_frame_failure_on_a_live_runtime_keeps_the_view_and_recovers,
        false,
    ),
    (
        "a_crashed_web_process_is_detected_and_recovered_without_losing_the_profile",
        a_crashed_web_process_is_detected_and_recovered_without_losing_the_profile,
        false,
    ),
    (
        "a_fresh_runtime_clears_the_previous_failure_banner",
        a_fresh_runtime_clears_the_previous_failure_banner,
        false,
    ),
    (
        "navigation_to_a_local_file_is_refused",
        navigation_to_a_local_file_is_refused,
        false,
    ),
    (
        "closing_all_windows_closes_each_once_without_reentrant_borrow",
        closing_all_windows_closes_each_once_without_reentrant_borrow,
        false,
    ),
    (
        "deleting_an_application_refreshes_the_live_dashboard_without_reentrant_borrow",
        deleting_an_application_refreshes_the_live_dashboard_without_reentrant_borrow,
        false,
    ),
    (
        "closing_a_window_with_a_live_dashboard_records_the_end_without_reentrant_borrow",
        closing_a_window_with_a_live_dashboard_records_the_end_without_reentrant_borrow,
        false,
    ),
    (
        "download_started_fires_and_the_destination_is_accepted",
        download_started_fires_and_the_destination_is_accepted,
        false,
    ),
    (
        "a_successful_download_saves_exact_bytes_in_the_application_directory",
        a_successful_download_saves_exact_bytes_in_the_application_directory,
        false,
    ),
    (
        "b_sanitised_filenames_stay_inside_the_application_directory",
        b_sanitised_filenames_stay_inside_the_application_directory,
        false,
    ),
    (
        "c_collisions_never_overwrite_and_concurrent_names_stay_distinct",
        c_collisions_never_overwrite_and_concurrent_names_stay_distinct,
        false,
    ),
    (
        "d_a_failed_transfer_removes_its_partial_file",
        d_a_failed_transfer_removes_its_partial_file,
        false,
    ),
    (
        "d_stale_partial_files_are_never_published",
        d_stale_partial_files_are_never_published,
        false,
    ),
    (
        "e_closing_the_window_cancels_an_in_flight_download",
        e_closing_the_window_cancels_an_in_flight_download,
        false,
    ),
    (
        "e_shutdown_cancels_an_in_flight_download",
        e_shutdown_cancels_an_in_flight_download,
        false,
    ),
    (
        "e_cancellation_racing_with_completion_never_publishes_a_partial_file",
        e_cancellation_racing_with_completion_never_publishes_a_partial_file,
        false,
    ),
    (
        "e_repeated_cancellation_is_safe",
        e_repeated_cancellation_is_safe,
        false,
    ),
    (
        "i_a_successful_direct_download_does_not_create_an_error_state",
        i_a_successful_direct_download_does_not_create_an_error_state,
        false,
    ),
    (
        "i_a_genuine_navigation_failure_is_still_reported",
        i_a_genuine_navigation_failure_is_still_reported,
        false,
    ),
    (
        "i_a_failed_direct_download_is_not_a_successful_launch",
        i_a_failed_direct_download_is_not_a_successful_launch,
        false,
    ),
    (
        "i_a_cancelled_direct_download_is_not_a_success",
        i_a_cancelled_direct_download_is_not_a_success,
        false,
    ),
    (
        "i_ordinary_page_navigation_keeps_the_existing_lifecycle",
        i_ordinary_page_navigation_keeps_the_existing_lifecycle,
        false,
    ),
    (
        "i_a_stale_download_outcome_cannot_change_a_newer_launch",
        i_a_stale_download_outcome_cannot_change_a_newer_launch,
        false,
    ),
    (
        "i_a_completion_racing_a_cancellation_is_deterministic",
        i_a_completion_racing_a_cancellation_is_deterministic,
        false,
    ),
    (
        "f_a_filesystem_failure_is_reported_and_changes_no_lifecycle_state",
        f_a_filesystem_failure_is_reported_and_changes_no_lifecycle_state,
        false,
    ),
    (
        "f_a_symlinked_application_download_directory_is_refused",
        f_a_symlinked_application_download_directory_is_refused,
        false,
    ),
    (
        "g_applications_download_into_separate_directories",
        g_applications_download_into_separate_directories,
        false,
    ),
    (
        "h_a_top_level_response_without_a_disposition_is_downloaded",
        h_a_top_level_response_without_a_disposition_is_downloaded,
        false,
    ),
    (
        "h_a_displayable_response_still_loads_and_downloads_nothing",
        h_a_displayable_response_still_loads_and_downloads_nothing,
        false,
    ),
    (
        "measure_runtime_memory_and_launch_cost",
        measure_runtime_memory_and_launch_cost,
        false,
    ),
];

fn main() {
    // Optional tracing for a flaky run: `NEXUS_TEST_TRACE=1 RUST_LOG=nexus=info`.
    // Without the variable the suite stays as silent as before.
    if std::env::var_os("NEXUS_TEST_TRACE").is_some() {
        let _ = tracing_subscriber::fmt()
            .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
            .with_writer(std::io::stderr)
            .try_init();
    }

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
