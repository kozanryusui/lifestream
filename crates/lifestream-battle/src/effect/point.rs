//! Moves constant-size screen point pools and presents them as flat pixels.
//!
//! Effect operations spawn a [`PointPool`] beneath the invocation owner, or
//! beneath the bound particle field so that the field's expiry removes it.
//! On each battle frame [`advance`] ages every point, applies box retirement
//! and integrates its motion with the particle integrators and the field's
//! current force sample. [`present`] interpolates the previous and current
//! positions, projects them through the battle camera, applies viewport
//! retirement and writes a square or corner triangle of fixed logical size at
//! each point's view depth, sampling a captured image or effect texture region
//! when the recipe names one. Eye-anchored pools move their origin to the
//! rendered camera position. The pool despawns after its last point retires.

use crate::effect::runtime::result::LastSample;
use crate::{
    clock::BattleTime,
    effect::{
        particle::{self, field::ParticleField},
        recipe::{ArenaTarget, PointRecipe, PointShape, PolygonBlend, HISTORY_SIZE},
    },
    presentation::action::PlaybackFault,
    turn::clock::TimerHolds,
};
use lifestream_render::layer::SceneLayer;
use lifestream_render::model::{ModelLightingMode, ModelMaterial};

use anyhow::{bail, ensure, Result};
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::{NoFrustumCulling, RenderLayers},
    mesh::PrimitiveTopology,
    prelude::*,
};
use log::error;
use std::sync::Arc;

/// Holds a point's motion state and color samples.
struct PointState {
    /// Controller-owned position of the previous battle frame in Bevy world units.
    previous: Vec3,
    /// Controller-owned position of the current battle frame in Bevy world units.
    current: Vec3,
    /// Controller-owned velocity in Bevy world units per second.
    velocity: Vec3,
    /// Behavior-owned normalized RGB for each drawn battle frame.
    colors: Arc<[Vec3]>,
    /// Controller-owned choice that the point still draws.
    live: bool,
}

/// Draws a finite pool of screen points until its last point retires.
///
/// [`spawn`] creates it beneath the effect owner or the bound field.
/// [`advance`] owns `age` and the motion; [`present`] writes the mesh and
/// retires points outside the viewport. The age pauses with the battle scene.
#[derive(Component)]
pub(crate) struct PointPool {
    /// Scene-owned root supplying pause and cancellation state.
    root: Entity,
    /// Behavior-owned shape, blend, motion and retirement inputs.
    recipe: PointRecipe,
    /// Birth-captured anchor position in Bevy world units.
    origin: Vec3,
    /// Birth-captured unit rotation from anchor axes to Bevy world axes.
    rotation: Quat,
    /// Birth-bound particle field that supplies force samples.
    field: Option<Entity>,
    /// Controller-owned point states in birth order.
    points: Vec<PointState>,
    /// Controller-owned age in battle frames, zero at birth.
    age: u16,
}

