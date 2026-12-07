//! Equip description, materia, growth, and comparison panels live here.

use super::{
    super::{
        candidates,
        state::{EquipMenuFocus, EquipMenuState},
    },
    comparison, EquipMenuUi,
};
use crate::art::{MenuContext, MenuDraw, UiEquipmentMateriaGeometry};
use crate::party::equip::layout;
use lifestream_app::resource::{EquipmentDefinition, ItemCatalog};
use lifestream_ui::{
    resources::FontColor, window::UiWindowSurface, UiDeltaHighRes, UiPointHighRes,
};

use lifestream_formats::kernel::kernel1::GrowthRate;
use lifestream_state::FF7Memory;

/// Draws every selection-dependent panel left of the candidate list.
pub(super) fn draw(
    ctx: &mut MenuContext,
    mounted: &EquipMenuUi,
    state: &EquipMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
) {
    let selected = selected_definition(state, memory, catalog);
    if let Some(definition) = selected {
        ctx.ui.characters(
            ctx.commands,
            &mounted.description_content,
            &definition.description,
            FontColor::White,
            UiPointHighRes::new(24, 13),
            5.0,
            1.0,
        );
        draw_materia(ctx, &mounted.materia_content, &definition);
    }
    comparison::draw(ctx, &mounted.comparison_content, state, memory, catalog);
}

/// Resolves the equipped or highlighted definition for dependent panels.
fn selected_definition(
    state: &EquipMenuState,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
) -> Option<EquipmentDefinition> {
    match &state.focus {
        EquipMenuFocus::Category => {
            candidates::equipped(memory, catalog, &state.party_slot, &state.category)
        }
        EquipMenuFocus::Candidates(candidate_state) => candidate_state
            .entries
            .get(candidate_state.selected)
            .and_then(|id| catalog.equipment(id))
            .cloned(),
    }
}

/// Draws weapon or armor materia positions and growth.
fn draw_materia(
    ctx: &mut MenuContext,
    surface: &UiWindowSurface,
    definition: &EquipmentDefinition,
) {
    let Some(slots) = &definition.materia_slots else {
        return;
    };
    ctx.ui.label(
        ctx.commands,
        surface,
        ctx.ui.text.game.equip.slot,
        FontColor::Cyan,
        UiPointHighRes::new(27, 21),
        5.0,
        1.0,
    );
    ctx.ui.label(
        ctx.commands,
        surface,
        ctx.ui.text.game.equip.growth,
        FontColor::Cyan,
        UiPointHighRes::new(27, 64),
        5.0,
        1.0,
    );
    ctx.ui.centered_label(
        ctx.commands,
        surface,
        match &definition.growth {
            GrowthRate::None => ctx.ui.text.game.equip.growth_none,
            GrowthRate::Normal => ctx.ui.text.game.equip.growth_normal,
            GrowthRate::Double => ctx.ui.text.game.equip.growth_double,
            GrowthRate::Triple => ctx.ui.text.game.equip.growth_triple,
            GrowthRate::Quadruple => ctx.ui.text.lifestream.equip.growth_quadruple,
        },
        FontColor::White,
        UiPointHighRes::new(243, 64),
        5.0,
        1.0,
    );
    ctx.ui.equipment_materia_slots(
        ctx.art,
        ctx.commands,
        surface,
        slots,
        &definition.materia_groups,
        &UiEquipmentMateriaGeometry {
            backing: layout::MATERIA_SLOT_BACKING_RECT,
            socket_origin: UiPointHighRes::new(153, 21),
            connector_origin: UiPointHighRes::new(141, 21),
            slot_step: UiDeltaHighRes::new(28, 0),
        },
        &std::array::from_fn(|_| None),
        5.0,
    );
}
