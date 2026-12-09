//! Disposable Phase 0.5 benchmark harness — NOT the NEXUS application.
//!
//! Creates N native GTK4 windows, each hosting one WebKitGTK 6 WebView with an
//! independent website-data store, loads one URL per view, records load outcome
//! and timing, then shuts down cleanly.
//!
//! Deliberately absent: dashboard, app registry, scheduler, installer, final UI.
//!
//! Threading: everything runs on the GLib main context. No Tokio, no threads,
//! no `unsafe`. WebKit objects never leave the main thread.

use gtk::prelude::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;
use webkit6::prelude::*;

struct Recorder {
    label: String,
    urls: Vec<String>,
    started: HashMap<String, Instant>,
    finished_ms: HashMap<String, f64>,
    failed: HashMap<String, String>,
}

impl Recorder {
    fn new(label: String, urls: Vec<String>) -> Self {
        Self {
            label,
            urls,
            started: HashMap::new(),
            finished_ms: HashMap::new(),
            failed: HashMap::new(),
        }
    }

    fn write_json(&self, path: &str) {
        let mut loads = serde_json::Map::new();
        for url in &self.urls {
            let mut entry = serde_json::Map::new();
            entry.insert(
                "load_ms".into(),
                match self.finished_ms.get(url) {
                    Some(ms) => serde_json::json!(ms),
                    None => serde_json::Value::Null,
                },
            );
            entry.insert(
                "failed".into(),
                match self.failed.get(url) {
                    Some(e) => serde_json::json!(e),
                    None => serde_json::Value::Null,
                },
            );
            loads.insert(url.clone(), serde_json::Value::Object(entry));
        }
        let doc = serde_json::json!({
            "label": self.label,
            "engine": "WebKitGTK-6.0",
            "host": "rust-gtk4",
            "pid": std::process::id(),
            "urls": self.urls,
            "loads": loads,
        });
        match std::fs::write(path, serde_json::to_string_pretty(&doc).unwrap_or_default()) {
            Ok(_) => eprintln!("harness: wrote {path}"),
            Err(e) => eprintln!("harness: could not write {path}: {e}"),
        }
    }
}

struct Args {
    urls: Vec<String>,
    profile_root: String,
    json: String,
    hold: u32,
    label: String,
    /// If set, terminate every WebProcess this many seconds after start (unload test).
    terminate_after: Option<u32>,
    /// If set, reload every view this many seconds after the terminate step.
    reload_after: Option<u32>,
}

fn parse_args() -> Args {
    let argv: Vec<String> = std::env::args().collect();
    let mut a = Args {
        urls: Vec::new(),
        profile_root: "/tmp/nexus-harness-profiles".to_string(),
        json: "harness-loads.json".to_string(),
        hold: 60,
        label: "harness".to_string(),
        terminate_after: None,
        reload_after: None,
    };
    let mut i = 1;
    while i < argv.len() {
        match argv[i].as_str() {
            "--urls" => {
                i += 1;
                while i < argv.len() && !argv[i].starts_with("--") {
                    a.urls.push(argv[i].clone());
                    i += 1;
                }
                continue;
            }
            "--profile-root" => {
                i += 1;
                if i < argv.len() {
                    a.profile_root = argv[i].clone();
                }
            }
            "--json" => {
                i += 1;
                if i < argv.len() {
                    a.json = argv[i].clone();
                }
            }
            "--hold" => {
                i += 1;
                if i < argv.len() {
                    a.hold = argv[i].parse().unwrap_or(60);
                }
            }
            "--label" => {
                i += 1;
                if i < argv.len() {
                    a.label = argv[i].clone();
                }
            }
            "--terminate-after" => {
                i += 1;
                if i < argv.len() {
                    a.terminate_after = argv[i].parse().ok();
                }
            }
            "--reload-after" => {
                i += 1;
                if i < argv.len() {
                    a.reload_after = argv[i].parse().ok();
                }
            }
            _ => {}
        }
        i += 1;
    }
    a
}

