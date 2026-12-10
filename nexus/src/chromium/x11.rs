//! X11 window attribution for externally managed Chromium windows.
//!
//! ## Why this talks to `xwininfo`/`xprop` instead of binding Xlib
//!
//! Xlib's error handling is process-global: a `BadWindow` from a property query
//! on a window that closed between two calls reaches the default handler, which
//! terminates the process. GTK already owns that handler for its own display, so
//! a second raw Xlib connection inside the GTK process would risk killing NEXUS
//! on a normal race. The queries therefore run in short-lived helper processes,
//! whose failures are contained: a window that disappears mid-query produces a
//! non-zero exit status for that one query, nothing more.
//!
//! The consequence is a documented dependency on `x11-utils`
//! (`xwininfo`/`xprop`), which is present on every desktop install and on this
//! host. Both tools are always invoked with an argument vector — never a shell —
//! and with a deadline.
//!
//! ## Attribution chain
//!
//! ```text
//! NEXUS application → profile UUID → <profiles>/<uuid>/chromium
//!   → --user-data-dir marker in /proc/<pid>/cmdline → browser main process
//!   → _NET_WM_PID on an X11 window → managed browser window
//! ```
//!
//! `WM_CLASS` alone is not unique (two applications run the same browser), and
//! `_NET_WM_PID` alone proves only which process drew the window. Both are used
//! only *after* the PID has been matched to the expected profile marker.

use std::ffi::OsString;
use std::path::Path;

use crate::chromium::exec;
use crate::chromium::Brand;

/// Hard cap on the windows inspected per scan, so a pathological window tree
/// cannot turn into an unbounded number of subprocesses.
const MAX_WINDOWS: usize = 64;

/// A window as seen on the X11 display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowInfo {
    pub id: u64,
    /// `_NET_WM_PID`; `None` when the client did not set it.
    pub pid: Option<u32>,
    /// `WM_CLASS` class component (for example `Google-chrome`).
    pub class: Option<String>,
    /// First `_NET_WM_WINDOW_TYPE` atom, when the client set one.
    pub window_type: Option<String>,
    pub width: u32,
    pub height: u32,
}

impl WindowInfo {
    /// A normal, sizable application window.
    ///
    /// Chromium sets `_NET_WM_WINDOW_TYPE_NORMAL` on its app windows and leaves
    /// helper windows (the 10×10 InputOnly window each browser keeps) without a
    /// type. A version that omitted the type falls back to a size test, which
    /// still excludes the helpers.
    pub fn is_app_window(&self) -> bool {
        match self.window_type.as_deref() {
            Some(kind) => kind == "_NET_WM_WINDOW_TYPE_NORMAL",
            None => self.width >= 100 && self.height >= 100,
        }
    }

