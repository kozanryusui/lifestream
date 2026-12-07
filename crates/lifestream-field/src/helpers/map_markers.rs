//! Field arrow helper overlays live here.
//!
//! This module owns the animated arrow entities that mark exits and map-arrow
//! records. Exit helpers derive their source point from the trigger-line
//! midpoint during spawn, while map-arrow records provide a source point and
//! material kind directly.

use super::FieldHelperState;

use crate::{
    camera::{position::FieldCameraWindow, FieldCamera},
    input::FieldInputStatus,
    Field, FieldSceneEntity,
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
use lifestream_formats::fld::map::ArrowType as ParsedArrowType;
use log::warn;

/// Number of field frames each arrow animation frame remains visible.
const ARROW_FRAME_HOLD_FRAMES: u32 = 4;
/// Number of visible field arrow animation frames.
const ARROW_FRAME_COUNT: u32 = 4;
/// Arrow X offset from projected source point to helper quad top-left.
const ARROW_SCREEN_X_OFFSET: f32 = -7.0;
/// Arrow Y offset from projected source point to helper quad top-left.
const ARROW_SCREEN_Y_OFFSET: f32 = -12.0;

/// Mesh handles built from the loaded GUI field-helper arrow metadata.
#[derive(Resource, Debug, Clone)]
pub(super) struct FieldArrowMeshes {
    /// Arrow animation meshes indexed by frame.
    arrow_frames: [Handle<Mesh>; 4],
}

/// Component attached to a field arrow helper entity.
#[derive(Component, Debug, Clone, Copy)]
pub(super) struct FieldArrowHelper {
    /// Whether the exit visibility table or map-arrow type marks this arrow as helper-visible.
    visible: bool,
    /// Arrow source point in native field coordinates.
    position: Vec3,
}

/// Independent map-arrow visibility and color kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FieldMapArrowKind {
    /// No map arrow is drawn for this slot.
    Disabled,
    /// Red map arrow using material code `9`.
    Red,
    /// Green map arrow using material code `4`.
    Green,
}

impl FieldMapArrowKind {
    /// Builds an engine map-arrow kind from the map section type.
    fn from_arrow_type(arrow_type: &ParsedArrowType) -> Self {
        match arrow_type {
            ParsedArrowType::Disabled => Self::Disabled,
            ParsedArrowType::Red => Self::Red,
            ParsedArrowType::Green => Self::Green,
        }
    }

    /// Returns the material handle for visible arrows of this kind.
    fn material(&self, gui: &GuiResources) -> Handle<UiGlyphMaterial> {
        match self {
            Self::Disabled | Self::Red => gui.field_helpers.red_arrow_material.clone(),
            Self::Green => gui.field_helpers.green_arrow_material.clone(),
        }
    }
}

/// Spawns field-arrow helper entities for exit lines and map-arrow records.
pub(super) fn spawn_map_markers(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    gui: Res<GuiResources>,
    field: Res<Field>,
) {
    let layer = RenderLayers::layer(UiPlane::Field.id());
    let arrow_meshes = FieldArrowMeshes {
        arrow_frames: std::array::from_fn(|frame| {
            meshes.add(gui.field_helpers.arrow_frames[frame].build_quad_mesh())
        }),
    };

    for (exit, visibility_value) in field
        .fld
        .raw_exits
        .iter()
        .zip(field.fld.exit_arrow_visibility.iter())
    {
        let start = vec3_from_i16(
            exit.trigger_line_start.x,
            exit.trigger_line_start.y,
            exit.trigger_line_start.z,
        );
        let end = vec3_from_i16(
            exit.trigger_line_end.x,
            exit.trigger_line_end.y,
            exit.trigger_line_end.z,
        );
        let position = (start + end) / 2.0;
        let visible = *visibility_value == 1 && (position.x != 0.0 || position.y != 0.0);
        spawn_arrow(
            &mut commands,
            &arrow_meshes,
            &layer,
            gui.field_helpers.red_arrow_material.clone(),
            visible,
            position,
        );
    }

    for arrow in field.fld.raw_arrows.iter() {
        let kind = FieldMapArrowKind::from_arrow_type(&arrow.arrow_type);
        let material = kind.material(&gui);
        spawn_arrow(
            &mut commands,
            &arrow_meshes,
            &layer,
            material,
            !matches!(kind, FieldMapArrowKind::Disabled),
            vec3_from_i16(arrow.position.x, arrow.position.y, arrow.position.z),
        );
    }

    commands.insert_resource(arrow_meshes);
}

