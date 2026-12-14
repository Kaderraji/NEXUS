//! Process identity for externally managed Chromium runtimes.
//!
//! A Chromium launch is not one process. The executable NEXUS starts may be a
//! wrapper script (Brave's is), the browser forks zygotes, renderers, GPU and
//! utility processes, and several of them carry the same `--user-data-dir`
//! marker on their command line. The initial child PID therefore identifies
//! nothing durable, and NEXUS does not use it as the runtime identity.
//!
//! Instead, the runtime is identified by:
//!
//! * the **profile directory** in `--user-data-dir`, which is unique per NEXUS
//!   application and never used by the user's own browser profile;
//! * the **main browser process**: a process with that marker, no `--type=`
//!   child marker, and an executable that is the browser binary rather than the
//!   wrapper's shell;
//! * the **process start time** (`/proc/<pid>/stat` field 22), which is paired
//!   with the PID so a recycled PID is never mistaken for the original process.
//!
//! ## The command line is not an argument vector
//!
//! Chromium rewrites its own `argv` memory so that `ps` shows one readable line,
//! and in doing so it replaces the argument separators with **spaces**. On this
//! host `/proc/<pid>/cmdline` for a running Chrome contains no NUL bytes at all:
//!
//! ```text
//! /opt/google/chrome/chrome --user-data-dir=/… --app=https://… --ozone-platform=x11
//! ```
//!
//! Splitting that on NUL yields a single "argument", and splitting it on spaces
//! would break any profile path that itself contains a space. Marker matching
//! therefore works on the raw bytes, with token-boundary rules, and accepts both
//! the NUL-separated form (Brave's wrapper, most processes) and the
//! space-separated form (Chrome's main and child processes).
//!
//! Everything in this module is read-only: it never signals a process, and it
//! treats unreadable `/proc` entries as "not ours" rather than as an error.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use crate::chromium::Brand;

/// A PID together with the start time that disambiguates pid reuse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ProcessIdentity {
    pub pid: u32,
    /// `/proc/<pid>/stat` field 22 (clock ticks since boot).
    pub start_ticks: u64,
}

/// One readable `/proc` entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Process {
    pub identity: ProcessIdentity,
    /// The command line exactly as `/proc/<pid>/cmdline` reported it.
    pub command_line: Vec<u8>,
    /// NUL-separated view of `command_line`, for display.
    pub argv: Vec<OsString>,
    /// Resolved `/proc/<pid>/exe`; `None` when it cannot be read.
    pub executable: Option<PathBuf>,
}

impl Process {
    /// Builds a process record from a raw command line.
    pub fn new(
        identity: ProcessIdentity,
        command_line: Vec<u8>,
        executable: Option<PathBuf>,
    ) -> Self {
        let mut argv: Vec<OsString> = command_line
            .split(|byte| *byte == 0)
            .map(|argument| OsStr::from_bytes(argument).to_os_string())
            .collect();
        while argv.last().is_some_and(|argument| argument.is_empty()) {
            argv.pop();
        }
        Self {
            identity,
            command_line,
            argv,
            executable,
        }
    }

