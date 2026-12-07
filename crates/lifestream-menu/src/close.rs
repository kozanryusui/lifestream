//! Party closure releases gameplay input after all menu panels finish closing.

use super::host::MenuCompleted;
use super::{
    fade::write_black_fade,
    party,
    state::{ActiveMenuTransition, PartyHost, PartyPhase},
    tutorial::{self, TutorialSession, TutorialUi},
    GameMenuState,
};
use bevy::prelude::*;
use lifestream_app::game::GameMemory;
use lifestream_app::scene::SceneRequest;
use lifestream_types::TimedFadeKind;
use lifestream_ui::{
    fade::{FadeLayer, FadeMessage},
    LifestreamUi,
};
use log::info;

/// Reconciles party membership and starts the host return fade after panel closure.
///
/// Membership reaches memory before pause release; menu order does not select
/// a controlled entity or change surviving field slots.
pub(super) fn menu_handle_party_closed(
    mut commands: Commands,
    mut memory: ResMut<GameMemory>,
    mut ui: LifestreamUi,
    mounted: Option<Res<party::ActivePartyScreen>>,
    mut completed: MessageWriter<MenuCompleted>,
    mut scenes: MessageWriter<SceneRequest>,
    mut fade_writer: MessageWriter<FadeMessage>,
    mut next_menu_state: ResMut<NextState<GameMenuState>>,
    tutorial: Option<Res<TutorialSession>>,
    mut tutorial_ui: ResMut<TutorialUi>,
    transition: Option<Res<ActiveMenuTransition>>,
) {
    let Some(mounted) = &mounted else {
        return;
    };
    let party::ActivePartyScreen::Main(mounted) = &**mounted else {
        return;
    };
    memory.memory.reconcile_field_party_from_menu();
    let script_waits = matches!(
        transition.as_deref(),
        Some(ActiveMenuTransition::Party {
            script_waits: true,
            ..
        })
    );
    if tutorial.is_some() {
        tutorial::cleanup(&mut commands, &mut tutorial_ui);
        completed.write(MenuCompleted);
    } else if script_waits {
        completed.write(MenuCompleted);
    }
    mounted.unmount(&mut commands, &mut ui);
    commands.remove_resource::<party::ActivePartyScreen>();
    commands.remove_resource::<party::PartyMenuSession>();
    // The pop resumes the host; the world then runs its own return fade.
    scenes.write(SceneRequest::Pop);
    match transition.as_deref() {
        Some(ActiveMenuTransition::Party {
            host: PartyHost::World,
            ..
        }) => {
            commands.remove_resource::<ActiveMenuTransition>();
            info!("Closed world party menu");
            return;
        }
        _ => {
            commands.insert_resource(ActiveMenuTransition::Party {
                host: PartyHost::Field,
                phase: PartyPhase::FieldFadeIn,
                script_waits: false,
            });
            write_black_fade(
                &mut fade_writer,
                FadeLayer::FieldOverlay,
                TimedFadeKind::ColorOverlayFadeIn,
                1.0,
            );
        }
    }
    next_menu_state.set(GameMenuState::Transition);
}
