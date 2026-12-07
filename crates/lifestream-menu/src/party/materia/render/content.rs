//! Materia AP detail and Check command content rendering lives here.

use super::MateriaMenuUi;
use crate::widgets::element_label;
use lifestream_app::resource::{
    CharacterMateriaEffect, ItemCatalog, MateriaDefinition, MateriaLevelEffect,
};
use lifestream_ui::{
    resources::{FontColor, NumberColor},
    LifestreamUi, NumberFormat, UiPointHighRes,
};

use bevy::prelude::*;
use lifestream_formats::{MateriaCategory, StatChange};
use lifestream_state::MateriaInstance;

/// Draws the selected materia's identity, AP, stars, and ability rows or effect row.
pub(super) fn draw_materia(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    mounted: &mut MateriaMenuUi,
    instance: &MateriaInstance,
    definition: &MateriaDefinition,
    catalog: &ItemCatalog,
) {
    let orb = ui.gui.materia.orb(&definition.category).clone();
    ui.atlas_sprite(
        commands,
        &mounted.detail_content,
        &orb,
        UiPointHighRes::new(13, 23),
        5.0,
    );
    ui.characters(
        commands,
        &mounted.detail_content,
        &definition.name,
        FontColor::White,
        UiPointHighRes::new(40, 25),
        5.0,
        1.0,
    );
    if let Some(element) = element_label(&ui.text.game.status.elements, &definition.element) {
        ui.label(
            commands,
            &mounted.detail_content,
            element,
            FontColor::Yellow,
            UiPointHighRes::new(40, 55),
            5.0,
            1.0,
        );
    }
    if let MateriaInstance::EnemySkill { learned, .. } = instance {
        super::effects::draw_enemy_skills(commands, ui, mounted, learned, definition);
        return;
    }
    if matches!(definition.id.raw(), 0x30 | 0x49 | 0x5A) {
        return;
    }
    let level = definition.learned_level(instance);
    let maximum = definition.maximum_level();
    for star in 0..maximum {
        let icon = if star < level {
            ui.gui.shop_icons.filled_star(&definition.category).clone()
        } else {
            ui.gui
                .shop_icons
                .unfilled_star(&definition.category)
                .clone()
        };
        ui.atlas_sprite(
            commands,
            &mounted.detail_content,
            &icon,
            UiPointHighRes::new(207.0 + star as f32 * 25.0, 23),
            5.0,
        );
    }
    ui.label(
        commands,
        &mounted.detail_content,
        ui.text.game.materia.ap,
        FontColor::Cyan,
        UiPointHighRes::new(207, 55),
        5.0,
        1.0,
    );
    super::effects::draw_stat_changes(commands, ui, mounted, definition);
    let (ap, remaining) = match instance {
        MateriaInstance::Unmastered { ap, .. } => {
            let remaining = definition
                .ap_thresholds
                .iter()
                .find(|threshold| u64::from(*ap) < **threshold)
                .map_or(0, |threshold| threshold.saturating_sub(u64::from(*ap)));
            (Some(*ap), remaining)
        }
        MateriaInstance::Mastered { .. } => (None, 0),
        MateriaInstance::EnemySkill { .. } => (None, 0),
    };
    if let Some(ap) = ap {
        ui.number(
            commands,
            &mounted.detail_content,
            ap,
            NumberFormat::digits(8),
            NumberColor::Normal,
            UiPointHighRes::new(238, 55),
            5.0,
        );
    } else {
        ui.label(
            commands,
            &mounted.detail_content,
            ui.text.game.materia.master,
            FontColor::White,
            UiPointHighRes::new(250, 55),
            5.0,
            1.0,
        );
    }
    // A wider heading grows to the left, because the value keeps its column.
    let to_next_level = ui.text.game.materia.to_next_level;
    let width = ui.label_width(&mounted.detail_content, to_next_level) * 2.0;
    ui.label(
        commands,
        &mounted.detail_content,
        to_next_level,
        FontColor::Cyan,
        UiPointHighRes::new(108.0_f32.min(246.0 - width).max(8.0), 81.0),
        5.0,
        1.0,
    );
    ui.number(
        commands,
        &mounted.detail_content,
        u32::try_from(remaining).unwrap_or(u32::MAX),
        NumberFormat::digits(7),
        NumberColor::Normal,
        UiPointHighRes::new(250, 81),
        5.0,
    );
    ui.label(
        commands,
        &mounted.detail_content,
        ui.text.game.materia.ability_list,
        FontColor::Cyan,
        UiPointHighRes::new(8, 111),
        5.0,
        1.0,
    );
    if !matches!(
        definition.category,
        MateriaCategory::Magic | MateriaCategory::Summon | MateriaCategory::Command
    ) {
        draw_effect_row(commands, ui, mounted, definition, level);
        return;
    }
    // Levels without an ability draw no row, so the rows pack upward. Each name
    // takes the learned color of its own level: FullCure and Ultima grant
    // nothing at level 1 and stay gray until level 2.
    for (row, (level_index, effect)) in definition
        .levels
        .iter()
        .enumerate()
        .flat_map(|(index, entry)| entry.effects.iter().map(move |effect| (index, effect)))
        .filter_map(|(index, effect)| match effect {
            MateriaLevelEffect::Ability(ability) => Some((index, ability)),
            _ => None,
        })
        .take(5)
        .enumerate()
    {
        let Some(name) = catalog.materia_ability_name(effect) else {
            continue;
        };
        ui.characters(
            commands,
            &mounted.detail_content,
            name,
            if level_index < level {
                FontColor::White
            } else {
                FontColor::Normal
            },
            UiPointHighRes::new(40, 137.0 + row as f32 * 26.0),
            5.0,
            1.0,
        );
    }
}

