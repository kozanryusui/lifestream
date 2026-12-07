//! Streamed dialog layout lives here.

use super::engine::*;
use super::*;

/// Lays out resolved dialog text into a sequential action list.
///
/// Walks the `characters` slice, computing X/Y positions for each
/// printable glyph. Tabs, newlines, and color changes are applied
/// inline. Control codes that affect streaming are emitted between
/// glyph actions so the streamer processes everything in order. `font` interprets
/// the glyph bytes of `characters`. `clock` is the window-local top-left corner
/// of the window's clock in logical UI pixels. A Japanese label on its rows starts at the
/// window's left edge, as an original screenshot of the door lock clock shows: the
/// train fields write `ドアロックまで` there, and it ends before the clock.
pub(in crate::text) fn layout_text(
    characters: &[Character],
    font: &TextFont,
    window_width: f32,
    window_height: u16,
    clock: Option<&(u8, u8)>,
    gui: &GuiResources,
) -> Vec<StreamAction> {
    let characters = gui.resolve_font_bytes(font, characters);

    let mut actions = Vec::new();
    let mut cursor_x = LEFT_MARGIN;
    let mut cursor_y = TOP_MARGIN;
    // Dialog text defaults to the white palette (`0xFE 0xD9`).
    let mut color = FontColor::White;
    let mut effect = GlyphEffect::None;
    let mut rainbow_char_counter: usize = 0;
    // Each window draw starts with proportional placement.
    let mut kerning = TextKerning::Dialog;
    let wrap_limit = window_width - WRAP_MARGIN;
    let japanese = *font == TextFont::Japanese;
    let japanese_scale = if japanese { DIALOG_JAPANESE_SCALE } else { 1.0 };
    let mut visible_line_count: u16 = 0;
    let mut page_scroll_count: u16 = 0;
    let page_line_limit = initial_page_line_limit(window_height);

    // The space glyph advance drives tab positioning. Dialogs use the unscaled width.
    let space_advance = gui.space_advance(font);

    for ch in &characters {
        match ch {
            Character::Text(_) | Character::Unicode(_) | Character::ExtendedChar(..)
                if gui.character_image(font, ch).is_some() =>
            {
                let Some(image) = gui.character_image(font, ch) else {
                    continue;
                };
                emit_glyph(
                    image,
                    japanese_scale,
                    gui,
                    &mut cursor_x,
                    &mut cursor_y,
                    wrap_limit,
                    &color,
                    &effect,
                    &mut rainbow_char_counter,
                    &mut visible_line_count,
                    &kerning,
                    &mut actions,
                );
            }
            Character::Button(code) => {
                let glyph = layout_button(
                    code,
                    gui,
                    &mut cursor_x,
                    &mut cursor_y,
                    Some(wrap_limit),
                    &UiArtSet::Low,
                );
                actions.extend(glyph.map(StreamAction::EmitGlyph));
            }
            Character::EndOfLine => {
                if visible_line_count == page_line_limit.saturating_add(page_scroll_count) {
                    actions.push(StreamAction::AutoPageScroll);
                    page_scroll_count = page_scroll_count.saturating_add(1);
                }
                cursor_x = LEFT_MARGIN;
                cursor_y += LINE_HEIGHT;
                visible_line_count = visible_line_count.saturating_add(1);
            }
            Character::Tab => {
                cursor_x += tab_space(&kerning, space_advance) * 4.0;
            }
            Character::TabWide => {
                cursor_x += tab_space(&kerning, space_advance) * 10.0;
            }
            Character::MonospaceToggle => {
                kerning = match kerning {
                    TextKerning::Monospace => TextKerning::Dialog,
                    _ => TextKerning::Monospace,
                };
            }
            Character::TextColor(tc) => {
                let (new_color, new_effect) = map_text_color(tc);
                color = new_color;
                effect = new_effect;
                rainbow_char_counter = 0;
            }
            Character::WaitForOk => {
                actions.push(StreamAction::WaitForInput);
            }
            Character::Wait(ticks) => {
                actions.push(StreamAction::WaitTimed(*ticks));
            }
            Character::ClearWindow => {
                actions.push(StreamAction::ClearWindow);
                // Reset cursor to top-left for the next page.
                cursor_x = LEFT_MARGIN;
                cursor_y = TOP_MARGIN;
                visible_line_count = 0;
                page_scroll_count = 0;
            }
            Character::ScrollWait => {
                actions.push(StreamAction::ScrollWait);
            }
            // Names and variables need their source context before glyph layout.
            Character::NameCharacter(_)
            | Character::NameCharacterBattle(_)
            | Character::PartyCharacterName(_)
            | Character::NameItem(_)
            | Character::NameTarget(_)
            | Character::NameTargetLetter(_)
            | Character::NameWeakElement(_)
            | Character::NameUsedSkill(_)
            | Character::NameText { .. }
            | Character::Number(_)
            | Character::VariableDecimal
            | Character::VariableHex
            | Character::VariableDecimalPadded
            | Character::InlineData { .. } => {
                warn!("Unresolved placeholder in dialog text: {:?}", ch);
            }
            _ => {
                // Unknown, Compression, WindowColor — skip silently.
            }
        }
    }

    if let (true, Some((_, clock_y))) = (japanese, clock) {
        let clock_top = f32::from(*clock_y);
        for action in &mut actions {
            if let StreamAction::EmitGlyph(glyph) = action {
                if glyph.y < clock_top + gui.clock.colon_even.height
                    && clock_top < glyph.y + glyph.height
                {
                    glyph.x -= LEFT_MARGIN;
                }
            }
        }
    }

    actions
}

/// Returns the window size that fits a dialog as width and height in logical UI pixels.
///
/// The size holds for every page of the text: the widest line sets the width, and the
/// page with the most lines sets the height. Returns [`None`] for a text without glyphs.
pub(crate) fn dialog_size(
    characters: &[Character],
    font: &TextFont,
    gui: &GuiResources,
) -> Option<(u16, u16)> {
    // The layout does not wrap or scroll in a window of this size.
    let actions = layout_text(characters, font, f32::from(u16::MAX), u16::MAX, None, gui);
    let glyphs = actions.iter().filter_map(|action| match action {
        StreamAction::EmitGlyph(glyph) => Some(glyph),
        _ => None,
    });
    let (mut right, mut bottom) = (0.0_f32, TOP_MARGIN);
    for glyph in glyphs {
        right = right.max(glyph.x + glyph.width);
        bottom = bottom.max(glyph.y);
    }
    if right <= 0.0 {
        return None;
    }
    // Glyph tops differ from the line top by less than half a line.
    let lines = ((bottom - TOP_MARGIN) / LINE_HEIGHT).round() as u16 + 1;
    Some((
        (right + DIALOG_WINDOW_RIGHT_SPACE).ceil() as u16,
        lines * LINE_HEIGHT as u16 + PAGE_HEIGHT_MARGIN,
    ))
}

/// Returns the advance of a space glyph that a tab expands to.
fn tab_space(kerning: &TextKerning, space_advance: f32) -> f32 {
    match kerning {
        TextKerning::Monospace => MONOSPACE_ADVANCE,
        _ => space_advance,
    }
}

/// Marker component for a dialog text glyph entity.
///
/// Attached to each glyph child entity for querying by the
/// effect systems (rainbow cycling, flash blink).
#[derive(Component, Debug)]
pub struct DialogGlyph;
