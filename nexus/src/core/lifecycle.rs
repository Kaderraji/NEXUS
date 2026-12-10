//! Application lifecycle state machine.
//!
//! Phase 1 has no browser engine, so these states describe *intent and record*,
//! not a running process. In particular:
//!
//! * `Idle` — the application is still running, merely not focused.
//! * `Unloading` — a transition is in progress; nothing has been freed yet.
//! * `Unloaded` — the page is gone. Memory was reclaimed by destroying it; any
//!   in-page state was lost and only a reload can restore it.
//! * `Recovering` — a crashed application is being brought back.
//!
//! `Unloaded` is never called "suspended": no suspension API exists, and
//! restoration cannot preserve transient website state.

use serde::{Deserialize, Serialize};

use crate::error::{NexusError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppState {
    Installed,
    Launching,
    Active,
    Idle,
    Unloading,
    Unloaded,
    Crashed,
    Recovering,
    Error,
}

impl AppState {
    pub const ALL: [AppState; 9] = [
        AppState::Installed,
        AppState::Launching,
        AppState::Active,
        AppState::Idle,
        AppState::Unloading,
        AppState::Unloaded,
        AppState::Crashed,
        AppState::Recovering,
        AppState::Error,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            AppState::Installed => "installed",
            AppState::Launching => "launching",
            AppState::Active => "active",
            AppState::Idle => "idle",
            AppState::Unloading => "unloading",
            AppState::Unloaded => "unloaded",
            AppState::Crashed => "crashed",
            AppState::Recovering => "recovering",
            AppState::Error => "error",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AppState::Installed => "Installed",
            AppState::Launching => "Launching",
            AppState::Active => "Active",
            AppState::Idle => "Idle",
            AppState::Unloading => "Unloading",
            AppState::Unloaded => "Unloaded",
            AppState::Crashed => "Crashed",
            AppState::Recovering => "Recovering",
            AppState::Error => "Error",
        }
    }

    pub fn parse(value: &str) -> Result<Self> {
        match value {
            "installed" => Ok(AppState::Installed),
            "launching" => Ok(AppState::Launching),
            "active" => Ok(AppState::Active),
            "idle" => Ok(AppState::Idle),
            "unloading" => Ok(AppState::Unloading),
            "unloaded" => Ok(AppState::Unloaded),
            "crashed" => Ok(AppState::Crashed),
            "recovering" => Ok(AppState::Recovering),
            "error" => Ok(AppState::Error),
            other => Err(NexusError::Data(format!(
                "unknown lifecycle state: {other}"
            ))),
        }
    }

    /// The complete transition table from the Phase 1 specification.
    pub fn allowed_next(self) -> &'static [AppState] {
        match self {
            AppState::Installed => &[AppState::Launching],
            AppState::Launching => &[AppState::Active, AppState::Error],
            AppState::Active => &[AppState::Idle, AppState::Crashed, AppState::Unloading],
            AppState::Idle => &[AppState::Active, AppState::Crashed, AppState::Unloading],
            AppState::Unloading => &[AppState::Unloaded, AppState::Error],
            AppState::Unloaded => &[AppState::Launching],
            AppState::Crashed => &[AppState::Recovering],
            AppState::Recovering => &[AppState::Active, AppState::Error],
            // A failed attempt may be retried by the user. This is the only exit
            // from `Error`, and nothing retries automatically: NEXUS never loops
            // a failing launch.
            AppState::Error => &[AppState::Launching],
        }
    }

    pub fn can_transition_to(self, next: AppState) -> bool {
        self.allowed_next().contains(&next)
    }

    /// Validates a transition, returning a typed error that names both states.
    pub fn check_transition(self, next: AppState) -> Result<()> {
        if self.can_transition_to(next) {
            Ok(())
        } else {
            Err(NexusError::InvalidTransition {
                from: self.as_str().to_string(),
                to: next.as_str().to_string(),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_transition_is_allowed() {
        for from in AppState::ALL {
            for to in from.allowed_next() {
                assert!(from.can_transition_to(*to), "{from:?} -> {to:?}");
                assert!(from.check_transition(*to).is_ok());
            }
        }
    }

    #[test]
    fn error_can_only_be_retried_into_launching() {
        assert_eq!(AppState::Error.allowed_next(), &[AppState::Launching]);
        assert!(AppState::Error
            .check_transition(AppState::Launching)
            .is_ok());
        // Retrying must not skip straight back into a running state.
        assert!(AppState::Error.check_transition(AppState::Active).is_err());
        assert!(AppState::Error
            .check_transition(AppState::Installed)
            .is_err());
    }

    #[test]
    fn unloaded_cannot_be_called_active() {
        assert!(AppState::Unloaded
            .check_transition(AppState::Active)
            .is_err());
        assert!(AppState::Unloaded
            .check_transition(AppState::Launching)
            .is_ok());
    }

    #[test]
    fn strings_round_trip() {
        for state in AppState::ALL {
            assert_eq!(AppState::parse(state.as_str()).unwrap(), state);
        }
        assert!(AppState::parse("suspended").is_err());
    }
}
