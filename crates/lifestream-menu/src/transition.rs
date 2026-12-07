//! Fixed-frame menu transitions coordinate fade completion and gameplay ownership.
//!
//! Party entry keeps its pause handoff frames. Scripted screens share overlay
//! phases and notify the field script at field resume, before the return
//! fade-in, so the script's next instructions run in the first field frame.
//! The return also clears the script fade layer: the original replaces any
//! script fade with its return fade-in, so a script that faded to black before
//! opening the menu (field `niv_w`, entity 11) sees the field again.

use super::{
    fade::{write_black_fade, write_instant_black, write_party_selection_fade},
    mount, party, shop,
    state::{ActiveMenuTransition, PartyPhase, ScriptedMenu, ScriptedPhase},
    GameMenuState,
};
use crate::art::{MenuArt, MenuContext};
use lifestream_app::game::GameMemory;
use lifestream_app::resource::ItemCatalog;
use lifestream_state::rules::party_selection;
use lifestream_ui::{
    fade::{
        FadeColor, FadeCompletionMessage, FadeLayer, FadeMessage, FadeOwner, FadeRequest,
        FadeRequestMessage,
    },
    LifestreamUi,
};

use super::host::MenuCompleted;
use bevy::prelude::*;
use lifestream_app::game::save::NativeSaveDirectory;
use lifestream_app::scene::{Scene, SceneRequest};
use lifestream_types::{FadeProfile, TimedFadeKind};
use log::info;

/// Advances the lifecycle after fixed-frame fade finalization and before gameplay.
/// Scripted menu cleanup transfers party membership before releasing the field.
///
/// A fade phase ends only on a completion of a [`FadeOwner::Menu`] fade. A
/// menu fade that another owner or a field load replaces also ends the phase.
pub(super) fn menu_advance_transition(
    art: Res<MenuArt>,
    mut commands: Commands,
    mut completions: MessageReader<FadeCompletionMessage>,
    active_transition: Option<Res<ActiveMenuTransition>>,
    mut fade_writer: MessageWriter<FadeMessage>,
    mut scenes: MessageWriter<SceneRequest>,
    mut completed: MessageWriter<MenuCompleted>,
    (shop_data, shop_extensions): (Res<shop::ShopData>, Res<shop::ShopExtensions>),
    catalog: Res<ItemCatalog>,
    directory: Res<NativeSaveDirectory>,
    mut memory: ResMut<GameMemory>,
    mut ui: LifestreamUi,
    mut next_menu_state: ResMut<NextState<GameMenuState>>,
) {
    let mut field_complete = false;
    let mut menu_complete = false;
    for completion in completions.read() {
        if completion.owner != FadeOwner::Menu {
            continue;
        }
        match completion.layer {
            FadeLayer::FieldOverlay => field_complete = true,
            FadeLayer::MenuOverlay => menu_complete = true,
            FadeLayer::FieldVm => {}
        }
    }
    let Some(active) = active_transition else {
        return;
    };
    match &*active {
        ActiveMenuTransition::Party {
            host: party_host,
            phase,
            script_waits,
        } => {
            let next = match phase {
                PartyPhase::FieldFadeOut if field_complete => {
                    scenes.write(SceneRequest::Push(Scene::Menu));
                    PartyPhase::PauseHandoff
                }
                PartyPhase::PauseHandoff => PartyPhase::Mount,
                PartyPhase::Mount => {
                    let session = party::PartyMenuSession::new(&memory.memory);
                    let mounted = party::spawn_party_menu(
                        &mut MenuContext {
                            art: &art,
                            commands: &mut commands,
                            ui: &mut ui,
                        },
                        &memory.memory,
                        &catalog,
                        &session,
                    );
                    commands.insert_resource(session);
                    commands.insert_resource(party::ActivePartyScreen::Main(mounted));
                    next_menu_state.set(GameMenuState::Party);
                    PartyPhase::Interactive
                }
                PartyPhase::FieldFadeIn if field_complete => {
                    commands.remove_resource::<ActiveMenuTransition>();
                    info!("Completed game-menu transition");
                    return;
                }
                _ => return,
            };
            commands.insert_resource(ActiveMenuTransition::Party {
                host: *party_host,
                phase: next,
                script_waits: *script_waits,
            });
        }
        ActiveMenuTransition::Scripted { menu, phase } => {
            let next = match phase {
                ScriptedPhase::FieldFadeOut if field_complete => {
                    scenes.write(SceneRequest::Push(Scene::Menu));
                    write_instant_black(&mut fade_writer, FadeLayer::MenuOverlay);
                    ScriptedPhase::MenuOverlayBlack
                }
                ScriptedPhase::MenuOverlayBlack if menu_complete => {
                    if matches!(menu, ScriptedMenu::PartySelect { .. }) {
                        party_selection::prepare(&mut memory.memory, &catalog);
                    }
                    if mount::spawn(
                        &art,
                        menu,
                        &mut commands,
                        &mut ui,
                        (&shop_data, &shop_extensions),
                        &catalog,
                        &memory.memory,
                        &directory,
                    ) {
                        if matches!(menu, ScriptedMenu::PartySelect { .. }) {
                            write_party_selection_fade(&mut fade_writer, true);
                        } else {
                            write_black_fade(
                                &mut fade_writer,
                                FadeLayer::MenuOverlay,
                                TimedFadeKind::ColorOverlayFadeIn,
                                1.0,
                            );
                        }
                        ScriptedPhase::MenuFadeIn
                    } else {
                        ScriptedPhase::MenuCleanup
                    }
                }
                ScriptedPhase::MenuFadeIn if menu_complete => {
                    next_menu_state.set(match menu {
                        ScriptedMenu::NameEntry { .. } => GameMenuState::NameEntry,
                        ScriptedMenu::Shop { .. } => GameMenuState::Shop,
                        ScriptedMenu::PartySelect { .. } => GameMenuState::PartySelect,
                        ScriptedMenu::Save => GameMenuState::Save,
                    });
                    ScriptedPhase::Interactive
                }
                ScriptedPhase::MenuFadeOut if menu_complete => {
                    next_menu_state.set(GameMenuState::Transition);
                    ScriptedPhase::MenuCleanup
                }
                ScriptedPhase::MenuCleanup => {
                    memory.memory.reconcile_field_party_from_menu();
                    if matches!(menu, ScriptedMenu::PartySelect { .. }) {
                        party_selection::prepare(&mut memory.memory, &catalog);
                    }
                    completed.write(MenuCompleted);
                    scenes.write(SceneRequest::Pop);
                    for layer in [FadeLayer::MenuOverlay, FadeLayer::FieldVm] {
                        fade_writer.write(FadeMessage {
                            layer,
                            owner: FadeOwner::Menu,
                            request: FadeRequestMessage::Request {
                                request: FadeRequest {
                                    color: FadeColor { r: 0, g: 0, b: 0 },
                                    profile: FadeProfile::ClearInstant,
                                },
                            },
                        });
                    }
                    write_black_fade(
                        &mut fade_writer,
                        FadeLayer::FieldOverlay,
                        TimedFadeKind::ColorOverlayFadeIn,
                        1.0,
                    );
                    ScriptedPhase::FieldFadeIn
                }
                ScriptedPhase::FieldFadeIn if field_complete => {
                    commands.remove_resource::<ActiveMenuTransition>();
                    info!("Completed game-menu transition");
                    return;
                }
                _ => return,
            };
            commands.insert_resource(ActiveMenuTransition::Scripted {
                menu: menu.clone(),
                phase: next,
            });
        }
    }
}
