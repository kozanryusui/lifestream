//! Rain-line field effect runtime.
//!
//! Script-visible memory toggles the rain bit used by field `"midgal"` and
//! writes [`QuirkCommand::SetRainLinesEnabled`]. This module owns the fade level,
//! rain-line lifetimes, spawn positions around the player-controlled field
//! entity, and the generated translucent mesh.
//!
//! # Wide views
//!
//! The original spawns the lines in a square of `0x600` field units around
//! the player, which covers the `320` column view. A wider view stretches the
//! square along the camera's screen X direction by `view width / 320` and
//! raises the line budget by the same factor, so the rain covers the whole
//! view at the original density.

use crate::vm::FieldScript;
use crate::FieldUpdate;
use crate::{
    camera::{position::FieldCameraWindow, FieldCamera, FieldModelCamera},
    entity::FieldEntity,
    field_running, FieldPhase, FieldSceneEntity,
};
use lifestream_app::game::{GameMemory, GameRandom};
use lifestream_render::model::UnlitMaterial;

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use lifestream_vm_field::QuirkCommand;
use rand::{rngs::SmallRng, RngExt};

/// Seconds needed for rain density to move between empty and full.
const RAIN_FADE_SECONDS: f32 = 255.0 / 30.0;

/// Seconds one spawned rain line stays visible.
const RAIN_LINE_LIFETIME_SECONDS: f32 = 8.0 / 30.0;

/// Maximum active line budget reached by `0xff >> 2`.
const RAIN_MAX_ACTIVE_LINES: usize = 63;

/// Spawn half-width around the player in field world units.
const RAIN_SPAWN_HALF_WIDTH: f32 = 1536.0;

/// Spawn range multiplier applied to a random byte in field world units.
const RAIN_RANDOM_OFFSET_SCALE: f32 = 12.0;

/// Base Z offset from the player position in field world units.
const RAIN_BASE_Z_OFFSET: f32 = 768.0;

/// Per-phase Z step in field world units.
const RAIN_Z_STEP: f32 = 128.0;

/// Endpoint spacing for one rain segment in field world units.
const RAIN_SEGMENT_Z_LENGTH: f32 = 256.0;

/// Initial countdown phase used by newly visible rain lines.
const RAIN_INITIAL_PHASE: f32 = 7.0;

/// Display color from `0x80404040`.
const RAIN_COLOR: Color = Color::srgba(64.0 / 255.0, 64.0 / 255.0, 64.0 / 255.0, 128.0 / 255.0);

/// Normalized primitive depth `0.01` converted to the field depth scale.
const RAIN_PRIMITIVE_DEPTH: f32 = 0.01 * 4096.0;

/// Runtime state for the field rain-line effect.
#[derive(Resource)]
struct FieldRainLines {
    /// Target state from the latest [`QuirkCommand::SetRainLinesEnabled`].
    enabled: bool,
    /// Density level in the normalized range `0.0..=1.0`.
    fade_level: f32,
    /// Active rain lines that still have lifetime remaining.
    lines: Vec<FieldRainLine>,
    /// Mesh entity that renders all active rain lines.
    mesh_entity: Entity,
    /// Mesh asset updated from [`FieldRainLines::lines`] each render frame.
    mesh: Handle<Mesh>,
}

impl FieldRainLines {
    /// Moves the density level toward the current target by elapsed seconds.
    fn advance_fade_level(&mut self, delta_seconds: f32) {
        let delta = delta_seconds / RAIN_FADE_SECONDS;
        if self.enabled {
            self.fade_level = (self.fade_level + delta).min(1.0);
        } else {
            self.fade_level = (self.fade_level - delta).max(0.0);
        }
    }

    /// Advances active rain-line lifetimes and removes expired lines.
    fn advance_lines(&mut self, delta_seconds: f32) {
        for line in self.lines.iter_mut() {
            line.advance(delta_seconds);
        }
        self.lines.retain(|line| !line.expired());
    }

