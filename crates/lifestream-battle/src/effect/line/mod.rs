//! Ages line segment pools and presents them at a constant pixel width.
//!
//! Effect operations spawn a [`LinePool`] beneath the invocation owner. On each
//! battle frame [`advance`] ages the pool, follows a live origin and moves
//! seeking segments toward it. [`present`] interpolates the previous and current
//! endpoints and writes screen-width quads. Parent removal cancels the pool; the
//! pool despawns after its last segment retires.

mod geometry;

use crate::effect::runtime::result::LastSample;
use crate::{
    actor::ModelPoints,
    clock::BattleTime,
    effect::{
        position::PositionBinding,
        recipe::{LineBlend, LinePath, LineRecipe, LineSeek},
    },
    presentation::action::PlaybackFault,
    turn::clock::TimerHolds,
};
use lifestream_render::layer::SceneLayer;
use lifestream_render::model::{ModelLightingMode, ModelMaterial};

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::{NoFrustumCulling, RenderLayers},
    mesh::PrimitiveTopology,
    prelude::*,
};
use log::error;

/// Supplies the birth-bound origin of a pool's endpoints.
pub(crate) enum LineOrigin {
    /// Offsets endpoints from a fixed or followed position.
    Anchor {
        /// Birth-bound source; fixed bindings keep their birth sample.
        binding: PositionBinding,
        /// Birth-captured unit rotation from offset axes to Bevy world axes.
        rotation: Quat,
        /// Whether offsets use the rendered camera's axes instead of `rotation`.
        facing: bool,
        /// Controller-owned origin of the previous battle frame in Bevy world units.
        previous: Vec3,
        /// Controller-owned origin of the current battle frame in Bevy world units.
        current: Vec3,
    },
    /// Places endpoints along a span between birth-captured positions.
    Span {
        /// Birth-captured span start in Bevy world units.
        from: Vec3,
        /// Birth-captured span end in Bevy world units.
        to: Vec3,
    },
}

impl LineOrigin {
    /// Returns the current origin position and the offset rotation of an anchored pool.
    fn anchor(&self) -> Option<(Vec3, Quat)> {
        match self {
            Self::Anchor {
                current, rotation, ..
            } => Some((*current, *rotation)),
            Self::Span { .. } => None,
        }
    }
}

/// Holds a seeking segment's world head and drawn endpoints.
struct SeekState {
    /// World head position in Bevy world units for the current battle frame.
    head: Vec3,
    /// Head distance to the target at the latest draw, in Bevy world units.
    distance: f32,
    /// World endpoints and colors of the previous battle frame.
    previous: [(Vec3, Vec3); 2],
    /// World endpoints and colors of the current battle frame.
    current: [(Vec3, Vec3); 2],
    /// Whether the segment stopped drawing.
    retired: bool,
}

impl SeekState {
    /// Starts a segment at its first draw with the target at `target`.
    fn new(seek: &LineSeek, target: Vec3, rotation: Quat) -> Option<Self> {
        let step = seek.steps.first()?;
        let head = target + rotation * seek.start;
        let current = endpoints(head, target, step.length, &step.colors);
        Some(Self {
            head,
            distance: f32::INFINITY,
            previous: current,
            current,
            retired: false,
        })
    }

    /// Retires or moves the head after drawing frame `index - 1` and computes frame `index`.
    ///
    /// `drawn` is the target of the drawn frame; `target` is the target of frame `index`.
    fn advance(&mut self, seek: &LineSeek, index: usize, drawn: Vec3, target: Vec3) {
        let last = index.checked_sub(1).and_then(|drawn| seek.steps.get(drawn));
        let (Some(last), Some(step)) = (last, seek.steps.get(index)) else {
            self.retired = true;
            return;
        };
        let distance = drawn.distance(self.head);
        if distance < seek.stop || distance > self.distance {
            self.retired = true;
            return;
        }
        self.distance = distance;
        self.head += (drawn - self.head).normalize_or_zero() * last.speed;
        self.previous = self.current;
        self.current = endpoints(self.head, target, step.length, &step.colors);
    }
}

/// Returns the head and tail of a seeking segment whose tail points away from `target`.
fn endpoints(head: Vec3, target: Vec3, length: f32, colors: &[Vec3; 2]) -> [(Vec3, Vec3); 2] {
    let direction = (target - head).normalize_or_zero();
    [(head, colors[0]), (head - direction * length, colors[1])]
}

/// Draws a finite pool of line segments until its last segment retires.
///
/// [`spawn`] creates it beneath the effect owner. [`advance`] owns `age`, the
/// origin and the seeking state; [`present`] writes the mesh. The age pauses
/// with the battle scene.
#[derive(Component)]
pub(crate) struct LinePool {
    /// Scene-owned root supplying pause and cancellation state.
    root: Entity,
    /// Birth-bound origin of the endpoints.
    origin: LineOrigin,
    /// Behavior-owned segments, width, blend and depth policy.
    recipe: LineRecipe,
    /// Controller-owned seeking state for each segment; absent for sampled or unborn segments.
    seeks: Vec<Option<SeekState>>,
    /// Controller-owned age in battle frames, zero at birth.
    age: u16,
}

