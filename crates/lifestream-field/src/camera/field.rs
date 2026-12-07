//! Fixed field camera pose loading and projection helpers.
//!
//! This module owns the camera records loaded from the field file and exposes
//! the active camera basis used by 3D models, background depth placement, and
//! screen-space field effects. Runtime camera-window scrolling changes the
//! custom projection offset; the fixed camera basis remains authoritative for
//! field-world to camera-space conversions.
//!
//! # Coordinate Space
//!
//! Field camera axes come from the FLD camera section as signed Q4.12 vectors.
//! The loader converts them to Bevy field world units so systems can project
//! Bevy field positions without reading the field data again. Follow
//! projection uses the fixed `320x240` logical camera-window viewport. The
//! perspective projection uses the field render height of `224` logical
//! pixels. Background layer dimensions describe the field image extent.

use super::{
    position::FieldCameraWindow, projection::FieldPerspectiveProjection,
    FIELD_CAMERA_DEPTH_PERSPECTIVE_FAR, FIELD_CAMERA_DEPTH_PERSPECTIVE_NEAR,
    FIELD_LOGICAL_VIEWPORT_HEIGHT, FIELD_LOGICAL_VIEWPORT_WIDTH, FIELD_RENDER_ASPECT_RATIO,
    FIELD_RENDER_VIEWPORT_HEIGHT, FIELD_RENDER_VIEWPORT_WIDTH,
};

use crate::{quirks, vm::FieldVmResource, Field, FieldSceneEntity};
use bevy::{
    camera::{visibility::RenderLayers, CameraProjection},
    prelude::*,
    render::{extract_component::ExtractComponent, RenderApp},
};
use lifestream_app::scene::{Scene, SceneCamera};
use lifestream_formats::FLD;
use lifestream_render::layer::{display_compositing, SceneLayer, UiPlane, FIELD_MOVIE_LAYER};
use lifestream_ui::camera::{frame_camera, FieldUiCamera};
use log::{debug, error};

/// Divisor for the near linear tile-depth branch in sprite-id units.
///
/// Runtime layer-depth values in the linear branch use `sprite_id / 1000`.
const FIELD_TILE_DEPTH_LINEAR_DIVISOR: f32 = 1000.0;

/// Divisor for the focal-length threshold used by the linear tile-depth branch.
///
/// Field `elm` has `zoom = 1443`, with `z_order` 4 and 8 in the linear branch
/// and `z_order` 16 in the perspective branch. The branch cutoff is
/// `zoom / 160`.
const FIELD_TILE_DEPTH_LINEAR_FOCAL_DIVISOR: f32 = 160.0;

/// Camera-depth units represented by one tile sprite-id unit.
///
/// Layer 1 depth pairs in fields `elm`, `eals_1`, `mtcrl_3`, and `tin_1`
/// show that the perspective branch projects sprite IDs through `z_order * 4`
/// camera-depth probe units, independent of the field's model coordinate scale.
const FIELD_TILE_DEPTH_CAMERA_UNIT_SCALE: f32 = 4.0;

/// Minimum camera-depth plane used for tile placement.
///
/// The placement helper keeps tile planes away from the camera origin. The
/// value is `0.5 * 4`, converting the minimum sprite-depth probe into camera-depth
/// units.
const FIELD_TILE_DEPTH_MIN_CAMERA_DEPTH: f32 = 2.0;

/// Fixed renderer-depth value used for tile sprite IDs less than `1`.
const FIELD_TILE_DEPTH_NEAR_SENTINEL: f32 = 0.0001;