    /// Spawns visible rain lines around a field-world anchor until the budget is filled.
    ///
    /// Spawn offsets around the anchor draw from `rng`. `direction` is the unit
    /// field X/Y direction of the screen X axis; offsets along it scale by
    /// `stretch`, which is 1 for the original view.
    fn spawn_missing_lines(
        &mut self,
        player_position: Vec3,
        allowed_lines: usize,
        direction: Vec2,
        stretch: f32,
        rng: &mut SmallRng,
    ) {
        while self.lines.len() < allowed_lines {
            let random_x = rng.random_range(0.0..=255.0);
            let random_y = rng.random_range(0.0..=255.0);
            let offset = Vec2::new(
                -RAIN_SPAWN_HALF_WIDTH + random_x * RAIN_RANDOM_OFFSET_SCALE,
                -RAIN_SPAWN_HALF_WIDTH + random_y * RAIN_RANDOM_OFFSET_SCALE,
            );
            let offset = offset + direction * offset.dot(direction) * (stretch - 1.0);
            let base_position = Vec3::new(
                player_position.x + offset.x,
                player_position.y + offset.y,
                player_position.z - RAIN_BASE_Z_OFFSET,
            );
            self.lines.push(FieldRainLine::new(base_position));
        }
    }
}

/// A visible rain segment with fixed XY and animated Z endpoints.
struct FieldRainLine {
    /// Base position in field world units captured when the line spawns.
    base_position: Vec3,
    /// Elapsed lifetime in seconds since the line spawned.
    age_seconds: f32,
}

impl FieldRainLine {
    /// Creates a line at the field-space spawn position.
    fn new(base_position: Vec3) -> Self {
        Self {
            base_position,
            age_seconds: 0.0,
        }
    }

    /// Advances the line lifetime by elapsed seconds.
    fn advance(&mut self, delta_seconds: f32) {
        self.age_seconds += delta_seconds;
    }

    /// Returns whether the line should stop rendering.
    fn expired(&self) -> bool {
        self.age_seconds >= RAIN_LINE_LIFETIME_SECONDS
    }

    /// Returns the current endpoint pair in field world units.
    fn endpoints(&self) -> (Vec3, Vec3) {
        let progress = (self.age_seconds / RAIN_LINE_LIFETIME_SECONDS).clamp(0.0, 1.0);
        let phase = (1.0 - progress) * RAIN_INITIAL_PHASE;
        let current_z = self.base_position.z + phase * RAIN_Z_STEP;
        let current = Vec3::new(self.base_position.x, self.base_position.y, current_z);
        let previous = Vec3::new(
            self.base_position.x,
            self.base_position.y,
            current_z + RAIN_SEGMENT_Z_LENGTH,
        );
        (previous, current)
    }
}

/// Registers rain-line messages, state reset, duration update, and mesh upload systems.
pub(crate) fn plugin(app: &mut App) {
    app.add_systems(OnEnter(FieldPhase::Ready), rain_lines_reset)
        .add_systems(
            FieldUpdate,
            (rain_lines_apply_messages, rain_lines_update)
                .chain()
                .run_if(field_running),
        );
}

/// Recreates the rain-line mesh state when a field reaches [`FieldPhase::Ready`].
///
/// The target state starts from the rain bit in script memory, because the
/// original checks that bit on every frame: a field entered with the bit set
/// rains without a further script write.
fn rain_lines_reset(
    mut commands: Commands,
    memory: Res<GameMemory>,
    old_state: Option<Res<FieldRainLines>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<UnlitMaterial>>,
    field_camera_entity: Query<Entity, With<FieldModelCamera>>,
) {
    if let Some(old_state) = old_state {
        commands.entity(old_state.mesh_entity).try_despawn();
    }

    let mesh = meshes.add(empty_rain_mesh());
    let material = materials.add(UnlitMaterial {
        base_color: RAIN_COLOR,
        alpha_mode: AlphaMode::Blend,
        double_sided: true,
        ..default()
    });
    let mesh_entity = commands
        .spawn((
            FieldSceneEntity::new(),
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material),
            NoFrustumCulling,
            Visibility::Hidden,
        ))
        .id();
    if let Some(camera_entity) = field_camera_entity.iter().next() {
        commands.entity(camera_entity).add_child(mesh_entity);
    }

    commands.insert_resource(FieldRainLines {
        enabled: memory.memory.rain_lines_enabled(),
        fade_level: 0.0,
        lines: Vec::with_capacity(RAIN_MAX_ACTIVE_LINES),
        mesh_entity,
        mesh,
    });
}

/// Applies routed rain enable messages during [`Update`] before rain geometry changes.
fn rain_lines_apply_messages(
    mut messages: MessageReader<FieldScript<QuirkCommand>>,
    mut rain: ResMut<FieldRainLines>,
) {
    for enabled in messages.read().map(|FieldScript(command)| match command {
        QuirkCommand::SetRainLinesEnabled { enabled } => *enabled,
    }) {
        rain.enabled = enabled;
    }
}