    /// True when the window class names `brand`'s browser.
    pub fn matches_brand(&self, brand: Brand) -> bool {
        match &self.class {
            Some(class) => class.eq_ignore_ascii_case(brand.window_class()),
            // Without a class, the PID match is what identifies the window.
            None => true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum X11Error {
    #[error(
        "no X11 display is available (DISPLAY is not set); Chromium window attribution \
         requires X11/XWayland and is not supported on native Wayland"
    )]
    NoDisplay,

    #[error("cannot run '{tool}': {detail}")]
    Tool { tool: String, detail: String },

    #[error("'{tool}' failed: {status}")]
    Failed { tool: &'static str, status: String },
}

/// True when the process has an X display to query.
pub fn is_available() -> bool {
    std::env::var_os("DISPLAY").is_some()
}

/// Every window on the display, with its PID, class, type and geometry.
///
/// Windows that belong to other applications are included: the caller filters
/// by PID. Unreadable windows are skipped, and a window that vanished between
/// the tree walk and the property query is simply absent from the result.
pub fn list_windows() -> Result<Vec<WindowInfo>, X11Error> {
    if !is_available() {
        return Err(X11Error::NoDisplay);
    }

    let tree = run_tool(Path::new("xwininfo"), &["-root", "-tree"])?;
    let mut windows = Vec::new();
    for (id, class, width, height) in parse_tree(&tree) {
        if windows.len() >= MAX_WINDOWS {
            break;
        }
        let properties = match run_tool(
            Path::new("xprop"),
            &[
                "-id",
                &format!("0x{id:x}"),
                "_NET_WM_PID",
                "WM_CLASS",
                "_NET_WM_WINDOW_TYPE",
            ],
        ) {
            Ok(properties) => properties,
            // The window closed while it was being inspected: it is not a
            // window any more, and the next scan will not see it either.
            Err(_) => continue,
        };
        let (pid, class_from_properties, window_type) = parse_properties(&properties);
        windows.push(WindowInfo {
            id,
            pid,
            class: class_from_properties.or(class),
            window_type,
            width,
            height,
        });
    }
    Ok(windows)
}

/// The managed application windows of `pid` that belong to `brand`.
pub fn app_windows_of(pid: u32, brand: Brand) -> Result<Vec<WindowInfo>, X11Error> {
    Ok(list_windows()?
        .into_iter()
        .filter(|window| {
            window.pid == Some(pid) && window.is_app_window() && window.matches_brand(brand)
        })
        .collect())
}

fn run_tool(tool: &Path, args: &[&str]) -> Result<String, X11Error> {
    let arguments: Vec<OsString> = args.iter().map(|arg| OsString::from(*arg)).collect();
    let output =
        exec::run(tool, &arguments, exec::TOOL_TIMEOUT).map_err(|error| X11Error::Tool {
            tool: tool.display().to_string(),
            detail: error.to_string(),
        })?;
    if !output.success() {
        return Err(X11Error::Failed {
            tool: match tool.file_name().and_then(|name| name.to_str()) {
                Some("xwininfo") => "xwininfo",
                Some("xprop") => "xprop",
                _ => "x11-query",
            },
            status: output.status.to_string(),
        });
    }
    Ok(output.stdout)
}

/// Parses `xwininfo -root -tree` output into `(id, class, width, height)`.
///
/// One real line looks like:
///
/// ```text
///      0x200002 "127.0.0.1": ("127.0.0.1" "Google-chrome")  1050x980+10+10  +10+10
/// ```
///
/// Children are indented further; the parser does not depend on the depth, so a
/// window manager's frame is skipped when it carries no class and its child is
/// still found.
pub fn parse_tree(text: &str) -> Vec<(u64, Option<String>, u32, u32)> {
    let mut windows = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        let Some(id) = trimmed
            .split_whitespace()
            .next()
            .and_then(|token| token.strip_prefix("0x"))
            .and_then(|hex| u64::from_str_radix(hex, 16).ok())
        else {
            continue;
        };

        let class = trimmed
            .find('(')
            .and_then(|open| {
                trimmed[open..]
                    .find(')')
                    .map(|close| &trimmed[open + 1..open + close])
            })
            .and_then(|inside| {
                inside
                    .rsplit('"')
                    .nth(1)
                    .filter(|name| !name.trim().is_empty())
                    .map(|name| name.trim().to_string())
            });

        let (width, height) = trimmed
            .split_whitespace()
            .find_map(parse_geometry)
            .unwrap_or((0, 0));

        windows.push((id, class, width, height));
    }
    windows
}

/// Parses `1050x980+10+10` (also with negative offsets, e.g. `1x1+-100+-100`).
fn parse_geometry(token: &str) -> Option<(u32, u32)> {
    let (width, rest) = token.split_once('x')?;
    let width: u32 = width.parse().ok()?;
    let height_text: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    let height: u32 = height_text.parse().ok()?;
    if !rest[height_text.len()..].starts_with('+') {
        return None;
    }
    Some((width, height))
}

/// Parses the three properties `list_windows` asks `xprop` for.
///
/// Returns `(pid, class, window_type)`.
pub fn parse_properties(text: &str) -> (Option<u32>, Option<String>, Option<String>) {
    let mut pid = None;
    let mut class = None;
    let mut window_type = None;

    for line in text.lines() {
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        let name = name.trim();
        let value = value.trim();
        if name.starts_with("_NET_WM_PID") {
            pid = value.parse::<u32>().ok();
        } else if name.starts_with("WM_CLASS") {
            class = value
                .rsplit(',')
                .next()
                .map(|part| part.trim().trim_matches('"').to_string())
                .filter(|part| !part.is_empty());
        } else if name.starts_with("_NET_WM_WINDOW_TYPE") {
            window_type = value
                .split(',')
                .next()
                .map(|part| part.trim().to_string())
                .filter(|part| !part.is_empty());
        }
    }

    (pid, class, window_type)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Captured from a real Chrome 158 app window on this host.
    const TREE: &str = "\n\
xwininfo: Window id: 0x480 (the root window) (has no name)\n\
\n  Root window id: 0x480 (the root window) (has no name)\n\
  Parent window id: 0x0 (none)\n     4 children:\n\
     0x200002 \"127.0.0.1\": (\"127.0.0.1\" \"Google-chrome\")  1050x980+10+10  +10+10\n\
     0x200004 (has no name): ()  1x1+0+0  +0+0\n\
     0x400001 \"google-chrome\": (\"google-chrome\" \"Google-chrome\")  10x10+10+10  +10+10\n\
     0x200000 \"Chromium clipboard\": ()  10x10+-100+-100  +-100+-100\n";

    const PROPERTIES: &str = "_NET_WM_PID(CARDINAL) = 2282373\n\
WM_CLASS(STRING) = \"127.0.0.1\", \"Google-chrome\"\n\
_NET_WM_WINDOW_TYPE(ATOM) = _NET_WM_WINDOW_TYPE_NORMAL\n";

    #[test]
    fn the_window_tree_is_parsed_with_classes_and_geometry() {
        let windows = parse_tree(TREE);
        assert_eq!(windows.len(), 4);
        assert_eq!(windows[0].0, 0x200002);
        assert_eq!(windows[0].1.as_deref(), Some("Google-chrome"));
        assert_eq!((windows[0].2, windows[0].3), (1050, 980));
        assert_eq!(windows[1].1, None);
        assert_eq!((windows[1].2, windows[1].3), (1, 1));
        assert_eq!((windows[3].2, windows[3].3), (10, 10));
    }

    #[test]
    fn properties_are_parsed_from_real_xprop_output() {
        let (pid, class, window_type) = parse_properties(PROPERTIES);
        assert_eq!(pid, Some(2282373));
        assert_eq!(class.as_deref(), Some("Google-chrome"));
        assert_eq!(window_type.as_deref(), Some("_NET_WM_WINDOW_TYPE_NORMAL"));
    }

    #[test]
    fn missing_properties_are_reported_as_missing() {
        let text = "_NET_WM_PID:  not found.\nWM_CLASS:  not found.\n";
        assert_eq!(parse_properties(text), (None, None, None));
    }

    #[test]
    fn helper_windows_are_not_application_windows() {
        let app = WindowInfo {
            id: 1,
            pid: Some(10),
            class: Some("Google-chrome".into()),
            window_type: Some("_NET_WM_WINDOW_TYPE_NORMAL".into()),
            width: 1050,
            height: 980,
        };
        assert!(app.is_app_window());

        let helper = WindowInfo {
            id: 2,
            pid: Some(10),
            class: Some("Google-chrome".into()),
            window_type: None,
            width: 10,
            height: 10,
        };
        assert!(!helper.is_app_window());

        let popup = WindowInfo {
            id: 3,
            pid: Some(10),
            class: None,
            window_type: Some("_NET_WM_WINDOW_TYPE_MENU".into()),
            width: 200,
            height: 200,
        };
        assert!(!popup.is_app_window());
    }

    #[test]
    fn brand_matching_uses_the_window_class() {
        let chrome = WindowInfo {
            id: 1,
            pid: Some(1),
            class: Some("Google-chrome".into()),
            window_type: None,
            width: 800,
            height: 600,
        };
        assert!(chrome.matches_brand(Brand::Chrome));
        assert!(!chrome.matches_brand(Brand::Brave));

        let brave = WindowInfo {
            class: Some("Brave-browser".into()),
            ..chrome.clone()
        };
        assert!(brave.matches_brand(Brand::Brave));
        assert!(!brave.matches_brand(Brand::Chrome));
    }

    #[test]
    fn a_live_display_is_queried_and_never_panics() {
        // The graphical suite asserts real attribution; here the only invariant
        // is that a host with DISPLAY either returns a window list or a typed
        // error, and a host without one reports NoDisplay.
        match list_windows() {
            Ok(windows) => {
                assert!(is_available());
                assert!(windows.len() <= MAX_WINDOWS);
            }
            Err(X11Error::NoDisplay) => assert!(!is_available()),
            Err(other) => panic!("unexpected X11 failure: {other}"),
        }
    }
}
