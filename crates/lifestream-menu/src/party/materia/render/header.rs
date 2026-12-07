//! Materia character and equipment header rendering lives here.

use super::MateriaMenuUi;
use crate::art::{MenuContext, MenuDraw, UiEquipmentMateriaGeometry};
use crate::{
    party::{equip::candidates, materia::layout},
    widgets::character_summary,
};
use lifestream_app::resource::ItemCatalog;
use lifestream_state::character_state::CharacterState;
use lifestream_ui::{
    resources::{FontColor, UiPortraitSize},
    UiDeltaHighRes, UiPointHighRes, UiRectHighRes,
};

use lifestream_state::{EquipmentCategory, FF7Memory};

/// Width of the first equipment name before the title window in native menu pixels.
const NAME_ROW_WIDTH: f32 = 150.0;
/// Draws selected-character, equipment-name, socket, and command content.
pub(super) fn draw(
    ctx: &mut MenuContext,
    mounted: &MateriaMenuUi,
    state: &super::super::state::MateriaMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
) {
    let Ok(record) = CharacterState::party(memory, catalog, &state.party_slot) else {
        return;
    };
    ctx.ui.portrait(
        ctx.commands,
        &mounted.header_content,
        &record.character_id,
        &UiPortraitSize::Summary,
        UiPointHighRes::new(17, 19),
        5.0,
    );
    character_summary(
        ctx,
        &mounted.header_content,
        &record,
        UiPointHighRes::new(103, 30),
        5.0,
    );
    let game = ctx.ui.text.game;
    for (row, (caption, category)) in [
        (game.materia.weapon, EquipmentCategory::Weapon),
        (game.materia.armor, EquipmentCategory::Armor),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 32.0 + row as f32 * 52.0;
        ctx.ui.label(
            ctx.commands,
            &mounted.header_content,
            caption,
            FontColor::Cyan,
            UiPointHighRes::new(267, y),
            5.0,
            1.0,
        );
        let Some(definition) = candidates::equipped(memory, catalog, &state.party_slot, &category)
        else {
            continue;
        };
        ctx.ui.characters(
            ctx.commands,
            &mounted.header_content,
            &definition.name,
            FontColor::White,
            UiPointHighRes::new(320, y),
            5.0,
            // The first row ends at the Materia title window at x=476.
            if row == 0 {
                ctx.ui.fit_scale(&definition.name, NAME_ROW_WIDTH)
            } else {
                1.0
            },
        );
        let Some(slots) = &definition.materia_slots else {
            continue;
        };
        let contents = if row == 0 {
            &record.materia_weapon
        } else {
            &record.materia_armor
        };
        let categories = std::array::from_fn(|index| {
            contents
                .get(index)
                .and_then(Option::as_ref)
                .and_then(|instance| catalog.materia(instance.instance.id()))
                .map(|definition| definition.category)
        });
        ctx.ui.equipment_materia_slots(
            ctx.art,
            ctx.commands,
            &mounted.header_content,
            slots,
            &definition.materia_groups,
            &UiEquipmentMateriaGeometry {
                backing: UiRectHighRes::new(
                    354 + layout::SOCKET_X_OFFSET,
                    57 + row as i16 * 50,
                    226,
                    24,
                ),
                socket_origin: UiPointHighRes::new(
                    357.0 + f32::from(layout::SOCKET_X_OFFSET),
                    59.0 + row as f32 * 50.0,
                ),
                connector_origin: UiPointHighRes::new(
                    345.0 + f32::from(layout::SOCKET_X_OFFSET),
                    59.0 + row as f32 * 50.0,
                ),
                slot_step: UiDeltaHighRes::new(28, 0),
            },
            &categories,
            5.0,
        );
    }
    let labels = [game.materia.check, game.materia.arrange];
    // Wider ctx.commands share a column that grows to the left of the socket backing at x=356.
    let width = labels
        .iter()
        .map(|label| ctx.ui.label_width(&mounted.header_content, label) * 2.0)
        .fold(0.0_f32, f32::max);
    let x = (354.0 - width).min(280.0);
    for (row, label) in labels.iter().enumerate() {
        ctx.ui.label(
            ctx.commands,
            &mounted.header_content,
            label,
            FontColor::White,
            UiPointHighRes::new(x, 60.0 + row as f32 * 51.0),
            5.0,
            1.0,
        );
    }
}
