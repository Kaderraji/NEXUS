//! NEXUS — native application manager for independent web applications.
//!
//! Native GTK4/libadwaita shell, SQLite-backed application metadata, a
//! validated lifecycle state machine, and two runtime engines: WebKitGTK 6
//! (embedded, one persistent profile and web view per application) and the
//! Chromium family (Phase 2B.3: an external Chrome or Brave window launched with
//! a dedicated profile and attributed back to its application).
//!
//! The crate is split into a library and a thin binary so the integration
//! tests under `tests/` can exercise the database and core layers directly.

pub mod application;
pub mod chromium;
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
