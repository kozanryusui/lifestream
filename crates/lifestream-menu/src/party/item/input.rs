//! Item input advances animations before consuming paused-field controls.

use super::{actions, animation, render};
use crate::art::{MenuArt, MenuContext};
use crate::{
    input::MenuInput,
    party::{context::PartyMenuContext, outcome::MenuChange, presentation},
};
use bevy::prelude::*;
use lifestream_app::game::GameMemory;
use lifestream_app::resource::ItemCatalog;
use lifestream_media::audio::PlaySound;
use lifestream_ui::LifestreamUi;

/// Handles Item input after screen transitions, refreshing content after accepted operations.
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
    let Some(item) = menu.item_input() else {
        return;
    };
    let state = &mut *item.state;
    if animation::advance(
        &mut MenuContext {
            art: &art,
            commands: &mut commands,
            ui: &mut ui,
        },
        item.ui,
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
    let Some(item) = menu.item_input() else {
        return;
    };
    if change == MenuChange::Characters {
        item.state.characters = presentation::characters(&memory.memory, &catalog);
        item.ui.party_revision = item.ui.party_revision.wrapping_add(1);
    }
    if change != MenuChange::Presentation {
        item.ui.revision = item.ui.revision.wrapping_add(1);
    }
    render::refresh(
        &mut MenuContext {
            art: &art,
            commands: &mut commands,
            ui: &mut ui,
        },
        item.ui,
        item.state,
        &memory.memory,
        &catalog,
    );
}
