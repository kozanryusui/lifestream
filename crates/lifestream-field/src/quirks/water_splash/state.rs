//! State types for shallow-water KAWAI effects.
//!
//! Script messages carry native KAWAI values. Runtime rendering uses the
//! active field mode to convert sprite radii into Bevy world-space quads and
//! projected tint thresholds into per-mesh source-color buffers.

use crate::camera::{FieldCamera, FIELD_LOGICAL_VIEWPORT_HEIGHT};

use bevy::prelude::*;
use lifestream_vm_field::KawaiRgbOffset;

/// Number of `sibuki` textures in the splash animation.
const WATER_SPLASH_TEXTURE_COUNT: usize = 4;
/// Number of render frames that each `sibuki` texture stays selected.
const WATER_SPLASH_TEXTURE_FRAME_TICKS: u8 = 3;
/// Default splash radius in logical viewport pixels, derived from `48 * 0.5 / 2`.
const WATER_SPLASH_RADIUS: f32 = 12.0;
/// `q_1` splash radius in logical viewport pixels, derived from `20 * 0.5 / 2`.
const WATER_SPLASH_Q_RADIUS: f32 = 5.0;
/// Rendered splash test points are lowered by `10` field units before projection.
const WATER_SPLASH_RENDER_Z_OFFSET: f32 = -10.0;
/// `del3` first branch threshold in projected depth units.
const WATER_SPLASH_DEL3_FIRST_THRESHOLD: f32 = 35.0;
/// `del3` second branch threshold in projected depth units.
const WATER_SPLASH_DEL3_SECOND_THRESHOLD: f32 = 52.0;
/// `del3` fixed projected threshold table entry.
const WATER_SPLASH_DEL3_FIXED_THRESHOLD: f32 = 40.0;
/// `del3` base scale for projected inputs below [`WATER_SPLASH_DEL3_FIRST_THRESHOLD`].
const WATER_SPLASH_DEL3_BASE_SCALE: f32 = 1.43;
/// `del3` base scale slope for projected inputs at or above [`WATER_SPLASH_DEL3_FIRST_THRESHOLD`].
const WATER_SPLASH_DEL3_BASE_SLOPE: f32 = 0.006;
/// `del3` fallback scale for projected inputs below [`WATER_SPLASH_DEL3_SECOND_THRESHOLD`].
const WATER_SPLASH_DEL3_LOW_SCALE: f32 = 1.85;
/// `del3` threshold-bias slope in projected depth units.
const WATER_SPLASH_DEL3_THRESHOLD_SLOPE: f32 = 0.002;
/// `del3` second-branch scale slope.
const WATER_SPLASH_DEL3_SECOND_SLOPE: f32 = 0.017;
/// `q_1` branch threshold in projected depth units.
const WATER_SPLASH_Q_BRANCH_THRESHOLD: f32 = 140.0;
/// `q_1` branch slope for projected inputs at or above [`WATER_SPLASH_Q_BRANCH_THRESHOLD`].
const WATER_SPLASH_Q_BRANCH_SLOPE: f32 = 0.012_258_9;
/// `q_1` baseline scale before the bias is subtracted.
const WATER_SPLASH_Q_BASE_SCALE: f32 = 1.829_2;
/// `q_1` scale bias subtracted from [`WATER_SPLASH_Q_BASE_SCALE`].
const WATER_SPLASH_Q_SCALE_BIAS: f32 = 0.2786;
/// `ujunon2` branch threshold in projected depth units.
const WATER_SPLASH_UJUNON2_THRESHOLD: f32 = -165.0;
/// `ujunon2` projected input bias used below [`WATER_SPLASH_UJUNON2_THRESHOLD`].
const WATER_SPLASH_UJUNON2_INPUT_BIAS: f32 = 286.0;
/// `ujunon2` projected input slope used below [`WATER_SPLASH_UJUNON2_THRESHOLD`].
const WATER_SPLASH_UJUNON2_INPUT_SLOPE: f32 = 0.84;
/// `ujunon2` scale offset used below [`WATER_SPLASH_UJUNON2_THRESHOLD`].
const WATER_SPLASH_UJUNON2_LOW_OFFSET: f32 = -60.0;
/// `ujunon2` branch value for projected inputs greater than [`WATER_SPLASH_UJUNON2_THRESHOLD`].
const WATER_SPLASH_UJUNON2_HIGH_SCALE: f32 = 70.0;
/// `ujunon2` multiplier applied to the branch value before the final offset.
const WATER_SPLASH_UJUNON2_CACHED_MULTIPLIER: f32 = 0.11;
/// `ujunon2` offset applied after the branch value is multiplied.
const WATER_SPLASH_UJUNON2_CACHED_OFFSET: f32 = -32.0;
/// `ujunon2` projected target multiplier.
const WATER_SPLASH_UJUNON2_TARGET_MULTIPLIER: f32 = 7.0;
/// `ujunon3` high projected input threshold.
const WATER_SPLASH_UJUNON3_HIGH_THRESHOLD: f32 = 0.0;
/// `ujunon3` low projected input threshold.
const WATER_SPLASH_UJUNON3_LOW_THRESHOLD: f32 = -229.0;
/// `ujunon3` projected Y threshold above which textured quads are skipped.
const WATER_SPLASH_UJUNON3_SKIP_Y_THRESHOLD: f32 = -1350.0;
/// `ujunon3` projected input bias for values greater than [`WATER_SPLASH_UJUNON3_LOW_THRESHOLD`] and below [`WATER_SPLASH_UJUNON3_HIGH_THRESHOLD`].
const WATER_SPLASH_UJUNON3_INPUT_BIAS: f32 = 229.0;
/// `ujunon3` projected input slope for values greater than [`WATER_SPLASH_UJUNON3_LOW_THRESHOLD`] and below [`WATER_SPLASH_UJUNON3_HIGH_THRESHOLD`].
const WATER_SPLASH_UJUNON3_MID_SLOPE: f32 = -1.121;
/// `ujunon3` projected input slope for values greater than or equal to [`WATER_SPLASH_UJUNON3_HIGH_THRESHOLD`].
const WATER_SPLASH_UJUNON3_HIGH_SLOPE: f32 = -1.11;
/// `ujunon3` branch scale offset.
const WATER_SPLASH_UJUNON3_BRANCH_OFFSET: f32 = 33.0;
/// `ujunon3` projected scale base.
const WATER_SPLASH_UJUNON3_BASE_SCALE: f32 = 200.0;
/// `ujunon3` forced scale for non-Cloud thresholds when the skip flag is clear.
const WATER_SPLASH_UJUNON3_FORCED_SCALE: f32 = 1000.0;
/// `ujunon5` projected scale multiplier.
const WATER_SPLASH_UJUNON5_SCALE_MULTIPLIER: f32 = 16.0;
/// `ujunon5` projected scale constant.
const WATER_SPLASH_UJUNON5_SCALE: f32 = 9.55;
/// Minimum field X coordinate for `q_1` splashes in native field units.
const WATER_SPLASH_Q_MIN_X: f32 = 30.0;
/// Maximum Bevy field Y coordinate for `ujunon2` splashes in field world units.
const WATER_SPLASH_UJUNON2_MAX_Y: f32 = -65.0;
/// Maximum Bevy field Y coordinate for `del3` splashes in field world units.
const WATER_SPLASH_DEL3_MAX_Y: f32 = 16.0;

