//! Owns finite focal-length tracks beneath effect scopes.
//!
//! Effect execution creates a track at display age zero. Fixed execution
//! advances existing tracks before effect births. Camera presentation applies
//! the latest track's focal length to the battle projection. Scope removal or
//! exhaustion removes the track, and presentation then returns to the word
//! camera's focal length or the battle default `0x200`.

use crate::effect::runtime::result::LastSample;
use crate::{
    camera::scene::CameraRig, presentation::action::PlaybackFault, turn::clock::TimerHolds,
};
use lifestream_fixed::Q12;

use anyhow::{ensure, Result};
use bevy::prelude::*;
use log::error;

/// Defines a focal length that moves linearly between two values over a fixed duration.
#[derive(Clone, Copy, Debug)]
pub struct FocalRecipe {
    /// Definition-owned duration in battle frames, in `1..=4096`.
    pub ticks: u16,
    /// Definition-owned focal length at display age zero, in pixels at the 240-pixel viewport height.
    pub start: u16,
    /// Definition-owned focal length that age `ticks` would reach, in the same units.
    pub end: u16,
}

impl FocalRecipe {
    /// Checks the duration and the positive signed-word focal lengths before publication.
    pub(crate) fn check(&self) -> Result<()> {
        ensure!(
            (1..=4096).contains(&self.ticks),
            "camera focal track duration is invalid"
        );
        ensure!(
            (1..=0x7fff).contains(&self.start) && (1..=0x7fff).contains(&self.end),
            "camera focal length must be in 1..=0x7fff"
        );
        Ok(())
    }

    /// Returns the focal length at a display age, in pixels at the 240-pixel viewport height.
    ///
    /// Progress uses the Q12 fraction `(age << 12) / ticks` and truncates the
    /// weighted difference, so equal endpoints hold a constant value.
    pub(crate) fn sample(&self, age: u16) -> f32 {
        let progress = Q12::ratio(i32::from(age), i32::from(self.ticks)).0;
        let start = i32::from(self.start);
        let change = Q12(progress).mul(i32::from(self.end) - start);
        (start + change) as f32
    }
}

/// Retains an effect-owned focal length until exhaustion or scope cancellation.
#[derive(Component)]
pub(crate) struct CameraFocal {
    /// Scene root whose projection receives this focal length and whose pause holds its clock.
    pub root: Entity,
    /// Definition-owned focal endpoints and duration, authoritative until track removal.
    pub recipe: FocalRecipe,
    /// Fixed-owned display age in battle frames, starting at zero after birth.
    pub age: u16,
}

/// Advances existing focal tracks before effect births in [`FixedUpdate`].
///
/// Pause and scene playback faults hold display age. Exhaustion removes the
/// track. Missing camera ownership logs and removes the affected track.
pub(crate) fn advance(
    mut commands: Commands,
    roots: Query<(Option<&TimerHolds>, Option<&PlaybackFault>), With<CameraRig>>,
    mut tracks: Query<(Entity, &mut CameraFocal)>,
) {
    for (entity, mut track) in &mut tracks {
        let Ok((holds, fault)) = roots.get(track.root) else {
            error!("Battle camera focal track aborted: scene camera is absent");
            commands.entity(entity).despawn();
            continue;
        };
        if fault.is_some() || holds.is_some_and(|holds| holds.paused) {
            continue;
        }
        if track.age >= track.recipe.ticks.saturating_sub(1) {
            commands.entity(entity).despawn();
        } else {
            track.age += 1;
        }
    }
}

impl LastSample for CameraFocal {
    fn last_sample(&self) -> bool {
        self.age.saturating_add(1) >= self.recipe.ticks
    }
}