/// Starts a bound point pool that draws from the next render.
///
/// Callers supply a checked recipe, the birth sample of its anchor and the
/// field controller that its slot resolved to. `owner` is the field
/// controller when a field is bound. `image` is the resolved capture of a
/// textured recipe.
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ModelMaterial>,
    root: Entity,
    owner: Entity,
    recipe: PointRecipe,
    origin: Vec3,
    rotation: Quat,
    field: Option<Entity>,
    image: Option<Handle<Image>>,
) {
    let alpha = match &recipe.blend {
        PolygonBlend::Additive => AlphaMode::Add,
        PolygonBlend::Opaque => AlphaMode::Opaque,
    };
    let mut material = ModelMaterial::new(alpha, 1.0, 0.0, None);
    material.set_lighting_mode(ModelLightingMode::Unlit);
    material.set_texture(image);
    let points = recipe
        .points
        .iter()
        .map(|point| {
            let position = origin + rotation * point.position;
            PointState {
                previous: position,
                current: position,
                velocity: rotation * point.velocity,
                colors: point.colors.clone(),
                live: true,
            }
        })
        .collect();
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all());
    commands.spawn((
        PointPool {
            root,
            recipe,
            origin,
            rotation,
            field,
            points,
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

/// Ages point pools on battle frames after field sampling and before effect births.
///
/// Pause and pending action cancellation hold the age. A point retires after
/// its last color, or before its next step when the box bounds no longer hold
/// its drawn position. Missing fields and nonfinite motion log and remove the
/// pool so effect completion can continue.
pub(crate) fn advance(
    mut commands: Commands,
    roots: Query<(Option<&TimerHolds>, Option<&PlaybackFault>)>,
    fields: Query<&ParticleField>,
    mut pools: Query<(Entity, &mut PointPool)>,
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
        if let Err(failure) = step(&mut pool, &fields) {
            error!("Battle point pool aborted: {failure:#}");
            commands.entity(entity).despawn();
            continue;
        }
        if pool.points.iter().all(|point| !point.live) {
            commands.entity(entity).despawn();
        }
    }
}

/// Retires and moves a pool's points for its current age.
fn step(pool: &mut PointPool, fields: &Query<&ParticleField>) -> Result<()> {
    let PointPool {
        recipe,
        origin,
        rotation,
        field,
        points,
        age,
        ..
    } = pool;
    let field = match field {
        Some(entity) => Some(fields.get(*entity)?),
        None => None,
    };
    let inverse = rotation.inverse();
    let acceleration = *rotation * recipe.motion.acceleration;
    let moving = *age <= recipe.motion.moves;
    for point in points.iter_mut().filter(|point| point.live) {
        let local = inverse * (point.current - *origin);
        let outside = recipe
            .bounds
            .as_ref()
            .is_some_and(|bounds| local.cmplt(bounds.min).any() || local.cmpgt(bounds.max).any());
        if outside || usize::from(*age) >= point.colors.len() {
            point.live = false;
            continue;
        }
        point.previous = point.current;
        if !moving {
            continue;
        }
        let force = match field {
            Some(field) => field.sample.acceleration(point.current)?,
            None => Vec3::ZERO,
        } + acceleration;
        let (current, velocity) = particle::integrate(
            &recipe.motion.integrator,
            point.current,
            point.velocity,
            force,
            recipe.motion.velocity_scale,
        );
        ensure!(
            current.is_finite() && velocity.is_finite(),
            "point motion is non-finite"
        );
        point.current = current;
        point.velocity = velocity;
    }
    Ok(())
}

/// Writes point geometry after propagation and before visibility checks.
///
/// Positions interpolate between the previous and current battle frames;
/// colors step with the battle frame. Points at or behind the near plane do
/// not draw. Viewport retirement applies on every render, also while paused.
pub(crate) fn present(
    mut commands: Commands,
    time: BattleTime,
    roots: Query<&TimerHolds>,
    cameras: Query<(&Camera, &GlobalTransform, &Projection, &RenderLayers), With<Camera3d>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut pools: Query<
        (
            Entity,
            &mut PointPool,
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
    for (entity, mut pool, mesh, mut global, mut visibility) in &mut pools {
        *visibility = Visibility::Hidden;
        let Some((camera, transform, projection, _)) = camera else {
            error!("Battle point pool aborted: battle camera is absent");
            commands.entity(entity).despawn();
            continue;
        };
        let Some(mut mesh) = meshes.get_mut(&mesh.0) else {
            error!("Battle point pool aborted: mesh is absent");
            commands.entity(entity).despawn();
            continue;
        };
        let fraction = if roots.get(pool.root).is_ok_and(|holds| holds.paused) {
            1.0
        } else {
            time.overstep_fraction()
        };
        match write(
            &mut mesh, &mut pool, fraction, camera, transform, projection,
        ) {
            Ok(true) => {
                *global = GlobalTransform::IDENTITY;
                *visibility = Visibility::Inherited;
            }
            Ok(false) => {}
            Err(failure) => {
                error!("Battle point pool aborted: {failure:#}");
                commands.entity(entity).despawn();
            }
        }
    }
}

/// Replaces mesh attributes with the pool's visible points and reports visibility.
///
/// `fraction` runs from 0 at the previous battle frame to 1 at the current one.
fn write(
    mesh: &mut Mesh,
    pool: &mut PointPool,
    fraction: f32,
    camera: &Camera,
    transform: &GlobalTransform,
    projection: &Projection,
) -> Result<bool> {
    let Projection::Perspective(perspective) = projection else {
        bail!("point pool requires a perspective battle camera");
    };
    let Some(size) = camera.physical_viewport_size() else {
        return Ok(false);
    };
    let size = size.as_vec2();
    ensure!(size.min_element() > 0.0, "point viewport is empty");
    let clip_from_view = camera.clip_from_view();
    let view_from_world = transform.affine().inverse();
    let logical = HISTORY_SIZE.as_vec2();
    // The battle viewport covers logical columns 0..320 and rows 0..166.
    let viewport = ArenaTarget::VIEWPORT.as_vec2();
    let square = |edge: f32| {
        vec![
            Vec2::ZERO,
            Vec2::new(edge, 0.0),
            Vec2::new(0.0, edge),
            Vec2::new(edge, 0.0),
            Vec2::new(edge, edge),
            Vec2::new(0.0, edge),
        ]
    };
    // Corners are offsets from the shape's top-left corner; `shift` moves that
    // corner from the projected point.
    let (corners, shift) = match &pool.recipe.shape {
        PointShape::Square(edge) => (square(*edge), Vec2::ZERO),
        PointShape::Centered(edge) => (square(*edge), Vec2::splat(-0.5 * *edge)),
        PointShape::Corner(leg) => (
            vec![Vec2::ZERO, Vec2::new(*leg, 0.0), Vec2::new(0.0, *leg)],
            Vec2::ZERO,
        ),
    };
    let check_viewport = pool.recipe.viewport;
    let age = usize::from(pool.age);
    let mut positions = Vec::new();
    let mut colors = Vec::new();
    let mut uvs = Vec::new();
    // The texture region spans the shape's square: the corner offset over the edge length.
    let (edge, region) = match (&pool.recipe.shape, &pool.recipe.texture) {
        (
            PointShape::Square(edge) | PointShape::Centered(edge) | PointShape::Corner(edge),
            Some(texture),
        ) => (*edge, Some(texture.uv)),
        (_, None) => (1.0, None),
    };
    // An eye-anchored pool replaces its birth origin with the rendered camera position.
    let displacement = if pool.recipe.eye {
        transform.translation() - pool.origin
    } else {
        Vec3::ZERO
    };
    for point in pool.points.iter_mut().filter(|point| point.live) {
        let world = point.previous.lerp(point.current, fraction) + displacement;
        let local = view_from_world.transform_point3(world);
        // View space looks down negative Z.
        let depth = -local.z;
        if depth <= perspective.near {
            continue;
        }
        // The projection scale maps view X and Y at depth 1 to normalized device
        // coordinates; logical pixels run from the top-left corner with Y down.
        let ndc = Vec2::new(
            local.x * clip_from_view.x_axis.x / depth,
            local.y * clip_from_view.y_axis.y / depth,
        );
        let pixel = Vec2::new((ndc.x + 1.0) * 0.5, (1.0 - ndc.y) * 0.5) * logical;
        if check_viewport && (pixel.cmplt(Vec2::ZERO).any() || pixel.cmpge(viewport).any()) {
            point.live = false;
            continue;
        }
        let Some(color) = point.colors.get(age).or(point.colors.last()) else {
            continue;
        };
        for corner in &corners {
            let screen = *corner + shift;
            // A logical pixel at view depth z spans z * 2 / (320 * projection scale)
            // view units horizontally and z * 2 / (240 * projection scale) vertically.
            let offset = Vec3::new(
                screen.x * 2.0 * depth / (logical.x * clip_from_view.x_axis.x),
                -screen.y * 2.0 * depth / (logical.y * clip_from_view.y_axis.y),
                0.0,
            );
            let position = transform.transform_point(local + offset);
            ensure!(position.is_finite(), "effect point geometry is non-finite");
            positions.push(position.to_array());
            colors.push(color.extend(1.0).to_array());
            let uv = region.map_or(Vec2::ZERO, |region| {
                region.min + (region.max - region.min) * (*corner / edge)
            });
            uvs.push(uv.to_array());
        }
    }
    let visible = !positions.is_empty();
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_NORMAL,
        vec![[0.0, 0.0, 1.0]; positions.len()],
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    Ok(visible)
}

impl LastSample for PointPool {
    fn last_sample(&self) -> bool {
        self.points
            .iter()
            .filter(|point| point.live)
            .all(|point| usize::from(self.age) + 1 >= point.colors.len())
    }
}
