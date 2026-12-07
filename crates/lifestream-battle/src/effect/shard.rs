//! Moves and draws shard pools: an actor's posed joint mesh faces under a definition path.
//!
//! Effect operations bind a [`ShardBirth`] from the actor's fixed model points
//! and spawn a [`ShardPool`] beneath the invocation owner. The pool owns its
//! faces in native integer units. On each unpaused battle frame [`advance`]
//! poses live pools again from the actor's model points, lets the path change
//! the faces and rewrites the world-space meshes; paused frames keep the last
//! draw. The pool despawns after its last draw, and parent removal cancels it.
//!
//! # Coordinate space
//!
//! Faces stay in native battle coordinates (Y down). The meshes convert each
//! corner to Bevy as `(x, -y, -z) * BATTLE_SCALE` and keep an identity
//! transform.

use crate::effect::runtime::result::LastSample;
use crate::{
    actor::ModelPoints,
    catalog::BATTLE_SCALE,
    effect::{
        asset::joints::{JointGeometry, JointSurface},
        recipe::{Shard, ShardPath},
    },
    presentation::action::PlaybackFault,
    turn::clock::TimerHolds,
};
use lifestream_render::layer::SceneLayer;
use lifestream_render::model::{ModelLightingMode, ModelMaterial};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::{NoFrustumCulling, RenderLayers},
    mesh::PrimitiveTopology,
    prelude::*,
};
use log::error;
use std::sync::Arc;

/// Corner order of a triangle's mesh vertices.
const TRIANGLE: [usize; 3] = [0, 1, 2];

/// Corner order of a quad's mesh vertices: the strip triangles `0, 1, 2` and `1, 3, 2`.
const QUAD: [usize; 6] = [0, 1, 2, 1, 3, 2];

/// Holds a bound shard pool before entity submission.
///
/// Binding starts the path and updates draw zero, so the faces are those of
/// the first draw.
pub(crate) struct ShardBirth {
    /// Faces of draw zero in source order.
    pub shards: Vec<Shard>,
    /// Native root offset of draw zero.
    pub offset: IVec3,
    /// Source surfaces and corner counts, parallel to [`ShardBirth::shards`].
    pub surfaces: Vec<(JointSurface, usize)>,
    /// Definition-owned face motion.
    pub path: &'static dyn ShardPath,
    /// Definition-owned draw count in battle frames.
    pub ticks: u16,
    /// Definition-owned normalized mix color.
    pub mix: Vec3,
    /// Bound image and its pixel size; present when the surfaces include textured faces.
    pub image: Option<(Handle<Image>, UVec2)>,
    /// Posed actor and geometry of a live pool; absent for poses fixed at binding.
    pub live: Option<(Entity, Arc<JointGeometry>)>,
}

/// Draws an actor's posed joint mesh faces under a definition path.
///
/// [`spawn`] creates it beneath the effect owner. [`advance`] owns the faces
/// and `age` and rewrites the meshes of the child entities. The age pauses
/// with the battle scene.
#[derive(Component)]
pub(crate) struct ShardPool {
    /// Scene-owned root supplying pause and cancellation state.
    root: Entity,
    /// Pool-owned faces in source order.
    shards: Vec<Shard>,
    /// Source surfaces and corner counts, parallel to `shards`.
    surfaces: Vec<(JointSurface, usize)>,
    /// Definition-owned face motion.
    path: &'static dyn ShardPath,
    /// Definition-owned draw count in battle frames.
    ticks: u16,
    /// Definition-owned normalized mix color.
    mix: Vec3,
    /// Bound image size in pixels; zero without textured faces.
    size: Vec2,
    /// Pool-owned mesh of the textured faces.
    textured: Option<Handle<Mesh>>,
    /// Pool-owned mesh of the colored faces.
    colored: Option<Handle<Mesh>>,
    /// Controller-owned draw index, zero at birth.
    age: u16,
    /// Posed actor and geometry of a live pool; absent for poses fixed at binding.
    live: Option<(Entity, Arc<JointGeometry>)>,
}