/// Projected splash coordinates before perspective divide.
#[derive(Debug, Clone, Copy)]
struct WaterSplashProjectedPoint {
    /// Projected Y coordinate in field camera basis units before perspective divide.
    y: f32,
    /// Projected Z depth in field camera basis units before perspective divide.
    depth: f32,
}

/// Mode-specific projected threshold and effect gate.
#[derive(Debug, Clone, Copy)]
struct WaterSplashProjection {
    /// Projected Z depth in field camera basis units where water starts.
    target_depth: f32,
    /// Whether the field mode allows the requested water effect for this point.
    allows_effect: bool,
}

/// Per-model projected values cached during a water-effect render frame.
#[derive(Debug, Default)]
pub(super) struct FieldModelWaterSplashProjectionCache {
    /// First projected point in field camera basis units before perspective divide.
    first_origin: Option<WaterSplashProjectedPoint>,
}

/// Field-specific shallow-water splash mode.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub(super) enum FieldModelWaterSplashMode {
    /// `del3` uses the first field-specific water threshold formula.
    Del3,
    /// `q_1` (filename `qa`) uses the second field-specific water threshold formula.
    Q,
    /// `ujunon2` uses the third field-specific water threshold formula.
    Ujunon2,
    /// `ujunon3` uses the fourth field-specific water threshold formula.
    Ujunon3,
    /// `ujunon5` uses the fifth field-specific water threshold formula.
    Ujunon5,
    /// Mode 6: `blue_2` applies the underwater color formula without splash quads.
    Blue2,
}