/// Map ids whose per-map field metadata uses raw near `512.0`.
///
/// The ids come from the metadata list at raw address `0x00905b80`. Field
/// setup applies this list after the default table initialization.
const FIELD_TILE_DEPTH_PERSPECTIVE_NEAR_512_MAP_IDS: &[u16] = &[
    0x0292, 0x0293, 0x0294, 0x0295, 0x0296, 0x0297, 0x0298, 0x0299, 0x029a, 0x029b, 0x029c, 0x029d,
    0x029e, 0x029f, 0x02a0, 0x02a1, 0x02a2, 0x02a3, 0x02a4, 0x02a5, 0x02a6, 0x02a7, 0x02a8, 0x02a9,
    0x02aa, 0x02ab, 0x02ac, 0x00b2, 0x01ce, 0x00cd, 0x01d0, 0x00c3, 0x00ad, 0x00d6, 0x00ac, 0x00de,
    0x02d0, 0x0094, 0x0095, 0x009a, 0x00ae, 0x00b1, 0x02ed, 0x00e6, 0x0078, 0x01ef, 0x014a, 0x0143,
    0x0224, 0x0144, 0x0190, 0x02c8, 0x02c9, 0x02d7, 0x01bb,
];

/// Fixed renderer-depth value for tile sprite IDs at or beyond `0x0fff`.
const FIELD_TILE_DEPTH_FAR_SENTINEL: f32 = 0.9999;

/// Returns the per-map near plane used for background depth projection.
///
/// The returned value is in camera-depth units. Field setup copies this
/// metadata value into renderer state offset `+0x9a0` before rebuilding the
/// active projection, and the background depth helper reads the same value.
fn field_tile_depth_perspective_near(map_id: u16) -> f32 {
    match map_id {
        0x008a => 16.0,
        0x008b => 30.0,
        0x00fd => 56.0,
        // mtcrl_8 frames Cloud's head from close behind; near 50 would cut it.
        0x01d2 => 1.0,
        _ if FIELD_TILE_DEPTH_PERSPECTIVE_NEAR_512_MAP_IDS.contains(&map_id) => 512.0,
        _ => FIELD_CAMERA_DEPTH_PERSPECTIVE_NEAR,
    }
}

/// Marks the Bevy camera entity that renders field models and backgrounds.
#[derive(Component, ExtractComponent, Clone, Copy, Debug)]
#[extract_app(RenderApp)]
pub struct FieldModelCamera;

/// Stores fixed field camera poses and the active projection transform.
#[derive(Resource, Clone, Debug)]
pub struct FieldCamera {
    /// Field coordinate scale in Bevy world units per native field unit.
    pub field_scale: f32,
    /// Field background height in logical field pixels from layer 0.
    pub field_height: f32,
    /// Field background width in logical field pixels from layer 0.
    pub field_width: f32,
    /// Available camera poses loaded from the FLD camera section.
    pub positions: Vec<FieldCameraPosition>,
    /// Active camera pose used by the field camera entity.
    pub current_position: FieldCameraPosition,
    /// Near plane in camera-depth units from the active map's field metadata.
    tile_depth_perspective_near: f32,
    /// Clip-space transform from Bevy field world coordinates.
    clip_from_world: Mat4,
}

/// Stores a fixed field camera pose in Bevy field world coordinates.
#[derive(Clone, Debug)]
pub struct FieldCameraPosition {
    /// Camera transform in Bevy field world units.
    ///
    /// The transform is derived from the camera-record row matrix. It is the
    /// authoritative pose used by the Bevy camera entity.
    pub transform: Transform,
    /// View transform from Bevy field world coordinates to Bevy camera coordinates.
    ///
    /// Rows come from camera-record axes in Q4.12 fixed-point units and camera
    /// translation in native field units. Bevy view space uses negative Z as
    /// the forward direction, so the native camera Y and Z rows are
    /// sign-flipped. The translation is copied from the camera record without
    /// field-model render offsets.
    pub view_from_world: Mat4,
    /// Camera position in Bevy field world units.
    pub position: Vec3,
    /// Camera record position in native field units.
    ///
    /// Matrix-based field effects use this translation with the raw camera
    /// basis before Bevy's camera transform applies the model anchor
    /// correction.
    pub native_position: Vec3,
    /// Forward vector of the field camera basis in Bevy field world units.
    pub forward: Vec3,
    /// Look-at point used to build the Bevy camera transform in Bevy field world units.
    pub looking_at: Vec3,
    /// Up vector of the field camera basis in Bevy field world units.
    pub up: Vec3,
    /// Vertical field-of-view angle in radians for the field render projection.
    pub fov: f32,
    /// Field camera focal length in logical field pixels.
    pub zoom: f32,
}

