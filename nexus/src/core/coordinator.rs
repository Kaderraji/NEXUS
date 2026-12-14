//! Pure lifecycle decision model and the coordinator's token-ownership boundary.
//!
//! Implements the contract in
//! `research/phase-2b.4/PHASE2B_4_ARCHITECTURE_AUDIT.md` §8.13, as clarified by
//! `M0_A_1_CONTRACT_REVIEW.md` and amended by `M1_2_CONTRACT_AMENDMENT.md`: one
//! pure planner ([`decide`]) and one place that allocates runtime identities
//! ([`LifecycleCoordinator::accept`]).
//!
//! Persistence is the writer's job, not this module's: `accept` consumes the
//! [`Committed`] receipt that `AppRegistry::commit_plan` mints only after a
//! durable write, and rejects a receipt that does not describe exactly the
//! presented plan. Both adapters (`chromium` and `ui::app_window`) call it on the
//! GLib main context; it owns no `WebView`, no `Child`, no GTK object, no window,
//! no timer and no thread, and it reads no database, filesystem or clock.
//!
//! Two deliberate, documented deviations from the literal audit text:
//!
//! * [`Trigger::Request`] and [`Trigger::Reconcile`] are struct variants carrying
//!   the probe's [`Presence`], because §8.13.2 requires the evidence to travel
//!   inside the trigger. A unit `Request(Request)` could not express the probe
//!   result without reintroducing a fourth `decide` parameter.
//! * `Launching`/`Recovering` + `LiveWindowless` cannot record `Idle`: the state
//!   machine does not allow `Launching -> Idle` or `Recovering -> Idle`. The
//!   decision records nothing and keeps tracking the live runtime instead of
//!   inventing an invalid edge.

use std::collections::HashMap;

use uuid::Uuid;

use crate::core::app_registry::Committed;
use crate::core::lifecycle::AppState;
use crate::error::{NexusError, Result};

/// Which mechanics an application runs on. `Auto` is resolved before the
/// coordinator is asked, so the decision model always sees a concrete engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Engine {
    WebKit,
    Chromium,
}

/// Proof the engine gathered for a probe. The coordinator never invents
/// presence; it only interprets the result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Presence {
    /// No process or embedded runtime exists.
    NoRuntime,
    /// A verified runtime exists and owns at least one attributed window.
    LiveWindow { windows: usize },
    /// A verified runtime exists but owns no attributable window. Chromium only.
    LiveWindowless,
    /// The runtime ended; `clean` is `None` when the evidence is unavailable.
    Gone { clean: Option<bool> },
    /// The probe could not establish whether a runtime exists, or whether it
    /// belongs to this application. Never absence, never ownership.
    Uncertain { reason: Uncertainty },
}

/// Why a [`Presence::Uncertain`] probe could not decide.
///
/// `Copy` and free of strings so [`Presence`] keeps its `Copy` contract and
/// `decide_request` can keep taking it by value. Diagnostic detail (which path
/// failed) is logged by the adapter; the pure table reports a fixed problem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Uncertainty {
    /// A process carries the profile marker but is not provably the main one.
    CandidateUnproven { count: u8 },
    /// More than one verified main process exists for the profile.
    MultipleCandidates { count: u8 },
    /// `SingletonLock` names a live PID that is not a verified main process.
    SingletonOwnerUnverified { pid: u32 },
    /// Inspection could not complete (`/proc`, tool failure, timeout).
    EvidenceUnavailable,
    /// The engine cannot attribute a window at all (no X11 capability).
    AttributionUnavailable,
    /// One PID was read with two different start times in one inspection.
    ConflictingIdentity,
}

/// Opaque, adapter-supplied identity of a process or runtime instance.
///
/// The coordinator never interprets these fields; the adapter decides what
/// `handle` and `incarnation` mean (PID and start ticks for Chromium, a view id
/// and epoch for WebKit). `incarnation` is what rules out reuse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct RuntimeIdentity {
    pub handle: u64,
    pub incarnation: u64,
}

/// What is left of a runtime after its callback token is retired.
///
/// Retirement ends authorization, not existence. This record lets a later
/// probe revalidate the runtime instead of treating the process as foreign or
/// as absent. It is process-local and never persisted.
///
/// M3.1's record also carries the adapter's `brand` and `profile`; those are
/// engine and storage facts the coordinator never reads, so they stay with the
/// adapter's runtime entry (M3.3). The identity stored here is opaque on
/// purpose: the coordinator can preserve and compare it, not interpret it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastKnownRuntime {
    pub app_id: Uuid,
    /// The generation that was retired; never reused or reallocated.
    pub retired_generation: u64,
    /// The verified identity at retirement, when the adapter had one.
    pub identity: Option<RuntimeIdentity>,
}

/// A runtime this coordinator instance has started or adopted.
///
/// Process-local, never persisted. The generation is allocated by
/// [`LifecycleCoordinator::allocate`] and only after a commit was accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RuntimeToken {
    pub app_id: Uuid,
    pub generation: u64,
}

/// What the user asked for. Recover and Open select the same evidence rows; the
/// audit's table makes no outcome distinction between them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    Open,
    Recover,
}

/// What a backend observed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Observation {
    /// Chromium launch outcome. `windows == 0` is not evidence of anything.
    LaunchAccepted {
        windows: usize,
    },
    /// `alive` records whether the failed launch left a process running. The
    /// coordinator never kills it.
    LaunchFailed {
        reason: String,
        alive: bool,
    },
    WindowAttributed {
        windows: usize,
    },
    WindowGone,
    /// Process exit (Chromium) or web-process end (WebKit).
    RuntimeEnded {
        clean: Option<bool>,
    },
    /// WebKit only.
    LoadFinished {
        url_ok: bool,
    },
    /// WebKit only.
    LoadFailed {
        message: String,
    },
    /// WebKit only: the download that took over a launch navigation ended.
    ///
    /// This is the only observation that can complete a launch whose page was
    /// replaced by a download. `saved` is true only when the file was
    /// published, so a failed or cancelled transfer can never be read as a
    /// completed launch.
    DownloadOutcome {
        saved: bool,
    },
    /// WebKit only: the adapter closed the window and destroyed the embedded
    /// runtime on purpose. This is not a web-process observation and never
    /// means the same thing as Chromium's `WindowGone` (runtime still alive).
    WindowClosed,
}

/// Why [`decide`] was called. Selects an evidence row; confers no write rights
/// and carries the evidence itself, so `decide` needs no fourth parameter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trigger {
    /// A user request plus the presence the adapter probed for it.
    Request {
        request: Request,
        presence: Presence,
    },
    /// An adapter reported a runtime fact.
    Observed(Observation),
    /// The startup pass over one row that claims a runtime.
    Reconcile { presence: Presence },
}

/// One validated step. `details` is the human-readable reason stored with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transition {
    pub to: AppState,
    pub details: Option<String>,
}

/// The obligation a decision names. Pure data: it never identifies a runtime
/// instance, so `decide` can return it without a counter, a clock or a registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    /// Nothing may be started and no runtime is bound.
    None,
    /// A new runtime must be started.
    Spawn,
    /// A verified live runtime must be bound for monitoring; start nothing.
    Track,
}

/// The pure result. `decide` returns this and nothing else; it is never
/// persisted and it contains no token, directly or indirectly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    /// Ordered; each step is valid from the state the previous step produced.
    pub transitions: Vec<Transition>,
    pub intent: Intent,
    pub problem: Option<Problem>,
}

/// An operational failure surfaced to the user and the log. Never a lifecycle
/// state and never stored in `lifecycle_events`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub title: String,
    pub message: String,
}

/// The executable action, produced by the coordinator on acceptance. This is
/// the only type that names a runtime instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Recorded (possibly nothing); nothing may be started.
    None,
    /// Start a new runtime; `token` was allocated by the coordinator.
    Spawn { token: RuntimeToken },
    /// Bind an existing verified runtime for monitoring. Starts nothing: no
    /// process is spawned, signalled or focused.
    Track { token: RuntimeToken },
}

/// What the caller receives. Every `transitions` entry has been committed before
/// this value exists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
    /// No transition, no token, no action, no problem.
    Nothing,
    /// `transitions` were committed (may be empty) and the adapter may perform
    /// `action` (`None` = recorded, nothing to start). No problem to show.
    Act {
        transitions: Vec<AppState>,
        action: Action,
    },
    /// `transitions` were committed (may be empty) and `problem` must be shown
    /// or logged. The adapter **must not start a runtime**. A token is present
    /// only when a live runtime was found and must keep being observed rather
    /// than duplicated.
    Refused {
        transitions: Vec<AppState>,
        track: Option<RuntimeToken>,
        problem: Problem,
    },
}

/// Owns the only monotonic generation counter and the current token per
/// application.
///
/// It does not hold an `AppRegistry`: it consumes the writer-minted [`Committed`]
/// receipt instead, so a token is never minted for a decision whose transitions
/// were not durably written.
#[derive(Debug)]
pub struct LifecycleCoordinator {
    generations: u64,
    current: HashMap<Uuid, RuntimeToken>,
    /// Identity of runtimes whose token was retired but whose process may exist.
    retained: HashMap<Uuid, LastKnownRuntime>,
}

impl LifecycleCoordinator {
    pub fn new() -> Self {
        Self {
            generations: 0,
            current: HashMap::new(),
            retained: HashMap::new(),
        }
    }

    /// One generation per token, strictly increasing, never from a clock.
    fn allocate(&mut self, app_id: Uuid) -> RuntimeToken {
        self.generations += 1;
        RuntimeToken {
            app_id,
            generation: self.generations,
        }
    }

    /// The only path in the crate that can mint a token. It consumes a receipt
    /// produced by the writer and verifies that the receipt describes exactly
    /// this plan before allocating anything.
    ///
    /// The binding check is a checked error in every build: a `debug_assert!`
    /// disappears in release and would start a runtime whose rows were never
    /// written as planned.
    pub fn accept(&mut self, committed: Committed, decision: Decision) -> Result<Plan> {
        self.accept_inner(None, None, committed, decision)
    }

