//! NEXUS — native application manager for independent web applications.
//!
//! Phase 1 scope: native GTK4/libadwaita shell, SQLite-backed application
//! metadata, and a validated lifecycle state machine. No browser engine is
//! launched or embedded.
//!
//! The crate is split into a library and a thin binary so the integration
//! tests under `tests/` can exercise the database and core layers directly.

pub mod application;
pub mod config;
pub mod core;
pub mod database;
pub mod error;
pub mod logging;
pub mod models;
pub mod profiles;
pub mod ui;
pub mod webkit;

pub use application::run;
