//! Owns Kujata's lightning pool and its ribbon presentation.
//!
//! An effect birth supplies the effect frame and the ribbon texture. The
//! controller runs the first pool pass at birth and a pass on every unpaused
//! fixed update; presentation writes the last pass's quads. Removing the
//! invocation cancels geometry and its asset handles.

mod geometry;
pub(crate) mod graph;

use crate::effect::runtime::result::LastSample;
use crate::{
    catalog::BATTLE_SCALE, clock::BattleTime, effect::recipe::LightningRecipe,
    presentation::action::PlaybackFault, turn::clock::TimerHolds,
};
use graph::{LightningPool, Quad, DRAW_AGES};
use lifestream_render::layer::SceneLayer;
use lifestream_render::model::ModelMaterial;

use anyhow::Result;
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::{NoFrustumCulling, RenderLayers},
    mesh::PrimitiveTopology,
    prelude::*,
};
use log::error;
use rand::rngs::SmallRng;
use std::sync::Arc;

/// Retains the record pool and the effect frame until the graph's last drawn age.
///
/// [`spawn`] creates this beneath the effect invocation. [`advance`] runs a
/// pool pass per unpaused battle frame and retires the controller after graph
/// age 44; [`present`] draws the last pass.
#[derive(Component)]
pub(crate) struct Lightning {
    /// Scene-owned root supplying explicit pause and cancellation state.
    root: Entity,
    /// Birth-captured effect frame; pool coordinates are native frame-local values.
    frame: Transform,
    /// Record pool advanced once per battle frame.
    pub(crate) pool: LightningPool,
    /// Quads of the pass before the last, for render interpolation.
    previous: Vec<Quad>,
    /// Birth-normalized quad UVs in start-left, start-right, end-left, end-right order.
    uv: Arc<[[Vec2; 4]]>,
}

/// Supplies the effect frame, the ribbon texture and the pool's random source.
pub(crate) struct LightningBirth {
    /// Definition-owned ribbon blend and depth policy.
    pub recipe: LightningRecipe,
    /// Birth-captured effect frame in Bevy world units.
    pub frame: Transform,
    /// Definition-owned texture handle; absence selects untextured geometry.
    pub texture: Option<Handle<Image>>,
    /// Birth-normalized quad UVs in start-left, start-right, end-left, end-right order.
    pub uv: Arc<[[Vec2; 4]]>,
    /// Random source seeded from the invocation.
    pub random: SmallRng,
}

impl Lightning {
    /// Converts a native frame-local point to Bevy world units.
    ///
    /// Native Y and Z point opposite to Bevy's, and a native unit is
    /// [`BATTLE_SCALE`] world units.
    fn world(&self, point: [i16; 3]) -> Vec3 {
        let local = Vec3::new(
            f32::from(point[0]),
            -f32::from(point[1]),
            -f32::from(point[2]),
        ) * BATTLE_SCALE;
        self.frame.translation + self.frame.rotation * local
    }

    /// Returns the world position of the tip sprite a branch births in the last pass.
    ///
    /// `branch` counts the branches in creation order. `None` means the branch
    /// births no tip sprite in that pass.
    pub(crate) fn tip(&self, branch: usize) -> Option<Vec3> {
        self.pool
            .tips
            .iter()
            .find(|(owner, _)| *owner == branch)
            .map(|(_, point)| self.world(*point))
    }

    /// Returns the pattern and world point of every linked record, in pool order.
    ///
    /// The ice transition pairs these points with the crystal's triangles.
    pub(crate) fn endpoints(&self) -> Vec<(usize, Vec3)> {
        self.pool
            .transition_points()
            .into_iter()
            .map(|(pattern, point)| (pattern, self.world(point)))
            .collect()
    }
}

/// Creates the pool controller and its ribbon geometry beneath the graph's effect owner.
///
/// Runs the pool pass of the birth frame. Owner removal releases the mesh and
/// material handles; root return leaves the finite graph active.
pub(crate) fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ModelMaterial>,
    root: Entity,
    owner: Entity,
    birth: LightningBirth,
) -> Result<()> {
    let LightningBirth {
        recipe,
        frame,
        texture,
        uv,
        random,
    } = birth;
    let mut pool = LightningPool::new(random);
    // The pass of the birth frame runs at once, as the original runs a
    // callback in the frame that registers it.
    pool.pass()?;
    let graph = Lightning {
        root,
        frame,
        pool,
        previous: Vec::new(),
        uv,
    };
    let material = recipe.blend.material(texture, &recipe.depth);
    commands.spawn((
        graph,
        Mesh3d(meshes.add(Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::all(),
        ))),
        MeshMaterial3d(materials.add(material)),
        Transform::IDENTITY,
        Visibility::Hidden,
        NoFrustumCulling,
        RenderLayers::layer(SceneLayer::Battle.id()),
        ChildOf(owner),
    ));
    Ok(())
}

/// Runs a pool pass per unpaused battle frame after actor points and before effect births.
///
/// Pause holds the pool. A graph whose last drawn age has passed retires.
/// Missing mesh handles or pool faults log and remove the controller.
pub(crate) fn advance(
    mut commands: Commands,
    roots: Query<(Option<&TimerHolds>, Option<&PlaybackFault>)>,
    meshes: Res<Assets<Mesh>>,
    mut graphs: Query<(Entity, &Mesh3d, &mut Lightning)>,
) {
    for (entity, mesh, mut graph) in &mut graphs {
        if meshes.get(&mesh.0).is_none() {
            error!("Battle lightning aborted: mesh is absent");
            commands.entity(entity).despawn();
            continue;
        }
        let Ok((holds, fault)) = roots.get(graph.root) else {
            commands.entity(entity).despawn();
            continue;
        };
        if fault.is_some() || holds.is_some_and(|holds| holds.paused) {
            continue;
        }
        if graph.pool.age >= DRAW_AGES {
            commands.entity(entity).despawn();
            continue;
        }
        graph.previous = graph.pool.quads.clone();
        if let Err(error) = graph.pool.pass() {
            error!("Battle lightning aborted: {error:#}");
            commands.entity(entity).despawn();
        }
    }
}

/// Presents graph ribbons after hierarchy propagation and before visibility checks.
pub(crate) fn present(
    mut commands: Commands,
    time: BattleTime,
    roots: Query<&TimerHolds>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut graphs: Query<(
        Entity,
        &Lightning,
        &Mesh3d,
        &mut GlobalTransform,
        &mut Visibility,
    )>,
) {
    for (entity, graph, mesh, mut transform, mut visibility) in &mut graphs {
        *visibility = Visibility::Hidden;
        let Some(mut mesh) = meshes.get_mut(&mesh.0) else {
            error!("Battle lightning aborted: mesh is absent");
            commands.entity(entity).despawn();
            continue;
        };
        let fraction = if roots.get(graph.root).is_ok_and(|holds| holds.paused) {
            1.0
        } else {
            time.overstep_fraction()
        };
        match geometry::write(&mut mesh, graph, fraction) {
            Ok(true) => {
                *transform = GlobalTransform::IDENTITY;
                *visibility = Visibility::Inherited;
            }
            Ok(false) => {}
            Err(error) => {
                error!("Battle lightning aborted: {error:#}");
                commands.entity(entity).despawn();
            }
        }
    }
}

impl LastSample for Lightning {
    fn last_sample(&self) -> bool {
        self.pool.age >= DRAW_AGES
    }
}
