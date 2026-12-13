//! Typed errors for the whole crate.
//!
//! Every layer returns [`NexusError`]; callers either handle it or propagate it
//! to a place that logs it with context. Nothing is silently discarded.

use crate::models::app::ValidationError;
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub enum NexusError {
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("filesystem error: {0}")]
    Io(#[from] std::io::Error),

    #[error("configuration error: {0}")]
    Config(String),

    #[error("invalid input: {0}")]
    Validation(#[from] ValidationError),

    #[error("invalid lifecycle transition: {from} -> {to}")]
    InvalidTransition { from: String, to: String },

    #[error("not found: {0}")]
    NotFound(String),

    #[error("data integrity error: {0}")]
    Data(String),

    /// A commit receipt was presented with a decision it does not describe.
    /// This is a checked condition in every build: accepting it would start or
    /// track a runtime whose rows were never written as planned.
    #[error("commit receipt for {app_id} does not match the accepted decision: {reason}")]
    CommittedDecisionMismatch { app_id: Uuid, reason: String },

    /// A callback carried a token that was retired or replaced before the
    /// observation was processed. It must not touch the new generation.
    #[error("stale runtime token for {app_id} (generation {generation})")]
    StaleRuntimeToken { app_id: Uuid, generation: u64 },

    /// An observation an engine cannot produce. A programming error in an
    /// adapter, rejected before it can alter lifecycle state or a token.
    #[error("unsupported {observation} observation for {engine}")]
    UnsupportedObservation { engine: String, observation: String },

    /// A profile directory problem: refused creation, foreign data, a recorded
    /// path that does not match its identity, or unreadable metadata.
    #[error("profile error: {0}")]
    Profile(String),

    /// The database was written by a newer schema version. Opening it would let
    /// this build write rows it does not understand, so startup stops before
    /// the first write. The file is not migrated, downgraded or touched.
    #[error(
        "database schema version {found} is newer than version {supported}, the newest this NEXUS build supports; this NEXUS version cannot use the database. Install a newer NEXUS, or start NEXUS with a different data directory. The database was not modified."
    )]
    SchemaTooNew { found: i64, supported: i64 },

    /// The schema version could not be read: the file is not an SQLite
    /// database, its header is damaged, or its version is not a number this
    /// build can interpret. Nothing was written.
    #[error("database schema version cannot be read: {reason}; NEXUS did not modify the database")]
    SchemaUnreadable { reason: String },

    /// Another NEXUS process holds the database ownership lock. The failing
    /// instance must not construct a runtime-owning context, reconcile, adopt
    /// or write lifecycle state.
    #[error("{0}")]
    DatabaseOwned(String),
}

pub type Result<T> = std::result::Result<T, NexusError>;
