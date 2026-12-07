//! Records finite trail histories and presents their interpolated ribbon geometry.
//!
//! Effect operations bind sources at birth. Fixed updates record world positions
//! after actor publication and drain history when emission ends. Radial trails
//! subdivide along arcs and move older sections outward. Render updates
//! own mesh writes, width and color interpolation. Parent removal cancels the trail.
//!
//! [`quads`] owns trails whose definition builders rebuild their quads on every
//! battle frame from a sample history; their geometry does not interpolate.

mod geometry;
mod point;
pub(crate) mod quads;

/// Supplies sources bound before a trail controller is spawned.
pub(crate) use point::TrailInput;

use crate::effect::runtime::result::LastSample;
use crate::{
    actor::ModelPoints, effect::recipe::TrailRecipe, presentation::action::PlaybackFault,
    turn::clock::TimerHolds,
};
use lifestream_render::layer::SceneLayer;
use lifestream_render::model::ModelMaterial;

use crate::clock::BattleTime;

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::{NoFrustumCulling, RenderLayers},
    mesh::PrimitiveTopology,
    prelude::*,
};
use log::error;
use std::{
    collections::VecDeque,
    f32::consts::{PI, TAU},
};

/// Records a world-space edge pair at an emission age.
pub(crate) struct TrailSection {
    /// Controller-owned age in battle frames, including linear subdivisions.
    pub age: f32,
    /// Controller-captured edges in Bevy world units; centerlines duplicate their center.
    pub edges: [Vec3; 2],
}

/// Retains a bounded position history until its final section drains.
///
/// [`spawn`] creates this component beneath the effect owner. [`advance`] records
/// fixed positions; [`present`] writes interpolated geometry. The age keeps
/// advancing after emission ends and pauses with the battle scene.
#[derive(Component)]
pub(crate) struct Trail {
    /// Scene-owned root supplying pause and cancellation state throughout the tail.
    root: Entity,
    /// Birth-bound sources consumed only while emission is active.
    input: TrailInput,
    /// Definition-owned duration, history bounds and display profile.
    pub recipe: TrailRecipe,
    /// Controller-owned monotonic sections, bounded by history and subdivision.
    pub sections: VecDeque<TrailSection>,
    /// Controller-owned current age in battle frames, starting at zero on birth.
    pub age: u16,
}

/// Starts a bound trail after the current fixed recording pass.
///
/// Callers supply finite birth positions and a checked recipe. The controller
/// owns its mesh and material handles, which expire with parent cancellation.
pub(crate) fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ModelMaterial>,
    root: Entity,
    owner: Entity,
    recipe: TrailRecipe,
    input: TrailInput,
    initial: [Vec3; 2],
) {
    let material = recipe.blend.material(None, &recipe.depth);
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all());
    commands.spawn((
        Trail {
            root,
            input,
            recipe,
            sections: VecDeque::from([TrailSection {
                age: 0.0,
                edges: initial,
            }]),
            age: 0,
        },
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(materials.add(material)),
        Transform::IDENTITY,
        Visibility::Hidden,
        // World-space vertices change each render, so a birth-time bound cannot cull this mesh.
        NoFrustumCulling,
        RenderLayers::layer(SceneLayer::Battle.id()),
        ChildOf(owner),
    ));
}

