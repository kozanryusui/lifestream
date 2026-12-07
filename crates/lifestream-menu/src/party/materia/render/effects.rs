//! Materia element, Enemy Skill, and equipment-effect rendering lives here.

use super::{handles::EnemySkillScroll, MateriaMenuUi};
use crate::art::{MenuDraw, UiGrayBevelStyle};
use crate::party::materia::layout;
use crate::party::ActivePartyScreen;
use crate::widgets::stat_label;
use lifestream_app::resource::{ItemCatalog, MateriaDefinition};
use lifestream_ui::{
    resources::{FontColor, NumberColor, UiArtSet},
    LifestreamUi, NumberFormat, UiPointHighRes, UiRectHighRes,
};

use bevy::prelude::*;
use lifestream_formats::{
    common::text::{Field as FieldText, Text},
    EnemySkillSet, StatChange,
};
use lifestream_vfs::Language;

/// Defines the Enemy Skill name clip in high-resolution screen pixels.
pub(super) const ENEMY_SKILL_CLIP: UiRectHighRes = UiRectHighRes {
    x: 40,
    y: 306,
    width: 300,
    height: 156,
};

/// Counts the scroll steps of a name row in high-resolution pixels; a step is a 60 Hz menu update.
const ENEMY_SKILL_ROW: u64 = 26;

/// Draws Enemy Skill stars and the frame of the scrolling name list.
///
/// The names start in a content root that [`scroll_enemy_skills`] fills and moves.
pub(super) fn draw_enemy_skills(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    mounted: &mut MateriaMenuUi,
    learned: &EnemySkillSet,
    definition: &MateriaDefinition,
) {
    for skill in 0_u8..24 {
        let icon = if learned.is_learned(skill) {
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
            UiPointHighRes::new(
                40.0 + f32::from(skill % 12) * 25.0,
                57.0 + f32::from(skill / 12) * 29.0,
            ),
            5.0,
        );
    }
    // The detail window top sits at screen row 189, so screen row 304 is local row 115.
    ui.gray_beveled_rect(
        commands,
        &mounted.detail_content,
        layout::ENEMY_SKILL_GRID_RECT,
        &UiGrayBevelStyle::EquipmentSlots,
        4.0,
    );
    mounted.enemy_skills = Some(EnemySkillScroll {
        names: ui.spawn_content(commands, &mounted.detail_content),
        learned: *learned,
        cycle: None,
    });
}

/// Scrolls the Enemy Skill name list by one high-resolution pixel per 60 Hz menu update.
///
/// Runs every [`Update`] while the Materia screen shows an Enemy Skill materia.
/// Seven rows of two columns show skills `(column + 2 * (row + cycle)) % 24`,
/// where `cycle` counts the scrolled rows; unlearned skills leave their cell
/// empty. Row `row` sits at local row `120 + 26 * row - phase` (screen row
/// `309 + 26 * row - phase`), clipped to [`ENEMY_SKILL_CLIP`]. The names are
/// rebuilt once per row and moved by the phase in between. The step counter
/// follows real time, so it keeps running across selections.
pub(crate) fn scroll_enemy_skills(
    time: Res<Time<Real>>,
    mut commands: Commands,
    mut screen: ResMut<ActivePartyScreen>,
    catalog: Res<ItemCatalog>,
    mut ui: LifestreamUi,
) {
    let ActivePartyScreen::Materia { ui: mounted, .. } = &mut *screen else {
        return;
    };
    let Some(scroll) = mounted.enemy_skills.as_mut() else {
        return;
    };
    let steps = time.elapsed_secs_f64() * 60.0;
    let cycle = (steps / ENEMY_SKILL_ROW as f64) as u64;
    let phase = (steps % ENEMY_SKILL_ROW as f64) as f32;
    if scroll.cycle != Some(cycle) {
        commands
            .entity(scroll.names.content_root)
            .despawn_children();
        for row in 0..7_u64 {
            for column in 0..2_u64 {
                let skill = ((column + 2 * (row + cycle)) % 24) as u8;
                if !scroll.learned.is_learned(skill) {
                    continue;
                }
                let Some(name) = catalog.magic_name(0x48 + usize::from(skill)) else {
                    continue;
                };
                ui.clipped_characters(
                    &mut commands,
                    &scroll.names,
                    name,
                    &mounted.enemy_skill_text,
                    UiPointHighRes::new(48.0 + column as f32 * 155.0, 120.0 + row as f32 * 26.0),
                    5.0,
                    1.0,
                );
            }
        }
        scroll.cycle = Some(cycle);
    }
    // High-resolution pixels are half logical pixels; logical Y points up.
    commands
        .entity(scroll.names.content_root)
        .insert(Transform::from_xyz(0.0, (phase as i32) as f32 / 2.0, 0.0));
}

