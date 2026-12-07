//! Equip header composition lives here.

use super::super::{candidates, state::EquipMenuState};
use crate::art::MenuContext;
use crate::widgets::character_summary;
use lifestream_app::resource::ItemCatalog;
use lifestream_state::character_state::CharacterState;
use lifestream_ui::{
    resources::{FontColor, UiPortraitSize},
    window::UiWindowSurface,
    LifestreamUi, UiPointHighRes,
};

use bevy::prelude::*;
use lifestream_formats::common::text::{Field as FieldText, Text};
use lifestream_state::{EquipmentCategory, FF7Memory};

/// Draws category captions that remain stable for the screen lifetime.
pub(super) fn draw_static(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    surface: &UiWindowSurface,
) {
    let text = &ui.text.game.equip;
    for (index, caption) in [text.weapon, text.armor, text.accessory].iter().enumerate() {
        // The name starts 53 native pixels after the caption. A 4 pixel gap keeps them apart.
        ui.narrowed_characters(
            commands,
            surface,
            &Text::<FieldText>::from_str_lossy(caption).text,
            FontColor::Cyan,
            UiPointHighRes::new(250, 13.0 + index as f32 * 34.0),
            49.0,
            5.0,
            1.0,
        );
    }
}

/// Draws selected-character and equipped-object header content.
pub(super) fn draw(
    ctx: &mut MenuContext,
    surface: &UiWindowSurface,
    state: &EquipMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
) {
    let Ok(record) = CharacterState::party(memory, catalog, &state.party_slot) else {
        return;
    };
    ctx.ui.portrait(
        ctx.commands,
        surface,
        &record.character_id,
        &UiPortraitSize::Summary,
        UiPointHighRes::new(17, 9),
        5.0,
    );
    character_summary(ctx, surface, &record, UiPointHighRes::new(110, 17), 5.0);
    for (index, category) in [
        EquipmentCategory::Weapon,
        EquipmentCategory::Armor,
        EquipmentCategory::Accessory,
    ]
    .into_iter()
    .enumerate()
    {
        let y = 13.0 + index as f32 * 34.0;
        if let Some(definition) =
            candidates::equipped(memory, catalog, &state.party_slot, &category)
        {
            ctx.ui.characters(
                ctx.commands,
                surface,
                &definition.name,
                FontColor::White,
                UiPointHighRes::new(303, y),
                5.0,
                1.0,
            );
        }
    }
}