    /// Accepts a plan produced by a known runtime instance.
    ///
    /// `origin` must still be the current token for its application. A retired
    /// or replaced generation is rejected before anything is allocated, retired
    /// or cleared, so a delayed callback from an older runtime cannot retire the
    /// runtime that replaced it. `identity` is the adapter's verified identity
    /// at the moment of the plan; it is retained only when the plan retires the
    /// token, so a later probe can revalidate the process instead of treating it
    /// as foreign or absent.
    pub fn accept_for(
        &mut self,
        origin: &RuntimeToken,
        identity: Option<RuntimeIdentity>,
        committed: Committed,
        decision: Decision,
    ) -> Result<Plan> {
        self.accept_inner(Some(*origin), identity, committed, decision)
    }

    fn accept_inner(
        &mut self,
        origin: Option<RuntimeToken>,
        identity: Option<RuntimeIdentity>,
        committed: Committed,
        decision: Decision,
    ) -> Result<Plan> {
        let planned: Vec<(AppState, Option<String>)> = decision
            .transitions
            .iter()
            .map(|transition| (transition.to, transition.details.clone()))
            .collect();
        if committed.steps() != planned.as_slice() {
            return Err(NexusError::CommittedDecisionMismatch {
                app_id: committed.app_id(),
                reason: "the receipt does not describe the planned transitions".to_string(),
            });
        }
        // A spawn must have committed the launch row it will occupy; the table
        // always ends such a plan in `Launching` or `Recovering`, and accepting
        // anything else would start a runtime that no row claims.
        let has_launch = matches!(
            committed.steps().last(),
            Some((AppState::Launching, _)) | Some((AppState::Recovering, _))
        );
        if decision.intent == Intent::Spawn && !has_launch {
            return Err(NexusError::CommittedDecisionMismatch {
                app_id: committed.app_id(),
                reason: "a spawn plan must end in its launch transition".to_string(),
            });
        }

        let app_id = committed.app_id();
        let committed_states = committed.into_states();

        // A `Spawn` that also carries a problem would start nothing, so it is a
        // non-tracking refusal and must not mint (§8.13.4).
        let intent = match (decision.intent, &decision.problem) {
            (Intent::Spawn, Some(_)) => {
                debug_assert!(false, "decide returned Spawn with a problem");
                Intent::None
            }
            (intent, _) => intent,
        };

        let terminal_state = committed_states
            .last()
            .copied()
            .filter(|state| is_terminal(*state));

        // Admission: a callback may only act for the generation that is still
        // current. A repeated terminal retirement of the *same* retired
        // generation is a no-op (retirement is idempotent); any other stale
        // token is rejected before it can touch its successor.
        let mut already_retired = false;
        if let Some(origin) = origin {
            if self.current.get(&origin.app_id) != Some(&origin) {
                let idempotent = intent == Intent::None
                    && terminal_state.is_some()
                    && self
                        .retained
                        .get(&origin.app_id)
                        .map(|record| record.retired_generation)
                        == Some(origin.generation);
                if !idempotent {
                    return Err(NexusError::StaleRuntimeToken {
                        app_id: origin.app_id,
                        generation: origin.generation,
                    });
                }
                already_retired = true;
            }
        }

        let token = match intent {
            Intent::None => None,
            Intent::Spawn | Intent::Track => Some(self.allocate(app_id)),
        };
        if let Some(token) = token {
            // A newly bound runtime supersedes both the previous token and any
            // retained identity of an earlier runtime.
            self.current.insert(app_id, token);
            self.retained.remove(&app_id);
        } else if !already_retired {
            if let (Some(origin), Some(_)) = (origin, terminal_state) {
                // Retirement happens only after the terminal plan committed and
                // its receipt was validated above. `origin` was admitted as the
                // current generation, so this can never retire a newer one.
                self.current.remove(&app_id);
                self.retained.insert(
                    app_id,
                    LastKnownRuntime {
                        app_id,
                        retired_generation: origin.generation,
                        identity,
                    },
                );
            }
        }

        Ok(match (intent, decision.problem, token) {
            (Intent::None, None, _) if committed_states.is_empty() => Plan::Nothing,
            (Intent::None, None, _) => Plan::Act {
                transitions: committed_states,
                action: Action::None,
            },
            (Intent::None, Some(problem), _) => Plan::Refused {
                transitions: committed_states,
                track: None,
                problem,
            },
            (Intent::Spawn, None, Some(token)) => Plan::Act {
                transitions: committed_states,
                action: Action::Spawn { token },
            },
            (Intent::Spawn, None, None)
            | (Intent::Spawn, Some(_), _)
            | (Intent::Track, None, None) => unreachable!("token-bearing intents allocate above"),
            (Intent::Track, None, Some(token)) => Plan::Act {
                transitions: committed_states,
                action: Action::Track { token },
            },
            (Intent::Track, Some(problem), track) => Plan::Refused {
                transitions: committed_states,
                track,
                problem,
            },
        })
    }

    /// Whether `token` is still the current identity for its application. A
    /// stale token must be dropped before any state read or write.
    pub fn is_current(&self, token: &RuntimeToken) -> bool {
        self.current.get(&token.app_id) == Some(token)
    }

    /// The current token for `app_id`, if this coordinator bound a runtime.
    pub fn current_token(&self, app_id: Uuid) -> Option<RuntimeToken> {
        self.current.get(&app_id).copied()
    }

    /// How many generations have been allocated. Test and diagnostic only; the
    /// counter is process-local and is never persisted.
    pub fn allocated_generations(&self) -> u64 {
        self.generations
    }

    /// What is left of a runtime whose token was retired, if it may still exist.
    ///
    /// Returns `None` while a token is current: a live binding supersedes the
    /// record, and two sources of truth for the same application are worse than
    /// none. The record stays after a retirement so the next request probe can
    /// revalidate PID, incarnation and ownership before adopting or refusing.
    pub fn last_known_runtime(&self, app_id: Uuid) -> Option<&LastKnownRuntime> {
        if self.current.contains_key(&app_id) {
            return None;
        }
        self.retained.get(&app_id)
    }

    /// Drops a retained identity after a probe classified it (adopted, verified
    /// dead, or foreign). Does not touch a current token.
    pub fn clear_retained(&mut self, app_id: Uuid) {
        self.retained.remove(&app_id);
    }

    /// The one entry point for an observation from a runtime instance.
    ///
    /// Two filters run before the decision table, and neither reads nor writes
    /// application state:
    ///
    /// 1. the token must still be current — a retired or replaced generation is
    ///    rejected, never applied to its successor;
    /// 2. the observation must exist for the engine — a Chromium-only or
    ///    WebKit-only fact is a programming error, not a lifecycle event.
    ///
    /// `decide_observed` remains total as a second line of defence: called
    /// directly, an unsupported pair still produces no transition, no intent and
    /// no problem.
    pub fn observe(
        &self,
        token: &RuntimeToken,
        state: AppState,
        engine: Engine,
        observation: &Observation,
    ) -> Result<Decision> {
        if !self.is_current(token) {
            return Err(NexusError::StaleRuntimeToken {
                app_id: token.app_id,
                generation: token.generation,
            });
        }
        if !observation_is_supported(engine, observation) {
            return Err(NexusError::UnsupportedObservation {
                engine: format!("{engine:?}"),
                observation: observation_kind(observation).to_string(),
            });
        }
        Ok(decide_observed(state, engine, observation))
    }
}

/// Which observations each engine can actually produce (§M3 §6).
///
/// WebKit has no external process and no X11 attribution, so it can never
/// observe a launch outcome or a window. Chromium is an external browser with no
/// page lifecycle, so it can never observe a load.
pub fn observation_is_supported(engine: Engine, observation: &Observation) -> bool {
    match engine {
        Engine::WebKit => matches!(
            observation,
            Observation::LoadFinished { .. }
                | Observation::LoadFailed { .. }
                | Observation::DownloadOutcome { .. }
                | Observation::RuntimeEnded { .. }
                | Observation::WindowClosed
        ),
        Engine::Chromium => matches!(
            observation,
            Observation::LaunchAccepted { .. }
                | Observation::LaunchFailed { .. }
                | Observation::WindowAttributed { .. }
                | Observation::WindowGone
                | Observation::RuntimeEnded { .. }
        ),
    }
}

fn observation_kind(observation: &Observation) -> &'static str {
    match observation {
        Observation::LaunchAccepted { .. } => "LaunchAccepted",
        Observation::LaunchFailed { .. } => "LaunchFailed",
        Observation::WindowAttributed { .. } => "WindowAttributed",
        Observation::WindowGone => "WindowGone",
        Observation::RuntimeEnded { .. } => "RuntimeEnded",
        Observation::LoadFinished { .. } => "LoadFinished",
        Observation::LoadFailed { .. } => "LoadFailed",
        Observation::DownloadOutcome { .. } => "DownloadOutcome",
        Observation::WindowClosed => "WindowClosed",
    }
}

/// A committed state that ends the runtime and therefore the callback token.
/// `Idle` is deliberately absent: the process is alive and must stay trackable.
fn is_terminal(state: AppState) -> bool {
    matches!(
        state,
        AppState::Unloaded | AppState::Crashed | AppState::Error
    )
}

impl Default for LifecycleCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

// --- Problem titles -------------------------------------------------------