/// Draws ordered nonzero materia equipment-stat changes.
pub(super) fn draw_stat_changes(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    mounted: &MateriaMenuUi,
    definition: &MateriaDefinition,
) {
    ui.label(
        commands,
        &mounted.detail_content,
        ui.text.game.materia.equip_effect,
        FontColor::Cyan,
        UiPointHighRes::new(187, 111),
        5.0,
        1.0,
    );
    let mut row = 0;
    for change in &definition.stat_changes {
        let (stat, amount, percentage) = match change {
            StatChange::Value { stat, amount } => (stat, *amount, false),
            StatChange::Percentage { stat, percentage } => (stat, *percentage, true),
        };
        if amount == 0 {
            continue;
        }
        let Some(label) = stat_label(&ui.text.game.materia.stats, stat) else {
            continue;
        };
        let y = 137.0 + row as f32 * 24.0;
        // The sign starts 100 pixels after the label. A 4 pixel gap keeps them apart.
        ui.narrowed_characters(
            commands,
            &mounted.detail_content,
            &Text::<FieldText>::from_str_lossy(label).text,
            FontColor::White,
            UiPointHighRes::new(200, y),
            96.0,
            5.0,
            1.0,
        );
        let sign = if amount.is_negative() {
            ui.gui.shop_icons.negative_stat_sign().clone()
        } else {
            ui.gui.shop_icons.positive_stat_sign().clone()
        };
        ui.atlas_sprite(
            commands,
            &mounted.detail_content,
            &sign,
            UiPointHighRes::new(300, y + 4.0),
            5.0,
        );
        ui.number(
            commands,
            &mounted.detail_content,
            u32::from(amount.unsigned_abs()),
            NumberFormat::zero_padded(2).with_maximum(99),
            if amount.is_negative() {
                NumberColor::Red
            } else {
                NumberColor::Yellow
            },
            UiPointHighRes::new(313, y + 4.0),
            5.0,
        );
        if percentage {
            let percent = ui.gui.shop_icons.stat_percent().clone();
            ui.atlas_sprite(
                commands,
                &mounted.detail_content,
                &percent,
                UiPointHighRes::new(337, y + 2.0),
                5.0,
            );
        }
        row += 1;
    }
}

/// Places the value part of an independent materia effect row.
///
/// Positions are content coordinates in high-resolution menu pixels.
pub(super) struct IndependentValue {
    /// Position of the plus glyph.
    pub sign: UiPointHighRes,
    /// Position of the zero-padded value.
    pub number: UiPointHighRes,
    /// Digit count of the value.
    pub digits: usize,
    /// Position of the percent glyph.
    pub percent: UiPointHighRes,
}

/// Describes the effect row an independent materia shows in its ability list.
pub(super) struct IndependentRow {
    /// Effect label drawn in white.
    pub label: &'static str,
    /// Position of the label.
    pub label_at: UiPointHighRes,
    /// Value glyphs, or [`None`] for a materia whose row is only a label.
    pub value: Option<IndependentValue>,
}