/// Poses the faces of the joints that `frames` cover in native integer units.
///
/// Joint `j` follows frame `j + 1`; frame zero is the motion root. A face's
/// centroid is the truncated mean of its corners; corners keep their offsets
/// from it. Faces keep the geometry's order, with zero mix and path values.
pub(crate) fn pose(geometry: &JointGeometry, frames: &[GlobalTransform]) -> Result<Vec<Shard>> {
    let mut shards = Vec::with_capacity(geometry.faces());
    for (joint, faces) in geometry.joints.iter().enumerate() {
        let Some(frame) = frames.get(joint + 1) else {
            break;
        };
        for face in faces {
            let mut world = [IVec3::ZERO; 4];
            for (corner, source) in world.iter_mut().zip(&face.corners).take(face.count) {
                let [x, y, z] = source.map(f32::from);
                // Native joint-local axes convert to Bevy as (x, -y, -z); the
                // posed Bevy point converts back to native battle units.
                let point =
                    frame.transform_point(Vec3::new(x, -y, -z) * BATTLE_SCALE) / BATTLE_SCALE;
                ensure!(point.is_finite(), "shard pool corner is non-finite");
                *corner = IVec3::new(
                    point.x.round() as i32,
                    -point.y.round() as i32,
                    -point.z.round() as i32,
                );
            }
            let count = i32::try_from(face.count)?;
            ensure!(
                count == 3 || count == 4,
                "shard pool face corner count is invalid"
            );
            let sum: IVec3 = world.iter().take(face.count).copied().sum();
            // Integer division truncates toward zero, as the original's signed mean.
            let centroid = sum / count;
            let mut corners = [IVec3::ZERO; 4];
            for (relative, corner) in corners.iter_mut().zip(&world).take(face.count) {
                *relative = *corner - centroid;
            }
            shards.push(Shard {
                centroid,
                corners,
                mix: 0,
                values: [0; 2],
            });
        }
    }
    Ok(shards)
}

/// Starts a bound shard pool that draws its first frame from the next render.
///
/// Errors leave no entity.
pub(crate) fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ModelMaterial>,
    root: Entity,
    owner: Entity,
    birth: ShardBirth,
) -> Result<()> {
    let ShardBirth {
        shards,
        offset,
        surfaces,
        path,
        ticks,
        mix,
        image,
        live,
    } = birth;
    let size = image
        .as_ref()
        .map_or(Vec2::ZERO, |(_, size)| size.as_vec2());
    let (textured, colored) = build(&shards, &surfaces, mix, offset, size)?;
    let mut pool = ShardPool {
        root,
        shards,
        surfaces,
        path,
        ticks,
        mix,
        size,
        textured: None,
        colored: None,
        age: 0,
        live,
    };
    let entity = commands
        .spawn((Transform::IDENTITY, Visibility::Inherited, ChildOf(owner)))
        .id();
    let layer = RenderLayers::layer(SceneLayer::Battle.id());
    let parts = [(textured, image.map(|(image, _)| image)), (colored, None)];
    for (index, (mesh, image)) in parts.into_iter().enumerate() {
        let Some(mesh) = mesh else {
            continue;
        };
        let textured = index == 0;
        ensure!(
            !textured || image.is_some(),
            "shard pool textured faces require an image"
        );
        // Index-zero texels are transparent, as in the original's textured packets.
        let blend = if textured {
            AlphaMode::Mask(0.5)
        } else {
            AlphaMode::Opaque
        };
        let mut material = ModelMaterial::new(blend, 1.0, 0.0, image);
        material.set_lighting_mode(ModelLightingMode::Unlit);
        let handle = meshes.add(mesh);
        if textured {
            pool.textured = Some(handle.clone());
        } else {
            pool.colored = Some(handle.clone());
        }
        commands.spawn((
            Mesh3d(handle),
            MeshMaterial3d(materials.add(material)),
            Transform::IDENTITY,
            Visibility::Inherited,
            // World-space vertices change on each battle frame, so a birth-time bound cannot cull this mesh.
            NoFrustumCulling,
            layer.clone(),
            ChildOf(entity),
        ));
    }
    commands.entity(entity).insert(pool);
    Ok(())
}

/// Advances shard pools on battle frames after actor publication and before effect births.
///
/// Pause and pending action cancellation hold the pool. Each unpaused frame
/// advances the draw index, poses a live pool's faces again from the actor's
/// fixed model points, lets the path update the faces and rewrites the meshes.
/// A path error logs and removes the pool so effect completion can continue;
/// a live pool whose actor or points disappear retires.
pub(crate) fn advance(
    mut commands: Commands,
    roots: Query<(Option<&TimerHolds>, Option<&PlaybackFault>)>,
    actors: Query<&ModelPoints>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut pools: Query<(Entity, &mut ShardPool)>,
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
        if pool.age >= pool.ticks {
            commands.entity(entity).despawn();
            continue;
        }
        if let Some((actor, geometry)) = &pool.live {
            let Some(frames) = actors
                .get(*actor)
                .ok()
                .and_then(|points| points.fixed.as_ref())
            else {
                commands.entity(entity).despawn();
                continue;
            };
            let posed = match pose(geometry, frames) {
                Ok(posed) => posed,
                Err(error) => {
                    error!("Battle shard pool aborted: {error:#}");
                    commands.entity(entity).despawn();
                    continue;
                }
            };
            // The joint count fixes the face count, so the faces stay parallel.
            for (shard, posed) in pool.shards.iter_mut().zip(posed) {
                shard.centroid = posed.centroid;
                shard.corners = posed.corners;
            }
        }
        if let Err(error) = redraw(&mut pool, &mut meshes) {
            error!("Battle shard pool aborted: {error:#}");
            commands.entity(entity).despawn();
        }
    }
}

