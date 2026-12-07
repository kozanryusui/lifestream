//! Tutorial sessions drive ordinary party screens and own physical acknowledgement.
//!
//! Field requests acquire the party lifecycle. Playback publishes semantic input
//! before screen handlers; closure releases the waiting field operation.

mod launch;
mod playback;
mod presentation;
mod render;
mod state;

pub(super) use presentation::{cleanup, TutorialUi};
pub(super) use state::TutorialSession;

use super::{input, party::PartyMenuSystems, save_browser::SaveBrowserSystems};
use bevy::prelude::*;
use lifestream_ui::animation::UiWindowRectSystems;

use super::host::{MenuHostSystems, TutorialRequest};

/// Registers launch, input preparation, completion, and retained overlay drawing.
pub(super) fn register(app: &mut App) {
    app.init_resource::<TutorialUi>()
        .add_systems(
            Update,
            launch::launch
                .in_set(MenuHostSystems::Tutorial)
                .before(input::sample)
                .run_if(on_message::<TutorialRequest>),
        )
        .add_systems(
            Update,
            playback::prepare
                .after(input::sample)
                .before(PartyMenuSystems::Update)
                .before(SaveBrowserSystems)
                .run_if(resource_exists::<TutorialSession>),
        )
        .add_systems(
            Update,
            (playback::finish, render::render)
                .chain()
                .after(PartyMenuSystems::Update)
                .after(SaveBrowserSystems)
                .before(super::close::menu_handle_party_closed)
                .before(UiWindowRectSystems)
                .run_if(resource_exists::<TutorialSession>),
        );
}
