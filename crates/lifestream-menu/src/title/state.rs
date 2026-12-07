//! Main-screen state transitions.
//!
//! This module owns the transition systems that move the boot screen between
//! loading, running, browsing, and unloaded phases.

use super::{
    background::MainScreenBackground,
    continue_flow::NewGamePlusBrowsing,
    start::{start_new_game, StartProfile},
    MainScreenSelection, MainScreenSelectionMessage, TitlePhase,
};
use crate::options;
use lifestream_app::game::GameMemory;
use lifestream_ui::LifestreamUi;

use bevy::prelude::*;
use lifestream_app::scene::FieldEntry;
use log::info;

/// Requests the running phase once scene entities are present.
///
/// Runs after deferred spawn commands from [`TitlePhase::Load`] have
/// been applied. The background marker proves that the texture decoded and the
/// background quad was created.
pub(super) fn main_screen_finish_loading(
    background: Query<Entity, With<MainScreenBackground>>,
    mut next_state: ResMut<NextState<TitlePhase>>,
) {
    if !background.is_empty() {
        info!("Title screen shown");
        next_state.set(TitlePhase::Ready);
    }
}

/// Handles confirmed main-screen selections while the boot screen is running.
///
/// Runs after [`super::input::main_screen_handle_input`] so a confirmed
/// `NEW GAME` request can unload the boot scene and request the initial field
/// load in the same update frame. The field loader consumes
/// [`FieldEntry`] after the VFS and map list are available. `Continue` and
/// `NEW GAME+` open the save browser; [`NewGamePlusBrowsing`] selects its mode.
/// `Options` opens the graphics options above the title, which stays in
/// [`TitlePhase::Ready`] and skips its input until the options close.
pub(super) fn main_screen_handle_selection(
    mut commands: Commands,
    mut ui: LifestreamUi,
    mut messages: MessageReader<MainScreenSelectionMessage>,
    mut next_state: ResMut<NextState<TitlePhase>>,
    mut field_loads: MessageWriter<FieldEntry>,
    mut field_memory: ResMut<GameMemory>,
) {
    for message in messages.read() {
        match &message.selection {
            MainScreenSelection::NewGame => {
                start_new_game(
                    &StartProfile::new_game(),
                    &mut field_memory,
                    &mut next_state,
                    &mut field_loads,
                );
                return;
            }
            // The plugin of the variant starts its game.
            MainScreenSelection::Extension(_) => {}
            MainScreenSelection::Continue => {
                next_state.set(TitlePhase::Browsing);
            }
            MainScreenSelection::NewGamePlus => {
                commands.insert_resource(NewGamePlusBrowsing);
                next_state.set(TitlePhase::Browsing);
            }
            MainScreenSelection::Options => {
                options::open(
                    &mut commands,
                    &mut ui,
                    field_memory.memory.window_corner_colors(),
                );
            }
        }
    }
}
