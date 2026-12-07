//! Field mask that blacks out the window outside the field rectangle.
//!
//! The field camera covers the whole window, so models and background tiles
//! can draw beyond the field rectangle when the window shows more than the
//! field. Four black bands on [`UiPlane::Field`] cover those areas at
//! [`UiPlane::FIELD_MASK_Z`], over the field scene and the field helpers and
//! below script fades and windows. The bands belong to the field scene, so
//! field cleanup removes them. A band without area stays hidden, so the field
//! UI camera can idle; in most windows the field rectangle covers the window.
//!
//! # Field rectangle
//!
//! The field rectangle is the background tile extent inside the section-7
//! camera bounds ([`FieldCameraWindow::field_rect`]), extended to the
//! original `320x224` render view around the original camera-window center
//! ([`FieldCameraWindow::original`]). The extension keeps the original view
//! visible when the field is smaller than that view or a scripted scroll moves
//! the window past the bounds.
//!
//! # Coordinate space
//!
//! Field coordinates are logical field pixels with Y down. The rendered
//! center `r` appears at frame position `(160, 112)`, so field point `p` is at
//! frame position `(160 + p.x - r.x, 112 + p.y - r.y)`. The mask camera uses
//! the field frame ([`UiFrame::field`]) with Y up: `y_up = 240 - y_down`.
//! The field rectangle always contains the original view, so the mask shows
//! black only beside or beyond the field data, never over the part of the
//! field that the original shows.
//!
//! # Field fades
//!
//! The field fade layers draw after the mask, so the mask system also restricts
//! them to the field rectangle ([`FadeOverlay::region`]). Fades then leave the
//! black area beside a small field black. Field load and the field's exit to
//! another scene reset the region to the whole window, so fades between scenes
//! cover the window.

use super::{
    field::FieldModelCamera, position::FieldCameraWindow, projection::FieldPerspectiveProjection,
    FIELD_VIEW_CENTER_ROW,
};

use crate::FieldSceneEntity;
use lifestream_render::layer::UiPlane;
use lifestream_ui::camera::{UiFrame, UI_HEIGHT, UI_WIDTH};
use lifestream_ui::fade::{FadeLayer, FadeOverlay, FULL_VIEWPORT};

use bevy::{camera::visibility::RenderLayers, prelude::*};

/// Logical pixels that the outer band edges extend past the window edges.
///
/// The margin hides rounding seams at the window edges.
const FIELD_MASK_OUTER_MARGIN: f32 = 4.0;

/// Identifies a black band of the field mask.
#[derive(Component, Debug)]
pub(super) enum FieldMaskBand {
    /// Covers the window left of the field rectangle at full window height.
    Left,
    /// Covers the window right of the field rectangle at full window height.
    Right,
    /// Covers the window above the field rectangle between its left and right edges.
    Top,
    /// Covers the window below the field rectangle between its left and right edges.
    Bottom,
}

/// Creates the four field mask bands hidden and with zero size.
///
/// Runs during [`crate::FieldDataLoadedSystems::ContentLoad`].
/// [`camera_update_field_mask`] sizes the bands each rendered frame.
pub(super) fn camera_create_field_mask(mut commands: Commands) {
    let layer = RenderLayers::layer(UiPlane::Field.id());
    for band in [
        FieldMaskBand::Left,
        FieldMaskBand::Right,
        FieldMaskBand::Top,
        FieldMaskBand::Bottom,
    ] {
        commands.spawn((
            FieldSceneEntity::new(),
            band,
            Sprite {
                color: Color::BLACK,
                custom_size: Some(Vec2::ZERO),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, UiPlane::FIELD_MASK_Z),
            Visibility::Hidden,
            layer.clone(),
        ));
    }
}

