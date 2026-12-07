//! Shop cursor and encoded-glyph drawing primitives live here.
//!
//! This module draws cursors with optional blink behavior and menu-font glyphs
//! supplied as encoded bytes in logical UI coordinate spaces.

use super::*;

/// Draws a menu-font glyph by its encoded byte value.
pub(super) fn encoded_label(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    surface: &UiWindowSurface,
    byte: u8,
    color: FontColor,
    point: UiPointHighRes,
) {
    let bytes = [byte, 0xFF];
    let Ok(text) = Text::<FieldText>::parse(&bytes) else {
        warn!("Shop glyph skipped because byte {byte:#04x} did not parse");
        return;
    };
    ui.text(
        commands,
        surface,
        &text,
        &UiTextStyle {
            color,
            kerning: TextKerning::Normal,
        },
        point,
        CONTENT_Z,
        1.0,
    );
}

/// Draws a shop hand cursor at a window-local point.
pub(super) fn cursor(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    surface: &UiWindowSurface,
    point: UiPointHighRes,
    blink: bool,
) {
    let cursor = ui.hand_cursor(commands, surface, Visibility::Inherited, point, CURSOR_Z);
    if blink {
        commands
            .entity(cursor.hand)
            .insert(UiVisibilityBlink::new(2, false));
    }
}
