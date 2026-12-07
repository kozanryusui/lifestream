//! Scripted party selection adapts the common screen to the parent lifecycle.
//!
//! Input starts the closing fade after size validation. The parent removes the
//! screen before reconciling membership and notifying the waiting field script.

use super::{handle, refresh, PartySelectState, PartySelectUi, SelectionOutcome};
use crate::art::{MenuArt, MenuContext};
use crate::{
    fade::write_party_selection_fade,
    state::{ActiveMenuTransition, ScriptedMenu, ScriptedPhase},
};
use lifestream_app::game::GameMemory;
use lifestream_app::player_input::PlayerInput;
use lifestream_app::resource::ItemCatalog;
use lifestream_media::audio::PlaySound;
use lifestream_ui::{fade::FadeMessage, LifestreamUi};

use bevy::prelude::*;

/// Processes scripted selection while the parent overlay is settled.
pub(super) fn handle_input(
    art: Res<MenuArt>,
    mut commands: Commands,
    input: Res<PlayerInput>,
    time: Res<Time<Real>>,
    mut state: ResMut<PartySelectState>,
    mut mounted: ResMut<PartySelectUi>,
    mut memory: ResMut<GameMemory>,
    catalog: Res<ItemCatalog>,
    mut ui: LifestreamUi,
    mut transition: ResMut<ActiveMenuTransition>,
    mut fades: MessageWriter<FadeMessage>,
    mut sounds: MessageWriter<PlaySound>,
) {
    let ActiveMenuTransition::Scripted {
        menu: ScriptedMenu::PartySelect { .. },
        phase,
    } = &mut *transition
    else {
        return;
    };
    if *phase != ScriptedPhase::Interactive {
        return;
    }
    match handle(
        &input,
        &mut state,
        &mut memory,
        &catalog,
        &mut sounds,
        time.delta_secs(),
    ) {
        SelectionOutcome::Unchanged => {}
        SelectionOutcome::Changed => refresh(
            &mut MenuContext {
                art: &art,
                commands: &mut commands,
                ui: &mut ui,
            },
            &mut mounted,
            &state,
            &memory.memory,
            &catalog,
        ),
        SelectionOutcome::Close => {
            *phase = ScriptedPhase::MenuFadeOut;
            write_party_selection_fade(&mut fades, false);
        }
    }
}

/// Removes scripted screen resources after the closing overlay becomes opaque.
pub(super) fn cleanup(mut commands: Commands, mounted: Res<PartySelectUi>, mut ui: LifestreamUi) {
    mounted.unmount(&mut commands, &mut ui);
    commands.remove_resource::<PartySelectState>();
    commands.remove_resource::<PartySelectUi>();
}