/// Sizes the field mask bands and the field fade regions to the field rectangle.
///
/// Runs in [`Update`] after camera-window positioning, so the bands use the
/// rendered center of the same frame. The rendered center includes shake and
/// the developer offset; it is the negated projection offset on X and the
/// projection offset on Y.
///
/// A band without area is hidden, so it does not keep the field UI camera
/// running.
pub(super) fn camera_update_field_mask(
    camera_window: Res<FieldCameraWindow>,
    field_cameras: Query<(&Camera, &Projection), With<FieldModelCamera>>,
    mut bands: Query<(&FieldMaskBand, &mut Sprite, &mut Transform, &mut Visibility)>,
    mut overlays: Query<&mut FadeOverlay>,
) {
    let Ok((camera, projection)) = field_cameras.single() else {
        return;
    };
    let Some(frame) = camera.logical_viewport_size().and_then(UiFrame::field) else {
        return;
    };
    let Projection::Custom(projection) = projection else {
        return;
    };
    let Some(projection) = projection.get::<FieldPerspectiveProjection>() else {
        return;
    };

    let center = Vec2::new(-projection.offset.x, projection.offset.y);
    // Shake and the developer offset move the original view with the rendered view.
    let original = center + camera_window.original - Vec2::new(camera_window.x, camera_window.y);
    // Field rectangle in field coordinates, Y down.
    let Rect {
        min: field_min,
        max: field_max,
    } = camera_window.visible_field_rect(original);
    // Frame coordinates, Y down: the center appears at `(160, 112)`.
    let anchor = Vec2::new(UI_WIDTH / 2.0, FIELD_VIEW_CENTER_ROW);
    let field_min = field_min - center + anchor;
    let field_max = field_max - center + anchor;

    // The field UI camera covers the visible window, so fade regions are
    // fractions of the visible frame area.
    let origin = Vec2::new(frame.left(), frame.top);
    let region = Rect {
        min: ((field_min - origin) / frame.size).clamp(Vec2::ZERO, Vec2::ONE),
        max: ((field_max - origin) / frame.size).clamp(Vec2::ZERO, Vec2::ONE),
    };
    for mut overlay in &mut overlays {
        if matches!(overlay.layer, FadeLayer::FieldVm | FadeLayer::FieldOverlay)
            && overlay.region != region
        {
            overlay.region = region;
        }
    }

    // Visible window in frame coordinates, Y down, with the outer margin.
    let window_min = Vec2::new(frame.left(), frame.top) - FIELD_MASK_OUTER_MARGIN;
    let window_max = Vec2::new(frame.left(), frame.top) + frame.size + FIELD_MASK_OUTER_MARGIN;
    let inner_min = field_min.clamp(window_min, window_max);
    let inner_max = field_max.clamp(window_min, window_max).max(inner_min);

    for (band, mut sprite, mut transform, mut visibility) in &mut bands {
        // Band rectangles in frame coordinates, Y down.
        let (min, max) = match band {
            FieldMaskBand::Left => (window_min, Vec2::new(inner_min.x, window_max.y)),
            FieldMaskBand::Right => (Vec2::new(inner_max.x, window_min.y), window_max),
            FieldMaskBand::Top => (
                Vec2::new(inner_min.x, window_min.y),
                Vec2::new(inner_max.x, inner_min.y),
            ),
            FieldMaskBand::Bottom => (
                Vec2::new(inner_min.x, inner_max.y),
                Vec2::new(inner_max.x, window_max.y),
            ),
        };
        let size = (max - min).max(Vec2::ZERO);
        let shown = if size.x > 0.0 && size.y > 0.0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != shown {
            *visibility = shown;
        }
        let center = (min + max) / 2.0;
        if sprite.custom_size != Some(size) {
            sprite.custom_size = Some(size);
        }
        let translation = Vec3::new(center.x, UI_HEIGHT - center.y, UiPlane::FIELD_MASK_Z);
        if transform.translation != translation {
            transform.translation = translation;
        }
    }
}

/// Hides the field mask bands when the field stops running.
///
/// The bands share the field UI plane with other scenes' content, and
/// [`camera_update_field_mask`] stops with the field, so a battle or menu would
/// otherwise keep the last bands. While the battle swirl holds the field
/// cameras with
/// [`SceneCameraHold`](lifestream_app::scene::SceneCameraHold), the bands stay until the hold ends, so the
/// swirl capture keeps them. The update shows them again after the field
/// resumes.
pub(super) fn camera_hide_field_mask(mut bands: Query<&mut Visibility, With<FieldMaskBand>>) {
    for mut visibility in &mut bands {
        *visibility = Visibility::Hidden;
    }
}

/// Resets the field fade regions to the whole window.
///
/// Runs when a field starts loading, when the field becomes inactive and
/// when the field scene exits, such as for the menu. For a battle swirl it runs
/// when the swirl releases the field cameras
/// ([`SceneCameraHold`](lifestream_app::scene::SceneCameraHold)), after its
/// capture. Fades between scenes
/// then cover the window, including field content outside the field
/// rectangle that the hidden mask no longer covers, until a running field
/// sets its rectangle again.
pub(super) fn camera_reset_field_fade_regions(mut overlays: Query<&mut FadeOverlay>) {
    for mut overlay in &mut overlays {
        if matches!(overlay.layer, FadeLayer::FieldVm | FadeLayer::FieldOverlay)
            && overlay.region != FULL_VIEWPORT
        {
            overlay.region = FULL_VIEWPORT;
        }
    }
}
