//! Field camera plugin wiring and fixed viewport constants.
//!
//! This module registers field camera loading, logical camera-window updates,
//! camera shake, view-height, and field mask systems.
//!
//! # Field frame rule
//!
//! The field view uses the field frame [`lifestream_ui::camera::UiFrame::field`]:
//! one logical field pixel is `min(width / 320, height / 224)` window pixels
//! on both axes, the same scale as field windows and field movies. The
//! original `320x224` render view covers frame rows `0..224`, so the
//! camera-window center appears at frame position `(160, 112)`. At 10:7 or
//! wider the view fills the window height, and wider windows show more field
//! columns at both sides. Narrower windows show the same number of extra field
//! rows above and below the view. The clamp in [`position`]
//! keeps the visible area inside the field bounds or centers a smaller field,
//! and the field mask in `clip` blacks out the window outside the field
//! rectangle. The runtime
//! state lives in child modules; this module defines the schedule boundaries
//! and coordinate-space constants used across those systems.

mod clip;
pub(crate) mod field;
pub mod position;
mod projection;
pub(super) mod shake;
pub(super) mod view_height;

use super::{FieldDataLoadedSystems, FieldFrameSystems, FieldPhase};
use crate::field_running;
use crate::movie::FieldMovieSystems;
use crate::AddFieldMessage;
use crate::FieldUpdate;
use crate::{FieldApply, FieldApplySystems};
pub use field::{FieldCamera, FieldModelCamera};

use lifestream_app::scene::{FieldScene, Scene, SceneCameraHold};

use bevy::prelude::*;

/// Width in logical field-screen pixels for camera-window coordinates.
pub const FIELD_LOGICAL_VIEWPORT_WIDTH: f32 = 320.0;

/// Height in logical field-screen pixels for camera-window coordinates.
pub const FIELD_LOGICAL_VIEWPORT_HEIGHT: f32 = 240.0;

/// Width in logical field-screen pixels used to build the field render projection.
pub const FIELD_RENDER_VIEWPORT_WIDTH: f32 = FIELD_LOGICAL_VIEWPORT_WIDTH;

/// Height in logical field-screen pixels used to build the field render projection.
///
/// Camera-window clamping still uses [`FIELD_LOGICAL_VIEWPORT_HEIGHT`].
pub const FIELD_RENDER_VIEWPORT_HEIGHT: f32 = 224.0;

/// Frame row in logical pixels where the camera-window center appears.
///
/// The `224`-row field render view covers frame rows `0..224`, so its center
/// row is `224 / 2 = 112`.
pub const FIELD_VIEW_CENTER_ROW: f32 = FIELD_RENDER_VIEWPORT_HEIGHT / 2.0;

/// Rows in logical pixels between the render view and the logical camera window at each vertical edge.
///
/// `(240 - 224) / 2 = 8`.
pub const FIELD_RENDER_OVERSCAN: f32 =
    (FIELD_LOGICAL_VIEWPORT_HEIGHT - FIELD_RENDER_VIEWPORT_HEIGHT) / 2.0;

/// Aspect ratio used by the perspective projection for field rendering.
pub const FIELD_RENDER_ASPECT_RATIO: f32 =
    FIELD_RENDER_VIEWPORT_WIDTH / FIELD_RENDER_VIEWPORT_HEIGHT;

/// Default near plane in camera-depth units for field perspective depth.
///
/// Field setup initializes per-map depth metadata with raw `0x42480000`
/// (`50.0`). Some map ids replace this value before background tile depth and
/// the field perspective projection are built.
pub(crate) const FIELD_CAMERA_DEPTH_PERSPECTIVE_NEAR: f32 = 50.0;

/// Far plane in camera-depth units for field perspective depth.
///
/// Field setup stores raw `0x46fa0000` (`32000.0`) for transformed
/// renderer-depth comparisons between background tiles and field models.
pub(crate) const FIELD_CAMERA_DEPTH_PERSPECTIVE_FAR: f32 = 32000.0;

/// Registers field camera loading, projection, window, shake,
/// view-height, field mask and field fade region systems.
pub struct FieldCameraPlugin;

impl Plugin for FieldCameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_field_message::<position::FieldCameraSetWindowMode>()
            .add_field_message::<shake::FieldCameraShakeMessage>()
            .add_field_message::<view_height::FieldCameraViewHeightMessage>()
            .add_systems(
                OnEnter(FieldPhase::Load),
                (
                    (
                        field::camera_load_field_camera,
                        position::camera_load_window,
                        view_height::camera_view_height_init,
                    ),
                    (field::camera_create_field, clip::camera_create_field_mask),
                )
                    .chain()
                    .in_set(FieldDataLoadedSystems::ContentLoad),
            )
            .add_systems(
                OnEnter(FieldPhase::Ready),
                field::camera_enable_field_render_layer,
            )
            .add_systems(
                OnEnter(FieldPhase::Load),
                clip::camera_reset_field_fade_regions
                    .in_set(FieldDataLoadedSystems::ClearTransient),
            )
            .add_systems(OnExit(FieldScene), clip::camera_reset_field_fade_regions)
            // The battle swirl captures the field after the field scene exits, so
            // the bands and fade regions stay until it releases the field cameras.
            .add_systems(
                OnExit(Scene::Field),
                (
                    clip::camera_hide_field_mask,
                    clip::camera_reset_field_fade_regions,
                )
                    .run_if(not(resource_exists::<SceneCameraHold>)),
            )
            .add_systems(
                Update,
                (
                    clip::camera_hide_field_mask,
                    clip::camera_reset_field_fade_regions,
                )
                    .run_if(resource_removed::<SceneCameraHold>),
            )
            .add_systems(
                FieldApply,
                (
                    position::camera_set_window_mode_listener,
                    position::camera_apply_move,
                    shake::camera_shake_apply_message,
                    view_height::camera_view_height_apply_message,
                )
                    .chain()
                    .in_set(FieldApplySystems::Apply),
            )
            .add_systems(
                FixedUpdate,
                position::camera_advance_scroll
                    .in_set(FieldFrameSystems::StateUpdate)
                    .run_if(field_running),
            )
            .add_systems(
                FieldUpdate,
                (
                    shake::camera_shake_update,
                    view_height::camera_view_height_update,
                    position::camera_positioning_update_camera_window,
                    clip::camera_update_field_mask,
                )
                    .chain()
                    .after(FieldMovieSystems::Playback)
                    .run_if(field_running),
            );
    }
}