impl FieldCameraPosition {
    /// Builds a field camera pose from raw camera-record axes and translation.
    ///
    /// `axis_x`, `axis_y`, and `axis_z` are signed Q4.12 basis rows from the
    /// field camera record. `position` is the camera-record translation in
    /// native field units. `focal_length` is in logical field pixels.
    pub(crate) fn from_native_camera_record(
        axis_x: Vec3,
        axis_y: Vec3,
        axis_z: Vec3,
        position: Vec3,
        focal_length: f32,
    ) -> Self {
        match Self::try_from_native_camera_record(axis_x, axis_y, axis_z, position, focal_length) {
            Some(position) => position,
            None => {
                error!("Field camera view matrix has invalid determinant");
                Self::default()
            }
        }
    }

    /// Builds a field camera pose when the camera-record matrix is invertible.
    ///
    /// `axis_x`, `axis_y`, and `axis_z` are signed Q4.12 basis rows from the
    /// camera record. `position` is the camera-record translation in native
    /// field units. `focal_length` is in logical field pixels. Movie camera
    /// packet streams can contain zero-matrix records, so callers use `None`
    /// to keep the previous usable pose.
    pub(crate) fn try_from_native_camera_record(
        axis_x: Vec3,
        axis_y: Vec3,
        axis_z: Vec3,
        position: Vec3,
        focal_length: f32,
    ) -> Option<Self> {
        let scale_factor = 4096.0;
        let camera_x = axis_x / scale_factor;
        let camera_y = axis_y / scale_factor;
        let camera_z = axis_z / scale_factor;
        let view_from_world = Mat4::from_cols(
            Vec4::new(camera_x.x, -camera_y.x, -camera_z.x, 0.0),
            Vec4::new(camera_x.y, -camera_y.y, -camera_z.y, 0.0),
            Vec4::new(camera_x.z, -camera_y.z, -camera_z.z, 0.0),
            Vec4::new(position.x, -position.y, -position.z, 1.0),
        );
        let determinant = view_from_world.determinant();
        if !determinant.is_finite() || determinant.abs() <= f32::EPSILON {
            return None;
        }

        let transform = Transform::from_matrix(view_from_world.inverse());

        let position_projected = transform.translation;
        let forward = camera_z;
        let up = -camera_y;

        Some(Self {
            transform,
            view_from_world,
            position: position_projected,
            native_position: position,
            forward,
            looking_at: position_projected + forward,
            up,
            fov: Self::fov_from_focal_length(focal_length),
            zoom: focal_length,
        })
    }

    /// Builds a field camera pose from an interpolated Bevy camera pose.
    ///
    /// `position`, `forward`, and `up` are in Bevy field world units.
    /// `native_position` is the interpolated camera-record translation in
    /// native field units. `focal_length` is in logical field pixels.
    /// Degenerate direction inputs fall back to a valid Bevy camera basis.
    pub(crate) fn from_bevy_pose(
        position: Vec3,
        native_position: Vec3,
        forward: Vec3,
        up: Vec3,
        focal_length: f32,
    ) -> Self {
        let forward = match forward.try_normalize() {
            Some(forward) => forward,
            None => -Vec3::Z,
        };
        let mut up = match up.try_normalize() {
            Some(up) => up,
            None => Vec3::Y,
        };
        if forward.cross(up).length_squared() <= f32::EPSILON {
            up = if forward.y.abs() < 0.99 {
                Vec3::Y
            } else {
                Vec3::X
            };
        }
        let looking_at = position + forward;
        let transform = Transform::from_translation(position).looking_at(looking_at, up);

        Self {
            transform,
            view_from_world: transform.to_matrix().inverse(),
            position,
            native_position,
            forward,
            looking_at,
            up,
            fov: Self::fov_from_focal_length(focal_length),
            zoom: focal_length,
        }
    }

    /// Converts a focal length in logical field pixels to a vertical field-of-view angle.
    pub(crate) fn fov_from_focal_length(focal_length: f32) -> f32 {
        if focal_length <= f32::EPSILON {
            return 0.0;
        }

        2.0 * (FIELD_RENDER_VIEWPORT_HEIGHT / (2.0 * focal_length)).atan()
    }
}

