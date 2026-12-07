//! Applies script visibility requests to field models.
//!
//! [`field_animation_apply_visibility`] stores each request as
//! [`FieldScriptVisibility`] on the model root in [`crate::FieldApply`].
//! [`field_animation_show_visibility`] copies the stored state to the model
//! meshes during entity processing, which skips the frame that starts a battle
//! or a map jump. The stored state persists across that frame, so the meshes
//! follow it when the field runs again.
//!
//! A model that the script shows draws its pose of the tick without
//! interpolation from the previous tick: a script that places and offsets a
//! hidden model, then shows it (field `elminn_2`, entity `item`, script 3),
//! does not show the way there.
//!
//! A mesh draws only when the script visibility and its KAWAI sub-object flag
//! ([`FieldModelSubObject::visible`]) are both set. The two states change
//! independently: field `mtcrl_3` entities `tama1` to `tama3` cycle their
//! sub-objects every frame while `VISI` keeps the model hidden.

use super::offset::FieldDisplayOffset;
use crate::body::FieldBody;
use crate::simulation::FieldSimulation;
use crate::vm::FieldScript;
use crate::{
    entity::FieldEntity,
    model::{FieldModelMeshEntities, FieldModelSubObject, FieldModelUnpresented},
};

use bevy::{ecs::message::MessageReader, prelude::*};
use lifestream_vm_field::EntityCommand;
use log::warn;

/// Holds the visibility that scripts last requested for a field model.
///
/// [`field_animation_apply_visibility`] writes it on the model root;
/// [`field_animation_show_visibility`] copies it to the model meshes.
#[derive(Component, Debug)]
pub(crate) struct FieldScriptVisibility {
    /// Whether the model meshes draw; a model without the component draws.
    pub(crate) visible: bool,
}

/// Stores routed visibility changes on the addressed field models.
pub(super) fn field_animation_apply_visibility(
    simulation: Res<FieldSimulation>,
    mut commands: Commands,
    mut visibility_messages: MessageReader<FieldScript<EntityCommand>>,
    field_models: Query<Entity, (With<FieldEntity>, With<FieldModelMeshEntities>)>,
) {
    for (entity_index, visible) in visibility_messages
        .read()
        .filter_map(|FieldScript(command)| match command {
            EntityCommand::SetEntityVisibility { entity, visible } => Some((entity, *visible)),
            _ => None,
        })
    {
        let Some(entity) = simulation
            .entity(entity_index)
            .and_then(|entity| field_models.get(entity).ok())
        else {
            warn!(
                "Failed to set visibility for entity {} because no field entity matches",
                entity_index
            );
            continue;
        };

        commands
            .entity(entity)
            .insert(FieldScriptVisibility { visible });
    }
}

/// Shows the field models that have not drawn yet in [`FixedUpdate`].
///
/// Runs at the end of the fixed animation chain, after the scripts and the
/// animation step of the frame. Each root marked [`FieldModelUnpresented`]
/// becomes visible and loses the marker; its meshes keep their own script and
/// sub-object visibility.
pub(super) fn field_animation_present_new_models(
    mut commands: Commands,
    mut models: Query<(Entity, &mut Visibility), With<FieldModelUnpresented>>,
) {
    for (entity, mut visibility) in &mut models {
        *visibility = Visibility::Inherited;
        commands.entity(entity).remove::<FieldModelUnpresented>();
    }
}

/// Sets [`Visibility`] on the skinned meshes of models whose script visibility changed.
///
/// Runs at field load and in the fixed frame's entity processing, after the
/// display offsets step. Meshes whose KAWAI sub-object is hidden stay hidden.
/// A shown model draws its [`FieldBody`] pose and display offset of this tick
/// without interpolation.
pub(super) fn field_animation_show_visibility(
    mut commands: Commands,
    mut field_models: Query<
        (
            &FieldScriptVisibility,
            &FieldModelMeshEntities,
            Option<&mut FieldBody>,
            Option<&mut FieldDisplayOffset>,
        ),
        Changed<FieldScriptVisibility>,
    >,
    sub_objects: Query<&FieldModelSubObject>,
) {
    for (script_visibility, mesh_entities, body, offset) in &mut field_models {
        if script_visibility.visible {
            if let Some(mut body) = body {
                let (position, facing) = (body.position, body.facing);
                body.place(position);
                body.face(facing);
            }
            if let Some(mut offset) = offset {
                offset.snap();
            }
        }
        for mesh_entity in &mesh_entities.meshes {
            let sub_object_visible = sub_objects
                .get(*mesh_entity)
                .map_or(true, |sub_object| sub_object.visible);
            let visibility = if script_visibility.visible && sub_object_visible {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            commands.entity(*mesh_entity).insert(visibility);
        }
    }
}
