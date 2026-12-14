//! The application registry: the single place that creates, updates, deletes
//! and transitions applications. UI code never talks to SQL directly.
//!
//! Profile lifecycle lives here too, because it must be transactional with the
//! application row:
//!
//! * creating an application creates its profile directory and `owner.json`
//!   before the rows are written, and rolls the directory back if the insert
//!   fails;
//! * changing an application's engine creates a **new** profile and leaves the
//!   old row and directory untouched;
//! * deleting an application never touches profile storage.

use std::path::PathBuf;

use rusqlite::{Connection, TransactionBehavior};
use uuid::Uuid;

use crate::core::events::LifecycleEvent;
use crate::core::lifecycle::AppState;
use crate::database::repositories::{
    AppRepository, LifecycleRepository, PreferencesRepository, ProfileRepository,
};
use crate::error::{NexusError, Result};
use crate::models::app::{timestamp_now, AppConfig, BrowserEngine};
use crate::models::profile::Profile;
use crate::profiles::{ProfileOwner, ProfileStore};

/// Proof that a plan's rows are durable, minted only by
/// [`AppRegistry::commit_plan`].
///
/// The fields and the constructor are private to this module: neither the
/// coordinator that consumes a receipt nor any other crate module can fabricate
/// one. It deliberately does **not** implement `Clone`, so a receipt authorises
/// at most one acceptance.
#[derive(Debug, PartialEq, Eq)]
pub struct Committed {
    app_id: Uuid,
    steps: Vec<(AppState, Option<String>)>,
}

impl Committed {
    fn new(app_id: Uuid, steps: Vec<(AppState, Option<String>)>) -> Self {
        Self { app_id, steps }
    }

    pub fn app_id(&self) -> Uuid {
        self.app_id
    }

    /// The exact committed sequence, states and reasons, in write order.
    pub fn steps(&self) -> &[(AppState, Option<String>)] {
        &self.steps
    }

    pub fn into_states(self) -> Vec<AppState> {
        self.steps
            .into_iter()
            .map(|(state, _details)| state)
            .collect()
    }

    /// Test-only receipt factory. The production constructor stays private to
    /// this module; this is visible only in the crate's unit-test build, so the
    /// coordinator tests can present a receipt without a database while no
    /// production module gains a second way to mint one.
    #[cfg(test)]
    pub(crate) fn for_test(app_id: Uuid, steps: &[(AppState, Option<&str>)]) -> Self {
        Self::new(
            app_id,
            steps
                .iter()
                .map(|(state, details)| (*state, details.map(str::to_string)))
                .collect(),
        )
    }
}

pub struct AppRegistry {
    connection: Connection,
    profiles: ProfileStore,
}

impl AppRegistry {
    pub fn new(connection: Connection, profiles_root: PathBuf) -> Self {
        Self {
            connection,
            profiles: ProfileStore::new(profiles_root),
        }
    }

    /// Creates the application, its engine profile and its preference row.
    ///
    /// The profile directory (0700) and `owner.json` (0600) are created first so
    /// a failure surfaces before any row exists; a failed insert removes the
    /// directory again, but only because this call created it and it holds
    /// nothing but the owner file.
    pub fn create_app(
        &mut self,
        name: &str,
        url: &str,
        engine: BrowserEngine,
    ) -> Result<AppConfig> {
        let profile_id = Uuid::new_v4();
        let app = AppConfig::new(name, url, engine, profile_id)?;
        let owner = ProfileOwner::new(app.id, profile_id, engine);
        let layout = self.profiles.create(&owner)?;

        if let Err(error) = self.insert_new(&app) {
            if let Err(cleanup) = self.profiles.discard_new(&layout) {
                tracing::warn!(%cleanup, "could not roll back a newly created profile directory");
            }
            return Err(error);
        }

        tracing::info!(app_id = %app.id, name = %app.name, "application created");
        Ok(app)
    }

    fn insert_new(&mut self, app: &AppConfig) -> Result<()> {
        let profile = self.profile_record(app.profile_id, app.engine, &app.created_at)?;
        let transaction = self.connection.transaction()?;
        ProfileRepository::new(&transaction).insert(&profile)?;
        AppRepository::new(&transaction).insert(app)?;
        PreferencesRepository::new(&transaction).insert_defaults(app.id)?;
        transaction.commit()?;
        Ok(())
    }

