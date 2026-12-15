//! Ownership evidence for an externally managed Chromium runtime.
//!
//! This module turns the raw evidence NEXUS can read (the `/proc` view, the
//! X11 window list and Chromium's `SingletonLock`) into **one** coordinator
//! presence, and decides whether a launch or an adoption is permitted. It never
//! signals, adopts or starts anything; it only classifies.
//!
//! ## The taxonomy (`M3_1_CONTRACT_AMENDMENT.md` §4)
//!
//! | Class | Evidence | Result |
//! |---|---|---|
//! | E1 verified owner | PID + start ticks + brand executable + exact profile marker, no `--type=` | `LiveWindow` / `LiveWindowless` |
//! | E2 verified dead owner | the recorded owner is absent, or its start ticks changed | `Gone`/stale; a launch may follow if the rest of the probe is complete |
//! | E3 conflicting identity | the same PID reports two start times inside one inspection | `Uncertain { ConflictingIdentity }` |
//! | E4 incomplete evidence | `/proc` unlistable, window enumeration failed, lock unreadable | `Uncertain { EvidenceUnavailable }` / `{ AttributionUnavailable }` |
//! | E5 live owner, unverified | a process carries the marker but fails the executable test; or the lock names a live PID with no positive verification | `Uncertain { CandidateUnproven }` / `{ SingletonOwnerUnverified }` |
//! | E6 verified foreign | another profile's marker, a `--type=` child, a readable launcher shell | not a candidate at all |
//!
//! ## The rule that matters
//!
//! A lock may only be called **stale** when its owner is *verified dead*: the
//! PID is gone, or its start ticks changed from a sample NEXUS took while it had
//! positively verified that owner for this application. A live PID without such
//! a sample is `Uncertain`, never stale — treating it as stale would recreate
//! the duplicate-launch race the lock exists to close.
//!
//! ## Readable but foreign executables
//!
//! Brave's launcher keeps a `/bin/bash` process alive with the same
//! `--user-data-dir` for the whole session. It is a readable executable that is
//! not the browser, i.e. a launcher, not an owner candidate. Only a candidate
//! whose executable **cannot be read** is E5 (`CandidateUnproven`), because only
//! then is NEXUS unable to tell a wrapper from a browser.
//!
//! ## Fixtures
//!
//! [`EvidenceSource`] is the whole filesystem boundary. Production uses
//! [`LiveSource`]; the tests below supply synthetic `/proc` and lock views, so
//! every classification is deterministic and needs no browser, no sleep and no
//! privilege.

use std::path::Path;

use crate::chromium::x11::{WindowInfo, X11Error};
use crate::chromium::{process, Brand, ProcessIdentity};
use crate::core::coordinator::{Presence, Uncertainty};

/// What the window enumeration established.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowEvidence {
    /// A successful enumeration. An empty list is real evidence: it means no
    /// window is currently attributed, not that NEXUS could not look.
    Complete(Vec<WindowInfo>),
    /// The capability itself failed. Never collapsed into an empty list.
    Unavailable(X11Error),
}

impl WindowEvidence {
    /// The coordinator reason for an unusable enumeration.
    fn uncertainty(&self) -> Option<Uncertainty> {
        match self {
            WindowEvidence::Complete(_) => None,
            WindowEvidence::Unavailable(X11Error::NoDisplay) => {
                Some(Uncertainty::AttributionUnavailable)
            }
            WindowEvidence::Unavailable(_) => Some(Uncertainty::EvidenceUnavailable),
        }
    }

    fn complete(&self) -> Option<&[WindowInfo]> {
        match self {
            WindowEvidence::Complete(windows) => Some(windows),
            WindowEvidence::Unavailable(_) => None,
        }
    }

    /// The window ids of `identity` that are normal application windows of
    /// `brand`. Empty when the enumeration failed.
    pub fn windows_of(&self, identity: ProcessIdentity, brand: Brand) -> Vec<u64> {
        self.complete()
            .unwrap_or_default()
            .iter()
            .filter(|window| {
                window.pid == Some(identity.pid)
                    && window.is_app_window()
                    && window.matches_brand(brand)
            })
            .map(|window| window.id)
            .collect()
    }
}