impl FieldModelWaterSplashMode {
    /// Returns the sprite radius in logical viewport pixels for fields that emit quads.
    fn sprite_radius(&self) -> Option<f32> {
        Some(match self {
            Self::Q => WATER_SPLASH_Q_RADIUS,
            Self::Del3 | Self::Ujunon2 | Self::Ujunon3 | Self::Ujunon5 => WATER_SPLASH_RADIUS,
            Self::Blue2 => return None,
        })
    }

    /// Returns whether the field model's root position is inside the water-effect region.
    fn contains_position(&self, position: &Vec3) -> bool {
        match self {
            Self::Del3 => position.y <= WATER_SPLASH_DEL3_MAX_Y,
            Self::Q => position.x >= WATER_SPLASH_Q_MIN_X,
            Self::Ujunon2 => position.y <= WATER_SPLASH_UJUNON2_MAX_Y,
            Self::Ujunon3 | Self::Ujunon5 | Self::Blue2 => true,
        }
    }

    /// Returns the quad projected depth where a splash bone is intersected.
    fn quad_projection(
        &self,
        threshold: i16,
        frame_counter: f32,
        projected_origin: &WaterSplashProjectedPoint,
        cached_origin: &WaterSplashProjectedPoint,
    ) -> Option<WaterSplashProjection> {
        if matches!(self, Self::Blue2) {
            return None;
        }

        let projected_input = projected_origin.depth;
        let cached_input = cached_origin.depth;
        let allows_effect = self.ujunon3_allows_effect(cached_origin);
        let splash_scale = self.quad_scale(
            threshold,
            frame_counter,
            projected_input,
            cached_input,
            allows_effect,
        )?;

        self.projected_threshold(threshold, splash_scale, allows_effect)
    }

    /// Returns the tint projected threshold for a mesh vertex.
    fn tint_projection(
        &self,
        threshold: i16,
        tint_by_height: bool,
        projected_vertex: &WaterSplashProjectedPoint,
        cached_vertex: &WaterSplashProjectedPoint,
    ) -> Option<WaterSplashProjection> {
        let projected_input = self.tint_projected_input(tint_by_height, projected_vertex);
        let cached_input = self.tint_projected_input(tint_by_height, cached_vertex);
        let allows_effect = self.ujunon3_allows_effect(cached_vertex);
        let splash_scale =
            self.tint_scale(threshold, projected_input, cached_input, allows_effect)?;
        let threshold = if matches!(self, Self::Blue2) {
            1
        } else {
            threshold
        };

        self.projected_threshold(threshold, splash_scale, allows_effect)
    }

    /// Returns the selected tint formula input for a projected point.
    fn tint_projected_input(&self, tint_by_height: bool, point: &WaterSplashProjectedPoint) -> f32 {
        if matches!(self, Self::Blue2) || !tint_by_height {
            point.depth
        } else {
            point.y
        }
    }

    /// Returns the projected threshold built from the script threshold and scale.
    fn projected_threshold(
        &self,
        threshold: i16,
        splash_scale: f32,
        allows_effect: bool,
    ) -> Option<WaterSplashProjection> {
        let threshold = f32::from(threshold);
        if threshold.abs() <= f32::EPSILON {
            return None;
        }

        Some(WaterSplashProjection {
            target_depth: -(threshold * splash_scale),
            allows_effect,
        })
    }

