//! Ages untextured polygon pools and presents them with Gouraud shading.
//!
//! Effect operations spawn a [`PolygonPool`] beneath the invocation owner. On
//! each battle frame [`advance`] ages the pool and follows a live origin.
//! [`present`] interpolates the previous and current corners, applies their
//! screen offsets against the rendered camera and writes the mesh. Parent
//! removal cancels the pool; the pool despawns after its last polygon retires.

mod geometry;

use crate::effect::runtime::result::LastSample;
use crate::{
    actor::ModelPoints,
    clock::BattleTime,
    effect::{
        position::PositionBinding,
        recipe::{PolygonBlend, PolygonRecipe},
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

/// Supplies the birth-bound origin of a pool's corner points.
pub(crate) struct PolygonOrigin {
    /// Birth-bound source; fixed bindings keep their birth sample.
    pub binding: PositionBinding,
    /// Birth-captured unit rotation from offset axes to Bevy world axes.
    ///
    /// Absent rotations place offsets in the rendered camera's axes.
    pub rotation: Option<Quat>,
    /// Controller-owned origin of the previous battle frame in Bevy world units.
    pub previous: Vec3,
    /// Controller-owned origin of the current battle frame in Bevy world units.
    pub current: Vec3,
}

/// Draws a finite pool of polygons until its last polygon retires.
///
/// [`spawn`] creates it beneath the effect owner. [`advance`] owns `age` and
/// the origin; [`present`] writes the mesh. The age pauses with the battle
/// scene.
#[derive(Component)]
pub(crate) struct PolygonPool {
    /// Scene-owned root supplying pause and cancellation state.
    root: Entity,
    /// Birth-bound origin of the corner points.
    origin: PolygonOrigin,
    /// Behavior-owned polygons, blend and depth policy.
    recipe: PolygonRecipe,
    /// Controller-owned age in battle frames, zero at birth.
    age: u16,
}

/// Starts a bound polygon pool that draws from the next render.
///
/// Callers supply a checked recipe. The controller owns its mesh and material
/// handles, which expire with parent cancellation.
pub(crate) fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ModelMaterial>,
    root: Entity,
    owner: Entity,
    recipe: PolygonRecipe,
    origin: PolygonOrigin,
) {
    let alpha = match &recipe.blend {
        PolygonBlend::Additive => AlphaMode::Add,
        PolygonBlend::Opaque => AlphaMode::Opaque,
    };
    let mut material = ModelMaterial::new(alpha, 1.0, 0.0, None);
    material.depth = recipe.depth;
    material.set_lighting_mode(ModelLightingMode::Unlit);
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all());
    commands.spawn((
        PolygonPool {
            root,
            origin,
            recipe,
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

/// Ages polygon pools on battle frames after actor publication and before effect births.
///
/// Pause and pending action cancellation hold the age. Followed origins sample
/// their source on each unpaused battle frame. A missing source logs and
/// removes the pool so effect completion can continue.
pub(crate) fn advance(
    mut commands: Commands,
    roots: Query<(Option<&TimerHolds>, Option<&PlaybackFault>)>,
    actors: Query<&ModelPoints>,
    mut pools: Query<(Entity, &mut PolygonPool)>,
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
        match pool.origin.binding.sample(usize::from(age), &actors) {
            Ok(sample) => {
                let origin = &mut pool.origin;
                origin.previous = origin.current;
                origin.current = sample;
            }
            Err(error) => {
                error!("Battle polygon pool aborted: {error:#}");
                commands.entity(entity).despawn();
                continue;
            }
        }
        if age >= pool.recipe.ticks() {
            commands.entity(entity).despawn();
        }
    }
}

/// Writes polygon triangles after propagation and before visibility checks.
///
/// Corners and origins interpolate between the previous and current battle
/// frames. Screen offsets use the rendered camera's viewport. Invalid geometry
/// or missing assets log and remove the pool; the mesh keeps an identity
/// transform.
pub(crate) fn present(
    mut commands: Commands,
    time: BattleTime,
    roots: Query<&TimerHolds>,
    cameras: Query<(&Camera, &GlobalTransform, &Projection, &RenderLayers), With<Camera3d>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut pools: Query<
        (
            Entity,
            &PolygonPool,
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
            error!("Battle polygon pool aborted: battle camera is absent");
            commands.entity(entity).despawn();
            continue;
        };
        let Some(mut mesh) = meshes.get_mut(&mesh.0) else {
            error!("Battle polygon pool aborted: mesh is absent");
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
                error!("Battle polygon pool aborted: {error:#}");
                commands.entity(entity).despawn();
            }
        }
    }
}

impl LastSample for PolygonPool {
    fn last_sample(&self) -> bool {
        self.age.saturating_add(1) >= self.recipe.ticks()
    }
}
