//! Shop materia detail rendering lives here.
//!
//! This module draws AP progress, abilities, elements, and equipment effects
//! for the selected materia inventory entry.

use super::*;
use crate::widgets::{element_label, independent_label, stat_label};
use lifestream_formats::{
    common::text::{Field as FieldText, Text},
    MateriaCategory, StatChange,
};

/// Draws current and mastered sale values plus AP level progress.
pub(super) fn materia_detail(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    surface: &UiWindowSurface,
    instance: &MateriaInstance,
    definition: &lifestream_app::resource::MateriaDefinition,
    catalog: &lifestream_app::resource::ItemCatalog,
    data: &ActiveShop,
) {
    materia_icon(
        commands,
        ui,
        surface,
        definition,
        UiPointHighRes::new(13, 23),
    );
    ui.characters(
        commands,
        surface,
        &definition.name,
        FontColor::White,
        UiPointHighRes::new(40, 25),
        CONTENT_Z,
        1.0,
    );
    if let Some(element) = element_label(&data.text.status.elements, &definition.element) {
        ui.label(
            commands,
            surface,
            element,
            FontColor::White,
            UiPointHighRes::new(40, 55),
            CONTENT_Z,
            1.0,
        );
    }

    if let MateriaInstance::EnemySkill { learned, .. } = instance {
        let category = &definition.category;
        for skill in 0_u8..24 {
            let icon = if learned.is_learned(skill) {
                ui.gui.shop_icons.filled_star(category).clone()
            } else {
                ui.gui.shop_icons.unfilled_star(category).clone()
            };
            ui.atlas_sprite(
                commands,
                surface,
                &icon,
                UiPointHighRes::new(
                    40 + i16::from(skill % 12) * 25,
                    57 + i16::from(skill / 12) * 29,
                ),
                CONTENT_Z,
            );
        }
        return;
    }
    if matches!(definition.id.raw(), 0x30 | 0x49 | 0x5A) {
        return;
    }
    let (level, current_ap, ap_to_next) = match instance {
        MateriaInstance::Mastered { .. } => (definition.ap_thresholds.len() + 1, None, 0),
        MateriaInstance::Unmastered { ap, .. } => (
            1 + definition
                .ap_thresholds
                .iter()
                .filter(|threshold| u64::from(*ap) >= **threshold)
                .count(),
            Some(*ap),
            definition
                .ap_thresholds
                .iter()
                .find(|threshold| u64::from(*ap) < **threshold)
                .map(|threshold| threshold.saturating_sub(u64::from(*ap)))
                .unwrap_or(0),
        ),
        MateriaInstance::EnemySkill { .. } => return,
    };
    let category = &definition.category;
    let maximum = definition.ap_thresholds.len() + 1;
    for star in 0..maximum {
        let icon = if star < level {
            ui.gui.shop_icons.filled_star(category).clone()
        } else {
            ui.gui.shop_icons.unfilled_star(category).clone()
        };
        ui.atlas_sprite(
            commands,
            surface,
            &icon,
            UiPointHighRes::new(207 + star * 25, 23),
            CONTENT_Z,
        );
    }
    ui.label(
        commands,
        surface,
        data.text.shop.materia.ap,
        FontColor::Cyan,
        UiPointHighRes::new(207, 55),
        CONTENT_Z,
        1.0,
    );
    match current_ap {
        Some(ap) => ui.number(
            commands,
            surface,
            ap,
            NumberFormat::digits(8),
            NumberColor::Normal,
            UiPointHighRes::new(238, 55),
            CONTENT_Z,
        ),
        None => {
            ui.label(
                commands,
                surface,
                data.text.shop.materia.mastered,
                FontColor::White,
                UiPointHighRes::new(250, 55),
                CONTENT_Z,
                1.0,
            );
        }
    }
    ui.label(
        commands,
        surface,
        data.text.shop.materia.to_next_level,
        FontColor::Cyan,
        UiPointHighRes::new(108, 81),
        CONTENT_Z,
        1.0,
    );
    ui.number(
        commands,
        surface,
        u32::try_from(ap_to_next).unwrap_or(u32::MAX),
        NumberFormat::digits(7),
        NumberColor::Normal,
        UiPointHighRes::new(250, 81),
        CONTENT_Z,
    );
    ui.label(
        commands,
        surface,
        data.text.shop.materia.ability_list,
        FontColor::Cyan,
        UiPointHighRes::new(8, 111),
        CONTENT_Z,
        1.0,
    );
    ui.label(
        commands,
        surface,
        data.text.shop.materia.equip_effect,
        FontColor::Cyan,
        UiPointHighRes::new(187, 111),
        CONTENT_Z,
        1.0,
    );
    if definition.category == MateriaCategory::Independent {
        if let Some(effect) =
            independent_label(&data.text.shop.materia.independent, definition.id.raw())
        {
            ui.label(
                commands,
                surface,
                effect,
                FontColor::White,
                UiPointHighRes::new(40, 137),
                CONTENT_Z,
                1.0,
            );
        }
    } else {
        for (row, ability) in definition
            .levels
            .iter()
            .flat_map(|level| level.effects.iter())
            .filter_map(|effect| match effect {
                lifestream_app::resource::MateriaLevelEffect::Ability(ability) => {
                    catalog.materia_ability_name(ability)
                }
                _ => None,
            })
            .take(5)
            .enumerate()
        {
            let color = if row < level {
                FontColor::White
            } else {
                FontColor::Normal
            };
            ui.characters(
                commands,
                surface,
                ability,
                color,
                UiPointHighRes::new(40, 137 + row * 26),
                CONTENT_Z,
                1.0,
            );
        }
    }
    let mut stat_row = 0;
    for change in &definition.stat_changes {
        let (stat, value, percentage) = match change {
            StatChange::Value { stat, amount } => (stat, *amount, false),
            StatChange::Percentage { stat, percentage } => (stat, *percentage, true),
        };
        if value == 0 {
            continue;
        }
        let Some(stat) = stat_label(&data.text.shop.materia.stats, stat) else {
            continue;
        };
        let y = 137 + stat_row * 24;
        // The sign starts 100 pixels after the label. A 4 pixel gap keeps them apart.
        ui.narrowed_characters(
            commands,
            surface,
            &Text::<FieldText>::from_str_lossy(stat).text,
            FontColor::White,
            UiPointHighRes::new(200, y),
            96.0,
            CONTENT_Z,
            1.0,
        );
        let sign = if value.is_negative() {
            ui.gui.shop_icons.negative_stat_sign().clone()
        } else {
            ui.gui.shop_icons.positive_stat_sign().clone()
        };
        ui.atlas_sprite(
            commands,
            surface,
            &sign,
            UiPointHighRes::new(300, y + 4),
            CONTENT_Z,
        );
        ui.number(
            commands,
            surface,
            u32::from(value.unsigned_abs()),
            NumberFormat::zero_padded(2).with_maximum(99),
            if value.is_negative() {
                NumberColor::Red
            } else {
                NumberColor::Yellow
            },
            UiPointHighRes::new(313, y + 4),
            CONTENT_Z,
        );
        if percentage {
            let percent = ui.gui.shop_icons.stat_percent().clone();
            ui.atlas_sprite(
                commands,
                surface,
                &percent,
                UiPointHighRes::new(337, y + 2),
                CONTENT_Z,
            );
        }
        stat_row += 1;
    }
}