impl Default for FieldCameraPosition {
    fn default() -> Self {
        Self {
            transform: Transform::IDENTITY,
            view_from_world: Mat4::IDENTITY,
            position: Vec3::ZERO,
            native_position: Vec3::ZERO,
            forward: -Vec3::Z,
            looking_at: -Vec3::Z,
            up: Vec3::Y,
            fov: 90.0_f32.to_radians(),
            zoom: 1.0,
        }
    }
}

impl FieldCamera {
    /// Builds the field camera resource from loaded field camera records.
    ///
    /// `map_id` selects the per-map field metadata depth parameter used by
    /// background sprite-depth projection and renderer-depth inversion.
    pub fn new(field: &FLD, map_id: u16) -> Self {
        let (field_width, field_height) = field.layers[0]
            .as_ref()
            .map_or((512.0, 512.0), |l| (l.width as f32, l.height as f32));

        debug!(
            "field width: {}, field height: {}",
            field_width, field_height
        );
        debug!("camera range: {:?}", field.camera_range);

        let mut positions = Vec::<FieldCameraPosition>::new();

        for c in field.cameras.iter() {
            positions.push(FieldCameraPosition::from_native_camera_record(
                Vec3::new(c.axis_x.x as f32, c.axis_x.y as f32, c.axis_x.z as f32),
                Vec3::new(c.axis_y.x as f32, c.axis_y.y as f32, c.axis_y.z as f32),
                Vec3::new(c.axis_z.x as f32, c.axis_z.y as f32, c.axis_z.z as f32),
                Vec3::new(
                    c.position.x as f32,
                    c.position.y as f32,
                    c.position.z as f32,
                ),
                c.focal_length as f32,
            ));
        }
        let current_position = match positions.first() {
            Some(position) => position.clone(),
            None => {
                error!("Field has no camera records; using identity field camera pose");
                FieldCameraPosition::default()
            }
        };

        let mut field_camera = FieldCamera {
            field_scale: field.coordinate_scale as f32 / 128.0,
            field_height,
            field_width,
            current_position,
            positions,
            tile_depth_perspective_near: field_tile_depth_perspective_near(map_id),
            clip_from_world: Mat4::IDENTITY,
        };

        field_camera.update_field_from_view();

        field_camera
    }

    /// Replaces the active field camera pose.
    pub(crate) fn set_current_position(&mut self, position: FieldCameraPosition) {
        self.current_position = position;
        self.update_field_from_view();
    }

    /// Rebuilds the clip transform from the active field camera pose.
    fn update_field_from_view(&mut self) {
        let perspective_projection = PerspectiveProjection {
            fov: self.current_position.fov,
            aspect_ratio: FIELD_RENDER_ASPECT_RATIO,
            ..default()
        };

        self.clip_from_world =
            perspective_projection.get_clip_from_view() * self.current_position.view_from_world;
    }

    /// Projects a Bevy field world position into fixed logical viewport pixels.
    pub fn world_to_field_viewport(&self, world_position: Vec3) -> Vec2 {
        let viewport_position = self.world_to_raw_logical_viewport(world_position);
        Vec2::new(
            viewport_position.x - FIELD_LOGICAL_VIEWPORT_WIDTH / 2.0,
            viewport_position.y - FIELD_LOGICAL_VIEWPORT_HEIGHT / 2.0,
        )
    }

    /// Projects a Bevy field world position into fixed render-viewport pixels.
    ///
    /// The returned value is centered around `(0, 0)` in the `320x224` field
    /// render viewport. Use this for screen-space field overlays that must
    /// align with rendered field models rather than camera-window follow math.
    pub fn world_to_field_render_viewport(&self, world_position: Vec3) -> Vec2 {
        let ndc_space_coords = self.clip_from_world.project_point3(world_position);
        let viewport_position = (ndc_space_coords.truncate() + Vec2::ONE) / 2.0
            * Vec2::new(FIELD_RENDER_VIEWPORT_WIDTH, FIELD_RENDER_VIEWPORT_HEIGHT);
        Vec2::new(
            viewport_position.x - FIELD_RENDER_VIEWPORT_WIDTH / 2.0,
            FIELD_RENDER_VIEWPORT_HEIGHT - viewport_position.y - FIELD_RENDER_VIEWPORT_HEIGHT / 2.0,
        )
    }