/// A start-time sample of the process that owns a profile's singleton lock.
///
/// Only recorded when that process was **positively verified** for this
/// application. Without a verified sample a live lock owner can never be
/// classified as dead by start-tick comparison, so stale recovery stays
/// unavailable for the rest of the session. That is the conservative direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OwnerSample {
    pub pid: u32,
    pub start_ticks: u64,
}

impl OwnerSample {
    pub fn of(identity: ProcessIdentity) -> Self {
        Self {
            pid: identity.pid,
            start_ticks: identity.start_ticks,
        }
    }
}

/// What reading `SingletonLock` established.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockRead {
    /// The lock path does not exist.
    Absent,
    /// The link was read; `None` when its target is not `<host>-<pid>`.
    Owner(Option<u32>),
    /// The path exists but could not be read (permissions, a race).
    Unreadable,
}

/// The classification of the lock owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockState {
    /// No lock file.
    Absent,
    /// The lock exists but is not a `<host>-<pid>` link.
    Malformed,
    /// The lock exists and cannot be read.
    Unreadable,
    /// The owner PID is absent: verified dead ownership.
    DeadOwner { pid: u32 },
    /// The PID exists with a different start time than the verified sample:
    /// the original owner is verified dead and the PID was reused.
    ReusedOwner { pid: u32 },
    /// The owner is the verified, live main process of this application.
    VerifiedOwner { pid: u32 },
    /// The owner PID is live but its ownership is not proven for this
    /// application. Never stale, never an authorisation to launch.
    UnverifiedOwner { pid: u32 },
}

impl LockState {
    /// True only for a lock that cannot be a live owner.
    pub fn is_stale(self) -> bool {
        matches!(
            self,
            LockState::Absent | LockState::DeadOwner { .. } | LockState::ReusedOwner { .. }
        )
    }
}

/// The filesystem facts one inspection needs. The only test/production seam.
pub trait EvidenceSource {
    /// Every readable `/proc` entry, or `Err` when `/proc` cannot be listed.
    fn processes(&self) -> Result<Vec<process::Process>, String>;

    /// `/proc/<pid>/stat` field 22, `None` when unreadable or absent.
    fn start_ticks(&self, pid: u32) -> Option<u64>;

    /// Whether `/proc/<pid>` exists at all, readable or not.
    fn pid_exists(&self, pid: u32) -> bool;

    /// True when the PID exists only as an unreaped zombie.
    fn zombie(&self, pid: u32) -> bool;

    /// Reads the singleton lock without following or changing it.
    fn lock(&self, path: &Path) -> LockRead;
}

/// The real host.
pub struct LiveSource;

impl EvidenceSource for LiveSource {
    fn processes(&self) -> Result<Vec<process::Process>, String> {
        process::enumerate_checked().map_err(|error| error.to_string())
    }

    fn start_ticks(&self, pid: u32) -> Option<u64> {
        process::start_ticks(pid)
    }

    fn pid_exists(&self, pid: u32) -> bool {
        process::pid_exists(pid)
    }

    fn zombie(&self, pid: u32) -> bool {
        matches!(process::state(pid), Some('Z') | Some('X') | Some('x'))
    }

    fn lock(&self, path: &Path) -> LockRead {
        match std::fs::symlink_metadata(path) {
            Ok(_) => match process::singleton_lock_owner(path) {
                Some(owner) => LockRead::Owner(owner),
                None => LockRead::Unreadable,
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => LockRead::Absent,
            Err(_) => LockRead::Unreadable,
        }
    }
}

/// Everything one probe established about one application's runtime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inspection {
    /// The coordinator presence this evidence supports.
    pub presence: Presence,
    /// The verified owner, when there is exactly one.
    pub identity: Option<ProcessIdentity>,
    /// Attributed window ids of that owner; empty when there is no owner or the
    /// enumeration failed.
    pub windows: Vec<u64>,
    /// Lock classification, for diagnostics and the launch decision.
    pub lock: LockState,
    /// Number of processes that carry the marker but fail the executable test.
    pub unproven: usize,
    /// The sample to keep for the next probe (a verified lock owner's identity).
    pub sample: Option<OwnerSample>,
}

impl Inspection {
    fn uncertain(reason: Uncertainty, lock: LockState, sample: Option<OwnerSample>) -> Self {
        Self {
            presence: Presence::Uncertain { reason },
            identity: None,
            windows: Vec::new(),
            lock,
            unproven: 0,
            sample,
        }
    }

