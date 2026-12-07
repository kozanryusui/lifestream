//! Party screen construction resolves destination state and begins its inbound overlay.

use super::{
    config::{spawn as spawn_config_menu, ConfigMenuState},
    equip::{spawn_equip_menu, EquipMenuState},
    item::{spawn as spawn_item_menu, ItemMenuState},
    layout,
    limit::{spawn as spawn_limit_menu, LimitMenuState},
    magic::{spawn as spawn_magic_menu, MagicMenuState},
    materia::{spawn as spawn_materia_menu, MateriaMenuState},
    mounted::ActivePartyScreen,
    render::spawn_party_menu_returning,
    state::{PartyDestination, PartyMenuFocus, PartyMenuSession},
    status::{spawn as spawn_status_menu, StatusMenuState},
    transition_command,
    transition_overlay::{start_overlay, title_z, COMMAND_TOKEN, HALF_DURATION},
};
use crate::art::MenuContext;
use crate::party_select::{self, PartySelectState};
use lifestream_app::preferences::Preferences;
use lifestream_app::resource::ItemCatalog;
use lifestream_ui::handles::UiWindowHandle;

use lifestream_app::game::save::NativeSaveDirectory;

/// Spawns a destination beneath an opaque overlay and starts its inbound fade.
pub(super) fn destination(
    ctx: &mut MenuContext,
    session: &mut PartyMenuSession,
    memory: &lifestream_state::FF7Memory,
    catalog: &ItemCatalog,
    destination: PartyDestination,
    preferences: &Preferences,
    directory: &NativeSaveDirectory,
) -> ActivePartyScreen {
    let mounted = match destination {
        PartyDestination::Save => {
            ActivePartyScreen::Save(super::save::spawn(ctx.commands, ctx.ui, memory, directory))
        }
        PartyDestination::Config => {
            let state = ConfigMenuState::new(memory);
            let mounted = spawn_config_menu(ctx, &state, memory, catalog, preferences);
            ActivePartyScreen::Config { state, ui: mounted }
        }
        PartyDestination::Item => {
            let state = ItemMenuState::new(memory, catalog);
            let mounted = spawn_item_menu(ctx, &state, memory, catalog);
            ActivePartyScreen::Item { state, ui: mounted }
        }
        PartyDestination::Magic { party_slot } => {
            let state = MagicMenuState::new(party_slot, memory, catalog);
            let mounted = spawn_magic_menu(ctx, &state, memory, catalog);
            ActivePartyScreen::Magic { state, ui: mounted }
        }
        PartyDestination::Phs => {
            let state = PartySelectState::new(memory, None);
            let mounted = party_select::spawn(ctx, &state, memory, catalog);
            ActivePartyScreen::Phs { state, ui: mounted }
        }
        PartyDestination::Main => {
            session.main.focus = PartyMenuFocus::Commands;
            let mut mounted = spawn_party_menu_returning(ctx, memory, catalog, &session.main);
            transition_command::prepare_inbound(
                ctx.commands,
                ctx.ui,
                &mut mounted,
                memory,
                &session.main.selected_command,
            );
            // The command window stays above the transition overlay until the inbound half ends.
            ctx.ui.animate_window_rect(
                ctx.commands,
                &UiWindowHandle {
                    z: title_z(),
                    ..mounted.commands.clone()
                },
                super::equip::layout::command_rect(),
                layout::command_rect(),
                HALF_DURATION,
                COMMAND_TOKEN,
            );
            ActivePartyScreen::Main(mounted)
        }
        PartyDestination::Equip { party_slot } => {
            let equip_state = EquipMenuState::new(party_slot, memory);
            let mounted = spawn_equip_menu(ctx, &equip_state, memory, catalog);
            ActivePartyScreen::Equip {
                state: equip_state,
                ui: mounted,
            }
        }
        PartyDestination::Materia { party_slot } => {
            let materia_state = MateriaMenuState::new(party_slot);
            let mounted = spawn_materia_menu(ctx, &materia_state, memory, catalog);
            ActivePartyScreen::Materia {
                state: materia_state,
                ui: mounted,
            }
        }
        PartyDestination::Limit { party_slot } => {
            let state = LimitMenuState::new(party_slot);
            let mounted = spawn_limit_menu(ctx, &state, memory, catalog);
            ActivePartyScreen::Limit { state, ui: mounted }
        }
        PartyDestination::Status { party_slot } => {
            let state = StatusMenuState::new(party_slot);
            let mounted = spawn_status_menu(ctx, &state, memory, catalog);
            ActivePartyScreen::Status { state, ui: mounted }
        }
    };
    let (screen, command) = mounted.transition_surfaces();
    start_overlay(ctx.commands, ctx.ui, screen, command, true, false);
    mounted
}
