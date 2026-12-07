//! Registers application adapters between gameplay scene owners.
//!
//! Scene crates own simulation and presentation. The application coordinates
//! suspension, return and requests that cross their boundaries.

mod battle;
mod credits;
mod game_over;
mod menu;
mod minigame;
mod scene;
mod world;

pub use battle::StartupEncounter;
pub use credits::StartupCredits;
pub use minigame::{ChocoboStartup, StartupGame, StartupMinigame};

use bevy::prelude::*;

/// Registers scene handoff adapters after gameplay plugins install their contracts.
pub struct IntegrationPlugin;

impl Plugin for IntegrationPlugin {
    fn build(&self, app: &mut App) {
        battle::configure(app);
        credits::configure(app);
        game_over::configure(app);
        world::configure(app);
        menu::configure(app);
        minigame::configure(app);
        scene::configure(app);
    }
}
