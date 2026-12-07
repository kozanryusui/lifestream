//! Projects result names, reward counters and EXP gauges into retained UI content.
//!
//! Committed records supply final growth and resource palettes. Actor EXP samples
//! supply intermediate levels and gauge widths. Rendering updates glyph roots
//! when their values change and never modifies persistent rewards. Numbers use
//! the unstretched battle-window digits with the menu system's 6-pixel advance; leading
//! zeroes keep their slots empty. EXP, AP and gil values end in a unit mark.

use super::{ExperienceGauge, PartyField, ResultDigits, ResultLabel, ResultNumber, UnitMark};
use crate::{
    art::{BattlePanelSprites, PanelPalette},
    combatant::party::PartyMember,
    outcome::{
        growth::GrowthResults,
        reward::{RewardItem, RewardProgress},
    },
    result::{experience::ExperienceCounter, selection::DropSelection, GilCounter},
};
use lifestream_app::game::GameMemory;
use lifestream_app::resource::{ItemCatalog, KernelText};
use lifestream_ui::{
    canvas::UiCanvas, gauge::UiGaugeFill, resources::FontColor, text::mutable::UiTextRun,
    LifestreamUi, UiPointLowRes,
};

use bevy::{camera::visibility::RenderLayers, prelude::*};
use lifestream_formats::common::text::{Character, Field as FieldText, Text};
use lifestream_state::catalog::ExtItemKind;
use std::collections::HashMap;

/// Supplies a party row's render-time values without retaining gameplay state.
struct PartyView {
    /// Actor sample in cumulative EXP points, rounded down for digits.
    experience: u32,
    /// EXP points from the displayed level to its next threshold.
    next: u32,
    /// Displayed character level in1..=99.
    level: u8,
    /// Interpolated gauge width in logical UI pixels, clamped to0..=61.
    progress: f32,
    /// Resource text palette selected from committed current and maximum HP.
    color: FontColor,
    /// Resource digit palette selected from committed current and maximum HP.
    palette: PanelPalette,
    /// Actor-owned encoded character name for this result row.
    name: Vec<Character>,
}

/// Advance of a result digit slot in logical UI pixels.
///
/// The result screen runs in the menu system, which sets compact number spacing.
const DIGIT_ADVANCE: f32 = 6.0;