/// Returns the ability-list row of the independent materia `id`.
///
/// The row shows the effect of the current level, not one row per level.
/// Materia without a row show their name instead. The label and glyph
/// positions differ per materia; the value glyphs sit four pixels lower than
/// the label, and some glyphs two pixels lower than that.
pub(super) fn independent_row(ui: &LifestreamUi, id: u8) -> Option<IndependentRow> {
    let text = &ui.text.game.materia.independent;
    let value = |sign: (f32, f32), number: (f32, f32), digits: usize, percent: (f32, f32)| {
        Some(IndependentValue {
            sign: UiPointHighRes::new(sign.0, sign.1),
            number: UiPointHighRes::new(number.0, number.1),
            digits,
            percent: UiPointHighRes::new(percent.0, percent.1),
        })
    };
    let (label, label_x, value) = match id {
        0x00 => (
            text.max_mp_up,
            30.0,
            value((127.0, 141.0), (140.0, 141.0), 2, (163.0, 141.0)),
        ),
        0x01 => (
            text.max_hp_up,
            30.0,
            value((127.0, 141.0), (140.0, 141.0), 2, (163.0, 141.0)),
        ),
        0x02 => (
            text.dexterity,
            30.0,
            value((130.0, 141.0), (143.0, 141.0), 2, (166.0, 141.0)),
        ),
        0x03 => (
            text.magic,
            30.0,
            value((100.0, 141.0), (113.0, 139.0), 2, (137.0, 141.0)),
        ),
        0x04 => (
            text.luck,
            18.0,
            value((87.0, 139.0), (100.0, 141.0), 2, (123.0, 139.0)),
        ),
        0x05 => (text.exp_up, 30.0, None),
        0x06 => (text.gil_up, 30.0, None),
        0x07 => (text.encounter_down, 30.0, None),
        0x08 => (text.encounter_up, 30.0, None),
        0x09 => (text.meet_chocobos, 30.0, None),
        0x0A => (text.pre_emptive, 30.0, None),
        0x0B => (text.long_range, 30.0, None),
        0x0C => (text.attack_all, 30.0, None),
        0x0D => (text.counter_attack, 30.0, None),
        0x0E => (text.attack_all_hits, 30.0, None),
        0x0F => (text.continuous_attack, 30.0, None),
        0x10 => (
            text.cover,
            30.0,
            value((102.0, 141.0), (113.0, 141.0), 3, (148.0, 141.0)),
        ),
        _ => return None,
    };
    let value = value.map(|english| match ui.text.language {
        Language::En => english,
        _ => translated_value(ui, label, id, english.digits),
    });
    Some(IndependentRow {
        label,
        label_at: UiPointHighRes::new(label_x, 137.0),
        value,
    })
}

/// Returns the value glyph positions of a translated independent materia row.
///
/// The translated executables measure the label and place the glyphs behind it
/// instead of using fixed positions. The measured width in logical pixels gets
/// 4 added, and the glyphs follow at `0x0F` (sign), `0x16` (number) and `0x22`
/// (percent), or `0x27` for the three digits of Cover. German Cover is the
/// exception: its glyphs sit at these offsets on the line below the label.
fn translated_value(ui: &LifestreamUi, label: &str, id: u8, digits: usize) -> IndependentValue {
    let cover = id == 0x10;
    let (origin, y) = if cover && ui.text.language == Language::De {
        (0.0, 161.0)
    } else {
        (ui.label_advance(label, &UiArtSet::Low) + 4.0, 141.0)
    };
    let percent = if cover { 0x27 } else { 0x22 };
    // Logical pixels are half of the native menu pixels of the row.
    let point = |offset: i32| UiPointHighRes::new((origin + offset as f32) * 2.0, y);
    IndependentValue {
        sign: point(0x0F),
        number: point(0x16),
        digits,
        percent: point(percent),
    }
}