/// Advances rain density, line lifetimes, spawn budget, and mesh geometry during [`Update`].
fn rain_lines_update(
    time: Res<Time>,
    mut rain: ResMut<FieldRainLines>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut visibility: Query<&mut Visibility>,
    players: Query<(&FieldEntity, &Transform)>,
    field_camera: Res<FieldCamera>,
    camera_window: Res<FieldCameraWindow>,
    mut random: ResMut<GameRandom>,
) {
    let delta_seconds = time.delta().as_secs_f32();
    rain.advance_fade_level(delta_seconds);
    rain.advance_lines(delta_seconds);

    // The visible window in logical field pixels contains the 320 column view.
    let stretch = (camera_window.view.width() / 320.0).max(1.0);
    let allowed_lines =
        (rain.fade_level.clamp(0.0, 1.0) * RAIN_MAX_ACTIVE_LINES as f32 * stretch).floor() as usize;
    if rain.lines.len() < allowed_lines {
        let controlled_player = players
            .iter()
            .find(|(field_entity, _)| field_entity.player_controlled);
        let fallback_player = players
            .iter()
            .min_by(|(left, _), (right, _)| left.entity_index.cmp(&right.entity_index));
        if let Some((_, player_transform)) = controlled_player.or(fallback_player) {
            let anchor = player_transform.translation;
            // The screen X axis in field X/Y follows from the render-viewport X
            // change of a step along each field axis.
            let screen_x = |step: Vec3| {
                field_camera.world_to_field_render_viewport(anchor + step).x
                    - field_camera.world_to_field_render_viewport(anchor).x
            };
            let direction = Vec2::new(
                screen_x(Vec3::X * RAIN_SPAWN_HALF_WIDTH),
                screen_x(Vec3::Y * RAIN_SPAWN_HALF_WIDTH),
            )
            .try_normalize()
            .unwrap_or(Vec2::X);
            rain.spawn_missing_lines(anchor, allowed_lines, direction, stretch, &mut random.rng);
        }
    }

    let Some(mut mesh) = meshes.get_mut(&rain.mesh) else {
        return;
    };
    *mesh = rain_mesh_for_lines(&rain.lines, &field_camera);

    if let Ok(mut mesh_visibility) = visibility.get_mut(rain.mesh_entity) {
        *mesh_visibility = if rain.lines.is_empty() {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }
}

/// Builds an empty rain-line mesh.
fn empty_rain_mesh() -> Mesh {
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, Vec::<[f32; 3]>::new())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, Vec::<[f32; 3]>::new())
        .with_inserted_indices(Indices::U32(Vec::new()))
}

/// Builds the rain-line mesh for the active field camera.
fn rain_mesh_for_lines(lines: &[FieldRainLine], field_camera: &FieldCamera) -> Mesh {
    let mut positions = Vec::<[f32; 3]>::with_capacity(lines.len() * 4);
    let mut normals = Vec::<[f32; 3]>::with_capacity(lines.len() * 4);
    let mut indices = Vec::<u32>::with_capacity(lines.len() * 6);

    for line in lines.iter() {
        let Ok(base_index) = u32::try_from(positions.len()) else {
            break;
        };
        let (previous, current) = line.endpoints();
        // Render-viewport pixels grow downward; the camera-local plane grows
        // upward, so Y flips before the points scale onto it.
        let previous_screen =
            field_camera.world_to_field_render_viewport(previous) * Vec2::new(1.0, -1.0);
        let current_screen =
            field_camera.world_to_field_render_viewport(current) * Vec2::new(1.0, -1.0);

        positions.push(
            field_camera
                .scale_2d_point(previous_screen.x, previous_screen.y, RAIN_PRIMITIVE_DEPTH)
                .to_array(),
        );
        positions.push(
            field_camera
                .scale_2d_point(current_screen.x, current_screen.y, RAIN_PRIMITIVE_DEPTH)
                .to_array(),
        );
        positions.push(
            field_camera
                .scale_2d_point(
                    previous_screen.x + 1.0,
                    previous_screen.y,
                    RAIN_PRIMITIVE_DEPTH,
                )
                .to_array(),
        );
        positions.push(
            field_camera
                .scale_2d_point(
                    current_screen.x + 1.0,
                    current_screen.y,
                    RAIN_PRIMITIVE_DEPTH,
                )
                .to_array(),
        );
        normals.extend_from_slice(&[[0.0, 0.0, 1.0]; 4]);
        indices.extend_from_slice(&[
            base_index,
            base_index + 1,
            base_index + 2,
            base_index + 2,
            base_index + 1,
            base_index + 3,
        ]);
    }

    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_indices(Indices::U32(indices))
}
