//! Process-held ownership of the NEXUS database and profile domain.
//!
//! The GApplication bus name only serialises instances that share one D-Bus
//! session. Two sessions (for example two `dbus-run-session` environments) can
//! each own the name while pointing at the same XDG data directory. This lock
//! closes that gap: it is a non-blocking advisory lock on a file next to the
//! database, held through one open file descriptor for the whole process life.
//!
//! The operating system releases the lock when the last descriptor closes,
//! including after a crash or `SIGKILL`. The lock is never deleted and never
//! reclaimed by PID or timestamp, so a stale file is harmless.
//!
//! A second context for the same domain inside one process shares the already
//! held lock. That keeps the in-process restart fixtures valid without weakening
//! the cross-process guarantee: ownership is process-held by design.

use std::collections::HashMap;
use std::fmt;
use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, Weak};

/// Name of the owner file. It sits in the same directory as `nexus.db`.
pub const LOCK_FILE_NAME: &str = "nexus.owner.lock";

#[derive(Debug)]
pub enum InstanceLockError {
    /// Another process holds the lock for this exact domain.
    Contention { path: PathBuf },
    /// The lock file could not be opened, read or locked.
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
}

impl fmt::Display for InstanceLockError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Contention { path } => write!(
                formatter,
                "another NEXUS process owns this database (lock: {})",
                path.display()
            ),
            Self::Io { path, source } => write!(
                formatter,
                "cannot use the database ownership lock {}: {source}",
                path.display()
            ),
        }
    }
}

impl std::error::Error for InstanceLockError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Contention { .. } => None,
            Self::Io { source, .. } => Some(source),
        }
    }
}

/// One held ownership claim. Dropping the last handle closes the descriptor
/// and releases the lock (or the process exit does it).
pub struct InstanceLock {
    /// Held only for the descriptor lifetime: dropping it releases the lock.
    #[allow(dead_code)]
    file: File,
    path: PathBuf,
}

impl InstanceLock {
    /// Acquires ownership of `data_dir` or returns a precise reason.
    ///
    /// The directory must already exist (`Paths::ensure` does that). The path is
    /// canonicalised first so a symlinked XDG data directory resolves to the
    /// same lock file and cannot bypass an owner.
    pub fn acquire(data_dir: &Path) -> Result<Arc<Self>, InstanceLockError> {
        let domain = std::fs::canonicalize(data_dir).map_err(|source| InstanceLockError::Io {
            path: data_dir.to_path_buf(),
            source,
        })?;
        let path = domain.join(LOCK_FILE_NAME);

        if let Some(existing) = shared_in_process(&path) {
            tracing::debug!(
                lock = %path.display(),
                "reusing the database ownership already held by this process"
            );
            return Ok(existing);
        }

        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&path)
            .map_err(|source| InstanceLockError::Io {
                path: path.clone(),
                source,
            })?;

        match file.try_lock() {
            Ok(()) => {
                let lock = Arc::new(Self {
                    file,
                    path: path.clone(),
                });
                remember_in_process(&path, &lock);
                tracing::info!(lock = %path.display(), "database ownership acquired");
                Ok(lock)
            }
            Err(TryLockError::WouldBlock) => Err(InstanceLockError::Contention { path }),
            Err(TryLockError::Error(source)) => Err(InstanceLockError::Io { path, source }),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

// --- per-process registry -------------------------------------------------
//
// `try_lock` on a second descriptor in the same process would be denied by the
// process's own lock, so acquisitions for one canonical path share the first
// handle. The map holds only weak handles and is pruned on every lookup.

fn registry() -> &'static Mutex<HashMap<PathBuf, Weak<InstanceLock>>> {
    static REGISTRY: OnceLock<Mutex<HashMap<PathBuf, Weak<InstanceLock>>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn shared_in_process(path: &Path) -> Option<Arc<InstanceLock>> {
    let mut map = registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    map.retain(|_, weak| weak.strong_count() > 0);
    map.get(path).and_then(Weak::upgrade)
}

fn remember_in_process(path: &Path, lock: &Arc<InstanceLock>) {
    let mut map = registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    map.retain(|_, weak| weak.strong_count() > 0);
    map.insert(path.to_path_buf(), Arc::downgrade(lock));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_domain(label: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("nexus-owner-{label}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_second_acquisition_in_one_process_shares_the_held_lock() {
        let dir = temp_domain("shared");
        let first = InstanceLock::acquire(&dir).expect("first acquisition");
        let second = InstanceLock::acquire(&dir).expect("second acquisition");
        assert!(
            Arc::ptr_eq(&first, &second),
            "one process must hold one claim, not two descriptors"
        );
        assert!(first.path().is_file());
        assert_eq!(
            first.path().file_name().and_then(|name| name.to_str()),
            Some(LOCK_FILE_NAME)
        );
        drop(second);
        drop(first);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_lock_path_is_canonical_for_a_symlinked_data_directory() {
        let real = temp_domain("real");
        let link = std::env::temp_dir().join(format!("nexus-owner-link-{}", uuid::Uuid::new_v4()));
        std::os::unix::fs::symlink(&real, &link).unwrap();

        let through_link = InstanceLock::acquire(&link).expect("acquisition through the alias");
        let through_real = InstanceLock::acquire(&real).expect("acquisition through the real path");
        assert!(
            Arc::ptr_eq(&through_link, &through_real),
            "a path alias must resolve to the same ownership domain"
        );

        drop(through_link);
        drop(through_real);
        let _ = std::fs::remove_dir_all(&real);
        let _ = std::fs::remove_file(&link);
    }
}
