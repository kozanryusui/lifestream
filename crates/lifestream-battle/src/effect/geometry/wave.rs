//! Evaluates radial XY waves and strip waves from a mesh's shape inputs.
//!
//! Asset declarations own the coefficients and mesh-local center. Mesh playback
//! supplies the interpolated shape parameter and phase; fragment births freeze
//! their values.
//!
//! | Wave | Shape weight | Phase |
//! | --- | --- | --- |
//! | [`RadialWave`] | Shape parameter of the amplitude and phase lines | Not read |
//! | [`StripWave`] | Amplitude multiplier | Phase of the top row boundary |

use bevy::prelude::*;

/// Expands XY displacement by a radial sine wave with a linearly changing envelope.
#[derive(Clone, Debug)]
pub struct RadialWave {
    /// Asset-owned wave center in mesh-local XY units.
    pub center: Vec2,
    /// Asset-owned radial angular frequency in radians per mesh-local unit.
    pub frequency: f32,
    /// Asset-owned dimensionless amplitude intercept and slope per shape-parameter unit.
    pub amplitude: Vec2,
    /// Asset-owned phase intercept in radians and slope in radians per shape-parameter unit.
    pub phase: Vec2,
}

impl RadialWave {
    /// Transforms mesh-local XY while preserving Z at a finite shape parameter.
    ///
    /// The factor is `1 + amplitude * (1 + sin(distance * frequency + phase))`.
    /// Callers check coefficients and the resulting vertex before rendering.
    pub(super) fn position(&self, position: Vec3, parameter: f32) -> Vec3 {
        let delta = position.truncate() - self.center;
        let amplitude = self.amplitude.x + self.amplitude.y * parameter;
        let phase = self.phase.x + self.phase.y * parameter;
        let factor = 1.0 + amplitude * (1.0 + (delta.length() * self.frequency + phase).sin());
        (self.center + delta * factor).extend(position.z)
    }
}

/// Shifts the row boundaries of a tessellated quad along X by a sine of the row index.
///
/// Row boundary `r`, counted from the top edge, moves by
/// `floor((weight * amplitude * sin(phase + r * step) + bias) / quantum) * quantum`
/// mesh-local units. Adjacent rows share their boundary, so the strips stay
/// joined while they bend. A zero quantum keeps the unrounded shift.
#[derive(Clone, Copy, Debug)]
pub struct StripWave {
    /// Asset-owned shift in mesh-local X units at shape weight one and sine one.
    pub amplitude: f32,
    /// Asset-owned phase increase in radians from a row boundary to the next lower one.
    pub step: f32,
    /// Asset-owned nonnegative rounding step of the shift in mesh-local X units; zero disables rounding.
    pub quantum: f32,
    /// Asset-owned shift in mesh-local X units added before rounding; half a quantum rounds to the nearest step.
    pub bias: f32,
}

impl StripWave {
    /// Returns the X shift of row boundary `row` at a shape weight and a phase in radians.
    ///
    /// Callers check the coefficients and the resulting vertex before rendering.
    pub(super) fn shift(&self, row: usize, weight: f32, phase: f32) -> f32 {
        let shift = weight * self.amplitude * (phase + row as f32 * self.step).sin() + self.bias;
        if self.quantum > 0.0 {
            // Integer shifts round toward negative infinity in whole quantum steps.
            (shift / self.quantum).floor() * self.quantum
        } else {
            shift
        }
    }
}
