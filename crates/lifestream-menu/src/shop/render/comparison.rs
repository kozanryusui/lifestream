//! Shop equipment comparison rendering lives here.
//!
//! This module draws party portraits and attack or defense comparisons for the
//! selected Buy offer.

use super::*;
use crate::art::{MenuContext, MenuDraw, UiComparisonLayout};

/// Marks an active-party portrait backdrop for fixed-frame color animation.
#[derive(Component, Debug)]
pub(crate) struct ShopPortraitHighlight;

/// Draws available-character portraits and active-party highlights.
pub(super) fn character_portraits(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    surface: &UiWindowSurface,
    memory: &FF7Memory,
    portrait_brightness: f32,
) {
    let party = memory.party_members();
    for character in memory.available_characters() {
        let record_index = character.to_raw();
        let grid_x = i16::from(record_index % 3) * 189;
        let grid_y = i16::from(record_index / 3) * 54;
        let portrait_x = 23 + grid_x;
        let portrait_y = 10 + grid_y;
        if party.iter().any(|member| member == &character) {
            let highlight = ui.solid_rect_centered(
                commands,
                surface,
                UiSizeHighRes::new(SHOP_PORTRAIT_WIDTH + 2, SHOP_PORTRAIT_HEIGHT + 2),
                Color::srgba(
                    portrait_brightness,
                    portrait_brightness,
                    portrait_brightness,
                    160.0 / 255.0,
                ),
                UiPointHighRes::new(portrait_x + 20, portrait_y as f32 + 25.5),
                CONTENT_Z,
            );
            commands.entity(highlight).insert(ShopPortraitHighlight);
        }
        ui.portrait(
            commands,
            surface,
            &character,
            &UiPortraitSize::Compact,
            UiPointHighRes::new(portrait_x, portrait_y),
            CONTENT_Z + 0.1,
        );
    }
}

/// Draws an `A` or `D` equipment comparison row for a character-grid cell.
pub(super) fn draw_comparison_row(
    ctx: &mut MenuContext,
    surface: &UiWindowSurface,
    heading: u8,
    current: u16,
    offered: u16,
    grid_x: i16,
    heading_y: i16,
    value_y: i16,
) {
    encoded_label(
        ctx.commands,
        ctx.ui,
        surface,
        heading,
        FontColor::Cyan,
        UiPointHighRes::new(71 + grid_x, heading_y),
    );
    ctx.ui.comparison_values(
        ctx.art,
        ctx.commands,
        surface,
        u32::from(current),
        u32::from(offered),
        NumberFormat::digits(3).with_maximum(999),
        &UiComparisonLayout {
            current: UiPointHighRes::new(103 + grid_x, value_y),
            arrow: UiPointHighRes::new(138 + grid_x, value_y),
            proposed: UiPointHighRes::new(151 + grid_x, value_y),
        },
        CONTENT_Z,
    );
}