    /// Builds the profile row for an application with a derived storage path.
    fn profile_record(
        &self,
        profile_id: Uuid,
        engine: BrowserEngine,
        created_at: &str,
    ) -> Result<Profile> {
        let layout = self.profiles.layout(profile_id)?;
        Ok(Profile {
            id: profile_id,
            engine,
            storage_path: layout.root().to_string_lossy().into_owned(),
            created_at: created_at.to_string(),
        })
    }

    pub fn list_apps(&self) -> Result<Vec<AppConfig>> {
        AppRepository::new(&self.connection).list()
    }

    pub fn get_app(&self, id: Uuid) -> Result<Option<AppConfig>> {
        AppRepository::new(&self.connection).get(id)
    }

    pub fn require_app(&self, id: Uuid) -> Result<AppConfig> {
        self.get_app(id)?
            .ok_or_else(|| NexusError::NotFound(format!("application {id}")))
    }

    /// The profile record an application points at, if both rows exist.
    ///
    /// The runtime needs the row (storage path, engine preference), not just the
    /// UUID, because the path is re-validated against the profile UUID before
    /// anything is written.
    pub fn profile(&self, app_id: Uuid) -> Result<Option<Profile>> {
        let Some(app) = self.get_app(app_id)? else {
            return Ok(None);
        };
        ProfileRepository::new(&self.connection).get(app.profile_id)
    }

    /// Filesystem access for the engine adapter. Read-only by construction: the
    /// store's mutating methods are only reachable through the registry.
    pub fn profile_store(&self) -> &ProfileStore {
        &self.profiles
    }

    /// Re-validates and normalises before writing.
    ///
    /// Ownership is never reassigned by an ordinary update. An engine change is
    /// the one case that yields a different profile: the new engine cannot use
    /// the old engine's data, so a new profile row and directory are created and
    /// the previous profile is left in place, unreferenced.
    pub fn update_app(&mut self, app: AppConfig) -> Result<AppConfig> {
        let mut app = app.normalized()?;
        let existing = self.require_app(app.id)?;
        app.updated_at = timestamp_now();

        if existing.engine == app.engine {
            app.profile_id = existing.profile_id;
            AppRepository::new(&self.connection).update(&app)?;
            tracing::info!(app_id = %app.id, "application updated");
            return Ok(app);
        }

        let new_profile_id = Uuid::new_v4();
        let owner = ProfileOwner::new(app.id, new_profile_id, app.engine);
        let layout = self.profiles.create(&owner)?;
        app.profile_id = new_profile_id;
        let profile = self.profile_record(new_profile_id, app.engine, &app.updated_at)?;

        if let Err(error) = self.replace_profile(&app, &profile) {
            if let Err(cleanup) = self.profiles.discard_new(&layout) {
                tracing::warn!(%cleanup, "could not roll back a newly created profile directory");
            }
            return Err(error);
        }

        tracing::info!(
            app_id = %app.id,
            from = existing.engine.as_str(),
            to = app.engine.as_str(),
            old_profile = %existing.profile_id,
            new_profile = %new_profile_id,
            "engine changed; previous profile retained"
        );
        Ok(app)
    }

    fn replace_profile(&mut self, app: &AppConfig, profile: &Profile) -> Result<()> {
        let transaction = self.connection.transaction()?;
        ProfileRepository::new(&transaction).insert(profile)?;
        AppRepository::new(&transaction).update(app)?;
        transaction.commit()?;
        Ok(())
    }

    /// Deletes the application. Preference rows and lifecycle history cascade;
    /// the engine profile row and its directory are intentionally kept.
    pub fn delete_app(&mut self, id: Uuid) -> Result<bool> {
        let deleted = AppRepository::new(&self.connection).delete(id)?;
        if deleted {
            tracing::info!(app_id = %id, "application deleted; profile retained");
        }
        Ok(deleted)
    }