    /// Returns the splash quad scale for a mode and projected inputs.
    fn quad_scale(
        &self,
        threshold: i16,
        frame_counter: f32,
        projected_input: f32,
        cached_input: f32,
        allows_effect: bool,
    ) -> Option<f32> {
        let threshold = f32::from(threshold);
        let abs_threshold = threshold.abs();
        if abs_threshold <= f32::EPSILON {
            return None;
        }

        Some(match self {
            Self::Del3 => del3_scale(threshold, projected_input, cached_input, abs_threshold),
            Self::Q => q_scale(cached_input),
            Self::Ujunon2 => ujunon2_scale(cached_input, abs_threshold),
            Self::Ujunon3 => {
                ujunon3_quad_scale(threshold, frame_counter, cached_input, allows_effect)
            }
            Self::Ujunon5 => ujunon5_scale(abs_threshold),
            Self::Blue2 => return None,
        })
    }

    /// Returns the tint scale for a mode and projected inputs.
    fn tint_scale(
        &self,
        threshold: i16,
        projected_input: f32,
        cached_input: f32,
        allows_effect: bool,
    ) -> Option<f32> {
        let threshold = f32::from(threshold);
        let abs_threshold = threshold.abs();
        if !matches!(self, Self::Blue2) && abs_threshold <= f32::EPSILON {
            return None;
        }

        Some(match self {
            Self::Del3 => del3_scale(threshold, projected_input, cached_input, abs_threshold),
            Self::Q => q_scale(cached_input),
            Self::Ujunon2 => ujunon2_scale(cached_input, abs_threshold),
            Self::Ujunon3 => ujunon3_tint_scale(threshold, cached_input, allows_effect),
            Self::Ujunon5 => ujunon5_scale(abs_threshold),
            Self::Blue2 => -543.0,
        })
    }

    /// Returns whether `ujunon3` allows the water effect for the cached projected point.
    fn ujunon3_allows_effect(&self, cached_point: &WaterSplashProjectedPoint) -> bool {
        !matches!(self, Self::Ujunon3) || cached_point.y <= WATER_SPLASH_UJUNON3_SKIP_Y_THRESHOLD
    }

    /// Returns the camera-facing translation offset for this mode's quad anchor.
    fn quad_anchor_offset(&self, camera_rotation: Quat, size: f32) -> Vec3 {
        match self {
            Self::Q => -(camera_rotation * Vec3::Y) * (size * 0.5),
            Self::Del3 | Self::Ujunon2 | Self::Ujunon3 | Self::Ujunon5 | Self::Blue2 => Vec3::ZERO,
        }
    }

    /// Returns projected splash coordinates for a rendered point.
    fn projected_point(
        &self,
        point: &Vec3,
        field_camera: &FieldCamera,
    ) -> Option<WaterSplashProjectedPoint> {
        let render_point = *point + Vec3::Z * WATER_SPLASH_RENDER_Z_OFFSET;
        let render_matrix_y = render_point.dot(-field_camera.current_position.up)
            + field_camera.current_position.native_position.y;
        let render_matrix_z = render_point.dot(field_camera.current_position.forward)
            + field_camera.current_position.native_position.z;
        let depth = match self {
            Self::Q | Self::Del3 | Self::Blue2 => render_matrix_y,
            Self::Ujunon2 | Self::Ujunon3 | Self::Ujunon5 => -render_matrix_y,
        };

        Some(WaterSplashProjectedPoint {
            y: -render_matrix_z,
            depth,
        })
    }
}

/// Returns `del3`'s projected scale from the current and cached projected inputs.
fn del3_scale(threshold: f32, projected_input: f32, cached_input: f32, abs_threshold: f32) -> f32 {
    let base = if cached_input >= WATER_SPLASH_DEL3_FIRST_THRESHOLD {
        (cached_input - WATER_SPLASH_DEL3_FIRST_THRESHOLD) * WATER_SPLASH_DEL3_BASE_SLOPE
            + WATER_SPLASH_DEL3_BASE_SCALE
    } else {
        WATER_SPLASH_DEL3_BASE_SCALE
    };
    let scale = if projected_input >= WATER_SPLASH_DEL3_SECOND_THRESHOLD {
        (projected_input - WATER_SPLASH_DEL3_SECOND_THRESHOLD) * WATER_SPLASH_DEL3_SECOND_SLOPE
            + base
    } else {
        WATER_SPLASH_DEL3_LOW_SCALE
    };

    (threshold + WATER_SPLASH_DEL3_FIXED_THRESHOLD) * WATER_SPLASH_DEL3_THRESHOLD_SLOPE
        + (WATER_SPLASH_DEL3_FIXED_THRESHOLD * scale) / abs_threshold
}

