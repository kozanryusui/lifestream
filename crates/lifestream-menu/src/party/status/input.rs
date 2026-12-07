//! Status page selection and party cycling live here.

use super::{render, StatusPage};
use crate::art::{MenuArt, MenuContext};
use crate::input::MenuInput;
use crate::name_entry::{is_playable_character, spawn_name_entry_ui, NameEntryState, StatusRename};
use crate::party::{context::PartyMenuContext, helpers::cycle_party_slot, transition};
use lifestream_app::game::GameMemory;
use lifestream_app::player_input::InputButton;
use lifestream_app::resource::ItemCatalog;
use lifestream_formats::CharacterId;
use lifestream_media::audio::{PlaySound, SoundEffect};
use lifestream_ui::LifestreamUi;

use bevy::prelude::*;
use lifestream_state::ActivePartySlot;

/// Handles settled Status input.
///
/// Assist opens a rename of the shown character above the screen; the name entry
/// input owns the buttons until the rename ends.
pub(super) fn handle(
    art: Res<MenuArt>,
    mut commands: Commands,
    input: Res<MenuInput>,
    mut menu: PartyMenuContext,
    memory: Res<GameMemory>,
    catalog: Res<ItemCatalog>,
    mut ui: LifestreamUi,
    mut sounds: MessageWriter<PlaySound>,
    rename: Option<Res<StatusRename>>,
    name_entry: Option<Res<NameEntryState>>,
) {
    let Some(status) = menu.status_input() else {
        return;
    };
    if rename.is_some() {
        if name_entry.is_none() {
            commands.remove_resource::<StatusRename>();
            commands
                .entity(status.ui.screen.root)
                .insert(Visibility::Inherited);
            render::refresh(
                &mut MenuContext {
                    art: &art,
                    commands: &mut commands,
                    ui: &mut ui,
                },
                status.ui,
                status.state,
                &memory.memory,
                &catalog,
            );
        }
        return;
    }
    if input.was_pressed(InputButton::Assist) {
        let party = memory.memory.party_members();
        let character = match status.state.party_slot {
            ActivePartySlot::First => &party[0],
            ActivePartySlot::Second => &party[1],
            ActivePartySlot::Third => &party[2],
        };
        // Flashback identities have no record to rename; the playable
        // Sephiroth has his own record.
        let renamable = is_playable_character(character)
            || (*character == CharacterId::Sephiroth && memory.memory.has_playable_sephiroth());
        let name = renamable
            .then(|| memory.memory.character_name(character))
            .flatten();
        if let Some(name) = name {
            let state = NameEntryState::for_rename(
                *character,
                &name,
                &ui.text.game.name_entry,
                &ui.text.language,
            );
            spawn_name_entry_ui(&mut commands, &mut ui, &state);
            commands.insert_resource(state);
            commands.insert_resource(StatusRename);
            commands
                .entity(status.ui.screen.root)
                .insert(Visibility::Hidden);
            sounds.write(PlaySound::menu(SoundEffect::Cursor));
        }
        return;
    }
    if input.was_pressed_or_repeated(InputButton::Cancel) {
        sounds.write(PlaySound::menu(SoundEffect::Back));
        transition::start_to_main(
            &mut commands,
            &mut ui,
            status.transition,
            &status.ui.screen,
            &status.ui.command,
        );
        return;
    }
    if input.was_pressed_or_repeated(InputButton::Ok) {
        status.state.page = match status.state.page {
            StatusPage::Statistics => StatusPage::Elements,
            StatusPage::Elements => StatusPage::Statuses,
            StatusPage::Statuses => StatusPage::Statistics,
        };
    } else {
        let direction = if input.was_pressed_or_repeated(InputButton::PagePrevious) {
            -1
        } else if input.was_pressed_or_repeated(InputButton::PageNext) {
            1
        } else {
            return;
        };
        cycle_party_slot(&mut status.state.party_slot, &memory.memory, direction);
    }
    sounds.write(PlaySound::menu(SoundEffect::Cursor));
    render::refresh(
        &mut MenuContext {
            art: &art,
            commands: &mut commands,
            ui: &mut ui,
        },
        status.ui,
        status.state,
        &memory.memory,
        &catalog,
    );
}