    /// Current state derived from the newest lifecycle event.
    pub fn state(&self, id: Uuid) -> Result<AppState> {
        Ok(LifecycleRepository::new(&self.connection)
            .latest_state(id)?
            .unwrap_or(AppState::Installed))
    }

    /// The application row must exist, even when the plan writes nothing.
    fn require_app_in(connection: &Connection, id: Uuid) -> Result<AppConfig> {
        AppRepository::new(connection)
            .get(id)?
            .ok_or_else(|| NexusError::NotFound(format!("application {id}")))
    }

    /// Atomically records a validated plan and returns a receipt bound to
    /// exactly what was written.
    ///
    /// The write lock is taken *before* the current state is read, so a plan
    /// that loses to a competing writer validates against the committed state
    /// instead of a stale snapshot. Every step is checked against the state the
    /// previous step produced; any failure rolls the whole transaction back,
    /// leaving no event and no timestamp change.
    ///
    /// An empty plan writes nothing at all: no event, no `updated_at` touch and
    /// no write transaction. It still proves the row exists, so a receipt can
    /// never be minted for a deleted application.
    pub fn commit_plan(
        &mut self,
        app_id: Uuid,
        steps: &[(AppState, Option<&str>)],
    ) -> Result<Committed> {
        if steps.is_empty() {
            self.require_app(app_id)?;
            return Ok(Committed::new(app_id, Vec::new()));
        }

        let now = timestamp_now();
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;

        // Read and validate under the lock, never before it.
        Self::require_app_in(&transaction, app_id)?;
        let mut previous = LifecycleRepository::new(&transaction)
            .latest_state(app_id)?
            .unwrap_or(AppState::Installed);
        let mut committed = Vec::with_capacity(steps.len());

        for (next, details) in steps {
            previous.check_transition(*next)?;
            let event = LifecycleEvent {
                id: None,
                app_id,
                previous_state: Some(previous),
                next_state: *next,
                event_time: now.clone(),
                details: details.map(str::to_string),
            };
            LifecycleRepository::new(&transaction).insert(&event)?;
            previous = *next;
            committed.push((*next, details.map(str::to_string)));
        }

        AppRepository::new(&transaction).touch(app_id, &now)?;
        AppRepository::new(&transaction).require_rowcount(app_id, 1)?;
        transaction.commit()?;

        tracing::info!(
            app_id = %app_id,
            steps = steps.len(),
            "lifecycle plan committed"
        );
        Ok(Committed::new(app_id, committed))
    }

    /// Validates and records a transition. An invalid transition writes nothing.
    ///
    /// This is the one-step wrapper over [`AppRegistry::commit_plan`], so every
    /// lifecycle write in the crate has exactly one implementation.
    pub fn transition(
        &mut self,
        id: Uuid,
        next: AppState,
        details: Option<&str>,
    ) -> Result<AppState> {
        self.commit_plan(id, &[(next, details)])?;
        Ok(next)
    }

