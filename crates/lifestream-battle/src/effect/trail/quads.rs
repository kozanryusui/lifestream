//! Samples quad trail anchors and writes the quads their builders return.
//!
//! Invocation binding resolves the anchors, records the birth sample and builds
//! the birth frame's quads. [`advance`] samples once per unpaused battle frame
//! after actor publication, asks the builder for the frame's quads and writes
//! them to the controller's mesh. The mesh keeps world-space vertices under an
//! identity transform and holds its geometry between battle frames. Pause and
//! pending cancellation hold the geometry; parent removal cancels the trail.

use crate::effect::runtime::result::LastSample;
use crate::{
    actor::ModelPoints,
    camera::{scene::CameraRig, words::WordCamera},
    effect::{
        position::PositionBinding,
        recipe::{QuadTrailFrame, QuadTrailRecipe, TrailPoint, TrailQuad, MAX_TRAIL_QUADS},
    },
    presentation::action::PlaybackFault,
    turn::clock::TimerHolds,
};
use lifestream_render::layer::SceneLayer;
use lifestream_render::model::ModelMaterial;

use anyhow::{ensure, Result};
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::{NoFrustumCulling, RenderLayers},
    mesh::PrimitiveTopology,
    prelude::*,
};
use log::error;

/// Follows an anchor that a quad trail samples on each battle frame.
pub(crate) struct QuadTrailAnchor {
    /// Birth-bound position source.
    pub position: PositionBinding,
    /// Birth-captured rotation in Bevy world axes, used when the source has no live rotation.
    pub rotation: Quat,
}

impl QuadTrailAnchor {
    /// Samples the anchor's position and rotation at a trail age.
    pub(crate) fn sample(&self, age: u16, actors: &Query<&ModelPoints>) -> Result<TrailPoint> {
        Ok(TrailPoint {
            position: self.position.sample(usize::from(age), actors)?,
            rotation: self.position.rotation(actors)?.unwrap_or(self.rotation),
        })
    }
}

/// Supplies the bound inputs and birth geometry of a quad trail.
pub(crate) struct QuadTrailBirth {
    /// Definition-owned lifetime, texture, material policy and builder.
    pub recipe: QuadTrailRecipe,
    /// Birth-bound anchors in recipe order.
    pub anchors: Vec<QuadTrailAnchor>,
    /// Birth sample in recipe anchor order.
    pub sample: Vec<TrailPoint>,
    /// Bound texture image and its reciprocal pixel size; absence draws untextured quads.
    pub texture: Option<(Handle<Image>, Vec2)>,
}

/// Retains a quad trail's sample history and rebuilds its quads each battle frame.
///
/// [`spawn`] creates this component beneath the effect owner and writes the
/// birth quads. [`advance`] removes it when its builder ends, its lifetime
/// expires or a source fails.
#[derive(Component)]
pub(crate) struct QuadTrail {
    /// Scene-owned root supplying pause and cancellation state.
    root: Entity,
    /// Birth-bound anchors sampled while recording.
    anchors: Vec<QuadTrailAnchor>,
    /// Definition-owned lifetime, sample count and builder.
    recipe: QuadTrailRecipe,
    /// Controller-owned samples in recording order, bounded by the recipe sample count.
    samples: Vec<Vec<TrailPoint>>,
    /// Controller-owned age in battle frames, zero on the birth frame.
    age: u16,
    /// Birth-captured reciprocal texture size that converts texels to UVs.
    texel: Vec2,
}

/// Builds a frame's quads and checks their count.
fn build(
    recipe: &QuadTrailRecipe,
    age: u16,
    samples: &[Vec<TrailPoint>],
    view: Option<Transform>,
) -> Result<Option<Vec<TrailQuad>>> {
    let mut quads = Vec::new();
    let alive = recipe
        .builder
        .build(&QuadTrailFrame { age, samples, view }, &mut quads)?;
    ensure!(
        quads.len() <= MAX_TRAIL_QUADS,
        "effect quad trail exceeds {MAX_TRAIL_QUADS} quads"
    );
    Ok(alive.then_some(quads))
}

/// Replaces mesh attributes with the quads' triangles and reports visibility.
fn write(mesh: &mut Mesh, quads: &[TrailQuad], texel: Vec2) -> Result<bool> {
    let mut positions = Vec::with_capacity(quads.len() * 6);
    let mut colors = Vec::with_capacity(quads.len() * 6);
    let mut uvs = Vec::with_capacity(quads.len() * 6);
    for TrailQuad(corners) in quads {
        for index in [0, 1, 2, 1, 3, 2] {
            let vertex = &corners[index];
            ensure!(
                vertex.position.is_finite() && vertex.color.is_finite() && vertex.texel.is_finite(),
                "effect quad trail geometry is non-finite"
            );
            positions.push(vertex.position.to_array());
            colors.push(vertex.color.clamp(Vec4::ZERO, Vec4::ONE).to_array());
            uvs.push((vertex.texel * texel).to_array());
        }
    }
    let visible = !positions.is_empty();
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_NORMAL,
        vec![[0.0, 0.0, 1.0]; positions.len()],
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    Ok(visible)
}

