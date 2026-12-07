//! Clock systems implementation lives here.

use super::*;

/// Applies the queued clock requests and spawns or clears clock glyph content.
///
/// Runs in `Update` after the fixed tick in which the dialog host spawned the
/// addressed window. Showing a clock opens the window at full size. A window
/// of a slot that keeps a clock and has no clock glyphs gets them again.
pub fn ui_handle_clock_requests(
    mut commands: Commands,
    mut host: ResMut<DialogHost>,
    clock_timer: Res<ClockTimer>,
    gui: Res<GuiResources>,
    mut meshes: ResMut<Assets<Mesh>>,
    windows: Query<(Entity, &DialogWindow, &DialogContent, Option<&Children>)>,
    mut phases: Query<&mut WindowPhase, With<UiWindow>>,
    content_roots: Query<(), With<UiWindowContentRoot>>,
    glyphs: Query<(Entity, &ClockGlyph)>,
) {
    let mut handled = Vec::new();
    for request in host.take_clock_requests() {
        match &request {
            ClockRequest::Show { window, .. } | ClockRequest::Clear { window } => {
                handled.push(*window);
            }
        }
        match &request {
            ClockRequest::Show { window, x, y } => {
                let timer = &clock_timer.timer;
                let Some(target) = clock_target(&windows, &content_roots, window) else {
                    continue;
                };

                window::force_window_open(&mut commands, &mut phases, target.root);
                clear_clock_glyphs(&mut commands, &glyphs, window);
                spawn_clock_glyphs(
                    &mut commands,
                    &mut meshes,
                    &gui,
                    timer,
                    &target,
                    window,
                    *x,
                    *y,
                );
            }
            ClockRequest::Clear { window } => {
                clear_clock_glyphs(&mut commands, &glyphs, window);
            }
        }
    }

    // A slot keeps its clock across windows, so a window that a script opens
    // again after a window reset gets the clock back without a request.
    for (root, dialog_window, content, children) in &windows {
        let Some((x, y)) = host.slot(&dialog_window.window).clock else {
            continue;
        };
        if handled.contains(&dialog_window.window)
            || glyphs
                .iter()
                .any(|(_, glyph)| glyph.window == dialog_window.window)
        {
            continue;
        }
        let Some(content_root) = find_content_root(children, &content_roots) else {
            continue;
        };
        let target = ClockTarget {
            root,
            content_root,
            width: content.width,
            height: content.height,
        };
        spawn_clock_glyphs(
            &mut commands,
            &mut meshes,
            &gui,
            &clock_timer.timer,
            &target,
            &dialog_window.window,
            x,
            y,
        );
    }
}

/// Updates clock glyph UVs from the current countdown timer snapshot.
///
/// Runs during [`Update`]. The visible timer stays derived from
/// [`CountdownTimer`] instead of storing a duplicate display counter in
/// the UI. Digit changes replace the glyph mesh because the material samples
/// a shared atlas instead of a cropped per-digit texture. Glyphs spawn with
/// the timer value of their spawn, so only a changed [`ClockTimer`] updates
/// meshes.
pub fn ui_update_clock_windows(
    clock_timer: Res<ClockTimer>,
    gui: Res<GuiResources>,
    mut meshes: ResMut<Assets<Mesh>>,
    glyphs: Query<(&ClockGlyph, &Mesh2d)>,
) {
    if !clock_timer.is_changed() {
        return;
    }
    let timer = &clock_timer.timer;
    let clock = &gui.clock;

    for (glyph, mesh) in &glyphs {
        let glyph_resource = clock.glyph_for_timer_slot(timer, &glyph.slot);
        if let Some(mut mesh_asset) = meshes.get_mut(&mesh.0) {
            *mesh_asset = glyph_resource.build_quad_mesh();
        }
    }
}
