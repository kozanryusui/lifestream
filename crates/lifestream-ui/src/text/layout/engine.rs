//! Streamed dialog layout helpers live here.

use super::*;

/// Returns the initial line count that fits before automatic page scroll.
pub(super) fn initial_page_line_limit(window_height: u16) -> u16 {
    (window_height.saturating_sub(PAGE_HEIGHT_MARGIN) / 16).saturating_sub(1)
}

/// Emits a glyph action with word-wrap handling.
///
/// The cursor advances by `pre_advance` before drawing, then by the glyph
/// draw width. Dialog text uses the [`UiArtSet::Low`] widths.
pub(super) fn emit_glyph(
    image: GlyphImage,
    japanese_scale: f32,
    gui: &GuiResources,
    cursor_x: &mut f32,
    cursor_y: &mut f32,
    wrap_limit: f32,
    color: &FontColor,
    effect: &GlyphEffect,
    rainbow_counter: &mut usize,
    visible_line_count: &mut u16,
    kerning: &TextKerning,
    actions: &mut Vec<StreamAction>,
) {
    let glyph = layout_glyph(
        image,
        japanese_scale,
        gui,
        cursor_x,
        cursor_y,
        Some(wrap_limit),
        color,
        effect,
        rainbow_counter,
        Some(visible_line_count),
        kerning,
        &UiArtSet::Low,
    );

    actions.push(StreamAction::EmitGlyph(glyph));
}

/// Lays out a glyph and advances the cursor.
///
/// `art` scales the `window.bin` widths into layout widths and selects the
/// sampled source width. The quad covers the layout draw width. `japanese_scale`
/// narrows a Japanese glyph further. A value under 1 also marks dialog text, whose
/// Japanese cells draw at [`DIALOG_JAPANESE_SCALE`] height in the middle of the line's cell.
pub(super) fn layout_glyph(
    image: GlyphImage,
    japanese_scale: f32,
    gui: &GuiResources,
    cursor_x: &mut f32,
    cursor_y: &mut f32,
    wrap_limit: Option<f32>,
    color: &FontColor,
    effect: &GlyphEffect,
    rainbow_counter: &mut usize,
    visible_line_count: Option<&mut u16>,
    kerning: &TextKerning,
    art: &UiArtSet,
) -> GlyphData {
    let (raw_pre_advance, raw_draw_width) = gui
        .image_metrics(&image)
        .map(|m| (m.pre_advance, m.draw_width))
        .unwrap_or((0.0, 12.0));
    // A Japanese glyph shows its whole width, narrowed to the layout width. Other
    // fonts crop their cells to the width of the draw context.
    let (advance_scale, source_scale) = match image {
        GlyphImage::Japanese(_) => (art.text_advance_scale() * japanese_scale, 1.0),
        _ => (art.text_advance_scale(), art.text_source_scale()),
    };
    let pre_advance = raw_pre_advance * advance_scale;
    let layout_width = raw_draw_width * advance_scale;
    let texture_width = raw_draw_width * source_scale;

    if let Some(wrap_limit) = wrap_limit {
        // Word-wrap uses the full advance that this kerning mode applies.
        if *cursor_x + pre_advance + layout_width > wrap_limit {
            *cursor_x = LEFT_MARGIN;
            *cursor_y += LINE_HEIGHT;
            if let Some(visible_line_count) = visible_line_count {
                *visible_line_count = visible_line_count.saturating_add(1);
            }
        }
    }

    let draw_x = match kerning {
        TextKerning::Normal | TextKerning::Monospace => *cursor_x,
        TextKerning::Dialog => {
            *cursor_x += pre_advance;
            *cursor_x
        }
    };

    let glyph_effect = match effect {
        GlyphEffect::Rainbow { .. } => {
            let idx = *rainbow_counter;
            *rainbow_counter += 1;
            GlyphEffect::Rainbow { char_index: idx }
        }
        other => other.clone(),
    };

    let height = match image {
        GlyphImage::Japanese(_) if japanese_scale < 1.0 => gui.cell_size() * DIALOG_JAPANESE_SCALE,
        _ => gui.cell_size(),
    };
    let glyph = GlyphData {
        image,
        x: draw_x,
        y: *cursor_y + (gui.cell_size() - height) / 2.0,
        width: layout_width,
        height,
        texture_width,
        color: *color,
        effect: glyph_effect,
    };
    match kerning {
        TextKerning::Normal => *cursor_x += pre_advance + layout_width,
        TextKerning::Dialog => *cursor_x += layout_width,
        TextKerning::Monospace => *cursor_x += MONOSPACE_ADVANCE,
    }

    glyph
}

/// Lays out a button image and advances the cursor.
///
/// Returns `None` and keeps the cursor when the active input device has no
/// image for `code`. `art` scales the image size as it scales glyph widths. The
/// image stands higher than a glyph cell, so it starts above the text line.
pub(super) fn layout_button(
    code: &ButtonCode,
    gui: &GuiResources,
    cursor_x: &mut f32,
    cursor_y: &mut f32,
    wrap_limit: Option<f32>,
    art: &UiArtSet,
) -> Option<GlyphData> {
    gui.buttons.image(code)?;
    let scale = art.text_advance_scale();
    let (size, advance) = (BUTTON_SIZE * scale, BUTTON_ADVANCE * scale);
    if wrap_limit.is_some_and(|limit| *cursor_x + advance > limit) {
        *cursor_x = LEFT_MARGIN;
        *cursor_y += LINE_HEIGHT;
    }
    let glyph = GlyphData {
        image: GlyphImage::Button(*code),
        x: *cursor_x,
        y: *cursor_y - (size - gui.cell_size()) / 2.0,
        width: size,
        height: size,
        texture_width: size,
        color: FontColor::White,
        effect: GlyphEffect::None,
    };
    *cursor_x += advance;
    Some(glyph)
}

/// Maps a text color control code to a [`FontColor`] and [`GlyphEffect`].
pub(super) fn map_text_color(tc: &TextColor) -> (FontColor, GlyphEffect) {
    match tc {
        // "Grey" is the dark grey palette (palette 0) for disabled/dim text.
        TextColor::Grey => (FontColor::Normal, GlyphEffect::None),
        TextColor::Blue => (FontColor::Blue, GlyphEffect::None),
        TextColor::Red => (FontColor::Red, GlyphEffect::None),
        TextColor::Purple => (FontColor::Purple, GlyphEffect::None),
        TextColor::Green => (FontColor::Green, GlyphEffect::None),
        TextColor::Cyan => (FontColor::Cyan, GlyphEffect::None),
        TextColor::Yellow => (FontColor::Yellow, GlyphEffect::None),
        TextColor::White => (FontColor::White, GlyphEffect::None),
        TextColor::Flash => (FontColor::White, GlyphEffect::Flash),
        TextColor::Rainbow => (FontColor::White, GlyphEffect::Rainbow { char_index: 0 }),
    }
}