/// Returns `q_1`'s projected scale from the cached projected input.
fn q_scale(cached_input: f32) -> f32 {
    let branch_value = if cached_input >= WATER_SPLASH_Q_BRANCH_THRESHOLD {
        (cached_input - WATER_SPLASH_Q_BRANCH_THRESHOLD) * WATER_SPLASH_Q_BRANCH_SLOPE
            + WATER_SPLASH_Q_BASE_SCALE
    } else {
        WATER_SPLASH_Q_BASE_SCALE
    };
    branch_value - WATER_SPLASH_Q_SCALE_BIAS
}

/// Returns `ujunon2`'s projected scale from the cached projected input.
fn ujunon2_scale(cached_input: f32, abs_threshold: f32) -> f32 {
    let branch_value = if cached_input <= WATER_SPLASH_UJUNON2_THRESHOLD {
        (cached_input + WATER_SPLASH_UJUNON2_INPUT_BIAS) * WATER_SPLASH_UJUNON2_INPUT_SLOPE
            + WATER_SPLASH_UJUNON2_LOW_OFFSET
    } else {
        WATER_SPLASH_UJUNON2_HIGH_SCALE
    };
    (WATER_SPLASH_UJUNON2_TARGET_MULTIPLIER
        * (branch_value * WATER_SPLASH_UJUNON2_CACHED_MULTIPLIER
            + WATER_SPLASH_UJUNON2_CACHED_OFFSET))
        / abs_threshold
}

/// Returns `ujunon3`'s cached branch value from the cached projected input.
fn ujunon3_branch_value(cached_input: f32) -> f32 {
    if cached_input >= WATER_SPLASH_UJUNON3_HIGH_THRESHOLD {
        cached_input * WATER_SPLASH_UJUNON3_HIGH_SLOPE
    } else if cached_input > WATER_SPLASH_UJUNON3_LOW_THRESHOLD {
        (cached_input + WATER_SPLASH_UJUNON3_INPUT_BIAS) * WATER_SPLASH_UJUNON3_MID_SLOPE
            + WATER_SPLASH_UJUNON3_BRANCH_OFFSET
    } else {
        WATER_SPLASH_UJUNON3_BRANCH_OFFSET
    }
}

/// Returns `ujunon3`'s splash quad scale from the cached projected input.
fn ujunon3_quad_scale(
    threshold: f32,
    frame_counter: f32,
    cached_input: f32,
    allows_effect: bool,
) -> f32 {
    if threshold != 1.0 && allows_effect {
        WATER_SPLASH_UJUNON3_FORCED_SCALE
    } else {
        frame_counter + WATER_SPLASH_UJUNON3_BASE_SCALE + ujunon3_branch_value(cached_input)
    }
}

/// Returns `ujunon3`'s tint scale from the cached projected input.
fn ujunon3_tint_scale(threshold: f32, cached_input: f32, allows_effect: bool) -> f32 {
    if threshold != 1.0 && allows_effect {
        WATER_SPLASH_UJUNON3_FORCED_SCALE
    } else {
        WATER_SPLASH_UJUNON3_BASE_SCALE + ujunon3_branch_value(cached_input)
    }
}

/// Returns `ujunon5`'s projected scale.
fn ujunon5_scale(abs_threshold: f32) -> f32 {
    WATER_SPLASH_UJUNON5_SCALE_MULTIPLIER * WATER_SPLASH_UJUNON5_SCALE / abs_threshold
}

/// Marks a renderable field-model joint that can emit shallow-water splash quads.
#[derive(Component, Debug, Clone, Copy)]
pub(crate) struct FieldModelWaterSplashEmitter {
    /// HRC bone length in source field-model units before the model root scale is applied.
    pub(crate) bone_length: f32,
}

/// Selects how generated shallow-water colors enter the field-model color pipeline.
///
/// [`super::field_model_update_water_splashes`] stores this value in each
/// rendered mesh's lighting state. Field-model lighting consumes it in the same
/// render frame and treats the generated display-space byte colors according to
/// the selected path.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub(crate) enum FieldModelWaterSplashColorPath {
    /// Generated colors are source colors in display-space RGBA byte units for standard lighting.
    LitSource,
    /// Generated colors are final active colors in display-space RGBA byte units.
    FinalUnlit,
}