/// Updates the faces for the pool's current draw and rewrites both meshes.
fn redraw(pool: &mut ShardPool, meshes: &mut Assets<Mesh>) -> Result<()> {
    let age = pool.age;
    let offset = pool.path.update(&mut pool.shards, age)?;
    let (textured, colored) = build(&pool.shards, &pool.surfaces, pool.mix, offset, pool.size)?;
    for (handle, built) in [(&pool.textured, textured), (&pool.colored, colored)] {
        let (Some(handle), Some(built)) = (handle, built) else {
            continue;
        };
        let mut mesh = meshes
            .get_mut(handle)
            .context("shard pool mesh is absent")?;
        *mesh = built;
    }
    Ok(())
}

/// Builds the textured and colored world-space meshes of a draw.
///
/// `offset` is the draw's native root offset. A mesh is absent when the pool
/// has no faces of its kind.
fn build(
    shards: &[Shard],
    surfaces: &[(JointSurface, usize)],
    mix: Vec3,
    offset: IVec3,
    size: Vec2,
) -> Result<(Option<Mesh>, Option<Mesh>)> {
    ensure!(
        shards.len() == surfaces.len(),
        "shard pool surfaces differ from its faces"
    );
    let mut textured = Vertices::default();
    let mut colored = Vertices::default();
    for (shard, (surface, count)) in shards.iter().zip(surfaces) {
        // The Q12 mix weight saturates at 0x1000.
        let weight = (shard.mix.clamp(0, 0x1000) as f32) / 4096.0;
        let blend = |rgb: Vec3| rgb * (1.0 - weight) + mix * 255.0 * weight;
        let order: &[usize] = if *count == 4 { &QUAD } else { &TRIANGLE };
        for corner in order {
            let local = shard
                .corners
                .get(*corner)
                .context("shard corner is absent")?;
            let native = shard.centroid + *local + offset;
            // Native battle axes convert to Bevy as (x, -y, -z).
            let position =
                Vec3::new(native.x as f32, -native.y as f32, -native.z as f32) * BATTLE_SCALE;
            match surface {
                JointSurface::Textured { uv, gray } => {
                    let [u, v] = uv.get(*corner).context("shard UV is absent")?;
                    // Texture modulation doubles the packet color: byte 128 is neutral.
                    let color = (blend(Vec3::splat(f32::from(*gray))) * 2.0)
                        .min(Vec3::splat(255.0))
                        / 255.0;
                    textured.positions.push(position.to_array());
                    textured.colors.push(color.extend(1.0).to_array());
                    textured.uvs.push([
                        (f32::from(*u) + 0.5) / size.x.max(1.0),
                        (f32::from(*v) + 0.5) / size.y.max(1.0),
                    ]);
                }
                JointSurface::Colored { rgb } => {
                    let [r, g, b] = rgb.get(*corner).context("shard color is absent")?;
                    let color =
                        blend(Vec3::new(f32::from(*r), f32::from(*g), f32::from(*b))) / 255.0;
                    colored.positions.push(position.to_array());
                    colored.colors.push(color.extend(1.0).to_array());
                    colored.uvs.push([0.0, 0.0]);
                }
            }
        }
    }
    Ok((textured.mesh()?, colored.mesh()?))
}

/// Collects the expanded vertices of a mesh.
#[derive(Default)]
struct Vertices {
    /// World positions in Bevy units.
    positions: Vec<[f32; 3]>,
    /// Normalized vertex colors.
    colors: Vec<[f32; 4]>,
    /// Normalized texture coordinates.
    uvs: Vec<[f32; 2]>,
}

impl Vertices {
    /// Builds a triangle-list mesh, or `None` without vertices.
    fn mesh(self) -> Result<Option<Mesh>> {
        if self.positions.is_empty() {
            return Ok(None);
        }
        ensure!(
            self.positions
                .iter()
                .all(|position| position.iter().all(|value| value.is_finite())),
            "shard pool geometry is non-finite"
        );
        let count = self.positions.len();
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all());
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; count]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.colors);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs);
        Ok(Some(mesh))
    }
}

impl LastSample for ShardPool {
    fn last_sample(&self) -> bool {
        self.age.saturating_add(1) >= self.ticks
    }
}
