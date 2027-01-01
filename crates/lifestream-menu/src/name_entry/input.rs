//! Name-entry input system.
//!
//! Input is consumed during the variable frame while the field is paused for a
//! menu. The system edits [`NameEntryState`] in menu-text bytes and starts the
//! menu fade-out only after the `Select` command commits the name. A rename from
//! the Status screen has no fade and returns to Status.

use super::{
    render::{
        position_name_entry_cursor, refresh_name_entry_grid, remove_name_entry_screen,
        update_name_entry_buffer, NameEntryUiEntities,
    },
    state::{NameEntryCommand, NameEntryPanel, NameEntryState},
};
use crate::{
    fade::write_black_fade,
    state::{ActiveMenuTransition, ScriptedMenu, ScriptedPhase},
};
use lifestream_app::game::{GameMemory, GameRandom};
use lifestream_app::player_input::{InputButton, PlayerInput};
use lifestream_app::resource::{GrowthCatalog, ItemCatalog};
use lifestream_media::audio::{PlaySound, SoundEffect};
use lifestream_state::rules::growth;
use lifestream_ui::{
    fade::{FadeLayer, FadeMessage},
    LifestreamUi,
};

use bevy::ecs::message::MessageWriter;
use bevy::prelude::*;
use lifestream_formats::CharacterId;
use lifestream_types::NameEntryTarget;
use lifestream_types::TimedFadeKind;
use log::warn;
use rand::rngs::SmallRng;

/// Handles name-entry movement, edit commands, and commit during [`Update`].
pub(crate) fn name_entry_handle_input(
    mut commands: Commands,
    player_input: Res<PlayerInput>,
    mut state: ResMut<NameEntryState>,
    mut transition: ResMut<ActiveMenuTransition>,
    mut field_memory: ResMut<GameMemory>,
    catalogs: Option<(Res<ItemCatalog>, Res<GrowthCatalog>)>,
    mut random: ResMut<GameRandom>,
    mut fade_writer: MessageWriter<FadeMessage>,
    mut sound_writer: MessageWriter<PlaySound>,
    mut ui: LifestreamUi,
    mut ui_entities: ResMut<NameEntryUiEntities>,
) {
    // A rename from Status has no scripted transition of its own.
    let mut rename_phase = ScriptedPhase::Interactive;
    let phase = match (&mut *transition, state.renaming) {
        (_, true) => &mut rename_phase,
        (
            ActiveMenuTransition::Scripted {
                menu: ScriptedMenu::NameEntry { .. },
                phase,
            },
            false,
        ) => phase,
        _ => return,
    };
    if *phase != ScriptedPhase::Interactive {
        return;
    }

    let mut cursor_changed = false;
    let mut name_buffer_changed = false;
    let mut sound_effect = None;
    if player_input.was_pressed_or_repeated(InputButton::Up) {
        cursor_changed = state.move_up();
    } else if player_input.was_pressed_or_repeated(InputButton::Down) {
        cursor_changed = state.move_down();
    } else if player_input.was_pressed_or_repeated(InputButton::Left) {
        cursor_changed = state.move_left();
    } else if player_input.was_pressed_or_repeated(InputButton::Right) {
        cursor_changed = state.move_right();
    } else if player_input.was_pressed(InputButton::Start) {
        cursor_changed =
            state.panel != NameEntryPanel::Commands || state.command != NameEntryCommand::Select;
        state.panel = NameEntryPanel::Commands;
        state.command = NameEntryCommand::Select;
    } else if player_input.was_pressed(InputButton::Cancel) {
        sound_effect = Some(SoundEffect::Back);
        name_buffer_changed = state.delete_last();
        // Cancel on an empty name leaves a rename without a change.
        if state.renaming && !name_buffer_changed {
            play_system_sound(&mut sound_writer, SoundEffect::Back);
            close_rename(&mut commands, &ui_entities);
            return;
        }
    } else if player_input.was_pressed(InputButton::Ok) {
        if state.panel == NameEntryPanel::Grid {
            sound_effect = Some(SoundEffect::Cursor);
            name_buffer_changed = state.append_selected_grid_byte();
        } else {
            sound_effect = Some(if state.command == NameEntryCommand::Delete {
                SoundEffect::Back
            } else {
                SoundEffect::Cursor
            });
            match handle_command(
                &mut state,
                phase,
                &mut field_memory,
                catalogs
                    .as_ref()
                    .map(|(items, growth)| (&**items, &**growth)),
                &mut random.rng,
                &mut fade_writer,
            ) {
                NameEntryCommandResult::Closing => {
                    if let Some(sound_effect) = sound_effect {
                        play_system_sound(&mut sound_writer, sound_effect);
                    }
                    if state.renaming {
                        close_rename(&mut commands, &ui_entities);
                    }
                    return;
                }
                NameEntryCommandResult::BufferChanged => {
                    name_buffer_changed = true;
                }
                NameEntryCommandResult::GridChanged => {
                    refresh_name_entry_grid(&mut commands, &mut ui, &mut ui_entities, &state);
                }
                NameEntryCommandResult::NoChange => {}
            }
        }
    }

    if cursor_changed && sound_effect.is_none() {
        sound_effect = Some(SoundEffect::Cursor);
    }
    if let Some(sound_effect) = sound_effect {
        play_system_sound(&mut sound_writer, sound_effect);
    }
    if cursor_changed {
        position_name_entry_cursor(&mut commands, &ui, &state, &ui_entities);
    }
    if name_buffer_changed {
        update_name_entry_buffer(&mut commands, &mut ui, &mut ui_entities, &state);
    }
}

