//! Advances independent eye and focus motion in Bevy battle world space.
//!
//! The word controller supplies commands and advances the eye before the focus.
//! Motion retains velocity across command changes. Distances use the other lane's
//! pending linear endpoint at setup and its current coordinate during execution.
//! Attached lanes keep their coordinates in the program's axes; the controller
//! adds the attachment point when it publishes them.

use crate::{actor::PointPose, effect::recipe::ModelSlot};

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::battle::{CameraLane, CameraWordEasing};
use std::f32::consts::{FRAC_PI_2, PI};

/// Selects a typed lane command or the terminal instruction.
#[derive(Clone, Debug)]
pub enum Command {
    /// Applies motion inputs to the selected lane.
    Lane {
        /// Program-owned eye or focus identity.
        lane: CameraLane,
        /// Program-owned effect-local motion inputs in Bevy axes and world units.
        motion: Motion,
    },
    /// Attaches a lane to a point of an auxiliary model without consuming an update.
    ///
    /// The lane coordinate subtracts the point's offset in program axes, so the
    /// published position does not move at the attachment. While attached, the
    /// lane publishes `frame rotation * coordinate + live point`.
    Attach {
        /// Program-owned eye or focus identity.
        lane: CameraLane,
        /// Program-owned model slot and point, published before the command executes.
        target: CameraAttachment,
    },
    /// Detaches a lane without consuming an update.
    ///
    /// The lane coordinate adds the point's offset back, so the published
    /// position does not move. A lane without an attachment keeps its coordinate.
    Detach(
        /// Program-owned eye or focus identity.
        CameraLane,
    ),
    /// Replaces the scene projection's focal length without consuming an update.
    ///
    /// The value persists through later commands until another focal command
    /// or controller removal, which restores the battle default `0x200`.
    Focal(
        /// Program-owned focal length in pixels at the 240-pixel viewport height, in
        /// `0..=0x7fff`; zero keeps the current projection.
        u16,
    ),
    /// Ends the camera controller immediately.
    End,
}

impl Command {
    /// Applies motion to the eye lane.
    pub const fn eye(motion: Motion) -> Self {
        Self::Lane {
            lane: CameraLane::Eye,
            motion,
        }
    }

    /// Applies motion to the focus lane.
    pub const fn focus(motion: Motion) -> Self {
        Self::Lane {
            lane: CameraLane::Focus,
            motion,
        }
    }
}

/// Selects the live auxiliary model point that an attached lane follows.
#[derive(Clone, Debug)]
pub struct CameraAttachment {
    /// Program-owned model slot of the effect invocation; recipient-local slots take precedence.
    pub model: ModelSlot,
    /// Program-owned joint, weapon root or placement of the model.
    pub point: PointPose,
}

/// Supplies a lane's effect-local motion setup in world units.
#[derive(Clone, Debug)]
pub enum Motion {
    /// Replaces the coordinate without assigning a clock.
    Set(
        /// Program-owned Bevy world coordinate relative to the effect origin.
        Vec3,
    ),
    /// Holds the coordinate for a fixed duration.
    Hold(
        /// Program-owned duration in battle frames.
        u16,
    ),
    /// Counts a fixed duration while the scene camera supplies this lane's view.
    ///
    /// A program that opens with yields keeps the battle view until its first
    /// published section.
    Yield(
        /// Program-owned duration in battle frames.
        u16,
    ),
    /// Moves at a constant per-tick velocity.
    Linear {
        /// Program-owned positive duration in battle frames.
        ticks: u16,
        /// Program-owned relative destination in Bevy world units.
        target: Vec3,
    },
    /// Moves a working coordinate while changing its distance from the other lane.
    Distance {
        /// Program-owned positive duration in battle frames.
        ticks: u16,
        /// Program-owned relative destination in Bevy world units.
        target: Vec3,
    },
    /// Integrates acceleration before velocity on each update.
    Accelerate {
        /// Program-owned positive duration in battle frames.
        ticks: u16,
        /// Program-owned relative destination in Bevy world units.
        target: Vec3,
    },
    /// Applies shaped progress to a saved displacement.
    Interpolate {
        /// Program-owned positive duration in battle frames.
        ticks: u16,
        /// Program-owned relative destination in Bevy world units.
        target: Vec3,
        /// Program-owned dimensionless progress shaping.
        easing: CameraWordEasing,
    },
    /// Interpolates as [`Motion::Interpolate`] and bends the path sideways in the horizontal plane.
    ///
    /// With displacement `d` and shaped progress `e`, the lane adds
    /// `sin(PI * e) * amplitude * (d.z, 0, -d.x)`: the bend is zero at both ends
    /// and largest at `e = 0.5`, perpendicular to `d` in the program's X/Z plane.
    Bend {
        /// Program-owned positive duration in battle frames.
        ticks: u16,
        /// Program-owned relative destination in Bevy world units.
        target: Vec3,
        /// Program-owned dimensionless progress shaping, shared by the path and the bend.
        easing: CameraWordEasing,
        /// Program-owned finite dimensionless bend scale; Q12 native amplitude `a` gives `a / 4096`.
        amplitude: f32,
    },
}