/// Refreshes result content in [`Update`] before mutable glyph and gauge publication.
///
/// A four-row viewport follows the loot cursor, including proposals with six
/// distinct drops. Gauge width and digits use whole EXP points.
pub(crate) fn present(
    mut commands: Commands,
    mut ui: LifestreamUi,
    sprites: Res<BattlePanelSprites>,
    time: Res<Time<Fixed>>,
    game: Res<GameMemory>,
    catalog: Option<Res<ItemCatalog>>,
    kernel: Option<Res<KernelText>>,
    roots: Query<(&RewardProgress, &GrowthResults, &GilCounter, &DropSelection)>,
    actors: Query<(Entity, &PartyMember, Option<&ExperienceCounter>)>,
    mut labels: Query<(&ResultLabel, &mut UiTextRun)>,
    mut numbers: Query<(
        Entity,
        &ResultNumber,
        &mut ResultDigits,
        &RenderLayers,
        Option<&Children>,
    )>,
    mut gauges: Query<(&ExperienceGauge, &mut UiGaugeFill)>,
) {
    let Ok((rewards, growth, gil, selection)) = roots.single() else {
        return;
    };
    let RewardProgress::Prepared(proposal) = rewards else {
        return;
    };
    let (Some(catalog), Some(kernel)) = (catalog, kernel) else {
        return;
    };
    let fraction = f64::from(time.overstep_fraction());
    let mut views = HashMap::new();
    for (actor, member, counter) in &actors {
        let Some(record) = game.memory.character_snapshot(&member.initial.identity) else {
            continue;
        };
        let mut view = PartyView {
            experience: record.exp_current,
            next: record.exp_to_next,
            level: record.level,
            progress: f32::from(record.level_progress_bar.min(61)),
            color: if record.hp_current == 0 {
                FontColor::Red
            } else if record.hp_current < record.hp_max / 4 {
                FontColor::Yellow
            } else {
                FontColor::White
            },
            palette: if record.hp_current == 0 {
                PanelPalette::Dead
            } else if record.hp_current < record.hp_max / 4 {
                PanelPalette::Low
            } else {
                PanelPalette::Healthy
            },
            name: member.initial.name.clone(),
        };
        if let Some(counter) = counter {
            let intervals = growth
                .changes
                .iter()
                .find(|change| change.character == member.initial.identity)
                .map(|change| change.intervals.as_slice())
                .unwrap_or_default();
            let display = counter.display(intervals, &record, fraction);
            view.experience = display.points;
            view.level = display.level;
            view.next = display.next;
            view.progress = display.progress;
        }
        views.insert(actor, view);
    }
    let first = selection
        .cursor
        .saturating_sub(4)
        .min(proposal.drops.len().saturating_sub(4));
    let names: Vec<_> = proposal
        .drops
        .iter()
        .map(|drop| match &drop.item {
            RewardItem::Item(id) => catalog
                .item(id)
                .map(|definition| definition.name.as_slice())
                .or_else(|| {
                    catalog
                        .equipment_for_item(id)
                        .map(|definition| definition.name.as_slice())
                }),
            RewardItem::Materia(id) => catalog
                .materia(id)
                .map(|definition| definition.name.as_slice()),
            RewardItem::Extension(id) => catalog
                .extension_item(id)
                .map(|definition| definition.name.as_slice()),
        })
        .collect();
    // Check items show in cyan, a color the result screen uses for nothing else.
    let checks: Vec<bool> = proposal
        .drops
        .iter()
        .map(|drop| {
            matches!(&drop.item, RewardItem::Extension(id)
                if catalog.extension_item(id).is_some_and(|item| item.kind == ExtItemKind::Check))
        })
        .collect();
    let battle_text = kernel.sections.get(16);
    for (label, mut run) in &mut labels {
        let mut color = FontColor::White;
        let text = match label {
            ResultLabel::Kernel { entry } => battle_text
                .and_then(|entries| entries.get(*entry))
                .cloned()
                .unwrap_or_default(),
            ResultLabel::Heading { loot } => {
                let entry = if !loot {
                    0x10
                } else if proposal.drops.is_empty() {
                    0x16
                } else {
                    0x15
                };
                battle_text
                    .and_then(|entries| entries.get(entry))
                    .cloned()
                    .unwrap_or_default()
            }
            ResultLabel::Name { actor } => {
                let Some(view) = views.get(actor) else {
                    continue;
                };
                color = view.color;
                view.name.clone()
            }
            ResultLabel::DropName { row, selected } => {
                let index = first + row;
                let chosen = selection.selected.get(index) == Some(&true);
                if *selected && !chosen {
                    Vec::new()
                } else {
                    if checks.get(index) == Some(&true) {
                        color = FontColor::Cyan;
                    }
                    if !selected && chosen {
                        color = FontColor::Normal;
                    }
                    if selection.capacity == Some(index) {
                        color = FontColor::Red;
                    }
                    names
                        .get(index)
                        .and_then(|name| *name)
                        .map(|name| name.to_vec())
                        .unwrap_or_default()
                }
            }
            ResultLabel::Capacity => {
                Text::<FieldText>::from_str_lossy(ui.text.lifestream.battle.inventory_full).text
            }
        };
        if run.text.text != text {
            run.text.text = text;
        }
        if run.style.color != color {
            run.style.color = color;
        }
    }
    for (root, number, mut digits, layer, children) in &mut numbers {
        let mut palette = PanelPalette::Healthy;
        let (value, slots) = match number {
            ResultNumber::ExperienceTotal => (Some(proposal.experience), 9),
            ResultNumber::ApTotal => (Some(u64::from(proposal.ap)), 9),
            ResultNumber::GilRemaining => (Some(gil.remaining), 7),
            ResultNumber::GilOwned => (Some(u64::from(game.memory.gil())), 10),
            ResultNumber::Party { actor, field } => {
                let Some(view) = views.get(actor) else {
                    continue;
                };
                palette = view.palette;
                match field {
                    PartyField::Current => (Some(u64::from(view.experience)), 10),
                    PartyField::Next => (Some(u64::from(view.next)), 10),
                    PartyField::Level => (Some(u64::from(view.level)), 2),
                }
            }
            ResultNumber::Drop { row, selected } => {
                let index = first + row;
                let chosen = selection.selected.get(index) == Some(&true);
                if selection.capacity == Some(index) {
                    palette = PanelPalette::Dead;
                } else if !selected && chosen {
                    palette = PanelPalette::Chosen;
                }
                let value = if *selected && !chosen {
                    None
                } else {
                    proposal
                        .drops
                        .get(index)
                        .map(|drop| u64::from(drop.quantity.get()))
                };
                (value, 2)
            }
        };
        let shown = (value, palette);
        if digits.shown.as_ref() == Some(&shown) {
            continue;
        }
        let Some(glyphs) = sprites.digits.get(&shown.1).map(|art| &art.high) else {
            continue;
        };
        if let Some(children) = children {
            for child in children.iter() {
                commands.entity(child).despawn();
            }
        }
        if let Some(value) = shown.0 {
            // The field keeps its last `slots` digits and draws the units digit even for zero.
            let text = value.to_string();
            let text = text
                .get(text.len().saturating_sub(slots)..)
                .unwrap_or_default();
            let first_slot = slots - text.len();
            let canvas = UiCanvas::new_child(layer.clone(), 0.0, root);
            for (index, digit) in text.bytes().enumerate() {
                let Some(glyph) = glyphs.get(usize::from(digit.saturating_sub(b'0'))) else {
                    continue;
                };
                ui.atlas_sprite(
                    &mut commands,
                    &canvas,
                    glyph,
                    UiPointLowRes::new((first_slot + index) as f32 * DIGIT_ADVANCE, 0.0),
                    0.0,
                );
            }
            let unit = digits.unit.as_ref().and_then(|(mark, offset)| {
                let sprite = match mark {
                    UnitMark::Points => sprites.points.get(&shown.1),
                    UnitMark::Gil => Some(&sprites.gil),
                };
                sprite.map(|sprite| (sprite, offset))
            });
            if let Some((sprite, offset)) = unit {
                ui.atlas_sprite(
                    &mut commands,
                    &canvas,
                    sprite,
                    UiPointLowRes::new(offset.x, offset.y),
                    0.0,
                );
            }
        }
        digits.shown = Some(shown);
    }
    for (gauge, mut fill) in &mut gauges {
        if let Some(view) = views.get(&gauge.actor) {
            if fill.width != view.progress {
                fill.width = view.progress;
            }
        }
    }
}