fn main() -> glib::ExitCode {
    let args = parse_args();
    if args.urls.is_empty() {
        eprintln!("usage: harness --urls URL... [--profile-root DIR] [--json OUT] [--hold SECS] [--label NAME]");
        return glib::ExitCode::FAILURE;
    }

    gtk::init().expect("harness: GTK4 init failed");
    let main_loop = glib::MainLoop::new(None, false);
    eprintln!(
        "harness: pid={} gtk={}.{}.{}",
        std::process::id(),
        gtk::major_version(),
        gtk::minor_version(),
        gtk::micro_version()
    );

    let recorder = Rc::new(RefCell::new(Recorder::new(
        args.label.clone(),
        args.urls.clone(),
    )));
    let views: Rc<RefCell<Vec<webkit6::WebView>>> = Rc::new(RefCell::new(Vec::new()));

    for (idx, url) in args.urls.iter().enumerate() {
        // Independent website-data store per view: separate cookies, localStorage,
        // IndexedDB, service-worker registrations and caches. NOT ephemeral.
        let data_dir = format!("{}/app-{idx}/data", args.profile_root);
        let cache_dir = format!("{}/app-{idx}/cache", args.profile_root);
        let _ = std::fs::create_dir_all(&data_dir);
        let _ = std::fs::create_dir_all(&cache_dir);

        // In WebKitGTK 6 the isolation unit is the NetworkSession: one session
        // per application gives separate cookies, storage and caches.
        let session = webkit6::NetworkSession::builder()
            .data_directory(&data_dir)
            .cache_directory(&cache_dir)
            .is_ephemeral(false)
            .build();

        let window = gtk::Window::new();
        window.set_default_size(1200, 800);
        window.set_title(Some(&format!("NEXUS Phase 0.5 harness — {url}")));

        let view = webkit6::WebView::builder().network_session(&session).build();
        window.set_child(Some(&view));
        window.present();

        recorder
            .borrow_mut()
            .started
            .insert(url.clone(), Instant::now());

        {
            let rec = recorder.clone();
            let url_c = url.clone();
            view.connect_load_changed(move |_view, event| {
                if event == webkit6::LoadEvent::Finished {
                    let elapsed = {
                        let r = rec.borrow();
                        r.started
                            .get(&url_c)
                            .map(|t0| t0.elapsed().as_secs_f64() * 1000.0)
                    };
                    if let Some(ms) = elapsed {
                        let mut r = rec.borrow_mut();
                        if !r.finished_ms.contains_key(&url_c) {
                            r.finished_ms.insert(url_c.clone(), ms);
                        }
                    }
                }
            });
        }
        {
            let rec = recorder.clone();
            let url_c = url.clone();
            view.connect_load_failed(move |_view, _event, _uri, error| {
                rec.borrow_mut().failed.insert(url_c.clone(), error.to_string());
                false
            });
        }

        view.load_uri(url);
        views.borrow_mut().push(view.clone());
    }

    // --- unload experiment: terminate every WebProcess, then optionally reload ---
    if let Some(t) = args.terminate_after {
        let vs = views.clone();
        glib::timeout_add_seconds_local_once(t, move || {
            let n = vs.borrow().len();
            for v in vs.borrow().iter() {
                v.terminate_web_process();
            }
            eprintln!("harness: TERMINATED {n} web process(es) at t+{t}s");
        });
        if let Some(rt) = args.reload_after {
            let vs2 = views.clone();
            let urls2 = args.urls.clone();
            glib::timeout_add_seconds_local_once(t + rt, move || {
                for (i, v) in vs2.borrow().iter().enumerate() {
                    if let Some(u) = urls2.get(i) {
                        v.load_uri(u);
                    }
                }
                eprintln!("harness: RELOADED {} view(s) at t+{}s", urls2.len(), t + rt);
            });
        }
    }

    // Clean shutdown: report, then end the GTK main loop.
    {
        let rec = recorder.clone();
        let out = args.json.clone();
        let l = main_loop.clone();
        glib::timeout_add_seconds_local_once(args.hold, move || {
            rec.borrow().write_json(&out);
            l.quit();
        });
    }

    main_loop.run();
    recorder.borrow().write_json(&args.json);
    glib::ExitCode::SUCCESS
}
