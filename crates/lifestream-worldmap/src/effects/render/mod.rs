//! Defines DFX palette materials and reconciles scene particle meshes.
//!
//! Render entities borrow immutable material rows. [`WorldEffects`] owns live
//! particle records. Each particle mesh despawns on world exit.

mod load;
mod present;

pub(crate) use load::load;
pub(crate) use present::present;

use super::{WorldBlend, WorldEffects};
use crate::{session::WorldSimulation, vm::WorldRuntime, WorldSceneEntity};
use lifestream_app::game::GameRandom;
use lifestream_render::model::UnlitMaterial;

use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology, prelude::*};
use log::error;

/// Palette rows required by the DFX atlas.
const DFX_PALETTE_COUNT: usize = 26;

/// Retains DFX palette materials and source-image scale for active particles.
#[derive(Clone, Resource)]
pub(crate) struct EffectAssets {
    /// Material variants for each DFX palette row.
    pub materials: [PaletteMaterials; DFX_PALETTE_COUNT],
    /// Reciprocal DFX atlas dimensions in inverse source pixels.
    pub uv_scale: Vec2,
}

/// Retains boot materials selected by a frame's typed blend mode.
#[derive(Clone)]
pub(crate) struct PaletteMaterials {
    /// Atlas material of [`WorldBlend::Half`].
    pub alpha: Handle<UnlitMaterial>,
    /// Atlas material of [`WorldBlend::Additive`].
    pub additive: Handle<UnlitMaterial>,
}

impl PaletteMaterials {
    /// Selects the material for a predefined frame blend.
    ///
    /// Returns [`None`] for [`WorldBlend::Opaque`], which no DFX frame uses.
    pub(super) fn for_blend(&self, blend: &WorldBlend) -> Option<Handle<UnlitMaterial>> {
        match blend {
            WorldBlend::Half => Some(self.alpha.clone()),
            WorldBlend::Additive => Some(self.additive.clone()),
            WorldBlend::Opaque => None,
        }
    }
}

/// Connects a Bevy mesh to a particle identity.
#[derive(Component)]
pub(crate) struct EffectBinding {
    /// Monotonic particle identity within the scene.
    pub id: u64,
    /// Geometry inputs of the latest mesh write; absent before the first write.
    pub written: Option<ParticleGeometry>,
}

/// Holds the inputs that a particle mesh write depends on.
#[derive(PartialEq)]
pub(crate) struct ParticleGeometry {
    /// Half width and half height in world units.
    pub size: [f32; 2],
    /// Atlas rectangle in source pixels: left, top, right, bottom.
    pub uv: [u8; 4],
    /// Vertex color in raw units where `128` is full intensity.
    pub color: [u8; 4],
    /// Whether the quad lies on the ground plane, which mirrors its atlas art.
    pub ground: bool,
}

/// Advances particles and recurring emitters once after the world VM phase.
pub(crate) fn tick(
    simulation: Res<WorldSimulation>,
    runtime: Res<WorldRuntime>,
    mut effects: ResMut<WorldEffects>,
    mut random: ResMut<GameRandom>,
) {
    if !simulation.running() {
        return;
    }
    if let Err(error) = effects.advance(
        &simulation,
        &runtime.state.configuration.selection.family,
        &mut random.rng,
        &runtime.state.configuration.selection.highwind,
    ) {
        error!("world particle operation failed: {error:#}");
    }
}

/// Creates or removes particle display meshes after fixed simulation.
pub(crate) fn reconcile(
    mut commands: Commands,
    bindings_query: Query<(Entity, &EffectBinding)>,
    effects: Res<WorldEffects>,
    assets: Res<EffectAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let bindings: Vec<_> = bindings_query
        .iter()
        .map(|(entity, binding)| (entity, binding.id))
        .collect();
    let mut remove = Vec::new();
    let mut spawn = Vec::new();
    for (entity, id) in &bindings {
        if !effects.particles.iter().any(|p| p.id == *id) {
            remove.push(*entity);
        }
    }
    for particle in &effects.particles {
        if bindings.iter().any(|(_, id)| *id == particle.id) {
            continue;
        }
        let frame = particle.display_frame;
        let Some(material) = assets
            .materials
            .get(usize::from(&frame.palette))
            .and_then(|row| row.for_blend(&frame.blend))
        else {
            error!("effect palette material is missing");
            return;
        };
        spawn.push((particle.id, material));
    }
    for entity in remove {
        commands.entity(entity).despawn();
    }
    for (id, material) in spawn {
        let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0; 3]; 6])
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 6])
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0; 2]; 6])
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0; 4]; 6]);
        let mesh = meshes.add(mesh);
        commands.spawn((
            WorldSceneEntity::new(),
            EffectBinding { id, written: None },
            Mesh3d(mesh),
            MeshMaterial3d(material),
            Transform::default(),
            Visibility::Hidden,
        ));
    }
}
