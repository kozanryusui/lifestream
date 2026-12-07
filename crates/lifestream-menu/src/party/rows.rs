//! Active-party row portrait rendering lives here.

use super::character;
use crate::art::MenuContext;
use lifestream_app::resource::ItemCatalog;
use lifestream_state::character_state::CharacterState;
use lifestream_ui::{resources::UiPortraitSize, window::UiWindowSurface, UiPointHighRes};

use lifestream_formats::CharacterRow;
use lifestream_state::FF7Memory;

/// Content depth within the party-detail window.
const CONTENT_Z: f32 = 1.0;

/// Draws active-party portraits and record details.
pub(super) fn draw(
    ctx: &mut MenuContext,
    surface: &UiWindowSurface,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
) {
    for index in 0..3 {
        let slot = super::state::party_slot_at(index);
        let Ok(record) = CharacterState::party(memory, catalog, &slot) else {
            continue;
        };
        let row_y = 120.0 * index as f32;
        let portrait_x = match &record.row {
            CharacterRow::Front => 35,
            CharacterRow::Back => 83,
        };
        ctx.ui.portrait(
            ctx.commands,
            surface,
            &record.character_id,
            &UiPortraitSize::Summary,
            UiPointHighRes::new(portrait_x, 23.0 + row_y),
            CONTENT_Z,
        );
        character::draw(ctx, surface, memory, catalog, &slot, row_y);
    }
}