/// Starts a bound line pool that draws from the next render.
///
/// Callers supply a checked recipe. The controller owns its mesh and material
/// handles, which expire with parent cancellation.
pub(crate) fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ModelMaterial>,
    root: Entity,
    owner: Entity,
    recipe: LineRecipe,
    origin: LineOrigin,
) {
    let alpha = match &recipe.blend {
        LineBlend::Additive => AlphaMode::Add,
        LineBlend::Opaque => AlphaMode::Opaque,
    };
    let mut material = ModelMaterial::new(alpha, 1.0, 0.0, None);
    material.depth = recipe.depth;
    material.set_lighting_mode(ModelLightingMode::Unlit);
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all());
    let seeks = recipe
        .segments
        .iter()
        .map(|segment| match (&segment.path, origin.anchor()) {
            (LinePath::Seek(seek), Some((target, rotation))) if segment.delay == 0 => {
                SeekState::new(seek, target, rotation)
            }
            _ => None,
        })
        .collect();
    commands.spawn((
        LinePool {
            root,
            origin,
            recipe,
            seeks,
            age: 0,
        },
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(materials.add(material)),
        Transform::IDENTITY,
        Visibility::Hidden,
        // World-space vertices change on each render, so a birth-time bound cannot cull this mesh.
        NoFrustumCulling,
        RenderLayers::layer(SceneLayer::Battle.id()),
        ChildOf(owner),
    ));
}

/// Ages line pools on battle frames after actor publication and before effect births.
///
/// Pause and pending action cancellation hold the age. Followed origins sample
/// their source on each unpaused battle frame before seeking segments move. A
/// missing source logs and removes the pool so effect completion can continue.
pub(crate) fn advance(
    mut commands: Commands,
    roots: Query<(Option<&TimerHolds>, Option<&PlaybackFault>)>,
    actors: Query<&ModelPoints>,
    mut pools: Query<(Entity, &mut LinePool)>,
) {
    for (entity, mut pool) in &mut pools {
        let Ok((holds, fault)) = roots.get(pool.root) else {
            commands.entity(entity).despawn();
            continue;
        };
        if fault.is_some() || holds.is_some_and(|holds| holds.paused) {
            continue;
        }
        pool.age = pool.age.saturating_add(1);
        let age = pool.age;
        if let LineOrigin::Anchor {
            binding,
            previous,
            current,
            ..
        } = &mut pool.origin
        {
            match binding.sample(usize::from(age), &actors) {
                Ok(sample) => {
                    *previous = *current;
                    *current = sample;
                }
                Err(error) => {
                    error!("Battle line pool aborted: {error:#}");
                    commands.entity(entity).despawn();
                    continue;
                }
            }
        }
        let pool = &mut *pool;
        let (drawn, target, rotation) = match &pool.origin {
            LineOrigin::Anchor {
                previous,
                current,
                rotation,
                ..
            } => (*previous, *current, *rotation),
            LineOrigin::Span { .. } => (Vec3::ZERO, Vec3::ZERO, Quat::IDENTITY),
        };
        let mut finished = true;
        for (segment, state) in pool.recipe.segments.iter().zip(pool.seeks.iter_mut()) {
            let index = age.checked_sub(segment.delay).map(usize::from);
            if let (LinePath::Seek(seek), Some(index)) = (&segment.path, index) {
                match state {
                    None if index == 0 => *state = SeekState::new(seek, target, rotation),
                    Some(state) if !state.retired && index < seek.steps.len() => {
                        state.advance(seek, index, drawn, target)
                    }
                    _ => {}
                }
            }
            let retired = state.as_ref().is_some_and(|state| state.retired);
            if !retired && index.is_none_or(|index| index < segment.path.frames()) {
                finished = false;
            }
        }
        if finished {
            commands.entity(entity).despawn();
        }
    }
}

/// Writes line quads after propagation and before visibility checks.
///
/// Endpoints and origins interpolate between the previous and current battle
/// frames. Widths use the rendered camera's viewport. Invalid geometry or
/// missing assets log and remove the pool; the mesh keeps an identity transform.
pub(crate) fn present(
    mut commands: Commands,
    time: BattleTime,
    roots: Query<&TimerHolds>,
    cameras: Query<(&Camera, &GlobalTransform, &Projection, &RenderLayers), With<Camera3d>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut pools: Query<
        (
            Entity,
            &LinePool,
            &Mesh3d,
            &mut GlobalTransform,
            &mut Visibility,
        ),
        Without<Camera3d>,
    >,
) {
    let layer = RenderLayers::layer(SceneLayer::Battle.id());
    let camera = cameras
        .iter()
        .find(|(camera, _, _, layers)| camera.is_active && layers.intersects(&layer));
    for (entity, pool, mesh, mut global, mut visibility) in &mut pools {
        *visibility = Visibility::Hidden;
        let Some((camera, transform, projection, _)) = camera else {
            error!("Battle line pool aborted: battle camera is absent");
            commands.entity(entity).despawn();
            continue;
        };
        let Some(mut mesh) = meshes.get_mut(&mesh.0) else {
            error!("Battle line pool aborted: mesh is absent");
            commands.entity(entity).despawn();
            continue;
        };
        let fraction = if roots.get(pool.root).is_ok_and(|holds| holds.paused) {
            1.0
        } else {
            time.overstep_fraction()
        };
        let view = geometry::View {
            camera,
            transform,
            projection,
        };
        match geometry::write(&mut mesh, pool, fraction, &view) {
            Ok(true) => {
                *global = GlobalTransform::IDENTITY;
                *visibility = Visibility::Inherited;
            }
            Ok(false) => {}
            Err(error) => {
                error!("Battle line pool aborted: {error:#}");
                commands.entity(entity).despawn();
            }
        }
    }
}

impl LastSample for LinePool {
    fn last_sample(&self) -> bool {
        let next = self.age.saturating_add(1);
        self.recipe
            .segments
            .iter()
            .zip(&self.seeks)
            .all(|(segment, state)| {
                state.as_ref().is_some_and(|state| state.retired)
                    || next
                        .checked_sub(segment.delay)
                        .is_some_and(|index| usize::from(index) >= segment.path.frames())
            })
    }
}