/// Retains the state required by the lane's active motion.
enum Movement {
    /// Preserves the lane coordinate.
    Hold,
    /// Preserves the lane coordinate and leaves publication to the scene camera.
    Yield,
    /// Adds the lane's stored velocity each update.
    Linear,
    /// Advances a reference coordinate and separation from the other lane.
    Distance {
        /// Fixed-owned working coordinate in relative Bevy world units.
        working: Vec3,
        /// Fixed-owned current separation in Bevy world units.
        distance: f32,
        /// Fixed-owned separation change in world units per battle frame.
        rate: f32,
    },
    /// Adds acceleration before moving the coordinate.
    Accelerate(
        /// Fixed-owned acceleration in world units per tick squared.
        Vec3,
    ),
    /// Advances normalized progress over a saved displacement.
    Interpolate {
        /// Fixed-owned starting coordinate in relative Bevy world units.
        start: Vec3,
        /// Fixed-owned displacement in Bevy world units.
        delta: Vec3,
        /// Fixed-owned normalized elapsed progress.
        progress: f32,
        /// Fixed-owned normalized progress added per battle frame.
        rate: f32,
        /// Program-owned dimensionless progress shaping.
        easing: CameraWordEasing,
        /// Program-owned dimensionless sideways bend scale; zero keeps the straight path.
        bend: f32,
    },
}

/// Retains a lane's coordinate, velocity and active clock until camera retirement.
pub(super) struct Lane {
    /// Fixed-owned coordinate in Bevy world units relative to the effect origin.
    pub position: Vec3,
    /// Fixed-owned updates remaining before further commands are requested.
    pub remaining: u16,
    /// Fixed-owned velocity in Bevy world units per battle frame.
    velocity: Vec3,
    /// Fixed-owned motion working state.
    movement: Movement,
}

impl Lane {
    /// Starts an idle lane at the supplied relative world coordinate.
    pub fn new(position: Vec3) -> Self {
        Self {
            position,
            remaining: 0,
            velocity: Vec3::ZERO,
            movement: Movement::Hold,
        }
    }