    /// A launch is permitted only for established absence with a complete
    /// window enumeration and no live lock owner.
    ///
    /// `Gone { clean: Some(false) }` is also established absence: the lock was
    /// present but its owner is verified dead, which is an ended runtime, not a
    /// live one. The stale lock is replaced by the new browser, as before.
    pub fn launch_allowed(&self) -> bool {
        matches!(
            self.presence,
            Presence::NoRuntime | Presence::Gone { clean: Some(false) }
        ) && self.lock.is_stale()
    }

    /// Adoption is permitted only for a positively attributed runtime.
    pub fn adoption_allowed(&self) -> bool {
        matches!(
            self.presence,
            Presence::LiveWindow { .. } | Presence::LiveWindowless
        )
    }

    /// Any lifecycle transition may only be written from these presences.
    pub fn transition_allowed(&self) -> bool {
        !matches!(self.presence, Presence::Uncertain { .. })
    }
}

/// Classifies one application's runtime from a complete or incomplete probe.
///
/// `sample` is the lock-owner sample recorded by an earlier probe, if any.
pub fn inspect(
    source: &impl EvidenceSource,
    dir: &Path,
    brand: Brand,
    lock_path: &Path,
    sample: Option<OwnerSample>,
    window_evidence: &WindowEvidence,
) -> Inspection {
    let lock_read = source.lock(lock_path);

    let processes = match source.processes() {
        Ok(processes) => processes,
        Err(_) => {
            // The host could not be listed: absence is not established.
            return Inspection::uncertain(
                Uncertainty::EvidenceUnavailable,
                LockState::Unreadable,
                sample,
            );
        }
    };

    let mut owners: Vec<process::Process> = Vec::new();
    let mut unproven = 0usize;
    for process in processes
        .iter()
        .filter(|process| process::uses_profile(process, dir))
    {
        // A child (renderer, zygote, GPU, utility) is never an owner.
        if process::is_child_process(process) {
            continue;
        }
        // A readable executable that is not the browser is a launcher or an
        // unrelated program; it is not this application's runtime.
        if process::is_main_process(process, brand) {
            owners.push(process.clone());
        } else if process.executable.is_none() {
            // It carries the marker and NEXUS cannot read what it is.
            unproven += 1;
        }
    }

    // Second read of the same PIDs: a process that exited during the walk is
    // dropped, and two different start times for one PID mean the snapshot is
    // internally inconsistent and no decision may be derived from it.
    let mut conflict = false;
    owners.retain(|owner| match source.start_ticks(owner.identity.pid) {
        Some(ticks) if ticks == owner.identity.start_ticks => true,
        Some(_) => {
            conflict = true;
            false
        }
        None => false,
    });

    let lock = classify_lock(source, lock_read, sample, &owners);
    let retained = match lock {
        LockState::VerifiedOwner { pid } => owners
            .iter()
            .find(|owner| owner.identity.pid == pid)
            .map(|owner| OwnerSample::of(owner.identity))
            .or(sample),
        _ => sample,
    };

    if conflict {
        return Inspection::uncertain(Uncertainty::ConflictingIdentity, lock, retained);
    }

    if owners.len() > 1 {
        let count = u8::try_from(owners.len()).unwrap_or(u8::MAX);
        let mut inspection =
            Inspection::uncertain(Uncertainty::MultipleCandidates { count }, lock, retained);
        inspection.unproven = unproven;
        return inspection;
    }

    if let Some(owner) = owners.first() {
        let identity = owner.identity;
        // A verified owner is never blocked by the lock: the lock names the
        // owner, and a mismatch is a startup race, not a second runtime.
        if let Some(reason) = window_evidence.uncertainty() {
            let mut inspection = Inspection::uncertain(reason, lock, retained);
            inspection.identity = Some(identity);
            inspection.unproven = unproven;
            return inspection;
        }
        let windows = window_evidence.windows_of(identity, brand);
        let presence = if windows.is_empty() {
            Presence::LiveWindowless
        } else {
            Presence::LiveWindow {
                windows: windows.len(),
            }
        };
        return Inspection {
            presence,
            identity: Some(identity),
            windows,
            lock,
            unproven,
            sample: retained,
        };
    }

    if unproven > 0 {
        let count = u8::try_from(unproven).unwrap_or(u8::MAX);
        let mut inspection =
            Inspection::uncertain(Uncertainty::CandidateUnproven { count }, lock, retained);
        inspection.unproven = unproven;
        return inspection;
    }

    // No owner. Absence can only be claimed when the window capability worked
    // and the lock does not name a live, unproven process.
    if let Some(reason) = window_evidence.uncertainty() {
        return Inspection::uncertain(reason, lock, retained);
    }
    match lock {
        LockState::UnverifiedOwner { pid } => Inspection::uncertain(
            Uncertainty::SingletonOwnerUnverified { pid },
            lock,
            retained,
        ),
        LockState::Malformed | LockState::Unreadable => {
            Inspection::uncertain(Uncertainty::EvidenceUnavailable, lock, retained)
        }
        // The lock is the end evidence a restarted NEXUS has. A lock whose
        // owner is verified dead (absent PID, or a start time that differs from
        // the verified sample) means the runtime ended without removing it: an
        // unexpected termination. Reporting it as plain absence would record a
        // clean `Unloaded` for a crash that happened while NEXUS was offline.
        LockState::DeadOwner { .. } | LockState::ReusedOwner { .. } => Inspection {
            presence: Presence::Gone { clean: Some(false) },
            identity: None,
            windows: Vec::new(),
            lock,
            unproven: 0,
            sample: retained,
        },
        // Only a lock that does not exist can describe a clean end (Chromium
        // removes it on a normal exit). `VerifiedOwner` is unreachable here
        // because it requires a verified owner from the enumeration.
        LockState::Absent => Inspection {
            presence: Presence::NoRuntime,
            identity: None,
            windows: Vec::new(),
            lock,
            unproven: 0,
            sample: retained,
        },
        LockState::VerifiedOwner { .. } => {
            Inspection::uncertain(Uncertainty::EvidenceUnavailable, lock, retained)
        }
    }
}

