//! Item actions update selection and report data changes or host requests.
//!
//! Confirmation delegates effects to game transactions. Navigation preserves
//! presentation snapshots; successful inventory and character changes identify
//! the regions that must be refreshed.

use super::{
    confirm, navigation,
    state::{ItemFocus, ItemMenuState},
};
use crate::party::outcome::{ActionOutcome, MenuChange};
use lifestream_app::player_input::InputButton;
use lifestream_app::player_input::PlayerInput;
use lifestream_app::resource::ItemCatalog;
use lifestream_media::audio::SoundEffect;
use lifestream_state::FF7Memory;

/// Processes selection and transactions without changing host or drawing state.
pub(super) fn handle(
    input: &PlayerInput,
    state: &mut ItemMenuState,
    memory: &mut FF7Memory,
    catalog: &ItemCatalog,
) -> ActionOutcome {
    if input.was_pressed(InputButton::Cancel) {
        if matches!(state.focus, ItemFocus::Tabs) {
            return ActionOutcome::ReturnToMain;
        }
        if matches!(state.focus, ItemFocus::Targets { .. }) {
            state.focus = ItemFocus::Inventory;
        } else {
            state.focus = ItemFocus::Tabs;
            state.swap_source = None;
        }
        ActionOutcome::Refresh {
            change: MenuChange::Presentation,
            sound: SoundEffect::Back,
        }
    } else if input.was_pressed(InputButton::Ok) {
        if matches!(state.focus, ItemFocus::Keys) {
            ActionOutcome::Unchanged
        } else {
            confirm::confirm(state, memory, catalog)
        }
    } else if navigation::navigate(input, state, memory) {
        ActionOutcome::Refresh {
            change: MenuChange::Presentation,
            sound: SoundEffect::Cursor,
        }
    } else {
        ActionOutcome::Unchanged
    }
}
