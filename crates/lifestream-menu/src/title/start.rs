//! Starts new games from a start profile.
//!
//! New Game and plugins start a game the same way: the initial memory of the
//! game data, changed by the profile's memory transform, replaces the game
//! memory, the title exits, and the profile's start field loads. Plugins send
//! [`StartNewGame`] while the title is ready, for example after their
//! [`super::NewGameVariant`] was confirmed.

use super::TitlePhase;

use anyhow::Result;
use bevy::prelude::*;
use lifestream_app::game::GameMemory;
use lifestream_app::scene::{FieldEntry, FieldSpawn};
use lifestream_state::FF7Memory;
use log::error;
use std::sync::Arc;

/// Field archive name loaded when the player starts a fresh game.
///
/// Map id `0x74`, which resolves through to `md1stin`.
pub(super) const INITIAL_NEW_GAME_FIELD_NAME: &str = "md1stin";

/// Changes the initial memory of a new game.
pub type StartTransform = Arc<dyn Fn(&mut FF7Memory) -> Result<()> + Send + Sync>;

/// Describes how a new game starts.
#[derive(Clone)]
pub struct StartProfile {
    /// Changes the initial memory; `None` keeps it.
    pub memory: Option<StartTransform>,
    /// Start field archive name in `ff7/data/field`.
    pub field: String,
    /// Player placement; `None` leaves it to the field's init scripts.
    pub spawn: Option<FieldSpawn>,
}

impl StartProfile {
    /// Returns the profile of the vanilla New Game: unchanged initial memory, field `md1stin`.
    pub fn new_game() -> Self {
        Self {
            memory: None,
            field: INITIAL_NEW_GAME_FIELD_NAME.to_string(),
            spawn: None,
        }
    }
}

/// Requests a new game with a start profile.
///
/// Plugins write it while the title is in [`TitlePhase::Ready`]; the title
/// consumes it in the same or the next update.
#[derive(Message, Clone)]
pub struct StartNewGame(pub StartProfile);

/// Starts a new game with `profile`.
///
/// A failing memory transform leaves the title and the game memory unchanged
/// and logs the error.
pub(super) fn start_new_game(
    profile: &StartProfile,
    field_memory: &mut GameMemory,
    next_state: &mut NextState<TitlePhase>,
    field_loads: &mut MessageWriter<FieldEntry>,
) {
    let mut memory = field_memory.initial_memory.clone();
    if let Some(transform) = &profile.memory {
        if let Err(failure) = transform(&mut memory) {
            error!("New game start profile failed: {failure:#}");
            return;
        }
    }
    field_memory.replace_memory(memory);
    next_state.set(TitlePhase::Exit);
    field_loads.write(FieldEntry {
        name: profile.field.clone(),
        spawn: profile.spawn,
    });
}

/// Starts the games that plugins request.
///
/// Runs in [`TitlePhase::Ready`] after the selection handling.
pub(super) fn main_screen_start_requested_games(
    mut requests: MessageReader<StartNewGame>,
    mut field_memory: ResMut<GameMemory>,
    mut next_state: ResMut<NextState<TitlePhase>>,
    mut field_loads: MessageWriter<FieldEntry>,
) {
    if let Some(StartNewGame(profile)) = requests.read().next() {
        start_new_game(
            profile,
            &mut field_memory,
            &mut next_state,
            &mut field_loads,
        );
    }
}
