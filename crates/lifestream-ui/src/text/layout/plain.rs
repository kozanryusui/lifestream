//! Plain text layout lives here.

use super::engine::{layout_button, map_text_color};
use super::*;

/// Lays out printable text glyphs relative to a zero top-left origin.
///
/// Walks the character slice and emits glyphs for printable entries.
/// [`Character::TextColor`] codes change the color and effect of the following
/// glyphs; other control codes and placeholders are skipped. [`TextKerning::Normal`] applies
/// pre-advance after placing each glyph, while [`TextKerning::Dialog`] applies it
/// before placement. `art` selects the glyph widths of the draw context.
pub fn layout_plain_text(
    characters: &[Character],
    gui: &GuiResources,
    color: &FontColor,
    kerning: TextKerning,
    art: &UiArtSet,
) -> Vec<GlyphData> {
    let characters = gui.resolve_font_bytes(&gui.font, characters);

    let mut glyphs = Vec::new();
    let mut cursor_x = 0.0;
    let mut cursor_y = 0.0;
    let mut rainbow_char_counter: usize = 0;
    let mut current = (*color, GlyphEffect::None);

    for character in &characters {
        let image = match character {
            Character::TextColor(code) => {
                current = map_text_color(code);
                continue;
            }
            Character::Button(code) => {
                glyphs.extend(layout_button(
                    code,
                    gui,
                    &mut cursor_x,
                    &mut cursor_y,
                    None,
                    art,
                ));
                continue;
            }
            other => match gui.character_image(&gui.font, other) {
                Some(image) => image,
                None => continue,
            },
        };
        let glyph = layout_glyph(
            image,
            1.0,
            gui,
            &mut cursor_x,
            &mut cursor_y,
            None,
            &current.0,
            &current.1,
            &mut rainbow_char_counter,
            None,
            &kerning,
            art,
        );
        glyphs.push(glyph);
    }

    glyphs
}
