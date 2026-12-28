//! Gives the walking actor of the world map the figure of the party leader.
//!
//! The Cloud actor keeps its script identity for every leader. It shows the
//! world model of Tifa or Cid and the field figure of any other leader.

use super::load::load_leader;
use super::presentation::ActorBinding;
use super::{ModelCatalog, WorldAppearance, WorldModel};
use lifestream_app::game::GameMemory;
use lifestream_app::vfs::VFS;
use lifestream_render::model::{figure::usual, ModelMaterial};

use bevy::prelude::*;
use lifestream_formats::CharacterId;
use log::error;

/// Applies a changed leader before the actors of the frame are reconciled.
///
/// The figure loads when a leader first needs it. An actor with the old
/// figure is removed, and the reconciliation spawns it again.
pub(super) fn follow(
    vfs: Res<VFS>,
    memory: Res<GameMemory>,
    mut appearance: ResMut<WorldAppearance>,
    mut catalog: ResMut<ModelCatalog>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ModelMaterial>>,
    mut clips: ResMut<Assets<AnimationClip>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
    actors: Query<(Entity, &ActorBinding)>,
    mut commands: Commands,
) {
    let leader = memory
        .memory
        .leader()
        .filter(|leader| *leader != CharacterId::Cloud);
    if appearance.leader == leader {
        return;
    }
    appearance.leader = leader;
    if let Some(leader) = leader {
        let model = match leader {
            CharacterId::Tifa => Some(WorldModel::Tifa),
            CharacterId::Cid => Some(WorldModel::Cid),
            _ => None,
        };
        let definition = model.and_then(|model| catalog.definitions.get(&model).cloned());
        if catalog.leaders.iter().any(|(id, _)| *id == leader) {
            // The figure is ready.
        } else if let Some(assets) = definition {
            catalog.leaders.push((leader, assets));
        } else {
            let Some(figure) = usual(leader) else {
                return;
            };
            match load_leader(
                &vfs.vfs,
                figure,
                &mut images,
                &mut meshes,
                &mut materials,
                &mut clips,
                &mut graphs,
            ) {
                Ok(assets) => catalog.leaders.push((leader, assets)),
                Err(error) => {
                    error!("World figure of {leader:?} does not load: {error:#}");
                    return;
                }
            }
        }
    }
    for (entity, binding) in &actors {
        if binding.model == WorldModel::Cloud {
            commands.entity(entity).despawn();
        }
    }
}
