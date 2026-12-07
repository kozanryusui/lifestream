//! Publishes auxiliary model placement on the fixed battle clock.
//!
//! Effect births provide immutable world poses or camera-local poses.
//! Auxiliary lifetime advancement selects their age before [`advance`]
//! publishes the fixed samples of world poses. Camera-local poses follow the
//! camera: [`follow_view`] composes them with the fixed view endpoints of the
//! scene's effect camera program, or of the scene rig when no program owns the
//! view, after camera programs decode. Actor point publication consumes those
//! samples, and presentation interpolates them.

use super::AuxiliaryLifetime;
use crate::{
    camera::{scene::CameraRig, words::WordCamera},
    presentation::{fault::PresentationFault, TransformSamples},
};

use bevy::prelude::*;
use log::error;
use std::sync::Arc;

/// Holds effect-sampled poses for an auxiliary model's lifetime.
#[derive(Component)]
pub(crate) struct AuxiliaryPlacement {
    /// Birth-owned Bevy poses at 15 Hz; the final pose holds until removal.
    ///
    /// The poses are world poses, or camera-local poses with [`ViewPlacement`].
    pub samples: Arc<[Transform]>,
}

impl AuxiliaryPlacement {
    /// Returns the pose of a model age; ages past the final pose hold it.
    fn sample(&self, age: u16) -> Option<&Transform> {
        self.samples
            .get(usize::from(age))
            .or_else(|| self.samples.last())
    }
}

/// Marks an auxiliary model whose poses are camera-local offsets and rotations.
///
/// Auxiliary spawning inserts it for effect models that follow the camera;
/// [`follow_view`] owns their fixed samples until removal.
#[derive(Component)]
pub(crate) struct ViewPlacement;

/// Selects placement of world poses after auxiliary lifetime advancement and before actor points.
///
/// Held ages collapse interpolation to the current pose. Exhausted paths retain
/// their final pose while the model stream continues. Camera-local poses wait
/// for [`follow_view`]. Missing samples log and remove the hierarchy so no
/// presentation tail can remain blocked.
pub(crate) fn advance(
    mut commands: Commands,
    mut models: Query<
        (
            Entity,
            &ChildOf,
            &AuxiliaryLifetime,
            &AuxiliaryPlacement,
            &mut TransformSamples,
        ),
        Without<ViewPlacement>,
    >,
) {
    for (entity, parent, lifetime, placement, mut pose) in &mut models {
        let Some(sample) = placement.sample(lifetime.age) else {
            abort(
                &mut commands,
                entity,
                parent,
                "auxiliary placement is empty",
            );
            continue;
        };
        pose.previous = pose.current;
        pose.current = *sample;
    }
}

/// Places camera-local models in [`FixedUpdate`] after camera programs decode and before points republish.
///
/// The previous and current poses compose with the matching fixed view
/// endpoints of the effect camera program of the current battle frame, so
/// presentation interpolates the model with the camera. Without a program the
/// rig's endpoints apply, which the scene camera advances later in the update. Camera offset, rotation and pan tracks do not move
/// the model. Missing samples, a missing rig or an invalid view log and remove
/// the hierarchy so no presentation tail can remain blocked.
pub(crate) fn follow_view(
    mut commands: Commands,
    rigs: Query<(Entity, &CameraRig)>,
    words: Query<&WordCamera>,
    mut models: Query<
        (
            Entity,
            &ChildOf,
            &AuxiliaryLifetime,
            &AuxiliaryPlacement,
            &mut TransformSamples,
        ),
        With<ViewPlacement>,
    >,
) {
    for (entity, parent, lifetime, placement, mut pose) in &mut models {
        let Some(current) = placement.sample(lifetime.age) else {
            abort(
                &mut commands,
                entity,
                parent,
                "auxiliary placement is empty",
            );
            continue;
        };
        let previous = placement
            .sample(lifetime.age.saturating_sub(1))
            .unwrap_or(current);
        let Some((root, rig)) = rigs.iter().find(|(root, _)| *root == lifetime.root) else {
            abort(
                &mut commands,
                entity,
                parent,
                "auxiliary camera rig is absent",
            );
            continue;
        };
        let views = match words.iter().find(|camera| camera.root == root) {
            Some(camera) => camera.fixed_views(rig),
            None => Ok([rig.samples.previous, rig.samples.current]),
        };
        let Ok([previous_view, current_view]) = views else {
            abort(
                &mut commands,
                entity,
                parent,
                "auxiliary camera view is invalid",
            );
            continue;
        };
        pose.previous = previous_view.mul_transform(*previous);
        pose.current = current_view.mul_transform(*current);
    }
}

/// Logs a placement failure, faults the owner and removes the model hierarchy.
fn abort(commands: &mut Commands, entity: Entity, parent: &ChildOf, description: &str) {
    error!("Battle auxiliary model aborted: {description}");
    commands.entity(parent.parent()).insert(PresentationFault {
        description: description.to_owned(),
    });
    commands.entity(entity).despawn();
}