const WINDOWLESS_RUNTIME: &str = "the runtime has no window";
const UNEXPECTED_END: &str = "the application stopped unexpectedly";
const UNCLASSIFIED_END: &str = "the runtime exit could not be classified";
const STALE_LAUNCH: &str = "the launch never completed";
const STILL_UNLOADING: &str = "the application is still unloading";
const UNAVAILABLE_EVIDENCE: &str = "runtime evidence unavailable";
const UNSUPPORTED_EVIDENCE: &str = "unsupported runtime evidence";
const RUNTIME_NOT_ADOPTED: &str = "a runtime exists that NEXUS did not start";
const CANDIDATE_UNPROVEN: &str = "a runtime may already exist";
const MULTIPLE_CANDIDATES: &str = "several runtimes match this application";
const SINGLETON_OWNER_UNVERIFIED: &str = "a runtime may be starting";
const ATTRIBUTION_UNAVAILABLE: &str = "window attribution is unavailable";
const CONFLICTING_IDENTITY: &str = "runtime identity changed during inspection";

// --- Pure decision --------------------------------------------------------

/// The lifecycle decision model: pure, total and free-standing.
///
/// It is a free function so it cannot reach a generation counter, a registry, a
/// clock, the filesystem or the UI. It returns the transitions to record and the
/// [`Intent`] — never a [`RuntimeToken`].
pub fn decide(state: AppState, engine: Engine, trigger: &Trigger) -> Decision {
    match trigger {
        Trigger::Request { request, presence } => {
            decide_request(state, engine, *request, *presence)
        }
        Trigger::Observed(observation) => decide_observed(state, engine, observation),
        Trigger::Reconcile { presence } => decide_reconcile(state, engine, *presence),
    }
}

fn decide_request(
    state: AppState,
    engine: Engine,
    request: Request,
    presence: Presence,
) -> Decision {
    let why = match request {
        Request::Open => "open requested",
        Request::Recover => "recovery requested",
    };

    // An embedded WebKit runtime is created and destroyed with this process, so
    // a probe can only answer `NoRuntime` (§8.8). Any other presence is an
    // adapter contract violation: never guess, never start.
    if engine == Engine::WebKit && presence != Presence::NoRuntime {
        return refused(problem(
            UNSUPPORTED_EVIDENCE,
            "an embedded WebKit runtime cannot be probed for presence; no runtime was started",
        ));
    }

    // Uncertainty is uniform in every state: it is not absence, not ownership
    // and not permission to launch. Nothing is recorded, so the row and any
    // retained identity survive for the next probe.
    if let Presence::Uncertain { reason } = presence {
        return refused(uncertainty_problem(reason));
    }

    match state {
        AppState::Installed => match presence {
            Presence::NoRuntime | Presence::Gone { .. } => spawned(vec![step(AppState::Launching, why)]),
            // NEXUS has no lifecycle claim to repair here; adopting a runtime it
            // never started would create a row for something outside its purview.
            Presence::LiveWindow { .. } => refused(problem(
                RUNTIME_NOT_ADOPTED,
                "a positively attributed runtime already exists for this application, but NEXUS did not start it; it was left untouched",
            )),
            // `Installed` has no lifecycle claim to repair. Tracking the
            // windowless runtime would allocate a generation the table may
            // never use again: `Installed + LiveWindow` is refused, so an
            // appearing window could never re-bind it. Refuse without a token
            // and leave the process untouched (M5.3).
            Presence::LiveWindowless => refused(problem(
                WINDOWLESS_RUNTIME,
                "a live windowless runtime already exists for this application, but NEXUS has no lifecycle claim for it; it was left untouched",
            )),
            Presence::Uncertain { .. } => unreachable!("handled above"),
        },
        // A positive runtime that outlived a terminal row is this application's
        // runtime. Re-bind it: no process is started, none is stopped. This is
        // the path a later probe takes after a terminal `Error`.
        AppState::Unloaded | AppState::Error => match presence {
            Presence::NoRuntime | Presence::Gone { .. } => spawned(vec![step(AppState::Launching, why)]),
            Presence::LiveWindow { .. } => tracked(vec![
                step(
                    AppState::Launching,
                    "re-binding a positively attributed runtime",
                ),
                step(
                    AppState::Active,
                    "the existing runtime owns a window",
                ),
            ]),
            Presence::LiveWindowless => refused_tracking(
                Vec::new(),
                problem(
                    WINDOWLESS_RUNTIME,
                    "a live windowless runtime already exists for this application; NEXUS will not duplicate it",
                ),
            ),
            Presence::Uncertain { .. } => unreachable!("handled above"),
        },
        AppState::Crashed => match presence {
            Presence::NoRuntime | Presence::Gone { clean: Some(_) } => {
                spawned(vec![step(AppState::Recovering, "recovering a crashed application")])
            }
            Presence::Gone { clean: None } => unavailable_evidence(),
            Presence::LiveWindow { .. } => tracked(vec![
                step(AppState::Recovering, "a verified runtime is still alive"),
                step(AppState::Active, "window attributed to the adopted runtime"),
            ]),
            // `Crashed -> Recovering` is the only edge; `Idle` is unreachable
            // from here, so record the recovery and keep observing instead.
            Presence::LiveWindowless => refused_tracking(
                vec![step(AppState::Recovering, "a windowless runtime is still alive")],
                problem(
                    WINDOWLESS_RUNTIME,
                    "the surviving runtime has no window; NEXUS will observe it instead of duplicating it",
                ),
            ),
            Presence::Uncertain { .. } => unreachable!("handled above"),
        },
        // A row that claims a launch is in flight but no runtime exists: the
        // launch never completed (D2). `Error` is the documented outcome.
        AppState::Launching | AppState::Recovering => match presence {
            Presence::NoRuntime | Presence::Gone { clean: Some(_) } => refused_with(
                vec![step(AppState::Error, "the recorded launch never completed")],
                problem(
                    STALE_LAUNCH,
                    "the recorded launch never produced a runtime; open the application again",
                ),
            ),
            Presence::Gone { clean: None } => unavailable_evidence(),
            Presence::LiveWindow { .. } => tracked(vec![step(
                AppState::Active,
                "the launch's runtime is alive and owns a window",
            )]),
            // `Launching`/`Recovering -> Idle` is not an allowed edge. Record
            // nothing, keep the live runtime observed, and report the problem.
            Presence::LiveWindowless => refused_tracking(
                Vec::new(),
                problem(
                    WINDOWLESS_RUNTIME,
                    "the launch produced a windowless runtime; NEXUS will observe it instead of duplicating it",
                ),
            ),
            Presence::Uncertain { .. } => unreachable!("handled above"),
        },
        AppState::Active => match presence {
            Presence::LiveWindow { .. } => tracked(Vec::new()),
            Presence::LiveWindowless => refused_tracking(
                vec![step(AppState::Idle, "the running window was gone")],
                problem(
                    WINDOWLESS_RUNTIME,
                    "the runtime is alive without a window; NEXUS will not duplicate or terminate it",
                ),
            ),
            Presence::NoRuntime | Presence::Gone { clean: Some(true) } => spawned(vec![
                step(AppState::Unloading, "the runtime ended cleanly"),
                step(AppState::Unloaded, "the runtime is gone"),
                step(AppState::Launching, why),
            ]),
            Presence::Gone { clean: Some(false) } => refused_with(
                vec![step(AppState::Crashed, "the runtime stopped unexpectedly")],
                problem(
                    UNEXPECTED_END,
                    "the runtime stopped unexpectedly; recover the application explicitly",
                ),
            ),
            Presence::Gone { clean: None } => unavailable_evidence(),
            Presence::Uncertain { .. } => unreachable!("handled above"),
        },
        AppState::Idle => match presence {
            Presence::LiveWindow { .. } => tracked(vec![step(
                AppState::Active,
                "the idle runtime owns a window again",
            )]),
            Presence::LiveWindowless => refused_tracking(
                Vec::new(),
                problem(
                    WINDOWLESS_RUNTIME,
                    "the runtime is alive without a window; NEXUS will not duplicate or terminate it",
                ),
            ),
            Presence::NoRuntime | Presence::Gone { clean: Some(true) } => spawned(vec![
                step(AppState::Unloading, "the idle runtime ended cleanly"),
                step(AppState::Unloaded, "the runtime is gone"),
                step(AppState::Launching, why),
            ]),
            Presence::Gone { clean: Some(false) } => spawned(vec![
                step(AppState::Crashed, "the idle runtime stopped unexpectedly"),
                step(AppState::Recovering, "recovering the crashed runtime"),
            ]),
            Presence::Gone { clean: None } => unavailable_evidence(),
            Presence::Uncertain { .. } => unreachable!("handled above"),
        },
        AppState::Unloading => match presence {
            Presence::LiveWindow { .. } | Presence::LiveWindowless => refused(problem(
                STILL_UNLOADING,
                "the application is still unloading; wait for it to finish",
            )),
            Presence::NoRuntime | Presence::Gone { clean: Some(_) } => spawned(vec![
                step(AppState::Unloaded, "the runtime is gone"),
                step(AppState::Launching, why),
            ]),
            Presence::Gone { clean: None } => unavailable_evidence(),
            Presence::Uncertain { .. } => unreachable!("handled above"),
        },
    }
}