/// Draws the ability-list row of an Independent or Support materia.
///
/// Independent materia show the effect of the current level, with the
/// level's value for the stat and Cover materia. Other materia show their
/// name.
fn draw_effect_row(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    mounted: &MateriaMenuUi,
    definition: &MateriaDefinition,
    level: usize,
) {
    let row = (definition.category == MateriaCategory::Independent)
        .then(|| super::effects::independent_row(ui, definition.id.raw()))
        .flatten();
    let Some(row) = row else {
        ui.characters(
            commands,
            &mounted.detail_content,
            &definition.name,
            FontColor::White,
            UiPointHighRes::new(30, 137),
            5.0,
            1.0,
        );
        return;
    };
    ui.label(
        commands,
        &mounted.detail_content,
        row.label,
        FontColor::White,
        row.label_at,
        5.0,
        1.0,
    );
    let Some(value) = row.value else {
        return;
    };
    // The level's value is a percentage; Cover stores its activation ratio.
    let amount = level
        .checked_sub(1)
        .and_then(|index| definition.levels.get(index))
        .and_then(|entry| {
            entry.effects.iter().find_map(|effect| match effect {
                MateriaLevelEffect::Stat(StatChange::Percentage { percentage, .. }) => {
                    u32::try_from(*percentage).ok()
                }
                MateriaLevelEffect::Character(CharacterMateriaEffect::Cover(ratio)) => {
                    Some((ratio * 100.0).round() as u32)
                }
                _ => None,
            })
        })
        .unwrap_or(0);
    let sign = ui.gui.shop_icons.positive_stat_sign().clone();
    ui.atlas_sprite(commands, &mounted.detail_content, &sign, value.sign, 5.0);
    ui.number(
        commands,
        &mounted.detail_content,
        amount,
        NumberFormat::zero_padded(value.digits),
        NumberColor::Yellow,
        value.number,
        5.0,
    );
    let percent = ui.gui.shop_icons.stat_percent().clone();
    ui.atlas_sprite(
        commands,
        &mounted.detail_content,
        &percent,
        value.percent,
        5.0,
    );
}