    pub fn history(&self, id: Uuid) -> Result<Vec<LifecycleEvent>> {
        LifecycleRepository::new(&self.connection).history(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::coordinator::{
        decide, Action, Decision, Engine, Intent, LifecycleCoordinator, Plan, Presence, Problem,
        Request, Transition, Trigger,
    };

    fn states(decision: &Decision) -> Vec<AppState> {
        decision
            .transitions
            .iter()
            .map(|transition| transition.to)
            .collect()
    }

    /// The receipt the writer would have produced for `decision`.
    fn receipt(app_id: Uuid, decision: &Decision) -> Committed {
        Committed::new(
            app_id,
            decision
                .transitions
                .iter()
                .map(|transition| (transition.to, transition.details.clone()))
                .collect(),
        )
    }

    fn open(presence: Presence) -> Trigger {
        Trigger::Request {
            request: Request::Open,
            presence,
        }
    }

    fn spawn_decision() -> Decision {
        decide(
            AppState::Installed,
            Engine::WebKit,
            &open(Presence::NoRuntime),
        )
    }

    fn track_decision() -> Decision {
        decide(
            AppState::Active,
            Engine::Chromium,
            &open(Presence::LiveWindow { windows: 1 }),
        )
    }

    // --- Token allocation ---------------------------------------------------

    #[test]
    fn a_spawn_allocates_exactly_one_generation() {
        let mut coordinator = LifecycleCoordinator::new();
        let app = Uuid::new_v4();
        let decision = spawn_decision();
        assert_eq!(decision.intent, Intent::Spawn);

        let plan = coordinator
            .accept(receipt(app, &decision), decision)
            .expect("a matching receipt is accepted");
        let Plan::Act {
            transitions,
            action,
        } = plan
        else {
            panic!("expected an Act plan, got {plan:?}");
        };
        assert_eq!(transitions, vec![AppState::Launching]);
        let Action::Spawn { token } = action else {
            panic!("expected a spawn action");
        };
        assert_eq!(token.app_id, app);
        assert_eq!(token.generation, 1);
        assert_eq!(coordinator.allocated_generations(), 1);
        assert!(coordinator.is_current(&token));
        assert_eq!(coordinator.current_token(app), Some(token));
    }

    #[test]
    fn a_track_plan_allocates_exactly_one_generation() {
        let mut coordinator = LifecycleCoordinator::new();
        let app = Uuid::new_v4();
        let decision = track_decision();
        assert_eq!(decision.intent, Intent::Track);

        let plan = coordinator
            .accept(receipt(app, &decision), decision)
            .expect("a matching receipt is accepted");
        let Plan::Act {
            transitions,
            action,
        } = plan
        else {
            panic!("expected an Act plan, got {plan:?}");
        };
        assert!(transitions.is_empty(), "adoption writes nothing");
        let Action::Track { token } = action else {
            panic!("expected a track action");
        };
        assert_eq!(token.generation, 1);
        assert!(coordinator.is_current(&token));
    }

    #[test]
    fn nothing_consumes_no_generation() {
        let mut coordinator = LifecycleCoordinator::new();
        let app = Uuid::new_v4();
        let decision = decide(
            AppState::Active,
            Engine::Chromium,
            &Trigger::Observed(crate::core::coordinator::Observation::WindowAttributed {
                windows: 1,
            }),
        );
        assert!(decision.transitions.is_empty());
        assert_eq!(decision.intent, Intent::None);

        let plan = coordinator
            .accept(receipt(app, &decision), decision)
            .expect("an empty plan is accepted");
        assert_eq!(plan, Plan::Nothing);
        assert_eq!(coordinator.allocated_generations(), 0);
        assert_eq!(coordinator.current_token(app), None);
    }

    #[test]
    fn a_non_tracking_refusal_consumes_no_generation() {
        let mut coordinator = LifecycleCoordinator::new();
        let app = Uuid::new_v4();
        let decision = decide(
            AppState::Active,
            Engine::Chromium,
            &open(Presence::Gone { clean: Some(false) }),
        );
        assert_eq!(decision.intent, Intent::None);
        assert_eq!(states(&decision), vec![AppState::Crashed]);

        let plan = coordinator
            .accept(receipt(app, &decision), decision)
            .expect("a matching receipt is accepted");
        let Plan::Refused {
            transitions,
            track,
            problem,
        } = plan
        else {
            panic!("expected a refusal, got {plan:?}");
        };
        assert_eq!(transitions, vec![AppState::Crashed]);
        assert_eq!(track, None);
        assert_eq!(problem.title, "the application stopped unexpectedly");
        assert_eq!(coordinator.allocated_generations(), 0);
        assert_eq!(coordinator.current_token(app), None);
    }

    #[test]
    fn a_tracking_refusal_allocates_one_generation_and_starts_nothing() {
        let mut coordinator = LifecycleCoordinator::new();
        let app = Uuid::new_v4();
        let decision = decide(
            AppState::Active,
            Engine::Chromium,
            &open(Presence::LiveWindowless),
        );
        assert_eq!(decision.intent, Intent::Track);

        let plan = coordinator
            .accept(receipt(app, &decision), decision)
            .expect("a matching receipt is accepted");
        let Plan::Refused {
            transitions,
            track,
            problem,
        } = plan
        else {
            panic!("expected a tracking refusal, got {plan:?}");
        };
        assert_eq!(transitions, vec![AppState::Idle]);
        assert_eq!(problem.title, "the runtime has no window");
        let token = track.expect("a tracked runtime keeps an identity");
        assert_eq!(token.app_id, app);
        assert_eq!(coordinator.allocated_generations(), 1);
        // The token is identity only: `Refused` has no executable action field.
        assert!(coordinator.is_current(&token));
    }

    #[test]
    fn replacement_tokens_are_strictly_newer_and_invalidate_the_previous_one() {
        let mut coordinator = LifecycleCoordinator::new();
        let app = Uuid::new_v4();

        let Plan::Act {
            action: Action::Track { token: first_token },
            ..
        } = coordinator
            .accept(receipt(app, &track_decision()), track_decision())
            .expect("a matching receipt is accepted")
        else {
            panic!("expected a track plan");
        };

        let Plan::Act {
            action: Action::Track {
                token: second_token,
            },
            ..
        } = coordinator
            .accept(receipt(app, &track_decision()), track_decision())
            .expect("a matching receipt is accepted")
        else {
            panic!("expected a track plan");
        };

        assert!(second_token.generation > first_token.generation);
        assert!(!coordinator.is_current(&first_token));
        assert!(coordinator.is_current(&second_token));
        assert_eq!(coordinator.current_token(app), Some(second_token));
    }

    #[test]
    fn tokens_belong_to_their_own_application() {
        let mut coordinator = LifecycleCoordinator::new();
        let mail = Uuid::new_v4();
        let chat = Uuid::new_v4();

        for app in [mail, chat] {
            let decision = spawn_decision();
            coordinator
                .accept(receipt(app, &decision), decision)
                .expect("a matching receipt is accepted");
        }

        let mail_token = coordinator.current_token(mail).unwrap();
        let chat_token = coordinator.current_token(chat).unwrap();
        assert_eq!(mail_token.app_id, mail);
        assert_eq!(chat_token.app_id, chat);
        assert_ne!(mail_token.generation, chat_token.generation);
        assert!(coordinator.is_current(&mail_token));
        assert!(coordinator.is_current(&chat_token));
        // A token with the right generation but the wrong application is stale.
        assert!(
            !coordinator.is_current(&crate::core::coordinator::RuntimeToken {
                app_id: Uuid::new_v4(),
                generation: mail_token.generation,
            })
        );
    }

    #[test]
    fn generation_values_strictly_increase_across_applications() {
        let mut coordinator = LifecycleCoordinator::new();
        let mut seen = Vec::new();
        for _ in 0..4 {
            let app = Uuid::new_v4();
            let decision = spawn_decision();
            coordinator
                .accept(receipt(app, &decision), decision)
                .expect("a matching receipt is accepted");
            seen.push(coordinator.current_token(app).unwrap().generation);
        }
        assert!(seen.windows(2).all(|pair| pair[0] < pair[1]), "{seen:?}");
    }

    // --- Receipt binding ----------------------------------------------------

    #[test]
    fn a_receipt_for_a_different_plan_is_rejected_without_allocating() {
        let mut coordinator = LifecycleCoordinator::new();
        let app = Uuid::new_v4();
        let decision = spawn_decision();
        let forged = Committed::new(app, vec![(AppState::Error, None)]);

        let error = coordinator
            .accept(forged, decision)
            .expect_err("a receipt for another plan must be rejected");
        assert!(matches!(
            error,
            NexusError::CommittedDecisionMismatch { app_id, .. } if app_id == app
        ));
        assert_eq!(coordinator.allocated_generations(), 0);
        assert_eq!(coordinator.current_token(app), None);
    }

    #[test]
    fn a_receipt_with_different_details_is_rejected() {
        let mut coordinator = LifecycleCoordinator::new();
        let app = Uuid::new_v4();
        let decision = decide(
            AppState::Active,
            Engine::Chromium,
            &open(Presence::LiveWindowless),
        );
        assert_eq!(states(&decision), vec![AppState::Idle]);
        // Same state, different persisted reason: not the same plan.
        let forged = Committed::new(
            app,
            vec![(AppState::Idle, Some("a different reason".to_string()))],
        );

        let error = coordinator
            .accept(forged, decision)
            .expect_err("the reasons are part of the committed plan");
        assert!(matches!(
            error,
            NexusError::CommittedDecisionMismatch { .. }
        ));
        assert_eq!(coordinator.allocated_generations(), 0);
    }

    #[test]
    fn a_spawn_without_a_launch_transition_is_rejected() {
        let mut coordinator = LifecycleCoordinator::new();
        let app = Uuid::new_v4();

        // Empty receipt: a spawn with no row at all.
        let empty = Decision {
            transitions: Vec::new(),
            intent: Intent::Spawn,
            problem: None,
        };
        let error = coordinator
            .accept(Committed::new(app, Vec::new()), empty)
            .expect_err("a spawn must have recorded its launch");
        assert!(matches!(
            error,
            NexusError::CommittedDecisionMismatch { .. }
        ));

        // Non-empty receipt that does not end in the launch transition.
        let decision = Decision {
            transitions: vec![Transition {
                to: AppState::Error,
                details: None,
            }],
            intent: Intent::Spawn,
            problem: None,
        };
        let error = coordinator
            .accept(receipt(app, &decision), decision)
            .expect_err("a spawn must end in `Launching` or `Recovering`");
        assert!(matches!(
            error,
            NexusError::CommittedDecisionMismatch { .. }
        ));
        assert_eq!(coordinator.allocated_generations(), 0);
    }

    #[test]
    fn an_exact_receipt_is_accepted() {
        let mut coordinator = LifecycleCoordinator::new();
        let app = Uuid::new_v4();
        let decision = spawn_decision();
        let plan = coordinator
            .accept(receipt(app, &decision), decision)
            .expect("the writer's own receipt is accepted");
        assert!(matches!(
            plan,
            Plan::Act {
                action: Action::Spawn { .. },
                ..
            }
        ));
    }

    // --- Plan invariants ----------------------------------------------------

    #[test]
    fn a_recorded_state_change_yields_an_act_without_action() {
        let mut coordinator = LifecycleCoordinator::new();
        let app = Uuid::new_v4();
        let decision = decide(
            AppState::Launching,
            Engine::WebKit,
            &Trigger::Observed(crate::core::coordinator::Observation::LoadFailed {
                message: "blocked".to_string(),
            }),
        );
        assert_eq!(decision.intent, Intent::None);

        let plan = coordinator
            .accept(receipt(app, &decision), decision)
            .expect("a matching receipt is accepted");
        assert_eq!(
            plan,
            Plan::Act {
                transitions: vec![AppState::Error],
                action: Action::None,
            }
        );
        assert_eq!(coordinator.allocated_generations(), 0);
    }

    #[test]
    fn a_problem_without_an_edge_writes_nothing_and_is_refused() {
        let mut coordinator = LifecycleCoordinator::new();
        let app = Uuid::new_v4();
        let decision = decide(
            AppState::Active,
            Engine::Chromium,
            &Trigger::Observed(crate::core::coordinator::Observation::RuntimeEnded { clean: None }),
        );
        assert!(decision.transitions.is_empty());

        let plan = coordinator
            .accept(receipt(app, &decision), decision)
            .expect("an empty plan is accepted");
        let Plan::Refused {
            transitions,
            track,
            problem,
        } = plan
        else {
            panic!("expected a refusal");
        };
        assert!(transitions.is_empty());
        assert_eq!(track, None);
        assert_eq!(problem.title, "the runtime exit could not be classified");
    }

    /// `Spawn` with a problem is a planner invariant violation. The arm binds
    /// `Intent::None` unconditionally, so no token is allocated and no action
    /// is produced in **either** build; the `debug_assert!` only decides whether
    /// the bug is reported loudly. This test asserts the safety property itself,
    /// so it is meaningful in debug and release alike.
    #[test]
    fn a_spawn_with_a_problem_never_spawns_or_allocates_in_any_build() {
        let mut coordinator = LifecycleCoordinator::new();
        let app = Uuid::new_v4();
        let decision = Decision {
            transitions: vec![Transition {
                to: AppState::Launching,
                details: None,
            }],
            intent: Intent::Spawn,
            problem: Some(Problem {
                title: "impossible".to_string(),
                message: "a spawn cannot carry a problem".to_string(),
            }),
        };
        let receipt = receipt(app, &decision);

        // Debug: the invariant assertion fires before any allocation.
        // Release: the assertion is compiled out and a refusal is returned.
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            coordinator.accept(receipt, decision)
        }));

