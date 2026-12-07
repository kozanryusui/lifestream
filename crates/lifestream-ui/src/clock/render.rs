//! Clock render implementation lives here.

use super::*;

/// Returns the target entities for a clock overlay in the window of `window`.
///
/// The dialog host spawns the window in the fixed tick that requested the
/// clock, so the window exists when the clock message arrives.
pub(super) fn clock_target(
    windows: &Query<(Entity, &DialogWindow, &DialogContent, Option<&Children>)>,
    content_roots: &Query<(), With<UiWindowContentRoot>>,
    window: &WindowId,
) -> Option<ClockTarget> {
    let Some((root, _, content, children)) = windows
        .iter()
        .find(|(_, dialog_window, _, _)| dialog_window.window == *window)
    else {
        warn!("Clock display skipped because window {window:?} does not exist");
        return None;
    };
    let Some(content_root) = find_content_root(children, content_roots) else {
        warn!("Clock display skipped because window {window:?} has no content root");
        return None;
    };
    Some(ClockTarget {
        root,
        content_root,
        width: content.width,
        height: content.height,
    })
}

/// Returns the content-root child entity from a window child list.
pub(super) fn find_content_root(
    children: Option<&Children>,
    content_roots: &Query<(), With<UiWindowContentRoot>>,
) -> Option<Entity> {
    let children = children?;
    children
        .iter()
        .find(|&child| content_roots.get(child).is_ok())
}

/// Despawns all clock glyphs owned by a dialog slot.
pub(super) fn clear_clock_glyphs(
    commands: &mut Commands,
    glyphs: &Query<(Entity, &ClockGlyph)>,
    window: &WindowId,
) {
    for (entity, glyph) in glyphs.iter() {
        if glyph.window == *window {
            commands.entity(entity).despawn();
        }
    }
}

/// Spawns `MM:SS` glyph entities under a window content root.
pub(super) fn spawn_clock_glyphs(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    gui: &GuiResources,
    timer: &CountdownTimer,
    target: &ClockTarget,
    window: &WindowId,
    x: u8,
    y: u8,
) {
    let slots = [
        ClockGlyphSlot::MinuteTens,
        ClockGlyphSlot::MinuteOnes,
        ClockGlyphSlot::Colon,
        ClockGlyphSlot::SecondTens,
        ClockGlyphSlot::SecondOnes,
    ];
    let mut cursor_x = -(f32::from(target.width) / 2.0) + f32::from(x);
    let top_y = f32::from(target.height) / 2.0 - f32::from(y);
    // Clock glyphs draw on the camera of the dialog window that holds them.
    let layer = UiWindowId::FieldDialog(*window).render_layers();

    commands
        .entity(target.content_root)
        .with_children(|parent| {
            for slot in slots {
                let glyph = gui.clock.glyph_for_timer_slot(timer, &slot);
                let slot_width = gui.clock.slot_width(&slot);
                let center_x = cursor_x + slot_width / 2.0;
                let center_y = top_y - glyph.height / 2.0;
                cursor_x += slot_width;

                parent.spawn((
                    ClockGlyph {
                        window: *window,
                        slot,
                    },
                    Mesh2d(meshes.add(glyph.build_quad_mesh())),
                    MeshMaterial2d::<UiGlyphMaterial>(gui.clock.material.clone()),
                    Transform::from_xyz(center_x, center_y, 0.0),
                    Visibility::Inherited,
                    layer.clone(),
                ));
            }
        });
}
