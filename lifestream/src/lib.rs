//! Assembles the game application from the scene crates.
//!
//! The crate owns the scene director, the cross-scene integration plugins,
//! save activation, the UI wiring and, with the `dev-tools` feature, the
//! development automation.

#[cfg(feature = "dev-tools")]
pub mod automation;
#[cfg(feature = "dev-tools")]
pub mod control;
#[cfg(feature = "dev-tools")]
pub mod dev_tools;
#[cfg(feature = "dev-tools")]
pub mod field_patch;
#[cfg(feature = "dev-tools")]
pub mod frame_stats;
pub mod save;
#[cfg(feature = "dev-tools")]
pub mod scene_trace;
pub mod ui;

mod director;
mod integration;

/// Coordinates source suspension and restoration between scene plugins.
pub use integration::{
    ChocoboStartup, IntegrationPlugin, StartupCredits, StartupEncounter, StartupGame,
    StartupMinigame,
};