    /// Applies a command using the other lane's current or pending coordinate.
    pub fn set(&mut self, motion: &Motion, other: &Lane) -> Result<()> {
        match motion {
            Motion::Set(position) => self.position = *position,
            Motion::Hold(ticks) => {
                self.remaining = *ticks;
                self.movement = Movement::Hold;
            }
            Motion::Yield(ticks) => {
                self.remaining = *ticks;
                self.movement = Movement::Yield;
            }
            Motion::Linear { ticks, target }
            | Motion::Distance { ticks, target }
            | Motion::Accelerate { ticks, target }
            | Motion::Interpolate { ticks, target, .. }
            | Motion::Bend { ticks, target, .. } => {
                ensure!(*ticks > 0, "camera motion duration is zero");
                let duration = f32::from(*ticks);
                self.remaining = *ticks;
                self.movement = match motion {
                    Motion::Linear { .. } => {
                        self.velocity = (*target - self.position) / duration;
                        Movement::Linear
                    }
                    Motion::Distance { .. } => {
                        let endpoint = if matches!(other.movement, Movement::Linear) {
                            other.position + other.velocity * f32::from(other.remaining)
                        } else {
                            other.position
                        };
                        let distance = self.position.distance(other.position);
                        self.velocity = (*target - self.position) / duration;
                        Movement::Distance {
                            working: self.position,
                            distance,
                            rate: (target.distance(endpoint) - distance) / duration,
                        }
                    }
                    Motion::Accelerate { .. } => Movement::Accelerate(
                        2.0 * (*target - self.position - self.velocity * duration)
                            / (duration * duration),
                    ),
                    Motion::Interpolate { easing, .. } => Movement::Interpolate {
                        start: self.position,
                        delta: *target - self.position,
                        progress: 0.0,
                        rate: 1.0 / duration,
                        easing: *easing,
                        bend: 0.0,
                    },
                    Motion::Bend {
                        easing, amplitude, ..
                    } => Movement::Interpolate {
                        start: self.position,
                        delta: *target - self.position,
                        progress: 0.0,
                        rate: 1.0 / duration,
                        easing: *easing,
                        bend: *amplitude,
                    },
                    _ => bail!("camera timed command has no movement"),
                };
            }
        }
        Ok(())
    }

    /// Reports whether the scene camera supplies this lane's view during the active motion.
    pub fn yields(&self) -> bool {
        matches!(self.movement, Movement::Yield)
    }

    /// Advances this lane after command decoding and before its clock decrement.
    pub fn advance(&mut self, other: &Lane) -> Result<()> {
        ensure!(
            self.remaining > 0,
            "camera lane clock is empty during advancement"
        );
        match &mut self.movement {
            Movement::Hold | Movement::Yield => {}
            Movement::Linear => self.position += self.velocity,
            Movement::Distance {
                working,
                distance,
                rate,
            } => {
                *working += self.velocity;
                *distance += *rate;
                let direction = (other.position - *working)
                    .try_normalize()
                    .context("camera distance direction is degenerate")?;
                self.position = other.position - direction * *distance;
            }
            Movement::Accelerate(acceleration) => {
                self.velocity += *acceleration;
                self.position += self.velocity;
            }
            Movement::Interpolate {
                start,
                delta,
                progress,
                rate,
                easing,
                bend,
            } => {
                *progress = (*progress + *rate).min(1.0);
                let original = *progress;
                let mut shaped = original;
                match easing {
                    CameraWordEasing::DoubleSine => {
                        shaped = (shaped * FRAC_PI_2).sin();
                        shaped = (shaped * FRAC_PI_2).sin();
                    }
                    CameraWordEasing::Shape(shape) => {
                        let magnitude = i32::from(*shape).abs();
                        if *shape <= 0 {
                            shaped = 1.0 - shaped;
                        }
                        for _ in 0..(magnitude >> 8) {
                            shaped = (shaped * FRAC_PI_2).sin();
                        }
                        if *shape <= 0 {
                            shaped = 1.0 - shaped;
                        }
                        let blend = ((magnitude & 0xff) + 1) as f32 / 256.0;
                        shaped = original * (1.0 - blend) + shaped * blend;
                    }
                }
                self.position = *start + *delta * shaped;
                if *bend != 0.0 {
                    // The sideways axis turns the displacement a quarter turn about Y.
                    let side = Vec3::new(delta.z, 0.0, -delta.x);
                    self.position += side * (PI * shaped).sin() * *bend;
                }
            }
        }
        ensure!(
            self.position.is_finite() && self.velocity.is_finite(),
            "camera motion coordinates are non-finite"
        );
        self.remaining -= 1;
        Ok(())
    }
}