fn decide_observed(state: AppState, engine: Engine, observation: &Observation) -> Decision {
    // Engine facts are not interchangeable (§M3 §6). An unsupported pair is a
    // programming error; recording nothing keeps this function total and means a
    // direct caller cannot mutate state through it.
    if !observation_is_supported(engine, observation) {
        return nothing();
    }

    match state {
        AppState::Launching | AppState::Recovering => match observation {
            Observation::LaunchAccepted { windows } => {
                if *windows > 0 {
                    recorded(vec![step(AppState::Active, "the launch produced a window")])
                } else {
                    // A successful launch without a window yet is not evidence of
                    // anything; absence of observation is not evidence.
                    nothing()
                }
            }
            Observation::WindowAttributed { .. } => {
                recorded(vec![step(AppState::Active, "a window was attributed")])
            }
            Observation::LaunchFailed { alive, .. } => recorded(vec![step(
                AppState::Error,
                if *alive {
                    "the launch failed; the process was left running"
                } else {
                    "the launch failed"
                },
            )]),
            Observation::RuntimeEnded { .. } => recorded(vec![step(
                AppState::Error,
                "the runtime ended before the launch completed",
            )]),
            Observation::LoadFinished { url_ok } => {
                if *url_ok {
                    recorded(vec![step(AppState::Active, "the page finished loading")])
                } else {
                    nothing()
                }
            }
            // A launch whose navigation was replaced by a download has no page
            // to finish. Its outcome is the download: only a published file
            // makes the launch complete, and everything else is a failure.
            Observation::DownloadOutcome { saved } => {
                if *saved {
                    recorded(vec![step(AppState::Active, "the launch saved a download")])
                } else {
                    recorded(vec![step(AppState::Error, "the launch download failed")])
                }
            }
            Observation::LoadFailed { .. } => {
                recorded(vec![step(AppState::Error, "the page failed to load")])
            }
            // The window owned the embedded runtime; closing it before the
            // launch completed is a failed launch, not a crash claim.
            Observation::WindowClosed => recorded(vec![step(
                AppState::Error,
                "the window closed before the launch completed",
            )]),
            Observation::WindowGone => nothing(),
        },
        AppState::Active => match observation {
            // Already `Active`: re-recording `Active` is not an allowed edge.
            Observation::WindowAttributed { .. } => nothing(),
            Observation::WindowGone => match engine {
                Engine::Chromium => recorded(vec![step(
                    AppState::Idle,
                    "the last window was closed; the runtime is still alive",
                )]),
                // WebKit's window *is* the application; a window callback is not
                // evidence that the embedded runtime was destroyed.
                Engine::WebKit => nothing(),
            },
            Observation::RuntimeEnded { clean } => match engine {
                // A web-process end is a crash for the embedded runtime.
                Engine::WebKit => recorded(vec![step(AppState::Crashed, "the web process ended")]),
                Engine::Chromium => match clean {
                    Some(true) => recorded(vec![
                        step(AppState::Unloading, "the runtime exited cleanly"),
                        step(AppState::Unloaded, "the runtime is gone"),
                    ]),
                    Some(false) => recorded(vec![step(AppState::Crashed, "the runtime exited abruptly")]),
                    None => unclassified_end(),
                },
            },
            // An explicit close destroys the embedded runtime and is the only
            // clean end WebKit has.
            Observation::WindowClosed => recorded(vec![
                step(AppState::Unloading, "the window closed"),
                step(AppState::Unloaded, "the runtime is gone"),
            ]),
            Observation::LaunchAccepted { .. }
            | Observation::LaunchFailed { .. }
            | Observation::LoadFinished { .. }
            | Observation::LoadFailed { .. }
            // A download result never restates the state of a running runtime.
            | Observation::DownloadOutcome { .. } => nothing(),
        },
        AppState::Idle => match observation {
            Observation::WindowAttributed { .. } => {
                recorded(vec![step(AppState::Active, "a window was attributed")])
            }
            // Already `Idle`: nothing to record.
            Observation::WindowGone => nothing(),
            Observation::RuntimeEnded { clean } => match engine {
                Engine::WebKit => recorded(vec![step(AppState::Crashed, "the web process ended")]),
                Engine::Chromium => match clean {
                    Some(true) => recorded(vec![
                        step(AppState::Unloading, "the runtime exited cleanly"),
                        step(AppState::Unloaded, "the runtime is gone"),
                    ]),
                    Some(false) => {
                        recorded(vec![step(AppState::Crashed, "the runtime exited abruptly")])
                    }
                    None => unclassified_end(),
                },
            },
            Observation::WindowClosed => recorded(vec![
                step(AppState::Unloading, "the window closed"),
                step(AppState::Unloaded, "the runtime is gone"),
            ]),
            Observation::LaunchAccepted { .. }
            | Observation::LaunchFailed { .. }
            | Observation::LoadFinished { .. }
            | Observation::LoadFailed { .. }
            | Observation::DownloadOutcome { .. } => nothing(),
        },
        // The audit defines no observation rows for these states. Absence of a
        // row is not evidence, so nothing is recorded.
        AppState::Installed
        | AppState::Unloading
        | AppState::Unloaded
        | AppState::Crashed
        | AppState::Error => nothing(),
    }
}

fn decide_reconcile(state: AppState, engine: Engine, presence: Presence) -> Decision {
    // A WebKit runtime cannot outlive the process, and NEXUS cannot distinguish
    // its own exit from a crash: startup leaves those rows untouched (§8.8).
    if engine == Engine::WebKit {
        return nothing();
    }

    // Only rows that claim a runtime are probed (§8.8, §8.13.7).
    match state {
        AppState::Installed | AppState::Unloaded | AppState::Crashed | AppState::Error => {
            return nothing()
        }
        AppState::Launching
        | AppState::Recovering
        | AppState::Active
        | AppState::Idle
        | AppState::Unloading => {}
    }

    // Unknown exit evidence is reported, never guessed and never written.
    if matches!(presence, Presence::Gone { clean: None }) {
        return unavailable_evidence();
    }

    // Reconcile evaluates the request rows with one restriction: it may never
    // spawn. The transitions that describe what really happened are kept; the
    // spawn-only tail (`Launching`, `Recovering`) is dropped, so the row is
    // neither left claiming a launch that will not happen nor started by NEXUS.
    let base = decide_request(state, engine, Request::Open, presence);
    let transitions = if base.intent == Intent::Spawn {
        truncate_spawn_tail(base.transitions)
    } else {
        base.transitions
    };
    Decision {
        transitions,
        intent: if base.intent == Intent::Spawn {
            Intent::None
        } else {
            base.intent
        },
        // A startup pass has no user to show a dialog to, but the problem is
        // still the reason nothing was written: the adapter logs it and may
        // surface it. Suppressing it here would make `Uncertain` silent, which
        // the contract forbids.
        problem: base.problem,
    }
}

/// Drops `Launching`/`Recovering` and everything after them. Only used for a
/// reconcile decision that would otherwise spawn.
fn truncate_spawn_tail(steps: Vec<Transition>) -> Vec<Transition> {
    let mut kept = Vec::with_capacity(steps.len());
    for step in steps {
        if matches!(step.to, AppState::Launching | AppState::Recovering) {
            break;
        }
        kept.push(step);
    }
    kept
}

// --- Decision constructors ------------------------------------------------

fn step(to: AppState, details: &'static str) -> Transition {
    Transition {
        to,
        details: Some(details.to_string()),
    }
}

fn problem(title: &str, message: &str) -> Problem {
    Problem {
        title: title.to_string(),
        message: message.to_string(),
    }
}

fn nothing() -> Decision {
    Decision {
        transitions: Vec::new(),
        intent: Intent::None,
        problem: None,
    }
}

fn recorded(transitions: Vec<Transition>) -> Decision {
    Decision {
        transitions,
        intent: Intent::None,
        problem: None,
    }
}

fn spawned(transitions: Vec<Transition>) -> Decision {
    Decision {
        transitions,
        intent: Intent::Spawn,
        problem: None,
    }
}

fn tracked(transitions: Vec<Transition>) -> Decision {
    Decision {
        transitions,
        intent: Intent::Track,
        problem: None,
    }
}

fn refused(problem: Problem) -> Decision {
    Decision {
        transitions: Vec::new(),
        intent: Intent::None,
        problem: Some(problem),
    }
}

fn refused_with(transitions: Vec<Transition>, problem: Problem) -> Decision {
    Decision {
        transitions,
        intent: Intent::None,
        problem: Some(problem),
    }
}

fn refused_tracking(transitions: Vec<Transition>, problem: Problem) -> Decision {
    Decision {
        transitions,
        intent: Intent::Track,
        problem: Some(problem),
    }
}

fn unavailable_evidence() -> Decision {
    refused(problem(
        UNAVAILABLE_EVIDENCE,
        "the runtime's exit status is unavailable; NEXUS will not guess",
    ))
}

/// One actionable problem per uncertainty reason, with no transition attached.
fn uncertainty_problem(reason: Uncertainty) -> Problem {
    match reason {
        Uncertainty::CandidateUnproven { count } => problem(
            CANDIDATE_UNPROVEN,
            &format!(
                "{count} process(es) carry this application's profile but none is provably its main process; NEXUS will not adopt or start a runtime"
            ),
        ),
        Uncertainty::MultipleCandidates { count } => problem(
            MULTIPLE_CANDIDATES,
            &format!(
                "{count} verified runtimes use this application's profile; NEXUS will not choose one, adopt it, or start a duplicate"
            ),
        ),
        Uncertainty::SingletonOwnerUnverified { pid } => problem(
            SINGLETON_OWNER_UNVERIFIED,
            &format!(
                "the profile lock names pid {pid}, which is not a verified runtime for this application; it may still be starting, so NEXUS will not start a second one"
            ),
        ),
        Uncertainty::EvidenceUnavailable => problem(
            UNAVAILABLE_EVIDENCE,
            "the runtime probe could not complete; NEXUS will not treat missing evidence as proof that nothing is running",
        ),
        Uncertainty::AttributionUnavailable => problem(
            ATTRIBUTION_UNAVAILABLE,
            "NEXUS cannot attribute a window on this display; Chromium applications need X11 or XWayland",
        ),
        Uncertainty::ConflictingIdentity => problem(
            CONFLICTING_IDENTITY,
            "a process identity changed while it was being inspected; NEXUS will not decide on an inconsistent snapshot",
        ),
    }
}

fn unclassified_end() -> Decision {
    refused(problem(
        UNCLASSIFIED_END,
        "the runtime ended but its exit status is unknown; NEXUS will not guess",
    ))
}

