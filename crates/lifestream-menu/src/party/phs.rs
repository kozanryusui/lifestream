//! PHS adapts party selection to the paused party-menu session.
//!
//! The session owns selection state and entities. Closing hides portraits before
//! the internal transition returns to Main; accepted swaps remain committed.

use super::{context::PartyMenuContext, transition};
use crate::art::{MenuArt, MenuContext};
use crate::{
    input::MenuInput,
    party_select::{handle, refresh, SelectionOutcome},
};
use lifestream_app::game::GameMemory;
use lifestream_app::resource::ItemCatalog;
use lifestream_media::audio::PlaySound;
use lifestream_ui::LifestreamUi;

use bevy::prelude::*;

/// Processes PHS input after internal transition completion during Update.
pub(super) fn handle_input(
    art: Res<MenuArt>,
    mut commands: Commands,
    input: Res<MenuInput>,
    time: Res<Time<Real>>,
    mut menu: PartyMenuContext,
    mut memory: ResMut<GameMemory>,
    catalog: Res<ItemCatalog>,
    mut ui: LifestreamUi,
    mut sounds: MessageWriter<PlaySound>,
) {
    let Some(context) = menu.phs_input() else {
        return;
    };
    match handle(
        &input,
        context.state,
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
            context.ui,
            context.state,
            &memory.memory,
            &catalog,
        ),
        SelectionOutcome::Close => {
            // Portraits are not drawn during the fade-out to Main; the summaries and windows fade.
            if let Some(root) = context.ui.portraits.take() {
                commands.entity(root).despawn();
            }
            transition::start_to_main(
                &mut commands,
                &mut ui,
                context.transition,
                &context.ui.screen,
                &context.ui.command,
            );
        }
    }
}
