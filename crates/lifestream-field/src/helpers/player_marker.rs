//! Player marker helper overlay lives here.
//!
//! This module owns the hand cursor entity that follows the player-controlled
//! field model. It projects the model presentation point through the active
//! field camera and applies the edge behavior used by the helper sprite.
//!
//! The edge rules keep their distances to the edges of the visible window in
//! frame coordinates, so a window wider or taller than the `320x224` view
//! moves the clamp and flip positions with its edges. At the `320x224` view
//! the rules are the original ones: clamp X to `0..320`, flip at `x > 290`.
//!
//! The hand sits [`HAND_DEPTH_BIAS`] above the exit triangles. The original
//! submits the hand after the triangles into the same helper stream, so the
//! hand draws on top where they overlap.

use super::FieldHelperState;

use crate::{
    camera::{position::FieldCameraWindow, FieldCamera},
    entity::FieldEntity,
    input::FieldInputStatus,
    model::{FieldDisplayOffsetJoint, FieldModel, FieldModelJoints},
    FieldSceneEntity,
};
use lifestream_app::game::GameMemory;
use lifestream_render::layer::UiPlane;
use lifestream_ui::{
    atlas::UiGlyphMaterial,
    camera::UI_HEIGHT,
    draw::screen_top_left_position,
    resources::{GuiResources, FIELD_HELPER_HEIGHT, FIELD_HELPER_WIDTH},
};

use bevy::{camera::visibility::RenderLayers, prelude::*};

/// UI depth above [`UiPlane::HELPER_Z`] that keeps the hand over the exit triangles.
const HAND_DEPTH_BIAS: f32 = 0.5;

/// Player marker vertical source offset above the projected player point.
const PLAYER_MARKER_SOURCE_Y_OFFSET: f32 = 8.0;
/// Field-scale multiplier that converts `raw_field_scale >> 2` to native field units.
const PLAYER_MARKER_SCALE_LIFT_FACTOR: f32 = 32.0;
/// Logical pixels before the visible left or top edge below which the marker hides.
const PLAYER_MARKER_HIDE_MARGIN: f32 = 100.0;
/// Logical pixels above the visible top edge that Y clamping allows.
const PLAYER_MARKER_TOP_CLAMP_MARGIN: f32 = 32.0;
/// Logical pixels left of the visible right edge where the marker flips horizontally.
///
/// The original flips at `x > 290` in the `320`-column view: `320 - 290 = 30`.
const PLAYER_MARKER_RIGHT_FLIP_MARGIN: f32 = 30.0;
/// Logical pixels below the visible top edge where the marker flips vertically.
const PLAYER_MARKER_TOP_FLIP_MARGIN: f32 = 17.0;
/// Player marker Y bias applied after vertical edge handling.
const PLAYER_MARKER_Y_BIAS: f32 = 16.0;

/// Component attached to the player hand helper entity.
#[derive(Component, Debug, Clone)]
pub(super) struct FieldPlayerMarkerHelper;

/// Spawns the player marker helper entity for the loaded field.
pub(super) fn spawn_player_marker(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    gui: Res<GuiResources>,
) {
    let layer = RenderLayers::layer(UiPlane::Field.id());
    let player_hand_mesh = meshes.add(gui.field_helpers.player_hand.build_quad_mesh());

    commands.spawn((
        FieldSceneEntity::new(),
        FieldPlayerMarkerHelper,
        Mesh2d(player_hand_mesh),
        MeshMaterial2d::<UiGlyphMaterial>(gui.field_helpers.hand_material.clone()),
        Transform::from_xyz(0.0, 0.0, UiPlane::HELPER_Z + HAND_DEPTH_BIAS),
        Visibility::Hidden,
        layer,
    ));
}

/// Updates the player marker helper entity.
pub(super) fn field_helper_update_player_marker(
    memory: Res<GameMemory>,
    input_status: Res<FieldInputStatus>,
    state: Res<FieldHelperState>,
    camera: Res<FieldCamera>,
    camera_window: Res<FieldCameraWindow>,
    players: Query<
        (&FieldEntity, &Transform, &FieldModelJoints),
        (With<FieldModel>, Without<FieldPlayerMarkerHelper>),
    >,
    offset_joints: Query<
        &Transform,
        (
            With<FieldDisplayOffsetJoint>,
            Without<FieldPlayerMarkerHelper>,
        ),
    >,
    mut player_marker: Query<(&mut Transform, &mut Visibility), With<FieldPlayerMarkerHelper>>,
) {
    let helpers_visible = state.helpers_visible(&memory.memory, &input_status);
    let Ok((mut transform, mut visibility)) = player_marker.single_mut() else {
        return;
    };

    if !helpers_visible {
        *visibility = Visibility::Hidden;
        return;
    }

    let Some((_field_entity, player_transform, joints)) = players
        .iter()
        .find(|(field_entity, _, _)| field_entity.player_controlled)
    else {
        *visibility = Visibility::Hidden;
        return;
    };

    let mut marker_position = player_transform.translation;
    if let Ok(display_offset) = offset_joints.get(joints.display_offset) {
        marker_position += display_offset.translation;
    }

    marker_position.z += camera.field_scale * PLAYER_MARKER_SCALE_LIFT_FACTOR;
    let projected = camera.field_render_screen_position_for_world(
        &camera_window,
        marker_position,
        Vec2::new(0.0, -PLAYER_MARKER_SOURCE_Y_OFFSET),
    );
    let Some((top_left, flip_x, flip_y)) = player_marker_top_left(projected, &camera_window.view)
    else {
        *visibility = Visibility::Hidden;
        return;
    };

    *visibility = Visibility::Inherited;
    let center_x = top_left.x + FIELD_HELPER_WIDTH / 2.0;
    let center_y = top_left.y + FIELD_HELPER_HEIGHT / 2.0;
    transform.translation = screen_top_left_position(
        center_x,
        center_y,
        UI_HEIGHT,
        UiPlane::HELPER_Z + HAND_DEPTH_BIAS,
    );
    transform.scale = Vec3::new(
        if flip_x { -1.0 } else { 1.0 },
        if flip_y { -1.0 } else { 1.0 },
        1.0,
    );
}

/// Applies player marker edge handling and returns top-left draw coordinates.
///
/// `screen_position` and `view` are frame coordinates in logical field
/// pixels, Y down; `view` is the visible window.
fn player_marker_top_left(screen_position: Vec2, view: &Rect) -> Option<(Vec2, bool, bool)> {
    if screen_position.x < view.min.x - PLAYER_MARKER_HIDE_MARGIN
        || screen_position.y < view.min.y - PLAYER_MARKER_HIDE_MARGIN
    {
        return None;
    }

    // `max` then `min` cannot panic, unlike `clamp` with an empty range.
    let x = screen_position.x.max(view.min.x).min(view.max.x);
    let y = screen_position
        .y
        .max(view.min.y - PLAYER_MARKER_TOP_CLAMP_MARGIN)
        .min(view.max.y);
    let flip_x = x > view.max.x - PLAYER_MARKER_RIGHT_FLIP_MARGIN;
    let flip_y = y < view.min.y + PLAYER_MARKER_TOP_FLIP_MARGIN;
    let top_left_x = if flip_x { x - FIELD_HELPER_WIDTH } else { x };

    let top_left_y = if flip_y {
        y + PLAYER_MARKER_Y_BIAS
    } else {
        y - FIELD_HELPER_HEIGHT + PLAYER_MARKER_Y_BIAS
    };

    Some((Vec2::new(top_left_x, top_left_y), flip_x, flip_y))
}