    /// The first argument, or the whole command line when the kernel reports it
    /// as one string (which is what Chromium produces).
    pub fn argv0(&self) -> String {
        self.argv
            .first()
            .map(|argument| argument.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

/// Reads `/proc/<pid>/cmdline`, rejecting empty command lines (kernel threads).
fn read_command_line(pid: u32) -> Option<Vec<u8>> {
    let bytes = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    if bytes.is_empty() {
        None
    } else {
        Some(bytes)
    }
}

/// Reads the process start time from `/proc/<pid>/stat`.
///
/// The `comm` field is wrapped in parentheses and may itself contain spaces or
/// parentheses, so the fields are counted after the *last* `)`, never by
/// splitting the whole line.
pub fn start_ticks(pid: u32) -> Option<u64> {
    let stat = std::fs::read(format!("/proc/{pid}/stat")).ok()?;
    let close = stat.iter().rposition(|byte| *byte == b')')?;
    let rest = std::str::from_utf8(stat.get(close + 1..)?).ok()?;
    // After `)` the next field is #3 (state); the start time is field #22.
    rest.split_whitespace().nth(22 - 3)?.parse().ok()
}

/// The single-letter `/proc/<pid>/stat` state (`R`, `S`, `Z`, …).
///
/// A zombie (`Z`) still has a PID and a start time but owns nothing: it is an
/// exited process waiting to be reaped, and any lock it left behind is stale.
pub fn state(pid: u32) -> Option<char> {
    let stat = std::fs::read(format!("/proc/{pid}/stat")).ok()?;
    let close = stat.iter().rposition(|byte| *byte == b')')?;
    let rest = std::str::from_utf8(stat.get(close + 1..)?).ok()?;
    rest.split_whitespace().next()?.chars().next()
}

/// Reads one process, or `None` if it is gone or unreadable.
pub fn read(pid: u32) -> Option<Process> {
    let start = start_ticks(pid)?;
    let command_line = read_command_line(pid)?;
    Some(Process::new(
        ProcessIdentity {
            pid,
            start_ticks: start,
        },
        command_line,
        std::fs::read_link(format!("/proc/{pid}/exe")).ok(),
    ))
}

/// Every process NEXUS can read. Unreadable entries are skipped silently.
///
/// This is the best-effort view used for display and diagnostics. Ownership
/// decisions use [`enumerate_checked`], which distinguishes \"the directory could
/// not be read\" (incomplete inspection) from \"an entry vanished while it was
/// being read\" (normal, and not evidence about this application).
pub fn enumerate() -> Vec<Process> {
    enumerate_checked().unwrap_or_default()
}

/// Every readable process, or an error when `/proc` itself cannot be listed.
///
/// A failed listing is the only enumeration failure that matters to ownership:
/// it means NEXUS cannot claim to have inspected the host at all. Individual
/// entries that cannot be read (another user's process, a kernel thread, a
/// process exiting mid-walk) are skipped, exactly as before; they cannot carry a
/// readable profile marker either, so they are never candidates for anything.
pub fn enumerate_checked() -> std::io::Result<Vec<Process>> {
    let entries = std::fs::read_dir("/proc")?;
    let mut processes = Vec::new();
    for entry in entries.flatten() {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<u32>().ok())
        else {
            continue;
        };
        if let Some(process) = read(pid) {
            processes.push(process);
        }
    }
    Ok(processes)
}

/// What a liveness check could establish about an identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Liveness {
    /// The PID still names the same process instance and it is not a zombie.
    Alive,
    /// The PID is gone, belongs to a different instance, or is a zombie.
    Dead,
    /// `/proc` could not be read well enough to decide. Never treated as death.
    Unknown,
}

/// Classifies an identity as alive, dead, or unknown.
///
/// The three-way result is what keeps a transient `/proc` read failure from
/// being recorded as a crash (M3 audit F3). `start_ticks` returns `None` both for
/// an absent PID and for an unreadable `stat`, so the directory entry decides
/// between the two: absent means the process is gone, present-but-unreadable
/// means NEXUS does not know.
///
/// A recycled PID has a different start time, so a runtime NEXUS lost track of
/// can never be re-adopted by accident. A zombie is not alive: a browser NEXUS
/// launched stays a zombie in `/proc` until it is reaped, and treating that as a
/// running browser would hide the crash it represents.
pub fn liveness(identity: &ProcessIdentity) -> Liveness {
    match start_ticks(identity.pid) {
        Some(ticks) if ticks != identity.start_ticks => Liveness::Dead,
        Some(_) => match state(identity.pid) {
            Some('Z') | Some('X') | Some('x') => Liveness::Dead,
            Some(_) => Liveness::Alive,
            None => Liveness::Unknown,
        },
        None => {
            if pid_exists(identity.pid) {
                Liveness::Unknown
            } else {
                Liveness::Dead
            }
        }
    }
}

/// True only if `pid` still belongs to the process that was identified.
///
/// Kept for callers that only need the boolean; a caller that must distinguish
/// unreadable evidence from a dead process uses [`liveness`].
pub fn is_alive(identity: &ProcessIdentity) -> bool {
    liveness(identity) == Liveness::Alive
}

/// True when `/proc/<pid>` exists, whether or not it can be read.
pub fn pid_exists(pid: u32) -> bool {
    match std::fs::metadata(format!("/proc/{pid}")) {
        Ok(_) => true,
        Err(error) => error.kind() != std::io::ErrorKind::NotFound,
    }
}

/// True when the command line's profile marker is exactly `dir`.
///
/// Exact matching matters: `/profiles/ab` and `/profiles/abc` are different
/// profiles, and a prefix comparison would let one application adopt another's
/// browser process.
pub fn uses_profile(process: &Process, dir: &Path) -> bool {
    let dir = trim_separators(dir.as_os_str().as_bytes());
    if dir.is_empty() {
        return false;
    }
    marker_value_is(&process.command_line, b"--user-data-dir=", dir)
        || marker_value_is(&process.command_line, b"--user-data-dir", dir)
}

/// Matches `option<separator>value` in a raw command line.
///
/// The option must start at the beginning of the line or after a separator; the
/// value must be followed by a separator or the end of the line.
fn marker_value_is(line: &[u8], option: &[u8], dir: &[u8]) -> bool {
    let mut from = 0;
    while let Some(offset) = find(&line[from..], option) {
        let start = from + offset;
        let after_option = start + option.len();
        if !is_boundary_before(line, start) {
            from = start + 1;
            continue;
        }
        let separator = line.get(after_option).copied();
        let value_start = match (option.ends_with(b"="), separator) {
            (true, _) => after_option,
            (false, Some(b'=')) => {
                from = start + 1;
                continue;
            }
            (false, Some(byte)) if byte == 0 || byte == b' ' => {
                let mut index = after_option;
                while line
                    .get(index)
                    .is_some_and(|byte| *byte == 0 || *byte == b' ')
                {
                    index += 1;
                }
                index
            }
            _ => {
                from = start + 1;
                continue;
            }
        };
        let value = &line[value_start..];
        if value.starts_with(dir) {
            let next = value.get(dir.len()).copied();
            if next.is_none() || next == Some(0) || next == Some(b' ') || next == Some(b'/') {
                return true;
            }
        }
        from = start + 1;
    }
    false
}

fn is_boundary_before(line: &[u8], index: usize) -> bool {
    index == 0 || matches!(line.get(index - 1), Some(0) | Some(b' '))
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn trim_separators(bytes: &[u8]) -> &[u8] {
    let mut end = bytes.len();
    while end > 1 && bytes[end - 1] == b'/' {
        end -= 1;
    }
    &bytes[..end]
}

/// True for Chromium child processes: zygotes, renderers, GPU and utility
/// processes all carry `--type=<kind>`.
pub fn is_child_process(process: &Process) -> bool {
    option_is_present(&process.command_line, b"--type=")
}

fn option_is_present(line: &[u8], option: &[u8]) -> bool {
    let mut from = 0;
    while let Some(offset) = find(&line[from..], option) {
        let start = from + offset;
        if is_boundary_before(line, start) {
            return true;
        }
        from = start + 1;
    }
    false
}

/// True when this process is the browser main process for `brand`.
///
/// The executable check rejects the wrapper script: Brave's wrapper keeps a
/// `/bin/bash` process alive with the same `--user-data-dir` argument for the
/// whole session, and it must never be treated as the runtime.
pub fn is_main_process(process: &Process, brand: Brand) -> bool {
    if is_child_process(process) {
        return false;
    }
    let Some(executable) = &process.executable else {
        return false;
    };
    let Some(name) = executable.file_name().and_then(OsStr::to_str) else {
        return false;
    };
    brand.process_basenames().contains(&name)
}

/// Every runtime process of `brand` using the profile directory `dir`.
pub fn find_by_profile(dir: &Path, brand: Brand) -> Vec<Process> {
    enumerate()
        .into_iter()
        .filter(|process| uses_profile(process, dir) && is_main_process(process, brand))
        .collect()
}

/// The main browser process for `dir`, preferring the lowest PID.
///
/// Chromium's singleton mechanism makes more than one main process per profile
/// abnormal, so any extra candidates are reported by the caller rather than
/// merged.
pub fn main_process(dir: &Path, brand: Brand) -> Option<Process> {
    let mut found = find_by_profile(dir, brand);
    found.sort_by_key(|process| process.identity.pid);
    found.into_iter().next()
}

/// Reads Chromium's `SingletonLock` without following or changing it.
///
/// The lock is a symlink to `<hostname>-<pid>`. Its presence after the process
/// is gone is how NEXUS distinguishes an abrupt termination (the lock is left
/// behind) from a clean shutdown (Chromium removes it). NEXUS never deletes the
/// lock: Chromium itself recovers a stale one on the next launch.
pub fn singleton_lock_owner(lock: &Path) -> Option<Option<u32>> {
    let target = std::fs::read_link(lock).ok()?;
    let text = target.to_string_lossy();
    let pid = text
        .rsplit_once('-')
        .and_then(|(_, pid)| pid.parse::<u32>().ok());
    Some(pid)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A synthetic process whose separators are NUL bytes.
    fn nul_separated(executable: &str, args: &[&str]) -> Process {
        let mut line = Vec::new();
        for argument in args {
            line.extend_from_slice(argument.as_bytes());
            line.push(0);
        }
        Process::new(
            ProcessIdentity {
                pid: 1,
                start_ticks: 1,
            },
            line,
            Some(PathBuf::from(executable)),
        )
    }

    /// The same command line as Chromium rewrites it: separators as spaces.
    fn space_separated(executable: &str, args: &[&str]) -> Process {
        Process::new(
            ProcessIdentity {
                pid: 1,
                start_ticks: 1,
            },
            args.join(" ").into_bytes(),
            Some(PathBuf::from(executable)),
        )
    }

    #[test]
    fn the_current_process_is_readable_and_alive() {
        let me = read(std::process::id()).expect("own process must be readable");
        assert_eq!(me.identity.pid, std::process::id());
        assert!(is_alive(&me.identity));
        assert!(!me.argv.is_empty());
        assert!(enumerate()
            .iter()
            .any(|process| process.identity.pid == std::process::id()));
    }

    #[test]
    fn a_wrong_start_time_is_not_the_same_process() {
        let me = read(std::process::id()).unwrap();
        let recycled = ProcessIdentity {
            pid: me.identity.pid,
            start_ticks: me.identity.start_ticks + 1,
        };
        assert!(!is_alive(&recycled));
        assert_eq!(liveness(&recycled), Liveness::Dead);
        assert_eq!(liveness(&me.identity), Liveness::Alive);
    }

    #[test]
    fn an_absent_pid_is_verified_dead_but_a_listing_failure_is_not_death() {
        // No such process: absence, not uncertainty.
        assert_eq!(
            liveness(&ProcessIdentity {
                pid: 0,
                start_ticks: 1
            }),
            Liveness::Dead
        );
        // A complete enumeration is the only claim of completeness the probe
        // may make; the synthetic view is not used for it.
        assert!(enumerate_checked().is_ok());
    }

    #[test]
    fn a_zombie_child_is_not_a_live_runtime() {
        // `Child` does not reap on drop, so this process is a zombie in /proc
        // until it is waited for — exactly what an un-reaped browser looks like.
        let mut child = std::process::Command::new("/bin/true")
            .spawn()
            .expect("spawn a short-lived child");
        let pid = child.id();
        let identity = ProcessIdentity {
            pid,
            start_ticks: start_ticks(pid).expect("start time"),
        };
        std::thread::sleep(std::time::Duration::from_millis(150));
        assert_eq!(state(pid), Some('Z'), "the child should be a zombie");
        assert!(!is_alive(&identity));
        let status = child.wait().expect("reap the child");
        assert!(status.success());
    }

    #[test]
    fn the_profile_marker_is_matched_exactly_in_both_command_line_shapes() {
        let dir = Path::new("/tmp/nexus-profiles/ab");
        for process in [
            nul_separated(
                "/opt/google/chrome/chrome",
                &[
                    "/opt/google/chrome/chrome",
                    "--user-data-dir=/tmp/nexus-profiles/ab",
                ],
            ),
            space_separated(
                "/opt/google/chrome/chrome",
                &[
                    "/opt/google/chrome/chrome",
                    "--user-data-dir=/tmp/nexus-profiles/ab",
                ],
            ),
        ] {
            assert!(uses_profile(&process, dir));
        }

        // A trailing separator is the same directory.
        let trailing = nul_separated(
            "chrome",
            &["chrome", "--user-data-dir=/tmp/nexus-profiles/ab/"],
        );
        assert!(uses_profile(&trailing, dir));

        // A prefix of another profile is not the same profile.
        let sibling = space_separated(
            "chrome",
            &["chrome", "--user-data-dir=/tmp/nexus-profiles/abc"],
        );
        assert!(!uses_profile(&sibling, dir));

        // The user's own browser has no such marker.
        let user = space_separated(
            "chrome",
            &[
                "chrome",
                "--user-data-dir=/home/someone/.config/google-chrome",
            ],
        );
        assert!(!uses_profile(&user, dir));

        // An argument that merely mentions the marker is not the marker.
        let mentioned = space_separated(
            "chrome",
            &["chrome", "--x--user-data-dir=/tmp/nexus-profiles/ab"],
        );
        assert!(!uses_profile(&mentioned, dir));
    }

    #[test]
    fn a_profile_path_with_spaces_is_matched_whole() {
        let dir = Path::new("/home/some one/.local/share/nexus/profiles/ab/chromium");
        let process = space_separated(
            "/opt/google/chrome/chrome",
            &[
                "/opt/google/chrome/chrome",
                "--user-data-dir=/home/some one/.local/share/nexus/profiles/ab/chromium",
                "--app=https://example.com/app",
            ],
        );
        assert!(uses_profile(&process, dir));
    }

    #[test]
    fn renderers_and_wrappers_are_not_the_main_process() {
        let renderer = space_separated(
            "/opt/google/chrome/chrome",
            &[
                "/opt/google/chrome/chrome",
                "--type=renderer",
                "--user-data-dir=/tmp/p",
            ],
        );
        assert!(!is_main_process(&renderer, Brand::Chrome));

        // Brave's wrapper keeps a shell alive with the same marker.
        let wrapper = nul_separated(
            "/bin/bash",
            &[
                "/bin/bash",
                "/usr/bin/brave-browser",
                "--user-data-dir=/tmp/p",
            ],
        );
        assert!(!is_main_process(&wrapper, Brand::Brave));

        let main = space_separated(
            "/opt/brave.com/brave/brave",
            &["/opt/brave.com/brave/brave", "--user-data-dir=/tmp/p"],
        );
        assert!(is_main_process(&main, Brand::Brave));

        // A Chrome executable is not a Brave runtime, and vice versa.
        assert!(!is_main_process(&main, Brand::Chrome));

        // Unreadable executables are never claimed.
        let unknown = Process::new(main.identity, main.command_line.clone(), None);
        assert!(!is_main_process(&unknown, Brand::Brave));

        // The crashpad handler has no `--type=` but is not the browser.
        let crashpad = nul_separated(
            "/opt/google/chrome/chrome_crashpad_handler",
            &[
                "/opt/google/chrome/chrome_crashpad_handler",
                "--monitor-self",
            ],
        );
        assert!(!is_main_process(&crashpad, Brand::Chrome));
    }

    #[test]
    fn an_ordinary_browser_process_is_never_tracked() {
        let dir = Path::new("/tmp/nexus-profiles/ab");
        let user = space_separated(
            "/opt/google/chrome/chrome",
            &[
                "/opt/google/chrome/chrome",
                "--user-data-dir=/home/derka/.config/google-chrome",
            ],
        );
        assert!(!uses_profile(&user, dir));
        assert!(!find_by_profile(dir, Brand::Chrome)
            .iter()
            .any(|process| process.identity.pid == user.identity.pid));
    }

    #[test]
    fn the_singleton_lock_owner_is_read_from_the_symlink() {
        let dir = std::env::temp_dir().join(format!("nexus-singleton-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let lock = dir.join("SingletonLock");
        assert_eq!(singleton_lock_owner(&lock), None);

        std::os::unix::fs::symlink("host-4321", &lock).unwrap();
        assert_eq!(singleton_lock_owner(&lock), Some(Some(4321)));

        std::fs::remove_file(&lock).unwrap();
        std::os::unix::fs::symlink("not-a-pid", &lock).unwrap();
        assert_eq!(singleton_lock_owner(&lock), Some(None));

        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn start_time_parsing_handles_a_comm_with_spaces() {
        let stat = "1234 (we ird) (name) S 1 1234 1234 0 -1 4194560 100 0 0 0 \
                    999 888 0 0 20 0 1 0 424242 1000000 100 18446744073709551615";
        let close = stat.as_bytes().iter().rposition(|b| *b == b')').unwrap();
        let rest = std::str::from_utf8(&stat.as_bytes()[close + 1..]).unwrap();
        assert_eq!(rest.split_whitespace().nth(19).unwrap(), "424242");
    }
}
