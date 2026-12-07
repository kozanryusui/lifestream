//! Internal party-screen transitions live here.
//!
//! The parent party session owns its black overlay, command-window rectangle,
//! root replacement, and input gating. Both halves advance from real elapsed
//! time while the field remains paused and [`crate::GameMenuState`] remains
//! [`crate::GameMenuState::Party`].

use super::{
    mount,
    mounted::ActivePartyScreen,
    panel_animation,
    render::PartyMainUi,
    state::{MainPhase, PartyDestination, PartyMenuSession, PartyTransitionPhase},
    transition_command,
    transition_overlay::{start_overlay, TransitionTitle, OVERLAY_TOKEN},
};
use crate::art::{MenuArt, MenuContext};
use lifestream_app::game::GameMemory;
use lifestream_app::preferences::Preferences;
use lifestream_app::resource::ItemCatalog;
use lifestream_state::rules::party_selection;
use lifestream_ui::{
    animation::UiAnimationCompleted, color::UiColorMaterial, window::UiWindowDepth, LifestreamUi,
};

use crate::save_browser::SaveBrowser;
use bevy::prelude::*;
use lifestream_app::game::save::NativeSaveDirectory;

/// Starts a top-menu transition to the requested character submenu.
pub(super) fn start_to_submenu(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    transition: &mut PartyTransitionPhase,
    mounted: &mut PartyMainUi,
    memory: &lifestream_state::FF7Memory,
    selected_command: &lifestream_state::PartyMenuCommand,
    destination: PartyDestination,
) {
    *transition = PartyTransitionPhase::Outbound { destination };
    transition_command::prepare_outbound(commands, ui, mounted, memory, selected_command);
    start_overlay(
        commands,
        ui,
        &mounted.screen,
        &mounted.commands,
        false,
        true,
    );
}

/// Starts a submenu transition back to the top menu.
pub(super) fn start_to_main(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    transition: &mut PartyTransitionPhase,
    screen: &lifestream_ui::handles::UiScreenHandle,
    command: &lifestream_ui::handles::UiWindowHandle,
) {
    *transition = PartyTransitionPhase::Outbound {
        destination: PartyDestination::Main,
    };
    start_overlay(commands, ui, screen, command, false, false);
}

/// Starts a transition between collapsed-command party submenus.
pub(super) fn start_between_submenus(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    transition: &mut PartyTransitionPhase,
    screen: &lifestream_ui::handles::UiScreenHandle,
    command: &lifestream_ui::handles::UiWindowHandle,
    destination: PartyDestination,
) {
    *transition = PartyTransitionPhase::Outbound { destination };
    start_overlay(commands, ui, screen, command, false, false);
}

/// Advances internal root replacement and enables input after the inbound fade.
pub(super) fn party_advance_screen_transition(
    art: Res<MenuArt>,
    mut commands: Commands,
    mut completions: MessageReader<UiAnimationCompleted>,
    mut session: ResMut<PartyMenuSession>,
    mut ui_state: ResMut<ActivePartyScreen>,
    mut memory: ResMut<GameMemory>,
    catalog: Res<ItemCatalog>,
    preferences: Res<Preferences>,
    directory: Res<NativeSaveDirectory>,
    browser: Option<Res<SaveBrowser>>,
    mut ui: LifestreamUi,
    overlay_materials: Query<&MeshMaterial2d<UiColorMaterial>>,
    titles: Query<&TransitionTitle>,
) {
    let overlay_entity = completions
        .read()
        .find_map(|completion| (completion.token == OVERLAY_TOKEN).then_some(completion.entity));
    let Some(overlay_entity) = overlay_entity else {
        return;
    };
    if let Ok(material) = overlay_materials.get(overlay_entity) {
        let _ = ui.materials.remove(&material.0);
    }
    match session.transition.clone() {
        PartyTransitionPhase::Outbound { destination } => {
            if destination == PartyDestination::Phs {
                party_selection::prepare(&mut memory.memory, &catalog);
            }
            ui_state.unmount(&mut commands, &mut ui, browser.as_deref());
            *ui_state = mount::destination(
                &mut MenuContext {
                    art: &art,
                    commands: &mut commands,
                    ui: &mut ui,
                },
                &mut session,
                &memory.memory,
                &catalog,
                destination,
                &preferences,
                &directory,
            );
            session.transition = PartyTransitionPhase::Inbound;
        }
        PartyTransitionPhase::Inbound => {
            if let ActivePartyScreen::Main(mounted) = &mut *ui_state {
                transition_command::settle(&mut commands, &mut ui, mounted, &memory.memory);
            }
            // The title window returns below later popups once the screen is idle.
            if let Ok(title) = titles.get(overlay_entity) {
                commands
                    .entity(title.window)
                    .insert(UiWindowDepth { z: title.z });
            }
            commands.entity(overlay_entity).despawn();
            session.transition = PartyTransitionPhase::Idle;
            if session.close_after_return {
                if let ActivePartyScreen::Main(mounted) = &*ui_state {
                    session.close_after_return = false;
                    session.main.phase = MainPhase::Closing { remaining: 4 };
                    panel_animation::start(&mut commands, &ui, mounted, true);
                }
            }
        }
        PartyTransitionPhase::Idle => {}
    }
}
