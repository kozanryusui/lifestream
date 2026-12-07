//! Owns finite camera offset, view rotation and focal-length tracks beneath effect scopes.
//!
//! Effect execution creates tracks at display age zero. Fixed execution advances
//! existing tracks before effect births. Camera presentation sums their offsets
//! over the action view, rolls the result by their world rotations and applies
//! focal lengths to the projection. Scope removal cancels the contribution;
//! exhaustion removes the track and permits its effect owner to drain.

mod definition;
pub(crate) mod focal;
pub(crate) mod pan;

/// Supplies camera track definitions to effect programs and presentation.
pub use definition::{CameraLift, CameraOffset, CameraRecipe};

use super::scene::CameraRig;
use crate::effect::runtime::result::LastSample;
use crate::{presentation::action::PlaybackFault, turn::clock::TimerHolds};

use bevy::prelude::*;
use log::error;

/// Retains an effect-owned offset and rotation track until exhaustion or scope cancellation.
#[derive(Component)]
pub(crate) struct CameraModifier {
    /// Scene root whose view receives this contribution and whose pause holds its clock.
    pub root: Entity,
    /// Definition-owned samples and duration, authoritative until track removal.
    pub recipe: CameraRecipe,
    /// Fixed-owned display age in battle frames, starting at zero after birth.
    pub age: usize,
}

/// Advances existing offset tracks before effect births in [`FixedUpdate`].
///
/// Pause and scene playback faults hold display age. Exhaustion removes the
/// controller. Missing camera ownership logs and removes the affected track.
pub(crate) fn advance(
    mut commands: Commands,
    roots: Query<(Option<&TimerHolds>, Option<&PlaybackFault>), With<CameraRig>>,
    mut tracks: Query<(Entity, &mut CameraModifier)>,
) {
    for (entity, mut track) in &mut tracks {
        let Ok((holds, fault)) = roots.get(track.root) else {
            error!("Battle camera offset aborted: scene camera is absent");
            commands.entity(entity).despawn();
            continue;
        };
        if fault.is_some() || holds.is_some_and(|holds| holds.paused) {
            continue;
        }
        if track.age >= usize::from(track.recipe.ticks).saturating_sub(1) {
            commands.entity(entity).despawn();
        } else {
            track.age += 1;
        }
    }
}

impl LastSample for CameraModifier {
    fn last_sample(&self) -> bool {
        self.age.saturating_add(1) >= usize::from(self.recipe.ticks)
    }
}
