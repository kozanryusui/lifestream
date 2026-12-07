//! Uncapped Equip input dispatch lives here.
//!
//! The parent transition gates input. This system dispatches the active focus,
//! applies its typed outcome, and refreshes invalidated content.

use super::{
    candidate_input, category,
    outcome::EquipInputOutcome,
    render::refresh,
    state::{EquipMenuFocus, EquipMenuState},
};
use crate::art::{MenuArt, MenuContext};
use crate::{
    input::MenuInput,
    party::{context::PartyMenuContext, state::PartyDestination, transition},
};
use lifestream_app::game::GameMemory;
use lifestream_app::resource::ItemCatalog;
use lifestream_media::audio::PlaySound;
use lifestream_ui::LifestreamUi;

use bevy::prelude::*;

/// Processes Equip input while its screen is interactive.
pub(super) fn equip_handle_input(
    art: Res<MenuArt>,
    mut commands: Commands,
    input: Res<MenuInput>,
    mut menu: PartyMenuContext,
    mut memory: ResMut<GameMemory>,
    catalog: Res<ItemCatalog>,
    mut ui: LifestreamUi,
    mut sounds: MessageWriter<PlaySound>,
) {
    let Some(equip) = menu.equip_input() else {
        return;
    };
    let outcome = {
        let EquipMenuState {
            party_slot,
            category,
            focus,
            materia_handoff,
            materia_available,
        } = &mut *equip.state;
        match focus {
            EquipMenuFocus::Category => category::handle(
                &input,
                party_slot,
                category,
                &mut memory,
                &catalog,
                &mut sounds,
                *materia_handoff,
                *materia_available,
            ),
            EquipMenuFocus::Candidates(candidates) => candidate_input::handle(
                &input,
                party_slot,
                candidates,
                &mut memory,
                &catalog,
                &mut sounds,
                materia_handoff,
            ),
        }
    };
    let change = match outcome {
        EquipInputOutcome::Unchanged => return,
        EquipInputOutcome::TransitionToMain => {
            transition::start_to_main(
                &mut commands,
                &mut ui,
                equip.transition,
                &equip.ui.screen,
                &equip.ui.command,
            );
            return;
        }
        EquipInputOutcome::TransitionToMateria => {
            transition::start_between_submenus(
                &mut commands,
                &mut ui,
                equip.transition,
                &equip.ui.screen,
                &equip.ui.command,
                PartyDestination::Materia {
                    party_slot: equip.state.party_slot,
                },
            );
            return;
        }
        EquipInputOutcome::Refresh(change) => change,
        EquipInputOutcome::ChangeFocus { focus, refresh } => {
            equip.state.focus = focus;
            refresh
        }
    };
    refresh(
        &mut MenuContext {
            art: &art,
            commands: &mut commands,
            ui: &mut ui,
        },
        equip.ui,
        equip.state,
        &memory.memory,
        &catalog,
        change,
    );
}
