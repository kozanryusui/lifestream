//! Defines finite eye, focus and view rotation tracks for battle effects.
//!
//! Effect scripts supply world-space offsets and world rotations in fixed
//! display order. The camera owner repeats the samples for the declared
//! duration, adds the offsets to the action view and then rolls the view as if
//! the world, the eye and the focus turned together. Program publication checks
//! duration and numeric inputs.

use anyhow::{ensure, Result};
use bevy::prelude::*;
use std::borrow::Cow;

/// Supplies additive camera coordinates and a view rotation for a fixed display age.
#[derive(Clone, Debug)]
pub struct CameraOffset {
    /// Definition-owned eye displacement in Bevy battle world units.
    pub eye: Vec3,
    /// Definition-owned focus displacement in Bevy battle world units.
    pub focus: Vec3,
    /// Definition-owned unit rotation of the world in Bevy world axes.
    ///
    /// The world, the eye and the focus turn together about the world origin
    /// and the camera then aims with world up. The picture is the same as the
    /// unturned view with up direction `turn.inverse() * Vec3::Y`: the eye and
    /// the focus keep their place and only the roll changes. A half turn about
    /// a horizontal axis shows the scene upside down.
    pub turn: Quat,
}

impl CameraOffset {
    /// Supplies zero eye and focus displacement without view rotation.
    pub const ZERO: Self = Self {
        eye: Vec3::ZERO,
        focus: Vec3::ZERO,
        turn: Quat::IDENTITY,
    };
}

/// Selects the camera points that a [`CameraRecipe::lift`] track moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraLift {
    /// Moves the focus only, so the view tilts.
    Focus,
    /// Moves the eye and the focus together, so the view shifts.
    View,
}

/// Defines a finite camera offset and rotation track whose samples repeat in display order.
#[derive(Clone, Debug)]
pub struct CameraRecipe {
    /// Definition-owned duration in battle frames, in `1..=4096`.
    pub ticks: u16,
    /// Definition-owned world-space offsets and rotations; the count is in `1..=ticks`.
    pub samples: Cow<'static, [CameraOffset]>,
}

impl CameraRecipe {
    /// Builds a track that moves the focus up and down on every battle frame.
    ///
    /// The focus Y offset is `first` on even sample ages and `-first` on odd
    /// ones, in Bevy battle world units; the eye stays. `ticks` must be in
    /// `1..=4096`.
    pub fn focus_alternating(ticks: u16, first: f32) -> CameraRecipe {
        let samples = (0..ticks)
            .map(|age| CameraOffset {
                focus: Vec3::new(0.0, if age % 2 == 0 { first } else { -first }, 0.0),
                ..CameraOffset::ZERO
            })
            .collect::<Vec<_>>();
        CameraRecipe {
            ticks,
            samples: Cow::Owned(samples),
        }
    }

    /// Builds a track that moves the camera up by a lift per battle frame.
    ///
    /// Lifts are Bevy world units along +Y, one per sample; the track lasts one
    /// battle frame per lift. The lift count must be in `1..=4096`.
    pub fn lift(lifts: impl IntoIterator<Item = f32>, points: CameraLift) -> CameraRecipe {
        let samples = lifts
            .into_iter()
            .map(|lift| {
                let offset = Vec3::new(0.0, lift, 0.0);
                CameraOffset {
                    eye: match points {
                        CameraLift::Focus => Vec3::ZERO,
                        CameraLift::View => offset,
                    },
                    focus: offset,
                    turn: Quat::IDENTITY,
                }
            })
            .collect::<Vec<_>>();
        CameraRecipe {
            // The check rejects tracks longer than 4096 samples.
            ticks: samples.len().min(usize::from(u16::MAX)) as u16,
            samples: Cow::Owned(samples),
        }
    }

    /// Checks duration, sample count, finite offsets and unit rotations before publication.
    pub(crate) fn check(&self) -> Result<()> {
        ensure!(
            (1..=4096).contains(&self.ticks)
                && !self.samples.is_empty()
                && self.samples.len() <= usize::from(self.ticks),
            "camera offset track duration or sample count is invalid"
        );
        ensure!(
            self.samples
                .iter()
                .all(|sample| sample.eye.is_finite() && sample.focus.is_finite()),
            "camera offset track contains non-finite coordinates"
        );
        ensure!(
            self.samples.iter().all(|sample| sample.turn.is_finite()
                && (sample.turn.length_squared() - 1.0).abs() < 0.001),
            "camera offset track contains an invalid view rotation"
        );
        Ok(())
    }
}
