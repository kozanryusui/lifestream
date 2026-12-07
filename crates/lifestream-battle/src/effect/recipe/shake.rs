//! Defines finite alternating camera displacement.
//!
//! Static effect definitions supply an axis and scalar amplitude curve. Loading
//! samples eye and focus offsets for the camera owner. Negative amplitude clamps
//! to zero; fixed ownership and interpolation follow ordinary camera tracks.

use super::{CameraOffset, CameraRecipe, ScalarCurve};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use std::borrow::Cow;

/// Defines matching eye and focus displacement with alternating sign each tick.
#[derive(Clone)]
pub struct ShakeRecipe {
    /// Definition-owned duration in eligible battle frames, in `1..=4096`.
    pub ticks: u16,
    /// Definition-owned unit axis in Bevy world space; the first offset uses negative sign.
    pub axis: Vec3,
    /// Definition-owned amplitude in world units, evaluated from shake-local age.
    pub amplitude: ScalarCurve,
}

impl ShakeRecipe {
    /// Builds a shake whose amplitude starts at `start` and changes by `linear` per battle frame.
    ///
    /// Amplitudes are in Bevy world units.
    pub const fn linear(ticks: u16, axis: Vec3, start: f32, linear: f32) -> ShakeRecipe {
        ShakeRecipe {
            ticks,
            axis,
            amplitude: ScalarCurve {
                start,
                linear,
                quadratic: 0.0,
            },
        }
    }

    /// Samples a finite camera track during effect loading.
    pub fn sample(&self) -> Result<CameraRecipe> {
        ensure!(
            (1..=4096).contains(&self.ticks),
            "camera shake duration is invalid"
        );
        let axis = self
            .axis
            .try_normalize()
            .filter(|_| (self.axis.length_squared() - 1.0).abs() < 0.001)
            .context("camera shake axis is invalid")?;
        ensure!(
            self.amplitude.start.is_finite()
                && self.amplitude.linear.is_finite()
                && self.amplitude.quadratic.is_finite(),
            "camera shake curve is non-finite"
        );
        let mut samples = Vec::new();
        for age in 0..self.ticks {
            let amplitude = self.amplitude.sample(age);
            ensure!(amplitude.is_finite(), "camera shake amplitude overflow");
            let displacement = axis * amplitude.max(0.0) * if age % 2 == 0 { -1.0 } else { 1.0 };
            samples.push(CameraOffset {
                eye: displacement,
                focus: displacement,
                turn: Quat::IDENTITY,
            });
        }
        Ok(CameraRecipe {
            ticks: self.ticks,
            samples: Cow::Owned(samples),
        })
    }
}
