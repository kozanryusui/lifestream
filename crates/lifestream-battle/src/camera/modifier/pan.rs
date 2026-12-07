//! Owns finite view pan tracks beneath effect scopes.
//!
//! A pan turns the rendered scene about the eye in the camera's own axes, as
//! if every drawn point were rotated in view space after projection setup.
//! The eye stays in place and the view turns by the inverse rotation. Effect
//! execution creates a track at display age zero; fixed execution advances it
//! before effect births; camera presentation applies the interpolated rotation
//! after every other view contribution. Scope removal or exhaustion removes the
//! track, and the view returns to its unpanned orientation.

use crate::effect::runtime::result::LastSample;
use crate::{
    camera::scene::CameraRig, presentation::action::PlaybackFault, turn::clock::TimerHolds,
};

use anyhow::{ensure, Result};
use bevy::prelude::*;
use log::error;
use std::borrow::Cow;

/// Defines a view-space scene rotation for each battle frame.
#[derive(Clone, Debug)]
pub struct PanRecipe {
    /// Definition-owned unit rotations of the scene in camera-local Bevy axes
    /// (X right, Y up, Z toward the viewer), one per battle frame from birth,
    /// with 1..=4096 entries. The track lasts one battle frame per entry.
    pub samples: Cow<'static, [Quat]>,
}

impl PanRecipe {
    /// Checks the sample count and unit rotations before publication.
    pub(crate) fn check(&self) -> Result<()> {
        ensure!(
            (1..=4096).contains(&self.samples.len()),
            "camera pan track requires 1..=4096 samples"
        );
        ensure!(
            self.samples
                .iter()
                .all(|sample| sample.is_finite() && (sample.length_squared() - 1.0).abs() < 0.001),
            "camera pan track contains an invalid rotation"
        );
        Ok(())
    }

    /// Returns the rotation between the display ages `age - 1` and `age` at a render fraction.
    pub(crate) fn sample(&self, age: usize, fraction: f32) -> Quat {
        let current = self.samples.get(age).or_else(|| self.samples.last());
        let previous = self.samples.get(age.saturating_sub(1)).or(current);
        match (previous, current) {
            (Some(previous), Some(current)) => previous.slerp(*current, fraction).normalize(),
            _ => Quat::IDENTITY,
        }
    }
}

/// Retains an effect-owned view pan until exhaustion or scope cancellation.
///
/// Effect execution creates it beneath the invocation; [`advance`] owns `age`
/// and camera presentation reads the samples on each render.
#[derive(Component)]
pub(crate) struct CameraPan {
    /// Scene root whose view receives this pan and whose pause holds its clock.
    pub root: Entity,
    /// Definition-owned rotations, authoritative until track removal.
    pub recipe: PanRecipe,
    /// Fixed-owned display age in battle frames, starting at zero after birth.
    pub age: u16,
}

/// Advances existing pan tracks before effect births in [`FixedUpdate`].
///
/// Pause and scene playback faults hold display age. Exhaustion removes the
/// track. Missing camera ownership logs and removes the affected track.
pub(crate) fn advance(
    mut commands: Commands,
    roots: Query<(Option<&TimerHolds>, Option<&PlaybackFault>), With<CameraRig>>,
    mut tracks: Query<(Entity, &mut CameraPan)>,
) {
    for (entity, mut track) in &mut tracks {
        let Ok((holds, fault)) = roots.get(track.root) else {
            error!("Battle camera pan track aborted: scene camera is absent");
            commands.entity(entity).despawn();
            continue;
        };
        if fault.is_some() || holds.is_some_and(|holds| holds.paused) {
            continue;
        }
        let last = u16::try_from(track.recipe.samples.len()).unwrap_or(u16::MAX);
        if track.age >= last.saturating_sub(1) {
            commands.entity(entity).despawn();
        } else {
            track.age += 1;
        }
    }
}

impl LastSample for CameraPan {
    fn last_sample(&self) -> bool {
        usize::from(self.age) + 1 >= self.recipe.samples.len()
    }
}
