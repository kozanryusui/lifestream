//! Equip comparison-panel rendering lives here.
//!
//! The panel always shows current weapon and armor contributions. Candidate
//! focus adds the proposed column and selects its color through the common
//! comparison widget.

use super::super::{
    candidates, layout,
    state::{EquipMenuFocus, EquipMenuState},
};
use crate::art::{MenuContext, MenuDraw, UiComparisonLayout};
use lifestream_app::resource::{EquipmentStats, ItemCatalog};
use lifestream_ui::{
    resources::{FontColor, NumberColor},
    window::UiWindowSurface,
    NumberFormat,
};

use lifestream_state::FF7Memory;

/// Draws current values and candidate proposals for all seven rows.
pub(super) fn draw(
    ctx: &mut MenuContext,
    surface: &UiWindowSurface,
    state: &EquipMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
) {
    let current = candidates::current_comparison(memory, catalog, &state.party_slot);
    let proposed = match &state.focus {
        EquipMenuFocus::Category => None,
        EquipMenuFocus::Candidates(candidate_state) => candidate_state
            .entries
            .get(candidate_state.selected)
            .and_then(|id| catalog.equipment(id))
            .map(|candidate| candidates::proposed_comparison(&current, candidate)),
    };
    let current_values = display_values(&current);
    let proposed_values = proposed.as_ref().map(display_values);
    let game = ctx.ui.text.game;
    for (row, label) in game.equip.attributes.iter().enumerate() {
        ctx.ui.label(
            ctx.commands,
            surface,
            label,
            FontColor::Cyan,
            layout::comparison_label(row),
            5.0,
            1.0,
        );
        if let Some(values) = &proposed_values {
            ctx.ui.comparison_values(
                ctx.art,
                ctx.commands,
                surface,
                current_values[row],
                values[row],
                NumberFormat::digits(3).with_maximum(999),
                &UiComparisonLayout {
                    current: layout::comparison_current(row),
                    arrow: layout::comparison_arrow(row),
                    proposed: layout::comparison_proposed(row),
                },
                5.0,
            );
        } else {
            ctx.ui.number(
                ctx.commands,
                surface,
                current_values[row],
                NumberFormat::digits(3).with_maximum(999),
                NumberColor::Normal,
                layout::comparison_current(row),
                5.0,
            );
            let arrow = ctx.art.equipment.comparison_arrow().clone();
            ctx.ui.atlas_sprite(
                ctx.commands,
                surface,
                &arrow,
                layout::comparison_arrow(row),
                5.0,
            );
        }
    }
}

/// Returns comparison fields in display-row order.
fn display_values(values: &EquipmentStats) -> [u32; 7] {
    [
        u32::from(values.attack),
        u32::from(values.attack_percent),
        u32::from(values.defense),
        u32::from(values.defense_percent),
        u32::from(values.magic_attack),
        u32::from(values.magic_defense),
        u32::from(values.magic_defense_percent),
    ]
}
