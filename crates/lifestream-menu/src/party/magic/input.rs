//! Magic navigation and cast requests run after party transitions settle.

use super::{actions, render};
use crate::art::{MenuArt, MenuContext};
use crate::{
    input::MenuInput,
    party::{context::PartyMenuContext, outcome::MenuChange, presentation},
};
use lifestream_app::game::GameMemory;
use lifestream_app::resource::ItemCatalog;
use lifestream_media::audio::PlaySound;
use lifestream_ui::LifestreamUi;

use bevy::prelude::*;

/// Advances Magic animations and input, committing successful casts before refresh.
pub(super) fn handle(
    art: Res<MenuArt>,
    mut commands: Commands,
    input: Res<MenuInput>,
    mut menu: PartyMenuContext,
    mut memory: ResMut<GameMemory>,
    catalog: Res<ItemCatalog>,
    mut ui: LifestreamUi,
    mut sounds: MessageWriter<PlaySound>,
    time: Res<Time<Real>>,
) {
    let Some(magic) = menu.magic_input() else {
        return;
    };
    let state = &mut *magic.state;
    if super::animation::advance(
        &mut MenuContext {
            art: &art,
            commands: &mut commands,
            ui: &mut ui,
        },
        magic.ui,
        state,
        &input,
        time.delta_secs(),
        &memory.memory,
        &catalog,
    ) {
        return;
    }
    let outcome = actions::handle(&input, state, &mut memory.memory, &catalog);
    let Some(change) = menu.apply_outcome(outcome, &mut commands, &mut ui, &mut sounds) else {
        return;
    };
    let Some(magic) = menu.magic_input() else {
        return;
    };
    if change == MenuChange::Characters {
        magic.state.characters = presentation::characters(&memory.memory, &catalog);
        magic.ui.revision = magic.ui.revision.wrapping_add(1);
    }
    render::refresh(
        &mut MenuContext {
            art: &art,
            commands: &mut commands,
            ui: &mut ui,
        },
        magic.ui,
        magic.state,
        &memory.memory,
        &catalog,
    );
}
