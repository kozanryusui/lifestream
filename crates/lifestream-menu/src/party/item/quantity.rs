//! Inventory quantities use clipped fixed-width digit and separator sprites.

use crate::party::item::layout;
use bevy::prelude::*;
use lifestream_ui::{
    atlas::UiPaletteSprite, canvas::UiCanvas, resources::NumberColor, LifestreamUi, UiPointHighRes,
};

/// Draws clipped quantity glyphs using the item row's enabled palette.
pub(super) fn draw(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    canvas: &UiCanvas,
    quantity: u8,
    available: bool,
    y: f32,
    z: f32,
) {
    let material = if available {
        ui.gui.numbers.material(&NumberColor::Normal).clone()
    } else {
        ui.gui
            .atlas
            .material_for_battle_window_palette(0)
            .cloned()
            .unwrap_or_else(|| ui.gui.numbers.material(&NumberColor::Normal).clone())
    };
    let mark = UiPaletteSprite {
        sprite: ui.gui.numbers.multiplication_mark.clone(),
        material: material.clone(),
    };
    ui.clipped_atlas_sprite(
        commands,
        canvas,
        &mark,
        UiPointHighRes::new(548, 114.0 + y),
        layout::LIST_CLIP_RECT,
        z,
    );
    let text = quantity.to_string();
    for (index, byte) in text.bytes().enumerate() {
        let Some(sprite) = ui
            .gui
            .numbers
            .digits
            .high
            .get(usize::from(byte.saturating_sub(b'0')))
        else {
            continue;
        };
        let digit = UiPaletteSprite {
            sprite: sprite.clone(),
            material: material.clone(),
        };
        ui.clipped_atlas_sprite(
            commands,
            canvas,
            &digit,
            UiPointHighRes::new(
                550 + (3_usize.saturating_sub(text.len()) + index) * 12,
                112.0 + y,
            ),
            layout::LIST_CLIP_RECT,
            z,
        );
    }
}
