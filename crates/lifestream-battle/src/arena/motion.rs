//! Advances arena transform tracks on the battle fixed clock.
//!
//! Track components own phases and native displacements. Fixed execution
//! publishes transform samples; presentation interpolates them independently.
//! Repeating geometry resets its samples at a wrap so it avoids crossing the arena.
//! Explicit pause holds every phase; a scroll that reached its endpoint still
//! returns to its restart position.

use super::super::{catalog::BATTLE_SCALE, presentation::TransformSamples};
use crate::turn::clock::TimerHolds;
use lifestream_fixed::Angle;

use bevy::prelude::*;

/// Selects a native axis converted into Bevy battle coordinates.
#[derive(Clone, Copy)]
pub(crate) enum StageAxis {
    /// Converts native Y displacement and rotation to negative Bevy Y.
    Y,
    /// Converts native Z displacement and rotation to negative Bevy Z.
    Z,
}

/// Owns the fixed-clock state of an arena transform.
#[derive(Component, Clone)]
pub(crate) enum StageMotion {
    /// Publishes an identity transform.
    Stationary,
    /// Repeats translated geometry within a native coordinate interval.
    ///
    /// The displacement is a 16-bit value that wraps. It restarts only when it
    /// equals the endpoint, so an endpoint outside the 16-bit range never
    /// matches and the displacement sweeps the full range.
    Scroll {
        /// Native axis selected by the arena style.
        axis: StageAxis,
        /// Native parent-local displacement published before advancement.
        position: i32,
        /// Native displacement that replaces the position at the endpoint.
        restart: i32,
        /// Native displacement endpoint compared with the position.
        endpoint: i32,
        /// Native displacement per battle frame; must be nonzero.
        step: i16,
    },
    /// Oscillates vertically with a 32-tick triangular period.
    Oscillate {
        /// Style-owned phase in ticks, constrained to 0 through 31.
        counter: u8,
        /// Native parent-local Y displacement published before advancement.
        position: i32,
    },
    /// Applies the train arena's vertical vibration.
    Jitter {
        /// Style-owned four-tick phase, constrained to 0 through 3.
        short_counter: u8,
        /// Style-owned 32-tick phase, constrained to 0 through 31.
        long_counter: u8,
        /// Native parent-local Y displacement published before advancement.
        position: i32,
    },
    /// Rotates geometry about its parent-local displacement.
    Rotate {
        /// Native axis selected by the arena style.
        axis: StageAxis,
        /// Signed phase in Q12 turns, where 0x1000 is a revolution.
        angle: i16,
        /// Signed Q12 turn increment per battle frame.
        step: i16,
        /// Parent-local displacement in Bevy battle world units; the track's rotation does not turn it.
        offset: Vec3,
    },
}

impl StageMotion {
    /// Returns a rotating track's current phase in Q12 turns, or `None` for other motions.
    ///
    /// The phase includes this battle frame's step once [`advance`] has run.
    pub(crate) fn angle(&self) -> Option<i16> {
        match self {
            Self::Rotate { angle, .. } => Some(*angle),
            _ => None,
        }
    }

    /// Converts the current phase into a Bevy parent-local pose.
    pub(crate) fn pose(&self) -> Transform {
        match self {
            Self::Stationary => Transform::default(),
            Self::Scroll { axis, position, .. } => {
                let displacement = -(*position as f32) * BATTLE_SCALE;
                Transform::from_translation(match axis {
                    StageAxis::Y => Vec3::new(0.0, displacement, 0.0),
                    StageAxis::Z => Vec3::new(0.0, 0.0, displacement),
                })
            }
            Self::Oscillate { position, .. } | Self::Jitter { position, .. } => {
                Transform::from_xyz(0.0, -(*position as f32) * BATTLE_SCALE, 0.0)
            }
            Self::Rotate {
                axis,
                angle,
                offset,
                ..
            } => {
                // Native 0x1000-angle turns become radians; axis conversion reverses Y and Z.
                let radians = -f32::from(*angle) * Angle::RADIANS_PER_UNIT;
                let rotation = match axis {
                    StageAxis::Y => Quat::from_rotation_y(radians),
                    StageAxis::Z => Quat::from_rotation_z(radians),
                };
                // The parent's rotation, not the track's own, places the local
                // displacement, so the geometry spins about the displaced point.
                Transform {
                    translation: *offset,
                    rotation,
                    ..default()
                }
            }
        }
    }

    /// Publishes a pose and advances its phase according to the arena style.
    ///
    /// `paused` holds the phase; a scroll at its endpoint still moves to its restart position.
    fn step(&mut self, paused: bool) -> Transform {
        // Rotating layers advance before publication; scrolling and vibration advance afterward.
        if let Self::Rotate { angle, step, .. } = self {
            if !paused {
                *angle = angle.wrapping_add(*step);
            }
        }
        let pose = self.pose();
        match self {
            Self::Scroll {
                position,
                restart,
                endpoint,
                step,
                ..
            } => {
                if *position == *endpoint {
                    *position = *restart;
                }
                if !paused {
                    *position += i32::from(*step);
                }
            }
            _ if paused => {}
            Self::Oscillate { counter, position } => {
                *position = position.wrapping_add(if *counter < 16 { -25 } else { 25 });
                *counter = counter.wrapping_sub(1) & 31;
            }
            Self::Jitter {
                short_counter,
                long_counter,
                position,
            } => {
                // Raw native Y offsets -40 and -80 combine when both phase counters are zero.
                *position = if *short_counter == 0 { -40 } else { 0 }
                    + if *long_counter == 0 { -80 } else { 0 };
                *short_counter = short_counter.wrapping_sub(1) & 3;
                *long_counter = long_counter.wrapping_sub(1) & 31;
            }
            Self::Stationary | Self::Rotate { .. } => {}
        }
        pose
    }
}

/// Advances arena tracks in FixedUpdate and leaves samples for Update presentation.
///
/// Explicit pause ([`TimerHolds::paused`]) holds the phases.
pub(crate) fn advance(
    holds: Query<&TimerHolds>,
    mut tracks: Query<(&mut StageMotion, &mut TransformSamples)>,
) {
    let paused = holds.iter().any(|holds| holds.paused);
    for (mut motion, mut samples) in &mut tracks {
        // The scaled Bevy translation of one step before the published pose.
        let scroll_step = match &*motion {
            StageMotion::Scroll { axis, step, .. } => {
                let step = f32::from(*step) * BATTLE_SCALE;
                Some(match axis {
                    StageAxis::Y => Vec3::new(0.0, step, 0.0),
                    StageAxis::Z => Vec3::new(0.0, 0.0, step),
                })
            }
            _ => None,
        };
        samples.previous = samples.current;
        samples.current = motion.step(paused);
        // A repeated segment appears at its other endpoint immediately. The
        // previous sample then sits one step before the new pose, so the
        // segment keeps its speed between fixed ticks. The tolerance is 1/100
        // native unit to allow float rounding in scaled translations.
        if let Some(step) = scroll_step {
            if samples
                .previous
                .translation
                .distance(samples.current.translation)
                > step.length() + BATTLE_SCALE / 100.0
            {
                samples.previous = samples.current;
                samples.previous.translation += step;
            }
        }
    }
}