    /// Projects a world point into top-left field-render screen coordinates.
    ///
    /// The returned value is measured in logical field pixels inside the `320x224`
    /// render viewport after subtracting the active camera-window center. Callers
    /// can pass a source-space screen offset before converting into another camera
    /// space.
    pub(crate) fn field_render_screen_position_for_world(
        &self,
        camera_window: &FieldCameraWindow,
        world_position: Vec3,
        screen_offset: Vec2,
    ) -> Vec2 {
        let projected = self.world_to_field_render_viewport(world_position);
        let camera_center = camera_window.effective_center();
        Vec2::new(
            projected.x - camera_center.x + FIELD_LOGICAL_VIEWPORT_WIDTH / 2.0 + screen_offset.x,
            projected.y - camera_center.y + FIELD_RENDER_VIEWPORT_HEIGHT / 2.0 + screen_offset.y,
        )
    }

    /// Projects a Bevy field world position into logical viewport pixels.
    fn world_to_raw_logical_viewport(&self, world_position: Vec3) -> Vec2 {
        let ndc_space_coords = self.clip_from_world.project_point3(world_position);
        let viewport_position = (ndc_space_coords.truncate() + Vec2::ONE) / 2.0
            * Vec2::new(FIELD_LOGICAL_VIEWPORT_WIDTH, FIELD_LOGICAL_VIEWPORT_HEIGHT);
        Vec2::new(
            viewport_position.x,
            FIELD_LOGICAL_VIEWPORT_HEIGHT - viewport_position.y,
        )
    }

    /// Computes the normalized renderer depth for a background tile.
    ///
    /// The result is approximately in `[0, 1]` and describes the renderer
    /// depth value associated with the tile's sprite ID (`z_order`):
    ///
    /// - `sprite_id < 1`: fixed near value `0.0001`.
    /// - `sprite_id <= focal_length / 160`: linear `sprite_id / 1000`.
    /// - `sprite_id < 0x0fff`: finite perspective projection of
    ///   `sprite_id * 4` camera-depth units.
    /// - `sprite_id >= 0x0fff`: fixed far value `0.9999`.
    pub fn compute_tile_z_depth(&self, sprite_id: u16) -> f32 {
        let sid = sprite_id as f32;
        let focal = self.current_position.zoom;

        if sprite_id < 1 {
            return FIELD_TILE_DEPTH_NEAR_SENTINEL;
        }

        if sid <= focal / FIELD_TILE_DEPTH_LINEAR_FOCAL_DIVISOR {
            return sid / FIELD_TILE_DEPTH_LINEAR_DIVISOR;
        }

        if sprite_id >= 0xFFF {
            return FIELD_TILE_DEPTH_FAR_SENTINEL;
        }

        let camera_depth = sid * FIELD_TILE_DEPTH_CAMERA_UNIT_SCALE;
        let projection_a = FIELD_CAMERA_DEPTH_PERSPECTIVE_FAR
            / (FIELD_CAMERA_DEPTH_PERSPECTIVE_FAR - self.tile_depth_perspective_near);
        let projection_b = FIELD_CAMERA_DEPTH_PERSPECTIVE_FAR * self.tile_depth_perspective_near
            / (FIELD_CAMERA_DEPTH_PERSPECTIVE_FAR - self.tile_depth_perspective_near);
        projection_a - projection_b / camera_depth
    }