/// Classifies the lock owner against the verified owners and the sample.
fn classify_lock(
    source: &impl EvidenceSource,
    read: LockRead,
    sample: Option<OwnerSample>,
    owners: &[process::Process],
) -> LockState {
    match read {
        LockRead::Absent => LockState::Absent,
        LockRead::Unreadable => LockState::Unreadable,
        LockRead::Owner(None) => LockState::Malformed,
        LockRead::Owner(Some(pid)) => match source.start_ticks(pid) {
            // A zombie still has a PID and a start time, but it owns nothing:
            // the owner has exited and its lock is stale. The start time is the
            // identity link that keeps this from being an arbitrary zombie;
            // without it (below) the zombie is not proof of prior ownership.
            Some(ticks) if source.zombie(pid) => match sample {
                Some(sample) if sample.pid == pid && sample.start_ticks != ticks => {
                    LockState::ReusedOwner { pid }
                }
                _ => LockState::DeadOwner { pid },
            },
            None => {
                if source.pid_exists(pid) {
                    // The PID exists but its start time cannot be read: NEXUS
                    // cannot tell whether this is the recorded owner.
                    LockState::Unreadable
                } else {
                    LockState::DeadOwner { pid }
                }
            }
            Some(ticks) => {
                if let Some(sample) = sample.filter(|sample| sample.pid == pid) {
                    return if sample.start_ticks == ticks {
                        LockState::VerifiedOwner { pid }
                    } else {
                        LockState::ReusedOwner { pid }
                    };
                }
                if owners
                    .iter()
                    .any(|owner| owner.identity.pid == pid && owner.identity.start_ticks == ticks)
                {
                    LockState::VerifiedOwner { pid }
                } else {
                    LockState::UnverifiedOwner { pid }
                }
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::collections::HashSet;
    use std::path::PathBuf;

    const DIR: &str = "/tmp/nexus-owner/profiles/ab/chromium";
    const LOCK: &str = "/tmp/nexus-owner/profiles/ab/chromium/SingletonLock";

    /// A synthetic process table.
    struct Fake {
        processes: Result<Vec<process::Process>, String>,
        ticks: Vec<(u32, u64)>,
        present: HashSet<u32>,
        zombies: HashSet<u32>,
        lock: LockRead,
    }

    impl Fake {
        fn new(processes: Vec<process::Process>) -> Self {
            let ticks = processes
                .iter()
                .map(|process| (process.identity.pid, process.identity.start_ticks))
                .collect();
            let present = processes
                .iter()
                .map(|process| process.identity.pid)
                .collect();
            Self {
                processes: Ok(processes),
                ticks,
                present,
                zombies: HashSet::new(),
                lock: LockRead::Absent,
            }
        }

        fn with_zombie(mut self, pid: u32) -> Self {
            self.zombies.insert(pid);
            self
        }

        fn with_lock(mut self, lock: LockRead) -> Self {
            self.lock = lock;
            self
        }

        fn with_ticks(mut self, pid: u32, ticks: u64) -> Self {
            self.ticks.retain(|(candidate, _)| *candidate != pid);
            self.ticks.push((pid, ticks));
            self.present.insert(pid);
            self
        }

        /// The PID exists, but its start time cannot be read.
        fn with_present(mut self, pid: u32) -> Self {
            self.present.insert(pid);
            self
        }
    }

    impl EvidenceSource for Fake {
        fn processes(&self) -> Result<Vec<process::Process>, String> {
            self.processes.clone()
        }

        fn start_ticks(&self, pid: u32) -> Option<u64> {
            self.ticks
                .iter()
                .find(|(candidate, _)| *candidate == pid)
                .map(|(_, ticks)| *ticks)
        }

        fn pid_exists(&self, pid: u32) -> bool {
            self.present.contains(&pid)
        }

        fn zombie(&self, pid: u32) -> bool {
            self.zombies.contains(&pid)
        }

        fn lock(&self, _path: &Path) -> LockRead {
            self.lock
        }
    }

    fn browser(pid: u32, ticks: u64, executable: &str, profile: &str) -> process::Process {
        let line = format!("{executable} --user-data-dir={profile} --app=https://example.com");
        process::Process::new(
            ProcessIdentity {
                pid,
                start_ticks: ticks,
            },
            line.into_bytes(),
            Some(PathBuf::from(executable)),
        )
    }

    fn chrome(pid: u32, ticks: u64) -> process::Process {
        browser(pid, ticks, "/opt/google/chrome/chrome", DIR)
    }

    fn window(pid: u32, id: u64) -> WindowInfo {
        WindowInfo {
            id,
            pid: Some(pid),
            class: Some("Google-chrome".into()),
            window_type: Some("_NET_WM_WINDOW_TYPE_NORMAL".into()),
            width: 1000,
            height: 800,
        }
    }

    fn complete(windows: Vec<WindowInfo>) -> WindowEvidence {
        WindowEvidence::Complete(windows)
    }

    fn empty() -> WindowEvidence {
        WindowEvidence::Complete(Vec::new())
    }

    fn inspect_fake(
        fake: &Fake,
        sample: Option<OwnerSample>,
        windows: &WindowEvidence,
    ) -> Inspection {
        inspect(
            fake,
            Path::new(DIR),
            Brand::Chrome,
            Path::new(LOCK),
            sample,
            windows,
        )
    }

    // --- The ten required fixture rows ------------------------------------

    #[test]
    fn fixture_1_absent_lock_owner_is_verified_dead_and_launch_is_allowed() {
        let fake = Fake::new(Vec::new()).with_lock(LockRead::Owner(Some(4242)));
        let inspection = inspect_fake(&fake, None, &empty());
        assert_eq!(inspection.lock, LockState::DeadOwner { pid: 4242 });
        // A lock whose owner is verified dead is end evidence: the runtime did
        // not remove it, so the end was not clean. Launching is still allowed.
        assert_eq!(inspection.presence, Presence::Gone { clean: Some(false) });
        assert!(inspection.launch_allowed());
        assert!(!inspection.adoption_allowed());
        assert!(inspection.transition_allowed());
    }

    #[test]
    fn fixture_2_verified_owner_is_adopted_never_launched() {
        let fake = Fake::new(vec![chrome(500, 9000)]).with_lock(LockRead::Owner(Some(500)));
        let inspection = inspect_fake(&fake, None, &complete(vec![window(500, 7)]));
        assert_eq!(inspection.presence, Presence::LiveWindow { windows: 1 });
        assert_eq!(inspection.lock, LockState::VerifiedOwner { pid: 500 });
        assert_eq!(inspection.identity.map(|identity| identity.pid), Some(500));
        assert!(inspection.adoption_allowed());
        assert!(!inspection.launch_allowed());
        assert_eq!(
            inspection.sample,
            Some(OwnerSample {
                pid: 500,
                start_ticks: 9000
            })
        );
    }

    #[test]
    fn fixture_3_dead_owner_with_a_recorded_sample_stays_stale() {
        let sample = Some(OwnerSample {
            pid: 500,
            start_ticks: 9000,
        });
        let fake = Fake::new(Vec::new()).with_lock(LockRead::Owner(Some(500)));
        let inspection = inspect_fake(&fake, sample, &empty());
        assert_eq!(inspection.lock, LockState::DeadOwner { pid: 500 });
        assert_eq!(inspection.presence, Presence::Gone { clean: Some(false) });
        assert!(inspection.launch_allowed());
        // A sample for a dead owner is kept: the next probe re-reads the PID.
        assert_eq!(inspection.sample, sample);
    }

    #[test]
    fn a_zombie_lock_owner_is_verified_dead_and_never_blocks_recovery() {
        // SIGKILL leaves the browser as an unreaped zombie under its wrapper: it
        // still has a PID and a start time, but it owns nothing.
        let fake = Fake::new(Vec::new())
            .with_ticks(500, 9000)
            .with_zombie(500)
            .with_lock(LockRead::Owner(Some(500)));
        let inspection = inspect_fake(&fake, None, &empty());
        assert_eq!(inspection.lock, LockState::DeadOwner { pid: 500 });
        assert_eq!(inspection.presence, Presence::Gone { clean: Some(false) });
        assert!(inspection.launch_allowed());
    }

    #[test]
    fn a_zombie_without_a_readable_start_time_is_not_proof_of_ownership() {
        // The PID exists as a zombie but its start time cannot be read, so it
        // cannot be linked to any prior identity: uncertain, never DeadOwner.
        let fake = Fake::new(Vec::new())
            .with_present(500)
            .with_zombie(500)
            .with_lock(LockRead::Owner(Some(500)));
        let inspection = inspect_fake(&fake, None, &empty());
        assert_eq!(inspection.lock, LockState::Unreadable);
        assert_eq!(
            inspection.presence,
            Presence::Uncertain {
                reason: Uncertainty::EvidenceUnavailable
            }
        );
        assert!(!inspection.launch_allowed());
        assert!(!inspection.transition_allowed());
    }

    #[test]
    fn a_zombie_linked_to_a_verified_sample_is_verified_death() {
        let sample = Some(OwnerSample {
            pid: 500,
            start_ticks: 9000,
        });
        let fake = Fake::new(Vec::new())
            .with_ticks(500, 9000)
            .with_zombie(500)
            .with_lock(LockRead::Owner(Some(500)));
        let inspection = inspect_fake(&fake, sample, &empty());
        assert_eq!(inspection.lock, LockState::DeadOwner { pid: 500 });
        assert_eq!(inspection.presence, Presence::Gone { clean: Some(false) });
    }

    #[test]
    fn fixture_4_pid_reuse_after_a_verified_sample_is_verified_death() {
        let sample = Some(OwnerSample {
            pid: 500,
            start_ticks: 9000,
        });
        // The same PID now belongs to an unrelated, marker-less process.
        let fake = Fake::new(Vec::new())
            .with_ticks(500, 9500)
            .with_lock(LockRead::Owner(Some(500)));
        let inspection = inspect_fake(&fake, sample, &empty());
        assert_eq!(inspection.lock, LockState::ReusedOwner { pid: 500 });
        assert_eq!(inspection.presence, Presence::Gone { clean: Some(false) });
        assert!(inspection.launch_allowed());
        // The new owner is classified from scratch, never adopted through the
        // lock, and the old sample is not reused for it.
        assert_eq!(inspection.identity, None);
    }

    #[test]
    fn fixture_5_live_pid_without_a_marker_is_uncertain() {
        let fake = Fake::new(Vec::new())
            .with_ticks(500, 9000)
            .with_lock(LockRead::Owner(Some(500)));
        let inspection = inspect_fake(&fake, None, &empty());
        assert_eq!(
            inspection.presence,
            Presence::Uncertain {
                reason: Uncertainty::SingletonOwnerUnverified { pid: 500 }
            }
        );
        assert_eq!(inspection.lock, LockState::UnverifiedOwner { pid: 500 });
        assert!(!inspection.launch_allowed());
        assert!(!inspection.adoption_allowed());
        assert!(!inspection.transition_allowed());
    }

    #[test]
    fn fixture_6_live_pid_with_a_conflicting_marker_is_foreign_not_stale() {
        // A browser for another profile carries a different marker, so it is
        // not a candidate; a lock naming it is still not verified ownership.
        let other = browser(
            500,
            9000,
            "/opt/google/chrome/chrome",
            "/tmp/other/chromium",
        );
        let fake = Fake::new(vec![other]).with_lock(LockRead::Owner(Some(500)));
        let inspection = inspect_fake(&fake, None, &empty());
        assert_eq!(
            inspection.presence,
            Presence::Uncertain {
                reason: Uncertainty::SingletonOwnerUnverified { pid: 500 }
            }
        );
        assert!(!inspection.launch_allowed());
        assert_eq!(inspection.identity, None);
    }

    #[test]
    fn fixture_7_pid_reused_by_another_executable_never_adopts_it() {
        let sample = Some(OwnerSample {
            pid: 500,
            start_ticks: 9000,
        });
        let unrelated = browser(500, 9500, "/usr/bin/sleep", "/tmp/elsewhere");
        let fake = Fake::new(vec![unrelated])
            .with_ticks(500, 9500)
            .with_lock(LockRead::Owner(Some(500)));
        let inspection = inspect_fake(&fake, sample, &empty());
        assert_eq!(inspection.lock, LockState::ReusedOwner { pid: 500 });
        assert_eq!(inspection.presence, Presence::Gone { clean: Some(false) });
        assert_eq!(inspection.identity, None);
        assert!(inspection.launch_allowed());
    }

    #[test]
    fn fixture_8_inaccessible_proc_evidence_is_uncertain() {
        let mut fake = Fake::new(Vec::new());
        fake.processes = Err("permission denied".into());
        let inspection = inspect_fake(&fake, None, &empty());
        assert_eq!(
            inspection.presence,
            Presence::Uncertain {
                reason: Uncertainty::EvidenceUnavailable
            }
        );
        assert!(!inspection.launch_allowed());
        assert!(!inspection.transition_allowed());
    }

    #[test]
    fn fixture_9_incomplete_enumeration_leaves_a_candidate_unproven() {
        // Marker present, executable unreadable: the probe cannot prove this is
        // the browser, so it may not start a second one.
        let unknown = process::Process::new(
            ProcessIdentity {
                pid: 700,
                start_ticks: 42,
            },
            format!("/opt/google/chrome/chrome --user-data-dir={DIR}").into_bytes(),
            None,
        );
        let fake = Fake::new(vec![unknown]);
        let inspection = inspect_fake(&fake, None, &empty());
        assert_eq!(
            inspection.presence,
            Presence::Uncertain {
                reason: Uncertainty::CandidateUnproven { count: 1 }
            }
        );
        assert_eq!(inspection.unproven, 1);
        assert!(!inspection.launch_allowed());
        assert_eq!(inspection.identity, None);
    }

    #[test]
    fn fixture_10_malformed_lock_evidence_refuses_every_action() {
        for lock in [LockRead::Owner(None), LockRead::Unreadable] {
            let fake = Fake::new(Vec::new()).with_lock(lock);
            let inspection = inspect_fake(&fake, None, &empty());
            assert_eq!(
                inspection.presence,
                Presence::Uncertain {
                    reason: Uncertainty::EvidenceUnavailable
                },
                "lock {lock:?} must not authorise a launch"
            );
            assert!(!inspection.launch_allowed());
            assert!(!inspection.adoption_allowed());
            assert!(matches!(
                inspection.lock,
                LockState::Malformed | LockState::Unreadable
            ));
        }
    }

    // --- Additional identity and capability rows ---------------------------

    #[test]
    fn an_unverified_lock_sample_never_authorises_stale_recovery() {
        // A sample exists, but for a different PID: it says nothing about the
        // process the lock now names.
        let sample = Some(OwnerSample {
            pid: 111,
            start_ticks: 1,
        });
        let fake = Fake::new(Vec::new())
            .with_ticks(500, 9000)
            .with_lock(LockRead::Owner(Some(500)));
        let inspection = inspect_fake(&fake, sample, &empty());
        assert_eq!(inspection.lock, LockState::UnverifiedOwner { pid: 500 });
        assert!(!inspection.launch_allowed());
    }

    #[test]
    fn two_verified_owners_are_never_chosen_between() {
        let fake = Fake::new(vec![chrome(500, 1), chrome(600, 2)]);
        let inspection = inspect_fake(&fake, None, &complete(vec![window(500, 1)]));
        assert_eq!(
            inspection.presence,
            Presence::Uncertain {
                reason: Uncertainty::MultipleCandidates { count: 2 }
            }
        );
        assert_eq!(inspection.identity, None);
        assert!(!inspection.adoption_allowed());
        assert!(!inspection.launch_allowed());
    }

    #[test]
    fn a_changed_start_time_inside_one_inspection_is_a_conflict() {
        let fake = Fake::new(vec![chrome(500, 9000)])
            .with_ticks(500, 9500)
            .with_lock(LockRead::Owner(Some(500)));
        let inspection = inspect_fake(&fake, None, &complete(vec![window(500, 1)]));
        assert_eq!(
            inspection.presence,
            Presence::Uncertain {
                reason: Uncertainty::ConflictingIdentity
            }
        );
        assert_eq!(inspection.identity, None);
        assert!(!inspection.transition_allowed());
    }

    #[test]
    fn a_failed_window_enumeration_never_becomes_attributed_or_absent() {
        let fake = Fake::new(vec![chrome(500, 9000)]);
        let inspection = inspect_fake(
            &fake,
            None,
            &WindowEvidence::Unavailable(X11Error::NoDisplay),
        );
        assert_eq!(
            inspection.presence,
            Presence::Uncertain {
                reason: Uncertainty::AttributionUnavailable
            }
        );
        assert_eq!(inspection.identity.map(|identity| identity.pid), Some(500));
        assert!(!inspection.adoption_allowed());
        assert!(!inspection.launch_allowed());

        // The same for a tool failure, and with no process at all.
        let failing = WindowEvidence::Unavailable(X11Error::Failed {
            tool: "xwininfo",
            status: "exit status: 1".into(),
        });
        let inspection = inspect_fake(&fake, None, &failing);
        assert_eq!(
            inspection.presence,
            Presence::Uncertain {
                reason: Uncertainty::EvidenceUnavailable
            }
        );
        let empty_host = Fake::new(Vec::new());
        let inspection = inspect_fake(&empty_host, None, &failing);
        assert_eq!(
            inspection.presence,
            Presence::Uncertain {
                reason: Uncertainty::EvidenceUnavailable
            }
        );
        assert!(!inspection.launch_allowed());
    }

    #[test]
    fn a_verified_windowless_owner_is_tracked_never_duplicated() {
        let fake = Fake::new(vec![chrome(500, 9000)]).with_lock(LockRead::Owner(Some(500)));
        let inspection = inspect_fake(&fake, None, &empty());
        assert_eq!(inspection.presence, Presence::LiveWindowless);
        assert!(inspection.adoption_allowed());
        assert!(!inspection.launch_allowed());
        assert_eq!(inspection.windows, Vec::<u64>::new());
    }

    #[test]
    fn a_readable_wrapper_is_not_an_owner_and_not_uncertainty() {
        // Brave's launcher: same marker, readable shell executable.
        let wrapper = browser(800, 3, "/bin/bash", DIR);
        let fake = Fake::new(vec![wrapper]);
        let inspection = inspect(
            &fake,
            Path::new(DIR),
            Brand::Brave,
            Path::new(LOCK),
            None,
            &empty(),
        );
        assert_eq!(inspection.presence, Presence::NoRuntime);
        assert_eq!(inspection.unproven, 0);
        assert!(inspection.launch_allowed());
    }

    #[test]
    fn only_app_windows_of_the_verified_pid_are_attributed() {
        let fake = Fake::new(vec![chrome(500, 9000)]);
        let windows = vec![
            window(500, 1),
            window(600, 2),
            WindowInfo {
                id: 3,
                pid: Some(500),
                class: Some("Google-chrome".into()),
                window_type: Some("_NET_WM_WINDOW_TYPE_MENU".into()),
                width: 200,
                height: 200,
            },
        ];
        let inspection = inspect_fake(&fake, None, &complete(windows));
        assert_eq!(inspection.presence, Presence::LiveWindow { windows: 1 });
        assert_eq!(inspection.windows, vec![1]);
    }
}
