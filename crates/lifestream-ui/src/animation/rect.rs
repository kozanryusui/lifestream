//! Elapsed-time window rectangle interpolation lives here.
//!
//! Menu owners provide logical rectangle endpoints and completion tokens. The
//! UI system updates root position, background geometry, border geometry, and
//! authoritative [`UiWindow`] dimensions at uncapped render cadence.

use crate::{
    geometry::LogicalUiRect,
    gradient::{build_gradient_quad, UiGradientCorners},
    resources::{build_textured_quad, GuiResources},
    window::{window_root_translation, UiWindow, UiWindowBackground, UiWindowBorderPiece},
};

use super::rect_geometry::{border_geometry, border_z, interpolate_rect};
use super::{UiAnimationCompleted, UiAnimationToken};

use bevy::prelude::*;
use std::time::Duration;

/// Interpolates a chrome-bearing window between logical viewport rectangles.
#[derive(Component, Debug, Clone)]
pub struct UiWindowRectAnimation {
    /// Rectangle at elapsed time zero in logical UI pixels.
    from: LogicalUiRect,
    /// Rectangle at completion in logical UI pixels.
    to: LogicalUiRect,
    /// Real elapsed time accumulated during [`Update`].
    elapsed: Duration,
    /// Real duration of the linear interpolation.
    duration: Duration,
    /// Caller-owned identity returned through [`UiAnimationCompleted`].
    token: UiAnimationToken,
    /// Window root depth in Bevy UI coordinates.
    z: f32,
}

impl UiWindowRectAnimation {
    /// Creates a linear logical-rectangle animation.
    pub fn linear(
        from: LogicalUiRect,
        to: LogicalUiRect,
        duration: Duration,
        token: UiAnimationToken,
        z: f32,
    ) -> Self {
        Self {
            from,
            to,
            elapsed: Duration::ZERO,
            duration,
            token,
            z,
        }
    }
}

/// Queries a window's background quad for chrome rebuilds.
pub(super) type ChromeBackgrounds<'w, 's> =
    Query<'w, 's, &'static Mesh2d, (With<UiWindowBackground>, Without<UiWindowBorderPiece>)>;

/// Queries a window's border pieces for chrome rebuilds.
pub(super) type ChromeBorders<'w, 's> = Query<
    'w,
    's,
    (
        &'static UiWindowBorderPiece,
        &'static Mesh2d,
        &'static mut Transform,
    ),
    (
        With<UiWindowBorderPiece>,
        Without<UiWindowBackground>,
        Without<UiWindow>,
    ),
>;

/// Rebuilds a window's background and border geometry for a size centered on the root.
///
/// `width` and `height` are in logical UI pixels. The [`UiWindow`] dimensions stay unchanged.
pub(super) fn rebuild_chrome(
    gui: &GuiResources,
    meshes: &mut Assets<Mesh>,
    window: &UiWindow,
    children: &Children,
    width: f32,
    height: f32,
    backgrounds: &ChromeBackgrounds,
    borders: &mut ChromeBorders,
) {
    for child in children.iter() {
        if let Ok(mesh) = backgrounds.get(child) {
            let background = build_gradient_quad(
                (width - 4.0).max(0.0),
                (height - 4.0).max(0.0),
                &UiGradientCorners::from_window_colors(&window.colors),
            );
            let _ = meshes.insert(mesh.0.id(), background);
        }
        if let Ok((border, mesh, mut border_transform)) = borders.get_mut(child) {
            let (piece_width, piece_height, x, y) =
                border_geometry(gui, &border.piece, width, height);
            let _ = meshes.insert(
                mesh.0.id(),
                build_textured_quad(piece_width.max(0.0), piece_height.max(0.0)),
            );
            border_transform.translation = Vec3::new(x, y, border_z(&border.piece));
        }
    }
}

/// Advances window rectangle animations during uncapped [`Update`].
pub fn ui_advance_window_rect_animations(
    mut commands: Commands,
    time: Res<Time<Real>>,
    gui: Res<GuiResources>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut windows: Query<(
        Entity,
        &mut Transform,
        &mut UiWindow,
        &Children,
        &mut UiWindowRectAnimation,
    )>,
    backgrounds: ChromeBackgrounds,
    mut borders: ChromeBorders,
    mut completions: MessageWriter<UiAnimationCompleted>,
) {
    for (entity, mut transform, mut window, children, mut animation) in &mut windows {
        animation.elapsed = animation.elapsed.saturating_add(time.delta());
        let duration = animation.duration.as_secs_f32();
        let progress = if duration <= 0.0 {
            1.0
        } else {
            (animation.elapsed.as_secs_f32() / duration).clamp(0.0, 1.0)
        };
        let rect = interpolate_rect(&animation.from, &animation.to, progress);
        transform.translation = window_root_translation(&rect, animation.z);
        window.width = rect.width;
        window.height = rect.height;
        rebuild_chrome(
            &gui,
            &mut meshes,
            &window,
            children,
            rect.width,
            rect.height,
            &backgrounds,
            &mut borders,
        );
        if progress < 1.0 {
            continue;
        }
        commands.entity(entity).remove::<UiWindowRectAnimation>();
        completions.write(UiAnimationCompleted {
            entity,
            token: animation.token,
        });
    }
}
