//! Character name-entry menu.
//!
//! This module owns the modal name editor opened by field menu requests. The
//! transition owner creates [`NameEntryState`] after the field has faded to
//! black, this module renders the four-window screen during the menu fade, and
//! [`name_entry_handle_input`] commits the edited menu-text bytes before the
//! transition returns control to the field.

mod input;
mod layout;
mod render;
mod state;

use super::GameMenuState;

use bevy::prelude::*;
use lifestream_formats::CharacterId;

pub(super) use input::name_entry_handle_input;
pub(super) use render::{remove_name_entry_screen, spawn_name_entry_ui, NameEntryUiEntities};
pub(super) use state::{NameEntryState, StatusRename};

/// Registers name-entry cleanup with the game-menu lifecycle state.
pub(super) fn register(app: &mut App) {
    app.add_systems(OnExit(GameMenuState::NameEntry), cleanup_name_entry);
}

/// Removes name-entry resources after the lifecycle leaves its interactive state.
fn cleanup_name_entry(mut commands: Commands, ui_entities: Res<NameEntryUiEntities>) {
    remove_name_entry_screen(&mut commands, &ui_entities);
    commands.remove_resource::<NameEntryState>();
}

/// Returns whether `character` targets a savemap character record accepted by name entry.
pub(super) fn is_playable_character(character: &CharacterId) -> bool {
    matches!(
        character,
        CharacterId::Cloud
            | CharacterId::Barret
            | CharacterId::Tifa
            | CharacterId::Aeris
            | CharacterId::RedXIII
            | CharacterId::Yuffie
            | CharacterId::CaitSith
            | CharacterId::Vincent
            | CharacterId::Cid
    )
}
