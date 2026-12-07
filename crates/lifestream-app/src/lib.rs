//! Owns persistent game state and common runtime contracts.
//!
//! Gameplay plugins consume catalogs, character projections, input snapshots and
//! scene requests. This crate owns the fixed clock and boot data; gameplay scene
//! initialization, rendering and transitions remain with their plugins.

pub mod game;
pub mod interpolation;
pub mod language;
pub mod player_input;
pub mod preferences;
pub mod publication;
pub mod resource;
pub mod scene;
pub mod state;
pub mod user_dirs;
pub mod vfs;