/// Removes the name entry screen of a rename and lets Status continue.
///
/// Status sees the missing [`NameEntryState`] in the same update, because name
/// entry input runs before the party menu update.
fn close_rename(commands: &mut Commands, ui_entities: &NameEntryUiEntities) {
    remove_name_entry_screen(commands, ui_entities);
    commands.remove_resource::<NameEntryState>();
}

/// Result of applying a right-hand name-entry command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NameEntryCommandResult {
    /// The command left the edit buffer and transition unchanged.
    NoChange,
    /// The command changed the edit buffer.
    BufferChanged,
    /// The command changed the kana set of the grid.
    GridChanged,
    /// The command committed the name and started the close transition.
    Closing,
}

/// Applies the selected command and returns the state change it caused.
fn handle_command(
    state: &mut NameEntryState,
    phase: &mut ScriptedPhase,
    field_memory: &mut GameMemory,
    catalogs: Option<(&ItemCatalog, &GrowthCatalog)>,
    rng: &mut SmallRng,
    fade_writer: &mut MessageWriter<FadeMessage>,
) -> NameEntryCommandResult {
    if state.command == NameEntryCommand::Kana {
        state.katakana = !state.katakana;
        NameEntryCommandResult::GridChanged
    } else if state.command == NameEntryCommand::Space {
        if state.append_space() {
            NameEntryCommandResult::BufferChanged
        } else {
            NameEntryCommandResult::NoChange
        }
    } else if state.command == NameEntryCommand::Delete {
        if state.delete_last() {
            NameEntryCommandResult::BufferChanged
        } else {
            NameEntryCommandResult::NoChange
        }
    } else if state.command == NameEntryCommand::Default {
        if state.restore_default() {
            NameEntryCommandResult::BufferChanged
        } else {
            NameEntryCommandResult::NoChange
        }
    } else {
        if state.buffer.is_empty() {
            return NameEntryCommandResult::NoChange;
        }
        match &state.target {
            NameEntryTarget::Chocobo => field_memory.memory.set_entered_chocobo_name(&state.buffer),
            NameEntryTarget::Character(character) => {
                commit_character_name(state, character, field_memory, catalogs, rng)
            }
        }
        if state.renaming {
            return NameEntryCommandResult::Closing;
        }
        *phase = ScriptedPhase::MenuFadeOut;
        write_black_fade(
            fade_writer,
            FadeLayer::MenuOverlay,
            TimedFadeKind::ColorOverlayFadeOut,
            0.0,
        );
        NameEntryCommandResult::Closing
    }
}

/// Writes a committed character name and applies the join rules of a late-joining character.
fn commit_character_name(
    state: &NameEntryState,
    character: &CharacterId,
    field_memory: &mut GameMemory,
    catalogs: Option<(&ItemCatalog, &GrowthCatalog)>,
    rng: &mut SmallRng,
) {
    let wrote_name = field_memory
        .memory
        .set_character_name(character, state.committed_name());
    if !wrote_name {
        warn!(
            "Name-entry commit target did not map to a savemap record: {:?}",
            character
        );
    }
    if *character == CharacterId::Cloud
        && !field_memory.memory.copy_cloud_name_to_name_entry_alias()
    {
        warn!("Cloud name-entry alias copy failed");
    }
    // A named member other than Cloud joins at the level its kernel rule selects.
    if !state.renaming
        && (CharacterId::Barret.to_raw()..=CharacterId::Cid.to_raw()).contains(&character.to_raw())
    {
        match catalogs {
            Some((items, growth)) => {
                if let Err(error) =
                    growth::join(&mut field_memory.memory, items, growth, character, rng)
                {
                    warn!("Join level for {:?} was not applied: {error:#}", character);
                }
            }
            None => warn!("Join level for {:?} needs the gameplay catalogs", character),
        }
    }
}

/// Requests playback for a menu system sound.
fn play_system_sound(sound_writer: &mut MessageWriter<PlaySound>, sound_effect: SoundEffect) {
    sound_writer.write(PlaySound::menu(sound_effect));
}
