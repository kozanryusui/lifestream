//! Status attributes and equipment drawing live here.

use crate::art::{MenuContext, MenuDraw, UiEquipmentMateriaGeometry};
use lifestream_app::resource::ItemCatalog;
use lifestream_state::character_state::CharacterState;
use lifestream_ui::{
    canvas::UiCanvas,
    resources::{FontColor, NumberColor},
    NumberFormat, UiDeltaHighRes, UiPointHighRes, UiRectHighRes,
};

use bevy::prelude::*;
use lifestream_formats::common::text::{Field as FieldText, Text};
use std::array;

/// Draws resolved attributes, combat values, and equipped objects.
pub(super) fn draw(
    ctx: &mut MenuContext,
    canvas: &UiCanvas,
    character: &CharacterState,
    catalog: &ItemCatalog,
    z: f32,
) {
    let stats = &character.stats;
    let game = ctx.ui.text.game;
    let [strength, dexterity, vitality, magic, spirit, luck] = game.status.base_stats;
    let [attack, attack_percent, defense, defense_percent, magic_attack, magic_defense, magic_defense_percent] =
        game.status.derived_stats;
    for (origin, rows) in [
        (
            120,
            vec![
                (strength, stats.strength),
                (dexterity, stats.dexterity),
                (vitality, stats.vitality),
                (magic, stats.magic),
                (spirit, stats.spirit),
                (luck, stats.luck),
            ],
        ),
        (
            296,
            vec![
                (attack, stats.attack),
                (attack_percent, stats.attack_percent),
                (defense, stats.defense),
                (defense_percent, stats.defense_percent),
                (magic_attack, stats.magic_attack),
                (magic_defense, stats.magic_defense),
                (magic_defense_percent, stats.magic_defense_percent),
            ],
        ),
    ] {
        for (row, (label, value)) in rows.into_iter().enumerate() {
            let y = origin as f32 + row as f32 * 24.0;
            // The number starts 141 native pixels after the label. A 4 pixel gap keeps them apart.
            ctx.ui.narrowed_characters(
                ctx.commands,
                canvas,
                &Text::<FieldText>::from_str_lossy(label).text,
                FontColor::Cyan,
                UiPointHighRes::new(60, y),
                137.0,
                z,
                1.0,
            );
            ctx.ui.number(
                ctx.commands,
                canvas,
                u32::from(value),
                NumberFormat::digits(3),
                NumberColor::Normal,
                // Text cells are 24 native pixels high and digits 16, so (24 - 16) / 2 = 4
                // centers the digits on the label line.
                UiPointHighRes::new(201, y + 4.0),
                z,
            );
        }
    }
    for (row, (label, definition, contents)) in [
        (
            game.equip.weapon,
            Some(&character.weapon),
            Some(&character.materia_weapon),
        ),
        (
            game.equip.armor,
            Some(&character.armor),
            Some(&character.materia_armor),
        ),
        (game.equip.accessory, character.accessory.as_ref(), None),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 313.0 + row as f32 * 64.0;
        // The name starts 67 native pixels after the label. A 4 pixel gap keeps them apart.
        ctx.ui.narrowed_characters(
            ctx.commands,
            canvas,
            &Text::<FieldText>::from_str_lossy(label).text,
            FontColor::Cyan,
            UiPointHighRes::new(309, y),
            63.0,
            z,
            1.0,
        );
        let Some(definition) = definition else {
            continue;
        };
        ctx.ui.characters(
            ctx.commands,
            canvas,
            &definition.name,
            FontColor::White,
            UiPointHighRes::new(376, y),
            z,
            1.0,
        );
        if let (Some(slots), Some(contents)) = (&definition.materia_slots, contents) {
            let categories = array::from_fn(|index| {
                contents
                    .get(index)
                    .and_then(Option::as_ref)
                    .and_then(|instance| catalog.materia(instance.instance.id()))
                    .map(|definition| definition.category)
            });
            ctx.ui.equipment_materia_slots(
                ctx.art,
                ctx.commands,
                canvas,
                slots,
                &definition.materia_groups,
                &UiEquipmentMateriaGeometry {
                    backing: UiRectHighRes::new(357, 345 + row as i16 * 64, 226, 24),
                    socket_origin: UiPointHighRes::new(360, y + 32.0),
                    connector_origin: UiPointHighRes::new(348, y + 32.0),
                    slot_step: UiDeltaHighRes::new(28, 0),
                },
                &categories,
                z,
            );
        }
    }
}