/// Starts a bound quad trail and writes its birth frame.
///
/// Builder or geometry failures log and skip the trail so effect completion continues.
pub(crate) fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ModelMaterial>,
    root: Entity,
    owner: Entity,
    birth: QuadTrailBirth,
) {
    let QuadTrailBirth {
        recipe,
        anchors,
        sample,
        texture,
    } = birth;
    let samples = vec![sample];
    let quads = match build(&recipe, 0, &samples, None) {
        Ok(Some(quads)) => quads,
        Ok(None) => return,
        Err(error) => {
            error!("Battle quad trail aborted: {error:#}");
            return;
        }
    };
    let (image, texel) = match texture {
        Some((image, texel)) => (Some(image), texel),
        None => (None, Vec2::ZERO),
    };
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all());
    let visible = match write(&mut mesh, &quads, texel) {
        Ok(visible) => visible,
        Err(error) => {
            error!("Battle quad trail aborted: {error:#}");
            return;
        }
    };
    let material = recipe.blend.material(image, &recipe.depth);
    commands.spawn((
        QuadTrail {
            root,
            anchors,
            recipe,
            samples,
            age: 0,
            texel,
        },
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(materials.add(material)),
        Transform::IDENTITY,
        if visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        },
        // World-space vertices change each battle frame, so a birth-time bound cannot cull this mesh.
        NoFrustumCulling,
        RenderLayers::layer(SceneLayer::Battle.id()),
        ChildOf(owner),
    ));
}

/// Samples and rebuilds quad trails after fixed actor publication and before effect births.
///
/// Pause and pending action cancellation hold the current quads. Samples stop
/// after the recipe's sample count. Missing sources, builder failures and
/// invalid geometry log and remove the controller so effect completion can continue.
pub(crate) fn advance(
    mut commands: Commands,
    roots: Query<(Option<&TimerHolds>, Option<&PlaybackFault>)>,
    actors: Query<&ModelPoints>,
    rigs: Query<(Entity, &CameraRig)>,
    words: Query<&WordCamera>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut trails: Query<(Entity, &mut QuadTrail, &Mesh3d, &mut Visibility)>,
) {
    // A running word camera owns the shown view; the rig takes it over only when the program ends.
    let view = rigs.iter().next().and_then(|(root, rig)| {
        match words.iter().find(|camera| camera.root == root) {
            Some(camera) => match camera.fixed_views(rig) {
                Ok([_, current]) => Some(current),
                Err(failure) => {
                    error!("Battle quad trail view unavailable: {failure:#}");
                    None
                }
            },
            None => Some(rig.samples.current),
        }
    });
    for (entity, mut trail, mesh, mut visibility) in &mut trails {
        let Ok((holds, fault)) = roots.get(trail.root) else {
            commands.entity(entity).despawn();
            continue;
        };
        if fault.is_some() || holds.is_some_and(|holds| holds.paused) {
            continue;
        }
        // Recipe bounds limit the age to 4096 frames.
        trail.age += 1;
        if trail.age >= trail.recipe.frames {
            commands.entity(entity).despawn();
            continue;
        }
        let trail = &mut *trail;
        if trail.age < trail.recipe.samples {
            let sample: Result<Vec<_>> = trail
                .anchors
                .iter()
                .map(|anchor| anchor.sample(trail.age, &actors))
                .collect();
            match sample {
                Ok(sample) => trail.samples.push(sample),
                Err(error) => {
                    error!("Battle quad trail aborted: {error:#}");
                    commands.entity(entity).despawn();
                    continue;
                }
            }
        }
        let quads = match build(&trail.recipe, trail.age, &trail.samples, view) {
            Ok(Some(quads)) => quads,
            Ok(None) => {
                commands.entity(entity).despawn();
                continue;
            }
            Err(error) => {
                error!("Battle quad trail aborted: {error:#}");
                commands.entity(entity).despawn();
                continue;
            }
        };
        let Some(mut mesh) = meshes.get_mut(&mesh.0) else {
            error!("Battle quad trail aborted: mesh is absent");
            commands.entity(entity).despawn();
            continue;
        };
        match write(&mut mesh, &quads, trail.texel) {
            Ok(visible) => {
                *visibility = if visible {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                };
            }
            Err(error) => {
                error!("Battle quad trail aborted: {error:#}");
                commands.entity(entity).despawn();
            }
        }
    }
}

impl LastSample for QuadTrail {
    fn last_sample(&self) -> bool {
        self.age.saturating_add(1) >= self.recipe.frames
    }
}