        match outcome {
            Ok(Ok(plan)) => assert_eq!(
                plan,
                Plan::Refused {
                    transitions: vec![AppState::Launching],
                    track: None,
                    problem: Problem {
                        title: "impossible".to_string(),
                        message: "a spawn cannot carry a problem".to_string(),
                    },
                },
                "release must downgrade the invalid spawn to a non-tracking refusal"
            ),
            Ok(Err(error)) => panic!("expected a refusal, got a checked error: {error:?}"),
            Err(_) => {
                // A panic is expected only when the invariant check is compiled
                // in; a release build must never report this bug by panicking.
                if !cfg!(debug_assertions) {
                    panic!("only a debug build reports the planner invariant by panicking");
                }
            }
        }

        // The safety property is identical in both builds.
        assert_eq!(coordinator.allocated_generations(), 0);
        assert_eq!(coordinator.current_token(app), None);
    }

    /// `Spawn` with a problem is a planner invariant violation, enforced by a
    /// `debug_assert!` and failing safe (no spawn, no token) in release. The
    /// test is therefore only meaningful when debug assertions are on.
    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "decide returned Spawn with a problem")]
    fn a_spawn_with_a_problem_is_a_programming_error() {
        let mut coordinator = LifecycleCoordinator::new();
        let app = Uuid::new_v4();
        let decision = Decision {
            transitions: vec![Transition {
                to: AppState::Launching,
                details: Some("impossible".to_string()),
            }],
            intent: Intent::Spawn,
            problem: Some(Problem {
                title: "impossible".to_string(),
                message: "a spawn cannot carry a problem".to_string(),
            }),
        };
        let _ = coordinator.accept(receipt(app, &decision), decision);
    }

    #[test]
    fn plan_shapes_are_reachable_only_in_documented_form() {
        let mut coordinator = LifecycleCoordinator::new();
        let app = Uuid::new_v4();

        // Act with empty transitions: adoption only.
        let adopt = track_decision();
        match coordinator
            .accept(receipt(app, &adopt), adopt)
            .expect("a matching receipt is accepted")
        {
            Plan::Act {
                transitions,
                action: Action::Track { .. },
            } => assert!(transitions.is_empty()),
            other => panic!("unexpected plan shape: {other:?}"),
        }

        // Refused always carries exactly one problem and never an action.
        let refused = decide(
            AppState::Unloading,
            Engine::Chromium,
            &open(Presence::LiveWindow { windows: 1 }),
        );
        match coordinator
            .accept(receipt(app, &refused), refused)
            .expect("a matching receipt is accepted")
        {
            Plan::Refused {
                transitions,
                track,
                problem,
            } => {
                assert!(transitions.is_empty());
                assert_eq!(track, None);
                assert!(!problem.title.is_empty());
            }
            other => panic!("unexpected plan shape: {other:?}"),
        }
    }

    #[test]
    fn stale_tokens_are_recognisable_after_replacement() {
        let mut coordinator = LifecycleCoordinator::new();
        let app = Uuid::new_v4();
        let decision = spawn_decision();
        let Plan::Act {
            action: Action::Spawn { token: first },
            ..
        } = coordinator
            .accept(receipt(app, &decision), decision)
            .expect("a matching receipt is accepted")
        else {
            panic!("expected a spawn");
        };

        let second_decision = decide(
            AppState::Installed,
            Engine::WebKit,
            &Trigger::Request {
                request: Request::Recover,
                presence: Presence::NoRuntime,
            },
        );
        let Plan::Act {
            action: Action::Spawn { token: second },
            ..
        } = coordinator
            .accept(receipt(app, &second_decision), second_decision)
            .expect("a matching receipt is accepted")
        else {
            panic!("expected a spawn");
        };

        assert!(!coordinator.is_current(&first));
        assert!(coordinator.is_current(&second));
    }
}
