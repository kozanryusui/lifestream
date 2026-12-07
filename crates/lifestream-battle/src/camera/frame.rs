//! Fits the original 320 by 240 battle screen into windows of any size.
//!
//! The original battle draws on a 320 by 240 screen. The scene uses rows 0 to
//! 166 with a projection whose 240 rows center on row 120, and the menu sits
//! below the scene. Lifestream keeps that screen as the logical frame and fits it
//! into the window with these rules:
//!
//! | Part | Rule |
//! | --- | --- |
//! | Scale | `s = min(window_width / 320, window_height / 240)` window pixels per logical pixel, the same on both axes |
//! | Frame | Centered horizontally, top edge at the window top |
//! | Visible area | `window / s` logical pixels: wider windows add columns at both sides, taller windows add rows below the frame |
//! | Top UI | Frame coordinates: the distance to the window top equals the original distance to row 0 |
//! | Bottom UI | [`BottomAnchor`] roots move down by `visible height - 240 +` [`BOTTOM_DROP`]: the distance to the window bottom is the original distance to row 240 less [`BOTTOM_DROP`] |
//! | Relative UI | [`RelativeAnchor`] roots move down by `fraction * (visible height - 240)`: frame row `fraction * 240` stays at the same fraction of the visible height |
//! | Scene | Focal length and vertical view angle of the 240-row frame, principal point at frame row 120 and the frame center column; the scene fills the visible area |
//!
//! For windows with an aspect ratio of 4:3 or wider the visible height is 240
//! rows, so both anchors agree and the scene projection is the symmetric one of
//! the original. Taller windows show more battlefield below the frame.
//! The window in these rules is the [`GameArea`] when it exists.
//!
//! [`fit`] applies the rules each frame before camera and transform updates.
//! [`cull`] replaces the battle cameras' culling frusta, because Bevy derives them
//! from the symmetric projection and ignores the sub-view that moves the
//! principal point.

use crate::camera::scene::BattleCamera;
use lifestream_render::layer::UiPlane;
use lifestream_ui::camera::{frame_camera, GameArea, UiFrame, UI_HEIGHT, UI_WIDTH};

use bevy::{
    camera::{primitives::Frustum, SubCameraView},
    prelude::*,
    shape::ViewFrustum,
    window::PrimaryWindow,
};

/// Marks the orthographic camera that draws [`UiPlane::Battle`].
///
/// Arena construction spawns it under the battle root; [`fit`] sets its
/// projection so that logical UI coordinates are frame coordinates with Y up.
#[derive(Component)]
pub(crate) struct BattleUiCamera;

/// Moves the bottom battle UI down by this many logical pixels from its original rows.
///
/// The original leaves rows below the menu windows empty. Lifestream moves the
/// command windows and the party panel down to give the scene more rows. The
/// lowest window, the recipient HP and MP window, ends at frame row 234, so
/// `240 - 234 = 6` keeps every window on screen.
pub(crate) const BOTTOM_DROP: f32 = 6.0;

/// Marks battle UI roots whose content keeps its distance to the window bottom.
///
/// [`fit`] owns the root's translation and sets its Y to
/// [`UiFrame::bottom_shift`] less [`BOTTOM_DROP`] (UI Y is up). Descendants keep frame coordinates. Systems
/// that write a descendant's [`GlobalTransform`] directly must add the shift
/// themselves.
#[derive(Component)]
pub(crate) struct BottomAnchor;

/// Marks battle UI roots whose content keeps its relative height in the visible area.
///
/// The value is the anchor row as a fraction of the 240 frame rows, from 0
/// (window top) to 1 (window bottom). [`fit`] owns the root's translation and
/// sets its Y to the fraction times [`UiFrame::bottom_shift`], so content
/// at frame row `fraction * 240` stays at the same fraction of the visible
/// height. Descendants keep frame coordinates.
#[derive(Component)]
pub(crate) struct RelativeAnchor(pub(crate) f32);

/// Returns the battle UI camera bundle.
///
/// The camera draws after the battle scene cameras and before the global UI
/// camera, so engine fades cover the battle UI. It does not clear the target.
pub(crate) fn ui_camera() -> impl Bundle {
    (BattleUiCamera, frame_camera(UiPlane::Battle))
}