    /// Computes the camera-depth plane for a sprite-derived background renderer-depth value.
    ///
    /// `z_depth` is a normalized transformed renderer-depth value where
    /// larger values are farther from the camera. The returned value is in
    /// camera-depth units, where the camera looks toward negative Bevy Z.
    /// Linear-branch values use `sprite_id / 1000` and convert back as
    /// `sprite_id * 4`; perspective-branch values invert the finite near/far
    /// projection used by [`FieldCamera::compute_tile_z_depth`].
    pub fn compute_tile_camera_depth_from_z_depth(&self, z_depth: f32) -> f32 {
        let linear_cutoff = self.current_position.zoom
            / FIELD_TILE_DEPTH_LINEAR_FOCAL_DIVISOR
            / FIELD_TILE_DEPTH_LINEAR_DIVISOR;
        if z_depth <= linear_cutoff {
            let camera_depth =
                z_depth * FIELD_TILE_DEPTH_LINEAR_DIVISOR * FIELD_TILE_DEPTH_CAMERA_UNIT_SCALE;
            return camera_depth.max(FIELD_TILE_DEPTH_MIN_CAMERA_DEPTH);
        }

        self.compute_perspective_camera_depth_from_z_depth(z_depth)
    }

    /// Computes normalized transformed renderer depth from a camera-depth distance.
    ///
    /// `camera_depth` is in Bevy field world units along the fixed field
    /// camera view axis. The returned value is the depth value compared
    /// against submitted background tile depth in the field render pipeline.
    pub fn compute_transformed_renderer_depth_from_camera_depth(&self, camera_depth: f32) -> f32 {
        let camera_depth = camera_depth.max(FIELD_TILE_DEPTH_MIN_CAMERA_DEPTH);
        let projection_a = FIELD_CAMERA_DEPTH_PERSPECTIVE_FAR
            / (FIELD_CAMERA_DEPTH_PERSPECTIVE_FAR - self.tile_depth_perspective_near);
        let projection_b = FIELD_CAMERA_DEPTH_PERSPECTIVE_FAR * self.tile_depth_perspective_near
            / (FIELD_CAMERA_DEPTH_PERSPECTIVE_FAR - self.tile_depth_perspective_near);
        projection_a - projection_b / camera_depth
    }

    /// Inverts the finite field projection into camera-depth units.
    ///
    /// The projection uses per-map near depth and far `32000.0` camera-depth
    /// units. It is the model-facing projection branch behind transformed
    /// renderer-depth comparisons.
    pub(crate) fn compute_perspective_camera_depth_from_z_depth(&self, z_depth: f32) -> f32 {
        let projection_a = FIELD_CAMERA_DEPTH_PERSPECTIVE_FAR
            / (FIELD_CAMERA_DEPTH_PERSPECTIVE_FAR - self.tile_depth_perspective_near);
        let projection_b = FIELD_CAMERA_DEPTH_PERSPECTIVE_FAR * self.tile_depth_perspective_near
            / (FIELD_CAMERA_DEPTH_PERSPECTIVE_FAR - self.tile_depth_perspective_near);
        let denominator = projection_a - z_depth;
        if denominator <= f32::EPSILON {
            return FIELD_CAMERA_DEPTH_PERSPECTIVE_FAR.max(FIELD_TILE_DEPTH_MIN_CAMERA_DEPTH);
        }

        (projection_b / denominator).max(FIELD_TILE_DEPTH_MIN_CAMERA_DEPTH)
    }

    /// Computes the camera-depth plane for a background tile sprite ID.
    ///
    /// The returned value is in camera-depth units, where the camera looks
    /// toward negative Bevy Z. The sprite ID first converts to normalized
    /// transformed renderer depth through [`FieldCamera::compute_tile_z_depth`],
    /// then that value is inverted into the Bevy camera-depth plane.
    pub fn compute_tile_camera_depth(&self, sprite_id: u16) -> f32 {
        self.compute_tile_camera_depth_from_z_depth(self.compute_tile_z_depth(sprite_id))
    }

    /// Scales a logical 2D field point onto a Bevy world plane at the requested depth.
    pub fn scale_2d_point(&self, x: f32, y: f32, target_z: f32) -> Vec3 {
        let target_z = target_z.max(0.5);
        let camera_depth = target_z * self.field_scale;
        self.scale_2d_point_at_camera_depth(x, y, camera_depth)
    }