/// Active shallow-water splash state stored on a field-model root.
#[derive(Component, Debug)]
pub(super) struct FieldModelWaterSplash {
    /// Field-specific splash mode selected by the loaded field name.
    mode: FieldModelWaterSplashMode,
    /// Signed setup threshold in source field units.
    threshold: i16,
    /// Signed RGB tint offsets applied to source colors below the projected water threshold.
    tint: KawaiRgbOffset,
    /// Tints by projected height instead of projected depth.
    tint_by_height: bool,
    /// Current `sibuki` material index.
    pub(super) texture_index: usize,
    /// Render-frame counter within the current texture.
    texture_tick: u8,
    /// Bevy entities that draw the visible splash quads for eligible renderable joints.
    pub(super) quad_entities: Vec<Entity>,
}

impl FieldModelWaterSplash {
    /// Builds active splash state from a setup command.
    pub(super) fn new(
        mode: FieldModelWaterSplashMode,
        threshold: i16,
        tint: KawaiRgbOffset,
        tint_by_height: bool,
    ) -> Self {
        Self {
            mode,
            threshold,
            tint,
            tint_by_height,
            texture_index: 0,
            texture_tick: 0,
            quad_entities: Vec::new(),
        }
    }

    /// Advances the `sibuki1..4` texture sequence by a render frame.
    pub(super) fn advance_texture(&mut self) {
        self.texture_tick = self.texture_tick.saturating_add(1);
        if self.texture_tick < WATER_SPLASH_TEXTURE_FRAME_TICKS {
            return;
        }
        self.texture_tick = 0;
        self.texture_index = (self.texture_index + 1) % WATER_SPLASH_TEXTURE_COUNT;
    }

    /// Returns the Bevy world-space sprite edge length when the mode emits a quad.
    pub(super) fn world_size(&self, field_camera: &FieldCamera, position: &Vec3) -> Option<f32> {
        let logical_edge = self.mode.sprite_radius()? * 2.0;
        let camera_forward = field_camera.current_position.forward.try_normalize()?;
        let depth = (*position - field_camera.current_position.position)
            .dot(camera_forward)
            .abs()
            .max(1.0);
        let half_fov_tangent = (field_camera.current_position.fov / 2.0).tan();
        if !half_fov_tangent.is_finite() || half_fov_tangent <= 0.0 {
            return None;
        }
        let viewport_height_world = depth * 2.0 * half_fov_tangent;
        Some(logical_edge * viewport_height_world / FIELD_LOGICAL_VIEWPORT_HEIGHT)
    }

    /// Returns whether the current field position can apply the water effect.
    pub(super) fn contains_position(&self, position: &Vec3) -> bool {
        self.mode.contains_position(position)
    }

    /// Returns the render-frame counter used by mode formulas that vary with time.
    fn frame_counter(&self) -> f32 {
        self.texture_index as f32 * f32::from(WATER_SPLASH_TEXTURE_FRAME_TICKS)
            + f32::from(self.texture_tick)
    }

    /// Returns whether a world-space vertex is below the projected tint threshold.
    pub(super) fn tints_point(
        &self,
        point: &Vec3,
        field_camera: &FieldCamera,
        projection_cache: &mut FieldModelWaterSplashProjectionCache,
    ) -> bool {
        let Some(projected) = self.mode.projected_point(point, field_camera) else {
            return false;
        };
        let cached = projection_cache.first_origin.get_or_insert(projected);
        let Some(projection) =
            self.mode
                .tint_projection(self.threshold, self.tint_by_height, &projected, cached)
        else {
            return false;
        };
        let projected_input = self
            .mode
            .tint_projected_input(self.tint_by_height, &projected);
        projection.allows_effect && projected_input > projection.target_depth
    }

