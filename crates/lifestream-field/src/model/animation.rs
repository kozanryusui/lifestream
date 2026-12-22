//! Field model animation clip loading.
//!
//! Loading selects field assets and graph nodes. Model conversion supplies the
//! authored endpoint policy; [`crate::animation`] owns runtime playback.

use super::cast::load_clip;
use super::{FieldModel, FieldModelAnimationRootJoint, FieldModelJoint};
use crate::Field;
use bevy::prelude::*;
use lifestream_app::vfs::VFS;
use lifestream_formats::fld::ModelData;
use lifestream_render::model::animation::{self, ClipEnd};
use lifestream_render::model::figure::Figure;
use log::{debug, error, warn};

/// Stores loaded animation-graph node indices for a field model.
///
/// The model loader produces this component after reading the field model's
/// animation list. Runtime animation systems consume it when resolving raw
/// animation ids to Bevy graph nodes and clip lengths.
#[derive(Component)]
pub struct FieldModelAnimationList {
    /// Maps raw field animation ids to Bevy animation-graph nodes.
    pub animation_indices: Vec<AnimationNodeIndex>,
    /// Last frame index of each clip in model frames, in the same order as
    /// [`Self::animation_indices`].
    pub last_frames: Vec<u16>,
}

/// Loads the animations for all field models.
pub(super) fn field_models_load_animations(
    mut commands: Commands,
    mut animations: ResMut<Assets<AnimationClip>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
    vfs: Res<VFS>,
    field: Res<Field>,
    field_models: Query<(Entity, &FieldModel), Without<FieldModelAnimationRootJoint>>,
    children: Query<&Children>,
    joints: Query<&FieldModelJoint>,
    root_joints: Query<(Entity, &FieldModelAnimationRootJoint), Without<FieldModel>>,
) {
    for (field_model_id, model) in field.fld.models.iter().enumerate() {
        // Pick out the right entity for this field model ID.
        let Some((field_model_entity, _)) =
            field_models.iter().find(|(_, m)| m.id == field_model_id)
        else {
            error!("Field model {} not found", field_model_id);
            continue;
        };

        // The field model must have an animation root joint, so pick that out as well.
        let Some((root_joint_entity, _)) = root_joints
            .iter()
            .find(|(_, m)| m.field_model_id == field_model_id)
        else {
            error!(
                "Animation root joint entity for model {} not found",
                field_model_id
            );
            continue;
        };

        let namespace = namespace(&field.fld.name, field_model_id);
        animation::bind(
            &mut commands,
            &namespace,
            field_model_entity,
            root_joint_entity,
            children
                .iter_descendants(field_model_entity)
                .filter_map(|entity| joints.get(entity).ok().map(|joint| (joint.index, entity))),
        );

        let (graph, list) = field_model_clips(
            &vfs,
            &mut animations,
            &namespace,
            model,
            field.cast.figure(field_model_id),
        );
        commands
            .entity(field_model_entity)
            .insert(AnimationPlayer::default())
            .insert(AnimationGraphHandle(graphs.add(graph)))
            .insert(list);
    }
}

/// Returns the prefix of the animation target names of a field model.
pub(super) fn namespace(field_name: &str, field_model_id: usize) -> String {
    format!("{field_name}_{field_model_id}")
}

/// Loads the clips of a model for the figure that draws it.
pub(super) fn field_model_clips(
    vfs: &VFS,
    animations: &mut Assets<AnimationClip>,
    namespace: &str,
    model: &ModelData,
    figure: Option<&'static Figure>,
) -> (AnimationGraph, FieldModelAnimationList) {
    // Animation ids are stored in field-model order for runtime playback requests.
    let mut graph = AnimationGraph::new();
    let mut animation_indices = Vec::<AnimationNodeIndex>::with_capacity(model.animations.len());
    let mut last_frames = Vec::<u16>::with_capacity(model.animations.len());

    for animation in model.animations.iter() {
        debug!("Animation {}", animation.name);
        let a_name = animation.name.split('.').next().unwrap_or(&animation.name);
        let a = match load_clip(vfs, model, figure, a_name) {
            Ok(a) => a,
            Err(error) => {
                if figure.is_some() {
                    warn!(
                        "Clip {a_name} of model {} does not convert: {error:#}",
                        model.name
                    );
                }
                continue;
            }
        };
        debug!("Loaded A file {}.a for model {}", a_name, model.name);

        let animation_clip = match animation::convert(&a, 1.0, namespace, ClipEnd::Authored) {
            Ok(clip) => clip,
            Err(error) => {
                warn!(
                    "Invalid animation {} on model {}: {error:#}",
                    animation.name, model.name
                );
                continue;
            }
        };

        // All animations are on the same level without child or sub animations, so tie them all to the graph root.
        animation_indices.push(graph.add_clip(animations.add(animation_clip), 1.0, graph.root));
        last_frames.push(u16::try_from(a.frames.len().saturating_sub(1)).unwrap_or(u16::MAX));
    }
    (
        graph,
        FieldModelAnimationList {
            animation_indices,
            last_frames,
        },
    )
}
