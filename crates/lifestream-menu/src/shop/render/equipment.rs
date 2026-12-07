//! Shop equipment detail and comparison rendering lives here.
//!
//! This module draws equipment sockets, party portraits, and attack or defense
//! comparisons for the selected Buy offer.

use super::*;
use crate::art::{MenuContext, MenuDraw, UiEquipmentMateriaGeometry};
use crate::shop::layout;
use lifestream_formats::kernel::kernel1::{GrowthRate, MateriaSlotType};

/// Draws equipment growth and socket icons for weapon and armor offers.
pub(super) fn equipment_detail(
    ctx: &mut MenuContext,
    surface: &UiWindowSurface,
    growth_rate: &GrowthRate,
    materia_slots: &[MateriaSlotType],
    materia_groups: &[Vec<usize>],
    data: &ActiveShop,
) {
    let text = &data.text.shop.growth;
    let growth = match growth_rate {
        GrowthRate::None => text.none,
        GrowthRate::Normal => text.normal,
        GrowthRate::Double => text.double,
        GrowthRate::Triple => text.triple,
        GrowthRate::Quadruple => ctx.ui.text.lifestream.equip.growth_quadruple,
    };
    ctx.ui.label(
        ctx.commands,
        surface,
        data.text.menu.commands.materia,
        FontColor::White,
        UiPointHighRes::new(27, 19),
        CONTENT_Z,
        1.0,
    );
    ctx.ui.label(
        ctx.commands,
        surface,
        text.heading,
        FontColor::White,
        UiPointHighRes::new(27, 51),
        CONTENT_Z,
        1.0,
    );
    ctx.ui.centered_label(
        ctx.commands,
        surface,
        growth,
        FontColor::White,
        UiPointHighRes::new(243, 51),
        CONTENT_Z,
        1.0,
    );
    let contents = std::array::from_fn(|_| None);
    ctx.ui.equipment_materia_slots(
        ctx.art,
        ctx.commands,
        surface,
        materia_slots,
        materia_groups,
        &UiEquipmentMateriaGeometry {
            backing: layout::EQUIPMENT_MATERIA_SLOT_BACKING_RECT,
            socket_origin: UiPointHighRes::new(153, 19),
            connector_origin: UiPointHighRes::new(140, 19),
            slot_step: UiDeltaHighRes::new(27, 0),
        },
        &contents,
        CONTENT_Z,
    );
}
