//! Menu requests acquire transition ownership before screen construction.

use super::{
    fade::{write_black_fade, write_black_fade_with_frames, write_instant_black},
    host::{MenuCompleted, MenuRequest, PartyMenuRequest},
    name_entry,
    state::{ActiveMenuTransition, PartyHost, PartyPhase, ScriptedMenu, ScriptedPhase},
};
use bevy::prelude::*;
use lifestream_app::game::GameMemory;
use lifestream_app::scene::{Scene, SceneRequest};
use lifestream_formats::CharacterId;
use lifestream_types::{MenuType, NameEntryTarget, TimedFadeKind};
use lifestream_ui::fade::{FadeLayer, FadeMessage};
use log::{error, info, warn};

/// Starts the party-menu fade when the request run condition consumes a marker.
///
/// A world request arrives with the world covered, so the menu scene suspends
/// the world at once and the screen mounts on the next fixed frame. A field
/// request during the fade-in after the party menu closed opens the menu at
/// once: the field overlay turns black without a fade-out, and the screen
/// mounts after the pause handoff.
pub(super) fn menu_handle_party_request(
    mut commands: Commands,
    mut requests: MessageReader<PartyMenuRequest>,
    active_transition: Option<Res<ActiveMenuTransition>>,
    mut fade_writer: MessageWriter<FadeMessage>,
    mut scenes: MessageWriter<SceneRequest>,
) {
    let request = requests.read().next();
    let reopen = matches!(
        active_transition.as_deref(),
        Some(ActiveMenuTransition::Party {
            host: PartyHost::Field,
            phase: PartyPhase::FieldFadeIn,
            ..
        })
    );
    if active_transition.is_some() && !reopen {
        return;
    }
    let Some(request) = request else { return };
    let phase = match request.host {
        PartyHost::Field if reopen => {
            write_instant_black(&mut fade_writer, FadeLayer::FieldOverlay);
            scenes.write(SceneRequest::Push(Scene::Menu));
            PartyPhase::PauseHandoff
        }
        PartyHost::Field => {
            write_black_fade_with_frames(
                &mut fade_writer,
                FadeLayer::FieldOverlay,
                TimedFadeKind::ColorOverlayFadeOut,
                0.0,
                0x12,
            );
            PartyPhase::FieldFadeOut
        }
        PartyHost::World => {
            scenes.write(SceneRequest::Push(Scene::Menu));
            PartyPhase::Mount
        }
    };
    commands.insert_resource(ActiveMenuTransition::Party {
        host: request.host,
        phase,
        script_waits: false,
    });
    info!("Started party-menu transition");
}

/// Accepts menu requests and starts a field-to-menu transition.
///
/// A request that arrives while another menu transition runs, such as the
/// field fade-in after a menu closes, waits and starts once that transition
/// ends. The requesting script keeps waiting for its completion, and the
/// field host keeps field input locked until the menu closes (`rcktbas1`
/// polls Menu presses right after its party selection closes).
pub(super) fn menu_handle_requests(
    mut commands: Commands,
    mut messages: MessageReader<MenuRequest>,
    mut deferred: Local<Vec<MenuType>>,
    mut fade_writer: MessageWriter<FadeMessage>,
    active_transition: Option<Res<ActiveMenuTransition>>,
    mut completed: MessageWriter<MenuCompleted>,
    mut field_memory: ResMut<GameMemory>,
) {
    let mut transition_active = active_transition.is_some();
    let pending: Vec<MenuType> = deferred
        .drain(..)
        .chain(messages.read().map(|message| message.menu_type.clone()))
        .collect();
    for menu_type in pending {
        if transition_active {
            info!("Deferring menu request until the active menu transition ends: {menu_type:?}");
            deferred.push(menu_type);
            continue;
        }

        let request = match &menu_type {
            MenuType::MainMenu => {
                // The script-opened main menu uses the party-screen lifecycle
                // of a Menu press and completes the script when it closes.
                commands.insert_resource(ActiveMenuTransition::Party {
                    host: PartyHost::Field,
                    phase: PartyPhase::FieldFadeOut,
                    script_waits: true,
                });
                write_black_fade_with_frames(
                    &mut fade_writer,
                    FadeLayer::FieldOverlay,
                    TimedFadeKind::ColorOverlayFadeOut,
                    0.0,
                    0x12,
                );
                transition_active = true;
                info!("Started scripted party-menu transition");
                continue;
            }
            MenuType::Save => ScriptedMenu::Save,
            MenuType::NameEntry {
                target: NameEntryTarget::Character(character),
            } if name_entry::is_playable_character(character) => {
                let seeded = field_memory
                    .memory
                    .apply_name_entry_default_record(*character);
                if !seeded && matches!(character, CharacterId::CaitSith | CharacterId::Vincent) {
                    error!("Name entry: no join record for {character:?}");
                }
                ScriptedMenu::NameEntry {
                    target: NameEntryTarget::Character(*character),
                }
            }
            MenuType::NameEntry {
                target: NameEntryTarget::Chocobo,
            } => ScriptedMenu::NameEntry {
                target: NameEntryTarget::Chocobo,
            },
            MenuType::Shop { shop_id } => ScriptedMenu::Shop { shop_id: *shop_id },
            MenuType::PartySelect { mode } => ScriptedMenu::PartySelect { mode: mode.clone() },
            _ => {
                warn!(
                    "Completing unsupported game menu request in menu_handle_requests: {:?}",
                    menu_type
                );
                completed.write(MenuCompleted);
                continue;
            }
        };

        // The menu scene pushes when the field fade-out ends, because the
        // field frame that runs the fade stops under the menu.
        commands.insert_resource(ActiveMenuTransition::Scripted {
            menu: request,
            phase: ScriptedPhase::FieldFadeOut,
        });
        write_black_fade(
            &mut fade_writer,
            FadeLayer::FieldOverlay,
            TimedFadeKind::ColorOverlayFadeOut,
            0.0,
        );
        transition_active = true;
        info!("Started game-menu transition");
    }
}