/// Advances the arrow animation counter while helpers are visible.
pub(super) fn field_helper_advance_arrow_animation(
    memory: Res<GameMemory>,
    input_status: Res<FieldInputStatus>,
    mut state: ResMut<FieldHelperState>,
) {
    if state.helpers_visible(&memory.memory, &input_status) {
        state.arrow_counter = state.arrow_counter.wrapping_add(1);
    }
}

/// Spawns an arrow helper entity at the loaded field-helper render layer.
fn spawn_arrow(
    commands: &mut Commands,
    arrow_meshes: &FieldArrowMeshes,
    layer: &RenderLayers,
    material: Handle<UiGlyphMaterial>,
    visible: bool,
    position: Vec3,
) {
    commands.spawn((
        FieldSceneEntity::new(),
        FieldArrowHelper { visible, position },
        Mesh2d(arrow_meshes.arrow_frames[0].clone()),
        MeshMaterial2d::<UiGlyphMaterial>(material),
        Transform::from_xyz(0.0, 0.0, UiPlane::HELPER_Z),
        Visibility::Hidden,
        layer.clone(),
    ));
}

/// Updates exit-line and map-arrow helper entities.
pub(super) fn field_helper_update_arrows(
    memory: Res<GameMemory>,
    input_status: Res<FieldInputStatus>,
    state: Res<FieldHelperState>,
    camera: Res<FieldCamera>,
    camera_window: Res<FieldCameraWindow>,
    arrow_meshes: Res<FieldArrowMeshes>,
    mut arrows: Query<(
        &FieldArrowHelper,
        &mut Transform,
        &mut Visibility,
        &mut Mesh2d,
    )>,
) {
    let helpers_visible = state.helpers_visible(&memory.memory, &input_status);
    let arrow_frame = arrow_frame_index(&state);
    let Some(arrow_mesh) = arrow_meshes.arrow_frames.get(arrow_frame) else {
        warn!("Field helper arrow frame {} is missing", arrow_frame);
        return;
    };

    for (arrow, mut transform, mut visibility, mut mesh) in arrows.iter_mut() {
        if !helpers_visible || !arrow.visible {
            *visibility = Visibility::Hidden;
            continue;
        }

        *visibility = Visibility::Inherited;
        mesh.0 = arrow_mesh.clone();
        transform.translation = helper_arrow_translation(&camera, &camera_window, arrow.position);
        transform.scale = Vec3::ONE;
    }
}

/// Returns the active arrow animation frame index.
fn arrow_frame_index(state: &FieldHelperState) -> usize {
    let frame = (state.arrow_counter / ARROW_FRAME_HOLD_FRAMES) % ARROW_FRAME_COUNT;
    frame as usize
}

/// Returns a helper arrow center translation in UI camera coordinates.
fn helper_arrow_translation(
    camera: &FieldCamera,
    camera_window: &FieldCameraWindow,
    position: Vec3,
) -> Vec3 {
    let screen_position = camera.field_render_screen_position_for_world(
        camera_window,
        position,
        Vec2::new(ARROW_SCREEN_X_OFFSET, ARROW_SCREEN_Y_OFFSET),
    );
    let center_x = screen_position.x + FIELD_HELPER_WIDTH / 2.0;
    let center_y = screen_position.y + FIELD_HELPER_HEIGHT / 2.0;
    screen_top_left_position(center_x, center_y, UI_HEIGHT, UiPlane::HELPER_Z)
}

/// Converts 16-bit native field coordinates into Bevy field world coordinates.
fn vec3_from_i16(x: i16, y: i16, z: i16) -> Vec3 {
    Vec3::new(f32::from(x), f32::from(y), f32::from(z))
}