/// Applies the frame rules in [`PostUpdate`] before camera and transform updates.
///
/// Writes the battle cameras' sub-views and the [`BottomAnchor`] and
/// [`RelativeAnchor`] translations; the render fit system fits the battle UI
/// camera itself. The cameras use their viewport size. A camera spawned this
/// frame has no computed target size yet and uses the size of the
/// [`GameArea`], or of the primary window without it, so the first battle
/// frame is framed like the following ones.
pub(crate) fn fit(
    mut scenes: Query<&mut Camera, (With<BattleCamera>, Without<BattleUiCamera>)>,
    interfaces: Query<&Camera, With<BattleUiCamera>>,
    mut anchors: Query<
        &mut Transform,
        (
            With<BottomAnchor>,
            Without<BattleUiCamera>,
            Without<RelativeAnchor>,
        ),
    >,
    mut relatives: Query<
        (&RelativeAnchor, &mut Transform),
        (Without<BattleUiCamera>, Without<BottomAnchor>),
    >,
    windows: Query<&Window, With<PrimaryWindow>>,
    area: Option<Res<GameArea>>,
) {
    // The game area exists only with the UI plugin; without it the cameras draw the whole window.
    let area = area.filter(|area| area.size.min_element() > 0);
    let primary = windows.single().ok();
    let physical = area
        .as_ref()
        .map(|area| area.size)
        .or_else(|| primary.map(Window::physical_size));
    let logical = area
        .as_ref()
        .map(|area| area.logical_size())
        .or_else(|| primary.map(Window::size));
    for mut camera in &mut scenes {
        let Some(window) = camera.physical_viewport_size().or(physical) else {
            continue;
        };
        let Some(frame) = UiFrame::new(window.as_vec2()) else {
            continue;
        };
        // The full view is the 320 by 240 frame in window pixels. The window
        // crops it from the frame's top edge and the window's horizontal center,
        // so the principal point stays at frame row 120 and the frame center column.
        let full = (Vec2::new(UI_WIDTH, UI_HEIGHT) * frame.scale)
            .round()
            .max(Vec2::ONE)
            .as_uvec2();
        let view = SubCameraView {
            full_size: full,
            offset: Vec2::new((full.x as f32 - window.x as f32) * 0.5, 0.0),
            size: window,
        };
        if camera.sub_camera_view.as_ref() != Some(&view) {
            camera.sub_camera_view = Some(view);
        }
    }
    let mut shift = None;
    for camera in &interfaces {
        let Some(frame) = camera
            .logical_viewport_size()
            .or(logical)
            .and_then(UiFrame::new)
        else {
            continue;
        };
        shift = Some(frame.bottom_shift());
    }
    let Some(shift) = shift else {
        return;
    };
    let bottom = shift - BOTTOM_DROP;
    for mut transform in &mut anchors {
        if transform.translation.y != bottom {
            transform.translation.y = bottom;
        }
    }
    for (anchor, mut transform) in &mut relatives {
        let relative = shift * anchor.0;
        if transform.translation.y != relative {
            transform.translation.y = relative;
        }
    }
}

/// Returns the visible area of a battle scene camera over the 320 by 240 frame, per axis.
///
/// [`fit`] sets the camera's sub-view. A ratio above 1 on X means columns at
/// both sides of the frame; on Y it means rows below the frame. A camera
/// without a sub-view shows the frame alone.
pub(crate) fn visible_ratio(camera: &Camera) -> Vec2 {
    camera.sub_camera_view.as_ref().map_or(Vec2::ONE, |sub| {
        sub.size.as_vec2() / sub.full_size.max(UVec2::ONE).as_vec2()
    })
}

/// Rebuilds the battle cameras' culling frusta in [`PostUpdate`] from their sub-view projections.
///
/// Runs after Bevy's frustum update and before visibility checks. Without it,
/// models in the rows or columns that the sub-view adds would be culled.
pub(crate) fn cull(
    mut cameras: Query<(&Camera, &GlobalTransform, &Projection, &mut Frustum), With<BattleCamera>>,
) {
    for (camera, transform, projection, mut frustum) in &mut cameras {
        let Projection::Perspective(perspective) = projection else {
            continue;
        };
        let clip_from_world = camera.clip_from_view() * transform.affine().inverse();
        if !clip_from_world.is_finite() {
            continue;
        }
        *frustum = Frustum(ViewFrustum::from_clip_from_world_custom_far(
            &clip_from_world,
            &transform.translation(),
            &transform.back(),
            perspective.far,
        ));
    }
}