    /// Scales a logical 2D field point onto a camera-depth plane.
    ///
    /// `camera_depth` is measured along the fixed field camera ray in Bevy
    /// world units. Background tile depth uses this path so tile `z_order`
    /// placement does not depend on the field model coordinate scale.
    pub fn scale_2d_point_at_camera_depth(&self, x: f32, y: f32, camera_depth: f32) -> Vec3 {
        let z = camera_depth.max(FIELD_TILE_DEPTH_MIN_CAMERA_DEPTH);
        let perspective_factor = z / self.current_position.zoom;
        Vec3::new(x * perspective_factor, y * perspective_factor, -z)
    }
}

/// Applies the current [`FieldCamera`] pose to the Bevy field camera entity.
pub(crate) fn apply_field_camera_pose_to_entity(
    field_camera: &FieldCamera,
    transform: &mut Transform,
    projection: &mut Projection,
) {
    *transform = field_camera.current_position.transform;

    match projection {
        Projection::Custom(projection) => {
            let Some(field_projection) = projection.get_mut::<FieldPerspectiveProjection>() else {
                error!("Custom projection is not a FieldPerspectiveProjection");
                return;
            };
            field_projection.set_focal_length(field_camera.current_position.zoom);
            field_projection.set_depth_range(
                field_camera.tile_depth_perspective_near,
                FIELD_CAMERA_DEPTH_PERSPECTIVE_FAR,
            );
        }
        _ => {
            error!("Projection is not a custom projection");
        }
    }
}

/// Loads the field camera resource during the data-loaded setup pass.
///
/// The active map id selects the per-map field metadata depth parameter before
/// background tiles convert renderer depth into Bevy camera-depth units.
pub(super) fn camera_load_field_camera(
    mut commands: Commands,
    field: Res<Field>,
    field_vm: Res<FieldVmResource>,
) {
    let current_map_id = field_vm.vm.current_field_id();
    commands.insert_resource(FieldCamera::new(&field.fld, current_map_id))
}

/// Creates the field camera with the active field's linear clear color and the field UI camera.
///
/// Runs during [`crate::FieldDataLoadedSystems::ContentLoad`] after the
/// fixed camera resource exists. The camera owns field-scene rendering until
/// field cleanup removes its hierarchy.
pub(crate) fn camera_create_field(
    mut commands: Commands,
    field: Res<Field>,
    field_camera: Res<FieldCamera>,
) {
    commands.spawn((
        FieldSceneEntity::new(),
        FieldModelCamera,
        SceneCamera {
            scene: Scene::Field,
            ready: true,
        },
        Camera3d::default(),
        Camera {
            order: SceneLayer::Field.order(),
            clear_color: ClearColorConfig::Custom(quirks::camera::clear_color(&field.fld.name)),
            ..default()
        },
        Projection::custom(FieldPerspectiveProjection::new(
            field_camera.current_position.zoom,
            field_camera.tile_depth_perspective_near,
            FIELD_CAMERA_DEPTH_PERSPECTIVE_FAR,
        )),
        field_camera.current_position.transform,
        RenderLayers::none(),
        display_compositing(),
    ));
    // Field windows, helpers and fades draw with the field scene, so they show
    // exactly while the field draws, including the battle swirl's capture.
    commands.spawn((
        FieldSceneEntity::new(),
        FieldUiCamera,
        SceneCamera {
            scene: Scene::Field,
            ready: true,
        },
        frame_camera(UiPlane::Field),
    ));
}

/// Enables the field camera render layers after field assets and entities are ready.
///
/// The camera draws the field scene layer and [`FIELD_MOVIE_LAYER`]. It keeps
/// clearing the window to black during loading, but it does
/// not match field-scene entities until [`crate::FieldPhase::Ready`].
/// This prevents partially spawned models or background tiles from appearing
/// before all load-state contributors have reached their ready states.
pub(super) fn camera_enable_field_render_layer(
    mut cameras: Query<&mut RenderLayers, With<FieldModelCamera>>,
) {
    let field_layer = RenderLayers::default().with(FIELD_MOVIE_LAYER);
    for mut render_layers in cameras.iter_mut() {
        *render_layers = field_layer.clone();
    }
}
