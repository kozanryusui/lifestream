//! Dialog text scroll implementation lives here.

use super::*;

/// Clears visible text and resets scroll state for continued streaming.
pub(super) fn clear_visible_text(
    commands: &mut Commands,
    stream: &mut TextStream,
    scroll: &mut ScrollSpeed,
    maybe_children: Option<&Children>,
    glyph_query: &mut Query<
        (&DialogGlyphLayout, &Mesh2d, &mut Transform),
        (With<DialogGlyph>, Without<AskCursorHand>),
    >,
) {
    despawn_visible_glyphs(commands, maybe_children, glyph_query);
    stream.text_scroll = 0.0;
    scroll.0 = 1.0;
}

/// Begins explicit scroll-out from the currently visible glyphs.
pub(super) fn begin_scroll_out(
    stream: &mut TextStream,
    maybe_children: Option<&Children>,
    glyph_query: &mut Query<
        (&DialogGlyphLayout, &Mesh2d, &mut Transform),
        (With<DialogGlyph>, Without<AskCursorHand>),
    >,
) {
    let target = scroll_out_distance(maybe_children, glyph_query);
    stream.phase = TextStreamPhase::ScrollingOut {
        target,
        distance: 0.0,
    };
}

/// Advances explicit scroll-out and returns whether it reached the target.
pub(super) fn step_scroll_out(
    dialog: &DialogContent,
    maybe_children: Option<&Children>,
    text_scroll: f32,
    target: &f32,
    distance: &mut f32,
    dt: f32,
    confirm_held: bool,
    scroll: &mut ScrollSpeed,
    glyph_query: &mut Query<
        (&DialogGlyphLayout, &Mesh2d, &mut Transform),
        (With<DialogGlyph>, Without<AskCursorHand>),
    >,
    meshes: &mut Assets<Mesh>,
) -> bool {
    let tick_scale = dt * 30.0;
    let step = ((scroll.0 as u32 >> 2).max(1) as f32) * tick_scale;
    *distance = (*distance + step).min(*target);
    update_glyph_clipping(
        dialog,
        maybe_children,
        text_scroll + *distance,
        glyph_query,
        meshes,
    );

    if confirm_held {
        scroll.0 = (scroll.0 + tick_scale).min(128.0);
    } else {
        scroll.0 = (scroll.0 - tick_scale).max(1.0);
    }

    *distance >= *target
}

/// Returns the explicit scroll-out distance in logical pixels.
fn scroll_out_distance(
    maybe_children: Option<&Children>,
    glyph_query: &mut Query<
        (&DialogGlyphLayout, &Mesh2d, &mut Transform),
        (With<DialogGlyph>, Without<AskCursorHand>),
    >,
) -> f32 {
    let Some(children) = maybe_children else {
        return LINE_HEIGHT + 1.0;
    };

    let mut max_line = 0.0f32;
    for child in children.iter() {
        let Ok((layout, _, _)) = glyph_query.get_mut(child) else {
            continue;
        };
        let line = ((layout.logical_y - TEXT_TOP) / LINE_HEIGHT).floor();
        max_line = max_line.max(line);
    }

    max_line * LINE_HEIGHT + 17.0
}