// --- Headless tests -------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::app_registry::Committed;

    const ENGINES: [Engine; 2] = [Engine::WebKit, Engine::Chromium];

    fn new_app() -> Uuid {
        uuid::Uuid::new_v4()
    }

    fn uncertain_reasons() -> [Uncertainty; 6] {
        [
            Uncertainty::CandidateUnproven { count: 1 },
            Uncertainty::MultipleCandidates { count: 2 },
            Uncertainty::SingletonOwnerUnverified { pid: 4242 },
            Uncertainty::EvidenceUnavailable,
            Uncertainty::AttributionUnavailable,
            Uncertainty::ConflictingIdentity,
        ]
    }

    /// Bind a token through the only legitimate path: an accepted `Track`.
    fn track_token(coordinator: &mut LifecycleCoordinator, app_id: Uuid) -> RuntimeToken {
        let decision = decide(
            AppState::Active,
            Engine::Chromium,
            &Trigger::Reconcile {
                presence: Presence::LiveWindow { windows: 1 },
            },
        );
        match coordinator
            .accept(Committed::for_test(app_id, &[]), decision)
            .expect("an empty adoption plan is accepted")
        {
            Plan::Act {
                transitions,
                action: Action::Track { token },
            } => {
                assert!(transitions.is_empty());
                token
            }
            other => panic!("expected adoption, got {other:?}"),
        }
    }

    fn terminal(
        coordinator: &mut LifecycleCoordinator,
        origin: &RuntimeToken,
        identity: Option<RuntimeIdentity>,
        state: AppState,
    ) -> Result<Plan> {
        let details = "terminal evidence";
        let decision = Decision {
            transitions: vec![Transition {
                to: state,
                details: Some(details.to_string()),
            }],
            intent: Intent::None,
            problem: None,
        };
        let receipt = Committed::for_test(origin.app_id, &[(state, Some(details))]);
        coordinator.accept_for(origin, identity, receipt, decision)
    }

    fn presences() -> [Presence; 12] {
        [
            Presence::NoRuntime,
            Presence::LiveWindow { windows: 1 },
            Presence::LiveWindowless,
            Presence::Gone { clean: Some(true) },
            Presence::Gone { clean: Some(false) },
            Presence::Gone { clean: None },
            Presence::Uncertain {
                reason: Uncertainty::CandidateUnproven { count: 1 },
            },
            Presence::Uncertain {
                reason: Uncertainty::MultipleCandidates { count: 2 },
            },
            Presence::Uncertain {
                reason: Uncertainty::SingletonOwnerUnverified { pid: 4242 },
            },
            Presence::Uncertain {
                reason: Uncertainty::EvidenceUnavailable,
            },
            Presence::Uncertain {
                reason: Uncertainty::AttributionUnavailable,
            },
            Presence::Uncertain {
                reason: Uncertainty::ConflictingIdentity,
            },
        ]
    }

    fn observations() -> Vec<Observation> {
        vec![
            Observation::LaunchAccepted { windows: 1 },
            Observation::LaunchAccepted { windows: 0 },
            Observation::WindowAttributed { windows: 1 },
            Observation::WindowGone,
            Observation::RuntimeEnded { clean: Some(true) },
            Observation::RuntimeEnded { clean: Some(false) },
            Observation::RuntimeEnded { clean: None },
            Observation::LoadFinished { url_ok: true },
            Observation::LoadFinished { url_ok: false },
            Observation::LoadFailed {
                message: "network error".to_string(),
            },
            Observation::WindowClosed,
            Observation::LaunchFailed {
                reason: "browser exited".to_string(),
                alive: false,
            },
            Observation::LaunchFailed {
                reason: "no window".to_string(),
                alive: true,
            },
        ]
    }

    fn states(decision: &Decision) -> Vec<AppState> {
        decision
            .transitions
            .iter()
            .map(|transition| transition.to)
            .collect()
    }

    /// Every step is a legal edge from the state the previous step produced.
    fn assert_sequence_is_valid(from: AppState, decision: &Decision) {
        let mut previous = from;
        for transition in &decision.transitions {
            previous
                .check_transition(transition.to)
                .unwrap_or_else(|error| {
                    panic!("invalid step {previous:?} -> {:?}: {error}", transition.to)
                });
            previous = transition.to;
        }
    }

    // 1. Exhaustive transition validation.

    #[test]
    fn every_request_combination_is_valid() {
        for state in AppState::ALL {
            for engine in ENGINES {
                for request in [Request::Open, Request::Recover] {
                    for presence in presences() {
                        let trigger = Trigger::Request { request, presence };
                        let decision = decide(state, engine, &trigger);
                        assert_sequence_is_valid(state, &decision);
                        if decision.intent == Intent::Spawn {
                            assert!(
                                matches!(
                                    decision.transitions.last().map(|step| step.to),
                                    Some(AppState::Launching) | Some(AppState::Recovering)
                                ),
                                "spawn from {state:?} must end in a launchable state: {decision:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn every_observation_combination_is_valid() {
        for state in AppState::ALL {
            for engine in ENGINES {
                for observation in observations() {
                    let trigger = Trigger::Observed(observation.clone());
                    let decision = decide(state, engine, &trigger);
                    assert_sequence_is_valid(state, &decision);
                    assert_ne!(
                        decision.intent,
                        Intent::Spawn,
                        "observation {observation:?} from {state:?} must never spawn"
                    );
                }
            }
        }
    }

    #[test]
    fn reconciliation_never_spawns_and_records_no_launch() {
        for state in AppState::ALL {
            for engine in ENGINES {
                for presence in presences() {
                    let decision = decide(state, engine, &Trigger::Reconcile { presence });
                    assert_sequence_is_valid(state, &decision);
                    assert_ne!(
                        decision.intent,
                        Intent::Spawn,
                        "reconcile {state:?}/{presence:?} must never spawn"
                    );
                    assert!(
                        !states(&decision)
                            .iter()
                            .any(|to| matches!(to, AppState::Launching | AppState::Recovering)),
                        "reconcile {state:?}/{presence:?} recorded a launch: {decision:?}"
                    );
                }
            }
        }
    }

    // 2. Decision-table coverage.

    #[test]
    fn request_rows_match_the_contract() {
        let open = |presence| Trigger::Request {
            request: Request::Open,
            presence,
        };
        let chromium = Engine::Chromium;
        let webkit = Engine::WebKit;

        // Rows that start fresh work.
        assert_eq!(
            states(&decide(
                AppState::Installed,
                webkit,
                &open(Presence::NoRuntime)
            )),
            vec![AppState::Launching]
        );
        assert_eq!(
            decide(AppState::Installed, webkit, &open(Presence::NoRuntime)).intent,
            Intent::Spawn
        );
        assert_eq!(
            states(&decide(
                AppState::Unloaded,
                chromium,
                &open(Presence::Gone { clean: Some(true) })
            )),
            vec![AppState::Launching]
        );
        assert_eq!(
            states(&decide(AppState::Error, webkit, &open(Presence::NoRuntime))),
            vec![AppState::Launching]
        );

        // A runtime NEXUS never started is reported, never adopted.
        let foreign = decide(
            AppState::Installed,
            chromium,
            &open(Presence::LiveWindow { windows: 2 }),
        );
        assert_eq!(foreign.intent, Intent::None);
        assert_eq!(foreign.problem.unwrap().title, RUNTIME_NOT_ADOPTED);
        assert!(foreign.transitions.is_empty());

        // A positively attributed runtime that outlived a terminal row is ours:
        // re-bind it without spawning or killing anything (M3.1 §5.5).
        for state in [AppState::Unloaded, AppState::Error] {
            let rebound = decide(state, chromium, &open(Presence::LiveWindow { windows: 1 }));
            assert_eq!(
                states(&rebound),
                vec![AppState::Launching, AppState::Active]
            );
            assert_eq!(rebound.intent, Intent::Track);
            assert!(rebound.problem.is_none());
        }

        // An `Installed` row's windowless runtime is refused, not tracked: a
        // token here could never be used, because `Installed + LiveWindow` is
        // also refused (M5.3). Nothing is spawned and nothing is stopped.
        let windowless = decide(
            AppState::Installed,
            chromium,
            &open(Presence::LiveWindowless),
        );
        assert_eq!(windowless.intent, Intent::None);
        assert_eq!(windowless.problem.unwrap().title, WINDOWLESS_RUNTIME);
        assert!(windowless.transitions.is_empty());

        // The same runtime, once its window is visible, stays outside NEXUS's
        // lifecycle claim rather than becoming a tracked dead end.
        let visible_foreign = decide(
            AppState::Installed,
            chromium,
            &open(Presence::LiveWindow { windows: 1 }),
        );
        assert_eq!(visible_foreign.intent, Intent::None);
        assert_eq!(visible_foreign.problem.unwrap().title, RUNTIME_NOT_ADOPTED);
        assert!(visible_foreign.transitions.is_empty());

        // Crash and recovery.
        assert_eq!(
            states(&decide(
                AppState::Crashed,
                chromium,
                &open(Presence::NoRuntime)
            )),
            vec![AppState::Recovering]
        );
        assert_eq!(
            decide(AppState::Crashed, chromium, &open(Presence::NoRuntime)).intent,
            Intent::Spawn
        );
        assert_eq!(
            states(&decide(
                AppState::Crashed,
                chromium,
                &open(Presence::LiveWindow { windows: 1 })
            )),
            vec![AppState::Recovering, AppState::Active]
        );
        assert_eq!(
            decide(
                AppState::Crashed,
                chromium,
                &open(Presence::LiveWindow { windows: 1 })
            )
            .intent,
            Intent::Track
        );
        assert_eq!(
            states(&decide(
                AppState::Crashed,
                chromium,
                &open(Presence::Gone { clean: None })
            )),
            Vec::<AppState>::new()
        );

        // A stale launching row.
        let stale = decide(AppState::Launching, chromium, &open(Presence::NoRuntime));
        assert_eq!(states(&stale), vec![AppState::Error]);
        assert_eq!(stale.intent, Intent::None);
        assert_eq!(stale.problem.unwrap().title, STALE_LAUNCH);
        let stale_live = decide(
            AppState::Recovering,
            chromium,
            &open(Presence::LiveWindow { windows: 1 }),
        );
        assert_eq!(states(&stale_live), vec![AppState::Active]);
        assert_eq!(stale_live.intent, Intent::Track);

        // Active rows.
        let adopt = decide(
            AppState::Active,
            chromium,
            &open(Presence::LiveWindow { windows: 1 }),
        );
        assert!(adopt.transitions.is_empty());
        assert_eq!(adopt.intent, Intent::Track);
        assert!(adopt.problem.is_none());

        assert_eq!(
            states(&decide(
                AppState::Active,
                chromium,
                &open(Presence::LiveWindowless)
            )),
            vec![AppState::Idle]
        );
        assert_eq!(
            states(&decide(
                AppState::Active,
                chromium,
                &open(Presence::Gone { clean: Some(true) })
            )),
            vec![AppState::Unloading, AppState::Unloaded, AppState::Launching]
        );
        assert_eq!(
            decide(
                AppState::Active,
                chromium,
                &open(Presence::Gone { clean: Some(true) })
            )
            .intent,
            Intent::Spawn
        );
        let abrupt = decide(
            AppState::Active,
            chromium,
            &open(Presence::Gone { clean: Some(false) }),
        );
        assert_eq!(states(&abrupt), vec![AppState::Crashed]);
        assert_eq!(abrupt.problem.unwrap().title, UNEXPECTED_END);

        // Unknown evidence writes nothing.
        for state in [AppState::Active, AppState::Idle, AppState::Launching] {
            let unknown = decide(state, chromium, &open(Presence::Gone { clean: None }));
            assert!(unknown.transitions.is_empty());
            assert_eq!(unknown.problem.unwrap().title, UNAVAILABLE_EVIDENCE);
        }

        // Idle rows.
        assert_eq!(
            states(&decide(
                AppState::Idle,
                chromium,
                &open(Presence::LiveWindow { windows: 1 })
            )),
            vec![AppState::Active]
        );
        assert_eq!(
            states(&decide(
                AppState::Idle,
                chromium,
                &open(Presence::Gone { clean: Some(true) })
            )),
            vec![AppState::Unloading, AppState::Unloaded, AppState::Launching]
        );
        assert_eq!(
            states(&decide(
                AppState::Idle,
                chromium,
                &open(Presence::Gone { clean: Some(false) })
            )),
            vec![AppState::Crashed, AppState::Recovering]
        );

        // Unloading rows.
        let still = decide(
            AppState::Unloading,
            chromium,
            &open(Presence::LiveWindow { windows: 1 }),
        );
        assert!(still.transitions.is_empty());
        assert_eq!(still.problem.unwrap().title, STILL_UNLOADING);
        assert_eq!(
            states(&decide(
                AppState::Unloading,
                chromium,
                &open(Presence::NoRuntime)
            )),
            vec![AppState::Unloaded, AppState::Launching]
        );

        // Cross-engine presence is refused rather than guessed at.
        let impossible = decide(
            AppState::Installed,
            webkit,
            &open(Presence::Gone { clean: Some(true) }),
        );
        assert_eq!(impossible.intent, Intent::None);
        assert!(impossible.transitions.is_empty());
        assert_eq!(impossible.problem.unwrap().title, UNSUPPORTED_EVIDENCE);
    }

    #[test]
    fn observation_rows_match_the_contract() {
        let observed = |observation| Trigger::Observed(observation);
        let chromium = Engine::Chromium;
        let webkit = Engine::WebKit;

        assert_eq!(
            states(&decide(
                AppState::Launching,
                chromium,
                &observed(Observation::LaunchAccepted { windows: 1 })
            )),
            vec![AppState::Active]
        );
        assert!(decide(
            AppState::Launching,
            chromium,
            &observed(Observation::LaunchAccepted { windows: 0 })
        )
        .transitions
        .is_empty());
        assert_eq!(
            states(&decide(
                AppState::Launching,
                webkit,
                &observed(Observation::LoadFinished { url_ok: true })
            )),
            vec![AppState::Active]
        );
        assert_eq!(
            states(&decide(
                AppState::Launching,
                webkit,
                &observed(Observation::LoadFailed {
                    message: "blocked".to_string()
                })
            )),
            vec![AppState::Error]
        );
        assert_eq!(
            states(&decide(
                AppState::Launching,
                chromium,
                &observed(Observation::LaunchFailed {
                    reason: "exit 1".to_string(),
                    alive: true
                })
            )),
            vec![AppState::Error]
        );

        // Chromium windowless idle.
        assert_eq!(
            states(&decide(
                AppState::Active,
                chromium,
                &observed(Observation::WindowGone)
            )),
            vec![AppState::Idle]
        );
        assert!(
            decide(AppState::Idle, chromium, &observed(Observation::WindowGone))
                .transitions
                .is_empty()
        );
        assert_eq!(
            states(&decide(
                AppState::Idle,
                chromium,
                &observed(Observation::WindowAttributed { windows: 1 })
            )),
            vec![AppState::Active]
        );

        // WebKit window callbacks are not runtime-destruction evidence.
        assert!(
            decide(AppState::Active, webkit, &observed(Observation::WindowGone))
                .transitions
                .is_empty()
        );

        // An explicit WebKit close is not a `WindowGone`; it destroys the
        // embedded runtime, so it records the clean end -- or a failed launch
        // when the window closes before the first page load finishes.
        assert_eq!(
            states(&decide(
                AppState::Active,
                webkit,
                &observed(Observation::WindowClosed)
            )),
            vec![AppState::Unloading, AppState::Unloaded]
        );
        assert_eq!(
            decide(
                AppState::Active,
                webkit,
                &observed(Observation::WindowClosed)
            )
            .intent,
            Intent::None
        );
        assert_eq!(
            states(&decide(
                AppState::Idle,
                webkit,
                &observed(Observation::WindowClosed)
            )),
            vec![AppState::Unloading, AppState::Unloaded]
        );
        for state in [AppState::Launching, AppState::Recovering] {
            assert_eq!(
                states(&decide(state, webkit, &observed(Observation::WindowClosed))),
                vec![AppState::Error]
            );
        }
        for state in [
            AppState::Installed,
            AppState::Unloading,
            AppState::Unloaded,
            AppState::Crashed,
            AppState::Error,
        ] {
            assert!(
                decide(state, webkit, &observed(Observation::WindowClosed))
                    .transitions
                    .is_empty(),
                "closing a window from {state:?} invents a transition"
            );
        }

        // Runtime ends.
        assert_eq!(
            states(&decide(
                AppState::Active,
                chromium,
                &observed(Observation::RuntimeEnded { clean: Some(true) })
            )),
            vec![AppState::Unloading, AppState::Unloaded]
        );
        assert_eq!(
            states(&decide(
                AppState::Active,
                chromium,
                &observed(Observation::RuntimeEnded { clean: Some(false) })
            )),
            vec![AppState::Crashed]
        );
        assert_eq!(
            states(&decide(
                AppState::Active,
                webkit,
                &observed(Observation::RuntimeEnded { clean: None })
            )),
            vec![AppState::Crashed]
        );
        let unknown = decide(
            AppState::Active,
            chromium,
            &observed(Observation::RuntimeEnded { clean: None }),
        );
        assert!(unknown.transitions.is_empty());
        assert_eq!(unknown.problem.unwrap().title, UNCLASSIFIED_END);

        // The non-http(s) load is not recorded.
        assert!(decide(
            AppState::Launching,
            webkit,
            &observed(Observation::LoadFinished { url_ok: false })
        )
        .transitions
        .is_empty());
    }

    #[test]
    fn reconcile_rows_match_the_contract() {
        let reconcile = |presence| Trigger::Reconcile { presence };
        let chromium = Engine::Chromium;

        let adopt = decide(
            AppState::Active,
            chromium,
            &reconcile(Presence::LiveWindow { windows: 1 }),
        );
        assert!(adopt.transitions.is_empty());
        assert_eq!(adopt.intent, Intent::Track);
        assert!(adopt.problem.is_none());

        assert_eq!(
            states(&decide(
                AppState::Active,
                chromium,
                &reconcile(Presence::LiveWindowless)
            )),
            vec![AppState::Idle]
        );
        assert_eq!(
            decide(
                AppState::Active,
                chromium,
                &reconcile(Presence::LiveWindowless)
            )
            .intent,
            Intent::Track
        );
        assert_eq!(
            states(&decide(
                AppState::Active,
                chromium,
                &reconcile(Presence::Gone { clean: Some(true) })
            )),
            vec![AppState::Unloading, AppState::Unloaded]
        );
        assert_eq!(
            states(&decide(
                AppState::Active,
                chromium,
                &reconcile(Presence::Gone { clean: Some(false) })
            )),
            vec![AppState::Crashed]
        );
        let unknown = decide(
            AppState::Active,
            chromium,
            &reconcile(Presence::Gone { clean: None }),
        );
        assert!(unknown.transitions.is_empty());
        assert_eq!(unknown.problem.unwrap().title, UNAVAILABLE_EVIDENCE);
        assert_eq!(
            states(&decide(
                AppState::Idle,
                chromium,
                &reconcile(Presence::Gone { clean: Some(false) })
            )),
            vec![AppState::Crashed]
        );
        // WebKit rows stay untouched.
        assert_eq!(
            decide(
                AppState::Active,
                Engine::WebKit,
                &reconcile(Presence::NoRuntime)
            ),
            nothing()
        );
        // Rows that claim no runtime are not probed.
        assert_eq!(
            decide(AppState::Crashed, chromium, &reconcile(Presence::NoRuntime)),
            nothing()
        );
    }

    // 3. Token purity and monotonicity.

    #[test]
    fn decide_never_allocates() {
        let coordinator = LifecycleCoordinator::new();
        for state in AppState::ALL {
            for engine in ENGINES {
                for presence in presences() {
                    let _ = decide(
                        state,
                        engine,
                        &Trigger::Request {
                            request: Request::Open,
                            presence,
                        },
                    );
                    let _ = decide(state, engine, &Trigger::Reconcile { presence });
                }
            }
        }
        assert!(coordinator.current.is_empty());
        assert_eq!(coordinator.generations, 0);
        assert_eq!(coordinator.allocated_generations(), 0);
    }

    // 4. Ownership uncertainty (M3.1 §6).

    #[test]
    fn uncertainty_never_records_spawns_adopts_or_allocates() {
        let mut coordinator = LifecycleCoordinator::new();
        let app = new_app();

        for state in AppState::ALL {
            for request in [Request::Open, Request::Recover] {
                for reason in uncertain_reasons() {
                    let decision = decide(
                        state,
                        Engine::Chromium,
                        &Trigger::Request {
                            request,
                            presence: Presence::Uncertain { reason },
                        },
                    );
                    assert!(
                        decision.transitions.is_empty(),
                        "uncertain {state:?}/{reason:?} recorded a transition"
                    );
                    assert_eq!(decision.intent, Intent::None);
                    {
                        let problem = decision
                            .problem
                            .as_ref()
                            .expect("exactly one actionable problem");
                        assert!(!problem.title.is_empty());
                        assert!(!problem.message.is_empty());
                    }

                    let plan = coordinator
                        .accept(Committed::for_test(app, &[]), decision)
                        .unwrap();
                    match plan {
                        Plan::Refused {
                            transitions,
                            track: None,
                            ..
                        } => assert!(transitions.is_empty()),
                        other => panic!("uncertainty produced {other:?}"),
                    }
                }
            }

            let reconciled = decide(
                state,
                Engine::Chromium,
                &Trigger::Reconcile {
                    presence: Presence::Uncertain {
                        reason: Uncertainty::EvidenceUnavailable,
                    },
                },
            );
            assert!(reconciled.transitions.is_empty());
            assert_eq!(reconciled.intent, Intent::None);
            if matches!(
                state,
                AppState::Launching
                    | AppState::Recovering
                    | AppState::Active
                    | AppState::Idle
                    | AppState::Unloading
            ) {
                assert!(reconciled.problem.is_some());
            } else {
                assert_eq!(
                    reconciled,
                    nothing(),
                    "reconcile does not probe rows that claim no runtime"
                );
            }
        }

        assert_eq!(coordinator.allocated_generations(), 0);
        assert!(coordinator.current.is_empty());
        assert!(coordinator.last_known_runtime(app).is_none());
    }

    #[test]
    fn every_uncertainty_reason_is_actionable_and_distinct() {
        let mut titles = Vec::new();
        for reason in uncertain_reasons() {
            let decision = decide(
                AppState::Active,
                Engine::Chromium,
                &Trigger::Request {
                    request: Request::Open,
                    presence: Presence::Uncertain { reason },
                },
            );
            let problem = decision.problem.expect("a reason always has a problem");
            assert!(problem.message.contains("NEXUS"));
            assert!(!problem.message.contains("will start"));
            titles.push(problem.title);
        }
        titles.sort();
        titles.dedup();
        assert_eq!(titles.len(), 6, "each reason has its own title");
    }

    #[test]
    fn uncertainty_preserves_retained_identity_and_resolves_later() {
        let mut coordinator = LifecycleCoordinator::new();
        let app = new_app();
        let token = track_token(&mut coordinator, app);
        let identity = RuntimeIdentity {
            handle: 7,
            incarnation: 3,
        };
        terminal(&mut coordinator, &token, Some(identity), AppState::Error).unwrap();
        assert_eq!(
            coordinator.last_known_runtime(app).and_then(|r| r.identity),
            Some(identity)
        );

        let unresolved = decide(
            AppState::Error,
            Engine::Chromium,
            &Trigger::Request {
                request: Request::Open,
                presence: Presence::Uncertain {
                    reason: Uncertainty::CandidateUnproven { count: 1 },
                },
            },
        );
        assert!(unresolved.transitions.is_empty());
        assert_ne!(unresolved.intent, Intent::Spawn);
        assert_eq!(
            coordinator.last_known_runtime(app).and_then(|r| r.identity),
            Some(identity),
            "an uncertain probe must not discard the retained identity"
        );

        // A later probe that establishes ownership may adopt.
        let resolved = decide(
            AppState::Error,
            Engine::Chromium,
            &Trigger::Request {
                request: Request::Open,
                presence: Presence::LiveWindow { windows: 1 },
            },
        );
        assert_eq!(resolved.intent, Intent::Track);
        assert_eq!(
            states(&resolved),
            vec![AppState::Launching, AppState::Active]
        );
    }

    // 5. Verified absence versus incomplete evidence.

    #[test]
    fn only_a_completed_probe_can_mean_absence() {
        let probe = |presence| {
            decide(
                AppState::Unloaded,
                Engine::Chromium,
                &Trigger::Request {
                    request: Request::Open,
                    presence,
                },
            )
        };

        assert_eq!(probe(Presence::NoRuntime).intent, Intent::Spawn);

        for reason in [
            Uncertainty::EvidenceUnavailable,
            Uncertainty::AttributionUnavailable,
            Uncertainty::ConflictingIdentity,
            Uncertainty::CandidateUnproven { count: 1 },
        ] {
            let decision = probe(Presence::Uncertain { reason });
            assert!(decision.transitions.is_empty());
            assert_eq!(decision.intent, Intent::None);
            assert!(decision.problem.is_some());
        }
    }

    // 6. Engine filtering, both layers.

    #[test]
    fn decide_observed_is_total_for_wrong_engine_observations() {
        let webkit_only = [
            Observation::LoadFinished { url_ok: true },
            Observation::LoadFinished { url_ok: false },
            Observation::LoadFailed {
                message: "blocked".to_string(),
            },
            Observation::DownloadOutcome { saved: true },
            Observation::DownloadOutcome { saved: false },
            Observation::WindowClosed,
        ];
        let chromium_only = [
            Observation::LaunchAccepted { windows: 1 },
            Observation::LaunchFailed {
                reason: "exit 1".to_string(),
                alive: false,
            },
            Observation::WindowAttributed { windows: 1 },
            Observation::WindowGone,
        ];

        for state in AppState::ALL {
            for observation in &chromium_only {
                assert_eq!(
                    decide(
                        state,
                        Engine::WebKit,
                        &Trigger::Observed(observation.clone())
                    ),
                    nothing(),
                    "WebKit cannot observe {observation:?} from {state:?}"
                );
            }
            for observation in &webkit_only {
                assert_eq!(
                    decide(
                        state,
                        Engine::Chromium,
                        &Trigger::Observed(observation.clone())
                    ),
                    nothing(),
                    "Chromium cannot observe {observation:?} from {state:?}"
                );
            }
        }
    }

    #[test]
    fn observe_rejects_wrong_engine_and_stale_tokens_without_mutation() {
        let mut coordinator = LifecycleCoordinator::new();
        let app = new_app();
        let token = track_token(&mut coordinator, app);

        let error = coordinator
            .observe(
                &token,
                AppState::Active,
                Engine::Chromium,
                &Observation::LoadFinished { url_ok: true },
            )
            .unwrap_err();
        assert!(matches!(error, NexusError::UnsupportedObservation { .. }));
        assert_eq!(coordinator.allocated_generations(), 1);
        assert!(coordinator.is_current(&token));

        // The mirror: Chromium's window loss is not a WebKit close.
        let error = coordinator
            .observe(
                &token,
                AppState::Active,
                Engine::WebKit,
                &Observation::WindowGone,
            )
            .unwrap_err();
        assert!(matches!(error, NexusError::UnsupportedObservation { .. }));
        assert_eq!(coordinator.allocated_generations(), 1);
        assert!(coordinator.is_current(&token));

        terminal(&mut coordinator, &token, None, AppState::Error).unwrap();
        let error = coordinator
            .observe(
                &token,
                AppState::Error,
                Engine::Chromium,
                &Observation::RuntimeEnded { clean: Some(false) },
            )
            .unwrap_err();
        assert!(matches!(error, NexusError::StaleRuntimeToken { .. }));
        assert_eq!(coordinator.allocated_generations(), 1);
    }

    // 7. Token retirement and commit ordering.

    #[test]
    fn terminal_commit_retires_only_the_matching_token() {
        let mut coordinator = LifecycleCoordinator::new();
        let app = new_app();
        let token = track_token(&mut coordinator, app);
        let identity = RuntimeIdentity {
            handle: 9,
            incarnation: 2,
        };

        let plan = terminal(&mut coordinator, &token, Some(identity), AppState::Error).unwrap();
        assert!(matches!(
            plan,
            Plan::Act {
                action: Action::None,
                ..
            }
        ));
        assert!(!coordinator.is_current(&token));
        assert_eq!(coordinator.current_token(app), None);

        let retained = coordinator
            .last_known_runtime(app)
            .expect("identity is retained");
        assert_eq!(retained.retired_generation, token.generation);
        assert_eq!(retained.identity, Some(identity));
        assert_eq!(coordinator.allocated_generations(), 1);
    }

    #[test]
    fn repeated_terminal_retirement_is_idempotent() {
        let mut coordinator = LifecycleCoordinator::new();
        let app = new_app();
        let token = track_token(&mut coordinator, app);
        let identity = RuntimeIdentity {
            handle: 11,
            incarnation: 4,
        };
        terminal(&mut coordinator, &token, Some(identity), AppState::Error).unwrap();

        let again = terminal(&mut coordinator, &token, Some(identity), AppState::Error)
            .expect("a repeated terminal retirement is a no-op");
        assert!(matches!(
            again,
            Plan::Act {
                action: Action::None,
                ..
            }
        ));
        assert!(!coordinator.is_current(&token));
        let retained = coordinator
            .last_known_runtime(app)
            .expect("the record survives the repeat");
        assert_eq!(retained.retired_generation, token.generation);
        assert_eq!(retained.identity, Some(identity));
        assert_eq!(coordinator.allocated_generations(), 1);
    }

    #[test]
    fn idle_and_non_terminal_plans_keep_the_token() {
        let mut coordinator = LifecycleCoordinator::new();
        let app = new_app();
        let token = track_token(&mut coordinator, app);

        let decision = decide(
            AppState::Active,
            Engine::Chromium,
            &Trigger::Observed(Observation::WindowGone),
        );
        assert_eq!(states(&decision), vec![AppState::Idle]);
        let receipt = Committed::for_test(
            app,
            &[(AppState::Idle, decision.transitions[0].details.as_deref())],
        );
        coordinator
            .accept_for(&token, None, receipt, decision)
            .unwrap();

        assert!(coordinator.is_current(&token));
        assert!(coordinator.last_known_runtime(app).is_none());
        assert_eq!(coordinator.allocated_generations(), 1);
    }

    #[test]
    fn a_stale_terminal_observation_cannot_retire_a_newer_generation() {
        let mut coordinator = LifecycleCoordinator::new();
        let app = new_app();
        let first = track_token(&mut coordinator, app);
        terminal(&mut coordinator, &first, None, AppState::Error).unwrap();
        let second = track_token(&mut coordinator, app);
        assert!(second.generation > first.generation);

        let decision = Decision {
            transitions: vec![Transition {
                to: AppState::Unloaded,
                details: None,
            }],
            intent: Intent::None,
            problem: None,
        };
        let receipt = Committed::for_test(app, &[(AppState::Unloaded, None)]);
        let error = coordinator
            .accept_for(&first, None, receipt, decision)
            .unwrap_err();

        assert!(matches!(error, NexusError::StaleRuntimeToken { .. }));
        assert!(coordinator.is_current(&second));
        assert_eq!(coordinator.current_token(app), Some(second));
        assert!(coordinator.last_known_runtime(app).is_none());
        assert_eq!(coordinator.allocated_generations(), 2);
    }

    #[test]
    fn receipt_mismatch_preserves_the_token_and_allocates_nothing() {
        let mut coordinator = LifecycleCoordinator::new();
        let app = new_app();
        let token = track_token(&mut coordinator, app);

        let decision = Decision {
            transitions: vec![Transition {
                to: AppState::Error,
                details: None,
            }],
            intent: Intent::None,
            problem: None,
        };
        let receipt = Committed::for_test(app, &[(AppState::Error, Some("different"))]);
        let error = coordinator
            .accept_for(&token, None, receipt, decision)
            .unwrap_err();

        assert!(matches!(
            error,
            NexusError::CommittedDecisionMismatch { .. }
        ));
        assert!(coordinator.is_current(&token));
        assert!(coordinator.last_known_runtime(app).is_none());
        assert_eq!(coordinator.allocated_generations(), 1);
    }

    #[test]
    fn empty_and_non_tracking_plans_consume_no_generation() {
        let mut coordinator = LifecycleCoordinator::new();
        let app = new_app();

        let plan = coordinator
            .accept(Committed::for_test(app, &[]), nothing())
            .unwrap();
        assert_eq!(plan, Plan::Nothing);

        let refusal = decide(
            AppState::Active,
            Engine::Chromium,
            &Trigger::Request {
                request: Request::Open,
                presence: Presence::Uncertain {
                    reason: Uncertainty::EvidenceUnavailable,
                },
            },
        );
        let plan = coordinator
            .accept(Committed::for_test(app, &[]), refusal)
            .unwrap();
        assert!(matches!(plan, Plan::Refused { .. }));

        assert_eq!(coordinator.allocated_generations(), 0);
        assert!(coordinator.current.is_empty());
    }

    #[test]
    fn a_failed_commit_never_reaches_accept() {
        let mut coordinator = LifecycleCoordinator::new();
        let app = new_app();
        let token = track_token(&mut coordinator, app);

        let failed: Result<Committed> = Err(NexusError::Data("commit failed".to_string()));
        let outcome = failed.and_then(|receipt| {
            coordinator.accept_for(
                &token,
                None,
                receipt,
                Decision {
                    transitions: vec![Transition {
                        to: AppState::Error,
                        details: None,
                    }],
                    intent: Intent::None,
                    problem: None,
                },
            )
        });

        assert!(outcome.is_err());
        assert!(coordinator.is_current(&token));
        assert!(coordinator.last_known_runtime(app).is_none());
        assert_eq!(coordinator.allocated_generations(), 1);
    }

    // 8. Terminal `Error` with a possibly live process.

    #[test]
    fn adoption_after_terminal_error_uses_a_fresh_generation() {
        let mut coordinator = LifecycleCoordinator::new();
        let app = new_app();
        let first = track_token(&mut coordinator, app);
        terminal(&mut coordinator, &first, None, AppState::Error).unwrap();

        let second = track_token(&mut coordinator, app);
        assert!(second.generation > first.generation);
        assert!(coordinator.last_known_runtime(app).is_none());
        assert!(coordinator.is_current(&second));
        assert!(!coordinator.is_current(&first));

        // The retired generation's callbacks stay rejected after adoption.
        let error = coordinator
            .observe(
                &first,
                AppState::Active,
                Engine::Chromium,
                &Observation::WindowGone,
            )
            .unwrap_err();
        assert!(matches!(error, NexusError::StaleRuntimeToken { .. }));
    }

    #[test]
    fn a_live_runtime_after_error_is_rebound_not_spawned() {
        let mut coordinator = LifecycleCoordinator::new();
        let app = new_app();

        let decision = decide(
            AppState::Error,
            Engine::Chromium,
            &Trigger::Request {
                request: Request::Open,
                presence: Presence::LiveWindow { windows: 1 },
            },
        );
        assert_eq!(decision.intent, Intent::Track);
        assert_eq!(
            states(&decision),
            vec![AppState::Launching, AppState::Active]
        );

        let steps: Vec<(AppState, Option<&str>)> = decision
            .transitions
            .iter()
            .map(|step| (step.to, step.details.as_deref()))
            .collect();
        let plan = coordinator
            .accept(Committed::for_test(app, &steps), decision)
            .unwrap();
        assert!(matches!(
            plan,
            Plan::Act {
                action: Action::Track { .. },
                ..
            }
        ));
        assert_eq!(coordinator.allocated_generations(), 1);
    }

    // 9. Startup reconciliation.

    #[test]
    fn reconciliation_probes_before_recovery_and_never_invents_a_crash() {
        let mut coordinator = LifecycleCoordinator::new();
        let app = new_app();

        let decision = decide(
            AppState::Active,
            Engine::Chromium,
            &Trigger::Reconcile {
                presence: Presence::LiveWindow { windows: 1 },
            },
        );
        assert!(
            decision.transitions.is_empty(),
            "a live runtime requires no recovery write"
        );
        assert_eq!(decision.intent, Intent::Track);
        assert!(!states(&decision).contains(&AppState::Crashed));

        let plan = coordinator
            .accept(Committed::for_test(app, &[]), decision)
            .unwrap();
        match plan {
            Plan::Act {
                transitions,
                action: Action::Track { .. },
            } => assert!(transitions.is_empty()),
            other => panic!("expected a zero-step adoption, got {other:?}"),
        }
        assert_eq!(coordinator.allocated_generations(), 1);

        let uncertain = decide(
            AppState::Launching,
            Engine::Chromium,
            &Trigger::Reconcile {
                presence: Presence::Uncertain {
                    reason: Uncertainty::EvidenceUnavailable,
                },
            },
        );
        assert!(uncertain.transitions.is_empty());
        assert_eq!(uncertain.intent, Intent::None);
        assert!(uncertain.problem.is_some());
    }

    // 10. WebKit: one token per embedded runtime, retired by its own close.

    #[test]
    fn a_webkit_window_close_retires_the_token_and_keeps_the_identity() {
        let mut coordinator = LifecycleCoordinator::new();
        let app = new_app();

        let launch = decide(
            AppState::Installed,
            Engine::WebKit,
            &Trigger::Request {
                request: Request::Open,
                presence: Presence::NoRuntime,
            },
        );
        let steps: Vec<(AppState, Option<&str>)> = launch
            .transitions
            .iter()
            .map(|step| (step.to, step.details.as_deref()))
            .collect();
        let plan = coordinator
            .accept(Committed::for_test(app, &steps), launch)
            .unwrap();
        let token = match plan {
            Plan::Act {
                action: Action::Spawn { token },
                ..
            } => token,
            other => panic!("expected a spawn, got {other:?}"),
        };
        let identity = RuntimeIdentity {
            handle: 0x5eed,
            incarnation: token.generation,
        };

        let loaded = coordinator
            .observe(
                &token,
                AppState::Launching,
                Engine::WebKit,
                &Observation::LoadFinished { url_ok: true },
            )
            .unwrap();
        let steps: Vec<(AppState, Option<&str>)> = loaded
            .transitions
            .iter()
            .map(|step| (step.to, step.details.as_deref()))
            .collect();
        coordinator
            .accept_for(
                &token,
                Some(identity),
                Committed::for_test(app, &steps),
                loaded,
            )
            .unwrap();
        assert!(coordinator.is_current(&token), "a load keeps the token");

        let closed = coordinator
            .observe(
                &token,
                AppState::Active,
                Engine::WebKit,
                &Observation::WindowClosed,
            )
            .unwrap();
        assert_eq!(
            states(&closed),
            vec![AppState::Unloading, AppState::Unloaded]
        );
        let steps: Vec<(AppState, Option<&str>)> = closed
            .transitions
            .iter()
            .map(|step| (step.to, step.details.as_deref()))
            .collect();
        coordinator
            .accept_for(
                &token,
                Some(identity),
                Committed::for_test(app, &steps),
                closed,
            )
            .unwrap();

        assert!(!coordinator.is_current(&token));
        assert_eq!(coordinator.current_token(app), None);
        let retained = coordinator
            .last_known_runtime(app)
            .expect("the identity survives the close");
        assert_eq!(retained.retired_generation, token.generation);
        assert_eq!(retained.identity, Some(identity));
    }
}
