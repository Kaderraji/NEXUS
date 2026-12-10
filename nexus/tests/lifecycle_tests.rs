//! Transition-table and state-persistence tests.

mod common;

use nexus::core::lifecycle::AppState;
use nexus::error::NexusError;

#[test]
fn every_valid_transition_is_accepted() {
    let expected = [
        (AppState::Installed, AppState::Launching),
        (AppState::Launching, AppState::Active),
        (AppState::Launching, AppState::Error),
        (AppState::Active, AppState::Idle),
        (AppState::Idle, AppState::Active),
        (AppState::Active, AppState::Crashed),
        (AppState::Idle, AppState::Crashed),
        (AppState::Active, AppState::Unloading),
        (AppState::Idle, AppState::Unloading),
        (AppState::Unloading, AppState::Unloaded),
        (AppState::Unloading, AppState::Error),
        (AppState::Unloaded, AppState::Launching),
        (AppState::Crashed, AppState::Recovering),
        (AppState::Recovering, AppState::Active),
        (AppState::Recovering, AppState::Error),
        // User-requested retry after a failed attempt.
        (AppState::Error, AppState::Launching),
    ];

    for (from, to) in expected {
        assert!(from.check_transition(to).is_ok(), "{from:?} -> {to:?}");
    }
}

#[test]
fn invalid_transitions_are_rejected_with_both_states_named() {
    let invalid = [
        (AppState::Installed, AppState::Active),
        (AppState::Active, AppState::Installed),
        (AppState::Unloaded, AppState::Active),
        (AppState::Crashed, AppState::Active),
        // Retrying must not skip the Launching step.
        (AppState::Error, AppState::Active),
        (AppState::Recovering, AppState::Idle),
    ];

    for (from, to) in invalid {
        let error = from.check_transition(to).unwrap_err();
        match error {
            NexusError::InvalidTransition { from: f, to: t } => {
                assert_eq!(f, from.as_str());
                assert_eq!(t, to.as_str());
            }
            other => panic!("unexpected error: {other}"),
        }
    }
}

#[test]
fn idle_and_unloaded_are_different_states() {
    // Idle means still running: it may become Active or be unloaded.
    assert!(AppState::Idle.check_transition(AppState::Active).is_ok());
    assert!(AppState::Idle.check_transition(AppState::Unloading).is_ok());
    // Unloaded means the page is gone: it can only be launched again.
    assert!(AppState::Unloaded
        .check_transition(AppState::Active)
        .is_err());
    assert!(AppState::Unloaded
        .check_transition(AppState::Launching)
        .is_ok());
}

#[test]
fn transitions_persist_and_drive_current_state() {
    let (mut registry, root) = common::registry("lifecycle");
    let app = registry
        .create_app(
            "Meet",
            "https://meet.google.com",
            nexus::models::app::BrowserEngine::Chromium,
        )
        .unwrap();

    assert_eq!(registry.state(app.id).unwrap(), AppState::Installed);

    for next in [
        AppState::Launching,
        AppState::Active,
        AppState::Unloading,
        AppState::Unloaded,
    ] {
        assert_eq!(
            registry.transition(app.id, next, Some("test")).unwrap(),
            next
        );
        assert_eq!(registry.state(app.id).unwrap(), next);
    }

    let history = registry.history(app.id).unwrap();
    assert_eq!(history.len(), 4);
    assert_eq!(history[0].previous_state, Some(AppState::Installed));
    assert_eq!(history[3].next_state, AppState::Unloaded);

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn rejected_transitions_write_nothing() {
    let (mut registry, root) = common::registry("rejected");
    let app = registry
        .create_app(
            "Video",
            "https://www.youtube.com",
            nexus::models::app::BrowserEngine::WebKit,
        )
        .unwrap();

    let before = registry.history(app.id).unwrap().len();
    let error = registry
        .transition(app.id, AppState::Active, None)
        .unwrap_err();
    assert!(matches!(error, NexusError::InvalidTransition { .. }));
    assert_eq!(registry.history(app.id).unwrap().len(), before);
    assert_eq!(registry.state(app.id).unwrap(), AppState::Installed);

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn unchanged_state_is_not_a_valid_transition() {
    for state in AppState::ALL {
        assert!(
            state.check_transition(state).is_err(),
            "{state:?} must not transition to itself"
        );
    }
}

#[test]
fn retry_after_error_is_recorded_as_a_new_attempt() {
    use nexus::models::app::BrowserEngine;

    let (mut registry, root) = common::registry("retry");
    let app = registry
        .create_app("Video", "https://www.youtube.com", BrowserEngine::WebKit)
        .unwrap();

    registry
        .transition(app.id, AppState::Launching, Some("first attempt"))
        .unwrap();
    registry
        .transition(app.id, AppState::Error, Some("engine failed to start"))
        .unwrap();
    assert_eq!(registry.state(app.id).unwrap(), AppState::Error);

    // The retry is an ordinary transition: validated, persisted, in order.
    registry
        .transition(app.id, AppState::Launching, Some("user retry"))
        .unwrap();
    registry.transition(app.id, AppState::Active, None).unwrap();

    assert_eq!(registry.state(app.id).unwrap(), AppState::Active);

    let history = registry.history(app.id).unwrap();
    assert_eq!(history.len(), 4);
    assert_eq!(history[2].previous_state, Some(AppState::Error));
    assert_eq!(history[2].next_state, AppState::Launching);
    assert_eq!(history[2].details.as_deref(), Some("user retry"));
    assert!(history[0].id.unwrap() < history[3].id.unwrap());

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn error_cannot_be_recovered_without_launching_first() {
    use nexus::models::app::BrowserEngine;

    let (mut registry, root) = common::registry("retry-invalid");
    let app = registry
        .create_app("Video", "https://www.youtube.com", BrowserEngine::Chromium)
        .unwrap();

    registry
        .transition(app.id, AppState::Launching, None)
        .unwrap();
    registry.transition(app.id, AppState::Error, None).unwrap();
    let before = registry.history(app.id).unwrap().len();

    let error = registry
        .transition(app.id, AppState::Active, None)
        .unwrap_err();
    assert!(matches!(error, NexusError::InvalidTransition { .. }));
    assert_eq!(registry.history(app.id).unwrap().len(), before);
    assert_eq!(registry.state(app.id).unwrap(), AppState::Error);

    let _ = std::fs::remove_dir_all(root);
}
