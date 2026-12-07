//! Presents ground shadows for supported visible world models.
//!
//! Boot owns the texture material; world entities own display quads. Physical terrain hits
//! supply ground height; shadow geometry never changes collision state.

mod definitions;
mod load;
mod material;
mod present;

pub(crate) use load::load;
pub(crate) use material::{WorldShadowMaterial, WorldShadowMaterialPlugin};
pub(crate) use present::present;
use present::supported;

use crate::{session::WorldSimulation, WorldSceneEntity};

use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology, prelude::*};
use lifestream_vm_world::entity::EntityRef;

/// Retains the shadow atlas material and its source pixel dimensions.
#[derive(Clone, Resource)]
pub(crate) struct ShadowAssets {
    /// Material shared by this scene's shadow quads.
    pub material: Handle<WorldShadowMaterial>,
    /// Source atlas width and height in texture pixels.
    pub size: Vec2,
}

/// Connects a shadow quad to its authoritative physical actor.
#[derive(Component)]
pub(crate) struct ShadowBinding {
    /// Stable logical actor identity.
    identity: EntityRef,
    /// Half extents and atlas rectangle of the latest mesh write; absent before the first write.
    written: Option<([f32; 2], [f32; 4])>,
}

/// Creates shadow quads for supported actor identities after model reconciliation.
pub(crate) fn reconcile(
    mut commands: Commands,
    bindings_query: Query<(Entity, &ShadowBinding)>,
    simulation: Res<WorldSimulation>,
    assets: Res<ShadowAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let bindings: Vec<_> = bindings_query
        .iter()
        .map(|(entity, binding)| (entity, binding.identity))
        .collect();
    let mut remove = Vec::new();
    let mut add = Vec::new();
    for (entity, identity) in &bindings {
        if !simulation.actors.contains_key(identity) {
            remove.push(*entity);
        }
    }
    for (identity, actor) in &simulation.actors {
        if !actor.model.as_ref().is_some_and(supported)
            || bindings.iter().any(|(_, id)| id == identity)
        {
            continue;
        }
        add.push((*identity, assets.material.clone()));
    }
    for entity in remove {
        commands.entity(entity).despawn();
    }
    for (identity, material) in add {
        let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0; 3]; 6])
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; 6])
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0; 2]; 6]);
        let mesh = meshes.add(mesh);
        commands.spawn((
            WorldSceneEntity::new(),
            ShadowBinding {
                identity,
                written: None,
            },
            Mesh3d(mesh),
            MeshMaterial3d(material),
            Transform::default(),
            Visibility::Hidden,
        ));
    }
}