    /// Returns the source color after applying this splash tint.
    ///
    /// `model_vertex` is the vertex's index in the model's vertex order. Mode
    /// 6 adds `0x1e` to the blue offset once per model vertex before the
    /// threshold test, so vertex `n` gets `blue + 0x1e * (n + 1)`, which wraps
    /// as a 16-bit value. Field `blue_2`: Cloud's vertices from the ninth
    /// onward reach full blue.
    pub(super) fn tinted_color(&self, source_color: &[u8; 4], model_vertex: usize) -> [u8; 4] {
        let blue = if matches!(self.mode, FieldModelWaterSplashMode::Blue2) {
            let steps = (model_vertex as i64 + 1) * 0x1e;
            (i64::from(self.tint.blue) + steps) as i16
        } else {
            self.tint.blue
        };

        [
            tint_color_channel(source_color[0], self.tint.red),
            tint_color_channel(source_color[1], self.tint.green),
            tint_color_channel(source_color[2], blue),
            source_color[3],
        ]
    }

    /// Returns the color path for a generated mesh tint buffer.
    ///
    /// `del3` uses the first color in the active render range as a guard for
    /// lighting. If that color changes, the generated display-space colors are
    /// final active colors for the whole mesh range.
    pub(super) fn color_path(
        &self,
        source_colors: &[[u8; 4]],
        tinted_colors: &[[u8; 4]],
        has_tint: bool,
    ) -> Option<FieldModelWaterSplashColorPath> {
        if !has_tint {
            return None;
        }
        if !matches!(self.mode, FieldModelWaterSplashMode::Del3) {
            return Some(FieldModelWaterSplashColorPath::LitSource);
        }

        let source_first = source_colors.first()?;
        let tinted_first = tinted_colors.first()?;
        if source_first == tinted_first {
            None
        } else {
            Some(FieldModelWaterSplashColorPath::FinalUnlit)
        }
    }
}

/// Adds a signed tint offset to a display-byte color channel.
fn tint_color_channel(source: u8, offset: i16) -> u8 {
    let value = i16::from(source).saturating_add(offset);
    value.clamp(0, 255) as u8
}

/// Builds the camera-facing splash quad transform for a renderable joint in Bevy world space.
pub(super) fn water_splash_emitter_transform(
    model_transform: &GlobalTransform,
    emitter_transform: &GlobalTransform,
    emitter: &FieldModelWaterSplashEmitter,
    camera_transform: &GlobalTransform,
    field_camera: &FieldCamera,
    splash: &FieldModelWaterSplash,
    projection_cache: &mut FieldModelWaterSplashProjectionCache,
) -> Option<Transform> {
    let (_, camera_rotation, _) = camera_transform.to_scale_rotation_translation();
    let (_, _, model_translation) = model_transform.to_scale_rotation_translation();
    if !splash.contains_position(&model_translation) {
        return None;
    }
    let transform = emitter_transform.compute_transform();
    let bone_length = emitter.bone_length + 1.0;
    let bone_delta = transform.rotation * Vec3::new(0.0, -bone_length * transform.scale.y, 0.0);
    let splash_position = water_splash_bone_depth_intersection(
        transform.translation,
        transform.translation + bone_delta,
        field_camera,
        splash,
        projection_cache,
    )?;
    let size = splash.world_size(field_camera, &splash_position)?;
    Some(Transform {
        translation: splash_position
            + splash.mode.quad_anchor_offset(camera_rotation, size)
            + Vec3::Z * 0.5,
        rotation: camera_rotation,
        scale: Vec3::splat(size),
    })
}

/// Returns the point where a renderable bone crosses the projected splash depth.
fn water_splash_bone_depth_intersection(
    start: Vec3,
    end: Vec3,
    field_camera: &FieldCamera,
    splash: &FieldModelWaterSplash,
    projection_cache: &mut FieldModelWaterSplashProjectionCache,
) -> Option<Vec3> {
    let origin = splash.mode.projected_point(&start, field_camera)?;
    let probe = splash.mode.projected_point(&end, field_camera)?;
    let cached_origin = projection_cache.first_origin.get_or_insert(origin);
    let projection = splash.mode.quad_projection(
        splash.threshold,
        splash.frame_counter(),
        &origin,
        cached_origin,
    )?;
    if !projection.allows_effect || origin.depth <= projection.target_depth {
        return None;
    }
    let depth_delta = probe.depth - origin.depth;
    if depth_delta.abs() <= f32::EPSILON {
        return None;
    }
    let t = (projection.target_depth - origin.depth) / depth_delta;
    if !(0.0..=1.0).contains(&t) {
        return None;
    }
    Some(start.lerp(end, t))
}
