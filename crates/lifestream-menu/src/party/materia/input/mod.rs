//! Materia input dispatch lives here.
//!
//! Focus modules mutate selector state and authoritative memory, then report
//! whether the dispatcher refreshes content or starts a party-screen transition.

mod arrange;
mod check;
mod exchange;
mod normal;
mod outcome;

use super::{
    render,
    state::{MateriaArrangeCommand, MateriaMenuFocus},
};
use crate::art::{MenuArt, MenuContext};
use crate::input::MenuInput;
use crate::party::{
    context::PartyMenuContext, helpers::cycle_party_slot, state::PartyDestination, transition,
};
use lifestream_app::game::GameMemory;
use lifestream_app::player_input::InputButton;
use lifestream_app::player_input::PlayerInput;
use lifestream_app::resource::ItemCatalog;
use lifestream_media::audio::{PlaySound, SoundEffect};
use lifestream_ui::LifestreamUi;

use bevy::prelude::*;
use lifestream_state::FF7Memory;
use outcome::MateriaInputOutcome;

/// Processes Materia input while its screen is interactive.
pub(super) fn handle(
    art: Res<MenuArt>,
    mut commands: Commands,
    input: Res<MenuInput>,
    mut menu: PartyMenuContext,
    mut memory: ResMut<GameMemory>,
    catalog: Res<ItemCatalog>,
    mut ui: LifestreamUi,
    mut sounds: MessageWriter<PlaySound>,
) {
    let Some(materia) = menu.materia_input() else {
        return;
    };
    if switch_party_member(&input, materia.state, &memory.memory) {
        let change = render::MateriaViewChange::for_focus(&materia.state.focus);
        render::refresh(
            &mut MenuContext {
                art: &art,
                commands: &mut commands,
                ui: &mut ui,
            },
            materia.ui,
            materia.state,
            &memory.memory,
            &catalog,
            change,
        );
        return;
    }
    let outcome = match &materia.state.focus {
        MateriaMenuFocus::Sockets(_)
        | MateriaMenuFocus::Header(_)
        | MateriaMenuFocus::Stock { .. } => {
            normal::handle(&input, materia.state, &mut memory, &catalog, &mut sounds)
        }
        MateriaMenuFocus::Arrange { .. }
        | MateriaMenuFocus::Trash { .. }
        | MateriaMenuFocus::TrashConfirm { .. } => {
            arrange::handle(&input, materia.state, &mut memory, &catalog, &mut sounds)
        }
        MateriaMenuFocus::Check { .. } | MateriaMenuFocus::Abilities { .. } => {
            check::handle(&input, materia.state, &memory.memory, &catalog, &mut sounds)
        }
        MateriaMenuFocus::Exchange(_) => {
            exchange::handle(&input, materia.state, &mut memory, &catalog, &mut sounds)
        }
    };
    match outcome {
        MateriaInputOutcome::Unchanged => {}
        MateriaInputOutcome::Refresh => {
            let change = render::MateriaViewChange::for_focus(&materia.state.focus);
            render::refresh(
                &mut MenuContext {
                    art: &art,
                    commands: &mut commands,
                    ui: &mut ui,
                },
                materia.ui,
                materia.state,
                &memory.memory,
                &catalog,
                change,
            );
        }
        MateriaInputOutcome::CloseExchange => {
            materia.state.focus = MateriaMenuFocus::Arrange {
                command: MateriaArrangeCommand::Exchange,
            };
            sounds.write(PlaySound::menu(SoundEffect::Back));
            let change = render::MateriaViewChange::for_focus(&materia.state.focus);
            render::refresh(
                &mut MenuContext {
                    art: &art,
                    commands: &mut commands,
                    ui: &mut ui,
                },
                materia.ui,
                materia.state,
                &memory.memory,
                &catalog,
                change,
            );
        }
        MateriaInputOutcome::ToMain => transition::start_to_main(
            &mut commands,
            &mut ui,
            materia.transition,
            &materia.ui.screen,
            &materia.ui.command,
        ),
        MateriaInputOutcome::ToEquip => transition::start_between_submenus(
            &mut commands,
            &mut ui,
            materia.transition,
            &materia.ui.screen,
            &materia.ui.command,
            PartyDestination::Equip {
                party_slot: materia.state.party_slot,
            },
        ),
    }
}

/// Applies page input in focuses that permit active-party switching.
fn switch_party_member(
    input: &PlayerInput,
    state: &mut super::state::MateriaMenuState,
    memory: &FF7Memory,
) -> bool {
    if !matches!(
        &state.focus,
        MateriaMenuFocus::Sockets(_)
            | MateriaMenuFocus::Header(_)
            | MateriaMenuFocus::Arrange { .. }
    ) {
        return false;
    }
    let direction = if input.was_pressed_or_repeated(InputButton::PagePrevious) {
        -1
    } else if input.was_pressed_or_repeated(InputButton::PageNext) {
        1
    } else {
        return false;
    };
    cycle_party_slot(&mut state.party_slot, memory, direction)
}
