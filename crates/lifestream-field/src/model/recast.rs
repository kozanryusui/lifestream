//! Changes the characters of a loaded field when the leader changes.
//!
//! The PHS and scripted party selections change the leader while the field
//! waits. When the field runs again, the models of the affected characters get
//! the skeleton, meshes and clips of the new figures. Their roots stay, and
//! with them position, facing, display offset, lights, script visibility and
//! the animation state.

use super::animation::{field_model_clips, namespace, FieldModelAnimationList};
use super::cast::FieldCast;
use super::loader::{prepare_field_model, FieldModelLoader, FieldModelRoot};
use super::material::FieldModelMaterial;
use super::{FieldModel, FieldModelJoints};
use crate::animation::{field_animation_resume_clip, FieldAnimationState, FieldScriptVisibility};
use crate::{field_running, Field, FieldFrameSystems};
use lifestream_app::game::GameMemory;
use lifestream_app::vfs::VFS;
use lifestream_render::model::animation;

use bevy::{ecs::system::SystemParam, mesh::skinning::SkinnedMeshInverseBindposes, prelude::*};
use log::error;

/// Asset storage that receives the models of the new figures.
#[derive(SystemParam)]
struct ModelAssets<'w> {
    /// Skinned meshes.
    meshes: ResMut<'w, Assets<Mesh>>,
    /// Model materials.
    materials: ResMut<'w, Assets<FieldModelMaterial>>,
    /// Decoded textures.
    images: ResMut<'w, Assets<Image>>,
    /// Bind poses of the skinned meshes.
    bindposes: ResMut<'w, Assets<SkinnedMeshInverseBindposes>>,
    /// Converted clips.
    clips: ResMut<'w, Assets<AnimationClip>>,
    /// Animation graphs of the models.
    graphs: ResMut<'w, Assets<AnimationGraph>>,
}

/// Rebuilds the models whose figure depends on a changed leader.
///
/// Runs at the start of the fixed field frame, before the scripts. A model
/// whose files do not load keeps its old figure. A scene that rests the party
/// of the player keeps the figures of the loaded field.
fn field_models_recast(
    mut commands: Commands,
    vfs: Res<VFS>,
    memory: Res<GameMemory>,
    mut field: ResMut<Field>,
    mut assets: ModelAssets,
    mut models: Query<(
        Entity,
        &FieldModel,
        &FieldModelJoints,
        &mut FieldAnimationState,
        Option<&mut FieldScriptVisibility>,
    )>,
) {
    if memory.memory.party_rests() || memory.memory.leader() == field.cast.leader {
        return;
    }
    let cast = FieldCast::new(&field.fld, &memory.memory);
    for (root, model, joints, mut state, visibility) in &mut models {
        let figure = cast.figure(model.id);
        let same = match (figure, field.cast.figure(model.id)) {
            (Some(new), Some(old)) => std::ptr::eq(new, old),
            (None, None) => true,
            _ => false,
        };
        let Some(data) = field.fld.models.get(model.id).filter(|_| !same) else {
            continue;
        };
        let payload = match prepare_field_model(&vfs, data, figure) {
            Ok(payload) => payload,
            Err(error) => {
                error!("Field model {} keeps its character: {error:#}", data.name);
                continue;
            }
        };
        commands
            .entity(joints.rotation)
            .despawn_related::<Children>();
        let skeleton = FieldModelLoader {
            commands: &mut commands,
            mesh_assets: &mut assets.meshes,
            field_model_materials: &mut assets.materials,
            images: &mut assets.images,
            skinned_mesh_inverse_bindposes_assets: &mut assets.bindposes,
        }
        .spawn_skeleton(
            &FieldModelRoot {
                entity: root,
                model: *model,
                joints: *joints,
            },
            data,
            payload,
        );
        let namespace = namespace(&field.fld.name, model.id);
        if let Some((animation_root, bones)) = skeleton.split_first() {
            animation::bind(
                &mut commands,
                &namespace,
                root,
                *animation_root,
                bones.iter().copied().enumerate(),
            );
        }
        let (graph, list): (AnimationGraph, FieldModelAnimationList) =
            field_model_clips(&vfs, &mut assets.clips, &namespace, data, figure);
        let mut player = AnimationPlayer::default();
        field_animation_resume_clip(&mut player, &list, &mut state);
        commands.entity(root).insert((
            player,
            AnimationGraphHandle(assets.graphs.add(graph)),
            list,
        ));
        // The new meshes take the script visibility in this frame.
        if let Some(mut visibility) = visibility {
            visibility.set_changed();
        }
    }
    field.cast = cast;
}

/// Registers the change of figures before the frame's scripts.
pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        FixedUpdate,
        field_models_recast
            .before(FieldFrameSystems::InputArbitration)
            .run_if(field_running),
    );
}
