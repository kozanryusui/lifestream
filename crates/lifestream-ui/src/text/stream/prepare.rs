//! Dialog text prepare implementation lives here.

use super::*;

/// Lays out text when a window with [`PendingText`] reaches
/// [`WindowPhase::Open`].
///
/// Removes `PendingText` after layout and inserts a [`TextStream`]
/// component to begin the streaming reveal.
pub fn ui_spawn_pending_text(
    mut commands: Commands,
    gui: Res<GuiResources>,
    query: Query<(Entity, &PendingText, &WindowPhase, &DialogContent)>,
) {
    for (entity, pending, phase, dialog) in &query {
        if !matches!(phase, WindowPhase::Open) {
            continue;
        }

        let actions = layout_text(
            &pending.characters,
            &pending.font,
            dialog.width as f32,
            dialog.height,
            pending.clock.as_ref(),
            &gui,
        );

        commands
            .entity(entity)
            .remove::<PendingText>()
            .insert(TextStream {
                actions,
                cursor: 0,
                accumulator: 0.0,
                phase: TextStreamPhase::Streaming,
                text_scroll: 0.0,
            });
    }
}