/// Records existing trails after fixed actor publication and before effect births.
///
/// Pause and pending action cancellation hold history. Emission ends at its
/// declared duration; the tail then drains on the same clock. Missing sources
/// log and remove the controller so effect completion can continue.
pub(crate) fn advance(
    mut commands: Commands,
    roots: Query<(Option<&TimerHolds>, Option<&PlaybackFault>)>,
    actors: Query<&ModelPoints>,
    mut trails: Query<(Entity, &mut Trail)>,
) {
    for (entity, mut trail) in &mut trails {
        let Ok((holds, fault)) = roots.get(trail.root) else {
            commands.entity(entity).despawn();
            continue;
        };
        if fault.is_some() || holds.is_some_and(|holds| holds.paused) {
            continue;
        }
        // Recipe bounds limit the sum to 4160 ticks, within the controller's age type.
        trail.age += 1;
        if trail.age >= trail.recipe.ticks + trail.recipe.history - 1 {
            commands.entity(entity).despawn();
            continue;
        }
        if trail.age < trail.recipe.ticks {
            let edges = match trail.input.sample(trail.age, &actors) {
                Ok(edges) => edges,
                Err(error) => {
                    error!("Battle trail aborted: {error:#}");
                    commands.entity(entity).despawn();
                    continue;
                }
            };
            let Some(previous) = trail.sections.back().map(|section| section.edges) else {
                error!("Battle trail aborted: history is absent");
                commands.entity(entity).despawn();
                continue;
            };
            let subdivisions = trail.recipe.subdivision;
            let age = f32::from(trail.age);
            let input = &trail.input;
            let sections: Vec<_> = (1..=subdivisions)
                .map(|step| {
                    let fraction = f32::from(step) / f32::from(subdivisions);
                    TrailSection {
                        age: age - 1.0 + fraction,
                        edges: match input {
                            TrailInput::Radial { center, .. } => [
                                arc(*center, previous[0], edges[0], fraction),
                                arc(*center, previous[1], edges[1], fraction),
                            ],
                            _ => [
                                previous[0].lerp(edges[0], fraction),
                                previous[1].lerp(edges[1], fraction),
                            ],
                        },
                    }
                })
                .collect();
            // Radial sections recorded before this update move outward along their own direction.
            if let TrailInput::Radial { growth, .. } = &trail.input {
                let growth = *growth;
                for section in trail.sections.iter_mut() {
                    let outward = ((section.edges[1] - section.edges[0])
                        * Vec3::new(1.0, 0.0, 1.0))
                    .normalize_or_zero();
                    section.edges[0] += outward * growth.x;
                    section.edges[1] += outward * growth.y;
                }
            }
            trail.sections.extend(sections);
        }
        // Keep the section before the interpolated tail to clip its first segment smoothly.
        let oldest = f32::from(trail.age.saturating_sub(trail.recipe.history));
        while trail
            .sections
            .front()
            .is_some_and(|section| section.age < oldest)
        {
            trail.sections.pop_front();
        }
    }
}

/// Interpolates a radial edge along the arc around `center` at `fraction` from `from` to `to`.
///
/// Height and horizontal radius interpolate linearly; the direction turns by the
/// shorter horizontal angle.
fn arc(center: Vec3, from: Vec3, to: Vec3, fraction: f32) -> Vec3 {
    let start = (from - center) * Vec3::new(1.0, 0.0, 1.0);
    let end = (to - center) * Vec3::new(1.0, 0.0, 1.0);
    let radius = start.length() * (1.0 - fraction) + end.length() * fraction;
    let turn = start.x.atan2(start.z);
    let mut delta = end.x.atan2(end.z) - turn;
    if delta > PI {
        delta -= TAU;
    } else if delta < -PI {
        delta += TAU;
    }
    let angle = turn + delta * fraction;
    let height = from.y * (1.0 - fraction) + to.y * fraction;
    Vec3::new(
        center.x + angle.sin() * radius,
        height,
        center.z + angle.cos() * radius,
    )
}

/// Writes interpolated trail geometry after propagation and before visibility checks.
///
/// Head and tail ages interpolate between fixed updates. Camera-facing widths
/// use the current battle view. Invalid geometry or missing assets log and remove
/// the controller; the mesh's world-space vertices retain an identity transform.
pub(crate) fn present(
    mut commands: Commands,
    time: BattleTime,
    roots: Query<&TimerHolds>,
    cameras: Query<(&Camera, &GlobalTransform, &RenderLayers), With<Camera3d>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut trails: Query<
        (
            Entity,
            &Trail,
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
        .find(|(camera, _, layers)| camera.is_active && layers.intersects(&layer));
    for (entity, trail, mesh, mut global, mut visibility) in &mut trails {
        *visibility = Visibility::Hidden;
        let Some((_, camera, _)) = camera else {
            error!("Battle trail aborted: battle camera is absent");
            commands.entity(entity).despawn();
            continue;
        };
        let Some(mut mesh) = meshes.get_mut(&mesh.0) else {
            error!("Battle trail aborted: mesh is absent");
            commands.entity(entity).despawn();
            continue;
        };
        let fraction = if roots.get(trail.root).is_ok_and(|holds| holds.paused) {
            1.0
        } else {
            time.overstep_fraction()
        };
        let age = f32::from(trail.age.saturating_sub(1)) * (1.0 - fraction)
            + f32::from(trail.age) * fraction;
        match geometry::write(&mut mesh, trail, age, camera) {
            Ok(true) => {
                *global = GlobalTransform::IDENTITY;
                *visibility = Visibility::Inherited;
            }
            Ok(false) => {}
            Err(error) => {
                error!("Battle trail aborted: {error:#}");
                commands.entity(entity).despawn();
            }
        }
    }
}

impl LastSample for Trail {
    fn last_sample(&self) -> bool {
        self.age.saturating_add(1) >= self.recipe.ticks + self.recipe.history - 1
    }
}
