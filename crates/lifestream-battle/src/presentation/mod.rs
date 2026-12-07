//! Owns action playback and interpolates fixed battle transform samples.
//!
//! Fixed playback selects actor streams and retains resolved action scopes.
//! Actor and stage systems own transform samples. Presentation writes their
//! interpolated entity transforms in Update before hierarchy propagation.
//! Scene construction and discontinuities initialize both samples to the same pose.

pub(super) mod action;
pub(super) mod appearance;
pub(super) mod completion;
pub(super) mod cue;
pub(crate) mod fault;
pub(super) mod flash;
pub(super) mod groups;
pub(super) mod impact;
pub(super) mod numbers;
pub(super) mod resources;
pub(super) mod reveal;
pub(super) mod selection;
pub(super) mod sound;
pub(super) mod trail;

use crate::{actor, clock::BattleTime, BattlePostUpdate, BattleSystems, BattleUpdate};

use bevy::prelude::*;

/// Returns [`Visibility::Inherited`] for a shown entity and [`Visibility::Hidden`] otherwise.
///
/// Callers that write each frame pass the result to `set_if_neq` so unchanged
/// visibility does not mark the component changed.
pub(crate) fn shown(visible: bool) -> Visibility {
    if visible {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    }
}

/// Holds authoritative poses produced by battle fixed execution.
///
/// Stage and actor systems replace these samples once per battle frame. The
/// interpolation system consumes them until the next tick or scene teardown.
#[derive(Component)]
pub(super) struct TransformSamples {
    /// Pose before the latest tick in Bevy battle world or parent-local units.
    pub previous: Transform,
    /// Pose after the latest tick in the same coordinate space as the previous pose.
    pub current: Transform,
}

impl TransformSamples {
    /// Returns the pose at a finite fraction from zero through one between the fixed samples.
    ///
    /// Both sample rotations must be unit quaternions in the same coordinate space.
    pub(super) fn interpolated(&self, fraction: f32) -> Transform {
        Transform {
            translation: self
                .previous
                .translation
                .lerp(self.current.translation, fraction),
            rotation: self
                .previous
                .rotation
                .slerp(self.current.rotation, fraction),
            scale: self.previous.scale.lerp(self.current.scale, fraction),
        }
    }
}

/// Registers interpolation, result-number projection and sound submission.
///
/// [`interpolate`] runs in [`BattleSystems::Present`]. Number projection runs
/// in [`BattleSystems::Post`] after transform propagation, and sound
/// submission after actor points and cameras update.
pub(crate) fn configure(app: &mut App) {
    app.add_systems(BattleUpdate, interpolate.in_set(BattleSystems::Present))
        .add_systems(
            BattlePostUpdate,
            (
                numbers::project,
                sound::submit.after(actor::publish_presented),
            )
                .in_set(BattleSystems::Post),
        );
}

/// Presents the fixed samples in Update before hierarchy transform propagation.
pub(super) fn interpolate(
    time: BattleTime,
    mut transforms: Query<(&TransformSamples, &mut Transform)>,
) {
    let fraction = time.overstep_fraction();
    for (samples, mut transform) in &mut transforms {
        *transform = samples.interpolated(fraction);
    }
}
