//! Typed errors for the whole crate.
//!
//! Every layer returns [`NexusError`]; callers either handle it or propagate it
//! to a place that logs it with context. Nothing is silently discarded.

use crate::models::app::ValidationError;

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

    /// A profile directory problem: refused creation, foreign data, a recorded
    /// path that does not match its identity, or unreadable metadata.
    #[error("profile error: {0}")]
    Profile(String),
}

pub type Result<T> = std::result::Result<T, NexusError>;
